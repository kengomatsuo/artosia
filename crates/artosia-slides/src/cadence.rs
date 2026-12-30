//! Keeps video frame picks away from frame boundaries. From Lerret's
//! `crates/lerret-render/src/video/cadence.rs` (GPL-3.0-or-later, github.com/filipjaj/lerret).
//!
//! Each vsync samples the video clock once. When a source frame lasts a
//! whole number of vsyncs (30 fps on 120 Hz: 4), the samples sit at a fixed
//! phase to the frame boundaries, and if that phase is near zero, clock
//! jitter of a fraction of a millisecond moves a sample across a boundary:
//! one frame held 3 vsyncs, the next 5. That is visible judder, in bursts
//! as the two clocks drift through the boundary.
//!
//! [`Cadence`] learns the phase of the samples to the boundaries (a running
//! circular mean) and biases the pick time so samples land mid-vsync
//! between boundaries. The bias follows slow drift; when the phase wraps,
//! one hold changes by a vsync, once. Rates that are no whole multiple
//! (25 fps on 120 Hz) have no stable phase and get no bias.

use std::f64::consts::TAU;

/// How much one new frame moves the learned phase.
const GAIN: f64 = 0.05;
/// Below this the phase is not stable enough to act on (0..1).
const STEADY: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default)]
pub struct Cadence {
    last: Option<f64>,
    /// The last pick: on one timeline picks never go back.
    picked: f64,
    /// The sampling period: the vsync interval (seconds).
    period: Option<f64>,
    /// Running mean of the phase as a unit vector.
    phase: (f64, f64),
    /// The bias in use (seconds).
    bias: f64,
}

impl Cadence {
    /// The video clock at a vsync, `t` seconds; returns the time to pick
    /// the frame for.
    pub fn pick(&mut self, t: f64) -> f64 {
        let last = self.last.replace(t);
        if let Some(last) = last {
            let dt = t - last;
            // The vsync is the shortest gap: a stall shows as a multiple
            // of it, so a shorter gap than the one learned replaces it.
            match self.period {
                _ if !(0.002..0.05).contains(&dt) => {}
                None => self.period = Some(dt),
                Some(p) if dt < 0.75 * p => self.period = Some(dt),
                Some(p) if dt < 1.25 * p => self.period = Some(p + 0.1 * (dt - p)),
                // Paused, seeked, or a stall: keep what was learned.
                Some(_) => {}
            }
        }
        // The bias steps back when it wraps or follows the phase; a pick
        // before the last one would take the frame before again (a
        // backward PTS on glass). The clock itself going back (a seek or
        // a loop) starts a new timeline.
        let pick = t + self.bias;
        self.picked = match last {
            Some(last) if t >= last => pick.max(self.picked),
            _ => pick,
        };
        self.picked
    }

    /// A new frame starting at `pts` was taken for the clock at `t`.
    pub fn shown(&mut self, t: f64, pts: f64) {
        let Some(p) = self.period else { return };
        let angle = (t - pts).rem_euclid(p) / p * TAU;
        let (x, y) = self.phase;
        let (x, y) = (x + GAIN * (angle.cos() - x), y + GAIN * (angle.sin() - y));
        self.phase = (x, y);
        // Unsteady (not yet learned, a rate with no whole cadence, or a
        // few odd frames after a stall): keep the bias in use. Dropping it
        // would put the samples back on the boundaries.
        if x.hypot(y) < STEADY {
            return;
        }
        // Half a period past the boundaries, the way round nearest the
        // bias in use: a phase jittering about a boundary must not flip
        // the bias between +p/2 and -p/2. Past a whole period it wraps.
        let target = p / 2.0 - y.atan2(x).rem_euclid(TAU) / TAU * p;
        let b = target + p * ((self.bias - target) / p).round();
        self.bias = if b.abs() > p { b - p * b.signum() } else { b };
    }

    /// Seconds added to the clock: moves the samples half a period past
    /// the boundaries.
    #[cfg(test)]
    #[must_use]
    pub fn bias(&self) -> f64 {
        self.bias
    }
}

#[cfg(test)]
mod tests {
    use super::Cadence;

    const VSYNC: f64 = 1.0 / 120.0;

    /// Holds (vsyncs per frame) when the clock `t0 + k·VSYNC + jitter(k)`
    /// samples a `fps` video.
    fn holds(fps: f64, t0: f64, jitter: impl Fn(usize) -> f64, cadence: bool) -> Vec<usize> {
        let mut c = Cadence::default();
        let (mut out, mut current, mut held) = (Vec::new(), None, 0);
        for k in 0..2400 {
            let t = t0 + k as f64 * VSYNC + jitter(k);
            let at = if cadence { c.pick(t) } else { t };
            let frame = (at * fps).floor();
            if current != Some(frame) {
                if current.is_some() {
                    out.push(held);
                }
                current = Some(frame);
                held = 0;
                c.shown(t, frame / fps);
            }
            held += 1;
        }
        out.split_off(out.len() / 2)
    }

