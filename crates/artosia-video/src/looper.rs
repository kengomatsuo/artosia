//! A looping muted background: playbin3 -> videoconvertscale (even sides, square
//! pixels, the size limit) -> appsink (NV12) -> `Feed`.
//!
//! Looping is a segment seek: the first seek has `FLUSH | SEGMENT`, the pipeline then posts
//! `SEGMENT_DONE` shortly before the end and every one is answered with a non-flushing
//! `SEGMENT` seek back to 0. GStreamer's seeking design doc recommends exactly this for
//! seamless looping. A file whose pipeline posts EOS instead gets a flushing seek on EOS.

use crate::{VideoError, frames, hardware};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use artosia_slides::enhance::Analyst;
use artosia_slides::feed::{self, Feed, LEAD};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PREROLL_TIMEOUT: gst::ClockTime = gst::ClockTime::from_seconds(10);

/// How a loop is started.
#[derive(Clone, Copy, Debug)]
pub struct VideoOptions {
    /// No audio is decoded or played (default true).
    pub muted: bool,
    /// Hardware decoders keep their normal rank; false demotes them so a software decoder is
    /// used (default true). The change is process-wide.
    pub prefer_hardware: bool,
    /// Use only hardware decoders whose factory name starts with this, such as `d3d11` (None:
    /// whichever ranks first). For measuring decoders against each other.
    pub only_decoder: Option<&'static str>,
    /// Decode and download every frame but never push it to the surface. A diagnostic that
    /// separates the decoder's cost from the draw's.
    pub discard_frames: bool,
    /// Sound level when not muted, 0.0 to 1.0 (default 1.0).
    pub volume: f64,
    /// Play again from the start at the end (default true). Off, the end is reported by
    /// [`VideoLoop::ended`] and the last frame stays on the surface.
    pub looping: bool,
    /// Where in the file to begin (default its start), for one taken up again after a fault.
    pub from: Duration,
}

impl Default for VideoOptions {
    fn default() -> Self {
        Self { muted: true, prefer_hardware: true, only_decoder: None, discard_frames: false, volume: 1.0, looping: true, from: Duration::ZERO }
    }
}

/// What a running pipeline reports to its owner.
pub(crate) struct Shared {
    pub(crate) loops: AtomicU64,
    /// A non-looping item reached its end.
    pub(crate) ended: AtomicBool,
    pub(crate) stop: AtomicBool,
    pub(crate) error: Mutex<Option<String>>,
    /// Frames pushed so far.
    pub(crate) frames: AtomicU64,
    started: Instant,
    /// Milliseconds after `started` until which the newest frame is to be seen, plus one; 0
    /// before the first. A recording of a still page holds one frame for many seconds.
    last_frame: AtomicU64,
}

impl Default for Shared {
    fn default() -> Self {
        Self { loops: AtomicU64::new(0), ended: AtomicBool::new(false), stop: AtomicBool::new(false), error: Mutex::new(None), frames: AtomicU64::new(0), started: Instant::now(), last_frame: AtomicU64::new(0) }
    }
}

impl Shared {
    pub(crate) fn set_error(&self, message: String) {
        if let Ok(mut e) = self.error.lock() {
            *e = Some(message);
        }
    }

    /// Restarts the stall clock, for a pipeline that has just begun to play.
    pub(crate) fn began_playing(&self) {
        self.last_frame.fetch_max(self.started.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
    }

    /// A frame that is shown for `length` came.
    pub(crate) fn frame_pushed(&self, length: Option<gst::ClockTime>) {
        self.frames.fetch_add(1, Ordering::Relaxed);
        // A file may name any length; a minute without a new frame is long enough to look.
        let length = length.map_or(0, |length| length.mseconds().min(60_000));
        self.last_frame.store(self.started.elapsed().as_millis() as u64 + length + 1, Ordering::Relaxed);
    }

    /// How long a new frame has been due, or since the pipeline started when none has come.
    pub(crate) fn since_frame(&self) -> Duration {
        let last = self.last_frame.load(Ordering::Relaxed);
        let now = self.started.elapsed();
        if last == 0 { now } else { now.saturating_sub(Duration::from_millis(last - 1)) }
    }

    pub(crate) fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|e| e.clone())
    }
}

