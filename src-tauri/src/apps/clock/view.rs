//! What the clock shows: its page (the tab in front with the tabs under it, or the alarm
//! editor) and its two pages of the ribbon, with the keys the page and the ribbon share.

use super::*;

const TIMER_PAGE: u16 = 1;
const STOPWATCH_PAGE: u16 = 2;

impl Clock {
    pub(super) fn view(&self, cx: &Context) -> Page {
        if let Some(e) = &self.editor {
            return self.editor_page(e);
        }
        let mut body = match self.saved.tab {
            Section::Timer => self.timer_page(cx),
            Section::Stopwatch => self.stopwatch_page(),
            Section::Alarm => self.alarm_page(cx),
            Section::World => self.world_page(cx),
        };
        body.push(self.tabs());
        let mut page = Page::new(Node::Column(body));
        page.corner = match self.saved.tab {
            Section::Alarm if self.saved.alarms.len() < MAX => Some((Symbol::Plus, Action(NEW))),
            Section::World if cx.values.lookups("cities").len() < CITIES_MAX => {
                Some((Symbol::Plus, Action(ADD_CITY)))
            }
            _ => None,
        };
        if self.saved.tab == Section::Alarm {
            page.toast = self.toast.clone();
        }
        page
    }

    /// Both pages always: an idle one is `Reach::Ended`, out of the ribbon but still there to be
    /// started again from the page the cursor is on.
    pub(super) fn ribbons(&self, cx: &Context) -> Vec<Ribbon> {
        let t = &self.saved.timer;
        let (text, value): (String, Running) = match t.run {
            Run::Running { end } => (
                tr!("app.clock.ends_at", time = clock_at(end, cx.utc_offset_ms)).into(),
                Running {
                    count: Count::Down,
                    mark_ms: end,
                    held_ms: None,
                    precision: Precision::Seconds,
                },
            ),
            Run::Paused { left } => (
                tr!("app.clock.paused").into(),
                held(left, Count::Down, Precision::Seconds),
            ),
            Run::Ringing { .. } => (
                tr!("app.clock.time_up").into(),
                held(0, Count::Down, Precision::Seconds),
            ),
            Run::Idle => (String::new(), held(t.set, Count::Down, Precision::Seconds)),
        };
        let timer = Ribbon {
            tag: TIMER_PAGE,
            symbol: Symbol::Timer,
            tint: Tint::Due,
            title: tr!("app.clock.tab_timer").into(),
            text,
            value: Reading::Clock(value),
            action: Some(Action(SHOW_TIMER)),
            keys: timer_keys(t.run),
            reach: if t.busy() { Reach::Rest } else { Reach::Ended },
        };
        let w = &self.saved.watch;
        let value = match w.started {
            Some(started) => Running {
                count: Count::Up,
                mark_ms: started.saturating_sub(w.acc),
                held_ms: None,
                precision: Precision::Hundredths,
            },
            None => held(w.acc, Count::Up, Precision::Hundredths),
        };
        let text: String = if w.running() && !w.laps.is_empty() {
            tr!("app.clock.lap_n", n = w.laps.len() + 1).into()
        } else if !w.running() && !w.idle() {
            tr!("app.clock.paused").into()
        } else {
            String::new()
        };
        let stopwatch = Ribbon {
            tag: STOPWATCH_PAGE,
            symbol: Symbol::Stopwatch,
            tint: Tint::Clear,
            title: tr!("app.clock.tab_stopwatch").into(),
            text,
            value: Reading::Clock(value),
            action: Some(Action(SHOW_STOPWATCH)),
            keys: stopwatch_keys(w)
                .into_iter()
                .filter(|(_, state)| *state != State::Off)
                .map(|(k, _)| k)
                .collect(),
            reach: if w.running() {
                Reach::Rest
            } else if w.idle() {
                Reach::Ended
            } else {
                Reach::Swipe
            },
        };
        vec![timer, stopwatch]
    }

