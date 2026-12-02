//! Apps and connectors (rules): what an app is to the island, with no Windows in it.
//!
//! An app is a type implementing [`Applet`]. It keeps its own state, answers an [`Event`] with
//! [`Effect`]s and describes its page as a [`ui::Node`] tree; the island draws the tree in its own
//! look, so an app never draws and never touches the system. A connector is an app whose
//! [`Kind`] names a [`Service`]: it may reach the network, only the hosts it declares, and only
//! once the user has turned it on in the settings. [`host`] checks every effect against the app's
//! [`Manifest`] before the island carries it out; [`catalog`] is the list of apps and which are on.
//!
//! A new app: a module under `apps/`, an `Applet` implementation with its tests, a line in
//! [`catalog::all`], its texts in every language catalog.

pub mod alarm;
pub mod calculator;
pub mod catalog;
pub mod clock;
pub mod host;
pub mod net;
pub mod prefs;
pub mod replay;
pub mod time;
pub mod ui;

use crate::{fault::Failed, region::Regions};
use net::{Request, Response};
use prefs::{Field, Values};
use time::Clock;
use ui::{Action, Page, Symbol, Tint, Tone};

pub struct Manifest {
    /// The key of the app in `settings.json` and in its saved state: never renamed.
    pub id: &'static str,
    pub title: String,
    /// The island's tile and page bar, where the title doesn't fit; empty — the title.
    pub short: String,
    pub icon: Icon,
    pub kind: Kind,
    /// Elsewhere the app is not made and the settings window doesn't list it; its stored
    /// settings stay for when the country changes back.
    pub regions: Regions,
    /// While its page is open the island takes the keyboard and hands the keys to the app; it
    /// gives the keyboard back when the page closes.
    pub keyboard: bool,
    pub lifetime: Lifetime,
    /// Set: the page closes this long after the cursor leaves the island, unless the user is
    /// typing or in an editor (a page with its own back). `None` — it stays.
    pub close_away_ms: Option<u32>,
    pub fields: Vec<Field>,
}

/// How long what the user did in an app lasts. The island carries it out, the app doesn't
/// clear itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifetime {
    /// One opening: when the page closes, the island makes the app anew.
    Page,
    /// While the island runs, with the page closed too (a running stopwatch). Across a restart
    /// only what [`Applet::state`] keeps.
    Island,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    App,
    Connector(Service),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    /// The provider's own name, as it writes it: not translated.
    pub provider: &'static str,
    /// The service's page for people, linked in the settings.
    pub site: &'static str,
    /// Exact host names, https only. Anything else the connector asks for is refused.
    pub hosts: &'static [&'static str],
    /// What leaves the computer and which requests go, one point each: the terms the user
    /// confirms before the connector is turned on.
    pub sends: Vec<String>,
    /// The closing line of the terms; empty — none.
    pub note: String,
}

/// The settings window draws the same icon by this name (`src/settings/pages/Apps.tsx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Icon {
    Calculator,
    Siren,
    Clock,
    Replay,
}

pub struct Context<'a> {
    /// Island milliseconds: for timers.
    pub now: u64,
    /// The wall clock, for what the user reads as a time or a date.
    pub unix_ms: u64,
    /// Local time minus UTC, now.
    pub utc_offset_ms: i64,
    pub values: &'a Values,
}

impl<'a> Context<'a> {
    /// The settings alone: time zero, UTC.
    pub fn bare(values: &'a Values) -> Self {
        Self {
            now: 0,
            unix_ms: 0,
            utc_offset_ms: 0,
            values,
        }
    }
}

/// One item of a [`prefs::FieldKind::Lookup`] list.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Choice {
    /// What is stored.
    pub value: String,
    pub label: String,
    /// Where it is, under the label; empty — nothing.
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    /// A typed character, after the keyboard layout: `+` is a character, wherever it lies.
    Char(char),
    Enter,
    Backspace,
    Delete,
    /// Ctrl+C.
    Copy,
    Up,
    Down,
}

