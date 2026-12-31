//! The operator's side of the output process: start it, keep a socket to it, send it the
//! screen state. The output is its own process so that an operator crash leaves the
//! projector showing what it showed; a restarted operator finds it by its port. Nobody
//! should be able to tell: it has no taskbar button, and the operator turns it on and off.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use artosia_slides::frame::{DisplayInfo, FromOutput, PORT, ScreenPick, ToOutput, decode, encode, trace};
use artosia_slides::look::Look;
use rune::{Pixels, Waker};

use crate::strings as t;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkStatus {
    pub connected: bool,
    pub displays: Vec<DisplayInfo>,
    pub audience: Option<usize>,
    pub stage: Option<usize>,
    pub video: bool,
    pub cameras: Vec<String>,
    /// Why the output cannot be reached, in words for the status bar.
    pub problem: Option<String>,
    /// A background the output could not show.
    pub media_error: Option<String>,
    /// The person at the projector window on this screen closed it; the operator has not
    /// yet turned its switch off.
    pub hidden_here: bool,
    /// Rundown items that reached their end, not yet taken (`Link::take_media`).
    pub ended: Vec<u64>,
    /// Where the item in front is: its id, position and length in milliseconds.
    pub playing: Option<(u64, u64, u64)>,
    /// The size and rate of the video on the projector, and whether it was turned down.
    pub video_now: Option<(u32, u32, u32, bool)>,
    /// Times the picture of what plays came or went.
    pub pictures: u64,
    /// When the worker began waiting for the output, for telling "starting" from "stuck".
    pub waiting_since: Option<Instant>,
}

impl LinkStatus {
    /// The screen at `index` as a choice that stays the same monitor.
    pub fn pick(&self, index: usize) -> ScreenPick {
        self.displays.get(index).filter(|display| !display.id.is_empty()).map_or(ScreenPick::Number(index), |display| ScreenPick::Id(display.id.clone()))
    }

    /// Where a chosen screen comes in the list now, or nowhere when it is not plugged in.
    pub fn number_of(&self, pick: &ScreenPick) -> Option<usize> {
        match pick {
            ScreenPick::Id(id) => self.displays.iter().position(|display| &display.id == id),
            ScreenPick::Number(number) => Some(*number).filter(|number| *number < self.displays.len()),
        }
    }
}

/// Where the projector and the stage view go.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputOptions {
    /// The screen the projector uses; None takes the first screen that is not this one.
    pub audience: Option<ScreenPick>,
    pub stage: Option<ScreenPick>,
    /// Show the stage screen in a window when no screen is assigned to it.
    pub stage_window: bool,
    /// With one screen only: show the projector on it, until Escape there.
    pub here: bool,
    /// Show no projector at all.
    pub off: bool,
}

impl OutputOptions {
    fn place(&self) -> ToOutput {
        ToOutput::Place { audience: self.audience.clone(), stage: self.stage.clone(), stage_window: self.stage_window, here: self.here, off: self.off }
    }
}

/// The newest small picture of the projector's video or camera, which the two previews draw
/// under the words. The output sends up to thirty a second while a moving background plays
/// (`artosia_slides::preview`). `Pixels::set` wakes only the windows showing it, so the window
/// redraws once per picture and not at all between them.
#[derive(Default)]
pub struct LivePicture {
    pixels: Pixels,
    /// A picture has arrived and the moving background has not ended since.
    on: AtomicBool,
}

impl LivePicture {
    /// Keeps `rgba` as the newest picture. Returns true when it is the first since the
    /// background started, so the caller wakes the window that is not yet drawing it.
    pub fn accept(&self, width: u32, height: u32, rgba: Vec<u8>) -> bool {
        self.pixels.set(width, height, rgba);
        !self.on.swap(true, Ordering::AcqRel)
    }

    /// The newest picture while one is on, whichever of the background or a video item made it.
    pub fn current(&self) -> Option<&Pixels> {
        self.on.load(Ordering::Acquire).then_some(&self.pixels)
    }

    /// Drops the picture; the previews go back to the still picture or black. Returns true
    /// when there was one.
    pub fn drop_picture(&self) -> bool {
        self.on.swap(false, Ordering::AcqRel)
    }

    /// The picture for a screen drawn with `look`, when `look` is the moving background the
    /// projector is playing now (`playing`) and a picture is there. A look that is a picture,
    /// a colour, or another video, gets none: what the projector plays is not what it shows.
    pub fn for_look(&self, look: &Look, playing: &Look) -> Option<&Pixels> {
        (self.on.load(Ordering::Acquire) && look.is_moving() && look.background == playing.background).then_some(&self.pixels)
    }
}

