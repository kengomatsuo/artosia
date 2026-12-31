//! Making a dull video or camera look its best while it plays: the greys a dark room gives a
//! camera are stretched, a colour cast from the lamps is taken out, and weak colours get some
//! strength. Off unless a person asks, because it changes how a picture was made.
//!
//! The steps follow FFmpeg's filters. Levels are averaged over time as `vf_normalize.c` does, or
//! the picture would flicker, but they are the darkest and brightest hundredth and not one stray
//! pixel. The cast is the average colour's distance from grey (`vf_grayworld.c`). Colour is
//! strengthened most where it is weakest (`vf_vibrance.c`), so skin stays skin.

use crate::feed::{Curve, Frame};

/// What is done to a frame's colours. The default does nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// Taken off the brightness before `gain`, both on 0 to 1.
    pub black: f32,
    pub gain: f32,
    pub gamma: f32,
    /// Taken off Cb and Cr, on -0.5 to 0.5.
    pub cast: [f32; 2],
    pub vibrance: f32,
    /// How far edges are sharpened, 0 to 1.
    pub sharpen: f32,
}

impl Default for Tone {
    fn default() -> Tone {
        Tone { black: 0.0, gain: 1.0, gamma: 1.0, cast: [0.0; 2], vibrance: 0.0, sharpen: 0.0 }
    }
}

impl Tone {
    pub fn is_off(&self) -> bool {
        *self == Tone::default()
    }

    fn toward(self, other: Tone, share: f32) -> Tone {
        let mix = |a: f32, b: f32| if (a - b).abs() < 1e-3 { b } else { a + (b - a) * share };
        Tone {
            black: mix(self.black, other.black),
            gain: mix(self.gain, other.gain),
            gamma: mix(self.gamma, other.gamma),
            cast: [mix(self.cast[0], other.cast[0]), mix(self.cast[1], other.cast[1])],
            vibrance: mix(self.vibrance, other.vibrance),
            sharpen: mix(self.sharpen, other.sharpen),
        }
    }

    /// The tone for colours in bytes, with the red and blue shares of brightness.
    pub fn bytes(&self, (kr, kb): (f32, f32)) -> Bytes {
        let kg = 1.0 - kr - kb;
        let (cb, cr) = (self.cast[0] * 2.0 * (1.0 - kb), self.cast[1] * 2.0 * (1.0 - kr));
        let whole = |v: f32| (v * 4096.0).round() as i32;
        let (red, blue) = (whole(kr), whole(kb));
        let tint = [cr, -(kr * cr + kb * cb) / kg, cb];
        Bytes {
            shares: [red, 4096 - red - blue, blue],
            steps: std::array::from_fn(|i| {
                let y = i as f32 / 255.0;
                // A cast shows in the greys. Deep black and burnt white have none.
                let share = (y * 6.0).min((1.0 - y) * 6.0).clamp(0.0, 1.0);
                let to = ((y - self.black).max(0.0) * self.gain).min(1.0).powf(self.gamma);
                // One factor for all three keeps the hue.
                (tint.map(|v| (v * share * 255.0).round() as i32), whole(to / y.max(1e-3)))
            }),
            vibrance: whole(self.vibrance),
        }
    }
}

/// A `Tone` made ready for a preview: whole numbers, 12 bits after the point, and a table, for
/// this runs on the processor. `video.wgsl` does the same on the graphics chip.
pub struct Bytes {
    shares: [i32; 3],
    /// For each brightness, what is taken off the three colours, and what they are multiplied by.
    steps: [([i32; 3], i32); 256],
    vibrance: i32,
}

impl Bytes {
    fn light(&self, [r, g, b]: [i32; 3]) -> i32 {
        (r * self.shares[0] + g * self.shares[1] + b * self.shares[2] + 2048) >> 12
    }

    pub fn on(&self, rgb: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = rgb.map(i32::from);
        let (tint, gain) = self.steps[(self.light([r, g, b]) & 255) as usize];
        let lit = |v: i32, tint: i32| (((v - tint) * gain + 2048) >> 12).clamp(0, 255);
        let [r, g, b] = [lit(r, tint[0]), lit(g, tint[1]), lit(b, tint[2])];
        let y = self.light([r, g, b]);
        let spread = r.max(g).max(b) - r.min(g).min(b);
        let more = 4096 + self.vibrance * (255 - spread) / 255;
        [r, g, b].map(|v| (y + (((v - y) * more + 2048) >> 12)).clamp(0, 255) as u8)
    }
}

