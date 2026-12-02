//! Where the parts of an app's page go, with no drawing in it (under tests): every part has a
//! fixed height (a text line by its style, a key, a bar). A column stacks its parts; a row
//! centers them on one line, gives a switch, a dial and a text at its end their own width and
//! shares the rest equally. A page with a list is the standard tall page, and the list takes the
//! height the other parts leave. The page's shape (`shape`) tells a new view from the same one
//! in another state.

use super::super::{Rect, dial, field, menu, segments};
use crate::apps::ui::{Align, DialSize, Digits, Node, Style};

pub(super) const PAD: f32 = 14.0;
/// The ‹ and the app's title over the page.
pub(super) const BAR: f32 = 24.0;
const BAR_GAP: f32 = 10.0;
pub(super) const GAP: f32 = 8.0;
const KEY: f32 = 44.0;
const STRETCHED_KEY_MIN: f32 = 36.0;
const PROGRESS: f32 = 4.0;
/// The body of a page with a list: one height for every page of such an app, so switching its
/// tabs doesn't move the island.
const TALL_BODY: f32 = 375.0;
const LIST_MIN: f32 = 80.0;
/// Over and under every row of a list, with a hairline between rows.
pub(super) const LIST_PAD: f32 = 9.0;
pub(super) const SWITCH_W: f32 = 44.0;
pub(super) const SWITCH_H: f32 = 26.0;
pub(super) const TABS: f32 = 47.0;
pub(super) const SPIN_ARROW: f32 = 22.0;
pub(super) const SPIN_VALUE: f32 = 62.0;
pub(super) const SPIN_GAP: f32 = 4.0;
pub(super) const SPIN: f32 = 2.0 * SPIN_ARROW + SPIN_VALUE + 2.0 * SPIN_GAP;
/// The recording panel's sizes: its start circle, its round keys, its small segments.
pub(super) const TOGGLE: f32 = 48.0;
pub(super) const ROUND: f32 = 36.0;
pub(super) const STEPS: f32 = 28.0;

fn line(style: Style) -> f32 {
    match style {
        Style::Title => 20.0,
        Style::Body | Style::Caption | Style::Best | Style::Worst => 18.0,
        Style::Display => 52.0,
        Style::Large | Style::LargeOff => 32.0,
    }
}

/// A part with its place in the page body; a container's parts inside it.
#[derive(Debug, PartialEq)]
pub(super) struct Laid<'a> {
    pub(super) node: &'a Node,
    pub(super) rect: Rect,
    pub(super) parts: Vec<Laid<'a>>,
}

impl Laid<'_> {
    fn shift(&mut self, dy: f32) {
        self.rect.y += dy;
        self.parts.iter_mut().for_each(|p| p.shift(dy));
    }
}

/// What the layout asks of the island: a text's width, and the list's height.
struct Room<'m> {
    measure: &'m dyn Fn(&str, Style) -> f32,
    list: f32,
}

fn shares(x: f32, w: f32, n: usize) -> impl Iterator<Item = (f32, f32)> {
    let n = n.max(1);
    let cell = (w - GAP * (n - 1) as f32) / n as f32;
    (0..n).map(move |i| (x + i as f32 * (cell + GAP), cell))
}

/// A part of a row that takes its own width; `None` — it shares what is left.
fn own_width(node: &Node, room: &Room) -> Option<f32> {
    match node {
        Node::Switch { .. } => Some(SWITCH_W),
        Node::Round { .. } => Some(ROUND),
        Node::Dial { size, .. } => Some(dial_size(*size)),
        Node::Text {
            text,
            style,
            align: Align::End,
        } => Some((room.measure)(text, *style).ceil()),
        _ => None,
    }
}

pub(super) fn dial_size(size: DialSize) -> f32 {
    match size {
        DialSize::Large => dial::LARGE,
        DialSize::Small => dial::SMALL,
    }
}

