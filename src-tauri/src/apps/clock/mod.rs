//! The clock app (TASK_14): a timer, a stopwatch, alarms and world time on one page with tabs at
//! the bottom.
//!
//! 1. The timer counts down on the wall clock, from a preset or hours, minutes and seconds set
//!    by arrows, the wheel or typed digits; at its end it rings by the usual rules (a notice with
//!    +1 min and Stop) for five minutes at most. The stopwatch counts up with laps, the fastest
//!    and the slowest marked. Both are pages of the ribbon while they run, with their keys, and
//!    both survive a restart.
//! 2. Alarms (up to 50) ring at their time on their days, each with its own sound: an urgent
//!    notice that rings until Snooze or Turn off, ten minutes at most, then it is missed. A
//!    snooze is told by a notice that can turn it off. An alarm that was due while the computer
//!    slept is a quiet "missed" notice; the computer is never woken. A one-time alarm turns itself
//!    off after its time. A drag to the left takes an alarm away.
//! 3. A new alarm or a change is made on the page itself: the name, the time by arrows, the
//!    wheel or typed digits, the days, the sound (heard as it is picked).
//! 4. World time: a dial for the zone in focus (the computer's own at first) and up to three of
//!    Windows' time zones from the settings; a press on a row puts it in focus.

pub mod adapters;
mod alarms;
mod view;
mod watch;
mod zones;

use super::{
    Applet, Chime, Choice, Context, Effect, Event, Icon, Key, Kind, Lifetime, Live, Manifest,
    Notice, NoticeKey, Reach, Reading, Ribbon, Ring,
    prefs::{Field, FieldKind},
    time::{self, Clock as Running, Count, Precision},
    ui::{Action, Align, DialSize, Digits, Node, Page, State, Style, Symbol, Tab, Tint, Tone},
};
use crate::{lang::tr, region::Regions};
use alarms::{Alarm, MAX};
use serde::{Deserialize, Serialize};
use watch::{PRESETS_MIN, Part, Run, Stopwatch, Timer};
use zones::Zones;

const TAB_TIMER: u16 = 1;
const TAB_STOPWATCH: u16 = 2;
const TAB_ALARM: u16 = 3;
const TAB_WORLD: u16 = 4;
const PRESET: u16 = 10;
const START: u16 = 20;
const PAUSE: u16 = 21;
const RESUME: u16 = 22;
const RESET: u16 = 23;
const MORE: u16 = 24;
const STOP: u16 = 25;
const SW_START: u16 = 30;
const SW_PAUSE: u16 = 31;
const SW_LAP: u16 = 32;
const SW_RESET: u16 = 33;
const NEW: u16 = 40;
const CANCEL: u16 = 41;
const SAVE: u16 = 42;
const DELETE: u16 = 43;
const NAME: u16 = 44;
const H_UP: u16 = 45;
const H_DOWN: u16 = 46;
const H_CHOOSE: u16 = 47;
const M_UP: u16 = 48;
const M_DOWN: u16 = 49;
const M_CHOOSE: u16 = 50;
const SOUND: u16 = 51;
const DAY: u16 = 60;
const SNOOZE: u16 = 70;
const ALARM_OFF: u16 = 71;
const SNOOZE_OFF: u16 = 72;
const SHOW_TIMER: u16 = 80;
const SHOW_STOPWATCH: u16 = 81;
const ADD_CITY: u16 = 82;
const FOCUS_HERE: u16 = 83;
/// The timer's hours, minutes and seconds: up, down and choose for each, in that order.
const T_SPIN: u16 = 90;
const EDIT: u16 = 1000;
const FLIP: u16 = 2000;
const FOCUS: u16 = 3000;
const REMOVE: u16 = 4000;

const ALARM_TAG: u16 = 1;
const TIMER_TAG: u16 = 2;
const SNOOZE_TAG: u16 = 3;

/// The next thing due (an end, a ring, a limit).
const PLAN: u16 = 1;
/// The times on the alarms' and world time's pages turn with the minute.
const MINUTE: u16 = 2;
/// The toast's time is up.
const TOAST: u16 = 3;
const TOAST_MS: u64 = 3_000;
const CLOSE_AWAY_MS: u32 = 3_000;

