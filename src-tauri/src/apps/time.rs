//! A running time an app shows (a stopwatch, a countdown): the app says where it counts from, the
//! island refreshes the text itself, at the precision of the view, only while it is on screen. So
//! a stopwatch's hundredths cost nothing to the app and nothing at rest.

use crate::lang::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// From the mark on: a stopwatch.
    Up,
    /// Down to the mark: a timer. Whole seconds are rounded up, so 0:00 comes only at the end.
    Down,
}

/// The finest the app wants shown; a view may show less (collapsed: seconds, at rest: minutes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Precision {
    /// Changes every 30 s: "5 min", "1 h 05 min".
    Minutes,
    Seconds,
    Hundredths,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub count: Count,
    /// Unix ms: where an up count starts, where a down count ends.
    pub mark_ms: u64,
    /// Stopped (paused): the time it shows, the mark aside.
    pub held_ms: Option<u64>,
    pub precision: Precision,
}

impl Clock {
    pub fn elapsed(&self, unix_ms: u64) -> u64 {
        if let Some(held) = self.held_ms {
            return held;
        }
        match self.count {
            Count::Up => unix_ms.saturating_sub(self.mark_ms),
            Count::Down => self.mark_ms.saturating_sub(unix_ms),
        }
    }

    pub fn running(&self) -> bool {
        self.held_ms.is_none()
    }

    /// What it reads now, no finer than `view`.
    pub fn text(&self, unix_ms: u64, view: Precision) -> String {
        let ms = self.elapsed(unix_ms);
        match self.precision.min(view) {
            Precision::Minutes => minutes(ms, self.count),
            Precision::Seconds => seconds(ms, self.count),
            Precision::Hundredths => {
                format!("{},{:02}", seconds(ms, Count::Up), (ms % 1000) / 10)
            }
        }
    }

    /// When the text at `view` changes next (unix ms); `None` — it doesn't (stopped).
    pub fn next_change(&self, unix_ms: u64, view: Precision) -> Option<u64> {
        if !self.running() {
            return None;
        }
        let step = match self.precision.min(view) {
            Precision::Minutes => 30_000,
            Precision::Seconds => 1_000,
            Precision::Hundredths => 10,
        };
        // Steps are counted from the mark, so the change lands on the second's edge.
        let offset = unix_ms.abs_diff(self.mark_ms) % step;
        let wait = match self.count {
            Count::Up => step - offset,
            Count::Down if offset == 0 => step,
            Count::Down => offset,
        };
        Some(unix_ms + wait)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    /// Monday 0.
    pub weekday: u8,
    pub day: u32,
    /// January 1.
    pub month: u32,
}

/// The day of the calendar at `unix_ms`, `offset_ms` from UTC.
pub fn date(unix_ms: u64, offset_ms: i64) -> Date {
    let local = unix_ms as i64 + offset_ms;
    let days = local.div_euclid(86_400_000);
    // 1 January 1970 was a Thursday.
    let weekday = (days + 3).rem_euclid(7) as u8;
    // Days to a civil date, after Howard Hinnant's algorithm: eras of 400 years from March.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    Date {
        weekday,
        day: (doy - (153 * mp + 2) / 5 + 1) as u32,
        month: (if mp < 10 { mp + 3 } else { mp - 9 }) as u32,
    }
}

pub fn weekday_day(unix_ms: u64, offset_ms: i64) -> String {
    let d = date(unix_ms, offset_ms);
    let weekday = match d.weekday {
        0 => tr!("time.wd0"),
        1 => tr!("time.wd1"),
        2 => tr!("time.wd2"),
        3 => tr!("time.wd3"),
        4 => tr!("time.wd4"),
        5 => tr!("time.wd5"),
        _ => tr!("time.wd6"),
    };
    format!("{weekday} {}", d.day)
}

/// The time of day at `unix_ms`, `offset_ms` from UTC.
pub fn day_ms(unix_ms: u64, offset_ms: i64) -> i64 {
    (unix_ms as i64 + offset_ms).rem_euclid(86_400_000)
}

