//! An app's page as data: a tree of a few kinds of parts that the island lays out and draws in
//! its own look (`island/view/app.rs`). An app says what is there, never where in pixels or in
//! what color: the island's look stays one for every app.

use super::time::Clock;

/// What a press means to the app; the island only hands it back in [`super::Event::Press`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Action(pub u16);

/// The page and its bar: the ‹, a title, a round button at the right end.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub body: Node,
    /// `None` — the app's name.
    pub title: Option<String>,
    pub corner: Option<(Symbol, Action)>,
    /// Set: the ‹ and Esc are this press (an editor's Cancel) instead of leaving the page.
    pub back: Option<Action>,
    /// A short line over the page's bottom; the app takes it away.
    pub toast: Option<String>,
}

impl Page {
    pub fn new(body: Node) -> Self {
        Self {
            body,
            title: None,
            corner: None,
            back: None,
            toast: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Column(Vec<Node>),
    Row(Vec<Node>),
    /// Equal cells, filled row by row.
    Grid {
        columns: u8,
        cells: Vec<Node>,
        /// The rows share the height a tall page leaves, as a list does: the keys grow into it.
        stretch: bool,
    },
    Text {
        text: String,
        style: Style,
        align: Align,
    },
    Button {
        face: Face,
        action: Action,
        tone: Tone,
        state: State,
    },
    /// The child takes presses as a whole, e.g. a result copied by a click.
    Tap {
        action: Action,
        child: Box<Node>,
    },
    /// A row of a list that a drag to either side takes away: dragged far enough, it comes as a
    /// press of `action`.
    Swipe {
        action: Action,
        child: Box<Node>,
    },
    /// From 0 to 1.
    Progress(f32),
    /// An empty share of its row, or a gap in a column.
    Spacer,
    /// The height a tall page leaves: what follows it goes to the page's bottom (the tabs).
    Fill,
    Switch {
        on: bool,
        action: Action,
    },
    /// The page's sections, at its bottom.
    Tabs(Vec<Tab>),
    /// Rows that scroll. A page with a list is the island's standard tall page, and the list
    /// takes what its other parts leave.
    List {
        rows: Vec<Node>,
        /// Shown in the list's place while it has no rows.
        empty: String,
    },
    /// A running time the island refreshes itself.
    Clock {
        clock: Clock,
        digits: Digits,
    },
    /// An analog clock: here, or at a place this far from UTC.
    Dial {
        utc_offset_ms: Option<i64>,
        size: DialSize,
    },
    /// One line of text the user types; the island edits it and tells the app
    /// ([`super::Event::Edited`]), Enter comes as a key.
    Field {
        text: String,
        placeholder: String,
        action: Action,
        max: u16,
    },
    /// A value changed by arrows over and under it, the wheel over it, or typed while chosen
    /// (the app reads the keys).
    Spin {
        text: String,
        up: Action,
        down: Action,
        /// Pressing the value itself.
        choose: Action,
        chosen: bool,
        /// Under the arrows; empty — none.
        unit: String,
    },
    /// A large round switch, as the recording panel's start, with a ring round it that fills as
    /// `fill` goes from 0 to 1: how much of something is gathered, and its two lines beside it.
    /// Off it is dark; on and `busy` it is lit; on and waiting it is grey and its ring pale. It
    /// takes the row's width that is left.
    Toggle {
        title: String,
        text: String,
        symbol: Symbol,
        on: bool,
        busy: bool,
        fill: f32,
        action: Action,
    },
    /// A round key with a sign, the recording panel's size.
    Round {
        symbol: Symbol,
        action: Action,
        state: State,
    },
    /// A slider with a dot per step, as wide as its row. A press on a step, or the wheel over
    /// it, comes back as that step's action.
    Steps { steps: Vec<Action>, chosen: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Title,
    Body,
    /// Grey, smaller: a hint, a unit, the expression over a result.
    Caption,
    /// A large number: a result, a time.
    Display,
    /// A time in a row of a list: smaller than a display number.
    Large,
    LargeOff,
    Best,
    Worst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Label(String),
    Symbol(Symbol),
}

/// A sign no font draws well enough: the island draws it as one of its own icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Backspace,
    Siren,
    Warning,
    Check,
    /// A countdown: a circle with a sector.
    Timer,
    Stopwatch,
    AlarmClock,
    Globe,
    Plus,
    Trash,
    Up,
    Down,
    Play,
    Pause,
    /// Back to the start: a reset.
    Again,
    /// A stopwatch's lap.
    Flag,
    /// Back in time: an arrow round a dot (the instant replay).
    Replay,
    /// Into a file: an arrow down onto a line.
    Save,
}

/// The color of news by what it means; the island picks the shades.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Alarm,
    Caution,
    Clear,
    /// Something of the user's own that ran out: a timer, an alarm.
    Due,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// A secondary key: clear, sign, percent.
    Muted,
    /// The one key that completes: equals, start.
    Accent,
    /// Stops something that rings.
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ready,
    /// One of a set that is picked: a preset, a day.
    Chosen,
    /// Seen but not pressed: dimmed, a press does nothing.
    Off,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub symbol: Symbol,
    pub label: String,
    pub action: Action,
    pub chosen: bool,
    /// Something runs there: a dot on the sign.
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digits {
    /// The island's font, as large as a display number.
    Plain,
    /// The look of an electronic clock.
    Segments,
    /// The size of a row's text, at the row's end: a lap that runs.
    Inline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialSize {
    Large,
    /// In a row of a list: no seconds hand, no ticks between the hours.
    Small,
}

impl Node {
    pub fn text(text: impl Into<String>, style: Style, align: Align) -> Self {
        Self::Text {
            text: text.into(),
            style,
            align,
        }
    }

    pub fn button(label: impl Into<String>, action: Action, tone: Tone) -> Self {
        Self::Button {
            face: Face::Label(label.into()),
            action,
            tone,
            state: State::Ready,
        }
    }

    pub fn symbol(symbol: Symbol, action: Action, tone: Tone) -> Self {
        Self::Button {
            face: Face::Symbol(symbol),
            action,
            tone,
            state: State::Ready,
        }
    }

    pub fn with(self, state: State) -> Self {
        match self {
            Self::Button {
                face, action, tone, ..
            } => Self::Button {
                face,
                action,
                tone,
                state,
            },
            other => other,
        }
    }

    pub fn tap(action: Action, child: Node) -> Self {
        Self::Tap {
            action,
            child: Box::new(child),
        }
    }

    pub fn swipe(action: Action, child: Node) -> Self {
        Self::Swipe {
            action,
            child: Box::new(child),
        }
    }

    /// What can be pressed, in the tree's order; a button that is off is not.
    pub fn actions(&self) -> Vec<Action> {
        let mut found = Vec::new();
        self.collect(&mut found);
        found
    }

    fn collect(&self, found: &mut Vec<Action>) {
        match self {
            Self::Column(children)
            | Self::Row(children)
            | Self::Grid {
                cells: children, ..
            }
            | Self::List { rows: children, .. } => children.iter().for_each(|c| c.collect(found)),
            Self::Button {
                state: State::Off, ..
            } => {}
            Self::Button { action, .. }
            | Self::Switch { action, .. }
            | Self::Field { action, .. } => found.push(*action),
            Self::Tap { action, child } | Self::Swipe { action, child } => {
                found.push(*action);
                child.collect(found);
            }
            Self::Tabs(tabs) => found.extend(tabs.iter().map(|t| t.action)),
            Self::Spin {
                up, down, choose, ..
            } => found.extend([*up, *choose, *down]),
            Self::Toggle { action, .. } => found.push(*action),
            Self::Round {
                state: State::Off, ..
            } => {}
            Self::Round { action, .. } => found.push(*action),
            Self::Steps { steps, .. } => found.extend(steps),
            Self::Text { .. }
            | Self::Progress(_)
            | Self::Spacer
            | Self::Fill
            | Self::Clock { .. }
            | Self::Dial { .. } => {}
        }
    }

    /// How many parts share what a tall page leaves (lists and fills); with any, the page takes
    /// the standard tall height.
    pub fn flexible(&self) -> usize {
        match self {
            Self::List { .. } | Self::Fill | Self::Grid { stretch: true, .. } => 1,
            Self::Column(children)
            | Self::Row(children)
            | Self::Grid {
                cells: children, ..
            } => children.iter().map(Node::flexible).sum(),
            Self::Tap { child, .. } | Self::Swipe { child, .. } => child.flexible(),
            _ => 0,
        }
    }

    pub fn has_list(&self) -> bool {
        match self {
            Self::List { .. } => true,
            Self::Column(children)
            | Self::Row(children)
            | Self::Grid {
                cells: children, ..
            } => children.iter().any(Node::has_list),
            Self::Tap { child, .. } | Self::Swipe { child, .. } => child.has_list(),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_found_in_the_tree_s_order() {
        let tree = Node::Column(vec![
            Node::tap(Action(9), Node::text("12", Style::Display, Align::End)),
            Node::Grid {
                columns: 2,
                stretch: false,
                cells: vec![
                    Node::button("1", Action(1), Tone::Plain),
                    Node::button("=", Action(2), Tone::Accent),
                ],
            },
        ]);
        assert_eq!(tree.actions(), [Action(9), Action(1), Action(2)]);
    }

    #[test]
    fn a_button_that_is_off_can_t_be_pressed() {
        let tree = Node::Row(vec![
            Node::button("1", Action(1), Tone::Plain).with(State::Off),
            Node::button("2", Action(2), Tone::Plain).with(State::Chosen),
        ]);
        assert_eq!(tree.actions(), [Action(2)]);
    }

    #[test]
    fn a_list_anywhere_makes_the_page_tall() {
        let list = Node::List {
            rows: Vec::new(),
            empty: String::new(),
        };
        assert!(Node::Column(vec![Node::Spacer, list]).has_list());
        assert!(!Node::Column(vec![Node::Spacer]).has_list());
    }
}
