//! The moving background: one worker owns the playing video file or camera and swaps it when the
//! look changes. Starting blocks until the first frame, so it never runs on the window's thread.
//!
//! When the picture goes wrong the room is never left on a frozen or empty window. A short
//! stall keeps the last frame. A longer one, a missing file, a decode failure or a camera that
//! was unplugged clears the surface, so the look's own black shows under the text, and the
//! operator is told in plain words. A camera is tried again every two seconds and comes back by
//! itself; a file every ten.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use artosia_slides::frame::{FromOutput, trace};
use artosia_video::{CameraLoop, Cameras, VideoError, VideoLoop, VideoOptions};

use crate::media::{Fault, Next, after};
use crate::quality::Governor;
use crate::shared;

/// What the background should be playing.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Nothing,
    File(String),
    /// A camera by device name; empty is the first one.
    Camera(String),
}

/// What the worker is told: the background wanted, or whether a video item hides it.
enum Msg {
    Want(Want),
    Cover(bool),
}

static WANT: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();


static CAMERAS: OnceLock<Arc<Cameras>> = OnceLock::new();

/// A stalled picture older than this stops being shown.
const STALL: Duration = Duration::from_millis(2000);
/// A file whose next frame is this late is stuck.
pub const STUCK: Duration = Duration::from_secs(3);
const CAMERA_RETRY: Duration = Duration::from_secs(2);
const FILE_RETRY: Duration = Duration::from_secs(10);

/// Held while a preview picture is checked and written, and while the video is marked dark and
/// the operator told, so a picture still on its way can never land after "the video is gone".
static PREVIEW_GATE: Mutex<()> = Mutex::new(());

/// A video item covers the frame and its frames are the operator's pictures.
static ITEM_PICTURES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The video item in front starts (true) or stops (false) being what the operator's pictures
/// show. Off, the operator is told its picture is over, once, and only if it was on.
pub fn item_pictures(on: bool) {
    let Ok(_gate) = PREVIEW_GATE.lock() else { return };
    if ITEM_PICTURES.swap(on, Ordering::AcqRel) && !on {
        shared().tell(&FromOutput::PreviewEnd);
    }
}

/// Operators connected now; the pictures are made only while there is one.
static OPERATORS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// An operator connected (true) or its socket ended (false).
pub fn operator_connected(connected: bool) {
    let now = if connected { OPERATORS.fetch_add(1, Ordering::AcqRel) + 1 } else { OPERATORS.fetch_sub(1, Ordering::AcqRel).saturating_sub(1) };
    // Measuring switch: ARTOSIA_NO_PREVIEW=1 makes no pictures, for costing them against none.
    artosia_video::want_taps(now > 0 && std::env::var_os("ARTOSIA_NO_PREVIEW").is_none());
}

/// Sends the operator small pictures of what plays, from the frames the loop already decodes.
/// The decoder's thread only passes a frame on; shrinking and sending it is this thread's work,
/// and a frame that comes while it is busy is let go, so nothing here can hold the video back.
fn start_previews() {
    let (tx, rx): (SyncSender<std::sync::Arc<artosia_slides::feed::Frame>>, _) = sync_channel(1);
    artosia_video::set_tap(move |frame| {
        let _ = tx.try_send(frame.clone());
    });
    let _ = std::thread::Builder::new().name("artosia-previews".into()).spawn(move || {
        let (mut count, mut began) = (0u32, Instant::now());
        while let Ok(frame) = rx.recv() {
            let Some(small) = artosia_slides::preview::shrink(&frame, artosia_slides::preview::WIDTH) else { continue };
            drop(frame);
            let Ok(_gate) = PREVIEW_GATE.lock() else { continue };
            if !shared().video_live.load(Ordering::Acquire) && !ITEM_PICTURES.load(Ordering::Acquire) {
                continue;
            }
            shared().tell_with(&FromOutput::Picture { width: small.width, height: small.height }, &small.rgb);
            count += 1;
            if began.elapsed() >= Duration::from_secs(5) {
                trace(|| format!("previews: {count} sent in 5 s, {}x{}", small.width, small.height));
                (count, began) = (0, Instant::now());
            }
        }
    });
}

/// The screen the projector is on, or the first one while it has none.
fn screen() -> artosia_video::Screen {
    let disp = shared().layout.lock().ok().and_then(|layout| layout.1.and_then(|at| layout.0.get(at)).or(layout.0.first()).cloned());
    let (size, rate) = disp.map_or(((1920, 1080), 0), |disp| (disp.size, disp.rate));
    artosia_video::Screen { width: size.0.max(640), height: size.1.max(360), rate: if rate == 0 { 60 } else { rate } }
}