fn height(node: &Node, room: &Room) -> f32 {
    match node {
        Node::Text { style, .. } => line(*style),
        Node::Button { .. } => KEY,
        Node::Progress(_) => PROGRESS,
        Node::Spacer => GAP,
        Node::Fill => room.list,
        Node::Switch { .. } => SWITCH_H,
        Node::Tabs(_) => TABS,
        Node::List { .. } => room.list,
        Node::Clock {
            digits: Digits::Plain,
            ..
        } => line(Style::Display),
        Node::Clock {
            digits: Digits::Segments,
            ..
        } => segments::LINE,
        Node::Clock {
            digits: Digits::Inline,
            ..
        } => line(Style::Body),
        Node::Dial { size, .. } => dial_size(*size),
        Node::Field { .. } => field::HEIGHT,
        Node::Spin { .. } => SPIN,
        Node::Toggle { .. } => TOGGLE,
        Node::Round { .. } => ROUND,
        Node::Steps { .. } => STEPS,
        Node::Column(_)
        | Node::Row(_)
        | Node::Grid { .. }
        | Node::Tap { .. }
        | Node::Swipe { .. } => 0.0,
    }
}

fn lay<'a>(node: &'a Node, x: f32, y: f32, w: f32, room: &Room) -> Laid<'a> {
    let (parts, h) = match node {
        Node::Column(children) => {
            let mut parts = Vec::with_capacity(children.len());
            let mut at = y;
            for child in children {
                let part = lay(child, x, at, w, room);
                at += part.rect.h + GAP;
                parts.push(part);
            }
            let h = (at - y - GAP).max(0.0);
            (parts, h)
        }
        Node::Row(children) => {
            let widths: Vec<Option<f32>> = children.iter().map(|c| own_width(c, room)).collect();
            let fixed: f32 = widths.iter().flatten().sum();
            let flexible = widths.iter().filter(|w| w.is_none()).count();
            let gaps = GAP * children.len().saturating_sub(1) as f32;
            let free = (w - fixed - gaps).max(0.0);
            let mut shared = shares(
                0.0,
                free + GAP * flexible.saturating_sub(1) as f32,
                flexible,
            )
            .map(|(_, cw)| cw);
            let mut at = x;
            let mut parts: Vec<Laid> = Vec::with_capacity(children.len());
            for (child, own) in children.iter().zip(&widths) {
                let cw = own.unwrap_or_else(|| shared.next().unwrap_or(0.0));
                parts.push(lay(child, at, y, cw, room));
                at += cw + GAP;
            }
            let h = parts.iter().map(|p| p.rect.h).fold(0.0, f32::max);
            for part in &mut parts {
                let dy = (h - part.rect.h) / 2.0;
                part.shift(dy);
            }
            (parts, h)
        }
        Node::Grid {
            columns,
            cells,
            stretch,
        } => {
            let columns = usize::from(*columns).max(1);
            let rows = cells.len().div_ceil(columns).max(1);
            // A stretched grid's keys share the height the page leaves, a little lower than a key
            // at the least: the page keeps its one height.
            let key = if *stretch && room.list > 0.0 {
                ((room.list - GAP * (rows - 1) as f32) / rows as f32).max(STRETCHED_KEY_MIN)
            } else {
                KEY
            };
            let mut parts = Vec::with_capacity(cells.len());
            let mut at = y;
            for row in cells.chunks(columns) {
                let mut laid: Vec<Laid> = row
                    .iter()
                    .zip(shares(x, w, columns))
                    .map(|(cell, (cx, cw))| lay(cell, cx, at, cw, room))
                    .collect();
                for part in &mut laid {
                    if matches!(part.node, Node::Button { .. }) {
                        part.rect.h = key;
                    }
                }
                at += laid.iter().map(|p| p.rect.h).fold(0.0, f32::max) + GAP;
                parts.extend(laid);
            }
            // Measured with no room yet, a stretched grid takes none, as a list doesn't.
            let h = if *stretch && room.list <= 0.0 {
                0.0
            } else {
                (at - y - GAP).max(0.0)
            };
            (parts, h)
        }
        Node::Tap { child, .. } | Node::Swipe { child, .. } => {
            let part = lay(child, x, y, w, room);
            let h = part.rect.h;
            (vec![part], h)
        }
        // Rows are laid in the list's own space, from its top: the list scrolls them.
        Node::List { rows, .. } => {
            let mut parts = Vec::with_capacity(rows.len());
            let mut at = 0.0;
            for row in rows {
                let part = lay(row, 0.0, at + LIST_PAD, w, room);
                at += part.rect.h + 2.0 * LIST_PAD;
                parts.push(part);
            }
            (parts, room.list)
        }
        _ => (Vec::new(), height(node, room)),
    };
    Laid {
        node,
        rect: Rect { x, y, w, h },
        parts,
    }
}

