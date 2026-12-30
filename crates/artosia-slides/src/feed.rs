//! The frames of a playing video or camera, on their way from the decoder to the projector.
//!
//! The decoder pushes each frame a little before its time with the moment it is due. The
//! projector's painter (`artosia-warp`) takes, at every refresh of the screen, the frame due
//! then, so a frame stays up for a whole number of refreshes and never judders.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::cadence::Cadence;
use crate::enhance::Tone;

/// Frames that wait at most, as many as mpv keeps (`VO_MAX_REQ_FRAMES`). The decoder is `LEAD`
/// ahead, which is over four frames at 120 a second and over eight at 240.
const QUEUE: usize = 10;
/// How long before its time the decoder hands a frame over.
pub const LEAD: Duration = Duration::from_millis(35);
/// A feed whose last frame is older than this stands still, and the window may rest.
const RESTING: Duration = Duration::from_millis(500);

/// Which colours the Y, Cb and Cr of a frame were made from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Matrix {
    Bt601,
    #[default]
    Bt709,
    /// The wide colours of 4K and HDR video.
    Bt2020,
}

impl Matrix {
    /// The share of red and of blue in the brightness.
    pub fn weights(self) -> (f32, f32) {
        match self {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
            Matrix::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// How a frame's values stand for light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Curve {
    /// Ordinary video.
    #[default]
    Sdr,
    /// HDR as iPhones and broadcasters record it.
    Hlg,
    /// HDR10, with the brightest light in the video, in nits.
    Pq(f32),
}

/// One picture: brightness for every pixel, colour for every second one across and down (NV12),
/// both without padding.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub luma: Vec<u8>,
    pub chroma: Vec<u8>,
    pub matrix: Matrix,
    pub full_range: bool,
    pub curve: Curve,
    /// Whether a colour sample sits on the first pixel of its pair, across and down, instead of
    /// between the two. Most video is so across; a JPEG is not.
    pub on_first: [bool; 2],
    /// Quarter turns clockwise that put the picture upright, for video filmed on its side.
    pub turns: u8,
    /// What makes it look its best, when that is wanted.
    pub tone: Tone,
}

impl Frame {
    /// Whether the planes hold what the size says.
    pub fn is_whole(&self) -> bool {
        let (w, h) = (self.width as usize, self.height as usize);
        w > 0 && h > 0 && w.is_multiple_of(2) && h.is_multiple_of(2) && self.luma.len() == w * h && self.chroma.len() == w * h / 2
    }

    /// The size once upright.
    pub fn upright(&self) -> (u32, u32) {
        if self.turns % 2 == 1 { (self.height, self.width) } else { (self.width, self.height) }
    }
}

/// A frame on the screen and its number, which changes with every frame.
#[derive(Clone, Debug)]
pub struct Shown {
    pub frame: Arc<Frame>,
    pub number: u64,
}

/// What has happened to a feed's frames so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub pushed: u64,
    /// Reached the screen.
    pub shown: u64,
    /// Never reached the screen, because a newer frame was due by the time it was drawn.
    pub skipped: u64,
    /// Came from the decoder after their time.
    pub late: u64,
    /// Times the painter asked: none means nothing is on a screen, and the rest says nothing.
    pub asked: u64,
}

#[derive(Default)]
struct State {
    queue: VecDeque<(Instant, Shown)>,
    current: Option<Shown>,
    waker: Option<rune::Waker>,
    cadence: Cadence,
    counts: Counts,
    last_push: Option<Instant>,
    /// A frame came while the window rested, so its poll has to ask for a draw.
    woken: bool,
}

/// A handle to one stream of frames. Clones share it.
#[derive(Clone, Default)]
pub struct Feed(Arc<Mutex<State>>);

fn seconds(at: Instant) -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let epoch = *EPOCH.get_or_init(Instant::now);
    // A day is added so a frame from just before the first call still has a positive time.
    at.checked_duration_since(epoch).map_or_else(|| 86_400.0 - epoch.duration_since(at).as_secs_f64(), |since| 86_400.0 + since.as_secs_f64())
}

