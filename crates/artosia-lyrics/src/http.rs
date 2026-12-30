//! The one place that talks to the network: a shared agent, a polite pace for each site and
//! error mapping.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::LyricsError;
use crate::page::site_of;

/// Names the app, nothing else (no contact address by the owner's choice).
const USER_AGENT: &str = concat!("Artosia/", env!("CARGO_PKG_VERSION"));
/// A page a person waits for.
const PAGE_LIMIT: Duration = Duration::from_secs(5);
/// A list read in the background, over a megabyte, on a church's slow line.
const LIST_LIMIT: Duration = Duration::from_secs(90);
const CONNECT_LIMIT: Duration = Duration::from_secs(5);
const PAGE_GAP: Duration = Duration::from_millis(250);
/// None of the sites states a limit, so a walk over a site's list pages is slow on purpose.
const LIST_GAP: Duration = Duration::from_secs(1);

/// What is known of each site: when it was last asked, and until when it asked to be left alone.
#[derive(Default)]
struct Pace {
    last: Option<Instant>,
    /// Set from a `Retry-After` answer; no call leaves before it passes.
    blocked_until: Option<Instant>,
}

impl Pace {
    /// How long to wait before the next call at `now`, or the seconds the site still refuses calls.
    fn turn(&mut self, now: Instant, gap: Duration) -> Result<Duration, u64> {
        if let Some(until) = self.blocked_until.filter(|until| *until > now) {
            return Err((until - now).as_secs() + 1);
        }
        let ready = self.last.map_or(now, |last| (last + gap).max(now));
        self.last = Some(ready);
        Ok(ready - now)
    }
}

/// Runs `with` on the pace of the site `url` is on.
fn paced<T>(url: &str, with: impl FnOnce(&mut Pace) -> T) -> T {
    static PACES: OnceLock<Mutex<HashMap<String, Pace>>> = OnceLock::new();
    let mut paces = PACES.get_or_init(Mutex::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    with(paces.entry(site_of(url)).or_default())
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_connect(Some(CONNECT_LIMIT))
            .user_agent(USER_AGENT)
            .http_status_as_error(false)
            .max_redirects(2)
            .build()
            .into()
    })
}

/// Turns a status into the error a volunteer sees, `None` for success.
fn error_for_status(status: u16, retry_after: Option<&str>) -> Option<LyricsError> {
    match status {
        200..=299 => None,
        404 | 410 => Some(LyricsError::NotFound),
        429 | 503 => Some(LyricsError::RateLimited(retry_after.and_then(|v| v.trim().parse().ok()))),
        other => Some(LyricsError::BadAnswer(format!("status {other}"))),
    }
}

/// A list as a site sent it.
pub(crate) struct Answer {
    pub body: String,
    /// What the site calls this version of it, to ask with next time; empty when it says nothing.
    pub etag: String,
}

/// GETs one page and returns its body.
pub(crate) fn page(url: &str) -> Result<String, LyricsError> {
    ask(url, &[], "", PAGE_LIMIT, PAGE_GAP)?.map(|answer| answer.body).ok_or_else(|| LyricsError::BadAnswer("status 304".to_string()))
}

/// GETs a list with `query` pairs; `None` when it is still the version `etag` names.
pub(crate) fn list(url: &str, query: &[(&str, &str)], etag: &str) -> Result<Option<Answer>, LyricsError> {
    ask(url, query, etag, LIST_LIMIT, LIST_GAP)
}

fn ask(url: &str, query: &[(&str, &str)], etag: &str, limit: Duration, gap: Duration) -> Result<Option<Answer>, LyricsError> {
    let wait = paced(url, |pace| pace.turn(Instant::now(), gap)).map_err(|left| LyricsError::RateLimited(Some(left)))?;
    std::thread::sleep(wait);
    let mut request = agent().get(url);
    for (key, value) in query {
        request = request.query(key, value);
    }
    if !etag.is_empty() {
        request = request.header("if-none-match", etag);
    }
    let mut response = request.config().timeout_global(Some(limit)).build().call().map_err(network_error)?;
    let header = |name: &str| response.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
    let (retry_after, etag) = (header("retry-after"), header("etag"));
    let status = response.status().as_u16();
    if status == 304 {
        return Ok(None);
    }
    if let Some(error) = error_for_status(status, retry_after.as_deref()) {
        if let LyricsError::RateLimited(wait) = &error {
            let until = Instant::now() + Duration::from_secs(wait.unwrap_or(30).min(600));
            paced(url, |pace| pace.blocked_until = Some(until));
        }
        return Err(error);
    }
    let body = response.body_mut().read_to_string().map_err(network_error)?;
    Ok(Some(Answer { body, etag: etag.unwrap_or_default() }))
}

fn network_error(error: ureq::Error) -> LyricsError {
    match error {
        ureq::Error::Timeout(_) => LyricsError::Network("it took too long".to_string()),
        other => LyricsError::Network(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_map_to_kinds() {
        assert_eq!(error_for_status(200, None), None);
        assert_eq!(error_for_status(404, None), Some(LyricsError::NotFound));
        assert_eq!(error_for_status(429, Some("12")), Some(LyricsError::RateLimited(Some(12))));
        assert_eq!(error_for_status(503, Some("soon")), Some(LyricsError::RateLimited(None)));
        assert!(matches!(error_for_status(500, None), Some(LyricsError::BadAnswer(_))));
    }

    #[test]
    fn calls_to_one_site_are_spaced_and_a_refusal_holds() {
        let now = Instant::now();
        let mut pace = Pace::default();
        assert_eq!(pace.turn(now, LIST_GAP), Ok(Duration::ZERO));
        assert_eq!(pace.turn(now, LIST_GAP), Ok(LIST_GAP));
        assert_eq!(pace.turn(now, LIST_GAP), Ok(LIST_GAP * 2), "two waiting calls do not leave together");
        pace.blocked_until = Some(now + Duration::from_secs(9));
        assert_eq!(pace.turn(now, LIST_GAP), Err(10));
        assert!(pace.turn(now + Duration::from_secs(10), LIST_GAP).is_ok());
    }

    #[test]
    fn one_site_s_refusal_leaves_the_others_alone() {
        let until = Instant::now() + Duration::from_secs(60);
        paced("https://busy.example.test/a", |pace| pace.blocked_until = Some(until));
        assert!(paced("https://busy.example.test/b", |pace| pace.turn(Instant::now(), PAGE_GAP)).is_err());
        assert!(paced("https://calm.example.test/a", |pace| pace.turn(Instant::now(), PAGE_GAP)).is_ok());
    }
}
