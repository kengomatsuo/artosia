//! A tiny HTTP/1.1 server over `std::net`: one thread per connection, `Connection: close`.

use crate::edit::{Level, Refusal, Taken};
use crate::{PhoneInfo, RemoteCommand, RemoteState};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpStream};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const PAGE: &str = include_str!("page.html");

/// The operator window's face, so the phone reads as the same program without the internet.
pub const FONT_WORDS: &[u8] = include_bytes!("../../artosia-slides/assets/warta/fonts/ArchivoSemiCondensed-500.ttf");
pub const FONT_STRONG: &[u8] = include_bytes!("../../artosia-slides/assets/warta/fonts/ArchivoSemiCondensed-700.ttf");

const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 4 * 1024;
const REQUEST_DEADLINE: Duration = Duration::from_secs(10);
pub const LONG_POLL: Duration = Duration::from_secs(20);
/// A phone counts as paired while it has talked to us this recently (a poll lasts at most 20 s).
const PAIRED_WINDOW: Duration = Duration::from_secs(45);
const MAX_TOKENS: usize = 64;
/// Wrong PINs one phone may type before it waits.
const FAIL_LIMIT: u32 = 5;
/// Wrong PINs of all far phones together: each new connection there is a new phone, so counting them
/// one by one alone would let one guess for ever. Only holders of the control code can use them up.
const FAR_FAIL_LIMIT: u32 = 30;
/// The first wait; each further one is twice as long.
const LOCKOUT: Duration = Duration::from_secs(60);
const LONGEST_LOCKOUT: Duration = Duration::from_secs(15 * 60);
/// Phones whose wrong PINs are remembered at most.
const MOST_GUARDS: usize = 1000;
/// Adds remembered, so one sent again lands once.
const MOST_ADDS: usize = 64;
/// Who a far phone is, told by `relay.rs`; believed only from this computer itself.
pub const GUEST_HEADER: &str = "x-artosia-guest";
/// Room for the pews' waiting phones (`follow.rs`) and always some more for the phones in control.
pub const MAX_CONNECTIONS: usize = 400;

pub struct Shared {
    pub pin: String,
    pub on_command: Box<dyn Fn(RemoteCommand) + Send + Sync>,
    pub inner: Mutex<Inner>,
    pub changed: Condvar,
}

/// A paired phone.
pub struct Phone {
    pub seen: Instant,
    pub level: Level,
    pub id: u32,
    pub agent: String,
}

/// Whose wrong PINs are counted together.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Caller {
    Address(IpAddr),
    Guest(String),
    AllGuests,
}

impl Caller {
    fn limit(&self) -> u32 {
        if *self == Caller::AllGuests { FAR_FAIL_LIMIT } else { FAIL_LIMIT }
    }
}

/// Wrong PINs counted, and the wait after too many.
#[derive(Default)]
struct Guard {
    failures: u32,
    waits: u32,
    locked_until: Option<Instant>,
}

impl Guard {
    fn failed(&mut self, now: Instant, limit: u32) {
        self.failures += 1;
        if self.failures >= limit {
            self.failures = 0;
            self.locked_until = Some(now + LOCKOUT.saturating_mul(1 << self.waits.min(10)).min(LONGEST_LOCKOUT));
            self.waits += 1;
        }
    }
}

/// Each phone's own wrong PINs, the first PIN's and the second's apart: one that guesses waits, and
/// keeps nobody else out.
#[derive(Default)]
pub struct Guards(HashMap<(Caller, bool), Guard>);

impl Guards {
    fn locked(&self, callers: &[Caller], second: bool, now: Instant) -> bool {
        callers.iter().any(|caller| self.0.get(&(caller.clone(), second)).and_then(|guard| guard.locked_until).is_some_and(|until| now < until))
    }

    fn failed(&mut self, callers: &[Caller], second: bool, now: Instant) {
        if self.0.len() >= MOST_GUARDS {
            self.0.retain(|_, guard| guard.locked_until.is_some_and(|until| now < until));
        }
        for caller in callers {
            self.0.entry((caller.clone(), second)).or_default().failed(now, caller.limit());
        }
    }

    fn passed(&mut self, callers: &[Caller], second: bool) {
        for caller in callers {
            self.0.remove(&(caller.clone(), second));
        }
    }
}

/// An open connection, and whether its question has arrived.
pub struct Conn {
    pub stream: TcpStream,
    pub asked: bool,
}