impl Feed {
    pub fn new() -> Feed {
        Feed::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A panic elsewhere cannot leave a frame half written.
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set_waker(&self, waker: rune::Waker) {
        self.state().waker = Some(waker);
    }

    /// Hands over a frame to show at `due`.
    pub fn push(&self, frame: Arc<Frame>, due: Instant) -> Result<(), String> {
        if !frame.is_whole() {
            return Err(format!("a {}x{} frame does not hold what its size says", frame.width, frame.height));
        }
        let now = Instant::now();
        let wake = {
            let mut s = self.state();
            let rested = s.last_push.is_none_or(|at| now.duration_since(at) > RESTING);
            s.last_push = Some(now);
            s.counts.pushed += 1;
            if due + Duration::from_millis(5) < now {
                s.counts.late += 1;
            }
            let number = s.counts.pushed;
            if s.queue.len() == QUEUE {
                s.queue.pop_front();
                s.counts.skipped += 1;
            }
            s.queue.push_back((due, Shown { frame, number }));
            let wake = rested || effort() >= Effort::Light;
            s.woken |= wake;
            s.waker.clone().filter(|_| wake)
        };
        if let Some(wake) = wake {
            wake();
        }
        Ok(())
    }

    /// The frame to draw at `now`. Without one due yet, the last one stays.
    pub fn take(&self, now: Instant) -> Option<Shown> {
        let mut s = self.state();
        s.counts.asked += 1;
        let t = seconds(now);
        // Where the window draws only when a frame comes, that frame is drawn at once.
        let pick = if effort() >= Effort::Light { f64::INFINITY } else { s.cadence.pick(t) };
        let mut taken = 0;
        let mut due = 0.0;
        while s.queue.front().is_some_and(|(at, _)| seconds(*at) <= pick) || (s.current.is_none() && !s.queue.is_empty()) {
            let Some((at, shown)) = s.queue.pop_front() else { break };
            s.current = Some(shown);
            due = seconds(at);
            taken += 1;
        }
        if taken > 0 {
            s.counts.shown += 1;
            s.counts.skipped += taken - 1;
            s.cadence.shown(t, due);
        }
        s.current.clone()
    }

    /// Drops every frame: the layer goes black.
    pub fn clear(&self) {
        let wake = {
            let mut s = self.state();
            let counts = s.counts;
            let waker = s.waker.take();
            *s = State { counts, waker, woken: true, ..State::default() };
            s.waker.clone()
        };
        if let Some(wake) = wake {
            wake();
        }
    }

    /// Whether the window has to draw at every refresh for this feed.
    pub fn moving(&self) -> bool {
        let s = self.state();
        effort() < Effort::Light && s.last_push.is_some_and(|at| at.elapsed() <= RESTING)
    }

    /// Whether a frame came that nothing else will draw. Asking clears it.
    pub fn take_wake(&self) -> bool {
        std::mem::take(&mut self.state().woken)
    }

    /// The upright size of the frame on the screen.
    pub fn size(&self) -> Option<(u32, u32)> {
        self.state().current.as_ref().map(|shown| shown.frame.upright())
    }

    pub fn counts(&self) -> Counts {
        self.state().counts
    }
}

/// How much work the painter puts into a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Effort {
    /// Sharp scaling, and a frame picked at every refresh.
    #[default]
    Full,
    /// Plain scaling.
    Plain,
    /// Plain scaling, and a draw only when a frame comes.
    Light,
}

static EFFORT: AtomicU8 = AtomicU8::new(0);

pub fn set_effort(effort: Effort) {
    EFFORT.store(effort as u8, Ordering::Relaxed);
}

static ENHANCE: AtomicBool = AtomicBool::new(false);

/// Whether videos and cameras are made to look their best (`enhance.rs`).
pub fn set_enhance(on: bool) {
    ENHANCE.store(on, Ordering::Relaxed);
}

pub fn enhance() -> bool {
    ENHANCE.load(Ordering::Relaxed)
}

pub fn effort() -> Effort {
    match EFFORT.load(Ordering::Relaxed) {
        0 => Effort::Full,
        1 => Effort::Plain,
        _ => Effort::Light,
    }
}

