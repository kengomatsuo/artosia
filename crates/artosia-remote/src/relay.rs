//! Phones that are not on the church's Wi-Fi: the computer opens one connection out to a small server
//! on the internet (`relay/`), the phones open one to the same room there, and it passes sealed text
//! between them. The code in the address makes both the room's name and the key, and stands after the
//! address's `#`, which a browser never sends, so the server can neither read nor write a word.
//!
//! Two rooms, two codes: the pews' room only carries the words out, and the control room carries a
//! phone's requests to this computer's own server and the answers back, so a phone far away is the
//! same phone with the same PIN, level and limits as one in the building.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use data_encoding::BASE64;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use serde_json::{Value, json};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// Letters and digits nobody mixes up when a code is read out: no I, L, O or U.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 12 letters of 5 bits: 60 bits, stretched below, for a code a person may still type.
pub const CODE_LETTERS: usize = 12;
/// OWASP's count for PBKDF2 with SHA-256; a phone takes a few tenths of a second once.
const ROUNDS: u32 = 600_000;
const SALT: &[u8] = b"artosia relay 1";
/// Requests of far phones answered at the same time.
const MOST_AT_ONCE: usize = 48;

/// What the church's computer keeps to open the same rooms again, so a printed code works next week.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Room {
    pub code: String,
    /// Proves to the relay that this computer opened the room; never in a code.
    pub secret: String,
}

impl Room {
    pub fn new() -> Self {
        let mut bytes = [0u8; CODE_LETTERS];
        if getrandom::fill(&mut bytes).is_err() {
            return Self::default();
        }
        Self { code: bytes.iter().map(|byte| LETTERS[usize::from(byte % 32)] as char).collect(), secret: crate::server::random_token() }
    }

    pub fn is_ready(&self) -> bool {
        self.code.len() == CODE_LETTERS && !self.secret.is_empty()
    }
}

/// A code as it is read out: `ABCD-EFGH-JKMN`.
pub fn grouped(code: &str) -> String {
    code.as_bytes().chunks(4).map(|part| String::from_utf8_lossy(part).into_owned()).collect::<Vec<_>>().join("-")
}

struct Lock {
    room: String,
    key: LessSafeKey,
}

impl Lock {
    fn new(code: &str) -> Option<Self> {
        let mut out = [0u8; 48];
        ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, NonZeroU32::new(ROUNDS)?, SALT, code.as_bytes(), &mut out);
        Some(Self { room: out[..16].iter().map(|byte| format!("{byte:02x}")).collect(), key: LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &out[16..]).ok()?) })
    }

    /// `way` says who sealed it, so a phone's own message can never be handed back to it as the computer's.
    fn seal(&self, way: &str, text: &str) -> Option<String> {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).ok()?;
        let mut data = text.as_bytes().to_vec();
        self.key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(way.as_bytes()), &mut data).ok()?;
        Some(BASE64.encode(&[&nonce[..], &data].concat()))
    }

    fn open(&self, way: &str, sealed: &str) -> Option<String> {
        let mut data = BASE64.decode(sealed.as_bytes()).ok()?;
        if data.len() < 12 {
            return None;
        }
        let nonce: [u8; 12] = data[..12].try_into().ok()?;
        let plain = self.key.open_in_place(Nonce::assume_unique_for_key(nonce), Aad::from(way.as_bytes()), &mut data[12..]).ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }
}

/// How the way over the internet is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    Opening,
    Open,
    /// The relay could not be reached at the last try; the next one follows by itself.
    Lost,
}

struct Shared {
    /// The newest words for the pews, sealed only when they are sent.
    words: Mutex<Option<String>>,
    reach: Mutex<Reach>,
    guests: AtomicUsize,
    over: AtomicBool,
}

/// One room, held open until it is dropped.
pub struct Relay {
    shared: Arc<Shared>,
    code: String,
    thread: Option<JoinHandle<()>>,
}

