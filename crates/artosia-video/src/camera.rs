//! A live camera as a moving background: device source -> its best mode (`modes.rs`) -> jpegdec
//! when it sends JPEG -> the same sink as a file (`looper.rs` `make_sink`) -> `Feed`. Cameras are found with GStreamer's device monitor, which also
//! reports one being plugged in or pulled out.

use crate::VideoError;
use crate::looper::{Shared, bus_error, make_sink};
use crate::modes::{self, Mode};
use gst::prelude::*;
use gstreamer as gst;
use artosia_slides::feed::Feed;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::Duration;

/// How long a camera gets to deliver its first picture.
const FIRST_FRAME: Duration = Duration::from_secs(6);
/// A camera on the network has to be reached and its stream opened first.
const FIRST_FRAME_FAR: Duration = Duration::from_secs(12);

/// Whether a camera's name is an address on the network (`rtsp://`, `srt://`, `http://` and
/// the like) and so no device of this computer. A phone is such a camera, through an app that
/// sends RTSP or SRT.
pub fn is_address(name: &str) -> bool {
    name.contains("://")
}

/// Cameras named in the file `ARTOSIA_HIDE_CAMERAS_FILE` (one per line) are left out of the list,
/// so a test can unplug and replug one without touching it. Unset in use.
fn hidden_by_test() -> Vec<String> {
    let Some(path) = std::env::var_os("ARTOSIA_HIDE_CAMERAS_FILE") else { return Vec::new() };
    std::fs::read_to_string(path).map(|text| text.lines().map(|line| line.trim().to_string()).filter(|line| !line.is_empty()).collect()).unwrap_or_default()
}

/// The cameras this computer has, kept current.
pub struct Cameras {
    monitor: gst::DeviceMonitor,
}

impl Cameras {
    /// Starts watching. Slow (about two seconds on Windows): call it off the UI thread.
    pub fn start() -> Result<Cameras, VideoError> {
        crate::init()?;
        let monitor = gst::DeviceMonitor::new();
        // Windows' Media Foundation provider says `Source/Video`; the others say `Video/Source`.
        for class in ["Source/Video", "Video/Source"] {
            monitor.add_filter(Some(class), None);
        }
        monitor.start().map_err(|e| VideoError::Pipeline(e.to_string()))?;
        Ok(Cameras { monitor })
    }

    /// The camera names now, each once, in the order the system lists them.
    pub fn names(&self) -> Vec<String> {
        self.devices().into_iter().map(|(name, _)| name).collect()
    }

    fn devices(&self) -> Vec<(String, gst::Device)> {
        let mut found: Vec<(String, gst::Device)> = Vec::new();
        let hidden = hidden_by_test();
        for device in self.monitor.devices() {
            let name = device.display_name().to_string();
            if hidden.contains(&name) {
                continue;
            }
            // Windows lists a camera through two providers; the first is kept.
            if !found.iter().any(|(known, _)| *known == name) {
                found.push((name, device));
            }
        }
        found
    }

    /// Whether a camera of this name is plugged in now.
    pub fn has(&self, name: &str) -> bool {
        // A camera on the network is no device: only its pictures say whether it is there.
        is_address(name) || self.devices().iter().any(|(known, _)| known == name)
    }

    /// True when a camera came or went since the last call.
    pub fn changed(&self) -> bool {
        let bus = self.monitor.bus();
        let mut changed = false;
        while let Some(message) = bus.pop() {
            changed |= matches!(message.view(), gst::MessageView::DeviceAdded(_) | gst::MessageView::DeviceRemoved(_));
        }
        changed
    }

    /// Opens the camera called `name`, or the first one when `name` is empty. Blocks until a
    /// picture arrives (up to 6 s): call it off the UI thread.
    pub fn open(&self, name: &str, surface: &Feed) -> Result<CameraLoop, VideoError> {
        if is_address(name) {
            return CameraLoop::open_address(name, surface);
        }
        let devices = self.devices();
        let (found, device) = if name.is_empty() {
            devices.into_iter().next()
        } else {
            devices.into_iter().find(|(known, _)| known == name)
        }
        .ok_or_else(|| VideoError::NoCamera(name.to_string()))?;
        CameraLoop::start(&found, &device, surface)
    }
}