    fn tabs(&self) -> Node {
        let tab = |symbol, label: &str, action, section, busy| Tab {
            symbol,
            label: label.into(),
            action: Action(action),
            chosen: self.saved.tab == section,
            busy,
        };
        Node::Tabs(vec![
            tab(
                Symbol::Timer,
                &tr!("app.clock.tab_timer"),
                TAB_TIMER,
                Section::Timer,
                self.saved.timer.busy(),
            ),
            tab(
                Symbol::Stopwatch,
                &tr!("app.clock.tab_stopwatch"),
                TAB_STOPWATCH,
                Section::Stopwatch,
                self.saved.watch.running(),
            ),
            tab(
                Symbol::AlarmClock,
                &tr!("app.clock.tab_alarm"),
                TAB_ALARM,
                Section::Alarm,
                false,
            ),
            tab(
                Symbol::Globe,
                &tr!("app.clock.tab_world"),
                TAB_WORLD,
                Section::World,
                false,
            ),
        ])
    }

    fn timer_page(&self, cx: &Context) -> Vec<Node> {
        let (now, off) = (cx.unix_ms, cx.utc_offset_ms);
        let t = &self.saved.timer;
        let presets = Node::Grid {
            columns: 3,
            stretch: true,
            cells: PRESETS_MIN
                .iter()
                .enumerate()
                .map(|(i, &m)| {
                    let state = if t.busy() {
                        State::Off
                    } else if t.set == m * MINUTE_MS {
                        State::Chosen
                    } else {
                        State::Ready
                    };
                    let label: String = if m.is_multiple_of(60) {
                        tr!("time.hours", h = m / 60).into()
                    } else {
                        tr!("time.minutes", m = m).into()
                    };
                    key(label, PRESET + i as u16, Tone::Plain).with(state)
                })
                .collect(),
        };
        if t.run == Run::Idle {
            let units = [
                tr!("app.clock.unit_h"),
                tr!("app.clock.unit_min"),
                tr!("app.clock.unit_s"),
            ];
            let mut spins = Vec::new();
            for (i, part) in PARTS.into_iter().enumerate() {
                if i > 0 {
                    spins.push(Node::text(":", Style::Display, Align::End));
                }
                let base = T_SPIN + 3 * i as u16;
                spins.push(Node::Spin {
                    text: format!("{:02}", t.part(part)),
                    up: Action(base),
                    down: Action(base + 1),
                    choose: Action(base + 2),
                    chosen: self.timer_focus == part,
                    unit: units[i].to_string(),
                });
            }
            let start = key(tr!("app.clock.start"), START, Tone::Accent);
            return vec![
                Node::Row(spins),
                presets,
                if t.set == 0 {
                    start.with(State::Off)
                } else {
                    start
                },
            ];
        }
        let clock = match t.run {
            Run::Running { end } => Running {
                count: Count::Down,
                mark_ms: end,
                held_ms: None,
                precision: Precision::Seconds,
            },
            _ => held(t.left(now), Count::Down, Precision::Seconds),
        };
        let state: String = match t.run {
            Run::Running { end } => tr!("app.clock.ends_at", time = clock_at(end, off)).into(),
            Run::Ringing { .. } => tr!("app.clock.time_up").into(),
            _ => tr!("app.clock.paused").into(),
        };
        vec![
            Node::Clock {
                clock,
                digits: Digits::Segments,
            },
            Node::text(state, Style::Caption, Align::Center),
            presets,
            Node::Row(
                timer_keys(t.run)
                    .into_iter()
                    .map(|k| key(k.label, k.action.0, k.tone))
                    .collect(),
            ),
        ]
    }

