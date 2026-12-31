//! Phones that are not on the church's Wi-Fi. The computer and the phones meet at public relays
//! (`nostr.rs`) that pass sealed text on. The code in the address makes the key and the marks the notes
//! are found by, and stands after the address's `#`, which a browser never sends, so no relay can read a word.
//!
//! Two rooms, two codes: the pews' room only carries the words out, and the control room carries a
//! phone's requests to this computer's own server and the answers back, so a phone far away is the
//! same phone with the same PIN, level and limits as one in the building.
//!
//! Everyone in the pews holds the key, so the key alone proves nothing: what the computer says is signed,
//! and the code is made from the signing key, so a phone needs nothing but the code to know it is the
//! computer. A controlling phone agrees on a key of its own first, so no other phone reads its PIN.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use data_encoding::BASE64;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use serde_json::{Value, json};

use crate::nostr::{Net, Reach, hex};

/// Letters and digits nobody mixes up when a code is read out: no I, L, O or U.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 12 letters of 5 bits: 60 bits, stretched below, for a code a person may still type.
pub const CODE_LETTERS: usize = 12;
/// OWASP's count for PBKDF2 with SHA-256; a phone takes a few tenths of a second once.
const ROUNDS: NonZeroU32 = NonZeroU32::new(600_000).unwrap();
const CODE_SALT: &[u8] = b"artosia code 2";
const ROOM_SALT: &[u8] = b"artosia room 2";
const GUEST_INFO: &[u8] = b"artosia guest 2";
/// Requests of far phones answered at the same time, and the phones remembered.
const MOST_AT_ONCE: usize = 48;
const MOST_GUESTS: usize = 64;
/// The words are said again this often, for a phone that has just come and to show the computer is there.
const BEAT: Duration = Duration::from_secs(25);

fn stretch(salt: &[u8], secret: &[u8], out: &mut [u8]) {
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, ROUNDS, salt, secret, out);
}

fn code_of(public: &[u8]) -> String {
    let mut bytes = [0u8; CODE_LETTERS];
    stretch(CODE_SALT, public, &mut bytes);
    bytes.iter().map(|byte| LETTERS[usize::from(byte % 32)] as char).collect()
}

/// What the church's computer keeps to open the same rooms again, so a printed code works next week.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Room {
    pub code: String,
    /// The key this computer signs with, which the code is made from; never in a code.
    pub secret: String,
}

impl Room {
    pub fn new() -> Self {
        let random = SystemRandom::new();
        let Ok(secret) = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random) else { return Self::default() };
        let mut room = Self { code: String::new(), secret: BASE64.encode(secret.as_ref()) };
        if let Some(signer) = room.signer() {
            room.code = code_of(signer.public_key().as_ref());
        }
        room
    }

    fn signer(&self) -> Option<EcdsaKeyPair> {
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &BASE64.decode(self.secret.as_bytes()).ok()?, &SystemRandom::new()).ok()
    }

    pub fn is_ready(&self) -> bool {
        self.code.len() == CODE_LETTERS && self.signer().is_some()
    }
}

/// A code as it is read out: `ABCD-EFGH-JKMN`.
pub fn grouped(code: &str) -> String {
    code.as_bytes().chunks(4).map(|part| String::from_utf8_lossy(part).into_owned()).collect::<Vec<_>>().join("-")
}

/// A key for sealing. `way` says who sealed it, so a phone's own message can never be handed back to it as the computer's.
struct Lock(LessSafeKey);

impl Lock {
    fn new(key: &[u8]) -> Option<Self> {
        Some(Self(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?)))
    }

    fn seal(&self, way: &str, text: &str) -> Option<String> {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).ok()?;
        let mut data = text.as_bytes().to_vec();
        self.0.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(way.as_bytes()), &mut data).ok()?;
        Some(BASE64.encode(&[&nonce[..], &data].concat()))
    }

    fn open(&self, way: &str, sealed: &str) -> Option<String> {
        let mut data = BASE64.decode(sealed.as_bytes()).ok()?;
        if data.len() < 12 {
            return None;
        }
        let nonce: [u8; 12] = data[..12].try_into().ok()?;
        let plain = self.0.open_in_place(Nonce::assume_unique_for_key(nonce), Aad::from(way.as_bytes()), &mut data[12..]).ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }
}

