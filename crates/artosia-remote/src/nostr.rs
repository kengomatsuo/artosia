//! The way out to phones on other networks: public Nostr relays, free and run by many different people.
//! A relay passes short signed notes to whoever asks for their mark and keeps these ones a few minutes
//! at most (NIP-01's ephemeral kinds). What the notes carry is sealed before it comes here (`relay.rs`).
//!
//! Several relays are held at once and every note goes to each, so one that stops is not missed; the
//! next in the list takes its place.

use std::collections::VecDeque;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use k256::schnorr::SigningKey;
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// Relays that take these notes from anyone, need no account and are not behind Cloudflare, measured
/// 2026-12-31 (docs/remote.md). The phone page is written with the same list. nos.lol is left out: it
/// shuts out an address with 70 phones.
pub const RELAYS: &[&str] = &["wss://relay.nostr.com", "wss://nostr.hifish.org", "wss://relay.snort.social", "wss://nostr.bitcoiner.social", "wss://relay.nostrfeed.com", "wss://nostrelay.circum.space"];
/// Relays held at the same time. A phone holds two of them.
const HELD: usize = 4;
/// A kind nobody else uses, in the range relays pass on and do not keep.
pub const KIND: u32 = 27417;
/// Characters in one note: relays take 64 KB, and a longer text goes in parts.
const PART: usize = 30_000;
/// A line that opens late still sends what is younger than this.
const YOUNG: Duration = Duration::from_secs(30);

type Failure = Box<dyn std::error::Error>;

/// How the way over the internet is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    Opening,
    Open,
    /// No relay could be reached at the last try; the next one follows by itself.
    Lost,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The board every line reads from: a note's place in the order, when it was put up, and its text.
#[derive(Default)]
struct Board {
    next: u64,
    notes: VecDeque<(u64, Instant, Arc<str>)>,
}

pub struct Net {
    hosts: Vec<String>,
    /// The mark whose notes are asked for; None only sends.
    listen: Option<String>,
    signer: SigningKey,
    board: Mutex<Board>,
    /// Each line's relay, by its place in `hosts`, and how it is doing.
    lines: Mutex<Vec<(usize, Reach)>>,
    /// The relays' clock less this computer's, in seconds: they refuse a note a minute off.
    drift: AtomicI64,
    over: AtomicBool,
}

