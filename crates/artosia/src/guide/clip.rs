//! Plays a card's clip: the recorded part of the window, with the view moving over it and the pointer
//! drawn on top (`tools/record-guide.py` makes both files). One picture is decoded at a time on a thread
//! of its own, so a clip costs the same memory however long it is, and the moves are drawn at `TICK`
//! whatever the rate the window was recorded at. `Pixels::set` redraws the card alone.

use std::io::Cursor;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, RgbaImage};
use rune::Pixels;
use serde::Deserialize;

/// The clip's own pixels, as the recorder cuts them.
const SIZE: (u32, u32) = (720, 405);
const TICK: Duration = Duration::from_millis(33);
/// How long the ring of a press opens, in seconds, and how far, in the clip's pixels.
const RING: (f64, f32, f32) = (0.5, 6.0, 34.0);

/// Where the view and the pointer are from when on (seconds, x, y), and when the pointer presses.
#[derive(Clone, Debug, Deserialize)]
pub struct Path {
    view: Vec<(f64, f32, f32)>,
    pointer: Vec<(f64, f32, f32)>,
    presses: Vec<f64>,
}

impl Path {
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str::<Self>(text).ok().filter(|path| !path.view.is_empty() && !path.pointer.is_empty())
    }
}

/// A place on its way at `t`, slowed by `ease`.
fn place(points: &[(f64, f32, f32)], t: f64, ease: fn(f32) -> f32) -> (f32, f32) {
    let next = points.partition_point(|point| point.0 <= t);
    let (Some(from), Some(to)) = (points.get(next.max(1) - 1), points.get(next.min(points.len() - 1))) else { return (0.0, 0.0) };
    let part = if to.0 > from.0 { ease(((t - from.0) / (to.0 - from.0)).clamp(0.0, 1.0) as f32) } else { 1.0 };
    (from.1 + (to.1 - from.1) * part, from.2 + (to.2 - from.2) * part)
}

/// The pointer slows into each control. The recorder drags along the same curve.
fn arrives(part: f32) -> f32 {
    1.0 - (1.0 - part).powi(3)
}

/// The view starts and stops gently, so the words in it can be followed.
fn glides(part: f32) -> f32 {
    part * part * (3.0 - 2.0 * part)
}

/// What is drawn over the picture at one moment, in whole pixels, so an unchanged one is not drawn again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    view: (u32, u32),
    pointer: (i32, i32),
    /// How far the ring of the last press has opened, from 0 to 1.
    ring: Option<f32>,
}

fn moment(path: &Path, t: f64, picture: (u32, u32)) -> Moment {
    let view = place(&path.view, t, glides);
    let held = |at: f32, whole: u32, size: u32| (at.round().max(0.0) as u32).min(whole.saturating_sub(size));
    let view = (held(view.0, picture.0, SIZE.0), held(view.1, picture.1, SIZE.1));
    let pointer = place(&path.pointer, t, arrives);
    let ring = path.presses.iter().map(|press| (t - press) / RING.0).find(|part| (0.0..1.0).contains(part)).map(|part| part as f32);
    Moment { view, pointer: (pointer.0.round() as i32 - view.0 as i32, pointer.1.round() as i32 - view.1 as i32), ring }
}

/// The arrow's corners from its tip, in the clip's pixels: Windows' own at the scale of the clip.
const ARROW: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 19.0), (4.4, 15.0), (7.3, 21.8), (10.3, 20.6), (7.4, 13.9), (13.4, 13.9)];

/// How far a point is from the arrow's edge, below zero inside it.
fn from_arrow(x: f32, y: f32) -> f32 {
    let (mut nearest, mut inside) = (f32::MAX, false);
    for at in 0..ARROW.len() {
        let ((ax, ay), (bx, by)) = (ARROW[at], ARROW[(at + 1) % ARROW.len()]);
        let (dx, dy) = (bx - ax, by - ay);
        let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        nearest = nearest.min((x - ax - dx * along).hypot(y - ay - dy * along));
        if (ay > y) != (by > y) && x < ax + dx * (y - ay) / dy {
            inside = !inside;
        }
    }
    if inside { -nearest } else { nearest }
}

/// The view's part of the picture, with the ring and the pointer over it.
fn draw(picture: &RgbaImage, moment: Moment) -> Vec<u8> {
    let (width, height) = SIZE;
    let mut out = vec![0; (width * height * 4) as usize];
    let across = width.min(picture.width()) as usize * 4;
    for row in 0..height.min(picture.height()) {
        let from = ((moment.view.1 + row) as usize * picture.width() as usize + moment.view.0 as usize) * 4;
        let to = (row * width * 4) as usize;
        out[to..to + across].copy_from_slice(&picture.as_raw()[from..from + across]);
    }
    let reach = RING.2 as i32 + 3;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (x, y) = (moment.pointer.0 + dx, moment.pointer.1 + dy);
            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                continue;
            }
            let at = (y as usize * width as usize + x as usize) * 4;
            let mut lay = |shade: f32, alpha: f32| {
                for channel in &mut out[at..at + 3] {
                    *channel = (f32::from(*channel) + (shade - f32::from(*channel)) * alpha.clamp(0.0, 1.0)).round() as u8;
                }
            };
            let (dx, dy) = (dx as f32, dy as f32);
            if let Some(part) = moment.ring {
                let off = (dx.hypot(dy) - (RING.1 + (RING.2 - RING.1) * part)).abs();
                lay(255.0, (2.0 - off) * (1.0 - part));
            }
            let edge = from_arrow(dx, dy);
            lay(10.0, 1.9 - edge);
            lay(255.0, 0.2 - edge);
        }
    }
    out
}

