//! What a phone in the pews reads: the words the room sees now, in every language they exist in,
//! and nothing else. No PIN: the page is opened to the whole room on purpose, so it is never sent
//! the plan, what comes next, a search or a name, and it can press nothing.

use crate::server::Shared;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

/// The words in one language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FollowVoice {
    /// The language's tag, or a Bible's short name; what a phone's choice is remembered by.
    pub code: String,
    /// What the button of this language says.
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FollowState {
    pub title: String,
    /// "Verse 1", "John 3:16".
    pub label: String,
    /// The languages, the room's first one first; empty while the room sees no words.
    pub voices: Vec<FollowVoice>,
}

/// Phones whose question waits for the next slide at the same time, a thread each. One more is
/// answered at once and told to ask again in a few seconds, so a full church never keeps the
/// phones that control the service out.
const MOST_WAITING: usize = 300;
const ASK_AGAIN: Duration = Duration::from_secs(3);
/// A phone reads along while it has asked this recently (a question waits at most 20 s).
const READING: Duration = Duration::from_secs(45);
/// Phones remembered at most, so nobody fills the memory with made-up ones.
const MOST_READERS: usize = 2000;

#[derive(Default)]
pub struct Follow {
    /// None while the church has not opened the page.
    pub state: Option<FollowState>,
    pub version: u64,
    waiting: usize,
    readers: HashMap<u64, Instant>,
}

impl Follow {
    /// True when it changed.
    pub fn set(&mut self, state: Option<FollowState>) -> bool {
        if self.state == state {
            return false;
        }
        if state.is_none() {
            self.readers.clear();
        }
        self.state = state;
        self.version += 1;
        true
    }

    fn seen(&mut self, reader: u64) {
        let now = Instant::now();
        if self.readers.len() >= MOST_READERS && !self.readers.contains_key(&reader) {
            self.readers.retain(|_, seen| now.duration_since(*seen) < READING);
            if self.readers.len() >= MOST_READERS {
                return;
            }
        }
        self.readers.insert(reader, now);
    }

    pub fn reading(&self) -> usize {
        let now = Instant::now();
        self.readers.values().filter(|seen| now.duration_since(**seen) < READING).count()
    }
}

/// The words as the page reads them, in the building and far away.
pub fn words_json(state: &FollowState) -> Value {
    json!({"title": state.title, "label": state.label, "voices": state.voices.iter().map(|voice| json!({"code": voice.code, "name": voice.name, "text": voice.text})).collect::<Vec<_>>()})
}

/// The answer to `GET /api/follow?since=<version>&me=<number>`: the status and the body.
pub fn answer(shared: &Shared, query: &str) -> (u16, Value) {
    let number = |name: &str| query.split('&').filter_map(|part| part.split_once('=')).find(|(key, _)| *key == name).and_then(|(_, value)| value.parse::<u64>().ok());
    let since = number("since").unwrap_or(0);
    let deadline = Instant::now() + crate::server::LONG_POLL;
    let mut g = shared.lock();
    if let Some(me) = number("me").filter(|_| g.follow.state.is_some()) {
        g.follow.seen(me);
    }
    let crowded = g.follow.waiting >= MOST_WAITING;
    if !crowded {
        g.follow.waiting += 1;
        while g.follow.version == since && g.follow.state.is_some() && !g.shutdown {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            g = shared.changed.wait_timeout(g, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        g.follow.waiting -= 1;
    }
    let version = g.follow.version;
    match &g.follow.state {
        None => (403, json!({"error": "off"})),
        Some(state) => {
            let mut out = words_json(state);
            out["version"] = json!(version);
            out["ask_after"] = json!(if crowded { ASK_AGAIN.as_secs() } else { 0 });
            (200, out)
        }
    }
}