impl Relay {
    /// `host` is `wss://` and a name. With `port`, far phones' requests are answered by this computer's
    /// own server there; without it the room only carries words out.
    pub fn open(host: &str, room: &Room, port: Option<u16>) -> std::io::Result<Self> {
        let shared = Arc::new(Shared { words: Mutex::new(None), reach: Mutex::new(Reach::Opening), guests: AtomicUsize::new(0), over: AtomicBool::new(false) });
        let (mine, host, own) = (shared.clone(), host.to_string(), room.clone());
        let thread = std::thread::Builder::new().name("remote-relay".into()).spawn(move || run(&mine, &host, &own, port))?;
        Ok(Self { shared, code: room.code.clone(), thread: Some(thread) })
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    /// The words the pews read next. The same words again send nothing.
    pub fn say(&self, words: &crate::FollowState) {
        *self.shared.words.lock().unwrap_or_else(PoisonError::into_inner) = Some(crate::follow::words_json(words).to_string());
    }

    pub fn reach(&self) -> Reach {
        *self.shared.reach.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn guests(&self) -> usize {
        self.shared.guests.load(Ordering::Relaxed)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.shared.over.store(true, Ordering::Release);
        // It may be waiting on a slow network; it sees the mark by itself and is not waited for.
        drop(self.thread.take());
    }
}

/// A far phone that has shown it speaks now and not from a recording: the number it must repeat, and
/// the last of its own counts, which only go up.
struct Guest {
    asked: String,
    last: u64,
}

fn run(shared: &Arc<Shared>, host: &str, room: &Room, port: Option<u16>) {
    let Some(lock) = Lock::new(&room.code).map(Arc::new) else { return };
    let mut pause = Duration::from_secs(1);
    while !shared.over.load(Ordering::Acquire) {
        let began = Instant::now();
        // An error is the network's: the state says it is lost and the loop tries again.
        let _ = hold(shared, host, room, &lock, port);
        shared.guests.store(0, Ordering::Relaxed);
        if shared.over.load(Ordering::Acquire) {
            return;
        }
        *shared.reach.lock().unwrap_or_else(PoisonError::into_inner) = Reach::Lost;
        if began.elapsed() > Duration::from_secs(60) {
            pause = Duration::from_secs(1);
        }
        let until = Instant::now() + pause;
        while Instant::now() < until && !shared.over.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(100));
        }
        pause = (pause * 2).min(Duration::from_secs(20));
    }
}