#[derive(Default)]
pub struct Link {
    tx: Option<Sender<ToOutput>>,
    status: Arc<Mutex<LinkStatus>>,
    options: Arc<Mutex<OutputOptions>>,
    live: Arc<LivePicture>,
    /// What the window was last drawn from (`changed`).
    drawn: LinkStatus,
}

/// The GStreamer the projector and the streaming program run on, and whether it is the one
/// that came in Artosia's own folder. That one is looked for first: a release carries the
/// files it was built and tried with, and an installed GStreamer may be another version.
fn gstreamer_root() -> Option<(PathBuf, bool)> {
    let mut roots: Vec<(PathBuf, bool)> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(folder) = exe.parent()
    {
        roots.push((folder.join("gstreamer"), true));
        // A Mac app carries it in `Contents/Resources`, laid out as GStreamer's own
        // framework is (`lib`, `lib/gstreamer-1.0`), so its libraries find one another
        // by the paths they were built with (`docs/macos.md`).
        if let Some(contents) = folder.parent().filter(|_| folder.ends_with("Contents/MacOS")) {
            roots.push((contents.join("Resources").join("gstreamer"), true));
        }
    }
    if let Some(root) = std::env::var_os("GSTREAMER_1_0_ROOT_MSVC_X86_64") {
        roots.push((PathBuf::from(root), false));
    }
    roots.push((PathBuf::from(r"C:\Program Files\gstreamer\1.0\msvc_x86_64"), false));
    roots.push((PathBuf::from(r"C:\gstreamer\1.0\msvc_x86_64"), false));
    // Windows loads GStreamer's libraries from `bin`; a Mac's are in `lib`, found by the
    // programs' own run paths, so only the plugins' folder tells that one is there.
    let sign = if cfg!(target_os = "macos") { PathBuf::from("lib").join("gstreamer-1.0") } else { PathBuf::from("bin") };
    roots.into_iter().find(|(root, _)| root.join(&sign).is_dir())
}

/// GStreamer's `bin` folder, which the output process needs on its PATH to play video.
pub fn gstreamer_bin() -> Option<PathBuf> {
    gstreamer_root().map(|(root, _)| root.join("bin"))
}

/// Lets a program Artosia starts find GStreamer. The files that came with Artosia are a
/// GStreamer of their own: it reads only its own plugins and keeps its own plugin cache, so
/// an installed one neither feeds it nor is disturbed by it. GStreamer's "Running GStreamer
/// Applications" page: without `GST_PLUGIN_SYSTEM_PATH` it "will fill in this list for you",
/// and `GST_REGISTRY` is for "a separate environment which should not affect the default cache".
pub fn with_gstreamer(command: &mut std::process::Command) {
    let Some((root, bundled)) = gstreamer_root() else { return };
    let mut paths = vec![root.join("bin")];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        command.env("PATH", joined);
    }
    if bundled {
        command.env("GST_PLUGIN_SYSTEM_PATH_1_0", root.join("lib").join("gstreamer-1.0"));
        command.env("GST_PLUGIN_PATH_1_0", "");
        command.env("GST_REGISTRY_1_0", std::env::temp_dir().join("artosia-gstreamer-registry.bin"));
    }
}

fn output_program() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let name = |plain: bool| format!("artosia-output{}{}", if plain { "-plain" } else { "" }, if cfg!(windows) { ".exe" } else { "" });
    // The projector program that plays video does not start at all on a computer without
    // GStreamer: Windows cannot load it ("gio-2.0-0.dll: cannot open", tried 2026-11-10). A
    // release carries a twin built without video, so such a computer still shows the words.
    let (video, plain) = (folder.join(name(false)), folder.join(name(true)));
    if plain.is_file() && !can_start(&video) {
        return Some(plain);
    }
    Some(video).filter(|path| path.is_file())
}

/// Whether a program built on GStreamer (the projector that plays video, the streaming
/// program) can start on this computer. On Windows it needs GStreamer's folder. Elsewhere it
/// links a GStreamer outside itself, the system's on Linux and the app bundle's on a Mac, so
/// the program itself is asked: started with `--probe` it ends at once, and without the
/// libraries the system's loader ends it with an error before it runs.
pub fn can_start(video: &std::path::Path) -> bool {
    if cfg!(windows) {
        return gstreamer_bin().is_some();
    }
    use std::process::Stdio;
    std::process::Command::new(video).arg("--probe").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|status| status.success())
}