/// What a code opens: the mark the computer speaks under, the one phones speak under, and the key.
struct Place {
    room: String,
    desk: String,
    lock: Lock,
}

impl Place {
    fn new(code: &str) -> Option<Self> {
        let mut out = [0u8; 64];
        stretch(ROOM_SALT, code.as_bytes(), &mut out);
        Some(Self { room: hex(&out[..16]), desk: hex(&out[16..32]), lock: Lock::new(&out[32..])? })
    }
}

/// The key two sides agreed on, for one phone.
fn agreed(own: EphemeralPrivateKey, theirs: &[u8]) -> Option<Lock> {
    struct Len;
    impl ring::hkdf::KeyType for Len {
        fn len(&self) -> usize {
            32
        }
    }
    agree_ephemeral(own, &UnparsedPublicKey::new(&ECDH_P256, theirs), |shared| {
        let mut key = [0u8; 32];
        ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, ROOM_SALT).extract(shared).expand(&[GUEST_INFO], Len).ok()?.fill(&mut key).ok()?;
        Lock::new(&key)
    })
    .ok()?
}

/// A controlling phone: its own key, when it said hello by its own clock, and the last of its counts, which only
/// go up, so a message heard from two relays or played again is answered once.
struct Guest {
    lock: Arc<Lock>,
    hello: u64,
    last: u64,
    seen: Instant,
}

struct Hub {
    place: Place,
    signer: EcdsaKeyPair,
    net: Net,
    words: Arc<Mutex<Option<String>>>,
    /// The words last said and when.
    said: Mutex<Option<(Option<String>, Instant)>>,
    port: Option<u16>,
    guests: Mutex<HashMap<String, Guest>>,
    /// When a phone nobody knows was last asked to say hello again.
    puzzled: Mutex<Option<Instant>>,
    busy: AtomicUsize,
}

impl Hub {
    fn new(hosts: &[String], room: &Room, port: Option<u16>, words: Arc<Mutex<Option<String>>>) -> Option<Self> {
        let place = Place::new(&room.code)?;
        let net = Net::new(hosts, port.map(|_| place.desk.clone()))?;
        Some(Self { place, signer: room.signer()?, net, words, said: Mutex::default(), port, guests: Mutex::default(), puzzled: Mutex::default(), busy: AtomicUsize::new(0) })
    }

