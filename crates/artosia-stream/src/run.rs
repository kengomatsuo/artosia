//! Running a stream: choosing the encoder, starting the parts, printing a line a second, and
//! stopping cleanly.

use crate::args::{Args, Destination, Source};
use crate::capture::{Capture, Latest, Target, sleep_unless};
use crate::dest::{self, Context, DestHandle};
use crate::encode::{self, AudioSource, Encode};
use crate::encoder::{self, Kind};
use crate::hub::{Hub, Packet};
use crate::list;
use crate::redact::Redactor;
use crate::report::Reporter;
use crate::status::{self, DestStatus, Snapshot, State};
use crate::trouble::{Topic, Trouble};
use crate::win;
use gstreamer as gst;
use gstreamer::prelude::*;
use std::io::BufRead;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long an input may be silent before it is said. A prayer is shorter, and a microphone in
/// a room is never this still.
const SILENCE: Duration = Duration::from_secs(30);

/// Runs the program for parsed arguments and returns the exit code.
pub fn run(args: Args) -> i32 {
    win::install_ctrl_handler();
    let code = run_to_end(args);
    win::FINISHED.store(true, Ordering::SeqCst);
    code
}

fn run_to_end(args: Args) -> i32 {
    let reporter = Arc::new(Reporter::new(Redactor::new(&args.destinations), args.status_file.clone()));
    if let Err(e) = gst::init() {
        reporter.trouble(Trouble::NoGstreamer, Some(&e.to_string()));
        return 2;
    }
    // GStreamer's own log lines go to stderr and can carry a stream URL. They stay off unless
    // the operator asks for them with GST_DEBUG.
    if std::env::var_os("GST_DEBUG").is_none() {
        gst::log::set_default_threshold(gst::DebugLevel::None);
    }
    if args.list {
        reporter.emit(&list::list_json());
        return 0;
    }
    // The computer stays on while it sends or records; the screens are the projector's to hold.
    let _awake = keepawake::Builder::default().idle(true).reason("Sending the service").app_name("Artosia").app_reverse_domain("com.matsuokengo.artosia").create().ok();

    // Listing the audio inputs takes seconds, and so does testing the encoder: do both at once.
    let wants_devices = !matches!(args.audio, crate::args::Audio::None);
    let mut devices_thread = Some(std::thread::spawn(move || {
        if wants_devices {
            list::audio_devices()
        } else {
            Vec::new()
        }
    }));

    let quit = Arc::new(AtomicBool::new(false));
    spawn_stdin_reader(Arc::clone(&quit), args.stop_on_eof);
    let mut chosen_audio: Option<AudioSource> = None;
    let mut broken: Vec<Kind> = Vec::new();
    let mut lived = Lived::default();
    loop {
        let mut now = args.clone();
        for destination in &mut now.destinations {
            if let Destination::Record(file) = destination {
                *file = part(file, broken.len());
            }
        }
        // The encoder: the first one that can encode a test picture.
        let Some((kind, skipped)) = choose_encoder(&mut now, &broken) else {
            reporter.trouble(if broken.is_empty() { Trouble::NoEncoder } else { Trouble::EncoderFailed }, None);
            return if broken.is_empty() { 3 } else { 4 };
        };
        for (k, _) in skipped {
            reporter.info(&format!("The encoder {} was skipped.", k.factory()));
        }
        reporter.info(&format!(
            "Encoder: {} ({}), {}x{} at {}, {} kbit/s.",
            kind.factory(),
            if kind.is_hardware() { "hardware" } else { "software" },
            now.width,
            now.height,
            now.fps,
            now.video_kbps
        ));
        // The sound, with a fall back to silence that is said out loud.
        if let Some(thread) = devices_thread.take() {
            let (source, trouble) = list::resolve_audio(&args.audio, &thread.join().unwrap_or_default());
            if let Some(trouble) = trouble {
                reporter.trouble(trouble, None);
            }
            chosen_audio = Some(source);
        }
        let audio = chosen_audio.clone().unwrap_or(AudioSource::Silence);
        match session(&now, kind, &audio, &reporter, &quit, &mut lived) {
            End::Stopped => return 0,
            // A driver that was reset or a chip that gave up: the next encoder takes over, on
            // new connections and in a new file, for this one's cannot be gone on with.
            End::EncoderFailed(why) => {
                reporter.info(&format!("The encoder {} failed and is replaced: {why}", kind.factory()));
                broken.push(kind);
            }
        }
    }
}