fn spawn_output() -> Result<(), String> {
    let program = output_program().ok_or_else(|| t::OUTPUT_MISSING().to_string())?;
    let mut command = std::process::Command::new(program);
    // Where its windows go arrives over the socket, so it opens nothing it was not asked for.
    command.arg("--port").arg(PORT.to_string());
    with_gstreamer(&mut command);
    command.stdin(std::process::Stdio::null());
    trace(|| format!("starting the output: {command:?}"));
    command.spawn().map(|_| ()).map_err(|error| t::output_failed(&error.to_string()))
}

/// Connects to the output. A port nobody listens on is refused at once, except where a firewall
/// drops the refusal: the system would then wait two minutes, with the window not yet open.
fn reach_output() -> std::io::Result<TcpStream> {
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)), Duration::from_millis(500))
}

/// Asks an output process that is already running to close, and gives it a moment to.
pub fn quit_stale_output() {
    if let Ok(mut stream) = reach_output() {
        let _ = stream.write_all(encode(&ToOutput::Quit).as_bytes());
        std::thread::sleep(Duration::from_millis(600));
    }
}

fn set(status: &Arc<Mutex<LinkStatus>>, waker: &Waker, change: impl FnOnce(&mut LinkStatus)) {
    if let Ok(mut status) = status.lock() {
        change(&mut status);
    }
    waker();
}

/// What the worker keeps to resend to an output that connects later.
#[derive(Default)]
struct Last {
    state: Option<ToOutput>,
}

/// Talks to one connected output until the socket breaks. Returns true when asked to quit.
fn serve(stream: TcpStream, rx: &Receiver<ToOutput>, last: &mut Last, options: &Arc<Mutex<OutputOptions>>, status: &Arc<Mutex<LinkStatus>>, live: &Arc<LivePicture>, waker: &Waker) -> bool {
    let _ = stream.set_nodelay(true);
    let Ok(reader) = stream.try_clone() else { return false };
    let (reader_status, reader_waker, reader_live) = (status.clone(), waker.clone(), live.clone());
    std::thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut line = String::new();
        loop {
            line.clear();
            if !matches!(reader.read_line(&mut line), Ok(read) if read > 0) {
                break;
            }
            match decode::<FromOutput>(&line) {
                Some(FromOutput::Hello { displays, audience, stage, video, cameras }) => set(&reader_status, &reader_waker, |s| {
                    trace(|| format!("hello: {} screens, projector {audience:?}, stage {stage:?}, video {video}", displays.len()));
                    s.cameras = cameras;
                    s.displays = displays;
                    s.audience = audience;
                    s.stage = stage;
                    s.video = video;
                }),
                Some(FromOutput::MediaError(reason)) => set(&reader_status, &reader_waker, |s| s.media_error = Some(reason).filter(|reason| !reason.is_empty())),
                Some(FromOutput::ProjectorHidden) => set(&reader_status, &reader_waker, |s| s.hidden_here = true),
                Some(FromOutput::Picture { width, height }) => {
                    // The pixels follow the line. A size that cannot be means the rest cannot be read either.
                    let Some(length) = artosia_slides::preview::length(width, height) else { break };
                    let mut rgb = vec![0; length];
                    if reader.read_exact(&mut rgb).is_err() {
                        break;
                    }
                    if reader_live.accept(width, height, artosia_slides::preview::rgba(&rgb)) {
                        set(&reader_status, &reader_waker, |s| s.pictures += 1);
                    }
                }
                Some(FromOutput::VideoNow { width, height, rate, held }) => set(&reader_status, &reader_waker, |s| s.video_now = (width > 0).then_some((width, height, rate, held))),
                Some(FromOutput::PreviewEnd) if reader_live.drop_picture() => set(&reader_status, &reader_waker, |s| s.pictures += 1),
                Some(FromOutput::MediaEnded { id }) => set(&reader_status, &reader_waker, |s| s.ended.push(id)),
                Some(FromOutput::MediaPlaying { id, position_ms, length_ms }) => set(&reader_status, &reader_waker, |s| s.playing = Some((id, position_ms, length_ms))),
                Some(FromOutput::PreviewEnd) | None => {}
            }
        }
        // The projector is gone, and with it the picture.
        if reader_live.drop_picture() {
            set(&reader_status, &reader_waker, |s| s.pictures += 1);
        }
    });
    set(status, waker, |s| {
        s.connected = true;
        s.problem = None;
        s.waiting_since = None;
    });
    trace(|| "connected to the output".to_string());
    let mut stream = stream;
    // Where to show comes before what to show, so nothing flashes on the wrong screen.
    let place = options.lock().map(|options| options.place()).unwrap_or(ToOutput::Place { audience: None, stage: None, stage_window: false, here: false, off: false });
    if stream.write_all(encode(&place).as_bytes()).is_err() {
        return false;
    }
    if let Some(state) = last.state.as_ref()
        && stream.write_all(encode(state).as_bytes()).is_err()
    {
        return false;
    }
    loop {
        let first = match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => {
                // An empty line tells a dead socket from an idle one.
                if stream.write_all(b"\n").is_err() {
                    return false;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return true,
        };
        // Only the newest state matters; a burst of key presses sends one line.
        let mut batch = vec![first];
        while let Ok(more) = rx.try_recv() {
            batch.push(more);
        }
        let newest_state = batch.iter().rposition(|message| matches!(message, ToOutput::State(_)));
        // Kept before it is written: a projector that died meanwhile is told it when it is back.
        if let Some(at) = newest_state {
            last.state = Some(batch[at].clone());
        }
        for (i, message) in batch.iter().enumerate() {
            if matches!(message, ToOutput::State(_)) && Some(i) != newest_state {
                continue;
            }
            if stream.write_all(encode(message).as_bytes()).is_err() {
                return false;
            }
            if matches!(message, ToOutput::Quit) {
                return true;
            }
        }
    }
}

