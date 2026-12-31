//! Phone remote for Artosia: a small HTTP server on the local network.
//!
//! A phone opens the served page, pairs with a PIN and then follows the live slide over a
//! long-poll (`GET /api/state?since=<version>`). Taps arrive as `POST /api/command`. A phone in the
//! pews opens the same page as `/follow`, with no PIN, and is sent the words of the moment alone
//! (`follow.rs`).

mod edit;
mod follow;
mod languages;
mod net;
mod nostr;
mod relay;
mod server;

pub use edit::{Level, MAX_BODY_CHARS, MAX_NAME_CHARS, MAX_TITLE_CHARS, RemoteCard, RemoteEdit, RemoteEvent, RemotePerson, card_key, event_key, person_key, revision};
pub use follow::{FollowState, FollowVoice};
pub use languages::{page, relay_page};
pub use nostr::{RELAYS, Reach};
pub use relay::{Relay, Room, grouped};
use server::{Conn, Guards, MAX_CONNECTIONS, Shared};
pub use server::{FONT_STRONG, FONT_WORDS};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteSlide {
    pub label: String,
    pub text: String,
    /// The same lines in each further language the slide shows, in the order they are drawn
    /// under `text`; empty for a slide of one language.
    pub more: Vec<String>,
}

/// A language the live song has its words in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteLanguage {
    pub code: String,
    /// Its name in the computer's language.
    pub name: String,
}

/// One line of today's plan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemotePlanItem {
    pub id: u64,
    pub title: String,
    /// "song", "passage", "announcements", "heading", "slides", "video", "audio" or "scene".
    pub kind: String,
    pub live: bool,
}

/// A section of the live item to jump to, such as the chorus.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteSection {
    /// "Verse 1", "Chorus".
    pub label: String,
    /// "V1", "C".
    pub short: String,
    /// Colour family: 0 verse, 1 chorus, 2 bridge, 3 pre-chorus, 4 intro or ending, 5 other.
    pub group: usize,
    /// Index into `slides` of the section's first slide.
    pub slide: usize,
}

/// One search result the phone can show or add to the plan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteHit {
    /// Opaque; sent back in `ShowHit` or `AddHit`.
    pub id: String,
    pub title: String,
    pub detail: String,
    /// "song" or "passage".
    pub kind: String,
}

/// The answer to one phone's last `Search`, and the query it answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteAnswer {
    pub phone: u32,
    pub query: String,
    pub hits: Vec<RemoteHit>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteState {
    pub item_title: String,
    pub slides: Vec<RemoteSlide>,
    pub live_index: Option<usize>,
    pub next_title: String,
    pub text_hidden: bool,
    pub black: bool,
    /// The Live switch is off: the Live list is filled and the room sees none of it.
    pub off: bool,
    /// The logo is showing in place of the slide.
    pub logo_on: bool,
    /// A logo picture is set, so the Logo button can do something.
    pub logo_ready: bool,
    pub plan: Vec<RemotePlanItem>,
    pub sections: Vec<RemoteSection>,
    /// The live song's languages when it shows more than one, and the one shown alone, if any.
    pub languages: Vec<RemoteLanguage>,
    pub only_language: Option<String>,
    /// One for each phone that searched; a phone is sent its own alone.
    pub answers: Vec<RemoteAnswer>,
    /// The message showing to the room; empty when none is.
    pub message: String,
    /// When the countdown ends, in seconds since the Unix epoch; None when none runs.
    pub countdown_ends_at: Option<f64>,
    /// The announcements, birthdays and events of the coming week a phone with the Edit level
    /// may change; sent to no other phone.
    pub cards: Vec<RemoteCard>,
    pub people: Vec<RemotePerson>,
    pub events: Vec<RemoteEvent>,
    /// The card the live slide belongs to, when it is an announcement's.
    pub live_card: Option<i64>,
    /// Keys (`card_key`, `person_key`, `event_key`) the computer's own editor holds with
    /// unsaved changes: a phone's save of one is refused.
    pub locked: Vec<String>,
}

