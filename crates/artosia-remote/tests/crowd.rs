//! A full church on the church's Wi-Fi. In a file of its own, so it runs alone: 330 phones beside the other
//! tests took the time those measure.
#![allow(clippy::unwrap_used)]

use artosia_remote::*;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn ask(port: u16, method: &str, path: &str, token: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    s.write_all(format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    (out[9..12].parse().unwrap(), out.split_once("\r\n\r\n").map(|(_, body)| body.to_string()).unwrap_or_default())
}

fn words(text: &str) -> FollowState {
    FollowState { title: "Sample song".into(), label: "Verse 1".into(), voices: vec![FollowVoice { code: "id".into(), name: "Indonesia".into(), text: text.into() }] }
}

#[test]
fn a_full_church_reads_along_and_the_phone_in_control_still_answers() {
    let srv = RemoteServer::start(RemoteConfig { port: 0, pin: "4321".into(), local_only: true }, |_| {}).unwrap();
    let port = srv.port();
    let paired: serde_json::Value = serde_json::from_str(&ask(port, "POST", "/api/pair", "", r#"{"pin":"4321"}"#).1).unwrap();
    let token = paired["token"].as_str().unwrap().to_string();
    srv.set_follow(Some(words("satu")));
    let since = 1;
    let readers: Vec<_> = (0..330u64).map(|me| std::thread::spawn(move || ask(port, "GET", &format!("/api/follow?since={since}&me={me}"), "", "").0)).collect();
    std::thread::sleep(Duration::from_millis(600));
    let from = Instant::now();
    assert_eq!(ask(port, "POST", "/api/command", &token, r#"{"cmd":"next"}"#).0, 204);
    assert!(from.elapsed() < Duration::from_secs(1), "{:?}", from.elapsed());
    srv.set_follow(Some(words("dua")));
    let answered = readers.into_iter().filter_map(|reader| reader.join().ok()).filter(|status| *status == 200).count();
    assert_eq!(answered, 330, "the ones that found no room were answered at once");
}
