//! The Instant replay app: switches the island's replay on and off, picks its length, saves a
//! clip from the page or by its global key. The replay itself (the capture, the ring, the
//! clip) is the island's (`island/replay.rs`); the app says what it wants by
//! [`Effect::Replay`] and hears how it goes by [`Event::Replay`].
//!
//! On or off and the length survive a restart: a replay switched on starts with the island. A
//! save names the clip's folder and whether it is split by program; the island finds the program.

use super::{
    Applet, Context, Effect, Event, Icon, Kind, Lifetime, Live, Manifest, Notice,
    prefs::{Field, FieldKind},
    ui::{Action, Align, Node, Page, State as Ready, Style, Symbol, Tint},
};
use crate::{
    capture::Place,
    lang::tr,
    region::Regions,
    replay::{LENGTHS, Order, State, Status, Target, Terms, Wait, megabytes},
};
use serde::{Deserialize, Serialize};

const TOGGLE: Action = Action(1);
const SAVE: Action = Action(2);
/// The slider's steps are this and the next ones, one per length.
const STEP: u16 = 10;

const KEY: &str = "key";
const FULLSCREEN: &str = "fullscreen_only";
const SAVER: &str = "saver_pauses";
const FOLDER: &str = "folder";
const BY_APP: &str = "by_app";

/// Two minutes.
const DEFAULT_STEP: usize = 2;
/// The page closes this long after the cursor leaves the island, as the control center does.
const CLOSE_AWAY_MS: u32 = 300;
const BADGE: &str = "badge";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    on: bool,
    /// Seconds; one that isn't a step any more becomes the nearest step.
    length: u32,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            on: false,
            length: LENGTHS[DEFAULT_STEP],
        }
    }
}

#[derive(Default)]
pub struct Replay {
    saved: Saved,
    status: Status,
}

fn step_of(length: u32) -> usize {
    LENGTHS
        .iter()
        .enumerate()
        .min_by_key(|(_, l)| l.abs_diff(length))
        .map_or(DEFAULT_STEP, |(i, _)| i)
}

fn length_text(seconds: u32) -> String {
    if seconds < 60 {
        tr!("app.replay.seconds", n = seconds).into()
    } else {
        tr!("app.replay.minutes", n = seconds / 60).into()
    }
}