    fn stopwatch_page(&self) -> Vec<Node> {
        let w = &self.saved.watch;
        let clock = match w.started {
            Some(started) => Running {
                count: Count::Up,
                mark_ms: started.saturating_sub(w.acc),
                held_ms: None,
                precision: Precision::Hundredths,
            },
            None => held(w.acc, Count::Up, Precision::Hundredths),
        };
        let mut rows = Vec::new();
        if !w.idle() {
            let lap = match w.current_lap() {
                (Some(mark), _) => Running {
                    count: Count::Up,
                    mark_ms: mark,
                    held_ms: None,
                    precision: Precision::Hundredths,
                },
                (None, length) => held(length, Count::Up, Precision::Hundredths),
            };
            rows.push(Node::Row(vec![
                Node::text(
                    tr!("app.clock.lap_n", n = w.laps.len() + 1),
                    Style::Body,
                    Align::Start,
                ),
                Node::Clock {
                    clock: lap,
                    digits: Digits::Inline,
                },
            ]));
        }
        let marked = w.laps.len() >= 2;
        let best = w.laps.iter().min().copied();
        let worst = w.laps.iter().max().copied();
        rows.extend(w.laps.iter().enumerate().rev().map(|(i, lap)| {
            let style = match Some(*lap) {
                l if marked && l == best => Style::Best,
                l if marked && l == worst => Style::Worst,
                _ => Style::Body,
            };
            Node::Row(vec![
                Node::text(tr!("app.clock.lap_n", n = i + 1), Style::Body, Align::Start),
                Node::text(hundredths(*lap), style, Align::End),
            ])
        }));
        vec![
            Node::Clock {
                clock,
                digits: Digits::Segments,
            },
            Node::List {
                rows,
                empty: tr!("app.clock.no_laps").into(),
            },
            Node::Row(
                stopwatch_keys(w)
                    .into_iter()
                    .map(|(k, state)| key(k.label, k.action.0, k.tone).with(state))
                    .collect(),
            ),
        ]
    }

