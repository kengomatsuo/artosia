//! Which of a camera's modes to use.
//!
//! Left alone, `mfvideosrc` lists raw modes before JPEG ones and sorts by frame rate last
//! (`gst_mf_source_object_caps_compare`), and `videoconvert` takes only raw. A USB 2 camera then
//! gives its largest raw mode, which its cable can carry at only 5 to 10 pictures a second,
//! while the same camera sends 1080p at 30 as JPEG.

use crate::limits::Screen;
use gstreamer as gst;

/// Slower than this looks like a slide show.
const SMOOTH: f64 = 24.0;
const JPEG: &str = "image/jpeg";
const RAW: &str = "video/x-raw";

/// One mode of a camera, with every value settled.
#[derive(Clone, Debug)]
pub(crate) struct Mode {
    pub caps: gst::Caps,
    /// The camera sends JPEG pictures, which need decoding.
    pub jpeg: bool,
    pub width: i32,
    pub height: i32,
    pub rate: f64,
}

impl Mode {
    /// Smooth first, then the largest picture the screen can show, then its rate, then raw.
    fn better_than(&self, other: &Mode, screen: Screen) -> bool {
        let rank = |mode: &Mode| {
            // A larger picture than the screen's costs more and shows no more.
            let fits = mode.width <= screen.width as i32 && mode.height <= screen.height as i32;
            let size = i64::from(mode.width) * i64::from(mode.height);
            // Among modes larger than the screen, the smallest is the nearest.
            (mode.rate >= SMOOTH, fits, if fits { size } else { -size }, mode.rate.min(f64::from(screen.rate)).round() as i64, !mode.jpeg)
        };
        rank(self) > rank(other)
    }
}

/// The best mode in `caps`, or None when it lists no mode this program can read.
pub(crate) fn best(caps: &gst::Caps, screen: Screen) -> Option<Mode> {
    let mut best: Option<Mode> = None;
    for (structure, features) in caps.iter_with_features() {
        let jpeg = structure.name() == JPEG;
        if !(jpeg || structure.name() == RAW) || !(features.is_any() || features.contains(gst::CAPS_FEATURE_MEMORY_SYSTEM_MEMORY)) {
            continue;
        }
        // A system may give a range or a list of sizes and rates in one entry.
        let mut settled = structure.to_owned();
        settled.fixate_field_nearest_int("width", screen.width as i32);
        settled.fixate_field_nearest_int("height", screen.height as i32);
        settled.fixate_field_nearest_fraction("framerate", gst::Fraction::new(screen.rate as i32, 1));
        let (Ok(width), Ok(height)) = (settled.get::<i32>("width"), settled.get::<i32>("height")) else { continue };
        // The surface takes NV12, which has no odd sizes.
        if width <= 0 || height <= 0 || width % 2 != 0 || height % 2 != 0 {
            continue;
        }
        let rate = settled.get::<gst::Fraction>("framerate").map_or(0.0, |rate| f64::from(rate.numer()) / f64::from(rate.denom().max(1)));
        let mut caps = gst::Caps::new_empty();
        caps.make_mut().append_structure(settled);
        let mode = Mode { caps, jpeg, width, height, rate };
        if best.as_ref().is_none_or(|known| mode.better_than(known, screen)) {
            best = Some(mode);
        }
    }
    best
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    const HD: Screen = Screen { width: 1920, height: 1080, rate: 60 };

    fn pick(caps: &str) -> (i32, i32, f64, bool) {
        pick_for(caps, HD)
    }

    fn pick_for(caps: &str, screen: Screen) -> (i32, i32, f64, bool) {
        gst::init().expect("gstreamer starts");
        let caps: gst::Caps = caps.parse().expect("caps");
        let mode = best(&caps, screen).expect("a mode");
        assert!(mode.caps.is_fixed() || !mode.caps.is_empty());
        (mode.width, mode.height, mode.rate, mode.jpeg)
    }

    #[test]
    fn a_usb2_camera_gives_full_size_jpeg_and_not_slow_raw() {
        // The order mfvideosrc lists them in.
        let caps = "video/x-raw,format=YUY2,width=1920,height=1080,framerate=5/1; video/x-raw,format=YUY2,width=1280,height=720,framerate=10/1; \
                    video/x-raw,format=YUY2,width=640,height=480,framerate=30/1; image/jpeg,width=1920,height=1080,framerate=30/1; image/jpeg,width=1280,height=720,framerate=30/1";
        assert_eq!(pick(caps), (1920, 1080, 30.0, true));
    }

    #[test]
    fn a_capture_card_that_sends_raw_fast_enough_stays_raw() {
        let caps = "video/x-raw,format=NV12,width=1920,height=1080,framerate=60/1; video/x-raw,format=NV12,width=1920,height=1080,framerate=30/1; image/jpeg,width=1920,height=1080,framerate=30/1";
        assert_eq!(pick(caps), (1920, 1080, 60.0, false));
    }

    #[test]
    fn a_camera_is_read_at_the_screens_own_size_and_rate() {
        let caps = "image/jpeg,width=3840,height=2160,framerate=30/1; image/jpeg,width=1920,height=1080,framerate=30/1";
        assert_eq!(pick(caps), (1920, 1080, 30.0, true));
        assert_eq!(pick_for(caps, Screen { width: 3840, height: 2160, rate: 60 }), (3840, 2160, 30.0, true));
    }

    #[test]
    fn a_camera_with_only_slow_modes_still_gives_one() {
        assert_eq!(pick("video/x-raw,format=YUY2,width=1280,height=720,framerate=10/1"), (1280, 720, 10.0, false));
    }

    #[test]
    fn lists_and_ranges_of_rates_are_x() {
        assert_eq!(pick("video/x-raw,format=NV12,width=1280,height=720,framerate={(fraction)60/1,(fraction)30/1,(fraction)15/1}"), (1280, 720, 60.0, false));
        assert_eq!(pick("video/x-raw,format=NV12,width=1280,height=720,framerate=[1/1,60/1]"), (1280, 720, 60.0, false));
    }

    #[test]
    fn a_camera_that_lists_nothing_readable_gives_no_mode() {
        gst::init().expect("gstreamer starts");
        assert!(best(&"video/x-h264,width=1920,height=1080,framerate=30/1".parse().expect("caps"), HD).is_none());
        assert!(best(&gst::Caps::new_empty(), HD).is_none());
    }
}