const BODY_TOP: f32 = PAD + BAR + BAR_GAP;
const BODY_WIDTH: f32 = menu::WIDTH - 2.0 * PAD;

/// The body laid out, its list given the height the rest leaves.
pub(super) fn lay_page<'a>(node: &'a Node, measure: &'a dyn Fn(&str, Style) -> f32) -> Laid<'a> {
    let flat = Room { measure, list: 0.0 };
    let body = lay(node, PAD, BODY_TOP, BODY_WIDTH, &flat);
    let shares = node.flexible();
    if shares == 0 {
        return body;
    }
    let room = Room {
        measure,
        list: ((TALL_BODY - body.rect.h) / shares as f32)
            .max(LIST_MIN.min(TALL_BODY - body.rect.h)),
    };
    lay(node, PAD, BODY_TOP, BODY_WIDTH, &room)
}

pub(super) fn page_size(laid: &Laid) -> (f32, f32) {
    (menu::WIDTH, BODY_TOP + laid.rect.h + PAD)
}

/// The tree without what changes in place (texts, running times, switches, chosen values, a
/// field's text): the same shape is the same view.
pub(in super::super) fn shape(node: &Node) -> String {
    let all = |children: &[Node]| children.iter().map(shape).collect::<Vec<_>>().join(",");
    match node {
        Node::Column(children) => format!("C[{}]", all(children)),
        Node::Row(children) => format!("R[{}]", all(children)),
        Node::Grid {
            columns,
            cells,
            stretch,
        } => format!("G{columns}{stretch}[{}]", all(cells)),
        // A style that only colors the text (a time that is off) changes in place.
        Node::Text { style, align, .. } => format!("T{}{align:?}", line(*style)),
        Node::Button {
            face,
            action,
            tone,
            state,
        } => format!("B{face:?}{}{tone:?}{state:?}", action.0),
        Node::Tap { action, child } => format!("P{}({})", action.0, shape(child)),
        Node::Swipe { action, child } => format!("Y{}({})", action.0, shape(child)),
        Node::Progress(value) => format!("%{value}"),
        Node::Spacer => "S".into(),
        Node::Fill => "Z".into(),
        Node::Switch { action, .. } => format!("W{}", action.0),
        Node::Tabs(tabs) => {
            let t: Vec<String> = tabs
                .iter()
                .map(|t| format!("{:?}{}{}{}", t.symbol, t.action.0, t.chosen, t.busy))
                .collect();
            format!("N[{}]", t.join(","))
        }
        Node::List { rows, empty } => format!(
            "L{}[{}]",
            if rows.is_empty() { empty.as_str() } else { "" },
            all(rows)
        ),
        Node::Clock { clock, digits } => match digits {
            Digits::Plain => "K".into(),
            Digits::Inline => "KI".into(),
            Digits::Segments => {
                format!("KS{}", segments::pattern(&clock.text(0, clock.precision)))
            }
        },
        Node::Dial {
            utc_offset_ms,
            size,
        } => format!("D{utc_offset_ms:?}{size:?}"),
        Node::Field {
            action,
            placeholder,
            ..
        } => format!("F{}{placeholder}", action.0),
        Node::Spin {
            up,
            down,
            choose,
            unit,
            ..
        } => format!("U{}{}{}{unit}", up.0, down.0, choose.0),
        Node::Toggle { symbol, action, .. } => format!("O{symbol:?}{}", action.0),
        Node::Round { symbol, action, .. } => format!("Q{symbol:?}{}", action.0),
        Node::Steps { steps, .. } => {
            let s: Vec<String> = steps.iter().map(|a| a.0.to_string()).collect();
            format!("V[{}]", s.join(","))
        }
    }
}