/// The name of a recording's next part, after an encoder was replaced.
fn part(file: &std::path::Path, number: usize) -> std::path::PathBuf {
    if number == 0 {
        return file.to_path_buf();
    }
    let stem = file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    file.with_file_name(format!("{stem}-{}.mp4", number + 1))
}

/// What goes on over a replaced encoder.
#[derive(Default)]
struct Lived {
    seconds: u64,
    was_live: bool,
}

enum End {
    Stopped,
    EncoderFailed(String),
}

/// One encoder's run, from its start to the stop or to its failure.
fn session(args: &Args, kind: Kind, audio: &AudioSource, reporter: &Arc<Reporter>, quit: &Arc<AtomicBool>, lived: &mut Lived) -> End {
    let hub = Hub::new();
    let encode = match Encode::start(kind, args, audio, &hub) {
        Ok(e) => e,
        Err(msg) => return End::EncoderFailed(msg),
    };

    // A Mac gives black frames, and no window's title, until the person allows the recording.
    if !win::screen_allowed() {
        reporter.trouble(Trouble::PictureForbidden, None);
    }

    let stop_capture = Arc::new(AtomicBool::new(false));
    let abort = Arc::new(AtomicBool::new(false));
    let latest = Arc::new(Latest::default());

    let capture_thread = {
        let (args, latest, stop, reporter) = (args.clone(), Arc::clone(&latest), Arc::clone(&stop_capture), Arc::clone(reporter));
        std::thread::spawn(move || capture_loop(kind, args, latest, stop, reporter))
    };
    let bridge_thread = {
        let (vsrc, latest, hub, stop) = (encode.vsrc.clone(), Arc::clone(&latest), Arc::clone(&hub), Arc::clone(&stop_capture));
        let fps = args.fps;
        std::thread::spawn(move || encode::bridge_loop(vsrc, latest, hub, fps, stop))
    };

    let ctx = Context {
        hub: Arc::clone(&hub),
        reporter: Arc::clone(reporter),
        abort: Arc::clone(&abort),
    };
    let mut dests: Vec<DestHandle> = args.destinations.iter().cloned().map(|d| dest::spawn(d, ctx.clone())).collect();

    // The status loop.
    let start = Instant::now();
    let mut last_bytes = 0u64;
    let mut failed = None;
    let mut tick = 0u64;
    let has_sound = *audio != AudioSource::Silence;
    loop {
        tick += 1;
        let wake = start + Duration::from_secs(tick);
        while Instant::now() < wake {
            std::thread::sleep(Duration::from_millis(50));
            if should_stop(quit, args) {
                break;
            }
        }
        if should_stop(quit, args) {
            break;
        }
        if let Some(msg) = encode.bus_error() {
            failed = Some(msg);
            break;
        }
        if has_sound {
            if hub.quiet_for() < SILENCE {
                reporter.over(Topic::Sound);
            } else {
                reporter.stands(Trouble::Quiet, None);
            }
        }
        let bytes = hub.bytes_out.load(Ordering::Relaxed);
        let kbps = (bytes.saturating_sub(last_bytes)) * 8 / 1000;
        last_bytes = bytes;
        let mut line = snapshot(&hub, kind, kbps, &dests, lived);
        if line.state == State::Live {
            lived.was_live = true;
            lived.seconds += 1;
            line.seconds_live = lived.seconds;
        }
        reporter.status(&line);
        if dests.iter().all(|d| d.state() == State::Stopped) {
            // Every destination has given up (for example the only recording failed).
            break;
        }
    }

    if win::interrupted() {
        reporter.info(&format!("Console event {}.", win::LAST_EVENT.load(Ordering::SeqCst)));
    }
    // A watchdog: whatever hangs while stopping (a driver, a network call), the program ends.
    let closed = Arc::new(AtomicBool::new(false));
    let watched = Arc::clone(&closed);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(45));
        if !watched.load(Ordering::SeqCst) {
            std::process::exit(5);
        }
    });
    // Stop: the picture first, then flush the encoder, then close each destination.
    stop_capture.store(true, Ordering::SeqCst);
    let _ = capture_thread.join();
    let _ = bridge_thread.join();
    // The end of stream goes in on a helper thread: a pipeline that never received a frame
    // has not finished starting, and sending it an event can block. A failed one flushes nothing.
    if failed.is_none() {
        if hub.frames_encoded.load(Ordering::Relaxed) > 0 {
            std::thread::spawn(encode.finisher());
        }
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline && !hub.finished.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    hub.publish(Packet::End);
    for d in &mut dests {
        if !d.join(Duration::from_secs(15)) {
            reporter.info(&format!("{} did not close in time. It was cut off.", d.label));
            abort.store(true, Ordering::SeqCst);
            d.join(Duration::from_secs(3));
        }
    }
    encode.stop();
    closed.store(true, Ordering::SeqCst);
    if let Some(why) = failed {
        return End::EncoderFailed(why);
    }
    let mut last = snapshot(&hub, kind, 0, &dests, lived);
    last.state = State::Stopped;
    reporter.status(&last);
    End::Stopped
}

