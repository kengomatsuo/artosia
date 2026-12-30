//! How large and how fast a picture may be: the projector's own size and rate, lowered by the
//! person or by the projector program when the computer cannot keep up. Changes reach videos
//! that are already playing.

use gst::glib::WeakRef;
use gst::prelude::*;
use gstreamer as gst;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// The tallest picture, in pixels; 0 is no limit.
static HEIGHT: AtomicU32 = AtomicU32::new(0);
/// The most pictures a second; 0 is no limit.
static RATE: AtomicU32 = AtomicU32::new(0);
/// The filters of the videos playing now, so a new height reaches them.
static FILTERS: Mutex<Vec<WeakRef<gst::Element>>> = Mutex::new(Vec::new());
/// What a camera is asked for: the projector's size and rate.
static SCREEN: Mutex<Screen> = Mutex::new(Screen { width: 1920, height: 1080, rate: 60 });

/// The screen a picture is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub rate: u32,
}

pub fn set_screen(screen: Screen) {
    if let Ok(mut known) = SCREEN.lock() {
        *known = screen;
    }
}

pub(crate) fn screen() -> Screen {
    SCREEN.lock().map_or(Screen { width: 1920, height: 1080, rate: 60 }, |screen| *screen)
}

/// The caps a picture has to have: NV12, square pixels, even sides, no taller than the limit.
pub(crate) fn picture_caps() -> gst::Caps {
    let height = match HEIGHT.load(Ordering::Relaxed) {
        0 => 16_384,
        limit => (limit as i32).max(2) & !1,
    };
    gst::Caps::builder("video/x-raw")
        .field("format", "NV12")
        .field("width", gst::IntRange::with_step(2, 16_384, 2))
        .field("height", gst::IntRange::with_step(2, height, 2))
        .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
        .build()
}

pub(crate) fn follow(filter: &gst::Element) {
    if let Ok(mut filters) = FILTERS.lock() {
        filters.retain(|known| known.upgrade().is_some());
        filters.push(filter.downgrade());
    }
}

/// Sets the limits for what plays now and later; 0 is none.
pub fn set_limits(height: u32, rate: u32) {
    RATE.store(rate, Ordering::Relaxed);
    if HEIGHT.swap(height, Ordering::Relaxed) == height {
        return;
    }
    let caps = picture_caps();
    let filters = FILTERS.lock().map(|filters| filters.iter().filter_map(WeakRef::upgrade).collect::<Vec<_>>()).unwrap_or_default();
    for filter in filters {
        filter.set_property("caps", &caps);
    }
}

/// Lets through at most `rate` frames a second, evenly.
#[derive(Default)]
pub(crate) struct Pace {
    next: Option<gst::ClockTime>,
}

impl Pace {
    pub fn lets(&mut self, at: Option<gst::ClockTime>) -> bool {
        self.lets_at(at, RATE.load(Ordering::Relaxed))
    }

    fn lets_at(&mut self, at: Option<gst::ClockTime>, rate: u32) -> bool {
        let (Some(at), true) = (at, rate > 0) else { return true };
        let gap = gst::ClockTime::from_nseconds(1_000_000_000 / u64::from(rate));
        // An eighth of a gap early still counts: a file's times are rounded, and a video at the
        // limit's own rate keeps every frame.
        let slack = gap / 8;
        match self.next {
            Some(next) if at + slack < next && next <= at + gap * 2 => false,
            Some(next) if next <= at + slack && at < next + gap => {
                self.next = Some(next + gap);
                true
            }
            // The first frame, or after a pause or a jump back, which every loop of a video is.
            _ => {
                self.next = Some(at + gap);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(source: f64, rate: u32) -> Vec<u32> {
        let mut pace = Pace::default();
        (0..240u32).filter(|n| pace.lets_at(Some(gst::ClockTime::from_nseconds((f64::from(*n) * 1e9 / source) as u64)), rate)).collect()
    }

    #[test]
    fn a_limit_keeps_frames_evenly() {
        assert_eq!(kept(60.0, 30), (0..240).step_by(2).collect::<Vec<_>>());
        assert_eq!(kept(30.0, 15), (0..240).step_by(2).collect::<Vec<_>>());
    }

    #[test]
    fn a_limit_still_holds_after_the_video_starts_over() {
        let mut pace = Pace::default();
        let kept = (0..240u64).filter(|n| pace.lets_at(Some(gst::ClockTime::from_nseconds(n % 60 * 1_000_000_000 / 30)), 15)).count();
        assert!((118..=124).contains(&kept), "{kept} of 240");
    }

    #[test]
    fn a_video_no_faster_than_the_limit_keeps_every_frame() {
        for (source, rate) in [(30.0, 30), (29.97, 30), (24.0, 30), (59.94, 60), (60.0, 0)] {
            assert_eq!(kept(source, rate).len(), 240, "{source} at {rate}");
        }
    }
}
