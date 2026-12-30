//! Keeps the video as good as this computer can show it. It starts at the projector's own size
//! and rate, watches whether frames reach the screen in time, takes one step down when they do
//! not, and climbs back when there has been room for a while. A size or rate the person chose
//! is left as it is.

use std::time::Duration;

use artosia_slides::feed::{Counts, Effort};
use artosia_slides::frame::VideoLimit;

/// One look at the counts.
pub const TICK: Duration = Duration::from_secs(1);

/// What each step gives up, in the order the room would miss it least: the sharper scaling,
/// then the rate, then the size.
#[derive(Clone, Copy, Debug)]
struct Step {
    effort: Effort,
    /// 0 is the screen's own.
    rate: u32,
    height: u32,
    /// Small pictures a second for the operator.
    pictures: u32,
}

const STEPS: [Step; 5] = [
    Step { effort: Effort::Full, rate: 0, height: 0, pictures: 30 },
    Step { effort: Effort::Plain, rate: 0, height: 0, pictures: 30 },
    Step { effort: Effort::Light, rate: 30, height: 0, pictures: 15 },
    Step { effort: Effort::Light, rate: 30, height: 720, pictures: 10 },
    Step { effort: Effort::Light, rate: 24, height: 540, pictures: 5 },
];

/// What the painter, the decoder and the pictures are told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    pub effort: Effort,
    pub rate: u32,
    pub height: u32,
    pub pictures: u32,
}

/// Clean seconds before the first try at climbing back, and the most it grows to.
const CALM: u32 = 30;
const LONGEST_CALM: u32 = 600;
/// A climb undone within this many seconds was too early.
const TOO_EARLY: u32 = 20;

pub struct Governor {
    step: usize,
    /// The last four looks that said something, newest last: whether frames were lost.
    looks: Vec<bool>,
    calm: u32,
    calm_needed: u32,
    since_climb: Option<u32>,
    last: Counts,
}

impl Default for Governor {
    fn default() -> Self {
        Governor { step: 0, looks: Vec::new(), calm: 0, calm_needed: CALM, since_climb: None, last: Counts::default() }
    }
}

impl Governor {
    /// Something is given up now.
    pub fn held(&self) -> bool {
        self.step > 0
    }

    pub fn setting(&self, screen_rate: u32, limit: VideoLimit) -> Setting {
        let step = STEPS[self.step];
        let least = |a: u32, b: u32| if a == 0 || b == 0 { a.max(b) } else { a.min(b) };
        Setting {
            effort: step.effort,
            rate: if limit.rate > 0 { limit.rate } else { least(screen_rate, step.rate) },
            height: if limit.height > 0 { limit.height } else { step.height },
            pictures: step.pictures,
        }
    }

    /// Looks at the counts once a second. True when the step changed.
    pub fn look(&mut self, now: Counts) -> bool {
        let since = |a: u64, b: u64| a.saturating_sub(b);
        let last = std::mem::replace(&mut self.last, now);
        let (pushed, asked) = (since(now.pushed, last.pushed), since(now.asked, last.asked));
        self.since_climb = self.since_climb.map(|seconds| seconds + 1).filter(|seconds| *seconds <= TOO_EARLY);
        // Nothing playing, or no projector drawing it: that says nothing about the computer.
        if pushed < 5 || asked == 0 {
            self.looks.clear();
            return false;
        }
        let lost = since(now.skipped, last.skipped).max(since(now.late, last.late));
        let bad = lost * 10 > pushed;
        self.looks.push(bad);
        if self.looks.len() > 4 {
            self.looks.remove(0);
        }
        if bad {
            self.calm = 0;
            if self.looks.iter().filter(|bad| **bad).count() >= 3 && self.step + 1 < STEPS.len() {
                if self.since_climb.take().is_some() {
                    self.calm_needed = (self.calm_needed * 2).min(LONGEST_CALM);
                }
                self.step += 1;
                self.looks.clear();
                return true;
            }
            return false;
        }
        self.calm += 1;
        if self.step > 0 && self.calm >= self.calm_needed {
            self.step -= 1;
            self.calm = 0;
            self.since_climb = Some(0);
            self.looks.clear();
            return true;
        }
        false
    }
}