/// Effect slot marks of the two feeds a projector draws.
const MARK_BASE: u32 = 0x5649_0000;

/// Which of the projector's feeds a slot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Background,
    Item,
}

/// The effect slot of a feed. `fill` covers the slot and crops; off, the whole picture shows
/// with black beside it.
pub fn slot(which: Which, fill: bool) -> (u32, [f32; 4]) {
    (MARK_BASE + which as u32, [f32::from(u8::from(fill)), 0.0, 0.0, 0.0])
}

/// What the painter reads back from a slot: None for one that is no feed.
pub fn read(mark: u32, data: [f32; 4]) -> Option<(Which, bool)> {
    let which = match mark.checked_sub(MARK_BASE)? {
        0 => Which::Background,
        1 => Which::Item,
        _ => return None,
    };
    Some((which, data[0] > 0.5))
}

/// The brightness of white in ordinary video beside HDR, in nits (ITU-R BT.2408).
pub const WHITE: f32 = 203.0;

/// Light in HDR values, 1 being ordinary white, as `video.wgsl` works it out.
fn hdr_light([r, g, b]: [f32; 3], curve: Curve) -> ([f32; 3], f32) {
    match curve {
        Curve::Sdr => ([r, g, b].map(|v| v.max(0.0).powf(2.2)), 1.0),
        Curve::Hlg => {
            let scene = [r, g, b].map(|v| if v <= 0.5 { v.max(0.0) * v / 3.0 } else { (((v - 0.559_910_7) / 0.178_832_77).exp() + 0.284_668_92) / 12.0 });
            let luma = 0.2627 * scene[0] + 0.678 * scene[1] + 0.0593 * scene[2];
            let gain = 1000.0 / WHITE * luma.max(1e-6).powf(0.2);
            (scene.map(|v| v * gain), 1000.0 / WHITE)
        }
        Curve::Pq(peak) => {
            let nits = [r, g, b].map(|v| {
                let c = v.clamp(0.0, 1.0).powf(1.0 / 78.843_75);
                ((c - 0.835_937_5).max(0.0) / (18.851_562 - 18.6875 * c)).powf(1.0 / 0.159_301_76) * 10_000.0
            });
            (nits.map(|v| v / WHITE), (peak / WHITE).max(1.01))
        }
    }
}

/// Brings light above ordinary white down into what a screen shows, and leaves the rest alone.
fn roll_off(light: f32, peak: f32) -> f32 {
    const KNEE: f32 = 0.7;
    if light <= KNEE {
        return light;
    }
    let (t, p) = ((light - KNEE) / (1.0 - KNEE), (peak - KNEE) / (1.0 - KNEE));
    KNEE + (1.0 - KNEE) * (t * (1.0 + t / (p * p)) / (1.0 + t)).min(1.0)
}