fn seconds(ms: u64, count: Count) -> String {
    let total = match count {
        Count::Up => ms / 1000,
        Count::Down => ms.div_ceil(1000),
    };
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// A countdown never reads "0 min" while it runs.
fn minutes(ms: u64, count: Count) -> String {
    let total = match count {
        Count::Up => ms / 60_000,
        Count::Down => ms.div_ceil(60_000).max(1),
    };
    let (h, m) = (total / 60, total % 60);
    if h > 0 {
        tr!("time.hours_minutes", h = h, m = format!("{m:02}")).into()
    } else {
        tr!("time.minutes", m = m).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{self, Lang};

    fn up(mark: u64) -> Clock {
        Clock {
            count: Count::Up,
            mark_ms: mark,
            held_ms: None,
            precision: Precision::Hundredths,
        }
    }

    fn down(end: u64) -> Clock {
        Clock {
            count: Count::Down,
            mark_ms: end,
            held_ms: None,
            precision: Precision::Seconds,
        }
    }

    #[test]
    fn a_stopwatch_shows_hundredths_only_where_the_view_allows() {
        let c = up(1_000);
        let now = 1_000 + 3 * 60_000 + 25_478;
        assert_eq!(c.text(now, Precision::Hundredths), "03:25,47");
        assert_eq!(c.text(now, Precision::Seconds), "03:25");
        assert_eq!(
            c.text(1_000 + 3_600_000 + 5_000, Precision::Seconds),
            "1:00:05"
        );
    }

    #[test]
    fn a_countdown_rounds_up_and_never_shows_hundredths() {
        let c = down(300_000);
        assert_eq!(c.text(0, Precision::Hundredths), "05:00");
        assert_eq!(c.text(600, Precision::Seconds), "05:00", "4:59.4 left");
        assert_eq!(c.text(1_000, Precision::Seconds), "04:59");
        assert_eq!(c.text(299_999, Precision::Seconds), "00:01");
        assert_eq!(c.text(400_000, Precision::Seconds), "00:00");
    }

    #[test]
    fn at_rest_it_reads_in_minutes() {
        lang::with(Lang::Ru, || {
            assert_eq!(down(300_000).text(0, Precision::Minutes), "5 мин");
            assert_eq!(down(300_000).text(299_000, Precision::Minutes), "1 мин");
            assert_eq!(up(0).text(59_000, Precision::Minutes), "0 мин");
            assert_eq!(up(0).text(65 * 60_000, Precision::Minutes), "1 ч 05 мин");
        });
    }

    #[test]
    fn a_held_clock_shows_its_time_and_never_changes() {
        let c = Clock {
            held_ms: Some(61_000),
            ..up(0)
        };
        assert_eq!(c.text(999_999, Precision::Seconds), "01:01");
        assert_eq!(c.next_change(5, Precision::Seconds), None);
    }

    #[test]
    fn the_calendar_knows_the_weekday_and_the_date() {
        let at = |weekday, day, month| Date {
            weekday,
            day,
            month,
        };
        // 2026-11-24 10:00 UTC is a Tuesday.
        let t = 1_795_514_400_000;
        assert_eq!(date(t, 0), at(1, 24, 11));
        // In Tokyo it is already 19:00 the same day; at UTC-11 still the 23rd, a Monday.
        assert_eq!(date(t, 9 * 3_600_000), at(1, 24, 11));
        assert_eq!(date(t, -11 * 3_600_000), at(0, 23, 11));
        assert_eq!(date(0, 0), at(3, 1, 1), "1 January 1970, a Thursday");
        assert_eq!(date(1_798_675_200_000, 0), at(3, 31, 12), "2026-12-31");
        assert_eq!(day_ms(t, 2 * 3_600_000), 12 * 3_600_000);
        lang::with(Lang::Ru, || assert_eq!(weekday_day(t, 0), "ВТ 24"));
    }

    #[test]
    fn the_next_change_lands_on_the_step_s_edge() {
        assert_eq!(
            up(1_000).next_change(3_400, Precision::Seconds),
            Some(4_000)
        );
        assert_eq!(
            up(1_000).next_change(3_400, Precision::Hundredths),
            Some(3_410)
        );
        // 5.6 s left reads 6; it turns 5 when 5.0 s are left.
        assert_eq!(
            down(10_000).next_change(4_400, Precision::Seconds),
            Some(5_000)
        );
        assert_eq!(
            down(10_000).next_change(5_000, Precision::Seconds),
            Some(6_000)
        );
        assert_eq!(up(0).next_change(10_000, Precision::Minutes), Some(30_000));
    }
}