pub struct Inner {
    pub state: RemoteState,
    pub version: u64,
    pub tokens: HashMap<String, Phone>,
    pub guards: Guards,
    /// The marks of the newest adds.
    pub adds: VecDeque<String>,
    pub edit_pin: Option<String>,
    pub follow: crate::follow::Follow,
    pub next_phone: u32,
    pub shutdown: bool,
    pub conns: HashMap<u64, Conn>,
    pub next_conn: u64,
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
    auth: Option<String>,
    agent: String,
    host: Option<String>,
    origin: Option<String>,
    guest: Option<String>,
    body: Vec<u8>,
}

impl Request {
    /// Whether the page that asks is this server's own. A web site that points its own name at this
    /// computer (DNS rebinding) is stopped by the name: a phone is given a number, and no site on the
    /// internet can be called by a number of the church's network, `localhost` or a name with no dot.
    /// A site that only sends something here is stopped by its origin.
    fn is_ours(&self) -> bool {
        let Some(host) = self.host.as_deref() else { return true };
        let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
        let known = name.parse::<Ipv4Addr>().is_ok() || !name.contains('.');
        known && self.origin.as_deref().is_none_or(|origin| origin.strip_prefix("http://") == Some(host))
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let start = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(p) = find(&buf, b"\r\n\r\n") {
            break p;
        }
        if buf.len() > MAX_HEAD || start.elapsed() > REQUEST_DEADLINE {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..head_end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let target = first.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut auth = None;
    let mut agent = String::new();
    let (mut host, mut origin, mut guest) = (None, None, None);
    let mut len = 0usize;
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "authorization" => auth = v.strip_prefix("Bearer ").map(|t| t.trim().to_string()),
            "content-length" => len = v.parse().ok()?,
            "user-agent" => agent = v.to_string(),
            "host" => host = Some(v.to_string()),
            "origin" => origin = Some(v.to_string()),
            GUEST_HEADER => guest = Some(v.to_string()),
            _ => {}
        }
    }
    if len > MAX_BODY {
        return None;
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        if start.elapsed() > REQUEST_DEADLINE {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    Some(Request { method, path: path.to_string(), query: query.to_string(), auth, agent, host, origin, guest, body })
}

fn respond(stream: &mut TcpStream, status: u16, ctype: &str, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        409 => "Conflict",
        404 => "Not Found",
        405 => "Method Not Allowed",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Error",
    };
    // Only the fonts stay on the phone: a page kept from an older version would speak to a newer computer.
    let keep = if ctype == "font/ttf" { "max-age=604800" } else { "no-store" };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: {keep}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn json_reply(stream: &mut TcpStream, status: u16, v: &Value) {
    respond(stream, status, "application/json", v.to_string().as_bytes());
}

fn now_secs() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn state_json(s: &RemoteState, version: u64, phone: u32, level: Level) -> Value {
    let mut out = base_json(s, version);
    let answer = s.answer_of(phone);
    let hits: &[crate::RemoteHit] = answer.map_or(&[], |answer| answer.hits.as_slice());
    out["hits"] = json!(hits.iter().map(|x| json!({"id": x.id, "title": x.title, "detail": x.detail, "kind": x.kind})).collect::<Vec<_>>());
    out["hits_for"] = json!(answer.map_or("", |answer| answer.query.as_str()));
    out["level"] = json!(level.code());
    if level == Level::Edit {
        out["cards"] = json!(s.cards.iter().map(|c| json!({"id": c.id, "title": c.title, "body": c.body, "body_editable": c.body_editable, "kind": c.kind, "rev": c.rev()})).collect::<Vec<_>>());
        out["people"] = json!(s.people.iter().map(|p| json!({"id": p.id, "name": p.name, "day": p.day, "month": p.month, "next": p.next, "rev": p.rev()})).collect::<Vec<_>>());
        out["events"] = json!(s.events.iter().map(|e| json!({"id": e.id, "original": e.original, "name": e.name, "date": e.date, "start": e.start, "end": e.end, "repeats": e.repeats, "rev": e.rev()})).collect::<Vec<_>>());
        out["live_card"] = json!(s.live_card);
        out["locked"] = json!(s.locked);
    }
    out
}

fn base_json(s: &RemoteState, version: u64) -> Value {
    json!({
        "version": version,
        "now": now_secs(),
        "title": s.item_title,
        "slides": s.slides.iter().map(|x| json!({"label": x.label, "text": x.text, "more": x.more})).collect::<Vec<_>>(),
        "live": s.live_index,
        "next_title": s.next_title,
        "hidden": s.text_hidden,
        "black": s.black,
        "off": s.off,
        "logo": s.logo_on,
        "logo_ready": s.logo_ready,
        "plan": s.plan.iter().map(|x| json!({"id": x.id, "title": x.title, "kind": x.kind, "live": x.live})).collect::<Vec<_>>(),
        "sections": s.sections.iter().map(|x| json!({"label": x.label, "short": x.short, "group": x.group, "slide": x.slide})).collect::<Vec<_>>(),
        "languages": s.languages.iter().map(|x| json!({"code": x.code, "name": x.name})).collect::<Vec<_>>(),
        "only_language": s.only_language,
        "message": s.message,
        "countdown_ends_at": s.countdown_ends_at,
    })
}

pub fn random_token() -> String {
    let mut b = [0u8; 16];
    // A failure here would hand out a guessable token, so fall back to refusing to pair.
    if getrandom::fill(&mut b).is_err() {
        return String::new();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The bearer token's phone, by its number and level, when it is known; marks it seen.
fn authorize(shared: &Shared, req: &Request) -> Option<(u32, Level)> {
    let t = req.auth.as_ref()?;
    let mut g = shared.lock();
    let phone = g.tokens.get_mut(t)?;
    phone.seen = Instant::now();
    Some((phone.id, phone.level))
}

/// "iPhone", "iPad", "Android" or nothing, from what the phone's browser calls itself. An iPad says
/// Macintosh, which has no touch screen.
fn agent_name(agent: &str, touch: bool) -> String {
    if touch && agent.contains("Macintosh") {
        return "iPad".to_string();
    }
    ["iPhone", "iPad", "Android"].iter().find(|name| agent.contains(**name)).map(|name| (*name).to_string()).unwrap_or_default()
}

fn pair(shared: &Shared, stream: &mut TcpStream, req: &Request, callers: &[Caller]) {
    let body = serde_json::from_slice::<Value>(&req.body).ok();
    let pin = body.as_ref().and_then(|v| v.get("pin").and_then(Value::as_str)).unwrap_or_default().to_string();
    // The second PIN is typed on purpose (`edit: true`), so its tries are counted apart.
    let flag = |name: &str| body.as_ref().and_then(|v| v.get(name).and_then(Value::as_bool)).unwrap_or(false);
    let (second, touch) = (flag("edit"), flag("touch"));
    let mut g = shared.lock();
    let now = Instant::now();
    if g.guards.locked(callers, second, now) {
        drop(g);
        return json_reply(stream, 429, &json!({"error": "locked"}));
    }
    let right = if second { g.edit_pin.as_deref() == Some(pin.as_str()) } else { pin == shared.pin };
    if !right {
        g.guards.failed(callers, second, now);
        drop(g);
        return json_reply(stream, 403, &json!({"error": "wrong pin"}));
    }
    let token = random_token();
    if token.is_empty() {
        drop(g);
        return json_reply(stream, 503, &json!({"error": "no randomness"}));
    }
    g.guards.passed(callers, second);
    if g.tokens.len() >= MAX_TOKENS
        && let Some(oldest) = g.tokens.iter().min_by_key(|(_, p)| p.seen).map(|(k, _)| k.clone())
    {
        g.tokens.remove(&oldest);
    }
    g.next_phone += 1;
    let level = if second { Level::Edit } else { Level::Control };
    let id = g.next_phone;
    g.tokens.insert(token.clone(), Phone { seen: now, level, id, agent: agent_name(&req.agent, touch) });
    drop(g);
    json_reply(stream, 200, &json!({"token": token, "level": level.code()}));
}

fn long_poll(shared: &Shared, stream: &mut TcpStream, req: &Request) {
    let since = req
        .query
        .split('&')
        .find_map(|kv| kv.strip_prefix("since="))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let deadline = Instant::now() + LONG_POLL;
    let mut g = shared.lock();
    while g.version == since && !g.shutdown {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        g = shared.changed.wait_timeout(g, left).unwrap_or_else(PoisonError::into_inner).0;
    }
    // A phone let go of while it waited (the oldest of too many) is told so.
    let Some(phone) = req.auth.as_ref().and_then(|t| g.tokens.get_mut(t)) else {
        drop(g);
        return json_reply(stream, 401, &json!({"error": "not paired"}));
    };
    phone.seen = Instant::now();
    let (id, level) = (phone.id, phone.level);
    let body = state_json(&g.state, g.version, id, level);
    drop(g);
    json_reply(stream, 200, &body);
}

/// Longest search text accepted, in characters.
pub const MAX_SEARCH_CHARS: usize = 100;
/// Longest message to the room, in characters.
pub const MAX_MESSAGE_CHARS: usize = 200;
/// Longest countdown, in minutes.
pub const MAX_COUNTDOWN_MINUTES: u32 = 180;

/// Turns a phone's request body into a command, checking it against the state it last saw.
fn parse_command(body: &[u8], state: &RemoteState, phone: u32) -> Option<RemoteCommand> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let text = |max: usize| -> Option<String> {
        let t = v.get("text")?.as_str()?;
        if t.chars().count() > max {
            return None;
        }
        // One line, no control characters: it ends up on a projector.
        let clean: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        Some(clean.trim().to_string())
    };
    let hit_id = || -> Option<String> {
        let id = v.get("id")?.as_str()?;
        state.answer_of(phone)?.hits.iter().any(|h| h.id == id).then(|| id.to_string())
    };
    // The page says what it wants. One left open since an older version only says "the other way".
    let wanted = |is: bool| v.get("on").and_then(Value::as_bool).unwrap_or(!is);
    match v.get("cmd")?.as_str()? {
        "next" => Some(RemoteCommand::Next),
        "prev" => Some(RemoteCommand::Previous),
        "text" => Some(RemoteCommand::HideText(wanted(state.text_hidden))),
        "black" => Some(RemoteCommand::Black(wanted(state.black))),
        "live" => Some(RemoteCommand::Live(wanted(!state.off))),
        "logo" => Some(RemoteCommand::Logo(wanted(state.logo_on))),
        "goto" => {
            let i = usize::try_from(v.get("index")?.as_u64()?).ok()?;
            (i < state.slides.len()).then_some(RemoteCommand::GoTo(i))
        }
        "plan" => {
            let id = v.get("id")?.as_u64()?;
            state.plan.iter().any(|p| p.id == id && p.kind != "heading").then_some(RemoteCommand::ShowPlanItem(id))
        }
        "language" => match v.get("code")? {
            Value::Null => Some(RemoteCommand::Language(None)),
            code => code.as_str().filter(|code| state.languages.iter().any(|have| have.code == *code)).map(|code| RemoteCommand::Language(Some(code.to_string()))),
        },
        "search" => text(MAX_SEARCH_CHARS).map(|text| RemoteCommand::Search { phone, text }),
        "hit" => hit_id().map(RemoteCommand::ShowHit),
        "add" => hit_id().map(RemoteCommand::AddHit),
        "message" => text(MAX_MESSAGE_CHARS).map(RemoteCommand::Message),
        "countdown" => {
            let m = u32::try_from(v.get("minutes")?.as_u64()?).ok()?;
            (m <= MAX_COUNTDOWN_MINUTES).then_some(RemoteCommand::Countdown(m))
        }
        _ => None,
    }
}

fn command(shared: &Shared, stream: &mut TcpStream, req: &Request, (phone, level): (u32, Level)) {
    if serde_json::from_slice::<Value>(&req.body).ok().is_some_and(|v| v.get("cmd").and_then(Value::as_str) == Some("edit")) {
        return edit(shared, stream, req, level);
    }
    let parsed = {
        let g = shared.lock();
        parse_command(&req.body, &g.state, phone)
    };
    match parsed {
        Some(c) => {
            (shared.on_command)(c);
            respond(stream, 204, "text/plain", b"");
        }
        None => json_reply(stream, 400, &json!({"error": "bad command"})),
    }
}

/// An edit: the level, the limits, the revision and the console's lock are checked against the
/// server's copy, the copy takes the change at once and the computer applies it.
fn edit(shared: &Shared, stream: &mut TcpStream, req: &Request, level: Level) {
    let Ok(body) = serde_json::from_slice::<Value>(&req.body) else { return json_reply(stream, 400, &json!({"error": "bad command"})) };
    let mark = body.get("once").and_then(Value::as_str).filter(|mark| !mark.is_empty() && mark.len() <= 40);
    let taken = {
        let mut g = shared.lock();
        let mut taken = g.state.take_edit(level, &body);
        let adds = matches!(&taken, Ok(Taken::Relay(edit)) if edit.key().is_none());
        if let Some(mark) = mark.filter(|_| adds) {
            if g.adds.iter().any(|had| had == mark) {
                taken = Ok(Taken::Already);
            } else {
                g.adds.push_back(mark.to_string());
                if g.adds.len() > MOST_ADDS {
                    g.adds.pop_front();
                }
            }
        }
        if let Ok(Taken::Relay(edit)) = &taken {
            g.state.apply_edit(edit);
            g.version += 1;
            shared.changed.notify_all();
        }
        taken
    };
    match taken {
        Ok(Taken::Relay(edit)) => {
            (shared.on_command)(RemoteCommand::Edit(edit));
            respond(stream, 204, "text/plain", b"");
        }
        Ok(Taken::Already) => respond(stream, 204, "text/plain", b""),
        Err(Refusal::Bad) => json_reply(stream, 400, &json!({"error": "bad command"})),
        Err(Refusal::Forbidden) => json_reply(stream, 403, &json!({"error": "no edit"})),
        Err(Refusal::Stale(current)) => json_reply(stream, 409, &json!({"error": "stale", "current": current})),
        Err(Refusal::Console) => json_reply(stream, 409, &json!({"error": "console"})),
    }
}

pub fn paired_count(shared: &Shared) -> usize {
    let now = Instant::now();
    shared.lock().tokens.values().filter(|p| now.duration_since(p.seen) < PAIRED_WINDOW).count()
}

pub fn phones(shared: &Shared) -> Vec<PhoneInfo> {
    let now = Instant::now();
    let mut list: Vec<PhoneInfo> = shared
        .lock()
        .tokens
        .values()
        .filter(|p| now.duration_since(p.seen) < PAIRED_WINDOW)
        .map(|p| PhoneInfo { id: p.id, agent: p.agent.clone(), level: p.level, active: true })
        .collect();
    list.sort_by_key(|p| p.id);
    list
}

/// Whose tries these are: the phone's address, or for one that comes through the relay, whose
/// questions this computer itself brings here, its number there.
fn callers(stream: &TcpStream, req: &Request) -> Vec<Caller> {
    let address = stream.peer_addr().map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |peer| peer.ip());
    match &req.guest {
        Some(guest) if address.is_loopback() => vec![Caller::Guest(guest.clone()), Caller::AllGuests],
        _ => vec![Caller::Address(address)],
    }
}

pub fn handle(shared: &Shared, mut stream: TcpStream, conn: u64) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_nodelay(true);
    let Some(req) = read_request(&mut stream) else {
        return respond(&mut stream, 400, "text/plain", b"bad request");
    };
    if let Some(conn) = shared.lock().conns.get_mut(&conn) {
        conn.asked = true;
    }
    if !req.is_ours() {
        return respond(&mut stream, 403, "text/plain", b"another site");
    }
    let phone = if matches!(req.path.as_str(), "/api/state" | "/api/command") { authorize(shared, &req) } else { None };
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/" | "/follow") => respond(&mut stream, 200, "text/html; charset=utf-8", crate::languages::page().as_bytes()),
        ("GET", "/font-500.ttf") => respond(&mut stream, 200, "font/ttf", FONT_WORDS),
        ("GET", "/font-700.ttf") => respond(&mut stream, 200, "font/ttf", FONT_STRONG),
        ("GET", "/api/follow") => {
            let (status, body) = crate::follow::answer(shared, &req.query);
            json_reply(&mut stream, status, &body);
        }
        ("POST", "/api/pair") => {
            let callers = callers(&stream, &req);
            pair(shared, &mut stream, &req, &callers);
        }
        ("GET", "/api/state") if phone.is_some() => long_poll(shared, &mut stream, &req),
        ("POST", "/api/command") if phone.is_some() => command(shared, &mut stream, &req, phone.unwrap_or_default()),
        ("GET", "/api/state") | ("POST", "/api/command") => json_reply(&mut stream, 401, &json!({"error": "not paired"})),
        (_, "/" | "/follow" | "/api/follow" | "/font-500.ttf" | "/font-700.ttf" | "/api/pair" | "/api/state" | "/api/command") => respond(&mut stream, 405, "text/plain", b"method not allowed"),
        _ => respond(&mut stream, 404, "text/plain", b"not found"),
    }
    let _ = stream.shutdown(Shutdown::Both);
}