fn snapshot(hub: &Hub, kind: Kind, kbps: u64, dests: &[DestHandle], lived: &Lived) -> Snapshot {
    let of = |networked: bool| dests.iter().filter(|d| d.networked == networked).map(DestHandle::state).collect::<Vec<_>>();
    let (services, files) = (of(true), of(false));
    Snapshot {
        state: status::worst(if services.is_empty() { &files } else { &services }, lived.was_live),
        recording: (!files.is_empty()).then(|| status::worst(&files, false)),
        seconds_live: lived.seconds,
        frames_encoded: hub.frames_encoded.load(Ordering::Relaxed),
        frames_dropped: hub.frames_dropped.load(Ordering::Relaxed),
        frames_repeated: hub.frames_repeated.load(Ordering::Relaxed),
        encoder: kind.factory().to_string(),
        bitrate_kbps: kbps,
        destinations: dests.iter().map(|d| DestStatus { name: d.label.clone(), state: d.state() }).collect(),
    }
}

fn should_stop(quit: &AtomicBool, args: &Args) -> bool {
    if quit.load(Ordering::SeqCst) || win::interrupted() {
        return true;
    }
    args.stop_file.as_ref().is_some_and(|p| p.exists())
}

/// Reads stdin. `quit` stops the program. When stdin closes the stream keeps going, unless
/// `stop_on_eof` is set, so an operator crash never ends a live stream.
fn spawn_stdin_reader(quit: Arc<AtomicBool>, stop_on_eof: bool) {
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(l) if l.trim().eq_ignore_ascii_case("quit") => {
                    quit.store(true, Ordering::SeqCst);
                    return;
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        if stop_on_eof {
            quit.store(true, Ordering::SeqCst);
        }
    });
}

/// How much faster than the stream an encoder has to be: the projector is drawn meanwhile.
const ROOM: f64 = 1.5;

/// Tries each encoder with a few test frames. Returns the first that works and the ones skipped.
/// With `auto` it also settles the size and rate: the best the encoder keeps up with.
/// One in `broken` failed in this run and is not tried again.
fn choose_encoder(args: &mut Args, broken: &[Kind]) -> Option<(Kind, Vec<(Kind, String)>)> {
    let mut skipped = Vec::new();
    for kind in encoder::order(args.encoder).into_iter().filter(|kind| !broken.contains(kind)) {
        if !args.auto {
            match probe(kind, args) {
                Ok(_) => return Some((kind, skipped)),
                Err(why) => skipped.push((kind, why)),
            }
            continue;
        }
        let mut rungs = encoder::RUNGS.into_iter().filter(|rung| rung.1 <= args.height.max(720) && rung.2 <= args.fps.max(30)).peekable();
        let mut why = String::new();
        while let Some((width, height, fps, kbps)) = rungs.next() {
            // Sixty a second on the processor would take it from the projector.
            if fps > 30 && !kind.is_hardware() {
                continue;
            }
            let tried = Args { width, height, fps, video_kbps: kbps, ..args.clone() };
            match probe(kind, &tried) {
                // The lowest rung is taken as it is: something slow beats no stream.
                Ok(speed) if speed >= f64::from(fps) * ROOM || rungs.peek().is_none() => {
                    *args = tried;
                    return Some((kind, skipped));
                }
                Ok(_) => {}
                Err(problem) => why = problem,
            }
        }
        skipped.push((kind, why));
    }
    None
}