/// When a buffer should be on the screen: its running time on the pipeline's clock.
fn due(sink: &gst_app::AppSink, sample: &gst::Sample) -> Option<Instant> {
    let running = sample.segment()?.downcast_ref::<gst::ClockTime>()?.to_running_time(sample.buffer()?.pts()?)?;
    let target = sink.base_time()? + running;
    let now = sink.clock()?.time();
    let here = Instant::now();
    Some(if target >= now { here + Duration::from(target - now) } else { here.checked_sub(Duration::from(now - target)).unwrap_or(here) })
}

/// What a decoded picture goes through: made even, square and no taller than the limit, then
/// handed to `feed`. `sync` waits for each frame's time less `LEAD` (a file); a live camera
/// gives its frames as they come. A picture that is already right passes untouched.
pub(crate) fn make_sink(feed: &Feed, shared: &Arc<Shared>, sync: bool, discard: bool) -> Result<gst::Element, VideoError> {
    let pace = Mutex::new(crate::limits::Pace::default());
    let analyst = Mutex::new((Analyst::default(), Instant::now()));
    let on_frame = {
        let (shared, frames_to) = (shared.clone(), feed.clone());
        move |sink: &gst_app::AppSink| {
            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
            let length = sample.buffer().and_then(|buffer| buffer.duration());
            // A frame over the limit is still a sign of life.
            let wanted = pace.lock().map_or(true, |mut pace| pace.lets(sample.buffer().and_then(|buffer| buffer.pts())));
            if discard || !wanted {
                shared.frame_pushed(length);
                return Ok(gst::FlowSuccess::Ok);
            }
            let turns = sink.static_pad("sink").map_or(0, |pad| frames::orientation(&pad));
            let pushed = frames::frame(&sample, turns).and_then(|mut frame| {
                if let Ok(mut analyst) = analyst.lock() {
                    let since = std::mem::replace(&mut analyst.1, Instant::now()).elapsed();
                    frame.tone = analyst.0.look(&frame, feed::enhance(), since.as_secs_f32());
                }
                let frame = Arc::new(frame);
                crate::tap::offer(&frame);
                let due = if sync { due(sink, &sample) } else { None };
                frames_to.push(frame, due.unwrap_or_else(Instant::now)).map_err(VideoError::Frame)
            });
            match pushed {
                Ok(()) => shared.frame_pushed(length),
                Err(e) => shared.set_error(e.to_string()),
            }
            Ok(gst::FlowSuccess::Ok)
        }
    };
    let sink = gst_app::AppSink::builder().max_buffers(1).drop(true).sync(sync).callbacks(gst_app::AppSinkCallbacks::builder().new_sample(on_frame).build()).build();
    if sync {
        sink.set_property("ts-offset", -(LEAD.as_nanos() as i64));
    }
    let make = |factory: &'static str| gst::ElementFactory::make(factory).build().map_err(|_| VideoError::MissingElement(factory));
    let scale = make("videoconvertscale")?;
    let filter = make("capsfilter")?;
    filter.set_property("caps", crate::limits::picture_caps());
    crate::limits::follow(&filter);
    let bin = gst::Bin::new();
    let broken = |e: gst::glib::BoolError| VideoError::Pipeline(e.to_string());
    bin.add_many([&scale, &filter, sink.upcast_ref()]).map_err(broken)?;
    gst::Element::link_many([&scale, &filter, sink.upcast_ref()]).map_err(broken)?;
    let inner = scale.static_pad("sink").ok_or(VideoError::MissingElement("videoconvertscale"))?;
    let pad = gst::GhostPad::with_target(&inner).map_err(broken)?;
    bin.add_pad(&pad).map_err(broken)?;
    Ok(bin.upcast())
}

/// A running loop. Dropping it stops the pipeline and frees it.
pub struct VideoLoop {
    pipeline: gst::Element,
    shared: Arc<Shared>,
    decoder: Mutex<Option<String>>,
    bus_thread: Option<JoinHandle<()>>,
    /// Why hardware decoding was given up for software, when it was.
    fallback: Option<String>,
}