/// Decoded R, G and B of a wide or HDR frame as the values an ordinary screen shows. The painter
/// does the same on the graphics chip; this one is for the operator's small pictures and tests.
pub fn to_screen(rgb: [f32; 3], matrix: Matrix, curve: Curve) -> [f32; 3] {
    if curve == Curve::Sdr && matrix != Matrix::Bt2020 {
        return rgb.map(|v| v.clamp(0.0, 1.0));
    }
    let (mut light, peak) = hdr_light(rgb, curve);
    if matrix == Matrix::Bt2020 {
        let [r, g, b] = light;
        light = [1.660_491 * r - 0.587_641_1 * g - 0.072_849_86 * b, -0.124_550_47 * r + 1.132_899_9 * g - 0.008_349_42 * b, -0.018_150_76 * r - 0.100_578_9 * g + 1.118_729_7 * b];
    }
    let top = light.iter().copied().fold(0.0, f32::max);
    if curve != Curve::Sdr && top > 0.0 {
        let gain = roll_off(top, peak) / top;
        light = light.map(|v| v * gain);
    }
    light.map(|v| v.clamp(0.0, 1.0).powf(1.0 / 2.2))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn frame() -> Arc<Frame> {
        Arc::new(Frame { width: 2, height: 2, luma: vec![0; 4], chroma: vec![128; 2], ..Frame::default() })
    }

    #[test]
    fn a_30_a_second_video_holds_each_frame_two_refreshes_of_a_60_hz_screen() {
        let feed = Feed::new();
        let start = Instant::now() + Duration::from_secs(1);
        let (mut holds, mut last, mut held) = (Vec::new(), 0, 0);
        for refresh in 0..600u32 {
            // The clock is read with up to a third of a millisecond of jitter, at the very
            // moment frames fall due: the worst place to sample.
            let jitter = 300.0 * (f64::from(refresh) * 1.7).sin() + 300.0;
            let now = start + Duration::from_secs_f64(f64::from(refresh) / 60.0) + Duration::from_micros(jitter as u64);
            if refresh % 2 == 0 {
                feed.push(frame(), start + Duration::from_secs_f64(f64::from(refresh) / 60.0 + 2.0 / 60.0) + Duration::from_micros(300)).unwrap();
            }
            let number = feed.take(now).unwrap().number;
            if number != last {
                holds.push(held);
                (last, held) = (number, 0);
            }
            held += 1;
        }
        let settled = holds.split_off(holds.len() / 2);
        assert!(settled.iter().all(|held| *held == 2), "{settled:?}");
        assert_eq!(feed.counts().skipped, 0);
    }

    #[test]
    fn a_120_a_second_video_loses_no_frame_while_it_waits() {
        let feed = Feed::new();
        let start = Instant::now() + Duration::from_secs(1);
        let at = |n: u32| start + Duration::from_secs_f64(f64::from(n) / 120.0);
        for n in 0..240u32 {
            feed.push(frame(), at(n) + LEAD).unwrap();
            feed.take(at(n));
        }
        assert_eq!(feed.counts().skipped, 0);
    }

    #[test]
    fn a_screen_too_slow_for_the_video_counts_what_it_missed() {
        let feed = Feed::new();
        let start = Instant::now() + Duration::from_secs(1);
        for n in 0..30u32 {
            feed.push(frame(), start + Duration::from_millis(u64::from(n) * 10)).unwrap();
            if n % 3 == 2 {
                feed.take(start + Duration::from_millis(u64::from(n) * 10 + 1));
            }
        }
        let counts = feed.counts();
        assert_eq!((counts.pushed, counts.shown), (30, 10));
        assert_eq!(counts.skipped, 20);
    }

    #[test]
    fn a_cleared_feed_shows_nothing_and_a_torn_frame_is_refused() {
        let feed = Feed::new();
        feed.push(frame(), Instant::now()).unwrap();
        assert!(feed.take(Instant::now()).is_some());
        feed.clear();
        assert!(feed.take(Instant::now()).is_none() && feed.take_wake() && !feed.take_wake());
        assert!(feed.push(Arc::new(Frame { width: 4, height: 4, luma: vec![0; 3], ..Frame::default() }), Instant::now()).is_err());
    }

    #[test]
    fn slots_read_back() {
        for (which, fill) in [(Which::Background, true), (Which::Item, false)] {
            let (mark, data) = slot(which, fill);
            assert_eq!(read(mark, data), Some((which, fill)));
        }
        assert_eq!(read(7, [0.0; 4]), None);
    }

    #[test]
    fn hdr_white_lands_near_white_and_highlights_stay_apart() {
        // BT.2408: 75% HLG and 58% PQ are the white of a sheet of paper.
        for (value, curve) in [(0.75, Curve::Hlg), (0.58, Curve::Pq(1000.0))] {
            let [white, ..] = to_screen([value; 3], Matrix::Bt2020, curve);
            assert!((0.88..0.97).contains(&white), "{curve:?}: {white}");
            let [bright, ..] = to_screen([value + 0.15; 3], Matrix::Bt2020, curve);
            assert!(bright > white + 0.02 && bright <= 1.0, "{curve:?}: {bright}");
        }
        assert_eq!(to_screen([0.2, 0.5, 0.9], Matrix::Bt709, Curve::Sdr), [0.2, 0.5, 0.9]);
    }
}
