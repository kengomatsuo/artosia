//! A look at the frames as they pass, for the small pictures in the operator window.
//!
//! The program that owns the loop registers one tap with [`set_tap`]; while [`want`] is on, it
//! is lent frames at most as often as it asked. Off, a frame costs one atomic load.

use artosia_slides::feed::Frame;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

type Tap = Box<dyn Fn(&Arc<Frame>) + Send + Sync>;

static REGISTERED: OnceLock<Tap> = OnceLock::new();
/// The least time between two offers, in microseconds.
static EVERY: AtomicU64 = AtomicU64::new(33_333);
static WANTED: AtomicBool = AtomicBool::new(false);
/// Microseconds after `epoch()` at which the next offer is due.
static NEXT_AT: AtomicU64 = AtomicU64::new(0);

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Registers the tap, once for the process. It runs on the decoder's thread, so it only passes
/// the frame on.
pub fn set_tap(tap: impl Fn(&Arc<Frame>) + Send + Sync + 'static) {
    let _ = epoch();
    let _ = REGISTERED.set(Box::new(tap));
}

/// The least time between two offers.
pub fn set_every(every: Duration) {
    EVERY.store(every.as_micros() as u64, Ordering::Relaxed);
}

/// Turns the offers on or off.
pub fn want(on: bool) {
    WANTED.store(on, Ordering::Release);
}

/// When the next offer is due after one made at `now` that was due at `due`, in microseconds. It
/// counts from when the offer was due, so 30 a second out of 60 lands on every second frame
/// instead of drifting between every second and every third.
fn next_due(due: u64, now: u64, every: u64) -> u64 {
    if now.saturating_sub(due) < every { due + every } else { now + every }
}

/// Whether a frame at `now` is the one due at `due`. Frames come a millisecond or two early or
/// late, and one that is early must not wait for the next.
fn is_due(now: u64, due: u64, every: u64) -> bool {
    now + every / 4 >= due
}

/// Called with every frame; offers it when one is due.
pub(crate) fn offer(frame: &Arc<Frame>) {
    if !WANTED.load(Ordering::Acquire) {
        return;
    }
    let Some(tap) = REGISTERED.get() else { return };
    let now = epoch().elapsed().as_micros() as u64;
    let due = NEXT_AT.load(Ordering::Relaxed);
    let every = EVERY.load(Ordering::Relaxed);
    if !is_due(now, due, every) {
        return;
    }
    tap(frame);
    NEXT_AT.store(next_due(due, now, every), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::{is_due, next_due};

    const EVERY: u64 = 33_333;

    /// The gaps between offers, in milliseconds, for `rate` frames a second that come up to 2 ms
    /// early or late.
    fn gaps(rate: f64) -> Vec<u64> {
        let (mut due, mut last, mut gaps) = (0, 0, Vec::new());
        for n in 0..600 {
            let now = ((f64::from(n) / rate + 0.002 * (f64::from(n) * 1.7).sin()) * 1e6) as u64;
            if is_due(now, due, EVERY) {
                gaps.push((now - last) / 1000);
                last = now;
                due = next_due(due, now, EVERY);
            }
        }
        gaps.split_off(2)
    }

    #[test]
    fn a_30_and_a_60_a_second_video_give_30_pictures_a_second() {
        for rate in [30.0, 60.0] {
            let gaps = gaps(rate);
            assert!(gaps.iter().all(|gap| (28..=38).contains(gap)), "{rate}: {gaps:?}");
        }
    }

    #[test]
    fn a_pause_is_not_made_up_for() {
        assert_eq!(next_due(100, 5_000_000, EVERY), 5_033_333);
    }
}