/// Watches whether frames reach the screen in time and sets the size, rate and effort to match
/// (`quality.rs`). Tells the operator what plays whenever that changes.
fn start_governor() {
    let _ = std::thread::Builder::new().name("artosia-quality".into()).spawn(|| {
        let mut governors = [Governor::default(), Governor::default()];
        let mut set = None;
        let (mut told, mut shown) = (None, 0);
        // Measuring switch: ARTOSIA_VIDEO_FULL=1 never turns anything down.
        let fixed = std::env::var_os("ARTOSIA_VIDEO_FULL").is_some();
        loop {
            std::thread::sleep(crate::quality::TICK);
            let shared = shared();
            let feeds = [&shared.feeds.background, &shared.feeds.item];
            let on_item = shared.item_live.load(Ordering::Acquire);
            let counts = feeds.map(|feed| feed.counts());
            // The one in front decides: a covered background is torn down.
            let front = usize::from(on_item);
            for (governor, counts) in governors.iter_mut().zip(counts) {
                if !fixed && governor.look(counts) {
                    trace(|| format!("video quality: {} ({} skipped, {} late so far)", if governor.held() { "turned down" } else { "back to full" }, counts.skipped, counts.late));
                }
            }
            let screen = screen();
            let limit = shared.limit.lock().map(|limit| *limit).unwrap_or_default();
            let setting = governors[front].setting(screen.rate, limit);
            if set != Some((setting, screen)) {
                trace(|| format!("video quality: {setting:?} for {screen:?}"));
                artosia_slides::feed::set_effort(setting.effort);
                artosia_video::set_limits(setting.height, setting.rate);
                artosia_video::set_tap_every(Duration::from_micros(1_000_000 / u64::from(setting.pictures)));
                artosia_video::set_screen(artosia_video::Screen { height: if limit.height > 0 { limit.height.min(screen.height) } else { screen.height }, rate: setting.rate.max(1), ..screen });
                set = Some((setting, screen));
            }
            let rate = counts[front].shown.saturating_sub(std::mem::replace(&mut shown, counts[front].shown)) as u32;
            let rate = crate::quality::told_rate(rate, setting.rate);
            let size = feeds[front].size().filter(|_| on_item || shared.video_live.load(Ordering::Acquire));
            let now = size.map_or((0, 0, 0, false), |(width, height)| (width, height, rate, governors[front].held()));
            // The count wavers by one; the operator hears of a change, not of that.
            let same = told.is_some_and(|(w, h, r, held): (u32, u32, u32, bool)| (w, h, held) == (now.0, now.1, now.3) && r.abs_diff(now.2) <= 1);
            if !same {
                shared.tell(&FromOutput::VideoNow { width: now.0, height: now.1, rate: now.2, held: now.3 });
                told = Some(now);
            }
        }
    });
}

/// Asks for a file or camera behind the text, or for none.
pub fn want(wanted: Want) {
    if let Some(tx) = WANT.get().and_then(|tx| tx.lock().ok()) {
        let _ = tx.send(Msg::Want(wanted));
    }
}

/// A video item now covers the whole frame (true) or no longer does (false), so the background
/// under it need not decode.
pub fn cover(on: bool) {
    if let Some(tx) = WANT.get().and_then(|tx| tx.lock().ok()) {
        let _ = tx.send(Msg::Cover(on));
    }
}

enum Playing {
    File { video: VideoLoop, software: bool, since: Instant },
    Camera { camera: CameraLoop },
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// Why `wanted` could not start, as a kind and what it is about with a tab between them. The
/// operator words it in the window's language (`crates/artosia/src/why.rs` `media_problem`):
/// a sentence written here reached an Indonesian window in English.
fn words_for_start_failure(wanted: &Want, error: &VideoError) -> String {
    match (wanted, error) {
        (Want::Camera(name), _) if artosia_video::is_address(name) => "camera-far".to_string(),
        (Want::Camera(name), VideoError::NoCamera(_)) if name.is_empty() => "camera-none".to_string(),
        (Want::Camera(name), VideoError::NoCamera(_)) => format!("camera-missing\t{name}"),
        (Want::Camera(_), _) => "camera-busy".to_string(),
        (Want::File(path), VideoError::NotFound(_)) => format!("video-missing\t{}", file_name(path)),
        (Want::File(path), _) => format!("video-failed\t{}", file_name(path)),
        (Want::Nothing, _) => String::new(),
    }
}

struct Worker {
    wanted: Want,
    playing: Option<Playing>,
    /// When to try the wanted background again after a failure.
    retry_at: Option<Instant>,
    /// The last notice sent, so the same one is not repeated.
    told: String,
    last_trace: Instant,
    /// A video item hides the background.
    covered: bool,
}

impl Worker {
    /// Tears the file under a video item down, so it costs nothing while it cannot be seen. A
    /// pause kept the decoder's memory (measured: 7 MB saved against 69 MB for a teardown), and
    /// the surface keeps the last picture, so the restart (about 110 ms) shows no gap.
    fn hold(&mut self) {
        if self.covered && matches!(self.playing, Some(Playing::File { .. })) {
            trace(|| "background torn down under the item".to_string());
            self.playing = None;
        }
    }