const MINUTE_MS: u64 = 60_000;
const DAY_MS: i64 = 86_400_000;
/// Later than this after its time, a ring is no ring but a miss: the computer slept.
const GRACE_MS: u64 = 90_000;
const TIMER_RING_MS: u64 = 5 * MINUTE_MS;
const ALARM_RING_MS: u64 = 10 * MINUTE_MS;
const NAME_MAX: u16 = 40;
const CITIES_MAX: usize = 3;
const PARTS: [Part; 3] = [Part::Hours, Part::Minutes, Part::Seconds];

/// The alarm's sounds: the stored value and the ring.
const SOUNDS: [(&str, Ring); 5] = [
    ("tritone", Ring::Tritone),
    ("melody", Ring::Melody),
    ("rise", Ring::Rise),
    ("organ", Ring::Organ),
    ("march", Ring::March),
];
const DEFAULT_SOUND: usize = 1;

fn sound_index(value: &str) -> usize {
    SOUNDS
        .iter()
        .position(|(v, _)| *v == value)
        .unwrap_or(DEFAULT_SOUND)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Section {
    #[default]
    Timer,
    Stopwatch,
    Alarm,
    World,
}

struct Editor {
    /// `None` — a new alarm.
    index: Option<usize>,
    alarm: Alarm,
    focus: Part,
    typed: String,
}

/// An alarm that rings, or rings again after a snooze at `at`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Ringing {
    at: u64,
    time: String,
    name: String,
    #[serde(default)]
    sound: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    tab: Section,
    timer: Timer,
    watch: Stopwatch,
    alarms: Vec<Alarm>,
    snooze: Option<Ringing>,
    /// World time's zone in focus, by key; `None` — the computer's own.
    focus: Option<String>,
}

#[derive(Clone)]
struct City {
    key: String,
    name: String,
    offset: i64,
}

pub struct Clock {
    zones: Box<dyn Zones>,
    saved: Saved,
    editor: Option<Editor>,
    ringing: Option<Ringing>,
    /// Alarms are looked at up to this moment: what fell between it and now is due.
    checked: u64,
    cities: Vec<City>,
    here: City,
    timer_focus: Part,
    timer_typed: String,
    /// Shown over the alarm page until the `TOAST` timer fires.
    toast: Option<String>,
    open: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self::with(Box::new(adapters::zones::WindowsZones))
    }
}

/// "14:05" at a moment, `offset_ms` from UTC.
fn clock_at(unix_ms: u64, offset_ms: i64) -> String {
    let ms = time::day_ms(unix_ms, offset_ms);
    format!("{}:{:02}", ms / 3_600_000, ms / 60_000 % 60)
}

fn notice_key(label: impl Into<String>, action: u16, tone: Tone) -> NoticeKey {
    NoticeKey {
        label: label.into(),
        symbol: None,
        action: Action(action),
        tone,
    }
}

/// How long until a moment, in whole minutes rounded up.
fn left_text(ms: u64) -> String {
    let minutes = ms.div_ceil(MINUTE_MS);
    let (h, m) = (minutes / 60, minutes % 60);
    let left: String = match (h, m) {
        (0, 0) => tr!("app.clock.under_minute").into(),
        (0, m) => tr!("time.minutes", m = m).into(),
        (h, 0) => tr!("time.hours", h = h).into(),
        (h, m) => tr!("time.hours_minutes", h = h, m = m).into(),
    };
    tr!("app.clock.until_alarm", left = left).into()
}

impl Clock {
    pub fn with(zones: Box<dyn Zones>) -> Self {
        Self {
            zones,
            saved: Saved::default(),
            editor: None,
            ringing: None,
            checked: 0,
            cities: Vec::new(),
            here: City {
                key: String::new(),
                name: String::new(),
                offset: 0,
            },
            timer_focus: Part::Minutes,
            timer_typed: String::new(),
            toast: None,
            open: false,
        }
    }

    fn refresh_cities(&mut self, cx: &Context) {
        let keys = cx.values.lookups("cities");
        let list = self.zones.list().unwrap_or_default();
        let named = |key: &str| {
            list.iter()
                .find(|z| z.key == key)
                .map(|z| zones::name(&z.display).to_string())
        };
        self.cities = keys
            .iter()
            .filter_map(|key| {
                let name = named(key)?;
                let offset = self.zones.offset(key, cx.unix_ms).ok()?;
                Some(City {
                    key: key.to_string(),
                    name,
                    offset,
                })
            })
            .collect();
        let key = self.zones.here().unwrap_or_default();
        self.here = City {
            name: named(&key).unwrap_or_else(|| tr!("app.clock.here").into()),
            key,
            offset: cx.utc_offset_ms,
        };
    }