pub(crate) fn file_uri(path: &Path) -> Result<String, VideoError> {
    if !path.is_file() {
        return Err(VideoError::NotFound(path.to_path_buf()));
    }
    let abs = std::path::absolute(path).map_err(|e| VideoError::Pipeline(e.to_string()))?;
    gst::glib::filename_to_uri(&abs, None)
        .map(|u| u.to_string())
        .map_err(|e| VideoError::Pipeline(e.to_string()))
}

pub(crate) fn playbin3(uri: &str) -> Result<gst::Element, VideoError> {
    if gst::ElementFactory::find("playbin3").is_none() {
        return Err(VideoError::MissingElement("playbin3"));
    }
    gst::ElementFactory::make("playbin3").property("uri", uri).build().map_err(|e| VideoError::Pipeline(e.to_string()))
}

/// Where the sound goes. `playbin3` left alone asks for `autoaudiosink`, a plugin no release
/// carried, and refused every file with sound in it. An output that goes away in the middle,
/// such as the projector's own over HDMI, must not take the picture with it.
fn sound_sink() -> Result<Option<gst::Element>, VideoError> {
    let factory = if cfg!(windows) {
        "wasapi2sink"
    } else if cfg!(target_os = "macos") {
        "osxaudiosink"
    } else {
        // A Linux desktop has a GStreamer of its own, which knows its sound server.
        return Ok(None);
    };
    let sink = gst::ElementFactory::make(factory).build().map_err(|_| VideoError::MissingElement(factory))?;
    if sink.find_property("continue-on-error").is_some() {
        sink.set_property("continue-on-error", true);
    }
    Ok(Some(sink))
}

/// The first error on the bus, if the pipeline posted one.
pub(crate) fn bus_error(pipeline: &gst::Element) -> Option<String> {
    let bus = pipeline.bus()?;
    let msg = bus.pop_filtered(&[gst::MessageType::Error])?;
    match msg.view() {
        gst::MessageView::Error(e) => {
            let debug = e.debug().map(|d| format!(" ({d})")).unwrap_or_default();
            Some(format!("{}{debug}", e.error()))
        }
        _ => None,
    }
}

/// Brings `pipeline` to PAUSED with a decoded first frame, or says why not.
pub(crate) fn preroll(pipeline: &gst::Element) -> Result<(), VideoError> {
    let fail = |pipeline: &gst::Element, fallback: VideoError| {
        let err = bus_error(pipeline).map_or(fallback, VideoError::Pipeline);
        let _ = pipeline.set_state(gst::State::Null);
        err
    };
    if pipeline.set_state(gst::State::Paused).is_err() {
        return Err(fail(pipeline, VideoError::Pipeline("cannot pause the pipeline".into())));
    }
    match pipeline.state(PREROLL_TIMEOUT).0 {
        Ok(gst::StateChangeSuccess::Async) => Err(fail(pipeline, VideoError::Timeout)),
        Ok(_) => Ok(()),
        Err(_) => Err(fail(pipeline, VideoError::Pipeline("pipeline failed to preroll".into()))),
    }
}

/// A seek to `to`. `SEGMENT` makes the pipeline post `SEGMENT_DONE` instead of ending, which
/// is what a seamless loop needs; without it the end is a plain end of stream.
fn segment_seek(pipeline: &gst::Element, to: gst::ClockTime, flush: bool, segment: bool) -> Result<(), gst::glib::BoolError> {
    let mut flags = gst::SeekFlags::empty();
    if segment {
        flags |= gst::SeekFlags::SEGMENT;
    }
    if flush {
        flags |= gst::SeekFlags::FLUSH;
    }
    pipeline.seek(1.0, flags, gst::SeekType::Set, to, gst::SeekType::None, gst::ClockTime::NONE)
}