impl Drop for Cameras {
    fn drop(&mut self) {
        self.monitor.stop();
    }
}

/// A camera feeding a surface. Dropping it stops the camera.
pub struct CameraLoop {
    pipeline: gst::Pipeline,
    shared: Arc<Shared>,
    bus_thread: Option<JoinHandle<()>>,
    name: String,
    mode: String,
}

impl CameraLoop {
    /// Opens the camera in its best mode. A camera that lists a mode and then refuses it is
    /// opened again in whatever mode GStreamer picks.
    fn start(name: &str, device: &gst::Device, surface: &Feed) -> Result<CameraLoop, VideoError> {
        let source = || device.create_element(None).map_err(|e| VideoError::Pipeline(e.to_string()));
        if let Some(mode) = device.caps().as_ref().and_then(|caps| modes::best(caps, crate::limits::screen()))
            && let Ok(camera) = Self::open_source(name, &source()?, Some(&mode), surface)
        {
            return Ok(camera);
        }
        Self::open_source(name, &source()?, None, surface)
    }

    fn open_source(name: &str, source: &gst::Element, mode: Option<&Mode>, surface: &Feed) -> Result<CameraLoop, VideoError> {
        let make = |factory: &'static str| gst::ElementFactory::make(factory).build().map_err(|_| VideoError::MissingElement(factory));
        let shared = Arc::new(Shared::default());
        let sink = make_sink(surface, &shared, false, false)?;
        let mut chain = vec![source.clone()];
        if let Some(mode) = mode {
            let filter = make("capsfilter")?;
            filter.set_property("caps", &mode.caps);
            // A frame over the rate limit is dropped before the work of decoding it.
            if let Some(out) = filter.static_pad("src") {
                let pace = std::sync::Mutex::new(crate::limits::Pace::default());
                out.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                    let at = info.buffer().and_then(|buffer| buffer.pts());
                    if pace.lock().map_or(true, |mut pace| pace.lets(at)) { gst::PadProbeReturn::Ok } else { gst::PadProbeReturn::Drop }
                });
            }
            chain.push(filter);
            if mode.jpeg {
                chain.push(make("jpegdec")?);
            }
        }
        chain.push(sink);
        let pipeline = gst::Pipeline::new();
        pipeline.add_many(&chain).map_err(|e| VideoError::Pipeline(e.to_string()))?;
        gst::Element::link_many(&chain).map_err(|e| VideoError::Pipeline(e.to_string()))?;
        let mut camera = Self::run(pipeline, shared, name, FIRST_FRAME)?;
        if let Some(mode) = mode {
            camera.mode = format!("{}x{} at {:.0} a second{}", mode.width, mode.height, mode.rate, if mode.jpeg { ", JPEG" } else { "" });
        }
        Ok(camera)
    }

    /// A camera on the network: GStreamer's `playbin3` opens the address and picks the parts
    /// for it, as it does for a video file, and only its picture is taken. Blocks until a
    /// picture arrives (up to 12 s): call it off the UI thread.
    pub fn open_address(address: &str, surface: &Feed) -> Result<CameraLoop, VideoError> {
        crate::init()?;
        let shared = Arc::new(Shared::default());
        let sink = make_sink(surface, &shared, false, false)?;
        let playbin = crate::looper::playbin3(address)?;
        playbin.set_property_from_str("flags", "video");
        playbin.set_property("video-sink", &sink);
        let pipeline = playbin.downcast::<gst::Pipeline>().map_err(|_| VideoError::Pipeline("playbin3 is not a pipeline".into()))?;
        Self::run(pipeline, shared, address, FIRST_FRAME_FAR)
    }

    /// Starts a built pipeline and waits `patience` for its first picture.
    fn run(pipeline: gst::Pipeline, shared: Arc<Shared>, name: &str, patience: Duration) -> Result<CameraLoop, VideoError> {
        let fail = |pipeline: &gst::Pipeline, fallback: String| {
            let reason = bus_error(pipeline.upcast_ref()).unwrap_or(fallback);
            let _ = pipeline.set_state(gst::State::Null);
            VideoError::Pipeline(reason)
        };
        if pipeline.set_state(gst::State::Playing).is_err() {
            return Err(fail(&pipeline, "the camera would not start".into()));
        }
        // A live source answers `NoPreroll`; the first frame is what proves it works.
        let waited = std::time::Instant::now();
        while shared.frames.load(Ordering::Relaxed) == 0 {
            if let Some(reason) = bus_error(pipeline.upcast_ref()) {
                let _ = pipeline.set_state(gst::State::Null);
                return Err(VideoError::Pipeline(reason));
            }
            if waited.elapsed() >= patience {
                return Err(fail(&pipeline, "no picture arrived".into()));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let bus = pipeline.bus().ok_or_else(|| VideoError::Pipeline("pipeline has no bus".into()))?;
        let bus_thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("artosia-camera-bus".into())
                .spawn(move || watch_bus(&bus, &shared))
                .map_err(|e| VideoError::Pipeline(e.to_string()))?
        };
        Ok(CameraLoop { pipeline, shared, bus_thread: Some(bus_thread), name: name.to_string(), mode: "the camera's own choice".to_string() })
    }

    /// The camera's name as the system lists it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The mode it was opened in, for the trace.
    pub fn mode(&self) -> &str {
        &self.mode
    }

    /// How long since a picture arrived.
    pub fn since_frame(&self) -> Duration {
        self.shared.since_frame()
    }

    /// Pictures received so far.
    pub fn frames(&self) -> u64 {
        self.shared.frames.load(Ordering::Relaxed)
    }

    /// The last pipeline error, such as the camera being pulled out.
    pub fn error(&self) -> Option<String> {
        self.shared.error()
    }
}