    fn alarm_page(&self, cx: &Context) -> Vec<Node> {
        let alarms = &self.saved.alarms;
        let rows = alarms
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let mut sub = alarms::repeat_text(a.days);
                if !a.name.is_empty() {
                    sub = format!("{sub} · {}", a.name);
                }
                let row = Node::Row(vec![
                    Node::Column(vec![
                        Node::text(
                            a.time(),
                            if a.on { Style::Large } else { Style::LargeOff },
                            Align::Start,
                        ),
                        Node::text(sub, Style::Caption, Align::Start),
                    ]),
                    Node::Switch {
                        on: a.on,
                        action: Action(FLIP + i as u16),
                    },
                ]);
                Node::swipe(
                    Action(REMOVE + i as u16),
                    Node::tap(Action(EDIT + i as u16), row),
                )
            })
            .collect();
        let state = match &self.saved.snooze {
            Some(s) => tr!(
                "app.clock.snoozed_until",
                time = clock_at(s.at, cx.utc_offset_ms)
            )
            .into(),
            None => alarms::nearest_text(alarms, cx.unix_ms, cx.utc_offset_ms),
        };
        vec![
            Node::Row(vec![
                Node::text(state, Style::Body, Align::Start),
                Node::text(
                    tr!("app.clock.of_max", n = alarms.len()),
                    Style::Caption,
                    Align::End,
                ),
            ]),
            Node::List {
                rows,
                empty: tr!("app.clock.no_alarms").into(),
            },
        ]
    }

    fn world_page(&self, cx: &Context) -> Vec<Node> {
        let now = cx.unix_ms;
        let focus = self.focused();
        let row = |place: &City, action: u16| {
            Node::tap(
                Action(action),
                Node::Row(vec![
                    Node::Dial {
                        utc_offset_ms: Some(place.offset),
                        size: DialSize::Small,
                    },
                    Node::Column(vec![
                        Node::text(place.name.clone(), Style::Body, Align::Start),
                        Node::text(against(place, focus, now), Style::Caption, Align::Start),
                    ]),
                    Node::text(clock_at(now, place.offset), Style::Title, Align::End),
                ]),
            )
        };
        let mut rows = Vec::new();
        if !std::ptr::eq(focus, &self.here) {
            rows.push(row(&self.here, FOCUS_HERE));
        }
        for (i, city) in self.cities.iter().enumerate() {
            if !std::ptr::eq(focus, city) {
                rows.push(row(city, FOCUS + i as u16));
            }
        }
        let mut under = zones::utc_label(focus.offset);
        if !std::ptr::eq(focus, &self.here) {
            under = format!("{under} · {}", against(focus, &self.here, now));
        }
        vec![
            Node::Row(vec![
                Node::Dial {
                    utc_offset_ms: Some(focus.offset),
                    size: DialSize::Large,
                },
                Node::Column(vec![
                    Node::text(clock_at(now, focus.offset), Style::Display, Align::Start),
                    Node::text(focus.name.clone(), Style::Body, Align::Start),
                    Node::text(under, Style::Caption, Align::Start),
                ]),
            ]),
            Node::List {
                rows,
                empty: tr!("app.clock.no_cities").into(),
            },
        ]
    }

    fn editor_page(&self, e: &Editor) -> Page {
        let spin = |part: Part, value: u8, up, down, choose| Node::Spin {
            text: format!("{value:02}"),
            up: Action(up),
            down: Action(down),
            choose: Action(choose),
            chosen: e.focus == part,
            unit: String::new(),
        };
        let days = (0..7u8)
            .map(|d| {
                let chip = key(alarms::day_short(d), DAY + u16::from(d), Tone::Plain);
                if e.alarm.days & (1 << d) != 0 {
                    chip.with(State::Chosen)
                } else {
                    chip
                }
            })
            .collect();
        let ring = SOUNDS[sound_index(&e.alarm.sound)].1;
        Page {
            body: Node::Column(vec![
                Node::Field {
                    text: e.alarm.name.clone(),
                    placeholder: tr!("app.clock.name").into(),
                    action: Action(NAME),
                    max: NAME_MAX,
                },
                Node::Row(vec![
                    spin(Part::Hours, e.alarm.h, H_UP, H_DOWN, H_CHOOSE),
                    Node::text(":", Style::Display, Align::End),
                    spin(Part::Minutes, e.alarm.m, M_UP, M_DOWN, M_CHOOSE),
                ]),
                Node::Grid {
                    columns: 7,
                    stretch: false,
                    cells: days,
                },
                Node::text(
                    alarms::repeat_text(e.alarm.days),
                    Style::Caption,
                    Align::Center,
                ),
                Node::Row(vec![
                    Node::text(tr!("app.clock.sound"), Style::Body, Align::Start),
                    key(sound_name(ring), SOUND, Tone::Plain),
                ]),
                Node::Fill,
                Node::Row(vec![
                    key(tr!("app.clock.cancel"), CANCEL, Tone::Plain),
                    key(tr!("app.clock.save"), SAVE, Tone::Accent),
                ]),
            ]),
            title: Some(if e.index.is_some() {
                tr!("app.clock.edit_alarm").into()
            } else {
                tr!("app.clock.new_alarm").into()
            }),
            corner: e.index.map(|_| (Symbol::Trash, Action(DELETE))),
            back: Some(Action(CANCEL)),
            toast: None,
        }
    }
}