    fn focused(&self) -> &City {
        self.saved
            .focus
            .as_ref()
            .and_then(|key| self.cities.iter().find(|c| &c.key == key))
            .unwrap_or(&self.here)
    }

    fn alarm_notice(&self, r: &Ringing, cx: &Context) -> Notice {
        Notice {
            tag: ALARM_TAG,
            text: r.name.clone(),
            ring: Some(SOUNDS[sound_index(&r.sound)].1),
            keys: vec![
                notice_key(tr!("app.clock.snooze"), SNOOZE, Tone::Plain),
                notice_key(tr!("app.clock.off"), ALARM_OFF, Tone::Stop),
            ],
            urgent: true,
            over_fullscreen: cx.values.toggle("fullscreen"),
            ..Notice::new(
                Symbol::AlarmClock,
                Tint::Due,
                tr!("app.clock.alarm_title", time = r.time.clone()),
            )
        }
    }

    fn missed(time: &str, why: &str) -> Notice {
        Notice {
            text: why.into(),
            ..Notice::new(
                Symbol::AlarmClock,
                Tint::Due,
                tr!("app.clock.missed_alarm", time = time),
            )
        }
    }

    /// What fell due by now: a timer's end, an alarm, a snooze, a ring left too long.
    fn check(&mut self, cx: &Context, fx: &mut Vec<Effect>) {
        let (now, off) = (cx.unix_ms, cx.utc_offset_ms);
        let timer = &mut self.saved.timer;
        match timer.run {
            Run::Running { end } if end <= now => {
                if now - end > GRACE_MS {
                    timer.run = Run::Idle;
                    fx.push(Effect::Notify(Notice {
                        text: tr!("app.clock.asleep").into(),
                        sound: Some(Chime::Caution),
                        ..Notice::new(
                            Symbol::Timer,
                            Tint::Due,
                            tr!("app.clock.timer_missed", time = clock_at(end, off)),
                        )
                    }));
                } else {
                    timer.run = Run::Ringing {
                        since: now,
                        ended: end,
                    };
                    fx.push(Effect::Notify(Notice {
                        tag: TIMER_TAG,
                        text: tr!("app.clock.time_up").into(),
                        ring: Some(Ring::Timer),
                        keys: vec![
                            notice_key(tr!("app.clock.more"), MORE, Tone::Plain),
                            notice_key(tr!("app.clock.stop"), STOP, Tone::Stop),
                        ],
                        ..Notice::new(Symbol::Timer, Tint::Due, tr!("app.clock.tab_timer"))
                    }));
                }
            }
            Run::Ringing { since, .. } if now >= since + TIMER_RING_MS => {
                timer.run = Run::Idle;
                fx.push(Effect::Withdraw { tag: TIMER_TAG });
            }
            _ => {}
        }

        if let Some(r) = &self.ringing
            && now >= r.at + ALARM_RING_MS
        {
            fx.push(Effect::Withdraw { tag: ALARM_TAG });
            fx.push(Effect::Notify(Self::missed(
                &r.time,
                &tr!("app.clock.unanswered"),
            )));
            self.ringing = None;
        }

        let mut due: Vec<(u64, Ringing)> = Vec::new();
        if let Some(s) = &self.saved.snooze
            && s.at <= now
        {
            due.push((s.at, s.clone()));
            self.saved.snooze = None;
            fx.push(Effect::Withdraw { tag: SNOOZE_TAG });
        }
        for alarm in self.saved.alarms.iter_mut().filter(|a| a.on) {
            let t = alarm.next_ring(self.checked, off);
            if t <= now {
                due.push((
                    t,
                    Ringing {
                        at: t,
                        time: alarm.time(),
                        name: alarm.name.clone(),
                        sound: alarm.sound.clone(),
                    },
                ));
                if alarm.days == 0 {
                    alarm.on = false;
                }
            }
        }
        self.checked = now;
        due.sort_by_key(|d| d.0);
        let last = due.len().saturating_sub(1);
        for (i, (t, r)) in due.into_iter().enumerate() {
            if i == last && now - t <= GRACE_MS {
                fx.push(Effect::Notify(self.alarm_notice(&r, cx)));
                self.ringing = Some(Ringing { at: now, ..r });
            } else {
                fx.push(Effect::Notify(Self::missed(
                    &r.time,
                    &tr!("app.clock.asleep"),
                )));
            }
        }
    }

