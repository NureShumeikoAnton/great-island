//! The timer and the stopwatch of the clock app: what they do on each press, on the wall clock
//! (unix ms), so they survive sleep and a restart.

use serde::{Deserialize, Serialize};

pub const PRESETS_MIN: [u64; 9] = [1, 3, 5, 10, 15, 20, 30, 45, 60];
const DEFAULT_MS: u64 = 5 * 60_000;
const MINUTE: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Run {
    Idle,
    Running {
        end: u64,
    },
    Paused {
        left: u64,
    },
    /// It ran out at `ended` and rings since `since`.
    Ringing {
        since: u64,
        ended: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Hours,
    Minutes,
    Seconds,
}

impl Part {
    pub fn max(self) -> u64 {
        match self {
            Self::Hours => 23,
            Self::Minutes | Self::Seconds => 59,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    /// What a start counts down from.
    pub set: u64,
    pub run: Run,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            set: DEFAULT_MS,
            run: Run::Idle,
        }
    }
}

impl Timer {
    pub fn busy(&self) -> bool {
        self.run != Run::Idle
    }

    pub fn preset(&mut self, minutes: u64) {
        if !self.busy() {
            self.set = minutes * MINUTE;
        }
    }

    pub fn part(&self, part: Part) -> u64 {
        let s = self.set / 1000;
        match part {
            Part::Hours => s / 3600,
            Part::Minutes => s / 60 % 60,
            Part::Seconds => s % 60,
        }
    }

    /// One part set to `value` (held to its range), the others kept.
    pub fn set_part(&mut self, part: Part, value: u64) {
        if self.busy() {
            return;
        }
        let mut parts = [Part::Hours, Part::Minutes, Part::Seconds].map(|p| self.part(p));
        let i = part as usize;
        parts[i] = value.min(part.max());
        self.set = (parts[0] * 3600 + parts[1] * 60 + parts[2]) * 1000;
    }

    /// A step up or down that goes round: from 59 seconds up is 0.
    pub fn bump(&mut self, part: Part, up: bool) {
        let span = part.max() + 1;
        let now = self.part(part);
        self.set_part(
            part,
            if up {
                (now + 1) % span
            } else {
                (now + span - 1) % span
            },
        );
    }

    pub fn start(&mut self, now: u64) {
        if self.run == Run::Idle && self.set > 0 {
            self.run = Run::Running {
                end: now + self.set,
            };
        }
    }

    pub fn pause(&mut self, now: u64) {
        if let Run::Running { end } = self.run {
            self.run = Run::Paused {
                left: end.saturating_sub(now),
            };
        }
    }

    pub fn resume(&mut self, now: u64) {
        if let Run::Paused { left } = self.run {
            self.run = Run::Running { end: now + left };
        }
    }

    /// A minute more: on a running timer, or a new minute on one that rings.
    pub fn more(&mut self, now: u64) {
        self.run = match self.run {
            Run::Running { end } => Run::Running { end: end + MINUTE },
            Run::Paused { left } => Run::Paused {
                left: left + MINUTE,
            },
            Run::Ringing { .. } => Run::Running { end: now + MINUTE },
            Run::Idle => Run::Idle,
        };
    }

    pub fn reset(&mut self) {
        self.run = Run::Idle;
    }

    /// What is left, for the display: the set time while idle, none while ringing.
    pub fn left(&self, now: u64) -> u64 {
        match self.run {
            Run::Idle => self.set,
            Run::Running { end } => end.saturating_sub(now),
            Run::Paused { left } => left,
            Run::Ringing { .. } => 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopwatch {
    /// Counted before the last start.
    pub acc: u64,
    pub started: Option<u64>,
    /// Each lap's own length, the first first.
    pub laps: Vec<u64>,
}

impl Stopwatch {
    pub fn elapsed(&self, now: u64) -> u64 {
        self.acc + self.started.map_or(0, |s| now.saturating_sub(s))
    }

    pub fn running(&self) -> bool {
        self.started.is_some()
    }

    pub fn idle(&self) -> bool {
        self.started.is_none() && self.acc == 0
    }

    pub fn start(&mut self, now: u64) {
        self.started.get_or_insert(now);
    }

    pub fn pause(&mut self, now: u64) {
        self.acc = self.elapsed(now);
        self.started = None;
    }

    pub fn lap(&mut self, now: u64) {
        if self.running() {
            let before: u64 = self.laps.iter().sum();
            self.laps.push(self.elapsed(now) - before);
        }
    }

    /// The lap that goes on: where it counts from while running (unix ms), or its length while
    /// paused.
    pub fn current_lap(&self) -> (Option<u64>, u64) {
        let before: u64 = self.laps.iter().sum();
        let held = self.acc.saturating_sub(before);
        (self.started.map(|s| s.saturating_sub(held)), held)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_minutes_and_seconds_are_set_apart() {
        let mut t = Timer::default();
        t.set_part(Part::Hours, 2);
        t.set_part(Part::Seconds, 75);
        assert_eq!(t.set, (2 * 3600 + 5 * 60 + 59) * 1000, "held to 59");
        t.bump(Part::Seconds, true);
        assert_eq!(t.part(Part::Seconds), 0, "goes round");
        assert_eq!(t.part(Part::Minutes), 5, "without carrying");
        t.bump(Part::Hours, false);
        t.bump(Part::Hours, false);
        t.bump(Part::Hours, false);
        assert_eq!(t.part(Part::Hours), 23);
    }

    #[test]
    fn a_timer_counts_pauses_and_gets_a_minute_more() {
        let mut t = Timer::default();
        t.preset(3);
        t.start(1_000);
        assert_eq!(t.left(61_000), 120_000);
        t.pause(61_000);
        assert_eq!(t.left(999_999), 120_000, "paused");
        t.resume(100_000);
        t.more(100_000);
        assert_eq!(t.run, Run::Running { end: 280_000 });
        t.preset(10);
        assert_eq!(t.set, 180_000, "presets wait while it runs");
        t.run = Run::Ringing {
            since: 300_000,
            ended: 280_000,
        };
        t.more(300_000);
        assert_eq!(t.run, Run::Running { end: 360_000 });
        t.reset();
        assert_eq!(t.left(0), 180_000, "back to what it was set to");
    }

    #[test]
    fn a_stopwatch_keeps_its_laps() {
        let mut w = Stopwatch::default();
        w.start(0);
        w.lap(10_000);
        w.lap(25_000);
        w.pause(30_000);
        w.lap(40_000);
        assert_eq!(w.laps, [10_000, 15_000], "no lap while paused");
        assert_eq!(w.current_lap(), (None, 5_000));
        w.start(100_000);
        assert_eq!(w.elapsed(105_000), 35_000);
        assert_eq!(
            w.current_lap(),
            (Some(95_000), 5_000),
            "counts from the lap's start"
        );
        w.reset();
        assert!(w.idle());
    }
}