impl VideoLoop {
    /// Prepares the pipeline (blocks until the first frame is decoded, up to 10 s: call it off
    /// the UI thread) and starts playing. `surface` should already have its waker set. When the
    /// hardware decoder cannot start the file, it is tried again with a software decoder;
    /// [`VideoLoop::fallback`] says why.
    pub fn start(path: &Path, surface: Feed, options: VideoOptions) -> Result<VideoLoop, VideoError> {
        crate::init()?;
        let uri = file_uri(path)?;
        if !options.prefer_hardware {
            hardware::prefer_hardware(false);
            return Self::build(&uri, Some(&surface), options);
        }
        // On Windows the Direct3D 11 decoder comes first: measured on this PC it uses about
        // 60 MB less than the Direct3D 12 one for the same CPU, and it runs on older drivers.
        let family = options.only_decoder.or(if cfg!(windows) { Some("d3d11") } else { None });
        hardware::prefer_hardware(true);
        if let Some(prefix) = family {
            hardware::keep_only(prefix);
        }
        match Self::build(&uri, Some(&surface), options) {
            Ok(video) => Ok(video),
            Err(first @ (VideoError::Pipeline(_) | VideoError::Timeout)) => {
                hardware::prefer_hardware(false);
                let second = Self::build(&uri, Some(&surface), options);
                // Only this file needed software; the next one tries the hardware again.
                hardware::prefer_hardware(true);
                match second {
                    Ok(mut video) => {
                        video.fallback = Some(first.to_string());
                        Ok(video)
                    }
                    Err(second) => Err(VideoError::Pipeline(format!("{first}; software decoding failed too: {second}"))),
                }
            }
            Err(other) => Err(other),
        }
    }

    /// A sound file played on its own (playbin3 with video off); `options.muted`, `prefer_hardware`
    /// and the frame options mean nothing here. Blocks until the pipeline is ready.
    pub fn start_audio(path: &Path, options: VideoOptions) -> Result<VideoLoop, VideoError> {
        crate::init()?;
        let uri = file_uri(path)?;
        Self::build(&uri, None, options)
    }

    /// `surface` None plays the sound only.
    fn build(uri: &str, surface: Option<&Feed>, options: VideoOptions) -> Result<VideoLoop, VideoError> {
        let shared = Arc::new(Shared::default());

        let playbin = playbin3(uri)?;
        let flags = match (surface.is_some(), options.muted) {
            (false, _) => "audio",
            (true, true) => "video",
            (true, false) => "video+audio",
        };
        playbin.set_property_from_str("flags", flags);
        let muted = options.muted && surface.is_some();
        playbin.set_property("mute", muted);
        playbin.set_property("volume", options.volume.clamp(0.0, 1.0));
        if let Some(surface) = surface {
            playbin.set_property("video-sink", make_sink(surface, &shared, true, options.discard_frames)?);
        }

        if !muted && let Some(sink) = sound_sink()? {
            playbin.set_property("audio-sink", &sink);
        }

        preroll(&playbin)?;
        let from = gst::ClockTime::from_mseconds(options.from.as_millis() as u64);
        let started = segment_seek(&playbin, from, true, options.looping).and_then(|()| {
            playbin.set_state(gst::State::Playing).map(|_| ()).map_err(|e| gst::glib::bool_error!("{e}"))
        });
        if let Err(e) = started {
            let err = bus_error(&playbin).unwrap_or_else(|| e.to_string());
            let _ = playbin.set_state(gst::State::Null);
            return Err(VideoError::Pipeline(err));
        }

        shared.began_playing();
        let bus = playbin.bus().ok_or_else(|| VideoError::Pipeline("pipeline has no bus".into()))?;
        let bus_thread = {
            let (pipeline, shared) = (playbin.clone(), shared.clone());
            std::thread::Builder::new()
                .name("artosia-video-bus".into())
                .spawn(move || watch_bus(&bus, &pipeline, &shared, options.looping))
                .map_err(|e| VideoError::Pipeline(e.to_string()))?
        };
        Ok(VideoLoop { pipeline: playbin, shared, decoder: Mutex::new(None), bus_thread: Some(bus_thread), fallback: None })
    }

    /// Why this loop runs on a software decoder, when hardware decoding failed to start it.
    pub fn fallback(&self) -> Option<&str> {
        self.fallback.as_deref()
    }

