//! A look at the frames as they pass, for the small pictures in the operator window.
//!
//! The program that owns the loop registers one tap with [`set_tap`]; while [`want`] is on, it
//! is lent frames at most as often as it asked. Off, a frame costs one atomic load.

use artosia_slides::feed::Frame;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

type Tap = Box<dyn Fn(&Frame) + Send + Sync>;

static REGISTERED: OnceLock<Tap> = OnceLock::new();
/// The least time between two offers, in milliseconds.
static EVERY: AtomicU64 = AtomicU64::new(33);
static WANTED: AtomicBool = AtomicBool::new(false);
/// Milliseconds after `epoch()` before which no frame is offered.
static NEXT_AT: AtomicU64 = AtomicU64::new(0);

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Registers the tap, once for the process.
pub fn set_tap(tap: impl Fn(&Frame) + Send + Sync + 'static) {
    let _ = epoch();
    let _ = REGISTERED.set(Box::new(tap));
}

/// The least time between two offers.
pub fn set_every(every: Duration) {
    EVERY.store(every.as_millis() as u64, Ordering::Relaxed);
}

/// Turns the offers on or off.
pub fn want(on: bool) {
    WANTED.store(on, Ordering::Release);
}

/// When the next offer is due after one made at `now` that was due at `due` and took `cost`, all
/// in milliseconds. It counts from when the offer was due, so 30 a second out of 60 lands on
/// every second frame instead of drifting between every second and every third. An offer never
/// takes more than a tenth of the time, so a slow computer gets fewer pictures, not a slow decoder.
fn next_due(due: u64, now: u64, every: u64, cost: u64) -> u64 {
    let on_beat = if now.saturating_sub(due) < every { due + every } else { now + every };
    on_beat.max(now + cost * 10)
}

/// Called with every frame; offers it when one is due.
pub(crate) fn offer(frame: &Frame) {
    if !WANTED.load(Ordering::Acquire) {
        return;
    }
    let Some(tap) = REGISTERED.get() else { return };
    let now = epoch().elapsed().as_millis() as u64;
    let due = NEXT_AT.load(Ordering::Relaxed);
    if now < due {
        return;
    }
    tap(frame);
    let cost = (epoch().elapsed().as_millis() as u64).saturating_sub(now);
    NEXT_AT.store(next_due(due, now, EVERY.load(Ordering::Relaxed), cost), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::next_due;

    /// The gaps between offers when a frame comes every `frame` ms.
    fn gaps(frame: f64, every: u64, cost: u64) -> Vec<u64> {
        let (mut due, mut last, mut gaps) = (0, 0, Vec::new());
        for n in 0..300 {
            let now = (f64::from(n) * frame) as u64;
            if now >= due {
                gaps.push(now - last);
                last = now;
                due = next_due(due, now, every, cost);
            }
        }
        gaps.split_off(2)
    }

    #[test]
    fn a_60_a_second_video_gives_even_pictures_at_30() {
        let gaps = gaps(1000.0 / 60.0, 33, 1);
        assert!(gaps.iter().filter(|gap| (33..=34).contains(*gap)).count() * 100 >= gaps.len() * 97, "{gaps:?}");
    }

    #[test]
    fn a_slow_computer_gets_fewer_pictures() {
        assert!(gaps(1000.0 / 30.0, 33, 20).iter().all(|gap| *gap >= 200));
    }

    #[test]
    fn a_pause_is_not_made_up_for() {
        assert_eq!(next_due(100, 5000, 33, 1), 5033);
    }
}