    /// Up to ±0.3 ms: the clock jitter seen on glass.
    fn jitter(k: usize) -> f64 {
        0.0003 * (k as f64 * 1.7).sin()
    }

    #[test]
    fn samples_on_a_boundary_judder_without_and_hold_steady_with_it() {
        // Regression: 30 fps on 120 Hz held frames 3 and 5 vsyncs in bursts.
        let raw = holds(30.0, 0.0, jitter, false);
        assert!(raw.iter().any(|&h| h != 4), "the case judders uncorrected: {raw:?}");
        let fixed = holds(30.0, 0.0, jitter, true);
        assert!(fixed.iter().all(|&h| h == 4), "{fixed:?}");
    }

    #[test]
    fn a_drifting_clock_breaks_the_cadence_once_per_wrap_not_in_bursts() {
        // The video clock gains 1 ms a second on the vsyncs: the phase
        // walks through a boundary every 8 s.
        let drift = |k: usize| jitter(k) + k as f64 * VSYNC * 0.001;
        let raw = holds(30.0, 0.0, drift, false).iter().filter(|&&h| h != 4).count();
        let fixed = holds(30.0, 0.0, drift, true).iter().filter(|&&h| h != 4).count();
        assert!(fixed <= 2, "fixed {fixed}, raw {raw}");
        assert!(raw > fixed, "fixed {fixed}, raw {raw}");
    }

    #[test]
    fn a_long_first_gap_does_not_teach_a_wrong_vsync() {
        // Regression: the first gap was 42 ms (the start of playback); the
        // period stuck there and 60p held frames 2, 1, 1, 2, 4.
        let stalled = |k: usize| if k == 0 { -4.0 * VSYNC } else { 0.0 };
        let h = holds(60.0, 0.0, stalled, true);
        assert!(h.iter().all(|&h| h == 2), "{h:?}");
    }

    #[test]
    fn odd_frames_after_a_stall_keep_the_bias() {
        // Regression: a run of off-phase frames pulled the phase below
        // `STEADY`, the bias dropped to 0 and 60p held frames 1, 3, 1, 3.
        let mut c = Cadence::default();
        let mut t = 0.0;
        for _ in 0..400 {
            t += VSYNC;
            let at = c.pick(t);
            c.shown(t, (at * 60.0).floor() / 60.0);
        }
        let learned = c.bias();
        assert!(learned.abs() > VSYNC / 4.0, "{learned}");
        for k in 0..20 {
            t += VSYNC;
            c.pick(t);
            c.shown(t, t - (k % 4) as f64 * VSYNC / 4.0);
        }
        assert!(c.bias() != 0.0);
    }

    #[test]
    fn sixty_and_twenty_four_hold_their_cadence() {
        assert!(holds(60.0, 0.0, jitter, true).iter().all(|&h| h == 2));
        let h = holds(24.0, 0.0, jitter, true);
        assert!(h.iter().all(|&h| h == 5), "{h:?}");
    }

    #[test]
    fn a_rate_with_no_whole_cadence_gets_no_bias() {
        // 25 fps on 120 Hz: 4.8 vsyncs a frame, the phase walks round.
        let mut c = Cadence::default();
        for k in 0..2400_u32 {
            let t = f64::from(k) * VSYNC;
            let at = c.pick(t);
            if k.is_multiple_of(5) {
                c.shown(t, (at * 25.0).floor() / 25.0);
            }
        }
        assert!(c.bias().abs() < 1e-9, "{}", c.bias());
    }

    #[test]
    fn a_bias_step_back_never_picks_an_earlier_time() {
        // Regression: a backward PTS on glass. A learned bias near +1 vsync
        // that drops to 0 would move the pick back across a boundary.
        let mut c = Cadence {
            bias: VSYNC,
            ..Cadence::default()
        };
        let a = c.pick(1.0);
        c.bias = 0.0;
        let b = c.pick(1.0 + VSYNC * 0.5);
        assert!(b >= a, "{b} < {a}");
        // A seek back is a new timeline: the pick follows it.
        assert!(c.pick(0.2) < 0.3);
    }

    #[test]
    fn the_bias_stays_within_a_vsync() {
        for i in 0..20 {
            let mut c = Cadence::default();
            let t0 = f64::from(i) / 20.0 * VSYNC;
            for k in 0..600 {
                let t = t0 + k as f64 * VSYNC;
                let at = c.pick(t);
                c.shown(t, (at * 30.0).floor() / 30.0);
                assert!(c.bias().abs() <= VSYNC + 1e-9);
            }
        }
    }
}