    /// Says something as the computer: signed with its time, so nobody else can say it and an old one is known.
    fn tell(&self, mark: &str, body: &Value) {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis());
        let body = format!("{at}.{body}");
        let Ok(signature) = self.signer.sign(&SystemRandom::new(), body.as_bytes()) else { return };
        let signed = json!({"key": BASE64.encode(self.signer.public_key().as_ref()), "sig": BASE64.encode(signature.as_ref()), "body": body}).to_string();
        if let Some(sealed) = self.place.lock.seal("host", &signed) {
            self.net.post(mark, "", &sealed);
        }
    }

    fn tick(&self) {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        if self.port.is_some() {
            // Phones that knew this computer before it was started again say hello anew.
            if said.is_none() {
                *said = Some((None, Instant::now()));
                self.tell(&self.place.room, &json!({"up": true}));
            }
            return;
        }
        let words = self.words.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if words.is_none() || said.as_ref().is_some_and(|(before, at)| *before == words && at.elapsed() < BEAT) {
            return;
        }
        if let Some(told) = words.as_deref().and_then(|words| serde_json::from_str::<Value>(words).ok()) {
            self.tell(&self.place.room, &json!({"words": told}));
        }
        *said = Some((words, Instant::now()));
    }

    fn hear(self: &Arc<Self>, content: &str) {
        let Some(port) = self.port else { return };
        let mut parts = content.splitn(5, '/');
        let (Some(from), Some(_), Some("0"), Some("1"), Some(sealed)) = (parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) else { return };
        if from.is_empty() {
            if let Some(hello) = self.place.lock.open("phone", sealed).and_then(|plain| serde_json::from_str::<Value>(&plain).ok()) {
                self.greet(&hello);
            }
            return;
        }
        let known = self.guests.lock().unwrap_or_else(PoisonError::into_inner).get(from).map(|guest| guest.lock.clone());
        let plain = known.as_ref().and_then(|lock| lock.open("phone", sealed)).and_then(|plain| serde_json::from_str::<Value>(&plain).ok());
        let (Some(lock), Some(plain)) = (known, plain) else {
            // Anyone can write to a relay, so what cannot be read gets an answer only now and then.
            let mut puzzled = self.puzzled.lock().unwrap_or_else(PoisonError::into_inner);
            if is_mark(from) && puzzled.is_none_or(|at| at.elapsed() > Duration::from_millis(500)) {
                *puzzled = Some(Instant::now());
                self.tell(from, &json!({"again": true}));
            }
            return;
        };
        let count = plain["n"].as_u64().unwrap_or(0);
        {
            let mut guests = self.guests.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(guest) = guests.get_mut(from).filter(|guest| count > guest.last) else { return };
            guest.last = count;
            guest.seen = Instant::now();
        }
        if self.busy.fetch_add(1, Ordering::AcqRel) >= MOST_AT_ONCE {
            self.busy.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        let (hub, to) = (self.clone(), from.to_string());
        let spawned = std::thread::Builder::new().name("remote-far".into()).spawn(move || {
            let (status, body) = ask_own_server(port, &plain, &to).unwrap_or((503, Value::Null));
            if let Some(sealed) = lock.seal("host", &json!({"n": count, "status": status, "body": body}).to_string()) {
                hub.net.post(&to, &to, &sealed);
            }
            hub.busy.fetch_sub(1, Ordering::AcqRel);
        });
        if spawned.is_err() {
            self.busy.fetch_sub(1, Ordering::AcqRel);
        }
    }

    /// A phone says who it is and sends its half of a key; it gets the other half, signed with its own beside it.
    fn greet(&self, hello: &Value) {
        let (Some(me), Some(half), Some(at)) = (hello["me"].as_str().filter(|me| is_mark(me)), hello["half"].as_str(), hello["at"].as_u64()) else { return };
        let mut guests = self.guests.lock().unwrap_or_else(PoisonError::into_inner);
        // The same hello came by another relay too, or an old one late.
        if guests.get(me).is_some_and(|guest| guest.hello >= at) {
            return;
        }
        let Ok(own) = EphemeralPrivateKey::generate(&ECDH_P256, &SystemRandom::new()) else { return };
        let Ok(mine) = own.compute_public_key() else { return };
        let Some(lock) = BASE64.decode(half.as_bytes()).ok().and_then(|theirs| agreed(own, &theirs)) else { return };
        if guests.len() >= MOST_GUESTS
            && let Some(oldest) = guests.iter().min_by_key(|(_, guest)| guest.seen).map(|(name, _)| name.clone())
        {
            guests.remove(&oldest);
        }
        guests.insert(me.to_string(), Guest { lock: Arc::new(lock), hello: at, last: 0, seen: Instant::now() });
        drop(guests);
        self.tell(me, &json!({"for": half, "half": BASE64.encode(mine.as_ref())}));
    }
}

