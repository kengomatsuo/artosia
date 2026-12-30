//! The small picture of the projector's video or camera that the output sends the operator, so
//! the two previews in the operator window draw the words over what the projector draws them
//! over. The output shrinks the frames it already holds; the pixels follow their line on the
//! socket as they are (`FromOutput::Picture`).

use crate::feed::{Curve, Frame, Matrix, to_screen};

/// How wide the picture sent to the operator is, in pixels: as large as a preview is drawn on
/// a laptop's sharper screen.
pub const WIDTH: u32 = 640;

/// A shrunk frame: `rgb` is `width * height * 3` bytes, rows top first, sRGB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shrunk {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// The colour equations as whole numbers, 16 bits after the point.
struct Convert {
    black: i32,
    luma: i32,
    red_v: i32,
    green_u: i32,
    green_v: i32,
    blue_u: i32,
}

impl Convert {
    fn new(f: &Frame) -> Convert {
        let (kr, kb) = f.matrix.weights();
        let (kr, kb) = (f64::from(kr), f64::from(kb));
        let (y, c) = if f.full_range { (1.0, 1.0) } else { (255.0 / 219.0, 255.0 / 224.0) };
        let kg = 1.0 - kr - kb;
        let whole = |v: f64| (v * 65536.0).round() as i32;
        Convert {
            black: if f.full_range { 0 } else { 16 },
            luma: whole(y),
            red_v: whole(2.0 * (1.0 - kr) * c),
            green_u: whole(-2.0 * (1.0 - kb) * kb / kg * c),
            green_v: whole(-2.0 * (1.0 - kr) * kr / kg * c),
            blue_u: whole(2.0 * (1.0 - kb) * c),
        }
    }

    /// The colour of four samples added up: `y`, `u` and `v` are each a sum of four bytes.
    fn rgb(&self, y: i32, u: i32, v: i32) -> [u8; 3] {
        let (y, u, v) = ((y - 4 * self.black) * self.luma, u - 512, v - 512);
        // Two more bits for the four samples, and half a step to round.
        let done = |v: i32| ((v + (1 << 17)) >> 18).clamp(0, 255) as u8;
        [done(y + v * self.red_v), done(y + u * self.green_u + v * self.green_v), done(y + u * self.blue_u)]
    }
}

/// Shrinks `frame` to at most `out_width` pixels wide, upright and in its own shape: each pixel
/// is the average of four samples taken inside the block of source pixels it stands for. None
/// for a frame that does not hold what its size says.
pub fn shrink(frame: &Frame, out_width: u32) -> Option<Shrunk> {
    if out_width == 0 || !frame.is_whole() {
        return None;
    }
    let (w, h) = (frame.width as usize, frame.height as usize);
    // A picture filmed on its side is shrunk to the same height, then turned.
    let side = frame.turns % 2 == 1;
    let ow = if side { (out_width as usize * 9 / 16).max(1) * w / h } else { out_width as usize }.clamp(1, w);
    let oh = ((h * ow + w / 2) / w).max(1);
    let convert = Convert::new(frame);
    let special = frame.curve != Curve::Sdr || frame.matrix == Matrix::Bt2020;
    let tone = (!frame.tone.is_off()).then(|| frame.tone.bytes(frame.matrix.weights()));
    // The two samples a quarter and three quarters into block `at` of `out` blocks over `len`.
    let pair = |at: usize, len: usize, out: usize| {
        let start = at * len / out;
        let end = ((at + 1) * len / out).max(start + 1);
        [start + (end - start) / 4, (start + (end - start) * 3 / 4).min(end - 1)]
    };
    let columns: Vec<[usize; 2]> = (0..ow).map(|ox| pair(ox, w, ow)).collect();
    let mut rgb = Vec::with_capacity(ow * oh * 3);
    for oy in 0..oh {
        let rows = pair(oy, h, oh).map(|y| (&frame.luma[y * w..][..w], &frame.chroma[y / 2 * w..][..w]));
        for xs in &columns {
            let (mut luma, mut cb, mut cr) = (0, 0, 0);
            for (y, c) in rows {
                for &x in xs {
                    let at = x / 2 * 2;
                    luma += i32::from(y[x]);
                    cb += i32::from(c[at]);
                    cr += i32::from(c[at + 1]);
                }
            }
            let mut pixel = convert.rgb(luma, cb, cr);
            if special {
                pixel = to_screen(pixel.map(|v| f32::from(v) / 255.0), frame.matrix, frame.curve).map(|v| (v * 255.0).round() as u8);
            }
            rgb.extend(tone.as_ref().map_or(pixel, |tone| tone.on(pixel)));
        }
    }
    Some(turned(Shrunk { width: ow as u32, height: oh as u32, rgb }, frame.turns))
}

