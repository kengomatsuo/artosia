//! The output process: the projector window and the stage window. It listens on a local
//! port for the operator and keeps showing its last state when the operator goes away, so an
//! operator crash never blacks out the room.
//!
//! `artosia-output [--port N] [--audience I] [--stage I] [--stage-window]`. Headless:
//! `--window audience|stage --scene <name> --snap out.png --size 1920x1080 --scale 1`.
//! `--demo-video <file>` starts on sample lyrics over that video, for measuring RAM without
//! an operator; with `ARTOSIA_TRACE` set it prints the playback position every two seconds.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "video")]
mod cameras;
mod demo;
mod displays;
#[cfg(feature = "video")]
mod items;
#[cfg(any(feature = "video", test))]
mod media;
mod placer;
#[cfg(feature = "video")]
mod quality;
#[cfg(feature = "video")]
mod video;
mod warta_data;

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use artosia_core::church_year::Season;
use artosia_core::deck::NoticeKind;
use artosia_slides::audience::{Detail, Media, audience_over};
use artosia_slides::frame::{DisplayInfo, FromOutput, MediaEnd, MediaItem, MediaKind, OutputState, PORT, ToOutput, VideoLimit, decode, encode, trace};
use artosia_slides::look::{Background, NoticeStyle};
use artosia_slides::stage::stage;
use rune::{AppSpec, Color, Cx, El, Image, ImageCache, TextStyle, Tx, Waker, WindowOptions, WindowSpec, col, el, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Audience,
    Stage,
    /// No window: keeps the process and its wake-ups alive while no projector is shown.
    Anchor,
}

/// What both windows and the socket thread share.
struct Shared {
    state: Mutex<OutputState>,
    /// Bumped on every change, so a window knows to redraw.
    version: AtomicU64,
    identify: AtomicBool,
    wakers: Mutex<Vec<Waker>>,
    hello: Mutex<FromOutput>,
    /// The screens now, and the index of the one each window covers.
    layout: Mutex<(Vec<displays::Disp>, Option<usize>, Option<usize>)>,
    cameras: Mutex<Vec<String>>,
    client: Mutex<Option<TcpStream>>,
    /// The frames of the background and of the rundown's video item, drawn over it.
    feeds: artosia_warp::Feeds,
    /// The size and rate of video the person chose.
    limit: Mutex<VideoLimit>,
    /// The item layer is drawn: a video item is playing or has ended on black.
    item_live: AtomicBool,
    /// The video surface holds frames of the current background.
    video_live: AtomicBool,
    /// The video is held back while a window opens (see `placer.rs`).
    quiet: AtomicBool,
    /// Set by a click or Escape on the projector window the operator asked for.
    hide_request: AtomicBool,
    /// The size the audience view last laid out for, in points, and its scale, for the trace.
    last_view: Mutex<(f32, f32, f32)>,
}

/// The corner pin and colour correction of the projector picture, shared with its compositor.
fn warp() -> &'static artosia_warp::WarpHandle {
    static WARP: OnceLock<artosia_warp::WarpHandle> = OnceLock::new();
    WARP.get_or_init(artosia_warp::WarpHandle::default)
}

fn shared() -> &'static Arc<Shared> {
    static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
    SHARED.get_or_init(|| {
        Arc::new(Shared {
            state: Mutex::new(OutputState::default()),
            version: AtomicU64::new(1),
            identify: AtomicBool::new(false),
            wakers: Mutex::new(Vec::new()),
            hello: Mutex::new(FromOutput::Hello { displays: Vec::new(), audience: None, stage: None, video: cfg!(feature = "video"), cameras: Vec::new() }),
            layout: Mutex::new((Vec::new(), None, None)),
            cameras: Mutex::new(Vec::new()),
            client: Mutex::new(None),
            feeds: artosia_warp::Feeds::default(),
            limit: Mutex::new(VideoLimit::default()),
            item_live: AtomicBool::new(false),
            video_live: AtomicBool::new(false),
            quiet: AtomicBool::new(false),
            hide_request: AtomicBool::new(false),
            last_view: Mutex::new((0.0, 0.0, 0.0)),
        })
    })
}

impl Shared {
    fn touch(&self) {
        self.version.fetch_add(1, Ordering::AcqRel);
        if let Ok(wakers) = self.wakers.lock() {
            for wake in wakers.iter() {
                wake();
            }
        }
    }

    fn set_state(&self, state: OutputState) {
        warp().set(state.warp);
        if let Ok(mut current) = self.state.lock() {
            *current = state;
        }
        self.touch();
    }

    fn state(&self) -> OutputState {
        self.state.lock().map(|state| state.clone()).unwrap_or_default()
    }

    /// Tells the operator something, if one is connected.
    fn tell(&self, message: &FromOutput) {
        self.tell_with(message, &[]);
    }

    /// Tells the operator something with bytes after its line, both in one go.
    fn tell_with(&self, message: &FromOutput, bytes: &[u8]) {
        if let Ok(mut client) = self.client.lock()
            && let Some(stream) = client.as_mut()
        {
            // Half a message leaves nothing after it readable, so the operator connects again.
            if stream.write_all(encode(message).as_bytes()).and_then(|()| stream.write_all(bytes)).is_err() {
                let _ = stream.shutdown(std::net::Shutdown::Both);
                *client = None;
            }
        }
    }
}

pub(crate) struct Screen {
    role: Role,
    /// The screen's number as the operator lists it; 0 for an ordinary window.
    number: usize,
    seen: u64,
    tick: u64,
    now: f64,
    images: Option<ImageCache>,
    picture: Option<(String, Image)>,
    logo: Option<(String, Image)>,
    /// The picture of the slide on screen, when it has one.
    slide_picture: Option<(String, Image)>,
    /// The next slide's picture, ready before it is asked for.
    next_picture: Option<(String, Image)>,
    slide_qris: Option<(String, Image)>,
    slide_image2: Option<(String, Image)>,
    /// How many pixels wide the pictures above were decoded for.
    wide: f32,
}

impl Screen {
    fn new(role: Role, number: usize) -> Screen {
        Screen { role, number, seen: 0, tick: 0, now: unix_now(), images: None, picture: None, logo: None, slide_picture: None, next_picture: None, slide_qris: None, slide_image2: None, wide: 0.0 }
    }
}

