//! One destination: its own small pipeline (mux and sink), fed from the hub.
//!
//! A destination that loses its connection tears its pipeline down and builds a new one after
//! a growing pause. The encoder and the other destinations are not touched. A new session
//! starts on a keyframe and its timestamps start at zero, as a new connection expects.

use crate::args::Destination;
use crate::backoff::{Backoff, HEALTHY_AFTER_SECS};
use crate::capture::sleep_unless;
use crate::hub::{Hub, Packet};
use crate::report::Reporter;
use crate::status::State;
use crate::trouble::{Topic, Trouble};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A destination waiting for its connection more than this long with data piling up is given up
/// on and rebuilt.
const STALL_LIMIT: Duration = Duration::from_secs(20);
/// The most data one destination may hold unsent before it skips ahead to a keyframe.
const BACKLOG_BYTES: u64 = 8 * 1024 * 1024;
/// A service that takes the connection and drops it this many times in a row does not want
/// this stream: what a wrong key looks like at one that says nothing.
const TURNED_AWAY: u32 = 3;
/// How long a connection holds before what was wrong with the last one is over. A service that
/// turns a stream away answers first, and would clear the words that say so each time.
const STEADY: Duration = Duration::from_secs(5);

pub struct DestHandle {
    pub label: String,
    /// It goes to a service and not into a file.
    pub networked: bool,
    state: Arc<AtomicU8>,
    thread: Option<JoinHandle<()>>,
}

fn encode_state(s: State) -> u8 {
    match s {
        State::Starting => 0,
        State::Live => 1,
        State::Reconnecting => 2,
        State::Stopped => 3,
    }
}

fn decode_state(v: u8) -> State {
    match v {
        1 => State::Live,
        2 => State::Reconnecting,
        3 => State::Stopped,
        _ => State::Starting,
    }
}

impl DestHandle {
    pub fn state(&self) -> State {
        decode_state(self.state.load(Ordering::SeqCst))
    }