impl Net {
    pub fn new(hosts: &[String], listen: Option<String>) -> Option<Self> {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).ok()?;
        let lines = (0..hosts.len().min(HELD)).map(|at| (at, Reach::Opening)).collect();
        Some(Self { hosts: hosts.to_vec(), listen, signer: SigningKey::from_slice(&secret).ok()?, board: Mutex::default(), lines: Mutex::new(lines), drift: AtomicI64::new(0), over: AtomicBool::new(false) })
    }

    pub fn line_count(&self) -> usize {
        self.hosts.len().min(HELD)
    }

    pub fn reach(&self) -> Reach {
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        if lines.iter().any(|(_, reach)| *reach == Reach::Open) {
            Reach::Open
        } else if lines.iter().all(|(_, reach)| *reach == Reach::Lost) {
            Reach::Lost
        } else {
            Reach::Opening
        }
    }

    pub fn close(&self) {
        self.over.store(true, Ordering::Release);
    }

    fn is_over(&self) -> bool {
        self.over.load(Ordering::Acquire)
    }

    fn now(&self) -> i64 {
        clock() + self.drift.load(Ordering::Relaxed)
    }

    /// Puts sealed text up for whoever asks for `mark`. `from` names whose key it is sealed with.
    pub fn post(&self, mark: &str, from: &str, sealed: &str) {
        let mut id = [0u8; 8];
        if getrandom::fill(&mut id).is_err() {
            return;
        }
        // Sealed text is base64, so any byte is a letter's edge.
        let parts: Vec<&str> = (0..sealed.len()).step_by(PART).filter_map(|at| sealed.get(at..(at + PART).min(sealed.len()))).collect();
        for (at, part) in parts.iter().enumerate() {
            let Some(note) = self.sign(mark, &format!("{from}/{}/{at}/{}/{part}", hex(&id), parts.len())) else { return };
            let mut board = self.board.lock().unwrap_or_else(PoisonError::into_inner);
            let place = board.next;
            board.next += 1;
            board.notes.push_back((place, Instant::now(), note.into()));
            while board.notes.len() > 256 || board.notes.front().is_some_and(|(_, put, _)| put.elapsed() > YOUNG * 2) {
                board.notes.pop_front();
            }
        }
    }

    /// NIP-01: the note's name is the hash of its fields, and the signature is over that name.
    fn sign(&self, mark: &str, content: &str) -> Option<String> {
        let (author, at, tags) = (hex(&self.signer.verifying_key().to_bytes()), self.now(), json!([["x", mark]]));
        let name = digest(&SHA256, json!([0, author, at, KIND, tags, content]).to_string().as_bytes());
        let mut extra = [0u8; 32];
        getrandom::fill(&mut extra).ok()?;
        let signature = self.signer.sign_raw(name.as_ref(), &extra).ok()?;
        Some(json!(["EVENT", {"id": hex(name.as_ref()), "pubkey": author, "created_at": at, "kind": KIND, "tags": tags, "content": content, "sig": hex(&signature.to_bytes())}]).to_string())
    }

    /// The notes from `place` on, and the place after them.
    fn since(&self, place: u64) -> (Vec<Arc<str>>, u64) {
        let board = self.board.lock().unwrap_or_else(PoisonError::into_inner);
        (board.notes.iter().filter(|(at, _, _)| *at >= place).map(|(_, _, note)| note.clone()).collect(), board.next)
    }

    fn first_young(&self) -> u64 {
        let board = self.board.lock().unwrap_or_else(PoisonError::into_inner);
        board.notes.iter().find(|(_, put, _)| put.elapsed() < YOUNG).map_or(board.next, |(at, _, _)| *at)
    }

    fn mark(&self, line: usize, reach: Reach) {
        if let Some(one) = self.lines.lock().unwrap_or_else(PoisonError::into_inner).get_mut(line) {
            one.1 = reach;
        }
    }

    /// Gives the line the next relay no other line holds; the same one again when there is none.
    fn move_on(&self, line: usize) {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let held = lines[line].0;
        if let Some(next) = (1..self.hosts.len()).map(|step| (held + step) % self.hosts.len()).find(|at| lines.iter().all(|(other, _)| other != at)) {
            lines[line].0 = next;
        }
    }

    /// Holds one line until the net is closed. `tick` runs between two looks at the line, `hear` for each note.
    pub fn hold(&self, line: usize, tick: &dyn Fn(), hear: &dyn Fn(&str)) {
        let mut pause = Duration::from_secs(1);
        while !self.is_over() {
            let host = self.hosts[self.lines.lock().unwrap_or_else(PoisonError::into_inner)[line].0].clone();
            let began = Instant::now();
            // An error is the network's or the relay's own: the state says so and the next relay is tried.
            let _ = self.talk(line, &host, tick, hear);
            if self.is_over() {
                return;
            }
            self.mark(line, Reach::Lost);
            self.move_on(line);
            if began.elapsed() > Duration::from_secs(60) {
                pause = Duration::from_secs(1);
            }
            let until = Instant::now() + pause;
            while Instant::now() < until && !self.is_over() {
                std::thread::sleep(Duration::from_millis(200));
            }
            pause = (pause * 2).min(Duration::from_secs(30));
        }
    }

    fn talk(&self, line: usize, host: &str, tick: &dyn Fn(), hear: &dyn Fn(&str)) -> Result<(), Failure> {
        let (mut socket, date) = dial(host)?;
        if let Some(date) = date {
            self.drift.store(date - clock(), Ordering::Relaxed);
        }
        if let Some(mark) = &self.listen {
            socket.send(Message::text(json!(["REQ", "a", {"kinds": [KIND], "#x": [mark], "since": self.now() - 10}]).to_string()))?;
        }
        let mut place = self.first_young();
        self.mark(line, Reach::Open);
        let (mut heard, mut asked, mut refused) = (Instant::now(), Instant::now(), 0);
        loop {
            let over = self.is_over();
            if !over {
                tick();
            }
            let (notes, next) = self.since(place);
            for note in notes {
                socket.send(Message::text(note.to_string()))?;
            }
            place = next;
            if over {
                socket.close(None)?;
                return Ok(());
            }
            // A cable pulled out says nothing: the relay answers this, or the line is taken for dead.
            if asked.elapsed() > Duration::from_secs(20) {
                asked = Instant::now();
                socket.send(Message::Ping(Default::default()))?;
            }
            if heard.elapsed() > Duration::from_secs(50) {
                return Err("the relay went quiet".into());
            }
            let message = match socket.read() {
                Ok(message) => message,
                Err(tungstenite::Error::Io(error)) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
                Err(error) => return Err(error.into()),
            };
            heard = Instant::now();
            let Message::Text(text) = message else { continue };
            let Ok(told) = serde_json::from_str::<Value>(&text) else { continue };
            match told[0].as_str() {
                Some("EVENT") => {
                    if let Some(content) = told[2]["content"].as_str() {
                        hear(content);
                    }
                }
                Some("OK") if told[2] == false => {
                    refused += 1;
                    if refused > 1 {
                        return Err("the relay refuses these notes".into());
                    }
                }
                Some("CLOSED") => return Err("the relay closed the question".into()),
                _ => {}
            }
        }
    }
}