/// The picture after quarter turns clockwise.
fn turned(picture: Shrunk, turns: u8) -> Shrunk {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let (ow, oh) = if turns % 2 == 1 { (h, w) } else { (w, h) };
    let from = |x: usize, y: usize| match turns % 4 {
        1 => (y, h - 1 - x),
        2 => (w - 1 - x, h - 1 - y),
        _ => (w - 1 - y, x),
    };
    if turns.is_multiple_of(4) {
        return picture;
    }
    let mut rgb = Vec::with_capacity(picture.rgb.len());
    for y in 0..oh {
        for x in 0..ow {
            let (sx, sy) = from(x, y);
            rgb.extend_from_slice(&picture.rgb[(sy * w + sx) * 3..][..3]);
        }
    }
    Shrunk { width: ow as u32, height: oh as u32, rgb }
}

/// How many bytes follow a `Picture` line; None for a size no projector sends.
pub fn length(width: u32, height: u32) -> Option<usize> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    (pixels > 0 && pixels <= 1 << 20).then_some(pixels * 3)
}

/// RGB bytes as the straight-alpha RGBA that Rune's `Pixels::set` takes.
pub fn rgba(rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgb.len() / 3 * 4);
    for p in rgb.as_chunks::<3>().0 {
        out.extend_from_slice(&[p[0], p[1], p[2], 255]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Left half red, right half blue, as BT.709 limited range NV12.
    fn frame(w: u32, h: u32) -> Frame {
        let left = |x: u32| x < w / 2;
        // Pure red is Y 63, U 102, V 240 and pure blue is Y 32, U 240, V 118.
        let luma = (0..w * h).map(|i| if left(i % w) { 63 } else { 32 }).collect();
        let chroma = (0..w * h / 4).flat_map(|i| if left(i % (w / 2) * 2) { [102, 240] } else { [240, 118] }).collect();
        Frame { width: w, height: h, luma, chroma, ..Frame::default() }
    }

    fn at(small: &Shrunk, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * small.width + x) * 3) as usize;
        [small.rgb[i], small.rgb[i + 1], small.rgb[i + 2]]
    }

    fn near(got: [u8; 3], want: [u8; 3]) -> bool {
        got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 6)
    }

    #[test]
    fn shrinking_keeps_the_shape_and_the_colours() {
        let small = shrink(&frame(640, 360), 64).expect("a frame");
        assert_eq!((small.width, small.height, small.rgb.len()), (64, 36, 64 * 36 * 3));
        assert!(near(at(&small, 8, 10), [255, 0, 0]), "{:?}", at(&small, 8, 10));
        assert!(near(at(&small, 56, 10), [0, 0, 255]), "{:?}", at(&small, 56, 10));
    }

    #[test]
    fn a_video_filmed_on_its_side_stands_up() {
        // Turned a quarter clockwise, the left of the frame is the top of the picture.
        let small = shrink(&Frame { turns: 1, ..frame(640, 360) }, 64).expect("a frame");
        assert!(small.height > small.width);
        assert!(near(at(&small, 5, 2), [255, 0, 0]) && near(at(&small, 5, small.height - 3), [0, 0, 255]));
        let flipped = shrink(&Frame { turns: 2, ..frame(640, 360) }, 64).expect("a frame");
        assert!(near(at(&flipped, 8, 10), [0, 0, 255]));
    }

    #[test]
    fn a_small_frame_is_not_enlarged_and_a_torn_one_gives_nothing() {
        let small = shrink(&frame(32, 18), 256).expect("a frame");
        assert_eq!((small.width, small.height), (32, 18));
        let torn = Frame { luma: vec![0; 100], ..frame(64, 36) };
        assert!(shrink(&torn, 16).is_none());
    }

    #[test]
    #[ignore = "a timing, run by hand in release"]
    #[allow(clippy::print_stderr)]
    fn how_long_a_preview_takes() {
        for tone in [crate::enhance::Tone::default(), crate::enhance::Tone { gain: 1.2, vibrance: 0.2, ..Default::default() }] {
            let frame = Frame { tone, ..frame(1920, 1080) };
            let start = std::time::Instant::now();
            for _ in 0..100 {
                assert!(shrink(&frame, WIDTH).is_some());
            }
            eprintln!("{:?} a preview, enhanced {}", start.elapsed() / 100, !tone.is_off());
        }
        let frame = frame(1920, 1080);
        let (mut analyst, start) = (crate::enhance::Analyst::default(), std::time::Instant::now());
        for _ in 0..100 {
            analyst.look(&frame, true, 0.03);
        }
        eprintln!("{:?} to look at a frame", start.elapsed() / 100);
    }

    #[test]
    fn a_size_says_how_many_bytes_follow() {
        assert_eq!(length(640, 360), Some(691_200));
        assert_eq!((length(0, 5), length(1 << 20, 1 << 20)), (None, None));
        assert_eq!(rgba(&[1, 2, 3, 4, 5, 6]), [1, 2, 3, 255, 4, 5, 6, 255]);
    }
}