/// A part laid in the list's space, moved into the page's: its rect from `x`, `y`.
pub(super) fn shifted<'a>(laid: &Laid<'a>, x: f32, y: f32) -> Laid<'a> {
    Laid {
        node: laid.node,
        rect: Rect {
            x: laid.rect.x + x,
            y: laid.rect.y + y,
            ..laid.rect
        },
        parts: laid.parts.iter().map(|p| shifted(p, x, y)).collect(),
    }
}

pub(super) fn aligned(x: f32, w: f32, width: f32, align: Align) -> f32 {
    match align {
        Align::Start => x,
        Align::Center => x + (w - width) / 2.0,
        Align::End => x + w - width,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::ui::{Action, Symbol, Tab, Tone};

    fn key(n: u16) -> Node {
        Node::button(n.to_string(), Action(n), Tone::Plain)
    }

    fn measure(text: &str, _: Style) -> f32 {
        text.chars().count() as f32 * 8.0
    }

    fn room() -> Room<'static> {
        Room {
            measure: &measure,
            list: 0.0,
        }
    }

    #[test]
    fn a_grid_shares_its_width_and_stacks_its_rows() {
        let grid = Node::Grid {
            columns: 4,
            stretch: false,
            cells: (0..6).map(key).collect(),
        };
        let laid = lay(&grid, 14.0, 0.0, 290.0, &room());
        assert_eq!(laid.parts.len(), 6);
        assert_eq!(
            laid.parts[0].rect,
            Rect {
                x: 14.0,
                y: 0.0,
                w: 66.5,
                h: KEY
            }
        );
        assert_eq!(laid.parts[3].rect.x, 14.0 + 3.0 * (66.5 + GAP));
        assert_eq!(laid.parts[4].rect.y, KEY + GAP, "the second row");
        assert_eq!(laid.rect.h, 2.0 * KEY + GAP);
    }

    #[test]
    fn a_column_stacks_its_parts_by_their_heights() {
        let column = Node::Column(vec![
            Node::text("1 +", Style::Caption, Align::End),
            Node::text("2", Style::Display, Align::End),
            Node::Progress(0.5),
        ]);
        let laid = lay(&column, 0.0, 10.0, 100.0, &room());
        let ys: Vec<f32> = laid.parts.iter().map(|p| p.rect.y).collect();
        assert_eq!(
            ys,
            [10.0, 10.0 + 18.0 + GAP, 10.0 + 18.0 + 52.0 + 2.0 * GAP]
        );
        assert_eq!(laid.rect.h, 18.0 + 52.0 + PROGRESS + 2.0 * GAP);
    }

    #[test]
    fn a_row_gives_a_switch_and_an_end_text_their_own_width() {
        let row = Node::Row(vec![
            Node::Dial {
                utc_offset_ms: None,
                size: DialSize::Small,
            },
            Node::Column(vec![
                Node::text("Tokyo", Style::Body, Align::Start),
                Node::text("+7 h", Style::Caption, Align::Start),
            ]),
            Node::text("19:00", Style::Title, Align::End),
            Node::Switch {
                on: true,
                action: Action(1),
            },
        ]);
        let laid = lay(&row, 0.0, 0.0, 290.0, &room());
        let widths: Vec<f32> = laid.parts.iter().map(|p| p.rect.w).collect();
        assert_eq!(widths[0], dial::SMALL);
        assert_eq!(widths[2], 40.0, "five characters of the fake font");
        assert_eq!(widths[3], SWITCH_W);
        assert_eq!(widths.iter().sum::<f32>() + 3.0 * GAP, 290.0);
        // The row is as high as its column, and the switch sits in its middle.
        let h = 18.0 + GAP + 18.0;
        assert_eq!(laid.rect.h, h);
        assert_eq!(laid.parts[3].rect.y, (h - SWITCH_H) / 2.0);
    }

    #[test]
    fn a_list_takes_what_the_page_leaves_and_its_rows_start_at_its_top() {
        let rows: Vec<Node> = (0..3)
            .map(|i| Node::text(format!("{i}"), Style::Title, Align::Start))
            .collect();
        let page = Node::Column(vec![
            Node::text("Nearest", Style::Caption, Align::Start),
            Node::List {
                rows,
                empty: String::new(),
            },
            Node::Tabs(vec![Tab {
                symbol: Symbol::Timer,
                label: "Timer".into(),
                action: Action(9),
                chosen: true,
                busy: false,
            }]),
        ]);
        let laid = lay_page(&page, &measure);
        assert_eq!(laid.rect.h, TALL_BODY);
        let list = &laid.parts[1];
        assert_eq!(list.rect.h, TALL_BODY - 18.0 - TABS - 2.0 * GAP);
        assert_eq!(list.parts[0].rect.y, LIST_PAD);
        assert_eq!(list.parts[1].rect.y, 20.0 + 3.0 * LIST_PAD);
    }

    #[test]
    fn the_calculator_fits_under_its_title() {
        crate::lang::with(crate::lang::Lang::Ru, || {
            use crate::apps::{Applet, Context, calculator::Calculator, prefs::Values};
            let values = Values::default();
            let page = Calculator::default().page(&Context::bare(&values));
            let (w, h) = page_size(&lay_page(&page.body, &measure));
            assert_eq!(w, menu::WIDTH);
            // The title, the two lines over the keys and five rows of keys.
            let body = 18.0 + 52.0 + GAP + 5.0 * KEY + 4.0 * GAP + GAP;
            assert_eq!(h, BODY_TOP + body + PAD);
        });
    }

    #[test]
    fn a_stretched_grid_fills_what_the_page_leaves() {
        let page = Node::Column(vec![
            Node::text("Timer", Style::Title, Align::Start),
            Node::Grid {
                columns: 3,
                cells: (0..9).map(key).collect(),
                stretch: true,
            },
            key(99),
        ]);
        let laid = lay_page(&page, &measure);
        assert_eq!(laid.rect.h, TALL_BODY);
        let grid = TALL_BODY - 20.0 - KEY - 2.0 * GAP;
        assert_eq!(laid.parts[1].rect.h, grid);
        assert_eq!(laid.parts[1].parts[0].rect.h, (grid - 2.0 * GAP) / 3.0);
    }

    #[test]
    fn texts_are_not_the_shape_but_keys_are() {
        let page = |number: &str, key: &str| {
            Node::Column(vec![
                Node::text(number, Style::Display, Align::End),
                Node::button(key, Action(1), Tone::Plain),
            ])
        };
        assert_eq!(shape(&page("1", "=")), shape(&page("12", "=")));
        assert_ne!(shape(&page("1", "=")), shape(&page("1", "+")));
    }

    #[test]
    fn a_flipped_switch_and_a_chosen_value_change_in_place() {
        let page = |on: bool, chosen: bool| {
            Node::Column(vec![
                Node::Switch {
                    on,
                    action: Action(1),
                },
                Node::Spin {
                    text: "07".into(),
                    up: Action(2),
                    down: Action(3),
                    choose: Action(4),
                    chosen,
                    unit: String::new(),
                },
            ])
        };
        assert_eq!(shape(&page(true, false)), shape(&page(false, true)));
    }
}