#[derive(Debug)]
pub enum Event {
    /// The island made the app: at its start, or the user turned the app on. Before any other.
    Started,
    Opened,
    /// The app keeps running: its timers and live activity stay.
    Closed,
    Press(Action),
    /// Only while the page is open. Esc never comes here: it closes the page.
    Key(Key),
    Timer(u16),
    /// The answer to an [`Effect::Fetch`] with the same tag.
    Fetched {
        tag: u16,
        result: Result<Response, Failed>,
    },
    Values,
    /// The computer woke up, or its clock or time zone changed: what was planned on the wall
    /// clock is planned again, what was due meanwhile is missed.
    Clock,
    /// The text of a [`ui::Node::Field`] changed.
    Edited {
        action: Action,
        text: String,
    },
    /// The global key of the app's [`prefs::FieldKind::Hotkey`] field with this key was pressed.
    Hotkey(&'static str),
    /// The island's instant replay changed, or its buffer grew (each second while the page is open).
    Replay(crate::replay::Status),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Text to the clipboard. Nothing is said: the pressed part has already shrunk under the click.
    Copy(String),
    Notify(Notice),
    /// One [`Event::Timer`] after `ms`. The same id again moves the timer.
    After {
        timer: u16,
        ms: u64,
    },
    /// An [`Event::Timer`] every `ms`, as [`host::interval`] allows.
    Every {
        timer: u16,
        ms: u64,
    },
    Stop {
        timer: u16,
    },
    /// Connectors only: a GET to a declared host; the answer comes as [`Event::Fetched`].
    Fetch {
        tag: u16,
        request: Request,
    },
    /// A notice of the app with this tag leaves: its ring stops.
    Withdraw {
        tag: u16,
    },
    /// [`Applet::state`] changed and is written to the disk.
    Save,
    Close,
    /// A few seconds of a ring, as the user picks it. Never over a notice that rings.
    Preview(Ring),
    OpenSettings,
    /// The island's instant replay: its engine is the island's, the app says what it wants.
    Replay(crate::replay::Order),
}

/// How long it stays is the island's call, unless it rings; a newer notice of the app takes its
/// place.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// The app's name for it, for [`Effect::Withdraw`].
    pub tag: u16,
    pub symbol: Symbol,
    pub tint: Tint,
    pub title: String,
    /// Empty — the title alone.
    pub text: String,
    pub sound: Option<Chime>,
    /// Set: it plays over and over, and the notice stays until a key is pressed or the app
    /// withdraws it; the app keeps its own limit.
    pub ring: Option<Ring>,
    /// Under the text; a press comes back as [`Event::Press`] and takes the notice away.
    pub keys: Vec<NoticeKey>,
    /// News the user must not miss: it passes Do Not Disturb and goes before other news.
    pub urgent: bool,
    /// Shown over a fullscreen app whatever the island's fullscreen setting says.
    pub over_fullscreen: bool,
}

impl Notice {
    pub fn new(symbol: Symbol, tint: Tint, title: impl Into<String>) -> Self {
        Self {
            tag: 0,
            symbol,
            tint,
            title: title.into(),
            text: String::new(),
            sound: None,
            ring: None,
            keys: Vec::new(),
            urgent: false,
            over_fullscreen: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoticeKey {
    pub label: String,
    /// Drawn instead of the label where room is short (a ribbon's page); the label stays its name.
    pub symbol: Option<Symbol>,
    pub action: Action,
    pub tone: Tone,
}

/// The island's own sounds for an app's news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chime {
    Alarm,
    /// Softer than the alarm.
    Caution,
    Clear,
}

/// What a ringing notice plays until it is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ring {
    /// Uneven pips with no rhythm to get used to.
    Timer,
    Tritone,
    Melody,
    Rise,
    Organ,
    March,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    /// A grey glyph on the collapsed island, next to Do Not Disturb's moon.
    pub badge: Option<Icon>,
    /// The badge is paler: the activity waits.
    pub dim: bool,
    /// Pages of the activity ribbon. Where each goes is the ribbon's call: a page that comes is
    /// put at the end.
    pub ribbons: Vec<Ribbon>,
}

/// Collapsed: the symbol and the value; under the cursor: all of it. A press opens the app's
/// page, telling the app with `action` which ribbon it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Ribbon {
    /// The app's name for the page, the same in every state: the ribbon knows the page by it.
    pub tag: u16,
    pub symbol: Symbol,
    pub tint: Tint,
    pub title: String,
    pub text: String,
    pub value: Reading,
    pub action: Option<Action>,
    /// Under the cursor, under the card: a press comes as [`Event::Press`] with the page closed.
    pub keys: Vec<NoticeKey>,
    pub reach: Reach,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Something the user started (a running timer): on the collapsed island at rest.
    Rest,
    /// By a swipe only (a paused stopwatch).
    Swipe,
    /// Nothing goes on (a timer reset from its keys): out of the ribbon, but a page the cursor is
    /// on stays until the cursor leaves, showing this state with its keys to start again. A page
    /// the app stops giving leaves at once.
    Ended,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// Short: a duration, a count.
    Text(String),
    /// Refreshed by the island: expanded at the clock's precision, collapsed in seconds, at rest
    /// in minutes.
    Clock(Clock),
}

pub trait Applet {
    fn manifest(&self) -> Manifest;
    fn page(&self, cx: &Context) -> Page;
    fn update(&mut self, event: Event, cx: &Context) -> Vec<Effect>;

    /// Asked again after every update: the island compares and redraws what changed.
    fn live(&self, _cx: &Context) -> Option<Live> {
        None
    }

    /// What survives a restart. `None` — nothing to keep.
    fn state(&self) -> Option<serde_json::Value> {
        None
    }

    /// Called once, before the first event, with what [`Applet::state`] gave last time. A value
    /// the app no longer understands is ignored, never a reason to fail.
    fn restore(&mut self, _state: &serde_json::Value) {}

    /// The items of a lookup field that match what the user typed (empty: the first ones), for
    /// the settings window.
    fn lookup(&self, _key: &str, _query: &str) -> Vec<Choice> {
        Vec::new()
    }

    /// How a stored lookup value reads; `None` — not an item any more.
    fn describe(&self, _key: &str, _value: &str) -> Option<Choice> {
        None
    }
}