fn clock() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0))
}

type Line = WebSocket<MaybeTlsStream<TcpStream>>;

/// Opens a line, and reads the relay's own clock from its answer: an old computer's may be wrong.
fn dial(host: &str) -> Result<(Line, Option<i64>), Failure> {
    let request = host.into_client_request()?;
    let name = request.uri().host().ok_or("no name in the address")?.to_string();
    let port = request.uri().port_u16().unwrap_or(if host.starts_with("wss") { 443 } else { 80 });
    let wait = Duration::from_secs(8);
    let stream = (name.as_str(), port).to_socket_addrs()?.find_map(|address| TcpStream::connect_timeout(&address, wait).ok()).ok_or("nobody answers")?;
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(wait))?;
    stream.set_nodelay(true)?;
    // Named here, or it depends on what else is in the program; a second time changes nothing.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (socket, answer) = tungstenite::client_tls(request, stream).map_err(|error| error.to_string())?;
    // One thread both listens and speaks, so listening gives way this often.
    let turn = Some(Duration::from_millis(50));
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => stream.set_read_timeout(turn)?,
        MaybeTlsStream::Rustls(stream) => stream.sock.set_read_timeout(turn)?,
        _ => {}
    }
    let date = answer.headers().get("date").and_then(|date| httpdate::parse_http_date(date.to_str().ok()?).ok()).and_then(|date| i64::try_from(date.duration_since(UNIX_EPOCH).ok()?.as_secs()).ok());
    Ok((socket, date))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn net(hosts: usize) -> Net {
        Net::new(&vec!["ws://127.0.0.1:1".to_string(); hosts], None).unwrap()
    }

    #[test]
    fn a_long_text_goes_in_parts_that_make_it_whole_again() {
        let net = net(1);
        let long = "abcd".repeat(PART / 2);
        net.post("m", "", &long);
        let parts: Vec<String> = net.since(0).0.iter().map(|note| serde_json::from_str::<Value>(note).unwrap()[1]["content"].as_str().unwrap().splitn(5, '/').last().unwrap().to_string()).collect();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts.concat(), long);
    }

    #[test]
    fn a_line_moves_to_a_relay_no_other_line_holds() {
        let net = net(6);
        net.move_on(0);
        assert_eq!(net.lines.lock().unwrap()[0].0, 4);
        net.move_on(1);
        assert_eq!(net.lines.lock().unwrap()[1].0, 5);
    }

    #[test]
    fn it_is_lost_only_when_every_line_is() {
        let net = net(2);
        assert_eq!(net.reach(), Reach::Opening);
        net.mark(0, Reach::Lost);
        assert_eq!(net.reach(), Reach::Opening);
        net.mark(1, Reach::Lost);
        assert_eq!(net.reach(), Reach::Lost);
        net.mark(0, Reach::Open);
        assert_eq!(net.reach(), Reach::Open);
    }
}