fn is_mark(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// One room, held open until it is dropped.
pub struct Relay {
    words: Arc<Mutex<Option<String>>>,
    /// Empty until the key is made, and at once closed when the room was dropped before that.
    hub: Arc<Mutex<Option<Arc<Hub>>>>,
    code: String,
    /// Held by the room alone: the starting thread sees by it that nobody waits any more.
    alive: Arc<()>,
}

impl Relay {
    /// `hosts` are relays, `wss://` and a name. With `port`, far phones' requests are answered by this
    /// computer's own server there; without it the room only carries words out.
    pub fn open(hosts: &[String], room: &Room, port: Option<u16>) -> std::io::Result<Self> {
        let made = Self { words: Arc::default(), hub: Arc::default(), code: room.code.clone(), alive: Arc::new(()) };
        let (hosts, room, words, slot, alive) = (hosts.to_vec(), room.clone(), made.words.clone(), made.hub.clone(), Arc::downgrade(&made.alive));
        std::thread::Builder::new().name("remote-relay".into()).spawn(move || {
            let Some(hub) = Hub::new(&hosts, &room, port, words).map(Arc::new) else { return };
            {
                let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
                if alive.upgrade().is_none() {
                    return;
                }
                *slot = Some(hub.clone());
            }
            for line in 0..hub.net.line_count() {
                let hub = hub.clone();
                // A line that cannot start is one relay fewer.
                let _ = std::thread::Builder::new().name("remote-line".into()).stack_size(512 * 1024).spawn(move || hub.net.hold(line, &|| hub.tick(), &|content| hub.hear(content)));
            }
        })?;
        Ok(made)
    }

    fn hub(&self) -> Option<Arc<Hub>> {
        self.hub.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    /// The words the pews read next. The same words again send nothing.
    pub fn say(&self, words: &crate::FollowState) {
        *self.words.lock().unwrap_or_else(PoisonError::into_inner) = Some(crate::follow::words_json(words).to_string());
    }

    pub fn reach(&self) -> Reach {
        self.hub().map_or(Reach::Opening, |hub| hub.net.reach())
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.alive = Arc::new(());
        // The lines send what is on the board, then close by themselves; a slow network is not waited for.
        if let Some(hub) = self.hub() {
            hub.tell(&hub.place.room, &json!({"bye": true}));
            hub.net.close();
        }
    }
}

/// Asks this computer's own server what the far phone asked, so every check has one place. Only the
/// phone page's own questions pass, and nothing in them can start a second request. `guest` is the
/// phone's own mark, so its wrong PINs are its own.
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
        let place = Place::new("0123456789AB").unwrap();
        let sealed = place.lock.seal("host", "Baris contoh, 示例").unwrap();
        assert_eq!(place.lock.open("host", &sealed).as_deref(), Some("Baris contoh, 示例"));
        assert_eq!(place.lock.open("phone", &sealed), None, "a phone's words never pass for the computer's");
        assert_eq!(Place::new("0123456789AC").unwrap().lock.open("host", &sealed), None);
        assert_ne!(sealed, place.lock.seal("host", "Baris contoh, 示例").unwrap());
    }

    #[test]
    fn two_sides_agree_on_one_key() {
        let random = SystemRandom::new();
        let (a, b) = (EphemeralPrivateKey::generate(&ECDH_P256, &random).unwrap(), EphemeralPrivateKey::generate(&ECDH_P256, &random).unwrap());
        let (half_a, half_b) = (a.compute_public_key().unwrap(), b.compute_public_key().unwrap());
        let (one, two) = (agreed(a, half_b.as_ref()).unwrap(), agreed(b, half_a.as_ref()).unwrap());
        assert_eq!(two.open("host", &one.seal("host", "same").unwrap()).as_deref(), Some("same"));
    }

    #[test]
    fn a_far_phone_can_ask_only_what_the_phone_page_asks() {
        for (method, path) in [("GET", "/"), ("GET", "/api/follow"), ("POST", "/api/state"), ("GET", "/api/state\r\nX: 1"), ("GET", "http://example.test/api/state")] {
            assert_eq!(ask_own_server(1, &json!({"method": method, "path": path}), "1"), None, "{method} {path}");
        }
    }

    #[test]
    fn a_new_room_has_a_code_that_can_be_read_out_and_belongs_to_its_key() {
        let room = Room::new();
        assert!(room.is_ready());
        assert!(room.code.bytes().all(|byte| LETTERS.contains(&byte)));
        assert_eq!(room.code, code_of(room.signer().unwrap().public_key().as_ref()));
        assert_eq!(grouped("ABCDEFGHJKMN"), "ABCD-EFGH-JKMN");
        assert_ne!(room, Room::new());
        assert!(!Room { code: "ABCDEFGHJKMN".into(), secret: "an older one".into() }.is_ready());
    }
}
