#![allow(clippy::unwrap_used)]
use artosia_remote::*;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Seen = Arc<Mutex<Vec<RemoteCommand>>>;

fn start() -> (RemoteServer, Seen) {
    let seen: Seen = Arc::default();
    let s2 = seen.clone();
    let srv = RemoteServer::start(RemoteConfig { port: 0, pin: "4321".into(), local_only: true }, move |c| {
        s2.lock().unwrap().push(c);
    })
    .unwrap();
    (srv, seen)
}

fn http(port: u16, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, String) {
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    http_with(port, method, path, &format!("Host: 127.0.0.1:{port}\r\n{auth}"), body)
}

fn http_with(port: u16, method: &str, path: &str, headers: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let req = format!("{method} {path} HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{body}", body.len());
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status = out[9..12].parse().unwrap();
    let body = out.split_once("\r\n\r\n").map(|x| x.1.to_string()).unwrap_or_default();
    (status, body)
}

fn pair(port: u16) -> String {
    let (st, b) = http(port, "POST", "/api/pair", None, r#"{"pin":"4321"}"#);
    assert_eq!(st, 200);
    serde_json::from_str::<Value>(&b).unwrap()["token"].as_str().unwrap().to_string()
}

fn sample() -> RemoteState {
    RemoteState {
        item_title: "Sample".into(),
        slides: vec![
            RemoteSlide { label: "Verse 1".into(), text: "one".into(), more: vec!["uno".into(), "yi".into()] },
            RemoteSlide { label: "Chorus".into(), text: "two".into(), ..Default::default() },
        ],
        live_index: Some(0),
        ..Default::default()
    }
}

#[test]
fn serves_page() {
    let (srv, _) = start();
    let (st, body) = http(srv.port(), "GET", "/", None, "");
    assert_eq!(st, 200);
    assert!(body.contains("Artosia remote"));
    assert_eq!(http(srv.port(), "GET", "/nope", None, "").0, 404);
}

#[test]
fn pairing_right_and_wrong_pin() {
    let (srv, _) = start();
    assert_eq!(srv.paired_count(), 0);
    let (st, _) = http(srv.port(), "POST", "/api/pair", None, r#"{"pin":"0000"}"#);
    assert_eq!(st, 403);
    assert_eq!(http(srv.port(), "POST", "/api/pair", None, "garbage").0, 403);
    let t = pair(srv.port());
    assert_eq!(t.len(), 32);
    assert_eq!(srv.paired_count(), 1);
}

#[test]
fn a_phone_goes_on_with_the_server_that_took_its_place() {
    let (first, _) = start();
    let token = pair(first.port());
    let phones = first.paired();
    drop(first);
    let (second, _) = start();
    assert_eq!(http(second.port(), "GET", "/api/state?since=0", Some(&token), "").0, 401);
    second.pair_again(phones.clone());
    assert_eq!(http(second.port(), "GET", "/api/state?since=0", Some(&token), "").0, 200);
    pair(second.port());
    assert_eq!(second.paired().iter().map(|phone| phone.id).collect::<Vec<_>>(), [phones[0].id, phones[0].id + 1]);
}

#[test]
fn pin_is_rate_limited() {
    let (srv, _) = start();
    for _ in 0..5 {
        assert_eq!(http(srv.port(), "POST", "/api/pair", None, r#"{"pin":"0000"}"#).0, 403);
    }
    // Locked now: even the right PIN is refused.
    assert_eq!(http(srv.port(), "POST", "/api/pair", None, r#"{"pin":"4321"}"#).0, 429);
}

fn pair_far(port: u16, guest: &str, pin: &str) -> u16 {
    http_with(port, "POST", "/api/pair", &format!("Host: 127.0.0.1:{port}\r\nX-Artosia-Guest: {guest}\r\n"), &json!({"pin": pin}).to_string()).0
}

#[test]
fn a_phone_that_guesses_keeps_no_other_out() {
    let (srv, _) = start();
    let p = srv.port();
    for _ in 0..5 {
        assert_eq!(pair_far(p, "guesser", "0000"), 403);
    }
    assert_eq!(pair_far(p, "guesser", "4321"), 429);
    assert_eq!(pair_far(p, "leader", "4321"), 200);
    assert_eq!(http(p, "POST", "/api/pair", None, r#"{"pin":"4321"}"#).0, 200, "nor one in the building");
}

#[test]
fn a_far_phone_that_comes_back_as_another_is_stopped_all_the_same() {
    let (srv, _) = start();
    let p = srv.port();
    let answers: Vec<u16> = (0..31).map(|n| pair_far(p, &format!("guest-{n}"), "0000")).collect();
    assert!(answers[..30].iter().all(|status| *status == 403), "{answers:?}");
    assert_eq!(answers[30], 429);
    assert_eq!(http(p, "POST", "/api/pair", None, r#"{"pin":"4321"}"#).0, 200, "the building pairs on");
}

#[test]
fn a_page_of_another_site_reaches_nothing() {
    let (srv, seen) = start();
    let p = srv.port();
    srv.set_follow(Some(words("Baris contoh")));
    let status = |method: &str, path: &str, headers: &str| http_with(p, method, path, headers, r#"{"pin":"4321"}"#).0;
    // Its own name pointed at this computer.
    assert_eq!(status("GET", "/api/follow?since=0", &format!("Host: church.example:{p}\r\n")), 403);
    assert_eq!(status("POST", "/api/pair", &format!("Host: church.example:{p}\r\nOrigin: http://church.example:{p}\r\n")), 403);
    // Sent across from where it is.
    for origin in ["https://church.example", "null", "http://192.0.2.9:4780"] {
        assert_eq!(status("POST", "/api/pair", &format!("Host: 127.0.0.1:{p}\r\nOrigin: {origin}\r\n")), 403, "{origin}");
    }
    assert_eq!(srv.paired_count(), 0);
    // The page this server served, by its number or by the computer's name.
    for host in [format!("127.0.0.1:{p}"), format!("localhost:{p}"), format!("church-pc:{p}")] {
        assert_eq!(status("POST", "/api/pair", &format!("Host: {host}\r\nOrigin: http://{host}\r\n")), 200, "{host}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn connections_that_ask_nothing_give_way_to_a_phone_that_does() {
    let (srv, _) = start();
    let p = srv.port();
    let idle: Vec<TcpStream> = (0..420).filter_map(|_| TcpStream::connect(("127.0.0.1", p)).ok()).collect();
    assert!(idle.len() > 400, "{}", idle.len());
    let from = Instant::now();
    pair(p);
    assert!(from.elapsed() < Duration::from_secs(3), "{:?}", from.elapsed());
}

#[test]
fn auth_required() {
    let (srv, seen) = start();
    let p = srv.port();
    assert_eq!(http(p, "GET", "/api/state?since=0", None, "").0, 401);
    assert_eq!(http(p, "GET", "/api/state?since=0", Some("bad"), "").0, 401);
    assert_eq!(http(p, "POST", "/api/command", None, r#"{"cmd":"next"}"#).0, 401);
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn state_versioning() {
    let (srv, _) = start();
    let p = srv.port();
    let t = pair(p);
    let get = |since: u64| -> Value {
        let (st, b) = http(p, "GET", &format!("/api/state?since={since}"), Some(&t), "");
        assert_eq!(st, 200);
        serde_json::from_str(&b).unwrap()
    };
    let ver0 = get(0)["version"].as_u64().unwrap();
    srv.set_state(sample());
    let v1 = get(0);
    assert_eq!(v1["version"].as_u64().unwrap(), ver0 + 1);
    assert_eq!(v1["title"], "Sample");
    assert_eq!(v1["slides"][1]["label"], "Chorus");
    assert_eq!(v1["live"], 0);
    srv.set_state(sample()); // equal: no bump
    assert_eq!(get(0)["version"], v1["version"]);
    let mut s = sample();
    s.black = true;
    srv.set_state(s);
    let v2 = get(0);
    assert_eq!(v2["version"].as_u64().unwrap(), ver0 + 2);
    assert_eq!(v2["black"], true);
}

#[test]
fn long_poll_wakes_on_set_state() {
    let (srv, _) = start();
    let p = srv.port();
    let t = pair(p);
    let ver = serde_json::from_str::<Value>(&http(p, "GET", "/api/state?since=0", Some(&t), "").1).unwrap()["version"].as_u64().unwrap();
    let (tx, rx) = mpsc::channel();
    let t2 = t.clone();
    let h = std::thread::spawn(move || {
        let r = http(p, "GET", &format!("/api/state?since={ver}"), Some(&t2), "");
        tx.send((Instant::now(), r)).unwrap();
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(rx.try_recv().is_err(), "must be held while nothing changed");
    let sent = Instant::now();
    srv.set_state(sample());
    let (at, (st, body)) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(st, 200);
    assert!(at.duration_since(sent) < Duration::from_millis(500));
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["title"], "Sample");
    h.join().unwrap();
}

#[test]
fn commands_reach_callback() {
    let (srv, seen) = start();
    let p = srv.port();
    let t = pair(p);
    srv.set_state(sample());
    for (body, ok) in [
        (json!({"cmd":"next"}), true),
        (json!({"cmd":"prev"}), true),
        (json!({"cmd":"goto","index":1}), true),
        (json!({"cmd":"goto","index":2}), false),
        (json!({"cmd":"text","on":true}), true),
        (json!({"cmd":"black","on":false}), true),
        (json!({"cmd":"black"}), true),
        (json!({"cmd":"explode"}), false),
    ] {
        let (st, _) = http(p, "POST", "/api/command", Some(&t), &body.to_string());
        assert_eq!(st, if ok { 204 } else { 400 }, "{body}");
    }
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            RemoteCommand::Next,
            RemoteCommand::Previous,
            RemoteCommand::GoTo(1),
            RemoteCommand::HideText(true),
            RemoteCommand::Black(false),
            RemoteCommand::Black(true)
        ]
    );
}

#[test]
fn several_phones_at_once() {
    let (srv, seen) = start();
    let p = srv.port();
    let tokens: Vec<String> = (0..4).map(|_| pair(p)).collect();
    assert_eq!(srv.paired_count(), 4);
    let hs: Vec<_> = tokens
        .into_iter()
        .map(|t| std::thread::spawn(move || http(p, "GET", "/api/state?since=1", Some(&t), "").0))
        .collect();
    std::thread::sleep(Duration::from_millis(200));
    srv.set_state(sample());
    for h in hs {
        assert_eq!(h.join().unwrap(), 200);
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn drop_stops_server_even_with_a_held_poll() {
    let (srv, _) = start();
    let p = srv.port();
    let t = pair(p);
    let h = std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
        let req = format!("GET /api/state?since=1 HTTP/1.1\r\nAuthorization: Bearer {t}\r\n\r\n");
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
    });
    std::thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    drop(srv);
    assert!(start.elapsed() < Duration::from_secs(2));
    h.join().unwrap();
    assert!(TcpStream::connect(("127.0.0.1", p)).is_err());
}

#[test]
fn pin_and_qr_shape() {
    for _ in 0..50 {
        let p = new_pin();
        assert_eq!(p.len(), 6);
        assert!(p.chars().all(|c| c.is_ascii_digit()));
    }
    let m = qr_modules("http://192.168.1.20:8080/?pin=1234").unwrap();
    assert!(m.len() >= 21);
    assert!(m.iter().all(|r| r.len() == m.len()));
    assert!(m[0][0] && m[0][6], "finder pattern corner is dark");
    assert!(m.iter().flatten().any(|d| !d));
}

#[test]
fn urls_use_the_port() {
    let (srv, _) = start();
    for u in srv.urls() {
        assert!(u.starts_with("http://") && u.ends_with(&format!(":{}/", srv.port())));
    }
}

/// A test or an example must never make Windows Firewall ask: the server listens on this
/// computer only, so its one address is this computer's and the network is never looked at.
#[test]
fn a_local_server_has_only_this_computers_address() {
    let (srv, _) = start();
    assert_eq!(srv.urls(), vec![format!("http://127.0.0.1:{}/", srv.port())]);
}

fn answer(phone: u32, query: &str, id: &str) -> RemoteAnswer {
    RemoteAnswer { phone, query: query.into(), hits: vec![RemoteHit { id: id.into(), title: "Other".into(), detail: "a line".into(), kind: "song".into() }] }
}

fn rich() -> RemoteState {
    RemoteState {
        item_title: "Sample".into(),
        slides: vec![
            RemoteSlide { label: "Verse 1".into(), text: "one".into(), more: vec!["uno".into(), "yi".into()] },
            RemoteSlide { label: "Chorus".into(), text: "two".into(), ..Default::default() },
        ],
        live_index: Some(0),
        logo_on: true,
        logo_ready: true,
        plan: vec![
            RemotePlanItem { id: 7, title: "Sample".into(), kind: "song".into(), live: true },
            RemotePlanItem { id: 8, title: "Offering".into(), kind: "heading".into(), live: false },
        ],
        sections: vec![
            RemoteSection { label: "Verse 1".into(), short: "V1".into(), group: 0, slide: 0 },
            RemoteSection { label: "Chorus".into(), short: "C".into(), group: 1, slide: 1 },
        ],
        answers: vec![answer(1, "oth", "song:3")],
        message: "Hello".into(),
        countdown_ends_at: Some(1_900_000_000.5),
        ..Default::default()
    }
}

#[test]
fn state_carries_every_new_field() {
    let (srv, _) = start();
    let p = srv.port();
    let t = pair(p);
    srv.set_state(rich());
    let (st, b) = http(p, "GET", "/api/state?since=0", Some(&t), "");
    assert_eq!(st, 200);
    let v: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(v["logo"], true);
    assert_eq!(v["logo_ready"], true);
    // Each shown language's lines travel with the slide, in order; a one-language slide sends none.
    assert_eq!(v["slides"][0], json!({"label": "Verse 1", "text": "one", "more": ["uno", "yi"]}));
    assert_eq!(v["slides"][1]["more"], json!([]));
    assert_eq!(v["plan"][0], json!({"id": 7, "title": "Sample", "kind": "song", "live": true}));
    assert_eq!(v["plan"][1]["kind"], "heading");
    assert_eq!(v["sections"][1], json!({"label": "Chorus", "short": "C", "group": 1, "slide": 1}));
    assert_eq!(v["hits"][0], json!({"id": "song:3", "title": "Other", "detail": "a line", "kind": "song"}));
    assert_eq!(v["hits_for"], "oth");
    assert_eq!(v["message"], "Hello");
    assert_eq!(v["countdown_ends_at"], 1_900_000_000.5);
    assert!(v["now"].as_f64().unwrap() > 1.7e9);
    // No countdown is null, not absent.
    srv.set_state(sample());
    let v: Value = serde_json::from_str(&http(p, "GET", "/api/state?since=0", Some(&t), "").1).unwrap();
    assert!(v["countdown_ends_at"].is_null());
    assert_eq!(v["plan"], json!([]));
}

fn send_all(srv: &RemoteServer, seen: &Seen, cases: Vec<(Value, Option<RemoteCommand>)>) {
    let t = pair(srv.port());
    for (body, want) in cases {
        let before = seen.lock().unwrap().len();
        let (st, _) = http(srv.port(), "POST", "/api/command", Some(&t), &body.to_string());
        let after = seen.lock().unwrap().clone();
        match want {
            Some(c) => {
                assert_eq!(st, 204, "{body}");
                assert_eq!(after.len(), before + 1, "{body}");
                assert_eq!(after[before], c, "{body}");
            }
            None => {
                assert_eq!(st, 400, "{body}");
                assert_eq!(after.len(), before, "{body}");
            }
        }
    }
}

#[test]
fn new_commands_are_validated() {
    let (srv, seen) = start();
    srv.set_state(rich());
    let long_msg = "x".repeat(201);
    let long_search = "y".repeat(101);
    send_all(
        &srv,
        &seen,
        vec![
            (json!({"cmd":"logo"}), Some(RemoteCommand::Logo(false))),
            (json!({"cmd":"live","on":true}), Some(RemoteCommand::Live(true))),
            (json!({"cmd":"plan","id":7}), Some(RemoteCommand::ShowPlanItem(7))),
            (json!({"cmd":"plan","id":8}), None), // a heading cannot be shown
            (json!({"cmd":"plan","id":99}), None),
            (json!({"cmd":"plan","id":"7"}), None),
            (json!({"cmd":"search","text":"  joh 3 "}), Some(RemoteCommand::Search { phone: 1, text: "joh 3".into() })),
            (json!({"cmd":"search","text":""}), Some(RemoteCommand::Search { phone: 1, text: String::new() })),
            (json!({"cmd":"search","text":long_search}), None),
            (json!({"cmd":"search"}), None),
            (json!({"cmd":"hit","id":"song:3"}), Some(RemoteCommand::ShowHit("song:3".into()))),
            (json!({"cmd":"hit","id":"song:4"}), None),
            (json!({"cmd":"add","id":"song:3"}), Some(RemoteCommand::AddHit("song:3".into()))),
            (json!({"cmd":"add","id":"ref:1:1:1:1:1"}), None),
            (json!({"cmd":"message","text":"Hello\nthere"}), Some(RemoteCommand::Message("Hello there".into()))),
            (json!({"cmd":"message","text":""}), Some(RemoteCommand::Message(String::new()))),
            (json!({"cmd":"message","text":long_msg}), None),
            (json!({"cmd":"countdown","minutes":5}), Some(RemoteCommand::Countdown(5))),
            (json!({"cmd":"countdown","minutes":0}), Some(RemoteCommand::Countdown(0))),
            (json!({"cmd":"countdown","minutes":180}), Some(RemoteCommand::Countdown(180))),
            (json!({"cmd":"countdown","minutes":181}), None),
            (json!({"cmd":"countdown","minutes":-1}), None),
            (json!({"cmd":"countdown","minutes":4_294_967_297u64}), None),
        ],
    );
}

#[test]
fn hit_must_be_in_the_last_answer() {
    let (srv, seen) = start();
    srv.set_state(rich());
    let t = pair(srv.port());
    let body = json!({"cmd":"hit","id":"song:3"}).to_string();
    assert_eq!(http(srv.port(), "POST", "/api/command", Some(&t), &body).0, 204);
    // The operator answers another search: the old hit is gone.
    let mut s = rich();
    s.answers = vec![RemoteAnswer { phone: 1, query: "zzz".into(), hits: vec![] }];
    srv.set_state(s);
    assert_eq!(http(srv.port(), "POST", "/api/command", Some(&t), &body).0, 400);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn two_phones_that_search_each_keep_their_own_answer() {
    let (srv, seen) = start();
    let p = srv.port();
    let (one, two) = (pair(p), pair(p));
    srv.set_state(RemoteState { answers: vec![answer(1, "grace", "song:3"), answer(2, "river", "song:4")], ..sample() });
    let (first, second) = (state_of(p, &one), state_of(p, &two));
    assert_eq!((first["hits_for"].as_str(), first["hits"][0]["id"].as_str()), (Some("grace"), Some("song:3")));
    assert_eq!((second["hits_for"].as_str(), second["hits"][0]["id"].as_str()), (Some("river"), Some("song:4")));
    let show = json!({"cmd":"hit","id":"song:3"}).to_string();
    assert_eq!(http(p, "POST", "/api/command", Some(&two), &show).0, 400, "not in that phone's answer");
    assert_eq!(http(p, "POST", "/api/command", Some(&one), &show).0, 204);
    assert_eq!(http(p, "POST", "/api/command", Some(&two), r#"{"cmd":"search","text":"hill"}"#).0, 204);
    assert_eq!(seen.lock().unwrap().last(), Some(&RemoteCommand::Search { phone: 2, text: "hill".into() }));
}

#[test]
fn an_add_sent_again_lands_once_and_another_sheets_add_lands_too() {
    let (srv, seen, _, editor) = two_phones();
    let add = |once: &str| json!({"cmd":"edit","kind":"event","once":once,"name":"Rehearsal","date":"2026-11-16","start":600,"end":660}).to_string();
    for (mark, count) in [("a", 1), ("a", 1), ("b", 2)] {
        assert_eq!(http(srv.port(), "POST", "/api/command", Some(&editor), &add(mark)).0, 204);
        assert_eq!(seen.lock().unwrap().len(), count);
    }
}

#[test]
fn an_ipad_is_told_by_its_touch_screen() {
    let (srv, _) = start();
    let p = srv.port();
    let agent = format!("Host: 127.0.0.1:{p}\r\nUser-Agent: Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari\r\n");
    for touch in [true, false] {
        assert_eq!(http_with(p, "POST", "/api/pair", &agent, &json!({"pin":"4321","touch":touch}).to_string()).0, 200);
    }
    assert_eq!(srv.phones().iter().map(|phone| phone.agent.clone()).collect::<Vec<_>>(), ["iPad", ""]);
}

#[test]
fn new_commands_need_pairing() {
    let (srv, seen) = start();
    srv.set_state(rich());
    for body in [json!({"cmd":"logo"}), json!({"cmd":"message","text":"hi"}), json!({"cmd":"countdown","minutes":1})] {
        assert_eq!(http(srv.port(), "POST", "/api/command", None, &body.to_string()).0, 401);
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn page_is_self_contained_and_in_house_punctuation() {
    let (srv, _) = start();
    let (_, body) = http(srv.port(), "GET", "/", None, "");
    for bad in ["http://", "https://", "//cdn", "<link", "@import", "src=\"http"] {
        assert!(!body.contains(bad), "page mentions {bad}");
    }
    for bad in ['\u{2014}', '\u{2013}', '\u{00b7}'] {
        assert!(!body.contains(bad), "page has {bad:?}");
    }
}

fn editable() -> RemoteState {
    RemoteState {
        cards: vec![RemoteCard { id: 1, title: "Picnic".into(), body: "Bring food".into(), body_editable: true, kind: "plain".into() }],
        people: vec![RemotePerson { id: 4, name: "Sample Alpha".into(), day: 15, month: 11, next: 0 }],
        events: vec![RemoteEvent { id: 7, original: "2026-11-15".into(), name: "Service".into(), date: "2026-11-15".into(), start: 540, end: 600, repeats: true }],
        ..rich()
    }
}

fn pair_with(port: u16, body: Value) -> (u16, Value) {
    let (st, b) = http(port, "POST", "/api/pair", None, &body.to_string());
    (st, serde_json::from_str(&b).unwrap_or(Value::Null))
}

/// A server with a phone that has Control and one the operator gave Edit.
fn two_phones() -> (RemoteServer, Seen, String, String) {
    let (srv, seen) = start();
    srv.set_state(editable());
    let control = pair(srv.port());
    let editor = pair(srv.port());
    let id = srv.phones().iter().map(|p| p.id).max().unwrap();
    assert!(srv.set_level(id, Level::Edit));
    (srv, seen, control, editor)
}

fn state_of(port: u16, token: &str) -> Value {
    serde_json::from_str(&http(port, "GET", "/api/state?since=0", Some(token), "").1).unwrap()
}

#[test]
fn a_new_phone_has_control_and_the_operator_grants_edit_per_phone() {
    let (srv, _, control, editor) = two_phones();
    assert_eq!(state_of(srv.port(), &control)["level"], "control");
    assert_eq!(state_of(srv.port(), &editor)["level"], "edit");
    let levels: Vec<Level> = srv.phones().iter().map(|p| p.level).collect();
    assert_eq!(levels, vec![Level::Control, Level::Edit]);
    assert!(!srv.set_level(99, Level::Edit), "no such phone");
}

#[test]
fn only_an_edit_phone_is_sent_the_editable_rows() {
    let (srv, _, control, editor) = two_phones();
    let c = state_of(srv.port(), &control);
    assert!(c.get("cards").is_none() && c.get("people").is_none() && c.get("events").is_none());
    let e = state_of(srv.port(), &editor);
    assert_eq!(e["cards"][0]["title"], "Picnic");
    assert_eq!(e["people"][0]["name"], "Sample Alpha");
    assert!(e["people"][0].get("year").is_none(), "the year of birth stays on the computer");
    assert_eq!(e["events"][0]["original"], "2026-11-15");
    assert!(e["cards"][0]["rev"].as_u64().unwrap() > 0);
}

#[test]
fn a_control_token_is_refused_every_edit_and_nothing_reaches_the_console() {
    let (srv, seen, control, editor) = two_phones();
    let rev = state_of(srv.port(), &editor)["cards"][0]["rev"].as_u64().unwrap();
    let body = json!({"cmd":"edit","kind":"card","id":1,"rev":rev,"title":"Mine"}).to_string();
    let (st, b) = http(srv.port(), "POST", "/api/command", Some(&control), &body);
    assert_eq!(st, 403);
    assert!(b.contains("no edit"));
    assert!(seen.lock().unwrap().is_empty());
    let (st, _) = http(srv.port(), "POST", "/api/command", None, &body);
    assert_eq!(st, 401);
}

#[test]
fn a_current_edit_reaches_the_console_and_a_stale_one_is_refused_with_the_current_text() {
    let (srv, seen, _, editor) = two_phones();
    let p = srv.port();
    let rev = state_of(p, &editor)["cards"][0]["rev"].as_u64().unwrap();
    let edit = |rev: u64, title: &str| json!({"cmd":"edit","kind":"card","id":1,"rev":rev,"title":title}).to_string();
    assert_eq!(http(p, "POST", "/api/command", Some(&editor), &edit(rev, "Mine")).0, 204);
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert!(matches!(&seen.lock().unwrap()[0], RemoteCommand::Edit(RemoteEdit::Card { id: 1, title: Some(t), .. }) if t == "Mine"));
    // A second phone still holding the old revision is refused at once, before the computer answered.
    let (st, b) = http(p, "POST", "/api/command", Some(&editor), &edit(rev, "Theirs"));
    assert_eq!(st, 409);
    let v: Value = serde_json::from_str(&b).unwrap();
    assert_eq!((v["error"].as_str(), v["current"]["title"].as_str()), (Some("stale"), Some("Mine")));
    assert_eq!(seen.lock().unwrap().len(), 1);
    // The same Done sent again lands once.
    assert_eq!(http(p, "POST", "/api/command", Some(&editor), &edit(rev, "Mine")).0, 204);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn the_console_wins_while_its_editor_holds_the_card() {
    let (srv, seen, _, editor) = two_phones();
    let p = srv.port();
    let mut s = editable();
    s.locked = vec![card_key(1)];
    srv.set_state(s);
    let rev = state_of(p, &editor)["cards"][0]["rev"].as_u64().unwrap();
    let body = json!({"cmd":"edit","kind":"card","id":1,"rev":rev,"title":"Mine"}).to_string();
    let (st, b) = http(p, "POST", "/api/command", Some(&editor), &body);
    assert_eq!(st, 409);
    assert!(b.contains("console"));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn a_birthday_and_an_event_edit_travel_the_command_path() {
    let (srv, seen, _, editor) = two_phones();
    let p = srv.port();
    let s = state_of(p, &editor);
    let (prev, erev) = (s["people"][0]["rev"].as_u64().unwrap(), s["events"][0]["rev"].as_u64().unwrap());
    let person = json!({"cmd":"edit","kind":"person","id":4,"rev":prev,"name":"Sample Beta","day":3,"month":2});
    let event = json!({"cmd":"edit","kind":"event","id":7,"original":"2026-11-15","rev":erev,"name":"Service","date":"2026-11-16","start":600,"end":660});
    assert_eq!(http(p, "POST", "/api/command", Some(&editor), &person.to_string()).0, 204);
    assert_eq!(http(p, "POST", "/api/command", Some(&editor), &event.to_string()).0, 204);
    let got = seen.lock().unwrap().clone();
    assert_eq!(got[0], RemoteCommand::Edit(RemoteEdit::Person { id: 4, rev: prev, name: "Sample Beta".into(), day: 3, month: 2 }));
    assert_eq!(
        got[1],
        RemoteCommand::Edit(RemoteEdit::Event { id: 7, original: "2026-11-15".into(), rev: erev, name: "Service".into(), date: "2026-11-16".into(), start: 600, end: 660 })
    );
    // The phones see the new row at once.
    assert_eq!(state_of(p, &editor)["people"][0]["name"], "Sample Beta");
}

#[test]
fn the_second_pin_grants_edit_and_its_wrong_tries_never_lock_pairing() {
    let (srv, _) = start();
    let p = srv.port();
    // With no second PIN set, no typed PIN is the second one.
    assert_eq!(pair_with(p, json!({"pin":"1111","edit":true})).0, 403);
    srv.set_edit_pin(Some("9876".into()));
    for _ in 0..4 {
        assert_eq!(pair_with(p, json!({"pin":"0000","edit":true})).0, 403);
    }
    assert_eq!(pair_with(p, json!({"pin":"9876","edit":true})).0, 429, "the second PIN is locked after five");
    let (st, v) = pair_with(p, json!({"pin":"4321"}));
    assert_eq!((st, v["level"].as_str()), (200, Some("control")), "pairing is not");
}

#[test]
fn the_second_pin_gives_edit_to_the_phone_that_types_it() {
    let (srv, _) = start();
    srv.set_edit_pin(Some("9876".into()));
    let (st, v) = pair_with(srv.port(), json!({"pin":"9876","edit":true}));
    assert_eq!((st, v["level"].as_str()), (200, Some("edit")));
    assert_eq!(pair_with(srv.port(), json!({"pin":"9876"})).0, 403, "typed as the first PIN it is wrong");
    assert_eq!(srv.phones().iter().map(|p| p.level).collect::<Vec<_>>(), vec![Level::Edit]);
}

#[test]
fn a_restarted_server_knows_no_phone_with_edit() {
    let (srv, _, _, _) = two_phones();
    assert_eq!(srv.phones().len(), 2);
    drop(srv);
    let (srv, _) = start();
    assert!(srv.phones().is_empty(), "Phone switched off and on again resets every level");
}

fn words(text: &str) -> FollowState {
    FollowState {
        title: "Sample song".into(),
        label: "Verse 1".into(),
        voices: vec![FollowVoice { code: "id".into(), name: "Indonesia".into(), text: text.into() }, FollowVoice { code: "en".into(), name: "English".into(), text: "Placeholder".into() }],
    }
}

#[test]
fn the_pews_read_the_words_with_no_pin_and_only_while_the_church_lets_them() {
    let (srv, seen) = start();
    let port = srv.port();
    srv.set_state(rich());
    assert_eq!(http(port, "GET", "/api/follow?since=0", None, "").0, 403, "closed until it is opened");
    srv.set_follow(Some(words("Baris contoh")));
    let (status, body) = http(port, "GET", "/api/follow?since=0&me=7", None, "");
    assert_eq!(status, 200);
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!((v["voices"][0]["text"].as_str(), v["voices"][1]["name"].as_str()), (Some("Baris contoh"), Some("English")));
    // Nothing but the words of the moment leaves the computer, and nothing can be pressed.
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["ask_after", "label", "title", "version", "voices"]);
    assert_eq!(srv.reading(), 1);
    assert_eq!(srv.paired_count(), 0, "reading along pairs nothing");
    assert_eq!(http(port, "POST", "/api/command", None, r#"{"cmd":"next"}"#).0, 401);
    assert_eq!(http(port, "GET", "/api/state?since=0", None, "").0, 401);
    assert!(seen.lock().unwrap().is_empty());
    srv.set_follow(None);
    assert_eq!(http(port, "GET", "/api/follow?since=0", None, "").0, 403);
    assert_eq!(srv.reading(), 0);
}

#[test]
fn a_waiting_reader_gets_the_next_slide_at_once_and_not_the_operators_other_changes() {
    let (srv, _) = start();
    let port = srv.port();
    srv.set_follow(Some(words("satu")));
    let v: Value = serde_json::from_str(&http(port, "GET", "/api/follow?since=0", None, "").1).unwrap();
    let since = v["version"].as_u64().unwrap();
    let wait = std::thread::spawn(move || {
        let from = Instant::now();
        let (_, body) = http(port, "GET", &format!("/api/follow?since={since}"), None, "");
        (from.elapsed(), body)
    });
    std::thread::sleep(Duration::from_millis(150));
    srv.set_state(sample());
    std::thread::sleep(Duration::from_millis(150));
    srv.set_follow(Some(words("dua")));
    let (took, body) = wait.join().unwrap();
    assert!(took >= Duration::from_millis(280) && took < Duration::from_secs(3), "{took:?}");
    assert!(body.contains("dua"));
}

#[test]
fn a_full_church_reads_along_and_the_phone_in_control_still_answers() {
    let (srv, _) = start();
    let port = srv.port();
    srv.set_state(sample());
    let token = pair(port);
    srv.set_follow(Some(words("satu")));
    let since = 1;
    let readers: Vec<_> = (0..330u64).map(|me| std::thread::spawn(move || http(port, "GET", &format!("/api/follow?since={since}&me={me}"), None, "").0)).collect();
    std::thread::sleep(Duration::from_millis(600));
    let from = Instant::now();
    assert_eq!(http(port, "POST", "/api/command", Some(&token), r#"{"cmd":"next"}"#).0, 204);
    assert!(from.elapsed() < Duration::from_secs(1), "{:?}", from.elapsed());
    srv.set_follow(Some(words("dua")));
    let answered = readers.into_iter().filter_map(|reader| reader.join().ok()).filter(|status| *status == 200).count();
    assert_eq!(answered, 330, "the ones that found no room were answered at once");
}

#[test]
fn the_phone_in_control_picks_a_language_the_live_song_has() {
    let (srv, seen) = start();
    let language = |code: &str| RemoteLanguage { code: code.into(), name: code.into() };
    srv.set_state(RemoteState { languages: vec![language("id"), language("en")], only_language: Some("en".into()), ..sample() });
    let token = pair(srv.port());
    let v = state_of(srv.port(), &token);
    assert_eq!((v["languages"][1]["code"].as_str(), v["only_language"].as_str()), (Some("en"), Some("en")));
    send_all(
        &srv,
        &seen,
        vec![
            (json!({"cmd": "language", "code": "id"}), Some(RemoteCommand::Language(Some("id".into())))),
            (json!({"cmd": "language", "code": null}), Some(RemoteCommand::Language(None))),
            (json!({"cmd": "language", "code": "fr"}), None),
            (json!({"cmd": "language"}), None),
        ],
    );
}