fn hold(shared: &Arc<Shared>, host: &str, room: &Room, lock: &Arc<Lock>, port: Option<u16>) -> Result<(), Box<tungstenite::Error>> {
    use tungstenite::client::IntoClientRequest;
    let address = format!("{host}/ws/{}{}", lock.room, if port.is_some() { "?two=1" } else { "" });
    let mut request = address.into_client_request().map_err(Box::new)?;
    if let Ok(value) = format!("Bearer {}", room.secret).parse() {
        request.headers_mut().insert("Authorization", value);
    }
    let (mut socket, _) = tungstenite::connect(request).map_err(Box::new)?;
    // The one thread both listens and speaks, so listening gives way this often.
    let turn = Some(Duration::from_millis(40));
    let _ = match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => stream.set_read_timeout(turn),
        MaybeTlsStream::Rustls(stream) => stream.sock.set_read_timeout(turn),
        _ => Ok(()),
    };
    *shared.reach.lock().unwrap_or_else(PoisonError::into_inner) = Reach::Open;
    let (answers, ready): (Sender<(String, String)>, Receiver<(String, String)>) = channel();
    let busy = Arc::new(AtomicUsize::new(0));
    let mut guests: HashMap<String, Guest> = HashMap::new();
    let mut said: Option<String> = None;
    let mut heard = Instant::now();
    let mut asked = Instant::now();
    loop {
        if shared.over.load(Ordering::Acquire) {
            let _ = socket.close(None);
            let _ = socket.flush();
            return Ok(());
        }
        if port.is_none() {
            let words = shared.words.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if words.is_some() && words != said {
                if let Some(sealed) = words.as_deref().and_then(|words| lock.seal("host", words)) {
                    send(&mut socket, &json!({"all": sealed}))?;
                }
                said = words;
            }
        }
        while let Ok((to, sealed)) = ready.try_recv() {
            send(&mut socket, &json!({"to": to, "m": sealed}))?;
        }
        // A cable pulled out says nothing: the relay answers this, or the connection is taken for dead.
        if asked.elapsed() > Duration::from_secs(20) {
            asked = Instant::now();
            socket.send(Message::text("ping")).map_err(Box::new)?;
        }
        if heard.elapsed() > Duration::from_secs(50) {
            return Ok(());
        }
        let message = match socket.read() {
            Ok(message) => message,
            Err(tungstenite::Error::Io(error)) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(error) => return Err(Box::new(error)),
        };
        heard = Instant::now();
        let Message::Text(text) = message else { continue };
        let Ok(told) = serde_json::from_str::<Value>(&text) else { continue };
        if let Some(count) = told["count"].as_u64() {
            shared.guests.store(usize::try_from(count).unwrap_or(0), Ordering::Relaxed);
        }
        if let Some(gone) = told["gone"].as_str() {
            guests.remove(gone);
        }
        let (Some(port), Some(from), Some(sealed)) = (port, told["from"].as_str(), told["m"].as_str()) else { continue };
        let Some(plain) = lock.open("phone", sealed).and_then(|plain| serde_json::from_str::<Value>(&plain).ok()) else { continue };
        if let Some(hello) = plain["hello"].as_str() {
            let guest = Guest { asked: crate::server::random_token(), last: 0 };
            let reply = json!({"hello": hello, "say": guest.asked}).to_string();
            guests.insert(from.to_string(), guest);
            if let Some(sealed) = lock.seal("host", &reply) {
                let _ = answers.send((from.to_string(), sealed));
            }
            continue;
        }
        // A message recorded earlier, or played twice, repeats a number that is spent.
        let count = plain["n"].as_u64().unwrap_or(0);
        let Some(guest) = guests.get_mut(from).filter(|guest| plain["say"].as_str() == Some(&guest.asked) && count > guest.last) else { continue };
        guest.last = count;
        if busy.fetch_add(1, Ordering::AcqRel) >= MOST_AT_ONCE {
            busy.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let (answers, lock, done, to) = (answers.clone(), lock.clone(), busy.clone(), from.to_string());
        let spawned = std::thread::Builder::new().name("remote-far".into()).spawn(move || {
            let (status, body) = ask_own_server(port, &plain, &to).unwrap_or((503, Value::Null));
            if let Some(sealed) = lock.seal("host", &json!({"n": count, "status": status, "body": body}).to_string()) {
                let _ = answers.send((to, sealed));
            }
            done.fetch_sub(1, Ordering::AcqRel);
        });
        if spawned.is_err() {
            busy.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn send(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>, message: &Value) -> Result<(), Box<tungstenite::Error>> {
    socket.send(Message::text(message.to_string())).map_err(Box::new)
}

/// Asks this computer's own server what the far phone asked, so every check has one place. Only the
/// phone page's own questions pass, and nothing in them can start a second request. `guest` is the
/// phone's number at the relay, so its wrong PINs are its own.
fn ask_own_server(port: u16, asked: &Value, guest: &str) -> Option<(u16, Value)> {
    let (method, path) = (asked["method"].as_str()?, asked["path"].as_str()?);
    let known = match path.split_once('?').map_or(path, |(path, _)| path) {
        "/api/pair" | "/api/command" => method == "POST",
        "/api/state" => method == "GET",
        _ => false,
    };
    let clean = |text: &str| text.bytes().all(|byte| byte.is_ascii_graphic());
    let auth = asked["auth"].as_str().unwrap_or_default();
    let agent: String = asked["agent"].as_str().unwrap_or_default().chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(200).collect();
    if !known || !clean(path) || !clean(auth) || !clean(guest) {
        return None;
    }
    let body = asked["body"].as_str().unwrap_or_default();
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_secs(2)).ok()?;
    stream.set_read_timeout(Some(crate::server::LONG_POLL + Duration::from_secs(10))).ok()?;
    let auth = if auth.is_empty() { String::new() } else { format!("Authorization: Bearer {auth}\r\n") };
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{}: {guest}\r\n{auth}User-Agent: {agent}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", crate::server::GUEST_HEADER, body.len()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    Some((head.split(' ').nth(1)?.parse().ok()?, serde_json::from_str(body).unwrap_or(Value::Null)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_opens_with_the_same_code_in_the_same_direction_and_no_other() {
        let lock = Lock::new("0123456789AB").unwrap();
        let sealed = lock.seal("host", "Baris contoh, 示例").unwrap();
        assert_eq!(lock.open("host", &sealed).as_deref(), Some("Baris contoh, 示例"));
        assert_eq!(lock.open("phone", &sealed), None, "a phone's words never pass for the computer's");
        assert_eq!(Lock::new("0123456789AC").unwrap().open("host", &sealed), None);
        assert_ne!(sealed, lock.seal("host", "Baris contoh, 示例").unwrap());
    }

    #[test]
    fn a_far_phone_can_ask_only_what_the_phone_page_asks() {
        for (method, path) in [("GET", "/"), ("GET", "/api/follow"), ("POST", "/api/state"), ("GET", "/api/state\r\nX: 1"), ("GET", "http://example.test/api/state")] {
            assert_eq!(ask_own_server(1, &json!({"method": method, "path": path}), "1"), None, "{method} {path}");
        }
    }

    #[test]
    fn a_new_room_has_a_code_that_can_be_read_out() {
        let room = Room::new();
        assert!(room.is_ready());
        assert!(room.code.bytes().all(|byte| LETTERS.contains(&byte)));
        assert_eq!(grouped("ABCDEFGHJKMN"), "ABCD-EFGH-JKMN");
        assert_ne!(room, Room::new());
    }
}