/// Every how many pixels one is looked at, across and down.
const STEP: usize = 8;
/// The share of the picture that may go fully dark or fully bright.
const TAIL: f32 = 0.01;
/// Seconds the tone takes to follow most of a change.
const FOLLOW: f32 = 1.5;

/// Follows a video and gives each frame its tone.
#[derive(Default)]
pub struct Analyst {
    tone: Tone,
    last: Option<[f32; 32]>,
}

impl Analyst {
    /// The tone for `frame`, `seconds` after the one before.
    pub fn look(&mut self, frame: &Frame, on: bool, seconds: f32) -> Tone {
        let (target, cut) = if on && frame.curve == Curve::Sdr && frame.is_whole() {
            let (tone, spread) = measure(frame);
            // Another scene is another picture: the tone jumps with it, where nobody sees it move.
            let apart = self.last.map_or(2.0, |last| last.iter().zip(spread).map(|(a, b)| (a - b).abs()).sum::<f32>());
            self.last = Some(spread);
            (tone, apart > 0.9)
        } else {
            self.last = None;
            (Tone::default(), false)
        };
        self.tone = if cut { target } else { self.tone.toward(target, 1.0 - (-seconds.clamp(0.0, 1.0) / FOLLOW).exp()) };
        self.tone
    }
}