/// Runs a short test pattern through the encoder, on the same path the real picture takes.
/// Returns how many pictures a second it managed once it was under way.
pub fn probe(kind: Kind, args: &Args) -> Result<f64, String> {
    let pipeline = gst::Pipeline::new();
    let make = |f: &str| {
        gst::ElementFactory::make(f)
            .build()
            .map_err(|_| format!("{f} is missing"))
    };
    let src = make("videotestsrc")?;
    src.set_property("num-buffers", if args.auto { 60i32 } else { 20 });
    let raw = gst::ElementFactory::make("capsfilter")
        .property(
            "caps",
            gst::Caps::builder("video/x-raw")
                .field("width", args.width as i32)
                .field("height", args.height as i32)
                .field("framerate", gst::Fraction::new(args.fps as i32, 1))
                .build(),
        )
        .build()
        .map_err(|e| e.to_string())?;
    let enc = encoder::make(kind, args)?;
    let sink = make("fakesink")?;
    sink.set_property("sync", false);
    let mut chain = vec![src, raw];
    // The same way to the encoder's layout as the real picture takes: on the GPU on Windows,
    // in memory elsewhere.
    if cfg!(windows) {
        chain.push(make("d3d11upload")?);
        chain.push(make("d3d11convert")?);
        chain.push(
            gst::ElementFactory::make("capsfilter")
                .property(
                    "caps",
                    gst::Caps::builder("video/x-raw")
                        .features(["memory:D3D11Memory"])
                        .field("format", "NV12")
                        .build(),
                )
                .build()
                .map_err(|e| e.to_string())?,
        );
        if !kind.takes_gpu_frames() {
            chain.push(make("d3d11download")?);
            #[cfg(windows)]
            chain.extend(crate::capture::to_frame_format(kind)?);
        }
    } else {
        chain.push(make("videoconvert")?);
        chain.push(
            gst::ElementFactory::make("capsfilter")
                .property("caps", gst::Caps::builder("video/x-raw").field("format", kind.frame_format()).build())
                .build()
                .map_err(|e| e.to_string())?,
        );
    }
    // Counted from the first picture that comes out, so an encoder's start is not held against it.
    let seen = Arc::new(std::sync::Mutex::new((0u32, None::<(Instant, Instant)>)));
    if let Some(out) = enc.static_pad("src") {
        let seen = Arc::clone(&seen);
        out.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            if let Ok(mut seen) = seen.lock() {
                let now = Instant::now();
                seen.0 += 1;
                seen.1 = Some((seen.1.map_or(now, |(first, _)| first), now));
            }
            gst::PadProbeReturn::Ok
        });
    }
    chain.push(enc);
    chain.push(sink);
    pipeline.add_many(chain.iter()).map_err(|e| e.to_string())?;
    gst::Element::link_many(chain.iter()).map_err(|e| e.to_string())?;
    let bus = pipeline.bus().ok_or("no bus")?;
    if pipeline.set_state(gst::State::Playing).is_err() {
        let _ = pipeline.set_state(gst::State::Null);
        return Err("would not start".to_string());
    }
    let result = loop {
        match bus.timed_pop_filtered(
            gst::ClockTime::from_seconds(10),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        ) {
            Some(m) => match m.view() {
                gst::MessageView::Eos(_) => {
                    let (count, times) = seen.lock().map(|seen| *seen).unwrap_or_default();
                    let took = times.map_or(0.0, |(first, last)| (last - first).as_secs_f64());
                    break Ok(f64::from(count.saturating_sub(1)) / took.max(0.001));
                }
                gst::MessageView::Error(e) => break Err(e.error().to_string()),
                _ => {}
            },
            None => break Err("timed out".to_string()),
        }
    };
    let _ = pipeline.set_state(gst::State::Null);
    result
}