fn process_start() -> std::time::Instant {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    *START.get_or_init(std::time::Instant::now)
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn flag_value(flag: &str) -> Option<String> {
    let args = rune::extra_args();
    args.iter().position(|arg| arg == flag).and_then(|at| args.get(at + 1)).cloned()
}

fn has_flag(flag: &str) -> bool {
    rune::extra_args().iter().any(|arg| arg == flag)
}

fn setup(s: &mut Screen, waker: Waker) {
    let shared = shared();
    if let Ok(mut wakers) = shared.wakers.lock() {
        wakers.push(waker.clone());
    }
    if s.role == Role::Audience {
        shared.feeds.background.set_waker(waker.clone());
        shared.feeds.item.set_waker(waker.clone());
        warp().add_waker(waker.clone());
        s.images = Some(ImageCache::new(waker));
    }
}

/// A headless snapshot draws once, so it waits for a slide's picture to decode; the projector never blocks.
fn waited(image: &Image) {
    if std::env::args().any(|arg| arg == "--snap") {
        let _ = image.wait();
    }
}

fn poll(s: &mut Screen, _clock: f64, tx: &mut Tx) -> bool {
    let shared = shared();
    placer::tick();
    placer::trace_stats();
    if let Some(after) = flag_value("--demo-panic").and_then(|secs| secs.parse::<u64>().ok())
        && process_start().elapsed().as_secs() >= after
    {
        panic!("--demo-panic: a deliberate panic to test the restart");
    }
    let version = shared.version.load(Ordering::Acquire);
    let state = shared.state();
    rune::text::set_language(Some(state.language.as_str()).filter(|code| !code.is_empty()));
    let now = unix_now();
    // The stage clock shows minutes; a countdown shows seconds.
    let ticking = state.countdown.is_some();
    let tick = if ticking { now.floor() as u64 } else { (now / 60.0).floor() as u64 };
    // A window that is opening is checked often, so the old one closes as soon as it can.
    let wait = if placer::busy() {
        50
    } else if ticking {
        200
    } else {
        2000
    };
    tx.wake_after(std::time::Duration::from_millis(wait));
    // Pictures are decoded for the screen they are on; headless and small windows keep a full HD one.
    let wide = shared.layout.lock().ok().and_then(|layout| layout.1.and_then(|at| layout.0.get(at)).map(|disp| disp.size.0 as f32)).unwrap_or(1920.0).max(1920.0);
    if wide != s.wide {
        s.wide = wide;
        (s.picture, s.logo, s.slide_picture, s.next_picture, s.slide_qris, s.slide_image2) = (None, None, None, None, None, None);
    }
    if let Some(images) = &s.images {
        let wanted = match &state.look.background {
            Background::Image(path) => Some(path.clone()),
            _ => None,
        };
        if s.picture.as_ref().map(|(path, _)| path) != wanted.as_ref() {
            s.picture = wanted.map(|path| {
                let image = images.file(&path, wide, 1.0);
                (path, image)
            });
        }
        let logo = Some(state.logo.clone()).filter(|path| !path.is_empty());
        if s.logo.as_ref().map(|(path, _)| path) != logo.as_ref() {
            s.logo = logo.map(|path| {
                let image = images.file(&path, wide, 1.0);
                (path, image)
            });
        }
        let second = state.slide.as_ref().map(|slide| slide.image2.clone()).filter(|path| !path.is_empty());
        if s.slide_image2.as_ref().map(|(path, _)| path) != second.as_ref() {
            s.slide_image2 = second.map(|path| {
                let image = images.file(&path, wide, 1.0);
                waited(&image);
                (path, image)
            });
        }
        let qris = state.slide.as_ref().map(|slide| slide.qris.clone()).filter(|path| !path.is_empty());
        if s.slide_qris.as_ref().map(|(path, _)| path) != qris.as_ref() {
            s.slide_qris = qris.map(|path| {
                let image = images.file(&path, wide, 1.0);
                waited(&image);
                (path, image)
            });
        }
        let slide = state.slide.as_ref().map(|slide| slide.image.clone()).filter(|path| !path.is_empty());
        if s.slide_picture.as_ref().map(|(path, _)| path) != slide.as_ref() {
            let ready = s.next_picture.take().filter(|(path, _)| Some(path) == slide.as_ref());
            s.slide_picture = ready.or_else(|| {
                slide.map(|path| {
                    let image = images.file(&path, wide, 1.0);
                    waited(&image);
                    (path, image)
                })
            });
        }
        let next = state.stage.next.as_ref().map(|slide| slide.image.clone()).filter(|path| !path.is_empty());
        if s.next_picture.as_ref().map(|(path, _)| path) != next.as_ref() {
            s.next_picture = next.map(|path| {
                let image = images.file(&path, wide, 1.0);
                (path, image)
            });
        }
    }
    // A frame that came while the window rested, or in the light way of drawing, needs a draw.
    let frame = s.role == Role::Audience && (shared.feeds.background.take_wake() | shared.feeds.item.take_wake());
    let changed = frame || version != s.seen || tick != s.tick;
    s.seen = version;
    s.tick = tick;
    s.now = now;
    changed
}

fn identify(number: usize, w: f32, h: f32) -> El {
    let label = if number == 0 { "Window".to_string() } else { number.to_string() };
    col().key("identify").absolute(0.0, 0.0).size(w, h).center().fill(Color::BLACK.alpha(0.86)).child(text(label).font(TextStyle::new((h * 0.5).round(), 800.0)).color(Color::WHITE))
}

fn view(s: &Screen, cx: &mut Cx<Screen>) -> El {
    let shared = shared();
    let mut root = el().key("screen").w_full().h_full().fill(Color::BLACK);
    if s.role == Role::Anchor {
        return root;
    }
    // The window's own laid-out size. Until layout has one, or while it is smaller than a
    // plausible window, only the background is drawn: text laid out for a guessed size is what
    // showed twice too large for one frame.
    let Some([w, h]) = cx.layout_size("screen").filter(|[w, h]| *w >= 16.0 && *h >= 9.0) else {
        trace(|| format!("{:?} view: size not known yet, drawing the background only", s.role));
        return root;
    };
    let state = shared.state();
    if s.role == Role::Audience {
        let scale = cx.env().scale;
        if let Ok(mut last) = shared.last_view.lock()
            && *last != (w, h, scale)
        {
            *last = (w, h, scale);
            trace(|| format!("projector view laid out for {w}x{h} points at scale {scale}"));
        }
    }
    root = match s.role {
        Role::Audience => {
            let video = shared.video_live.load(Ordering::Acquire) && !shared.quiet.load(Ordering::Acquire);
            let media = Media {
                picture: s.picture.as_ref().map(|(_, image)| image.pixels()),
                video: video && state.look.is_moving(),
                logo: s.logo.as_ref().map(|(_, image)| image.pixels()),
                slide: s.slide_picture.as_ref().map(|(_, image)| image.pixels()),
                qris: s.slide_qris.as_ref().map(|(_, image)| image.pixels()),
                photo2: s.slide_image2.as_ref().map(|(_, image)| image.pixels()),
                item: None,
            };
            let item = shared.item_live.load(Ordering::Acquire) && !shared.quiet.load(Ordering::Acquire) && state.media.as_ref().is_some_and(|item| item.kind == MediaKind::Video);
            match demo::sheet(w, h).or_else(|| demo::direct().then(|| demo::through_notice(&state, w, h))) {
                Some(sheet) => root.child(sheet),
                None => root.child(audience_over(&state, w, h, media, item, Detail::Output, s.now).absolute(0.0, 0.0)),
            }
        }
        Role::Stage => root.child(stage(&state, w, h, s.now).absolute(0.0, 0.0)),
        Role::Anchor => root,
    };
    if shared.identify.load(Ordering::Acquire) {
        root = root.child(identify(s.number, w, h));
    }
    // The projector window the operator asked for on a single screen hides on a click.
    if s.role == Role::Audience && s.number == 0 {
        root = root.on_press(|_: &mut Screen| hide_projector_window());
    }
    root
}

/// Asks the placer to hide the projector window, as Escape or a click does.
fn hide_projector_window() {
    shared().hide_request.store(true, Ordering::Release);
    shared().touch();
}

fn on_key(s: &mut Screen, key: &rune::KeyEvent, _tx: &mut Tx) -> bool {
    if s.role == Role::Audience && s.number == 0 && matches!(key.key, rune::Key::Escape) {
        hide_projector_window();
        return true;
    }
    if demo::stepping()
        && let Some(state) = demo::step()
    {
        shared().set_state(state);
        return true;
    }
    false
}

/// Wakes every window, for the threads that cannot name `shared()` in a closure.
fn wake_all() {
    shared().touch();
}

fn apply(message: ToOutput) {
    let shared = shared();
    match message {
        ToOutput::State(state) => {
            trace(|| {
                let slide = state.slide.as_ref().map(|slide| slide.label.clone()).unwrap_or_else(|| "none".to_string());
                format!("state: slide {slide}, black {}, look {}", state.black, state.look.name)
            });
            #[cfg(feature = "video")]
            video::want(match &state.look.background {
                Background::Video(path) => video::Want::File(path.clone()),
                Background::Camera(name) => video::Want::Camera(name.clone()),
                _ => video::Want::Nothing,
            });
            #[cfg(feature = "video")]
            items::want(state.media.clone(), state.music.clone());
            #[cfg(not(feature = "video"))]
            if state.media.is_some() || state.music.is_some() {
                shared.tell(&FromOutput::MediaError("item-none".to_string()));
            }
            #[cfg(not(feature = "video"))]
            if state.look.is_moving() {
                // A kind, worded by the operator in its own language (`why.rs` `media_problem`).
                shared.tell(&FromOutput::MediaError("video-none".to_string()));
            }
            if let Ok(mut limit) = shared.limit.lock() {
                *limit = state.video;
            }
            artosia_slides::feed::set_enhance(state.look.enhance);
            shared.set_state(*state);
        }
        ToOutput::Identify(on) => {
            shared.identify.store(on, Ordering::Release);
            shared.touch();
        }
        ToOutput::Place { audience, stage, stage_window, here, off } => {
            let list = shared.layout.lock().map(|layout| layout.0.clone()).unwrap_or_default();
            trace(|| format!("place: projector {audience:?}, stage {stage:?}, stage window {stage_window}, here {here}, off {off}"));
            let (audience, stage) = displays::named(&list, audience, stage);
            let pins = displays::Pins { audience, stage, stage_window, here, off };
            displays::set_pins(pins, wake_all);
        }
        ToOutput::Quit => {
            trace(|| "asked to quit".to_string());
            std::process::exit(0)
        }
    }
}

/// Serves one operator at a time. The newest connection wins; when it drops, the screens
/// keep their last state and wait for the next one.
///
/// An operator's first line is always a message. Whatever begins otherwise is dropped before
/// it is heard: a web page can make a browser send any text to a port of this computer, but
/// only under a request line of its own.
fn listen(listener: TcpListener) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let _ = stream.set_nodelay(true);
        // An operator that hangs must not hold the video or a window that waits to tell it something.
        let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(1)));
        std::thread::spawn(move || {
            let shared = shared();
            let Ok(reader) = stream.try_clone() else { return };
            let mut lines = BufReader::new(reader).lines().map_while(Result::ok);
            let Some(first) = lines.next().and_then(|line| decode::<ToOutput>(&line)) else {
                trace(|| "a connection that is no operator was dropped".to_string());
                return;
            };
            if let Ok(mut client) = shared.client.lock() {
                *client = Some(stream);
            }
            trace(|| "an operator connected".to_string());
            let hello = shared.hello.lock().map(|hello| hello.clone()).ok();
            if let Some(hello) = hello {
                shared.tell(&hello);
            }
            #[cfg(feature = "video")]
            video::operator_connected(true);
            apply(first);
            for message in lines.filter_map(|line| decode::<ToOutput>(&line)) {
                apply(message);
            }
            #[cfg(feature = "video")]
            video::operator_connected(false);
        });
    }
}