    /// How long since a frame reached the surface. A loop that is playing stays under a frame
    /// time or two; a long gap means the pipeline is stuck.
    pub fn since_frame(&self) -> Duration {
        self.shared.since_frame()
    }

    /// Restarts the stall clock, after a time in which nothing on this computer ran, such as sleep.
    pub fn forgive_pause(&self) {
        self.shared.began_playing();
    }

    /// Whether any sound has reached the speakers' end of the pipeline, however quiet it is set.
    /// None where the system's own player chose the output.
    pub fn sounded(&self) -> Option<bool> {
        let sink = self.pipeline.property::<Option<gst::Element>>("audio-sink")?;
        let stats = sink.property::<Option<gst::Structure>>("stats")?;
        stats.get::<u64>("rendered").ok().map(|rendered| rendered > 0)
    }

    /// Frames pushed so far.
    pub fn frames(&self) -> u64 {
        self.shared.frames.load(Ordering::Relaxed)
    }

    /// Current playback position within the file.
    pub fn position(&self) -> Option<Duration> {
        self.pipeline.query_position::<gst::ClockTime>().map(|t| Duration::from_nanos(t.nseconds()))
    }

    /// The file's length, once the player knows it.
    pub fn duration(&self) -> Option<Duration> {
        self.pipeline.query_duration::<gst::ClockTime>().map(|t| Duration::from_nanos(t.nseconds()))
    }

    /// Whether a non-looping file has played to its end.
    pub fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Relaxed)
    }

    /// Changes the sound level while it plays, 0.0 to 1.0.
    pub fn set_volume(&self, volume: f64) {
        self.pipeline.set_property("volume", volume.clamp(0.0, 1.0));
    }

    /// Times playback wrapped back to the start.
    pub fn loops(&self) -> u64 {
        self.shared.loops.load(Ordering::Relaxed)
    }

    /// Factory name of the video decoder in use, for example `d3d11h264dec` or `avdec_h264`.
    pub fn decoder(&self) -> Option<String> {
        let mut cached = self.decoder.lock().ok()?;
        if cached.is_none() {
            *cached = self.pipeline.downcast_ref::<gst::Bin>().and_then(hardware::decoder_in);
        }
        cached.clone()
    }

    /// The last pipeline error, if any.
    pub fn error(&self) -> Option<String> {
        self.shared.error()
    }
}

fn watch_bus(bus: &gst::Bus, pipeline: &gst::Element, shared: &Shared, looping: bool) {
    use gst::MessageView as M;
    while !shared.stop.load(Ordering::Relaxed) {
        let Some(msg) = bus.timed_pop(gst::ClockTime::from_mseconds(100)) else { continue };
        match msg.view() {
            M::Eos(_) if !looping => shared.ended.store(true, Ordering::Relaxed),
            M::SegmentDone(_) | M::Eos(_) => {
                let eos = matches!(msg.view(), M::Eos(_));
                shared.loops.fetch_add(1, Ordering::Relaxed);
                if let Err(e) = segment_seek(pipeline, gst::ClockTime::ZERO, eos, true) {
                    shared.set_error(format!("loop seek failed: {e}"));
                }
            }
            M::Error(e) => {
                let debug = e.debug().map(|d| format!(" ({d})")).unwrap_or_default();
                shared.set_error(format!("{}{debug}", e.error()));
            }
            _ => {}
        }
    }
}

impl Drop for VideoLoop {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.bus_thread.take() {
            let _ = t.join();
        }
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_held_for_a_minute_is_not_a_stall() {
        let shared = Shared::default();
        shared.frame_pushed(Some(gst::ClockTime::from_seconds(8)));
        assert_eq!(shared.since_frame(), Duration::ZERO);
        let until = shared.last_frame.load(Ordering::Relaxed);
        assert!((8000..9000).contains(&until), "{until}");
        shared.began_playing();
        assert_eq!(shared.last_frame.load(Ordering::Relaxed), until, "a pause that is forgiven never shortens it");
        shared.frame_pushed(Some(gst::ClockTime::from_seconds(1_000_000)));
        assert!(shared.last_frame.load(Ordering::Relaxed) < 62_000, "a file that names a silly length is still looked at");
    }
}