    /// One timer for whatever is due next.
    fn plan(&self, cx: &Context, fx: &mut Vec<Effect>) {
        let (now, off) = (cx.unix_ms, cx.utc_offset_ms);
        let mut next: Vec<u64> = Vec::new();
        match self.saved.timer.run {
            Run::Running { end } => next.push(end),
            Run::Ringing { since, .. } => next.push(since + TIMER_RING_MS),
            _ => {}
        }
        if let Some(r) = &self.ringing {
            next.push(r.at + ALARM_RING_MS);
        }
        if let Some(s) = &self.saved.snooze {
            next.push(s.at);
        }
        next.extend(
            self.saved
                .alarms
                .iter()
                .filter(|a| a.on)
                .map(|a| a.next_ring(self.checked.max(now), off)),
        );
        match next.into_iter().min() {
            Some(at) => fx.push(Effect::After {
                timer: PLAN,
                ms: at.saturating_sub(now).max(1),
            }),
            None => fx.push(Effect::Stop { timer: PLAN }),
        }
    }

    fn arm_minute(&self, cx: &Context, fx: &mut Vec<Effect>) {
        let ticking = self.open
            && self.editor.is_none()
            && matches!(self.saved.tab, Section::Alarm | Section::World);
        if ticking {
            let into = time::day_ms(cx.unix_ms, cx.utc_offset_ms) as u64 % MINUTE_MS;
            fx.push(Effect::After {
                timer: MINUTE,
                ms: MINUTE_MS - into + 50,
            });
        } else {
            fx.push(Effect::Stop { timer: MINUTE });
        }
    }

    fn press(&mut self, code: u16, cx: &Context, fx: &mut Vec<Effect>) {
        let now = cx.unix_ms;
        let timer = &mut self.saved.timer;
        match code {
            START => timer.start(now),
            PAUSE => timer.pause(now),
            RESUME => timer.resume(now),
            c if (PRESET..PRESET + PRESETS_MIN.len() as u16).contains(&c) => {
                timer.preset(PRESETS_MIN[usize::from(c - PRESET)]);
                self.timer_typed.clear();
            }
            c if (T_SPIN..T_SPIN + 9).contains(&c) => {
                let part = PARTS[usize::from((c - T_SPIN) / 3)];
                self.timer_focus = part;
                self.timer_typed.clear();
                match (c - T_SPIN) % 3 {
                    0 => timer.bump(part, true),
                    1 => timer.bump(part, false),
                    _ => {}
                }
            }
            RESET | STOP => {
                if matches!(timer.run, Run::Ringing { .. }) {
                    fx.push(Effect::Withdraw { tag: TIMER_TAG });
                }
                timer.reset();
            }
            MORE => {
                if matches!(timer.run, Run::Ringing { .. }) {
                    fx.push(Effect::Withdraw { tag: TIMER_TAG });
                }
                timer.more(now);
            }
            _ => self.press_other(code, cx, fx),
        }
    }