type Scene = (&'static str, fn(&mut Screen));

const SCENES: &[Scene] = &[
    ("steps", |_| shared().set_state(demo::step().unwrap_or_default())),
    ("lyrics", |_| shared().set_state(demo::lyrics())),
    ("lyrics-two-languages", |_| shared().set_state(demo::two_languages())),
    ("languages-two", |_| shared().set_state(demo::languages(&["id", "en"], "Midnight", false))),
    ("languages-three", |_| shared().set_state(demo::languages(&["id", "en", "zh-Hans"], "Midnight", false))),
    ("languages-three-light", |_| shared().set_state(demo::languages(&["id", "en", "zh-Hans"], "Paper", false))),
    ("languages-split", |_| shared().set_state(demo::languages(&["id", "en", "zh-Hans"], "Midnight", true))),
    ("languages-one", |_| shared().set_state(demo::languages(&["id"], "Midnight", false))),
    ("scripture", |_| shared().set_state(demo::scripture())),
    // The chorus over each live background (LIVEBG1).
    ("live-flow", |_| shared().set_state(demo::live("flow"))),
    ("live-aurora", |_| shared().set_state(demo::live("aurora"))),
    ("live-ink", |_| shared().set_state(demo::live("ink"))),
    ("live-sea", |_| shared().set_state(demo::live("sea"))),
    ("live-glass", |_| shared().set_state(demo::live("glass"))),
    ("live-lava", |_| shared().set_state(demo::live("lava"))),
    ("live-stars", |_| shared().set_state(demo::live("stars"))),
    ("live-kaleidoscope", |_| shared().set_state(demo::live("kaleidoscope"))),
    ("announcement", |_| shared().set_state(demo::announcement())),
    // The state in the JSON file `--state-file` names, as `examples/notice_matrix.rs` writes it.
    ("state-file", |_| shared().set_state(flag_value("--state-file").and_then(|path| std::fs::read_to_string(path).ok()).and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default())),
    // A poster style's schedule card in a season's colourway, drawing that season's mark.
    ("season-mark-serif-christmas", |_| shared().set_state(demo::season_scene(NoticeStyle::SerifItalic, Season::Christmas))),
    ("season-mark-serif-easter", |_| shared().set_state(demo::season_scene(NoticeStyle::SerifItalic, Season::Easter))),
    ("season-mark-neon-christmas", |_| shared().set_state(demo::season_scene(NoticeStyle::Neon, Season::Christmas))),
    ("season-mark-neon-easter", |_| shared().set_state(demo::season_scene(NoticeStyle::Neon, Season::Easter))),
    ("season-mark-liturgy-christmas", |_| shared().set_state(demo::season_scene(NoticeStyle::Liturgy, Season::Christmas))),
    ("season-mark-liturgy-easter", |_| shared().set_state(demo::season_scene(NoticeStyle::Liturgy, Season::Easter))),
    ("season-mark-warm-christmas", |_| shared().set_state(demo::season_scene(NoticeStyle::Warm, Season::Christmas))),
    ("season-mark-warm-easter", |_| shared().set_state(demo::season_scene(NoticeStyle::Warm, Season::Easter))),
    ("season-mark-greige-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Greige, Season::Advent))),
    ("season-mark-pill-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Pill, Season::Advent))),
    ("season-mark-split-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Split, Season::Advent))),
    ("season-mark-simple-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Simple, Season::Advent))),
    ("season-mark-diagonal-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Diagonal, Season::Advent))),
    ("season-mark-glass-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Glass, Season::Advent))),
    ("season-mark-block-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Block, Season::Advent))),
    ("season-mark-glow-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Glow, Season::Advent))),
    ("season-mark-magazine-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Magazine, Season::Advent))),
    ("season-mark-figures-advent", |_| shared().set_state(demo::season_scene(NoticeStyle::Figures, Season::Advent))),
    // The announcement slides in three styles, for the owner to choose from.
    ("notice-hairline-schedule", |_| shared().set_state(demo::notice_scene(NoticeStyle::Hairline, NoticeKind::Schedule))),
    ("notice-hairline-birthdays", |_| shared().set_state(demo::notice_scene(NoticeStyle::Hairline, NoticeKind::Birthdays))),
    ("notice-hairline-money", |_| shared().set_state(demo::notice_scene(NoticeStyle::Hairline, NoticeKind::Money))),
    ("notice-hairline-account", |_| shared().set_state(demo::notice_scene(NoticeStyle::Hairline, NoticeKind::Account))),
    ("notice-hairline-plain", |_| shared().set_state(demo::notice_scene(NoticeStyle::Hairline, NoticeKind::Plain))),
    ("notice-ledger-schedule", |_| shared().set_state(demo::notice_scene(NoticeStyle::Ledger, NoticeKind::Schedule))),
    ("notice-ledger-birthdays", |_| shared().set_state(demo::notice_scene(NoticeStyle::Ledger, NoticeKind::Birthdays))),
    ("notice-ledger-money", |_| shared().set_state(demo::notice_scene(NoticeStyle::Ledger, NoticeKind::Money))),
    ("notice-ledger-account", |_| shared().set_state(demo::notice_scene(NoticeStyle::Ledger, NoticeKind::Account))),
    ("notice-ledger-plain", |_| shared().set_state(demo::notice_scene(NoticeStyle::Ledger, NoticeKind::Plain))),
    ("notice-band-schedule", |_| shared().set_state(demo::notice_scene(NoticeStyle::Band, NoticeKind::Schedule))),
    ("notice-band-birthdays", |_| shared().set_state(demo::notice_scene(NoticeStyle::Band, NoticeKind::Birthdays))),
    ("notice-hairline-birthdays-marked", |_| shared().set_state(demo::notice_marked_scene(NoticeStyle::Hairline))),
    ("notice-ledger-birthdays-marked", |_| shared().set_state(demo::notice_marked_scene(NoticeStyle::Ledger))),
    ("notice-band-birthdays-marked", |_| shared().set_state(demo::notice_marked_scene(NoticeStyle::Band))),
    ("notice-band-money", |_| shared().set_state(demo::notice_scene(NoticeStyle::Band, NoticeKind::Money))),
    ("notice-band-account", |_| shared().set_state(demo::notice_scene(NoticeStyle::Band, NoticeKind::Account))),
    ("notice-band-plain", |_| shared().set_state(demo::notice_scene(NoticeStyle::Band, NoticeKind::Plain))),
    ("notice-style-greige-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Schedule, true))),
    ("notice-style-greige-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Birthdays, true))),
    ("notice-style-greige-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Money, true))),
    ("notice-style-greige-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Account, true))),
    ("notice-style-greige-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Verse, true))),
    ("notice-style-greige-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Plain, true))),
    ("notice-style-greige-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Plain, false))),
    ("notice-style-greige-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Greige, NoticeKind::Account, false))),
    ("notice-style-pill-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Schedule, true))),
    ("notice-style-pill-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Birthdays, true))),
    ("notice-style-pill-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Money, true))),
    ("notice-style-pill-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Account, true))),
    ("notice-style-pill-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Verse, true))),
    ("notice-style-pill-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Plain, true))),
    ("notice-style-pill-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Plain, false))),
    ("notice-style-pill-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Pill, NoticeKind::Account, false))),
    ("notice-style-neon-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Schedule, true))),
    ("notice-style-neon-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Birthdays, true))),
    ("notice-style-neon-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Money, true))),
    ("notice-style-neon-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Account, true))),
    ("notice-style-neon-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Verse, true))),
    ("notice-style-neon-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Plain, true))),
    ("notice-style-neon-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Plain, false))),
    ("notice-style-neon-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Neon, NoticeKind::Account, false))),
    ("notice-style-split-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Schedule, true))),
    ("notice-style-split-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Birthdays, true))),
    ("notice-style-split-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Money, true))),
    ("notice-style-split-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Account, true))),
    ("notice-style-split-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Verse, true))),
    ("notice-style-split-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Plain, true))),
    ("notice-style-split-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Plain, false))),
    ("notice-style-split-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Split, NoticeKind::Account, false))),
    ("notice-style-simple-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Schedule, true))),
    ("notice-style-simple-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Birthdays, true))),
    ("notice-style-simple-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Money, true))),
    ("notice-style-simple-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Account, true))),
    ("notice-style-simple-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Verse, true))),
    ("notice-style-simple-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Plain, true))),
    ("notice-style-simple-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Plain, false))),
    ("notice-style-simple-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Simple, NoticeKind::Account, false))),
    ("notice-style-civic-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Schedule, true))),
    ("notice-style-civic-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Birthdays, true))),
    ("notice-style-civic-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Money, true))),
    ("notice-style-civic-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Account, true))),
    ("notice-style-civic-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Verse, true))),
    ("notice-style-civic-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Plain, true))),
    ("notice-style-civic-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Plain, false))),
    ("notice-style-civic-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::CivicBoard, NoticeKind::Account, false))),
    ("notice-style-block-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Schedule, true))),
    ("notice-style-block-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Birthdays, true))),
    ("notice-style-block-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Money, true))),
    ("notice-style-block-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Account, true))),
    ("notice-style-block-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Verse, true))),
    ("notice-style-block-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Plain, true))),
    ("notice-style-block-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Plain, false))),
    ("notice-style-block-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Block, NoticeKind::Account, false))),
    ("notice-style-liturgy-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Schedule, true))),
    ("notice-style-liturgy-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Birthdays, true))),
    ("notice-style-liturgy-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Money, true))),
    ("notice-style-liturgy-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Account, true))),
    ("notice-style-liturgy-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Verse, true))),
    ("notice-style-liturgy-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Plain, true))),
    ("notice-style-liturgy-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Plain, false))),
    ("notice-style-liturgy-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Liturgy, NoticeKind::Account, false))),
    ("notice-style-figures-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Schedule, true))),
    ("notice-style-figures-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Birthdays, true))),
    ("notice-style-figures-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Money, true))),
    ("notice-style-figures-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Account, true))),
    ("notice-style-figures-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Verse, true))),
    ("notice-style-figures-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Plain, true))),
    ("notice-style-figures-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Plain, false))),
    ("notice-style-figures-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Figures, NoticeKind::Account, false))),
    ("notice-style-diagonal-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Schedule, true))),
    ("notice-style-diagonal-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Birthdays, true))),
    ("notice-style-diagonal-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Money, true))),
    ("notice-style-diagonal-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Account, true))),
    ("notice-style-diagonal-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Verse, true))),
    ("notice-style-diagonal-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Plain, true))),
    ("notice-style-diagonal-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Plain, false))),
    ("notice-style-diagonal-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Diagonal, NoticeKind::Account, false))),
    ("notice-style-glow-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Schedule, true))),
    ("notice-style-glow-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Birthdays, true))),
    ("notice-style-glow-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Money, true))),
    ("notice-style-glow-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Account, true))),
    ("notice-style-glow-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Verse, true))),
    ("notice-style-glow-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Plain, true))),
    ("notice-style-glow-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Plain, false))),
    ("notice-style-glow-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glow, NoticeKind::Account, false))),
    ("notice-style-quiet-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Schedule, true))),
    ("notice-style-quiet-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Birthdays, true))),
    ("notice-style-quiet-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Money, true))),
    ("notice-style-quiet-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Account, true))),
    ("notice-style-quiet-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Verse, true))),
    ("notice-style-quiet-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Plain, true))),
    ("notice-style-quiet-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Plain, false))),
    ("notice-style-quiet-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::QuietTint, NoticeKind::Account, false))),
    ("notice-style-warm-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Schedule, true))),
    ("notice-style-warm-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Birthdays, true))),
    ("notice-style-warm-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Money, true))),
    ("notice-style-warm-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Account, true))),
    ("notice-style-warm-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Verse, true))),
    ("notice-style-warm-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Plain, true))),
    ("notice-style-warm-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Plain, false))),
    ("notice-style-warm-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Warm, NoticeKind::Account, false))),
    ("notice-style-magazine-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Schedule, true))),
    ("notice-style-magazine-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Birthdays, true))),
    ("notice-style-magazine-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Money, true))),
    ("notice-style-magazine-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Account, true))),
    ("notice-style-magazine-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Verse, true))),
    ("notice-style-magazine-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Plain, true))),
    ("notice-style-magazine-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Plain, false))),
    ("notice-style-magazine-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Magazine, NoticeKind::Account, false))),
    ("notice-style-glass-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Schedule, true))),
    ("notice-style-glass-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Birthdays, true))),
    ("notice-style-glass-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Money, true))),
    ("notice-style-glass-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Account, true))),
    ("notice-style-glass-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Verse, true))),
    ("notice-style-glass-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Plain, true))),
    ("notice-style-glass-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Plain, false))),
    ("notice-style-glass-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::Glass, NoticeKind::Account, false))),
    ("notice-style-greige-birthdays-c1", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Greige, 1))),
    ("notice-style-greige-birthdays-c2", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Greige, 2))),
    ("notice-style-greige-birthdays-c3", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Greige, 3))),
    ("notice-style-greige-birthdays-c4", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Greige, 4))),
    ("notice-style-pill-birthdays-c1", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Pill, 1))),
    ("notice-style-pill-birthdays-c2", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Pill, 2))),
    ("notice-style-pill-birthdays-c3", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Pill, 3))),
    ("notice-style-pill-birthdays-c4", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Pill, 4))),
    ("notice-style-neon-birthdays-c1", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Neon, 1))),
    ("notice-style-neon-birthdays-c2", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Neon, 2))),
    ("notice-style-neon-birthdays-c3", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Neon, 3))),
    ("notice-style-neon-birthdays-c4", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Neon, 4))),
    ("notice-style-split-birthdays-c1", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Split, 1))),
    ("notice-style-split-birthdays-c2", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Split, 2))),
    ("notice-style-split-birthdays-c3", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Split, 3))),
    ("notice-style-split-birthdays-c4", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Split, 4))),
    ("notice-style-simple-birthdays-c1", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Simple, 1))),
    ("notice-style-simple-birthdays-c2", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Simple, 2))),
    ("notice-style-simple-birthdays-c3", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Simple, 3))),
    ("notice-style-simple-birthdays-c4", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Simple, 4))),
    ("notice-style-simpledark-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Schedule, true))),
    ("notice-style-simpledark-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Birthdays, true))),
    ("notice-style-simpledark-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Money, true))),
    ("notice-style-simpledark-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Account, true))),
    ("notice-style-simpledark-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Verse, true))),
    ("notice-style-simpledark-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Plain, true))),
    ("notice-style-simpledark-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Plain, false))),
    ("notice-style-simpledark-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::SimpleDark, NoticeKind::Account, false))),
    ("notice-style-swiss-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Schedule, true))),
    ("notice-style-swiss-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Birthdays, true))),
    ("notice-style-swiss-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Money, true))),
    ("notice-style-swiss-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Account, true))),
    ("notice-style-swiss-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Verse, true))),
    ("notice-style-swiss-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Plain, true))),
    ("notice-style-swiss-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Plain, false))),
    ("notice-style-swiss-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::SwissNumerals, NoticeKind::Account, false))),
    ("notice-style-serif-schedule", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Schedule, true))),
    ("notice-style-serif-birthdays", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Birthdays, true))),
    ("notice-style-serif-money", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Money, true))),
    ("notice-style-serif-account", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Account, true))),
    ("notice-style-serif-verse", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Verse, true))),
    ("notice-style-serif-plain", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Plain, true))),
    ("notice-style-serif-plain-nopic", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Plain, false))),
    ("notice-style-serif-account-noqris", |_| shared().set_state(demo::poster_scene(NoticeStyle::SerifItalic, NoticeKind::Account, false))),
    ("notice-style-serif-birthdays-c1", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SerifItalic, 1))),
    ("notice-style-serif-birthdays-c2", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SerifItalic, 2))),
    ("notice-style-serif-birthdays-c3", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SerifItalic, 3))),
    ("notice-style-serif-birthdays-c4", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SerifItalic, 4))),
    ("notice-style-greige-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Greige, 5))),
    ("notice-style-greige-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Greige, 6))),
    ("notice-style-pill-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Pill, 5))),
    ("notice-style-pill-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Pill, 6))),
    ("notice-style-neon-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Neon, 5))),
    ("notice-style-neon-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Neon, 6))),
    ("notice-style-split-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Split, 5))),
    ("notice-style-split-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Split, 6))),
    ("notice-style-simple-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Simple, 5))),
    ("notice-style-simple-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Simple, 6))),
    ("notice-style-serif-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SerifItalic, 5))),
    ("notice-style-serif-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SerifItalic, 6))),
    ("notice-style-swiss-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SwissNumerals, 5))),
    ("notice-style-swiss-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::SwissNumerals, 6))),
    ("notice-style-quiet-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::QuietTint, 5))),
    ("notice-style-quiet-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::QuietTint, 6))),
    ("notice-style-civic-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::CivicBoard, 5))),
    ("notice-style-civic-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::CivicBoard, 6))),
    ("notice-style-diagonal-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Diagonal, 5))),
    ("notice-style-diagonal-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Diagonal, 6))),
    ("notice-style-liturgy-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Liturgy, 5))),
    ("notice-style-liturgy-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Liturgy, 6))),
    ("notice-style-glass-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Glass, 5))),
    ("notice-style-glass-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Glass, 6))),
    ("notice-style-block-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Block, 5))),
    ("notice-style-block-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Block, 6))),
    ("notice-style-glow-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Glow, 5))),
    ("notice-style-glow-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Glow, 6))),
    ("notice-style-magazine-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Magazine, 5))),
    ("notice-style-magazine-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Magazine, 6))),
    ("notice-style-figures-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Figures, 5))),
    ("notice-style-figures-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Figures, 6))),
    ("notice-style-warm-birthdays-c5", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Warm, 5))),
    ("notice-style-warm-birthdays-c6", |_| shared().set_state(demo::colourway_scene(NoticeStyle::Warm, 6))),
    ("notice-style-greige-schedule-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Greige, NoticeKind::Schedule))),
    ("notice-style-greige-birthdays-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Greige, NoticeKind::Birthdays))),
    ("notice-style-pill-schedule-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Pill, NoticeKind::Schedule))),
    ("notice-style-pill-birthdays-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Pill, NoticeKind::Birthdays))),
    ("notice-style-neon-schedule-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Neon, NoticeKind::Schedule))),
    ("notice-style-neon-birthdays-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Neon, NoticeKind::Birthdays))),
    ("notice-style-split-schedule-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Split, NoticeKind::Schedule))),
    ("notice-style-split-birthdays-little", |_| shared().set_state(demo::poster_little_scene(NoticeStyle::Split, NoticeKind::Birthdays))),
    ("notice-style-greige-schedule-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Greige, NoticeKind::Schedule))),
    ("notice-style-greige-money-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Greige, NoticeKind::Money))),
    ("notice-style-pill-schedule-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Pill, NoticeKind::Schedule))),
    ("notice-style-pill-money-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Pill, NoticeKind::Money))),
    ("notice-style-neon-schedule-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Neon, NoticeKind::Schedule))),
    ("notice-style-neon-money-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Neon, NoticeKind::Money))),
    ("notice-style-split-schedule-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Split, NoticeKind::Schedule))),
    ("notice-style-split-money-long", |_| shared().set_state(demo::poster_long_scene(NoticeStyle::Split, NoticeKind::Money))),
    ("notice-sheet-hairline", |_| shared().set_state(demo::show_sheet(NoticeStyle::Hairline))),
    ("notice-sheet-ledger", |_| shared().set_state(demo::show_sheet(NoticeStyle::Ledger))),
    ("notice-sheet-band", |_| shared().set_state(demo::show_sheet(NoticeStyle::Band))),
    ("countdown", |_| shared().set_state(demo::countdown(unix_now()))),
    ("message", |_| shared().set_state(demo::message())),
    ("classic", |_| shared().set_state(demo::classic())),
    ("paper", |_| shared().set_state(demo::paper())),
    ("black", |_| shared().set_state(demo::black())),
    ("styled", |_| shared().set_state(demo::styled())),
    ("outlined", |_| shared().set_state(demo::outlined())),
    ("missing-font", |_| shared().set_state(demo::missing_font())),
    ("identify", |_| {
        shared().set_state(demo::lyrics());
        shared().identify.store(true, Ordering::Release);
    }),
];

fn spec(title: &'static str) -> AppSpec<Screen> {
    AppSpec {
        min_size: Some((320.0, 180.0)),
        scenes: SCENES,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        fonts: artosia_slides::fonts::bundled(),
        ..AppSpec::new(title, (960.0, 540.0), || Screen::new(Role::Audience, 0), view)
    }
}

fn fullscreen(display: &displays::Disp) -> WindowOptions {
    WindowOptions { borderless: true, always_on_top: true, resizable: false, position: Some(display.position), physical_size: Some(display.size), min_size: Some((0.0, 0.0)), ..WindowOptions::default() }
}

/// A window for `role` at `spot`. `moved` marks one opened after start, which has no handle yet
/// for the placer to adopt. Every window starts hidden: the placer fits it to its screen, takes
/// it off the taskbar and shows it. The projector draws through the warp compositor.
pub(crate) fn make_spec(role: Role, key: String, spot: &displays::Spot, moved: bool) -> WindowSpec<Screen> {
    let (title, number, options) = match spot {
        displays::Spot::Window => (None, 0, WindowOptions { visible: false, ..WindowOptions::default() }),
        displays::Spot::Screen { number, disp } => (None::<()>, *number, WindowOptions { visible: false, ..fullscreen(disp) }),
    };
    let _ = title;
    let base = match role {
        Role::Audience => {
            let app = rune::App::new(spec("Artosia projector")).compositor(artosia_warp::WarpCompositor::new(warp().clone(), shared().feeds.clone()));
            WindowSpec::from_app(key, app)
        }
        Role::Stage => WindowSpec::new(key, spec("Artosia stage")),
        Role::Anchor => WindowSpec::from_app(key, rune::App::new(spec("Artosia output")).windowless()),
    };
    let base = base.state(Screen::new(role, number)).options(options);
    if moved { base } else { base.on_created(move |handle| placer::adopt(role, handle)) }
}

/// Stores the screens and where the windows are, and tells the operator.
pub(crate) fn set_layout(list: Vec<displays::Disp>, audience: Option<usize>, stage: Option<usize>) {
    if let Ok(mut layout) = shared().layout.lock() {
        *layout = (list, audience, stage);
    }
    send_hello();
}

/// Builds `Hello` from the screens and cameras known now, keeps it for the next operator and
/// sends it to the one connected.
pub(crate) fn send_hello() {
    let shared = shared();
    let Ok(layout) = shared.layout.lock().map(|layout| layout.clone()) else { return };
    let cameras = shared.cameras.lock().map(|cameras| cameras.clone()).unwrap_or_default();
    let (list, audience, stage) = layout;
    // Before the screens are known there is nothing true to say; `begin` sends the first Hello.
    if list.is_empty() {
        return;
    }
    let hello = FromOutput::Hello {
        displays: list.iter().map(|disp| DisplayInfo { name: disp.name.clone(), id: disp.id.clone(), width: disp.size.0, height: disp.size.1, primary: disp.primary, scale: disp.scale, rate: disp.rate }).collect(),
        audience,
        stage,
        video: cfg!(feature = "video"),
        cameras,
    };
    trace(|| match &hello {
        FromOutput::Hello { displays, audience, stage, cameras, .. } => {
            format!("hello: {} screens, projector {audience:?}, stage {stage:?}, cameras {cameras:?}", displays.len())
        }
        _ => String::new(),
    });
    if let Ok(mut kept) = shared.hello.lock() {
        *kept = hello.clone();
    }
    shared.tell(&hello);
}

/// Binds the operator port. A copy started by `install_panic_restart` waits a few seconds for
/// the one that is dying to let go; any other copy gives up at once, because the first one owns
/// the screens.
fn bind(port: u16) -> Option<TcpListener> {
    let patience = if has_flag("--takeover") { 100 } else { 1 };
    for attempt in 0..patience {
        if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            trace(|| format!("port {port} bound after {attempt} retries"));
            return Some(listener);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

/// Rune (wgpu) panics in a few situations a window cannot avoid, such as a surface that is
/// reconfigured while the GPU is busy. A panic on the main thread starts a fresh copy that takes
/// over the port, so the operator reconnects and sends its state again instead of the room
/// staying dark until someone notices. Three restarts in a row at most, then it gives up.
fn install_panic_restart() {
    let started = std::time::Instant::now();
    let restarts = flag_value("--restarts").and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        if std::thread::current().name() != Some("main") {
            return;
        }
        // A copy that ran for two minutes before failing starts the count again.
        let so_far = if started.elapsed().as_secs() > 120 { 0 } else { restarts };
        trace(|| format!("panic on the main thread after {} s, restart {} of 3: {info}", started.elapsed().as_secs(), so_far + 1));
        if so_far >= 3 {
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let mut args: Vec<String> = Vec::new();
        let mut skip = false;
        for arg in std::env::args().skip(1) {
            match (skip, arg.as_str()) {
                (true, _) => skip = false,
                (false, "--restarts") => skip = true,
                (false, "--takeover" | "--demo-panic") => skip = arg == "--demo-panic",
                _ => args.push(arg),
            }
        }
        args.extend(["--takeover".to_string(), "--restarts".to_string(), (so_far + 1).to_string()]);
        let _ = std::process::Command::new(exe).args(args).spawn();
    }));
}

fn from_rune(displays: &[rune::windows::Display]) -> Vec<displays::Disp> {
    displays
        .iter()
        .map(|display| displays::Disp {
            name: display.name.clone().unwrap_or_default(),
            id: display.name.clone().unwrap_or_default(),
            position: display.position,
            size: display.size,
            primary: display.primary,
            scale: display.scale as f32,
            rate: 0,
        })
        .collect()
}

/// On a Wayland desktop the projector and stage windows go through the desktop's X11 server
/// (Xwayland) when it answers. Wayland lets no program place a window, so the projector could
/// not be put on its screen, kept above other windows or fitted to the screen there; an X11
/// program may ask for all three (mutter's `window-x11.c` allows a program's own position by
/// default), and the streaming program can then take the window's picture without the desktop
/// asking. The window library takes Wayland whenever these variables are set, so they are
/// cleared for this process. `ARTOSIA_WAYLAND=1` keeps the windows on Wayland.
#[cfg(target_os = "linux")]
fn prefer_x11() {
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if !(set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET")) || !set("DISPLAY") || set("ARTOSIA_WAYLAND") {
        return;
    }
    // Asked on a thread with two seconds to answer: WSL's X display takes a connection and
    // never answers (the streaming program's `win.rs` asks the same way).
    let (answer, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = answer.send(x11rb::connect(None).is_ok());
    });
    if wait.recv_timeout(std::time::Duration::from_secs(2)) == Ok(true) {
        // SAFETY: among the first lines of `main`; the one other thread has sent its answer and
        // reads no variable after that.
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::remove_var("WAYLAND_SOCKET");
        }
        trace(|| "windows: through the desktop's X11 server".to_string());
    }
}

/// Plays each file to its end as a rundown item is, with its sound at no volume and no window,
/// and says which could not be: `tools/check-media.sh` runs it on the plugins a release carries.
/// Returns the exit code.
#[cfg(feature = "video")]
fn check_media(files: impl Iterator<Item = String>) -> i32 {
    use artosia_video::{VideoLoop, VideoOptions};
    let mut failed = 0;
    for file in files {
        let path = std::path::Path::new(&file);
        let sound_only = path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| artosia_core::import::AUDIO_FILES.contains(&ext));
        let options = VideoOptions { muted: false, volume: 0.0, looping: false, ..VideoOptions::default() };
        let started = if sound_only { VideoLoop::start_audio(path, options) } else { VideoLoop::start(path, artosia_slides::feed::Feed::new(), options) };
        let problem = match started {
            Err(error) => Some(error.to_string()),
            Ok(video) => {
                let began = std::time::Instant::now();
                while !video.ended() && video.error().is_none() && began.elapsed().as_secs() < 20 {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                if let Some(error) = video.error() {
                    Some(error)
                } else if !video.ended() {
                    Some("it never ended".to_string())
                } else if !sound_only && video.frames() == 0 {
                    Some("no picture came".to_string())
                } else if video.sounded() == Some(false) {
                    Some("no sound came".to_string())
                } else {
                    None
                }
            }
        };
        failed += i32::from(problem.is_some());
        println!("{} {file}{}", if problem.is_some() { "FAILED" } else { "plays " }, problem.map(|why| format!(": {why}")).unwrap_or_default());
    }
    i32::from(failed > 0)
}

fn main() {
    // The operator asks whether this program can start at all: off Windows it links the
    // system's GStreamer, and without those libraries the loader ends it before this line.
    if std::env::args().any(|arg| arg == "--probe") {
        return;
    }
    #[cfg(feature = "video")]
    if let Some(at) = std::env::args().position(|arg| arg == "--check-media") {
        std::process::exit(check_media(std::env::args().skip(at + 1)));
    }
    artosia_warp::shaders::install();
    let headless = rune::is_headless();
    #[cfg(target_os = "linux")]
    if !headless {
        prefer_x11();
    }
    process_start();
    if headless {
        // A headless run has no operator, so every window starts on a sample slide.
        shared().set_state(demo::lyrics());
    }
    let port = flag_value("--port").and_then(|port| port.parse::<u16>().ok()).unwrap_or(PORT);
    // A second copy has nothing to do: the first one already owns the screens.
    let listener = if headless {
        None
    } else {
        install_panic_restart();
        match bind(port) {
            Some(listener) => Some(listener),
            None => return,
        }
    };
    #[cfg(feature = "video")]
    if !headless {
        video::start();
        items::start();
    }
    if let Some(path) = flag_value("--demo-item") {
        // A rundown item on sample lyrics, with its end, level and a sound under it from flags.
        let end = match flag_value("--demo-end").as_deref() {
            Some("loop") => MediaEnd::Loop,
            Some("next") => MediaEnd::Next,
            _ => MediaEnd::Stop,
        };
        let kind = if has_flag("--demo-audio") { MediaKind::Audio } else { MediaKind::Video };
        let volume = flag_value("--demo-volume").and_then(|v| v.parse().ok()).unwrap_or(100);
        let item = |id, path: String, kind, end, volume| MediaItem { id, path, kind, end, volume };
        let mut state = demo::lyrics();
        state.media = Some(item(1, path, kind, end, volume));
        state.music = flag_value("--demo-music").map(|path| item(2, path, MediaKind::Audio, MediaEnd::Loop, flag_value("--demo-music-volume").and_then(|v| v.parse().ok()).unwrap_or(60)));
        if let Some(path) = flag_value("--demo-video") {
            state.look.background = Background::Video(path);
        }
        // `--demo-clear-after N` sends the same slide without the item after N seconds.
        if let Some(secs) = flag_value("--demo-clear-after").and_then(|secs| secs.parse::<u64>().ok()) {
            let mut cleared = state.clone();
            cleared.media = None;
            cleared.music = None;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(secs));
                apply(ToOutput::State(Box::new(cleared)));
            });
        }
        apply(ToOutput::State(Box::new(state)));
    }
    // `--demo-live <kind>` starts on the chorus over a live background, for measuring RAM.
    if let Some(kind) = flag_value("--demo-live") {
        apply(ToOutput::State(Box::new(demo::live(&kind))));
    }
    if let Some(path) = flag_value("--demo-video").filter(|_| !has_flag("--demo-item")) {
        let mut state = demo::lyrics();
        state.look.background = Background::Video(path);
        state.look.enhance = has_flag("--demo-enhance");
        if has_flag("--demo-no-text") {
            state.slide = None;
        }
        apply(ToOutput::State(Box::new(state)));
    }
    #[cfg(feature = "video")]
    if has_flag("--demo-camera") {
        let mut state = demo::lyrics();
        state.look.background = Background::Camera(flag_value("--demo-camera-name").unwrap_or_default());
        apply(ToOutput::State(Box::new(state)));
    }
    // On Windows the screens can be listed now, before Rune starts, so the operator's Hello goes
    // out as soon as it connects and never waits for a window.
    let mut listener = listener;
    let mut plan = None;
    if !headless && let Some(start) = displays::enumerate() {
        plan = Some(begin(start, &mut listener));
    }
    // No second icon in a Mac's Dock: to the person this is part of Artosia.
    rune::run_windows_with(rune::RunOptions { accessory: true }, move |rune_displays| {
        if headless {
            // The projector draws through its compositor here too, so a snapshot shows what the
            // screen would: the corner pin, the colour and a live background.
            let projector = rune::App::new(spec("Artosia projector")).compositor(artosia_warp::WarpCompositor::new(warp().clone(), shared().feeds.clone()));
            let mut windows = vec![WindowSpec::from_app("audience", projector).state(Screen::new(Role::Audience, 0))];
            windows.push(WindowSpec::new("stage", spec("Artosia stage")).state(Screen::new(Role::Stage, 0)));
            return windows;
        }
        let plan = plan.take().unwrap_or_else(|| begin(from_rune(rune_displays), &mut listener));
        trace(|| format!("Rune saw: {}", displays::describe(&from_rune(rune_displays))));
        let mut windows = vec![make_spec(Role::Anchor, "anchor".to_string(), &displays::Spot::Window, false)];
        if let Some(spot) = &plan.audience {
            windows.push(make_spec(Role::Audience, "audience".to_string(), spot, false));
        }
        if let Some(spot) = &plan.stage {
            windows.push(make_spec(Role::Stage, "stage".to_string(), spot, false));
        }
        windows
    });
}

/// Works out what the command line asks for, starts watching the screens, tells the operator
/// what there is, and starts serving the operator. Returns where the windows go.
fn begin(start: Vec<displays::Disp>, listener: &mut Option<TcpListener>) -> displays::Plan {
    trace(|| format!("start: {}", displays::describe(&start)));
    let named = |flag: &str| flag_value(flag).and_then(|index| index.parse::<usize>().ok()).and_then(|index| start.get(index)).map(|disp| disp.name.clone());
    let pins = displays::Pins {
        audience: flag_value("--audience-name").or_else(|| named("--audience")),
        stage: flag_value("--stage-name").or_else(|| named("--stage")),
        stage_window: has_flag("--stage-window"),
        here: has_flag("--here"),
        off: has_flag("--no-projector"),
    };
    let plan = displays::plan(&start, &pins);
    displays::set_pins(pins, || shared().touch());
    displays::watch(start.clone(), || shared().touch());
    set_layout(start, plan.audience_index, plan.stage_index);
    placer::init(&plan);
    if let Some(listener) = listener.take() {
        std::thread::spawn(move || listen(listener));
    }
    plan
}