fn watch_bus(bus: &gst::Bus, shared: &Shared) {
    use gst::MessageView as M;
    while !shared.stop.load(Ordering::Relaxed) {
        let Some(msg) = bus.timed_pop(gst::ClockTime::from_mseconds(100)) else { continue };
        match msg.view() {
            M::Error(e) => {
                let debug = e.debug().map(|d| format!(" ({d})")).unwrap_or_default();
                shared.set_error(format!("{}{debug}", e.error()));
            }
            M::Eos(_) => shared.set_error("the camera stopped sending".to_string()),
            _ => {}
        }
    }
}

impl Drop for CameraLoop {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.bus_thread.take() {
            let _ = t.join();
        }
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    /// A made-up camera that sends JPEG, as most USB cameras do for a full-size picture.
    #[test]
    fn a_jpeg_camera_gives_pictures_at_its_full_size_and_rate() {
        crate::init().expect("gstreamer starts");
        if ["videotestsrc", "jpegenc", "jpegdec"].iter().any(|name| gst::ElementFactory::find(name).is_none()) {
            eprintln!("skipped: this GStreamer has no test camera");
            return;
        }
        let source = gst::parse::bin_from_description("videotestsrc is-live=true ! video/x-raw,width=1920,height=1080,framerate=30/1 ! jpegenc", true).expect("a camera");
        let listed: gst::Caps = "video/x-raw,format=YUY2,width=1280,height=720,framerate=10/1; image/jpeg,width=1920,height=1080,framerate=30/1".parse().expect("caps");
        let mode = modes::best(&listed, crate::limits::screen()).expect("a mode");
        let surface = Feed::new();
        let camera = CameraLoop::open_source("test", source.upcast_ref(), Some(&mode), &surface).expect("it opens");
        let first = camera.frames();
        std::thread::sleep(Duration::from_secs(2));
        let rate = (camera.frames() - first) as f64 / 2.0;
        println!("{}: {rate} pictures a second", camera.mode());
        assert!(camera.error().is_none(), "{:?}", camera.error());
        assert!(rate > 20.0, "{rate} a second");
    }
}
