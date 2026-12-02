//! Alarms: when one rings next, how its repeat reads, which is the nearest. On the wall clock in
//! the computer's time zone.

use crate::{apps::time, lang::tr};
use serde::{Deserialize, Serialize};

pub const MAX: usize = 50;
const DAY: u64 = 86_400_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    pub h: u8,
    pub m: u8,
    /// Bit 0 is Monday; none — once.
    pub days: u8,
    pub name: String,
    pub on: bool,
    /// The stored value of its ring; empty — the default one.
    #[serde(default)]
    pub sound: String,
}

impl Alarm {
    pub fn time(&self) -> String {
        format!("{}:{:02}", self.h, self.m)
    }

    /// The first ring after `after` (unix ms), `offset_ms` from UTC.
    pub fn next_ring(&self, after: u64, offset_ms: i64) -> u64 {
        let local = after as i64 + offset_ms;
        let midnight = local.div_euclid(DAY as i64) * DAY as i64 - offset_ms;
        let at = (i64::from(self.h) * 60 + i64::from(self.m)) * 60_000;
        for d in 0..8 {
            let t = midnight + d * DAY as i64 + at;
            if t <= after as i64 {
                continue;
            }
            let weekday = time::date(t as u64, offset_ms).weekday;
            if self.days == 0 || self.days & (1 << weekday) != 0 {
                return t as u64;
            }
        }
        // Unreachable with a day set; a week ahead is a safe answer.
        after + 7 * DAY
    }
}

pub fn day_short(day: u8) -> String {
    match day {
        0 => tr!("app.clock.day0"),
        1 => tr!("app.clock.day1"),
        2 => tr!("app.clock.day2"),
        3 => tr!("app.clock.day3"),
        4 => tr!("app.clock.day4"),
        5 => tr!("app.clock.day5"),
        _ => tr!("app.clock.day6"),
    }
    .into()
}

pub fn repeat_text(days: u8) -> String {
    match days & 0x7F {
        0 => tr!("app.clock.once").into(),
        0b001_1111 => tr!("app.clock.weekdays").into(),
        0b110_0000 => tr!("app.clock.weekends").into(),
        0b111_1111 => tr!("app.clock.daily").into(),
        d => (0..7)
            .filter(|i| d & (1 << i) != 0)
            .map(day_short)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

pub fn nearest_text(alarms: &[Alarm], now: u64, offset_ms: i64) -> String {
    let Some(t) = alarms
        .iter()
        .filter(|a| a.on)
        .map(|a| a.next_ring(now, offset_ms))
        .min()
    else {
        return tr!("app.clock.all_off").into();
    };
    let days = (t as i64 + offset_ms).div_euclid(DAY as i64)
        - (now as i64 + offset_ms).div_euclid(DAY as i64);
    let when: String = match days {
        0 => tr!("app.clock.today").into(),
        1 => tr!("app.clock.tomorrow").into(),
        _ => match time::date(t, offset_ms).weekday {
            0 => tr!("app.clock.on0"),
            1 => tr!("app.clock.on1"),
            2 => tr!("app.clock.on2"),
            3 => tr!("app.clock.on3"),
            4 => tr!("app.clock.on4"),
            5 => tr!("app.clock.on5"),
            _ => tr!("app.clock.on6"),
        }
        .into(),
    };
    let ms = time::day_ms(t, offset_ms);
    let clock = format!("{}:{:02}", ms / 3_600_000, ms / 60_000 % 60);
    tr!("app.clock.nearest", when = when, time = clock).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{self, Lang};

    /// Tuesday 24 November 2026, 10:00 in Kyiv (UTC+2).
    const NOW: u64 = 1_795_507_200_000;
    const KYIV: i64 = 2 * 3_600_000;
    const HOUR: u64 = 3_600_000;

    fn alarm(h: u8, m: u8, days: u8) -> Alarm {
        Alarm {
            h,
            m,
            days,
            name: String::new(),
            on: true,
            sound: String::new(),
        }
    }

    #[test]
    fn a_once_alarm_rings_at_the_next_such_time() {
        assert_eq!(alarm(11, 30, 0).next_ring(NOW, KYIV), NOW + HOUR + HOUR / 2);
        assert_eq!(
            alarm(7, 0, 0).next_ring(NOW, KYIV),
            NOW + 21 * HOUR,
            "tomorrow"
        );
        assert_eq!(
            alarm(10, 0, 0).next_ring(NOW, KYIV),
            NOW + 24 * HOUR,
            "not this very moment"
        );
    }

    #[test]
    fn a_repeating_alarm_waits_for_its_day() {
        // Weekends only: Saturday is four days after Tuesday.
        assert_eq!(
            alarm(8, 30, 0b110_0000).next_ring(NOW, KYIV),
            NOW + 4 * 24 * HOUR - HOUR - HOUR / 2
        );
        // Tuesday only, and today's time has passed: next week.
        assert_eq!(
            alarm(9, 0, 0b10).next_ring(NOW, KYIV),
            NOW + 7 * 24 * HOUR - HOUR
        );
    }

    #[test]
    fn the_repeat_reads_as_people_say_it() {
        lang::with(Lang::Ru, || {
            assert_eq!(repeat_text(0), "Однократно");
            assert_eq!(repeat_text(0b001_1111), "По будням");
            assert_eq!(repeat_text(0b110_0000), "По выходным");
            assert_eq!(repeat_text(0b111_1111), "Ежедневно");
            assert_eq!(repeat_text(0b001_0101), "Пн, Ср, Пт");
        });
    }

    #[test]
    fn the_nearest_alarm_says_when() {
        lang::with(Lang::Ru, || {
            let mut list = vec![alarm(7, 0, 0b001_1111), alarm(11, 0, 0)];
            assert_eq!(
                nearest_text(&list, NOW, KYIV),
                "Ближайший — сегодня в 11:00"
            );
            list[1].on = false;
            assert_eq!(nearest_text(&list, NOW, KYIV), "Ближайший — завтра в 7:00");
            list[0].days = 0b100_0000;
            assert_eq!(
                nearest_text(&list, NOW, KYIV),
                "Ближайший — в воскресенье в 7:00"
            );
            list[0].on = false;
            assert_eq!(
                nearest_text(&list, NOW, KYIV),
                "Включите хотя бы один будильник"
            );
        });
    }
}