    fn press_other(&mut self, code: u16, cx: &Context, fx: &mut Vec<Effect>) {
        let now = cx.unix_ms;
        match code {
            TAB_TIMER | SHOW_TIMER => self.saved.tab = Section::Timer,
            TAB_STOPWATCH | SHOW_STOPWATCH => self.saved.tab = Section::Stopwatch,
            TAB_ALARM => self.saved.tab = Section::Alarm,
            TAB_WORLD => self.saved.tab = Section::World,
            SW_START => self.saved.watch.start(now),
            SW_PAUSE => self.saved.watch.pause(now),
            SW_LAP => self.saved.watch.lap(now),
            SW_RESET => self.saved.watch.reset(),
            NEW if self.saved.alarms.len() < MAX => {
                self.editor = Some(Editor {
                    index: None,
                    alarm: Alarm {
                        h: 7,
                        m: 0,
                        days: 0,
                        name: String::new(),
                        on: true,
                        sound: SOUNDS[DEFAULT_SOUND].0.into(),
                    },
                    focus: Part::Hours,
                    typed: String::new(),
                });
            }
            c if (EDIT..EDIT + MAX as u16).contains(&c) => {
                let i = usize::from(c - EDIT);
                if let Some(alarm) = self.saved.alarms.get(i) {
                    self.editor = Some(Editor {
                        index: Some(i),
                        alarm: alarm.clone(),
                        focus: Part::Hours,
                        typed: String::new(),
                    });
                }
            }
            c if (FLIP..FLIP + MAX as u16).contains(&c) => {
                if let Some(alarm) = self.saved.alarms.get_mut(usize::from(c - FLIP)) {
                    alarm.on = !alarm.on;
                    // Turned on now: it counts from now, not from when it was turned off.
                    self.checked = self.checked.max(now);
                    if alarm.on {
                        let alarm = alarm.clone();
                        self.tell_left(&alarm, cx, fx);
                    }
                }
            }
            c if (REMOVE..REMOVE + MAX as u16).contains(&c) => {
                let i = usize::from(c - REMOVE);
                if i < self.saved.alarms.len() {
                    self.saved.alarms.remove(i);
                    self.editor = None;
                }
            }
            CANCEL => self.editor = None,
            SAVE => self.save_editor(cx, fx),
            DELETE => {
                if let Some(i) = self.editor.take().and_then(|e| e.index)
                    && i < self.saved.alarms.len()
                {
                    self.saved.alarms.remove(i);
                }
            }
            SOUND => {
                if let Some(e) = &mut self.editor {
                    let next = (sound_index(&e.alarm.sound) + 1) % SOUNDS.len();
                    e.alarm.sound = SOUNDS[next].0.into();
                    fx.push(Effect::Preview(SOUNDS[next].1));
                }
            }
            SNOOZE => {
                if let Some(r) = self.ringing.take() {
                    let minutes = cx.values.number("snooze");
                    let at = now + minutes * MINUTE_MS;
                    fx.push(Effect::Notify(Self::snooze_notice(
                        &r,
                        at,
                        cx.utc_offset_ms,
                    )));
                    self.saved.snooze = Some(Ringing { at, ..r });
                }
            }
            SNOOZE_OFF if self.saved.snooze.take().is_some() => {
                fx.push(Effect::Withdraw { tag: SNOOZE_TAG });
            }
            ALARM_OFF if self.ringing.take().is_some() => {
                fx.push(Effect::Withdraw { tag: ALARM_TAG });
            }
            ADD_CITY => fx.push(Effect::OpenSettings),
            FOCUS_HERE => self.saved.focus = None,
            c if (FOCUS..FOCUS + CITIES_MAX as u16).contains(&c) => {
                if let Some(city) = self.cities.get(usize::from(c - FOCUS)) {
                    self.saved.focus = Some(city.key.clone());
                }
            }
            _ => self.press_editor(code),
        }
    }

    fn press_editor(&mut self, code: u16) {
        let Some(e) = &mut self.editor else {
            return;
        };
        match code {
            H_UP | H_DOWN | M_UP | M_DOWN => {
                let (part, k) = match code {
                    H_UP => (Part::Hours, 1),
                    H_DOWN => (Part::Hours, -1),
                    M_UP => (Part::Minutes, 1),
                    _ => (Part::Minutes, -1),
                };
                e.focus = part;
                e.typed.clear();
                bump(&mut e.alarm, part, k);
            }
            H_CHOOSE | M_CHOOSE => {
                e.focus = if code == H_CHOOSE {
                    Part::Hours
                } else {
                    Part::Minutes
                };
                e.typed.clear();
            }
            c if (DAY..DAY + 7).contains(&c) => e.alarm.days ^= 1 << (c - DAY),
            _ => {}
        }
    }

    fn snooze_notice(r: &Ringing, at: u64, offset_ms: i64) -> Notice {
        let mut text: String = tr!("app.clock.rings_at", time = clock_at(at, offset_ms)).into();
        if !r.name.is_empty() {
            text = format!("{text} · {}", r.name);
        }
        Notice {
            tag: SNOOZE_TAG,
            text,
            keys: vec![notice_key(tr!("app.clock.off"), SNOOZE_OFF, Tone::Plain)],
            // The answer to a press: it shows in Do Not Disturb too.
            urgent: true,
            ..Notice::new(Symbol::AlarmClock, Tint::Due, tr!("app.clock.snoozed"))
        }
    }