/// The rate to tell a person for `counted` frames in a second. A count is off by one as often as
/// not, so the nearest rate that videos are made in, or that was asked for, is told.
pub fn told_rate(counted: u32, asked: u32) -> u32 {
    [asked, 15, 24, 25, 30, 50, 60, 120].into_iter().filter(|rate| rate.abs_diff(counted) <= 1).min_by_key(|rate| rate.abs_diff(counted)).unwrap_or(counted)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `seconds` with `lost` of 60 frames lost each second.
    fn run(governor: &mut Governor, counts: &mut Counts, seconds: u32, lost: u64) -> u32 {
        (0..seconds)
            .filter(|_| {
                counts.pushed += 60;
                counts.asked += 60;
                counts.skipped += lost;
                governor.look(*counts)
            })
            .count() as u32
    }

    #[test]
    fn lag_steps_down_and_a_calm_half_minute_climbs_back() {
        let (mut governor, mut counts) = (Governor::default(), Counts::default());
        assert_eq!(run(&mut governor, &mut counts, 60, 1), 0, "one lost frame a second is nothing");
        run(&mut governor, &mut counts, 3, 20);
        assert_eq!(governor.step, 1);
        run(&mut governor, &mut counts, 3, 20);
        assert_eq!(governor.setting(60, VideoLimit::default()), Setting { effort: Effort::Light, rate: 30, height: 0, pictures: 15 });
        assert_eq!(run(&mut governor, &mut counts, 60, 0), 2);
        assert!(!governor.held());
    }

    #[test]
    fn a_count_off_by_one_still_tells_the_videos_rate() {
        assert_eq!([16, 14, 29, 31, 59, 24, 25].map(|counted| told_rate(counted, 144)), [15, 15, 30, 30, 60, 24, 25]);
        assert_eq!((told_rate(12, 60), told_rate(0, 60), told_rate(143, 144)), (12, 0, 144));
    }

    #[test]
    fn one_bad_second_changes_nothing() {
        let (mut governor, mut counts) = (Governor::default(), Counts::default());
        for _ in 0..10 {
            run(&mut governor, &mut counts, 1, 40);
            run(&mut governor, &mut counts, 5, 0);
        }
        assert!(!governor.held());
    }

    #[test]
    fn a_climb_that_fails_waits_longer_before_the_next() {
        let (mut governor, mut counts) = (Governor::default(), Counts::default());
        run(&mut governor, &mut counts, 3, 20);
        run(&mut governor, &mut counts, 30, 0);
        assert_eq!(governor.step, 0);
        run(&mut governor, &mut counts, 3, 20);
        assert_eq!(run(&mut governor, &mut counts, 59, 0), 0);
        assert_eq!(run(&mut governor, &mut counts, 1, 0), 1);
    }

    #[test]
    fn what_the_person_chose_is_kept() {
        let (mut governor, mut counts) = (Governor::default(), Counts::default());
        run(&mut governor, &mut counts, 60, 30);
        assert_eq!(governor.step, STEPS.len() - 1);
        let setting = governor.setting(60, VideoLimit { height: 1080, rate: 60 });
        assert_eq!((setting.height, setting.rate), (1080, 60));
        assert_eq!(governor.setting(50, VideoLimit::default()).rate, 24);
        assert_eq!(Governor::default().setting(144, VideoLimit::default()).rate, 144);
    }

    #[test]
    fn a_hidden_projector_or_a_still_background_says_nothing() {
        let mut governor = Governor::default();
        let mut counts = Counts::default();
        for _ in 0..20 {
            counts.pushed += 60;
            counts.skipped += 60;
            assert!(!governor.look(counts));
        }
        assert!(!governor.held());
    }
}