/// The timer's keys for its state, on the page (by name) and on its page of the ribbon (by sign).
fn timer_keys(run: Run) -> Vec<NoticeKey> {
    let k = |key: String, action, tone, symbol| NoticeKey {
        label: key,
        symbol: Some(symbol),
        action: Action(action),
        tone,
    };
    match run {
        Run::Idle => vec![k(
            tr!("app.clock.start").into(),
            START,
            Tone::Accent,
            Symbol::Play,
        )],
        Run::Running { .. } => vec![
            k(
                tr!("app.clock.more").into(),
                MORE,
                Tone::Plain,
                Symbol::Plus,
            ),
            k(
                tr!("app.clock.pause").into(),
                PAUSE,
                Tone::Plain,
                Symbol::Pause,
            ),
            k(
                tr!("app.clock.reset").into(),
                RESET,
                Tone::Plain,
                Symbol::Again,
            ),
        ],
        Run::Paused { .. } => vec![
            k(
                tr!("app.clock.reset").into(),
                RESET,
                Tone::Plain,
                Symbol::Again,
            ),
            k(
                tr!("app.clock.resume").into(),
                RESUME,
                Tone::Accent,
                Symbol::Play,
            ),
        ],
        Run::Ringing { .. } => vec![
            k(
                tr!("app.clock.more").into(),
                MORE,
                Tone::Plain,
                Symbol::Plus,
            ),
            k(
                tr!("app.clock.stop").into(),
                STOP,
                Tone::Stop,
                Symbol::Again,
            ),
        ],
    }
}

/// The stopwatch's two keys for its state, on the page and on its page of the ribbon.
fn stopwatch_keys(w: &Stopwatch) -> [(NoticeKey, State); 2] {
    let k = |key: String, action, tone, symbol| NoticeKey {
        label: key,
        symbol: Some(symbol),
        action: Action(action),
        tone,
    };
    if w.running() {
        return [
            (
                k(
                    tr!("app.clock.lap").into(),
                    SW_LAP,
                    Tone::Plain,
                    Symbol::Flag,
                ),
                State::Ready,
            ),
            (
                k(
                    tr!("app.clock.pause").into(),
                    SW_PAUSE,
                    Tone::Plain,
                    Symbol::Pause,
                ),
                State::Ready,
            ),
        ];
    }
    let (label, reset) = if w.idle() {
        (tr!("app.clock.start"), State::Off)
    } else {
        (tr!("app.clock.resume"), State::Ready)
    };
    [
        (
            k(
                tr!("app.clock.reset").into(),
                SW_RESET,
                Tone::Plain,
                Symbol::Again,
            ),
            reset,
        ),
        (
            k(label.into(), SW_START, Tone::Accent, Symbol::Play),
            State::Ready,
        ),
    ]
}

fn held(ms: u64, count: Count, precision: Precision) -> Running {
    Running {
        count,
        mark_ms: 0,
        held_ms: Some(ms),
        precision,
    }
}

fn hundredths(ms: u64) -> String {
    held(ms, Count::Up, Precision::Hundredths).text(0, Precision::Hundredths)
}

fn key(label: impl Into<String>, action: u16, tone: Tone) -> Node {
    Node::button(label, Action(action), tone)
}

fn against(place: &City, focus: &City, now: u64) -> String {
    let day = |offset: i64| (now as i64 + offset).div_euclid(DAY_MS);
    let day: String = match day(place.offset) - day(focus.offset) {
        0 => tr!("app.clock.city_today").into(),
        d if d > 0 => tr!("app.clock.city_tomorrow").into(),
        _ => tr!("app.clock.city_yesterday").into(),
    };
    let diff = place.offset - focus.offset;
    let diff: String = if diff == 0 {
        tr!("app.clock.same").into()
    } else {
        let sign = if diff > 0 { "+" } else { "−" };
        let minutes = diff.unsigned_abs() / 60_000;
        let amount = if minutes.is_multiple_of(60) {
            format!("{sign}{}", minutes / 60)
        } else {
            format!("{sign}{}:{:02}", minutes / 60, minutes % 60)
        };
        tr!("app.clock.diff", d = amount).into()
    };
    format!("{day}, {diff}")
}

fn sound_name(ring: Ring) -> String {
    match ring {
        Ring::Tritone => tr!("app.clock.ring_tritone"),
        Ring::Melody => tr!("app.clock.ring_melody"),
        Ring::Rise => tr!("app.clock.ring_rise"),
        Ring::Organ => tr!("app.clock.ring_organ"),
        Ring::March | Ring::Timer => tr!("app.clock.ring_march"),
    }
    .into()
}