/// The tone one frame asks for, and how its brightness is spread, in 32 parts that add up to 1.
fn measure(frame: &Frame) -> (Tone, [f32; 32]) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let level = |v: u8| if frame.full_range { f32::from(v) / 255.0 } else { ((f32::from(v) - 16.0) / 219.0).clamp(0.0, 1.0) };
    let colour = |v: u8| (f32::from(v) - 128.0) / if frame.full_range { 255.0 } else { 224.0 };
    let mut counts = [0u32; 256];
    let mut seen = 0u32;
    // How many nearly grey pixels there are at each of eight brightnesses, and their colour.
    let mut greys = [(0u32, [0.0f32; 2]); 8];
    for y in (0..h).step_by(STEP) {
        let (row, colours) = (&frame.luma[y * w..][..w], &frame.chroma[y / 2 * w..][..w]);
        for x in (0..w).step_by(STEP) {
            counts[usize::from(row[x])] += 1;
            seen += 1;
            let (cb, cr) = (colour(colours[x / 2 * 2]), colour(colours[x / 2 * 2 + 1]));
            // Only what is nearly grey tells of the lamps; a blue sky is meant to be blue.
            if cb * cb + cr * cr < 0.1 * 0.1 && (0.15..0.9).contains(&level(row[x])) {
                let part = &mut greys[(level(row[x]) * 7.99) as usize];
                part.0 += 1;
                part.1[0] += cb;
                part.1[1] += cr;
            }
        }
    }
    let at = |share: f32| {
        let (mut sum, want) = (0, (seen as f32 * share) as u32);
        counts
            .iter()
            .position(|count| {
                sum += count;
                sum > want
            })
            .map_or(1.0, |v| level(v as u8))
    };
    let (low, middle, high) = (at(TAIL), at(0.5), at(1.0 - TAIL));
    let mut spread = [0.0; 32];
    for (v, count) in counts.iter().enumerate() {
        spread[v / 8] += *count as f32 / seen.max(1) as f32;
    }
    // A black screen or one plain colour has nothing to stretch, and a night scene stays night.
    if high - low < 0.08 {
        return (Tone::default(), spread);
    }
    let black = (low * 0.85).min(0.12);
    let gain = (1.0 + (0.96 / (high - black) - 1.0) * 0.85).clamp(1.0, 1.7);
    let lifted = ((middle - black) * gain).clamp(0.02, 0.98);
    // Halfway to a middle grey, and only a little for a picture that is mostly dark on purpose.
    let gamma = (1.0 + (0.45f32.ln() / lifted.ln() - 1.0) * if lifted < 0.12 { 0.15 } else { 0.4 }).clamp(0.72, 1.12);
    // Lamps tint every brightness alike. A painted wall tints only its own, so each brightness
    // counts once, the middle one of them speaks, and fewer than three say nothing.
    let parts: Vec<[f32; 2]> = greys.iter().filter(|(count, _)| *count * 200 > seen).map(|(count, sum)| sum.map(|v| v / *count as f32)).collect();
    let cast = [0, 1].map(|i| {
        let mut all: Vec<f32> = parts.iter().map(|part| part[i]).collect();
        all.sort_by(f32::total_cmp);
        if all.len() < 3 { 0.0 } else { (all[(all.len() - 1) / 2] * 0.7).clamp(-0.04, 0.04) }
    });
    (Tone { black, gain, gamma, cast, vibrance: 0.25, sharpen: 0.6 }, spread)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame whose brightness runs evenly from `low` to `high`, in one colour.
    fn ramp(low: u8, high: u8, cb: u8, cr: u8) -> Frame {
        let (w, h) = (256u32, 144u32);
        let luma = (0..w * h).map(|i| low + ((i % w) * u32::from(high - low) / (w - 1)) as u8).collect();
        Frame { width: w, height: h, luma, chroma: [cb, cr].repeat((w * h / 4) as usize), ..Frame::default() }
    }

    /// The tone on a colour of 0 to 1, as a preview shows it.
    fn on(tone: &Tone, rgb: [f32; 3]) -> [f32; 3] {
        tone.bytes((0.2126, 0.0722)).on(rgb.map(|v| (v * 255.0).round() as u8)).map(|v| f32::from(v) / 255.0)
    }

    #[test]
    fn a_flat_grey_camera_gets_its_blacks_and_whites_back() {
        let tone = Analyst::default().look(&ramp(60, 160, 128, 128), true, 0.03);
        let dark = on(&tone, [0.2; 3])[0];
        let bright = on(&tone, [0.66; 3])[0];
        assert!(dark < 0.17 && bright > 0.8, "{dark} {bright} {tone:?}");
    }

    #[test]
    fn a_good_picture_is_nearly_left_alone() {
        let tone = Analyst::default().look(&ramp(16, 235, 128, 128), true, 0.03);
        for v in [0.1, 0.5, 0.9] {
            assert!((on(&tone, [v; 3])[0] - v).abs() < 0.06, "{v} -> {:?}", on(&tone, [v; 3]));
        }
    }

    #[test]
    fn a_yellow_cast_is_taken_down_and_a_strong_colour_is_not_a_cast() {
        // Cb under 128 is yellow.
        let tone = Analyst::default().look(&ramp(40, 200, 118, 133), true, 0.03);
        let before = [0.56, 0.5, 0.42];
        let after = on(&tone, before);
        assert!(after[0] - after[2] < before[0] - before[2], "{after:?}");
        assert_eq!(Analyst::default().look(&ramp(40, 200, 190, 90), true, 0.03).cast, [0.0; 2]);
    }

    #[test]
    fn a_painted_wall_keeps_its_colour() {
        // Mostly one muted blue, with a grey ramp in the lowest fifth.
        let mut frame = ramp(20, 230, 128, 128);
        let wall = (frame.width * frame.height * 4 / 5) as usize;
        frame.luma[..wall].fill(90);
        frame.chroma[..wall / 2].as_chunks_mut::<2>().0.fill([145, 120]);
        let cast = Analyst::default().look(&frame, true, 0.03).cast;
        assert!(cast.iter().all(|v| v.abs() < 0.005), "{cast:?}");
    }

    #[test]
    fn it_moves_slowly_and_jumps_only_with_the_scene() {
        let mut analyst = Analyst::default();
        let first = analyst.look(&ramp(60, 160, 128, 128), true, 0.03);
        let next = analyst.look(&ramp(56, 170, 128, 128), true, 0.03);
        assert!((first.gain - next.gain).abs() < 0.02, "{first:?} {next:?}");
        let cut = analyst.look(&ramp(180, 235, 128, 128), true, 0.03);
        assert!((cut.gain - next.gain).abs() > 0.1, "{next:?} {cut:?}");
    }

    #[test]
    fn off_fades_out_to_nothing_and_black_stays_black() {
        let mut analyst = Analyst::default();
        analyst.look(&ramp(60, 160, 128, 128), true, 0.03);
        for _ in 0..600 {
            analyst.look(&ramp(60, 160, 128, 128), false, 0.03);
        }
        assert!(analyst.tone.is_off(), "{:?}", analyst.tone);
        assert!(Analyst::default().look(&ramp(16, 20, 128, 128), true, 0.03).is_off());
        let tone = Tone { black: 0.1, gain: 1.5, gamma: 0.8, cast: [0.03, -0.02], vibrance: 0.25, sharpen: 1.0 };
        assert_eq!(on(&tone, [0.0; 3]), [0.0; 3]);
    }
}