    fn save_editor(&mut self, cx: &Context, fx: &mut Vec<Effect>) {
        let Some(e) = self.editor.take() else {
            return;
        };
        let alarm = Alarm {
            on: true,
            ..e.alarm
        };
        self.tell_left(&alarm, cx, fx);
        match e.index {
            Some(i) if i < self.saved.alarms.len() => self.saved.alarms[i] = alarm,
            _ if self.saved.alarms.len() < MAX => self.saved.alarms.push(alarm),
            _ => {}
        }
        self.saved.alarms.sort_by_key(|a| (a.h, a.m));
        self.checked = self.checked.max(cx.unix_ms);
    }

    fn tell_left(&mut self, alarm: &Alarm, cx: &Context, fx: &mut Vec<Effect>) {
        let now = cx.unix_ms;
        let at = alarm.next_ring(now, cx.utc_offset_ms);
        self.toast = Some(left_text(at.saturating_sub(now)));
        fx.push(Effect::After {
            timer: TOAST,
            ms: TOAST_MS,
        });
    }

    fn key(&mut self, key: Key, cx: &Context, fx: &mut Vec<Effect>) {
        let now = cx.unix_ms;
        if let Some(e) = &mut self.editor {
            match key {
                Key::Char(d) if d.is_ascii_digit() => type_into(e, d),
                Key::Up | Key::Down => {
                    let k = if key == Key::Up { 1 } else { -1 };
                    e.typed.clear();
                    bump(&mut e.alarm, e.focus, k);
                }
                Key::Enter => self.save_editor(cx, fx),
                _ => {}
            }
            return;
        }
        match self.saved.tab {
            Section::Timer => self.timer_key(key, now, fx),
            Section::Stopwatch => match key {
                Key::Char(' ') if self.saved.watch.running() => self.saved.watch.pause(now),
                Key::Char(' ') => self.saved.watch.start(now),
                Key::Enter => self.saved.watch.lap(now),
                _ => {}
            },
            Section::Alarm | Section::World => {}
        }
    }

    fn timer_key(&mut self, key: Key, now: u64, fx: &mut Vec<Effect>) {
        let timer = &mut self.saved.timer;
        let part = self.timer_focus;
        match (key, timer.run) {
            (Key::Char(d), Run::Idle) if d.is_ascii_digit() => {
                self.timer_typed.push(d);
                let value: u64 = self.timer_typed.parse().unwrap_or(0);
                // Too much is the most the part takes: 99 hours are 23.
                timer.set_part(part, value);
                if self.timer_typed.len() >= 2 {
                    self.timer_typed.clear();
                    self.timer_focus = match part {
                        Part::Hours => Part::Minutes,
                        _ => Part::Seconds,
                    };
                }
            }
            (Key::Backspace | Key::Delete, Run::Idle) => {
                self.timer_typed.clear();
                timer.set_part(part, 0);
            }
            (Key::Up, Run::Idle) => timer.bump(part, true),
            (Key::Down, Run::Idle) => timer.bump(part, false),
            (Key::Char(' ') | Key::Enter, Run::Idle) => timer.start(now),
            (Key::Char(' ') | Key::Enter, Run::Running { .. }) => timer.pause(now),
            (Key::Char(' ') | Key::Enter, Run::Paused { .. }) => timer.resume(now),
            (Key::Char(' ') | Key::Enter, Run::Ringing { .. }) => {
                fx.push(Effect::Withdraw { tag: TIMER_TAG });
                timer.reset();
            }
            _ => {}
        }
    }
}
fn bump(alarm: &mut Alarm, part: Part, k: i8) {
    match part {
        Part::Hours => alarm.h = (i16::from(alarm.h) + i16::from(k)).rem_euclid(24) as u8,
        _ => alarm.m = (i16::from(alarm.m) + i16::from(k)).rem_euclid(60) as u8,
    }
}

/// Two digits fill the part, or one that can't start a longer number (a 7 for hours); then the
/// minutes are next.
fn type_into(e: &mut Editor, d: char) {
    e.typed.push(d);
    let value: u16 = e.typed.parse().unwrap_or(0);
    let max = if e.focus == Part::Hours { 23 } else { 59 };
    let value = value.min(max) as u8;
    match e.focus {
        Part::Hours => e.alarm.h = value,
        _ => e.alarm.m = value,
    }
    if e.typed.len() >= 2 || u16::from(value) * 10 > max {
        e.typed.clear();
        e.focus = Part::Minutes;
    }
}