fn held_text(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Replay {
    fn length(&self) -> u32 {
        LENGTHS[step_of(self.saved.length)]
    }

    fn terms(&self, cx: &Context) -> Terms {
        Terms {
            length: self.length(),
            fullscreen_only: cx.values.toggle(FULLSCREEN),
            saver_pauses: cx.values.toggle(SAVER),
        }
    }

    fn target(cx: &Context) -> Target {
        Target {
            dir: cx.values.folder(FOLDER).to_string(),
            by_app: cx.values.toggle(BY_APP),
        }
    }

    fn run(&self, cx: &Context) -> Effect {
        Effect::Replay(if self.saved.on {
            Order::Run(self.terms(cx))
        } else {
            Order::Stop
        })
    }

    /// The state's line and the line under it.
    fn lines(&self) -> (String, String) {
        let length = self.length();
        let held = self.status.held_ms.min(u64::from(length) * 1000);
        match (self.saved.on, self.status.state) {
            (false, _) | (true, State::Off) => (
                tr!("app.replay.off").into(),
                tr!("app.replay.off_sub").into(),
            ),
            (true, State::Failed) => (
                tr!("app.replay.failed").into(),
                tr!("app.replay.failed_sub").into(),
            ),
            (true, State::Waiting(wait)) => (
                tr!("app.replay.waiting").into(),
                match wait {
                    Wait::Saver => tr!("app.replay.wait_saver"),
                    Wait::Fullscreen => tr!("app.replay.wait_fullscreen"),
                    Wait::Recording => tr!("app.replay.wait_recording"),
                }
                .into(),
            ),
            (true, State::Running) if held >= u64::from(length) * 1000 => (
                tr!("app.replay.on").into(),
                tr!("app.replay.full", length = length_text(length)).into(),
            ),
            (true, State::Running) => (
                tr!("app.replay.on").into(),
                tr!(
                    "app.replay.held",
                    held = held_text(held),
                    length = held_text(u64::from(length) * 1000)
                )
                .into(),
            ),
        }
    }

    fn view(&self) -> Page {
        let length = self.length();
        let (state, detail) = self.lines();
        let running = self.saved.on && self.status.state == State::Running;
        let fill = if self.saved.on {
            (self.status.held_ms as f32 / (length as f32 * 1000.0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cost = match self.status.per_minute_mb {
            0 => length_text(length),
            per_minute => tr!(
                "app.replay.length_cost",
                length = length_text(length),
                mb = megabytes(length, per_minute)
            )
            .into(),
        };
        let can_save = self.saved.on && self.status.state != State::Failed;
        Page::new(Node::Column(vec![
            Node::Row(vec![
                Node::Toggle {
                    title: state,
                    text: detail,
                    symbol: Symbol::Replay,
                    on: self.saved.on,
                    busy: running,
                    fill,
                    action: TOGGLE,
                },
                Node::Round {
                    symbol: Symbol::Save,
                    action: SAVE,
                    state: if can_save { Ready::Ready } else { Ready::Off },
                },
            ]),
            Node::Row(vec![
                Node::text(tr!("app.replay.length"), Style::Caption, Align::Start),
                Node::text(cost, Style::Body, Align::End),
            ]),
            Node::Steps {
                steps: (0..LENGTHS.len() as u16).map(|i| Action(STEP + i)).collect(),
                chosen: step_of(length),
            },
        ]))
    }
}

impl Applet for Replay {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "replay",
            title: tr!("app.replay.title").into(),
            short: tr!("app.replay.short").into(),
            icon: Icon::Replay,
            kind: Kind::App,
            regions: Regions::Everywhere,
            keyboard: false,
            lifetime: Lifetime::Island,
            close_away_ms: Some(CLOSE_AWAY_MS),
            fields: vec![
                Field {
                    key: KEY,
                    label: tr!("app.replay.key").into(),
                    sub: tr!("app.replay.key_sub").into(),
                    group: Some(String::new()),
                    kind: FieldKind::Hotkey,
                },
                Field {
                    key: BADGE,
                    label: tr!("app.replay.badge").into(),
                    sub: tr!("app.replay.badge_sub").into(),
                    group: None,
                    kind: FieldKind::Toggle { default: true },
                },
                Field {
                    key: FOLDER,
                    label: tr!("app.replay.folder").into(),
                    sub: String::new(),
                    group: Some(String::new()),
                    kind: FieldKind::Folder {
                        place: Place::Replays,
                    },
                },
                Field {
                    key: BY_APP,
                    label: tr!("app.replay.by_app").into(),
                    sub: tr!("app.replay.by_app_sub").into(),
                    group: None,
                    kind: FieldKind::Toggle { default: true },
                },
                Field {
                    key: FULLSCREEN,
                    label: tr!("app.replay.fullscreen_only").into(),
                    sub: String::new(),
                    group: Some(tr!("app.replay.when_group").into()),
                    kind: FieldKind::Toggle { default: false },
                },
                Field {
                    key: SAVER,
                    label: tr!("app.replay.saver_pauses").into(),
                    sub: tr!("app.replay.keeps_buffer").into(),
                    group: None,
                    kind: FieldKind::Toggle { default: false },
                },
            ],
        }
    }

    fn page(&self, _cx: &Context) -> Page {
        self.view()
    }

    fn update(&mut self, event: Event, cx: &Context) -> Vec<Effect> {
        match event {
            Event::Started if self.saved.on => vec![self.run(cx)],
            Event::Values if self.saved.on => vec![self.run(cx)],
            Event::Press(TOGGLE) => {
                self.saved.on = !self.saved.on;
                if !self.saved.on {
                    self.status = Status::default();
                }
                vec![Effect::Save, self.run(cx)]
            }
            Event::Press(SAVE) | Event::Hotkey(KEY) if self.saved.on => {
                vec![Effect::Replay(Order::Save(Self::target(cx)))]
            }
            Event::Hotkey(KEY) => {
                let mut notice = Notice::new(Symbol::Replay, Tint::Caution, tr!("app.replay.is_off"));
                notice.text = tr!("app.replay.is_off_sub").into();
                vec![Effect::Notify(notice)]
            }
            Event::Press(Action(n)) if (STEP..STEP + LENGTHS.len() as u16).contains(&n) => {
                let length = LENGTHS[usize::from(n - STEP)];
                if length == self.length() {
                    return Vec::new();
                }
                self.saved.length = length;
                let mut fx = vec![Effect::Save];
                if self.saved.on {
                    fx.push(self.run(cx));
                }
                fx
            }
            Event::Replay(status) => {
                self.status = status;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn live(&self, cx: &Context) -> Option<Live> {
        let shown =
            self.saved.on && self.status.state != State::Failed && cx.values.toggle(BADGE);
        Some(Live {
            badge: shown.then_some(Icon::Replay),
            dim: !matches!(self.status.state, State::Running),
            ribbons: Vec::new(),
        })
    }

    fn state(&self) -> Option<serde_json::Value> {
        serde_json::to_value(&self.saved).ok()
    }

    fn restore(&mut self, state: &serde_json::Value) {
        if let Ok(saved) = serde_json::from_value(state.clone()) {
            self.saved = saved;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::prefs::Values;
    use crate::lang::{self, Lang};

    fn values(app: &Replay) -> Values {
        Values::resolve(&app.manifest().fields, None)
    }

    fn running(held_ms: u64) -> Status {
        Status {
            state: State::Running,
            held_ms,
            per_minute_mb: 9,
        }
    }

    #[test]
    fn the_switch_turns_the_replay_on_with_its_terms_and_off() {
        let mut app = Replay::default();
        let v = values(&app);
        let cx = Context::bare(&v);
        assert!(app.update(Event::Started, &cx).is_empty(), "off at first");
        let on = app.update(Event::Press(TOGGLE), &cx);
        assert_eq!(
            on,
            vec![
                Effect::Save,
                Effect::Replay(Order::Run(Terms {
                    length: 120,
                    fullscreen_only: false,
                    saver_pauses: false,
                }))
            ]
        );
        let off = app.update(Event::Press(TOGGLE), &cx);
        assert_eq!(off, vec![Effect::Save, Effect::Replay(Order::Stop)]);
    }

    #[test]
    fn on_survives_a_restart_and_starts_with_the_island() {
        let mut app = Replay::default();
        let v = values(&app);
        let cx = Context::bare(&v);
        app.update(Event::Press(TOGGLE), &cx);
        app.update(Event::Press(Action(STEP + 4)), &cx);
        let state = app.state().expect("kept");
        let mut again = Replay::default();
        again.restore(&state);
        let started = again.update(Event::Started, &cx);
        assert!(matches!(
            started[..],
            [Effect::Replay(Order::Run(Terms { length: 300, .. }))]
        ));
    }

    #[test]
    fn a_step_changes_the_length_and_a_stored_odd_length_snaps_to_a_step() {
        let mut app = Replay::default();
        let v = values(&app);
        let cx = Context::bare(&v);
        assert_eq!(app.update(Event::Press(Action(STEP + 2)), &cx), vec![]);
        assert_eq!(
            app.update(Event::Press(Action(STEP)), &cx),
            vec![Effect::Save],
            "off: only kept"
        );
        assert_eq!(app.length(), 30);
        app.restore(&serde_json::json!({ "on": true, "length": 170 }));
        assert_eq!(app.length(), 180);
        app.restore(&serde_json::json!("garbage"));
        assert_eq!(app.length(), 180, "a value it doesn't read changes nothing");
    }

    #[test]
    fn the_key_and_the_round_button_save_while_on() {
        let mut app = Replay::default();
        let v = values(&app);
        let cx = Context::bare(&v);
        assert!(app.update(Event::Press(SAVE), &cx).is_empty(), "off: the key is grey");
        assert!(matches!(
            app.update(Event::Hotkey(KEY), &cx)[..],
            [Effect::Notify(_)]
        ));
        app.update(Event::Press(TOGGLE), &cx);
        let save = vec![Effect::Replay(Order::Save(Target {
            dir: String::new(),
            by_app: true,
        }))];
        assert_eq!(app.update(Event::Hotkey(KEY), &cx), save);
        assert_eq!(app.update(Event::Press(SAVE), &cx), save);
        assert!(app.update(Event::Hotkey("other"), &cx).is_empty());
    }

    #[test]
    fn the_page_says_how_full_the_buffer_is() {
        lang::with(Lang::Ru, || {
            let mut app = Replay::default();
            let v = values(&app);
            let cx = Context::bare(&v);
            assert_eq!(app.lines().0, "Выключен");
            app.update(Event::Press(TOGGLE), &cx);
            app.update(Event::Replay(running(84_000)), &cx);
            assert_eq!(app.lines().1, "В буфере 1:24 из 2:00");
            app.update(Event::Replay(running(130_000)), &cx);
            assert_eq!(app.lines().1, "Хранит последние 2 мин");
            app.update(
                Event::Replay(Status {
                    state: State::Waiting(Wait::Saver),
                    ..running(0)
                }),
                &cx,
            );
            assert_eq!(app.lines().1, "Режим экономии энергии");
            let page = app.view();
            assert!(format!("{page:?}").contains("18 МБ"), "the cost of 2 min");
        });
    }

    #[test]
    fn the_badge_shows_while_on_and_pales_while_waiting() {
        let mut app = Replay::default();
        let v = values(&app);
        let cx = Context::bare(&v);
        assert_eq!(app.live(&cx).and_then(|l| l.badge), None);
        app.update(Event::Press(TOGGLE), &cx);
        app.update(Event::Replay(running(1_000)), &cx);
        let live = app.live(&cx).expect("live");
        assert_eq!((live.badge, live.dim), (Some(Icon::Replay), false));
        app.update(
            Event::Replay(Status {
                state: State::Waiting(Wait::Recording),
                ..running(0)
            }),
            &cx,
        );
        assert!(app.live(&cx).expect("live").dim);
    }
}