    fn set_cover(&mut self, on: bool) {
        if self.covered == on {
            return;
        }
        self.covered = on;
        if on {
            self.hold();
            return;
        }
        let began = Instant::now();
        if self.playing.is_none() && matches!(self.wanted, Want::File(_)) {
            self.try_start(false);
        }
        shared().touch();
        trace(|| format!("background back after {} ms", began.elapsed().as_millis()));
    }

    fn tell(&mut self, message: String) {
        if self.told != message {
            trace(|| format!("media notice: {}", if message.is_empty() { "cleared" } else { &message }));
            shared().tell(&FromOutput::MediaError(message.clone()));
            self.told = message;
        }
    }

    /// Shows black under the text until the background is back.
    fn go_dark(&mut self) {
        let shared = shared();
        if let Ok(_gate) = PREVIEW_GATE.lock() {
            shared.video_live.store(false, Ordering::Release);
            shared.tell(&FromOutput::PreviewEnd);
        }
        self.playing = None;
        shared.feeds.background.clear();
        shared.touch();
    }

    fn switch_to(&mut self, wanted: Want) {
        self.wanted = wanted;
        self.retry_at = None;
        self.go_dark();
        self.tell(String::new());
    }

    fn try_start(&mut self, software: bool) {
        let shared = shared();
        let started = Instant::now();
        let result = match &self.wanted {
            Want::Nothing => return,
            Want::File(path) => {
                let mut options = VideoOptions { prefer_hardware: !software, ..VideoOptions::default() };
                // Measuring switches: ARTOSIA_VIDEO_DECODER=software|d3d11|d3d12, ARTOSIA_VIDEO_DISCARD=1.
                match std::env::var("ARTOSIA_VIDEO_DECODER").as_deref() {
                    Ok("software") => options.prefer_hardware = false,
                    Ok("d3d11") => options.only_decoder = Some("d3d11"),
                    Ok("d3d12") => options.only_decoder = Some("d3d12"),
                    _ => {}
                }
                options.discard_frames = std::env::var_os("ARTOSIA_VIDEO_DISCARD").is_some();
                VideoLoop::start(Path::new(path), shared.feeds.background.clone(), options).map(|video| Playing::File { video, software, since: Instant::now() })
            }
            Want::Camera(name) => match gstreamer_cameras() {
                Some(cameras) => cameras.open(name, &shared.feeds.background).map(|camera| Playing::Camera { camera }),
                None => Err(VideoError::NoCamera(name.clone())),
            },
        };
        match result {
            Ok(playing) => {
                match &playing {
                    Playing::File { video, .. } => {
                        trace(|| format!("video started in {} ms, decoder {}", started.elapsed().as_millis(), video.decoder().unwrap_or_default()));
                        if let Some(why) = video.fallback() {
                            trace(|| format!("hardware decoding failed, using software: {why}"));
                            self.tell("video-software".to_string());
                        } else if software {
                            self.tell("video-software".to_string());
                        } else {
                            self.tell(String::new());
                        }
                    }
                    Playing::Camera { camera } => {
                        trace(|| format!("camera {} started in {} ms, {}", camera.name(), started.elapsed().as_millis(), camera.mode()));
                        self.tell(String::new());
                    }
                }
                shared.video_live.store(true, Ordering::Release);
                self.playing = Some(playing);
                self.retry_at = None;
            }
            Err(error) => {
                trace(|| format!("could not start {:?}: {error}", self.wanted));
                let words = words_for_start_failure(&self.wanted, &error);
                self.tell(words);
                let wait = if matches!(self.wanted, Want::Camera(_)) { CAMERA_RETRY } else { FILE_RETRY };
                // A file that is not there is looked for again soon, as a drive may be plugged in.
                let wait = if matches!(error, VideoError::NotFound(_)) { wait.min(Duration::from_secs(5)) } else { wait };
                self.retry_at = Some(Instant::now() + wait);
            }
        }
        shared.touch();
    }