/// A clip that plays from its start, over and over, until it is dropped.
pub struct Clip {
    pixels: Pixels,
    /// Its thread ends when this is dropped.
    _playing: Sender<()>,
}

impl Clip {
    /// None when either file cannot be read. A headless run shows the clip as its first press lands.
    pub fn play(pictures: &'static [u8], path: &str) -> Option<Self> {
        let path = Path::read(path)?;
        let pixels = Pixels::new();
        let (playing, ended) = channel();
        if rune::is_headless() {
            let t = path.presses.first().copied().unwrap_or_default() + 0.1;
            let mut until = 0.0;
            let picture = frames(pictures)?
                .find(|(_, lasts)| {
                    until += lasts;
                    until > t
                })?
                .0;
            pixels.set(SIZE.0, SIZE.1, draw(&picture, moment(&path, t, picture.dimensions())));
        } else {
            let shown = pixels.clone();
            std::thread::Builder::new().name("guide clip".into()).spawn(move || while round(pictures, &path, &shown, &ended) {}).ok()?;
        }
        Some(Self { pixels, _playing: playing })
    }

    pub fn pixels(&self) -> &Pixels {
        &self.pixels
    }
}

/// The clip's pictures, one at a time, and how many seconds each stays.
fn frames(pictures: &'static [u8]) -> Option<impl Iterator<Item = (RgbaImage, f64)>> {
    let decoder = WebPDecoder::new(Cursor::new(pictures)).ok()?;
    Some(decoder.into_frames().map_while(Result::ok).map(|frame| {
        let (over, under) = frame.delay().numer_denom_ms();
        (frame.into_buffer(), f64::from(over) / f64::from(under.max(1)) / 1000.0)
    }))
}

/// Plays the clip once. False when it was let go, or holds no picture.
fn round(pictures: &'static [u8], path: &Path, pixels: &Pixels, ended: &Receiver<()>) -> bool {
    let Some(frames) = frames(pictures) else { return false };
    let began = Instant::now();
    let mut until = 0.0;
    for (picture, lasts) in frames {
        until += lasts;
        let mut last = None;
        loop {
            let t = began.elapsed().as_secs_f64();
            // A slow computer passes over what it is too late for.
            if t >= until {
                break;
            }
            let now = moment(path, t, picture.dimensions());
            if last != Some(now) {
                pixels.set(SIZE.0, SIZE.1, draw(&picture, now));
                last = Some(now);
            }
            if ended.recv_timeout(TICK) != Err(RecvTimeoutError::Timeout) {
                return false;
            }
        }
    }
    until > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> Path {
        Path::read(r#"{"view":[[0,0,0],[1,0,0],[2,100,0]],"pointer":[[0,10,10],[1,50,50]],"presses":[1.0]}"#).expect("a path")
    }

    #[test]
    fn the_view_and_the_pointer_go_where_they_were_recorded() {
        let path = path();
        let whole = (SIZE.0 + 100, SIZE.1);
        assert_eq!(moment(&path, 0.0, whole), Moment { view: (0, 0), pointer: (10, 10), ring: None });
        assert_eq!(moment(&path, 1.0, whole), Moment { view: (0, 0), pointer: (50, 50), ring: Some(0.0) });
        // The pointer stays on its control while the view goes on.
        assert_eq!(moment(&path, 9.0, whole), Moment { view: (100, 0), pointer: (-50, 50), ring: None });
        // A view never leaves the picture.
        assert_eq!(moment(&path, 9.0, SIZE).view, (0, 0));
    }

    #[test]
    fn the_pointer_is_drawn_over_the_picture_and_cut_at_its_edge() {
        let picture = RgbaImage::from_pixel(SIZE.0, SIZE.1, image::Rgba([90, 90, 90, 255]));
        let out = draw(&picture, Moment { view: (0, 0), pointer: (100, 100), ring: None });
        let at = |x: usize, y: usize| out[(y * SIZE.0 as usize + x) * 4];
        assert_eq!(at(103, 110), 255, "inside the arrow");
        assert_eq!(at(140, 140), 90, "beside it");
        draw(&picture, Moment { view: (0, 0), pointer: (-20, SIZE.1 as i32 + 10), ring: Some(0.5) });
    }
}
