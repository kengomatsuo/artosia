//! Fits the stream's bitrate to the connection, as OBS's dynamic bitrate does
//! (`plugins/obs-outputs/rtmp-stream.c`): a connection that falls behind gets a smaller
//! picture budget at once, and gets it back in small steps once it has kept up for a while.

/// Unsent stream that means the connection is behind, and that means it has caught up.
const BEHIND_MS: u64 = 1000;
const CAUGHT_UP_MS: u64 = 200;
/// Seconds between two cuts, so each has time to show, and before a rise.
const CUT_GAP: u64 = 3;
const RISE_GAP: u64 = 15;
/// The least a stream is given: OBS goes to 50, where a face is no longer seen.
const LEAST: u32 = 500;

#[derive(Debug, Clone, Copy)]
pub struct Rate {
    target: u32,
    current: u32,
    changed: u64,
    behind: Option<u64>,
}

impl Rate {
    pub fn new(target: u32) -> Self {
        Self { target, current: target, changed: 0, behind: None }
    }

    /// A new connection starts at the full rate, as OBS sets its own back when one ends.
    pub fn reset(&mut self) -> Option<u32> {
        let changed = self.current != self.target;
        *self = Self { changed: self.changed, ..Self::new(self.target) };
        changed.then_some(self.current)
    }

    /// How long `bytes` of unsent stream take to play, in milliseconds.
    pub fn milliseconds(&self, bytes: u64) -> u64 {
        bytes * 8 / u64::from(self.current.max(1))
    }

    /// A destination has `unsent` milliseconds waiting at second `now`. Returns the new bitrate
    /// when it changes. With several destinations the slowest decides.
    pub fn heard(&mut self, unsent: u64, now: u64) -> Option<u32> {
        let since = now.saturating_sub(self.changed);
        if unsent > BEHIND_MS {
            self.behind = Some(now);
            let lower = (self.current * 7 / 10).max(LEAST.min(self.current));
            if since < CUT_GAP || lower == self.current {
                return None;
            }
            self.current = lower;
        } else {
            let calm = self.behind.is_none_or(|at| now.saturating_sub(at) >= RISE_GAP);
            if self.current == self.target || unsent > CAUGHT_UP_MS || since < RISE_GAP || !calm {
                return None;
            }
            self.current = (self.current + self.target / 10).min(self.target);
        }
        self.changed = now;
        Some(self.current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_connection_is_given_less_and_then_more_again() {
        let mut rate = Rate::new(10_000);
        assert_eq!(rate.heard(100, 10), None);
        assert_eq!(rate.heard(1500, 11), Some(7000));
        assert_eq!(rate.heard(1500, 12), None, "the last cut has not shown yet");
        assert_eq!(rate.heard(1500, 14), Some(4900));
        assert_eq!(rate.heard(50, 20), None);
        assert_eq!(rate.heard(50, 29), Some(5900));
        let mut now = 29;
        while let Some(kbps) = {
            now += RISE_GAP;
            rate.heard(0, now)
        } {
            assert!(kbps <= 10_000);
        }
        assert_eq!(rate.current, 10_000);
    }

    #[test]
    fn a_1500_kbit_uplink_can_carry_what_a_1080p_stream_falls_to() {
        let mut rate = Rate::new(10_000);
        for now in 0..200 {
            rate.heard(9000, now);
        }
        assert_eq!(rate.current, LEAST);
        assert!(rate.current < 1500);
        let mut small = Rate::new(400);
        assert_eq!(small.heard(9000, 10), None, "a stream already under it stays as it is");
    }

    #[test]
    fn a_new_connection_starts_at_the_full_rate() {
        let mut rate = Rate::new(10_000);
        assert_eq!(rate.reset(), None, "nothing was given up");
        rate.heard(9000, 10);
        assert_eq!(rate.reset(), Some(10_000));
        assert_eq!(rate.heard(9000, 14), Some(7000));
    }

    #[test]
    fn a_quick_destination_does_not_raise_what_a_slow_one_needs() {
        let mut rate = Rate::new(10_000);
        for now in 5..60 {
            rate.heard(2000, now);
            assert!(rate.heard(0, now).is_none());
        }
        assert!(rate.current < 10_000);
    }
}