    /// Looks at the playing background and handles what went wrong with it.
    fn check(&mut self) {
        let problem = match &self.playing {
            None => None,
            Some(Playing::File { video, software, since }) => match video.error() {
                Some(error) => Some((format!("video error: {error}"), after(Fault::Broke, *software, since.elapsed()))),
                None if video.since_frame() > STUCK => Some(("video stopped sending frames".to_string(), after(Fault::Stalled, *software, since.elapsed()))),
                None => None,
            },
            Some(Playing::Camera { camera }) => {
                let removed = CAMERAS.get().is_some_and(|cameras| !cameras.has(camera.name()));
                match (camera.error(), camera.since_frame() > STALL, removed) {
                    (Some(error), _, _) => Some((format!("camera error: {error}"), Next::GiveUp)),
                    (None, _, true) => Some(("camera was unplugged".to_string(), Next::GiveUp)),
                    (None, true, _) => Some(("camera stopped sending frames".to_string(), Next::GiveUp)),
                    _ => None,
                }
            }
        };
        let Some((what, next)) = problem else { return };
        trace(|| what.clone());
        let was_camera = matches!(self.playing, Some(Playing::Camera { .. }));
        self.go_dark();
        if was_camera {
            self.tell("camera-stopped".to_string());
            self.retry_at = Some(Instant::now() + CAMERA_RETRY);
        } else if let Next::Again { software } = next {
            trace(|| format!("starting it again{}", if software { " in software" } else { "" }));
            self.try_start(software);
        } else {
            let words = match &self.wanted {
                Want::File(path) => format!("video-stopped\t{}", file_name(path)),
                _ => String::new(),
            };
            self.tell(words);
            self.retry_at = Some(Instant::now() + FILE_RETRY);
        }
    }

    fn report(&mut self) {
        if self.last_trace.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_trace = Instant::now();
        match &self.playing {
            Some(Playing::File { video, .. }) => trace(|| {
                let position = video.position().map(|p| p.as_secs_f64()).unwrap_or(-1.0);
                format!("video pos={position:.2} loops={} frames={} decoder={}", video.loops(), video.frames(), video.decoder().unwrap_or_default())
            }),
            Some(Playing::Camera { camera }) => trace(|| format!("camera {} frames={} since_frame={} ms", camera.name(), camera.frames(), camera.since_frame().as_millis())),
            None => {}
        }
    }
}

/// Starts the worker. GStreamer itself starts only when a file or camera is first wanted.
/// The camera names for the operator come from the system every two seconds (`cameras.rs`),
/// because GStreamer's device monitor costs about 50 MB for as long as it runs.
pub fn start() {
    let (tx, rx) = channel::<Msg>();
    start_previews();
    start_governor();
    if WANT.set(Mutex::new(tx)).is_err() {
        return;
    }
    if std::env::var_os("ARTOSIA_NO_CAMERAS").is_none() {
        let _ = std::thread::Builder::new().name("artosia-cameras".into()).spawn(|| {
            loop {
                let names = crate::cameras::list();
                let changed = shared().cameras.lock().map(|mut known| (*known != names).then(|| *known = names.clone()).is_some()).unwrap_or(false);
                if changed {
                    trace(|| format!("cameras now: {names:?}"));
                    crate::send_hello();
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }
    std::thread::spawn(move || {
        let mut worker = Worker { wanted: Want::Nothing, playing: None, retry_at: None, told: String::new(), last_trace: Instant::now(), covered: false };
        let mut looked = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(first) => {
                    let (mut wanted, mut cover) = (None, None);
                    for msg in std::iter::once(first).chain(rx.try_iter()) {
                        match msg {
                            Msg::Want(newer) => wanted = Some(newer),
                            Msg::Cover(on) => cover = Some(on),
                        }
                    }
                    if let Some(on) = cover.filter(|on| *on) {
                        worker.set_cover(on);
                    }
                    // The same background again (every slide sends the whole state) changes nothing.
                    if let Some(wanted) = wanted.filter(|wanted| *wanted != worker.wanted) {
                        worker.switch_to(wanted);
                        worker.try_start(false);
                        worker.hold();
                    }
                    if let Some(false) = cover {
                        worker.set_cover(false);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // After a sleep every clock has run on and no frame has: that is no fault of the video.
            if looked.elapsed() > STUCK
                && let Some(Playing::File { video, .. }) = &worker.playing
            {
                video.forgive_pause();
            }
            looked = Instant::now();
            worker.check();
            if worker.playing.is_none() && worker.wanted != Want::Nothing && worker.retry_at.is_some_and(|at| Instant::now() >= at) {
                worker.try_start(false);
                worker.hold();
            }
            worker.report();
        }
    });
}

/// GStreamer's camera list, started the first time a camera is wanted (about 1.5 s).
fn gstreamer_cameras() -> Option<&'static Arc<Cameras>> {
    if let Some(cameras) = CAMERAS.get() {
        return Some(cameras);
    }
    let began = Instant::now();
    match Cameras::start() {
        Ok(cameras) => {
            trace(|| format!("GStreamer camera list ready in {} ms: {:?}", began.elapsed().as_millis(), cameras.names()));
            let _ = CAMERAS.set(Arc::new(cameras));
            CAMERAS.get()
        }
        Err(error) => {
            trace(|| format!("no GStreamer camera list: {error}"));
            None
        }
    }
}