impl Applet for Clock {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "clock",
            title: tr!("app.clock.title").into(),
            short: String::new(),
            icon: Icon::Clock,
            kind: Kind::App,
            regions: Regions::Everywhere,
            keyboard: true,
            lifetime: Lifetime::Island,
            close_away_ms: Some(CLOSE_AWAY_MS),
            fields: vec![
                Field {
                    key: "snooze",
                    label: tr!("app.clock.snooze_for").into(),
                    sub: tr!("app.clock.keep_awake").into(),
                    group: Some(tr!("app.clock.alarm_group").into()),
                    kind: FieldKind::Number {
                        min: 1,
                        max: 20,
                        default: 10,
                        unit: tr!("app.clock.unit_min").into(),
                    },
                },
                Field {
                    key: "fullscreen",
                    label: tr!("app.clock.fullscreen").into(),
                    sub: String::new(),
                    group: None,
                    kind: FieldKind::Toggle { default: true },
                },
                Field {
                    key: "cities",
                    label: tr!("app.clock.cities").into(),
                    sub: tr!("app.clock.cities_sub").into(),
                    group: Some(tr!("app.clock.world_group").into()),
                    kind: FieldKind::Lookups {
                        max: CITIES_MAX as u8,
                    },
                },
            ],
        }
    }

    fn page(&self, cx: &Context) -> Page {
        self.view(cx)
    }

    fn update(&mut self, event: Event, cx: &Context) -> Vec<Effect> {
        let before = self.saved.clone();
        let mut fx = Vec::new();
        match event {
            Event::Started => {
                self.checked = cx.unix_ms;
                self.refresh_cities(cx);
                self.check(cx, &mut fx);
            }
            Event::Opened => {
                self.open = true;
                // Where something goes on, else where the user left it.
                if self.saved.timer.busy() {
                    self.saved.tab = Section::Timer;
                } else if self.saved.watch.running() {
                    self.saved.tab = Section::Stopwatch;
                }
                self.refresh_cities(cx);
            }
            Event::Closed => {
                self.open = false;
                self.editor = None;
                self.toast = None;
            }
            Event::Press(Action(code)) => self.press(code, cx, &mut fx),
            Event::Key(key) => self.key(key, cx, &mut fx),
            Event::Edited { action, text } if action == Action(NAME) => {
                if let Some(e) = &mut self.editor {
                    e.alarm.name = text;
                }
            }
            Event::Timer(PLAN) | Event::Clock => {
                self.refresh_cities(cx);
                self.check(cx, &mut fx);
            }
            Event::Timer(MINUTE) | Event::Values => self.refresh_cities(cx),
            Event::Timer(TOAST) => self.toast = None,
            Event::Timer(_)
            | Event::Edited { .. }
            | Event::Fetched { .. }
            | Event::Hotkey(_)
            | Event::Replay(_) => {}
        }
        self.plan(cx, &mut fx);
        self.arm_minute(cx, &mut fx);
        if self.saved != before {
            fx.push(Effect::Save);
        }
        fx
    }

    fn live(&self, cx: &Context) -> Option<Live> {
        Some(Live {
            badge: None,
            dim: false,
            ribbons: self.ribbons(cx),
        })
    }

    fn state(&self) -> Option<serde_json::Value> {
        serde_json::to_value(&self.saved).ok()
    }

    fn restore(&mut self, state: &serde_json::Value) {
        if let Ok(saved) = serde_json::from_value::<Saved>(state.clone()) {
            self.saved = saved;
        }
        self.saved.alarms.truncate(MAX);
    }

    fn lookup(&self, key: &str, query: &str) -> Vec<Choice> {
        if key != "cities" {
            return Vec::new();
        }
        let mut found: Vec<Choice> = self
            .zones
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|z| zones::matches(&z.display, query))
            .map(|z| zone_choice(&z))
            .collect();
        found.truncate(60);
        found
    }

    fn describe(&self, key: &str, value: &str) -> Option<Choice> {
        if key != "cities" {
            return None;
        }
        let zones = self.zones.list().ok()?;
        zones.iter().find(|z| z.key == value).map(zone_choice)
    }
}

/// The name as the item, the zone's standard offset under it ("(UTC+09:00)" without brackets).
fn zone_choice(z: &zones::Zone) -> Choice {
    let detail = z
        .display
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'))
        .map_or(String::new(), |(utc, _)| utc.to_string());
    Choice {
        value: z.key.clone(),
        label: zones::name(&z.display).to_string(),
        detail,
    }
}

#[cfg(test)]
mod tests;