    /// Waits for the thread, at most `limit`. Returns false when it is still running.
    pub fn join(&mut self, limit: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < limit {
            if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
                if let Some(t) = self.thread.take() {
                    let _ = t.join();
                }
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

/// What a destination thread shares with the rest of the program.
#[derive(Clone)]
pub struct Context {
    pub hub: Arc<Hub>,
    pub reporter: Arc<Reporter>,
    /// Set to stop at once without finishing files.
    pub abort: Arc<AtomicBool>,
}

pub fn spawn(dest: Destination, ctx: Context) -> DestHandle {
    let label = ctx.reporter.redactor().label(&dest);
    let networked = !matches!(dest, Destination::Record(_));
    let state = Arc::new(AtomicU8::new(encode_state(State::Starting)));
    let thread = {
        let state = Arc::clone(&state);
        std::thread::Builder::new()
            .name("destination".into())
            .spawn(move || run(dest, state, ctx))
            .ok()
    };
    DestHandle {
        label,
        networked,
        state,
        thread,
    }
}

struct Session {
    pipeline: gst::Pipeline,
    sink: gst::Element,
    networked: bool,
    vsrc: gst_app::AppSrc,
    asrc: gst_app::AppSrc,
}

enum Outcome {
    /// The encoder ended and the file or stream was closed properly.
    Finished,
    Aborted,
    Failed(Failure),
}

struct Failure {
    detail: String,
    /// The service said this stream is not allowed.
    refused: bool,
}

/// Where a session's own time starts. It is set once: a muxer holds a time that goes back at
/// the last one it saw, so starting over inside a connection left every later packet with one
/// and the same time (`gstflvmux.c`, "Got backwards dts").
#[derive(Default)]
struct Start {
    at: Option<gst::ClockTime>,
    /// Frames are let go until the next keyframe.
    skipping: bool,
}

impl Start {
    fn new() -> Self {
        Self { at: None, skipping: true }
    }

    /// Whether a frame at `pts` goes out.
    fn lets(&mut self, key: bool, pts: Option<gst::ClockTime>) -> bool {
        if self.skipping && !key {
            return false;
        }
        self.skipping = false;
        self.at = self.at.or(pts);
        self.at.is_some()
    }
}

fn run(dest: Destination, state: Arc<AtomicU8>, ctx: Context) {
    let set = |s: State| state.store(encode_state(s), Ordering::SeqCst);
    let networked = !matches!(dest, Destination::Record(_));
    let mut backoff = Backoff::new();
    let mut turned_away = 0;
    let mut first = true;
    loop {
        if ctx.abort.load(Ordering::SeqCst) {
            break;
        }
        set(if first {
            State::Starting
        } else {
            State::Reconnecting
        });
        first = false;
        let Some((vcaps, acaps)) = wait_for_caps(&ctx) else {
            break;
        };
        let sub = ctx.hub.subscribe();
        let session = match build(&dest, &vcaps, &acaps) {
            Ok(s) => s,
            Err(msg) => {
                ctx.reporter.trouble(if networked { Trouble::Address } else { Trouble::RecordingStopped }, Some(&msg));
                set(State::Stopped);
                return;
            }
        };
        if networked {
            ctx.hub.fresh_connection();
        }
        ctx.hub.request_keyframe();
        let started = Instant::now();
        let mut was_up = false;
        let outcome = pump(&session, &sub, &ctx, &state, &mut was_up);
        let lived = started.elapsed();
        let _ = session.pipeline.set_state(gst::State::Null);
        match outcome {
            Outcome::Finished | Outcome::Aborted => break,
            Outcome::Failed(Failure { detail, refused }) => {
                if !networked {
                    ctx.reporter.trouble(Trouble::RecordingStopped, Some(&detail));
                    set(State::Stopped);
                    return;
                }
                let healthy = lived >= Duration::from_secs(HEALTHY_AFTER_SECS);
                if healthy {
                    backoff.reset();
                }
                turned_away = if was_up && !healthy { turned_away + 1 } else { 0 };
                let pause = backoff.next_pause();
                set(State::Reconnecting);
                let trouble = if refused || turned_away >= TURNED_AWAY {
                    Trouble::Refused
                } else if was_up {
                    Trouble::Lost
                } else {
                    Trouble::Unreachable
                };
                ctx.reporter.trouble(trouble, Some(&format!("again in {} s: {detail}", pause.as_secs())));
                sleep_unless(&ctx.abort, pause);
            }
        }
    }
    set(State::Stopped);
}

fn wait_for_caps(ctx: &Context) -> Option<(gst::Caps, gst::Caps)> {
    loop {
        if ctx.abort.load(Ordering::SeqCst) {
            return None;
        }
        if let Some(c) = ctx.hub.caps() {
            return Some(c);
        }
        if ctx.hub.finished.load(Ordering::SeqCst) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn appsrc(caps: &gst::Caps) -> Result<gst_app::AppSrc, String> {
    Ok(gst_app::AppSrc::builder()
        .caps(caps)
        .format(gst::Format::Time)
        // Not live: the muxer then waits for both streams and orders them by timestamp.
        .is_live(false)
        .block(false)
        .build())
}

fn make(factory: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(factory)
        .build()
        .map_err(|_| format!("GStreamer's {factory} is not installed."))
}

fn build(dest: &Destination, vcaps: &gst::Caps, acaps: &gst::Caps) -> Result<Session, String> {
    let pipeline = gst::Pipeline::new();
    let vsrc = appsrc(vcaps)?;
    let asrc = appsrc(acaps)?;
    let vparse = make("h264parse")?;
    let aparse = make("aacparse")?;
    let (mux, sink) = match dest {
        Destination::Rtmp(url) => {
            let mux = make("flvmux")?;
            mux.set_property("streamable", true);
            let sink = make("rtmp2sink")?;
            sink.set_property("location", url.as_str());
            sink.set_property("sync", false);
            (mux, sink)
        }
        Destination::Srt(uri) => {
            let mux = make("mpegtsmux")?;
            let sink = make("srtsink")?;
            sink.set_property("uri", uri.as_str());
            sink.set_property("sync", false);
            sink.set_property("wait-for-connection", false);
            (mux, sink)
        }
        Destination::Record(path) => {
            let mux = make("mp4mux")?;
            // A piece a second, so a crash or a power cut costs the last second and not the
            // file; a clean stop still writes one index for the whole of it.
            mux.set_property("fragment-duration", 1000u32);
            mux.set_property_from_str("fragment-mode", "first-moov-then-finalise");
            let sink = make("filesink")?;
            sink.set_property("location", path.to_string_lossy().as_ref());
            sink.set_property("sync", false);
            (mux, sink)
        }
    };
    let vsrc_e: gst::Element = vsrc.clone().upcast();
    let asrc_e: gst::Element = asrc.clone().upcast();
    pipeline
        .add_many([&vsrc_e, &asrc_e, &vparse, &aparse, &mux, &sink])
        .map_err(|e| e.to_string())?;
    gst::Element::link_many([&vsrc_e, &vparse, &mux]).map_err(|e| e.to_string())?;
    gst::Element::link_many([&asrc_e, &aparse, &mux]).map_err(|e| e.to_string())?;
    mux.link(&sink).map_err(|e| e.to_string())?;
    pipeline
        .set_state(gst::State::Playing)
        .map_err(|_| "The pipeline would not start.".to_string())?;
    Ok(Session {
        pipeline,
        sink,
        networked: !matches!(dest, Destination::Record(_)),
        vsrc,
        asrc,
    })
}

fn bus_problem(session: &Session) -> Option<Failure> {
    let bus = session.pipeline.bus()?;
    let msg = bus.pop_filtered(&[gst::MessageType::Error])?;
    if let gst::MessageView::Error(e) = msg.view() {
        let debug = e.debug().map(|d| d.to_string()).unwrap_or_default();
        return Some(Failure { detail: format!("{} {}", e.error(), debug).trim().to_string(), refused: e.error().matches(gst::ResourceError::NotAuthorized) });
    }
    None
}

fn pump(
    session: &Session,
    sub: &crate::hub::Subscription,
    ctx: &Context,
    state: &AtomicU8,
    was_up: &mut bool,
) -> Outcome {
    let mut start = Start::new();
    let mut first_push: Option<Instant> = None;
    let mut backlog_since: Option<Instant> = None;
    let mut unanswered: Option<Instant> = None;
    loop {
        if ctx.abort.load(Ordering::SeqCst) {
            return Outcome::Aborted;
        }
        if let Some(problem) = bus_problem(session) {
            return Outcome::Failed(problem);
        }
        if sub.overflowed.swap(false, Ordering::SeqCst) {
            while sub.rx.try_recv().is_ok() {}
            start.skipping = true;
            ctx.hub.request_keyframe();
        }
        match sub.rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Packet::Video(sample)) => {
                let Some(buffer) = sample.buffer_owned() else {
                    continue;
                };
                let key = !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT);
                if !start.lets(key, buffer.pts()) {
                    continue;
                }
                let Some(off) = start.at else { continue };
                if session.vsrc.current_level_bytes() > BACKLOG_BYTES {
                    // The connection is not taking data. Skip to the next keyframe.
                    ctx.hub.frames_dropped.fetch_add(1, Ordering::Relaxed);
                    start.skipping = true;
                    if *was_up {
                        ctx.reporter.trouble(Trouble::Slow, None);
                    }
                    backlog_since.get_or_insert_with(Instant::now);
                    continue;
                }
                if let Some(rebased) = rebase(buffer, off)
                    && session.vsrc.push_buffer(rebased).is_ok()
                {
                    first_push.get_or_insert_with(Instant::now);
                }
            }
            Ok(Packet::Audio(sample)) => {
                let (Some(off), Some(buffer)) = (start.at, sample.buffer_owned()) else {
                    continue;
                };
                if session.asrc.current_level_bytes() > BACKLOG_BYTES {
                    continue;
                }
                if let Some(rebased) = rebase(buffer, off) {
                    let _ = session.asrc.push_buffer(rebased);
                }
            }
            Ok(Packet::End) => return finish(session, ctx),
            Err(RecvTimeoutError::Timeout) => {
                if ctx.hub.finished.load(Ordering::SeqCst) {
                    return finish(session, ctx);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return finish(session, ctx),
        }
        let backlog = session.vsrc.current_level_bytes() > BACKLOG_BYTES / 2;
        if backlog {
            let since = backlog_since.get_or_insert_with(Instant::now);
            if since.elapsed() > STALL_LIMIT {
                return Outcome::Failed(Failure { detail: "The connection stopped taking data.".to_string(), refused: false });
            }
        } else {
            backlog_since = None;
        }
        // Live once the pipeline plays, has been fed for a second, and the sink says it is
        // connected. srtsink keeps retrying by itself, so for SRT the sink's statistics are
        // the truth: they only carry the round-trip time while a receiver is attached.
        let fed = first_push.is_some_and(|t| t.elapsed() >= Duration::from_secs(1));
        let up = fed
            && session.pipeline.current_state() == gst::State::Playing
            && connected(&session.sink);
        if up {
            if session.networked {
                // What waits before the service has answered says nothing about the line.
                if let Some(kbps) = ctx.hub.unsent(session.vsrc.current_level_bytes()) {
                    ctx.reporter.info(&format!("The stream is now {kbps} kbit/s, to fit the connection."));
                }
                if !backlog && first_push.is_some_and(|t| t.elapsed() >= STEADY) {
                    ctx.reporter.over(Topic::Stream);
                }
            }
            state.store(encode_state(State::Live), Ordering::SeqCst);
            *was_up = true;
            unanswered = None;
        } else if fed {
            if *was_up {
                state.store(encode_state(State::Reconnecting), Ordering::SeqCst);
            }
            // srtsink never fails: it is silent for as long as nobody answers.
            if unanswered.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(15) {
                unanswered = Some(Instant::now());
                ctx.reporter.trouble(if *was_up { Trouble::Lost } else { Trouble::Unreachable }, None);
            }
        }
    }
}

/// Whether the sink has a peer. rtmp2sink counts the bytes the server sent back, and
/// none have come before the server answers; srtsink keeps retrying by itself and carries the round-trip time only
/// while a receiver is attached. A file has no peer to wait for.
fn connected(sink: &gst::Element) -> bool {
    let name = sink.factory().map(|f| f.name().to_string());
    match name.as_deref() {
        Some("srtsink") => stats(sink).is_some_and(|s| s.has_field("rtt-ms")),
        // The server has answered at least one command (connect, createStream, publish).
        Some("rtmp2sink") => stats(sink)
            .and_then(|s| s.get::<u64>("in-bytes-total").ok())
            .is_some_and(|n| n > 0),
        _ => true,
    }
}

fn stats(sink: &gst::Element) -> Option<gst::Structure> {
    sink.property::<Option<gst::Structure>>("stats")
}

/// A copy of the buffer with its timestamps moved so the session starts at zero.
fn rebase(buffer: gst::Buffer, offset: gst::ClockTime) -> Option<gst::Buffer> {
    let pts = buffer.pts()?.checked_sub(offset)?;
    let dts = buffer.dts().and_then(|d| d.checked_sub(offset));
    let mut buffer = buffer;
    {
        let b = buffer.make_mut();
        b.set_pts(pts);
        b.set_dts(dts);
    }
    Some(buffer)
}

/// Ends the streams and waits for the muxer and sink to close the file or the connection.
fn finish(session: &Session, ctx: &Context) -> Outcome {
    let _ = session.vsrc.end_of_stream();
    let _ = session.asrc.end_of_stream();
    let Some(bus) = session.pipeline.bus() else {
        return Outcome::Finished;
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !ctx.abort.load(Ordering::SeqCst) {
        if let Some(msg) = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(200),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        ) {
            return match msg.view() {
                gst::MessageView::Error(e) => {
                    if !session.networked {
                        ctx.reporter.trouble(Trouble::RecordingUnclean, Some(&e.error().to_string()));
                    }
                    Outcome::Finished
                }
                _ => Outcome::Finished,
            };
        }
    }
    Outcome::Finished
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(ms: u64) -> Option<gst::ClockTime> {
        Some(gst::ClockTime::from_mseconds(ms))
    }

    #[test]
    fn a_skip_inside_a_connection_does_not_start_its_time_over() {
        let mut start = Start::new();
        assert!(!start.lets(false, at(500)), "a session begins on a keyframe");
        assert!(start.lets(true, at(1000)));
        assert!(start.lets(false, at(1033)));
        // The line stalled: frames are let go up to the next keyframe, minutes in.
        start.skipping = true;
        assert!(!start.lets(false, at(120_000)));
        assert!(start.lets(true, at(122_000)));
        assert_eq!(start.at, at(1000), "122 s minus 1 s, never zero again");
    }

    /// What a crash leaves: the pipeline is dropped with no end of stream, and the file plays.
    #[test]
    fn a_recording_cut_off_in_the_middle_still_plays() {
        gst::init().unwrap();
        if ["videotestsrc", "x264enc", "voaacenc", "mp4mux", "uridecodebin"].iter().any(|name| gst::ElementFactory::find(name).is_none()) {
            eprintln!("skipped: this GStreamer cannot make a test recording");
            return;
        }
        let file = std::env::temp_dir().join(format!("artosia-cut-{}.mp4", std::process::id()));
        let source = gst::parse::launch(
            "videotestsrc num-buffers=150 ! video/x-raw,width=320,height=180,framerate=30/1 ! x264enc tune=zerolatency key-int-max=30 ! h264parse ! video/x-h264,stream-format=byte-stream,alignment=au ! appsink name=v sync=false \
             audiotestsrc wave=silence num-buffers=235 ! audio/x-raw,rate=48000,channels=2 ! voaacenc ! aacparse ! appsink name=a sync=false",
        )
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
        let sink = |name: &str| source.by_name(name).unwrap().downcast::<gst_app::AppSink>().unwrap();
        let (video, audio) = (sink("v"), sink("a"));
        source.set_state(gst::State::Playing).unwrap();
        let all = |sink: &gst_app::AppSink| std::iter::from_fn(|| sink.pull_sample().ok()).collect::<Vec<_>>();
        let (video, audio) = std::thread::scope(|s| {
            let audio = s.spawn(|| all(&audio));
            (all(&video), audio.join().unwrap())
        });
        source.set_state(gst::State::Null).unwrap();
        let session = build(&Destination::Record(file.clone()), &video[0].caps_owned().unwrap(), &audio[0].caps_owned().unwrap()).unwrap();
        let off = video[0].buffer().unwrap().pts().unwrap();
        for sample in &audio {
            session.asrc.push_buffer(rebase(sample.buffer_owned().unwrap(), gst::ClockTime::ZERO).unwrap()).unwrap();
        }
        for sample in &video {
            session.vsrc.push_buffer(rebase(sample.buffer_owned().unwrap(), off).unwrap()).unwrap();
        }
        let whole = Instant::now();
        while session.vsrc.current_level_buffers() > 0 && whole.elapsed() < Duration::from_secs(10) {
            std::thread::yield_now();
        }
        // Read before the pipeline is stopped: this is the file as a power cut leaves it.
        let cut = file.with_extension("cut.mp4");
        std::fs::copy(&file, &cut).unwrap();
        session.pipeline.set_state(gst::State::Null).unwrap();
        let count = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let reader = gst::parse::launch(&format!("filesrc location=\"{}\" ! qtdemux ! h264parse ! appsink name=out sync=false", cut.to_string_lossy().replace('\\', "/"))).unwrap().downcast::<gst::Pipeline>().unwrap();
        let out = reader.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
        reader.set_state(gst::State::Playing).unwrap();
        while out.try_pull_sample(gst::ClockTime::from_seconds(5)).is_some() {
            count.fetch_add(1, Ordering::Relaxed);
        }
        reader.set_state(gst::State::Null).unwrap();
        let _ = (std::fs::remove_file(&file), std::fs::remove_file(&cut));
        let count = count.load(Ordering::Relaxed);
        assert!(count >= 90, "{count} of 150 pictures can be read");
    }
}