impl RemoteState {
    pub fn answer_of(&self, phone: u32) -> Option<&RemoteAnswer> {
        self.answers.iter().find(|answer| answer.phone == phone)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteCommand {
    Next,
    Previous,
    GoTo(usize),
    HideText(bool),
    Black(bool),
    /// The Live switch: the projector on or off.
    Live(bool),
    Logo(bool),
    /// Show this language of the live song alone; None shows them all again.
    Language(Option<String>),
    /// Show the first slide of a plan item.
    ShowPlanItem(u64),
    /// Ask for songs and passages matching this text; the answer arrives in `RemoteState::answers`.
    Search {
        phone: u32,
        text: String,
    },
    /// Show a search result now, by its `RemoteHit::id`.
    ShowHit(String),
    /// Add a search result to the plan.
    AddHit(String),
    /// Show this message to the room; an empty text hides it.
    Message(String),
    /// Start a countdown of this many minutes; 0 stops it.
    Countdown(u32),
    /// A change from a phone with the Edit level, already checked against its revision.
    Edit(RemoteEdit),
}

/// A paired phone as the Phone dialog lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneInfo {
    pub id: u32,
    /// "iPhone", "Android" or empty when the phone did not say.
    pub agent: String,
    pub level: Level,
    /// It talked to the server in the last 45 seconds.
    pub active: bool,
}

/// A paired phone as a program that died and came back takes it up again. The token lets it in.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Paired {
    pub token: String,
    pub id: u32,
    pub agent: String,
    pub level: Level,
}

pub struct RemoteConfig {
    /// 0 picks a free port.
    pub port: u16,
    pub pin: String,
    /// Listen on this computer only (127.0.0.1), for tests and the example. A program that
    /// listens on the network makes Windows Firewall ask whether to allow it: the example did
    /// so twice on 2026-11-11 and its question sat on the owner's screen for hours.
    pub local_only: bool,
}

/// Dropping the server stops it and joins its threads.
pub struct RemoteServer {
    shared: Arc<Shared>,
    port: u16,
    local_only: bool,
    accept: Option<JoinHandle<()>>,
}