/// Whether the desktop shares its screens itself, so a window X11 cannot see is asked of it:
/// a Linux desktop under Wayland.
fn shares_screens() -> bool {
    #[cfg(target_os = "linux")]
    return crate::portal::wayland();
    #[cfg(not(target_os = "linux"))]
    false
}

/// The screen the desktop shares: nothing while its dialog is open, then the stream or why
/// there is none.
fn shared_screen() -> Option<Result<Target, String>> {
    #[cfg(target_os = "linux")]
    return crate::portal::shared().map(|answer| answer.clone().map(|(remote, node)| Target::Shared { remote, node }));
    #[cfg(not(target_os = "linux"))]
    None
}

/// Keeps a capture running: finds the window, starts the capture, and starts again when the
/// window goes away and comes back.
fn capture_loop(
    kind: Kind,
    args: Args,
    latest: Arc<Latest>,
    stop: Arc<AtomicBool>,
    reporter: Arc<Reporter>,
) {
    let mut asked = false;
    while !stop.load(Ordering::SeqCst) {
        let target = match &args.source {
            Source::Window(title) => {
                let windows = win::windows();
                win::pick_window(&windows, title, args.window_pid).map(|w| Target::Window(w.handle))
            }
            // X11 knows nothing of a Wayland desktop's screens.
            Source::Monitor(_) if shares_screens() => None,
            Source::Monitor(n) => win::monitors()
                .into_iter()
                .find(|m| m.index == *n)
                .map(|m| Target::Monitor(m.handle)),
        };
        let target = match target {
            Some(target) => Some(target),
            None if shares_screens() => match shared_screen() {
                Some(Ok(target)) => Some(target),
                Some(Err(why)) => {
                    reporter.stands(Trouble::PictureRefused, Some(&why));
                    sleep_unless(&stop, Duration::from_secs(1));
                    continue;
                }
                None => {
                    if !asked {
                        asked = true;
                        reporter.info("This desktop asks before a screen is shared. Choose the projector's screen in its dialog.");
                    }
                    sleep_unless(&stop, Duration::from_millis(300));
                    continue;
                }
            },
            None => None,
        };
        let Some(target) = target else {
            let what = match &args.source {
                Source::Window(t) => format!("The window \"{t}\" is not open."),
                Source::Monitor(n) => format!("Monitor {n} is not connected."),
            };
            reporter.stands(Trouble::PictureGone, Some(&what));
            sleep_unless(&stop, Duration::from_secs(1));
            continue;
        };
        let capture = match Capture::start(kind, &args, target, Arc::clone(&latest)) {
            Ok(c) => c,
            Err(msg) => {
                reporter.stands(Trouble::PictureGone, Some(&msg));
                sleep_unless(&stop, Duration::from_secs(2));
                continue;
            }
        };
        // A Mac starts a capture it was not allowed to make, and gives black.
        if win::screen_allowed() {
            reporter.over(Topic::Picture);
        }
        // Watch the capture until it ends or its window goes.
        let reason = loop {
            if stop.load(Ordering::SeqCst) {
                break None;
            }
            if let Target::Window(h) = target
                && !win::window_exists(h)
            {
                break Some("The window closed.".to_string());
            }
            if let Some(e) = capture.bus_error() {
                break Some(e);
            }
            if capture.ended() {
                break Some("The capture ended.".to_string());
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        if reason.is_some() {
            latest.freeze();
        }
        capture.stop();
        if let Some(reason) = reason {
            reporter.stands(Trouble::PictureGone, Some(&reason));
            sleep_unless(&stop, Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_encoder_goes_on_in_a_file_of_its_own() {
        let file = std::path::Path::new("recordings/service-2026.12.mp4");
        assert_eq!(part(file, 0), file);
        assert_eq!(part(file, 1), std::path::Path::new("recordings/service-2026.12-2.mp4"));
    }

    #[test]
    fn an_encoder_that_failed_is_not_chosen_again() {
        gst::init().unwrap();
        let mut args = Args { width: 320, height: 180, encoder: crate::args::EncoderChoice::X264, ..Args::default() };
        assert!(choose_encoder(&mut args, &[Kind::X264]).is_none());
    }
}