impl Link {
    /// Starts the worker that keeps the output process running and connected.
    pub fn start(&mut self, waker: Waker, options: OutputOptions) {
        if self.tx.is_some() {
            return;
        }
        if let Ok(mut current) = self.options.lock() {
            *current = options;
        }
        let (tx, rx) = channel::<ToOutput>();
        self.tx = Some(tx);
        let (status, options, live) = (self.status.clone(), self.options.clone(), self.live.clone());
        set(&status, &waker, |s| s.waiting_since = Some(Instant::now()));
        std::thread::spawn(move || {
            let mut last = Last::default();
            let mut spawned: Option<Instant> = None;
            // Starts since the output last answered; it should answer the first.
            let mut starts = 0u32;
            loop {
                match reach_output() {
                    Ok(stream) => {
                        starts = 0;
                        if serve(stream, &rx, &mut last, &options, &status, &live, &waker) {
                            return;
                        }
                        set(&status, &waker, |s| {
                            s.connected = false;
                            s.waiting_since = Some(Instant::now());
                        });
                    }
                    Err(_) => {
                        // A message sent while nothing listens is still wanted once something does.
                        while let Ok(message) = rx.try_recv() {
                            match message {
                                ToOutput::State(_) => last.state = Some(message),
                                ToOutput::Quit => return,
                                ToOutput::Identify(_) | ToOutput::Place { .. } => {}
                            }
                        }
                        let due = spawned.is_none_or(|at| at.elapsed() > Duration::from_secs(5));
                        if due {
                            spawned = Some(Instant::now());
                            starts += 1;
                            if let Err(problem) = spawn_output() {
                                set(&status, &waker, |s| s.problem = Some(problem));
                            } else if starts > 2 {
                                // It starts and dies each time: with video built in, a missing
                                // GStreamer does exactly this.
                                set(&status, &waker, |s| s.problem = Some(t::OUTPUT_KEEPS_CLOSING().to_string()));
                            }
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        });
    }

    /// The picture of the projector's moving background for a screen drawn with `look`.
    pub fn live_picture(&self, look: &Look, playing: &Look) -> Option<&Pixels> {
        self.live.for_look(look, playing)
    }

    /// The newest picture of the video item in front, which the previews draw over the background.
    pub fn item_picture(&self) -> Option<&Pixels> {
        self.live.current()
    }

    /// Hands the previews a picture as if the output had sent it, for headless renders.
    pub fn inject_live_picture(&self, width: u32, height: u32, rgba: Vec<u8>) {
        self.live.accept(width, height, rgba);
    }

    pub fn is_started(&self) -> bool {
        self.tx.is_some()
    }

    pub fn send(&self, message: ToOutput) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(message);
        }
    }

    /// The height and refreshes a second of the screen the projector is on, once known.
    pub fn projector_screen(&self) -> Option<(u32, u32)> {
        let status = self.status.lock().ok()?;
        status.audience.and_then(|at| status.displays.get(at)).filter(|display| display.height > 0).map(|display| (display.height, if display.rate == 0 { 60 } else { display.rate }))
    }

    /// The size in pixels of the screen the projector is on, once the output has reported its
    /// screens; None before that, with no projector, or for a screen that gave no size.
    pub fn projector_size(&self) -> Option<(u32, u32)> {
        let status = self.status.lock().ok()?;
        status.audience.and_then(|at| status.displays.get(at)).map(|display| (display.width, display.height)).filter(|(width, height)| *width > 0 && *height > 0)
    }

    pub fn status(&self) -> LinkStatus {
        self.status.lock().map(|status| status.clone()).unwrap_or_default()
    }

    /// Moves the projector and the stage view, or turns the projector off, without
    /// restarting anything: the picture on a screen that stays is not interrupted.
    pub fn place(&self, options: OutputOptions) {
        let message = options.place();
        if let Ok(mut current) = self.options.lock() {
            *current = options;
        }
        self.send(message);
    }

    /// The rundown items that ended and where the item in front is, since this was last asked.
    pub fn take_media(&self) -> (Vec<u64>, Option<(u64, u64, u64)>) {
        self.status.lock().map(|mut status| (std::mem::take(&mut status.ended), status.playing.take())).unwrap_or_default()
    }

    /// Hands the operator what the projector would have said about its items, for tests.
    #[cfg(test)]
    pub fn inject_media(&self, ended: &[u64], playing: Option<(u64, u64, u64)>) {
        if let Ok(mut status) = self.status.lock() {
            status.ended.extend_from_slice(ended);
            status.playing = playing.or(status.playing);
        }
    }

    /// Whether the projector has said anything since this was last asked, so the window draws it.
    /// Waking the window only runs its poll, which draws nothing by itself.
    pub fn changed(&mut self) -> bool {
        let status = self.status();
        let changed = status != self.drawn;
        self.drawn = status;
        changed
    }

    /// Whether the person at the projector window closed it since this was last asked.
    pub fn take_hidden_here(&self) -> bool {
        self.status.lock().map(|mut status| std::mem::take(&mut status.hidden_here)).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use artosia_slides::look::Background;

    fn look(background: Background) -> Look {
        Look { background, ..Look::default() }
    }

    /// Writes a state to an output that is gone. This computer only, on a port the system picks.
    #[test]
    fn a_state_the_projector_died_on_is_told_to_the_next_one() {
        use artosia_slides::frame::OutputState;
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap_or_else(|error| panic!("{error}"));
        let address = listener.local_addr().unwrap_or_else(|error| panic!("{error}"));
        let stream = TcpStream::connect(address).unwrap_or_else(|error| panic!("{error}"));
        // It is told where to show, and dies.
        std::thread::spawn(move || {
            let mut place = String::new();
            if let Ok((output, _)) = listener.accept() {
                let _ = BufReader::new(output).read_line(&mut place);
            }
        });
        let (tx, rx) = channel();
        // More than any socket holds, so the write cannot end before the other side has gone.
        let _ = tx.send(ToOutput::State(Box::new(OutputState { black: true, message: "x".repeat(32 << 20), ..OutputState::default() })));
        let waker: Waker = Arc::new(|| {});
        let mut last = Last::default();
        assert!(!serve(stream, &rx, &mut last, &Arc::default(), &Arc::default(), &Arc::default(), &waker));
        assert!(matches!(last.state, Some(ToOutput::State(state)) if state.black));
    }

    #[test]
    fn what_the_projector_says_is_drawn_once() {
        let mut link = Link::default();
        assert!(!link.changed());
        let waker: Waker = Arc::new(|| {});
        set(&link.status, &waker, |s| s.video_now = Some((1920, 1080, 30, false)));
        assert!(link.changed(), "a new size");
        assert!(!link.changed());
        set(&link.status, &waker, |s| s.media_error = Some("camera-far".to_string()));
        assert!(link.changed(), "a camera that went");
    }

    #[test]
    fn the_operator_drops_the_picture_when_the_background_is_no_longer_moving() {
        let link = Link::default();
        let camera = look(Background::Camera(String::new()));
        assert!(link.live_picture(&camera, &camera).is_none(), "nothing arrived yet");
        assert!(link.live.accept(2, 1, vec![0; 8]), "the first picture is told");
        assert!(!link.live.accept(2, 1, vec![0; 8]), "later ones are not");
        assert!(link.live_picture(&camera, &camera).is_some());
        // The look changes to a picture, a colour or another video: the projector no longer plays it.
        let colour = look(Background::Solid([0, 0, 0]));
        assert!(link.live_picture(&colour, &colour).is_none());
        assert!(link.live_picture(&look(Background::Image("a.png".into())), &camera).is_none());
        assert!(link.live_picture(&look(Background::Video("a.mp4".into())), &camera).is_none(), "another look's video");
        assert!(link.live_picture(&camera, &colour).is_none(), "the projector plays a colour now");
        // The output says the video ended.
        assert!(link.live.drop_picture());
        assert!(link.live_picture(&camera, &camera).is_none());
        assert!(!link.live.drop_picture(), "nothing left to drop");
    }
}