impl RemoteServer {
    /// `on_command` runs on a connection thread, not the caller's: several phones can call it
    /// at the same moment, so it must be quick and thread safe (send into a channel, say).
    pub fn start(config: RemoteConfig, on_command: impl Fn(RemoteCommand) + Send + Sync + 'static) -> io::Result<RemoteServer> {
        let local_only = config.local_only;
        let listener = TcpListener::bind((if local_only { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }, config.port))?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            on_command: Box::new(on_command),
            inner: Mutex::new(server::Inner {
                state: RemoteState::default(),
                version: 1,
                tokens: HashMap::new(),
                pin: config.pin,
                guards: Guards::default(),
                adds: VecDeque::new(),
                follow: follow::Follow::default(),
                next_phone: 0,
                shutdown: false,
                conns: HashMap::new(),
                next_conn: 0,
            }),
            changed: Condvar::new(),
        });
        let s = shared.clone();
        let accept = std::thread::Builder::new().name("remote-accept".into()).spawn(move || accept_loop(listener, s))?;
        Ok(RemoteServer { shared, port, local_only, accept: Some(accept) })
    }

    /// Cheap; does nothing when `state` equals the current one.
    pub fn set_state(&self, state: RemoteState) {
        let mut g = self.shared.lock();
        if g.state == state {
            return;
        }
        g.state = state;
        g.version += 1;
        drop(g);
        self.shared.changed.notify_all();
    }

    /// What the pews read; None closes their page.
    pub fn set_follow(&self, state: Option<FollowState>) {
        if self.shared.lock().follow.set(state) {
            self.shared.changed.notify_all();
        }
    }

    /// The phones reading along now.
    pub fn reading(&self) -> usize {
        self.shared.lock().follow.reading()
    }

    /// Every paired phone, in the order they joined, with its level and whether it is there now.
    pub fn phones(&self) -> Vec<PhoneInfo> {
        server::phones(&self.shared)
    }

    /// Every phone that may come back without a PIN, in the order they paired.
    pub fn paired(&self) -> Vec<Paired> {
        let g = self.shared.lock();
        let mut list: Vec<Paired> = g.tokens.iter().map(|(token, p)| Paired { token: token.clone(), id: p.id, agent: p.agent.clone(), level: p.level }).collect();
        list.sort_by_key(|p| p.id);
        list
    }

    /// Lets the phones of a server that is gone in again, as they were.
    pub fn pair_again(&self, phones: Vec<Paired>) {
        let now = std::time::Instant::now();
        let mut g = self.shared.lock();
        for Paired { token, id, agent, level } in phones {
            g.next_phone = g.next_phone.max(id);
            g.tokens.insert(token, server::Phone { seen: now, level, id, agent });
        }
    }

    /// Gives a phone the level; false when no phone has that id. Its page follows at once.
    pub fn set_level(&self, id: u32, level: Level) -> bool {
        let mut g = self.shared.lock();
        let Some(phone) = g.tokens.values_mut().find(|p| p.id == id) else { return false };
        phone.level = level;
        g.version += 1;
        drop(g);
        self.shared.changed.notify_all();
        true
    }

    /// Takes a phone's pass away; None when no phone has that id. Its page asks for the PIN again.
    pub fn remove(&self, id: u32) -> Option<Paired> {
        let phone = self.paired().into_iter().find(|phone| phone.id == id)?;
        let mut g = self.shared.lock();
        g.tokens.remove(&phone.token);
        g.version += 1;
        drop(g);
        self.shared.changed.notify_all();
        Some(phone)
    }

    /// The PIN new phones pair with from now on; the paired ones stay.
    pub fn set_pin(&self, pin: String) {
        self.shared.lock().pin = pin;
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// One URL per usable IPv4 interface, best guess first. May be empty with no network.
    /// A server that listens on this computer only has one address, this computer's, and
    /// never looks at the network: finding the network's address opens a socket on every
    /// network, and Windows Firewall asks about a program that does.
    pub fn urls(&self) -> Vec<String> {
        let ips = if self.local_only { vec![Ipv4Addr::LOCALHOST] } else { net::lan_ips() };
        ips.into_iter().map(|ip| format!("http://{ip}:{}/", self.port)).collect()
    }

    /// Phones that talked to the server in the last 45 seconds.
    pub fn paired_count(&self) -> usize {
        server::paired_count(&self.shared)
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        {
            let mut g = self.shared.lock();
            g.shutdown = true;
            for conn in g.conns.values() {
                let _ = conn.stream.shutdown(std::net::Shutdown::Both);
            }
        }
        self.shared.changed.notify_all();
        // Wake the blocking accept.
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_secs(1));
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    let mut handles: Vec<JoinHandle<()>> = Vec::new();
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        handles.retain(|h| !h.is_finished());
        let id = {
            let mut g = shared.lock();
            if g.shutdown {
                break;
            }
            if g.conns.len() >= MAX_CONNECTIONS {
                // Someone who opens connections and asks nothing gives way to one who may ask.
                let idle = g.conns.iter().filter(|(_, conn)| !conn.asked).map(|(id, _)| *id).min();
                let Some(idle) = idle.and_then(|id| g.conns.remove(&id)) else { continue }; // dropped: the phone retries
                let _ = idle.stream.shutdown(std::net::Shutdown::Both);
            }
            let Ok(clone) = stream.try_clone() else { continue };
            g.next_conn += 1;
            let id = g.next_conn;
            g.conns.insert(id, Conn { stream: clone, asked: false });
            id
        };
        let s = shared.clone();
        let spawned = std::thread::Builder::new().name("remote-conn".into()).spawn(move || {
            server::handle(&s, stream, id);
            s.lock().conns.remove(&id);
        });
        match spawned {
            Ok(h) => handles.push(h),
            Err(_) => {
                shared.lock().conns.remove(&id);
            }
        }
    }
    for h in handles {
        let _ = h.join();
    }
}

/// Six random digits.
pub fn new_pin() -> String {
    let mut b = [0u8; 4];
    if getrandom::fill(&mut b).is_err() {
        // Clock fallback: still six digits, only used if the OS RNG is unavailable.
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        return format!("{:06}", t % 1_000_000);
    }
    let n = u32::from_le_bytes(b) % 1_000_000;
    format!("{n:06}")
}

/// The QR code for `text` as a square matrix, `true` = dark. No quiet zone is included.
pub fn qr_modules(text: &str) -> Option<Vec<Vec<bool>>> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let w = code.width();
    let flat = code.to_colors();
    Some(flat.chunks(w).map(|row| row.iter().map(|c| *c == qrcode::Color::Dark).collect()).collect())
}
