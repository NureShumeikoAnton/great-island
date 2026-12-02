//! An app's page on the island (`Mode::App`): its `apps::ui` tree drawn in the island's look
//! where the layout put it (`layout.rs`), the ‹ and the title over it, a toast over its bottom.
//! The row of apps is `launcher.rs`, the page's list `list.rs`, the recording panel's parts (a
//! large switch with a ring, a round key, a slider of steps) `controls.rs`.
//!
//! A page whose tree keeps its shape is updated in place: its texts, running times, switches,
//! chosen values, the typed field and the list's scroll change without a cross-fade. A number
//! too wide for its line takes a smaller font, never an ellipsis first.

mod controls;
mod launcher;
mod layout;
mod list;

pub use launcher::AppTile;
use launcher::RowPart;
pub(super) use layout::shape;

use super::super::comp::{Motion, Text, TextStyle, color, scale, v2, v3};
use super::super::glyph::Glyph;
use super::{
    Button, Content, Hit, LATCH, MUTED, Model, Rect, Scene, TEXT, dial,
    field::{self, FieldEdit},
    menu, segments, style,
};
use crate::apps::{
    time,
    ui::{Action, Align, Digits, Face, Node, Page, State, Style, Tab, Tone},
};
use launcher::row_size;
use layout::{
    BAR, Laid, PAD, SPIN, SPIN_ARROW, SPIN_GAP, SPIN_VALUE, SWITCH_H, SWITCH_W, TABS, aligned,
    dial_size, lay_page, page_size,
};
use controls::{RoundPart, StepsPart, TogglePart};
use list::{ListPart, SwipePart};
use windows::{
    UI::Composition::{CompositionColorBrush, ContainerVisual, Visual},
    core::{Interface, Result},
};

const KEY_RADIUS: f32 = 14.0;
const DISPLAY: f32 = 40.0;
/// A number that doesn't fit shrinks to this before it loses its end.
const DISPLAY_MIN: f32 = 20.0;
const KNOB: f32 = 20.0;
const TAB_SIGN: f32 = 22.0;

/// A sign on a key, about the height of a key's digit.
const SYMBOL: f32 = 22.0;

const KEY_PRESSED: f32 = 0.92;
/// A tapped area (a number) shrinks only a little: that is all the feedback a copy gets.
const TAP_PRESSED: f32 = 0.95;

const ACCENT: &str = "#0A84FF";
const GOOD: &str = "#30D158";
const BAD: &str = "#FF453A";
const LINE: (&str, f32) = ("#FFFFFF", 0.1);
const SPIN_UNIT: f32 = 14.0;
/// Tab labels shrink to fit their cell down to this, all to the same size.
const TAB_LABEL: f32 = 11.0;
const TAB_LABEL_MIN: f32 = 8.5;
const TOAST: f32 = 32.0;
const TOAST_PAD: f32 = 16.0;
const TOAST_GAP: f32 = 10.0;

pub struct AppsModel<'a> {
    pub tiles: &'a [AppTile],
    /// How far the row of tiles is scrolled.
    pub row_scroll: f32,
    pub page: Option<PageModel<'a>>,
}

pub struct PageModel<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub page: &'a Page,
    /// The wall clock: running times are read from it.
    pub unix_ms: u64,
    /// Here, from UTC: a dial without a place of its own shows this.
    pub utc_offset_ms: i64,
    pub scroll: f32,
    pub edit: Option<FieldEdit>,
}

/// Digits are tabular everywhere: times in a column line up.
fn text_style(style: Style) -> TextStyle {
    let (size, bold, ink) = match style {
        Style::Title => (15.0, true, TEXT),
        Style::Body => (13.0, false, TEXT),
        Style::Caption => (13.0, false, MUTED),
        Style::Best => (13.0, false, GOOD),
        Style::Worst => (13.0, false, BAD),
        Style::Display => (DISPLAY, false, TEXT),
        Style::Large => (26.0, false, TEXT),
        Style::LargeOff => (26.0, false, MUTED),
    };
    TextStyle {
        tabular: true,
        ..super::style(size, bold, ink)
    }
}

fn spin_style() -> TextStyle {
    TextStyle {
        tabular: true,
        ..super::style(42.0, false, TEXT)
    }
}

struct PageText {
    text: Text,
    rect: Rect,
    align: Align,
    /// `None` — a spin's value, which keeps its size.
    style: Option<Style>,
    /// The font size it is drawn at now: a display number may be smaller than its style's.
    size: f32,
}

struct SwitchPart {
    knob: Visual,
    track: CompositionColorBrush,
}

struct SpinPart {
    ring: windows::UI::Composition::CompositionSpriteShape,
    /// The value with its arrows: the wheel turns it.
    rect: Rect,
    up: Action,
    down: Action,
}

struct FieldPart {
    holder: ContainerVisual,
    rect: Rect,
    action: Action,
    /// The text drawn now: a click is measured against it.
    shown: String,
}

pub(super) struct Parts {
    texts: Vec<PageText>,
    segments: Vec<segments::Display>,
    switches: Vec<SwitchPart>,
    spins: Vec<SpinPart>,
    fields: Vec<FieldPart>,
    list: Option<ListPart>,
    swipes: Vec<SwipePart>,
    toggles: Vec<TogglePart>,
    rounds: Vec<RoundPart>,
    steps: Vec<StepsPart>,
    /// The row of apps' tiles, when the row is shown.
    row: Option<RowPart>,
    /// The toast's own layer over the page, and what it shows now.
    toast: Option<(ContainerVisual, Option<String>)>,
    /// What shrinks under a press, and how much.
    presses: Vec<(Hit, Visual, f32)>,
}

impl Parts {
    fn new() -> Self {
        Self {
            texts: Vec::new(),
            segments: Vec::new(),
            switches: Vec::new(),
            spins: Vec::new(),
            fields: Vec::new(),
            list: None,
            swipes: Vec::new(),
            toggles: Vec::new(),
            rounds: Vec::new(),
            steps: Vec::new(),
            row: None,
            toast: None,
            presses: Vec::new(),
        }
    }
}

struct KeyLook {
    base: windows::UI::Color,
    hover: windows::UI::Color,
    size: f32,
    ink: &'static str,
}

pub(super) fn key_look(tone: Tone) -> (windows::UI::Color, windows::UI::Color, f32, &'static str) {
    let k = match tone {
        Tone::Plain => KeyLook {
            base: color("#FFFFFF", 0.16),
            hover: color("#FFFFFF", 0.22),
            size: 19.0,
            ink: TEXT,
        },
        Tone::Muted => KeyLook {
            base: color("#FFFFFF", 0.30),
            hover: color("#FFFFFF", 0.36),
            size: 17.0,
            ink: TEXT,
        },
        Tone::Accent => KeyLook {
            base: color(ACCENT, 1.0),
            hover: color("#409CFF", 1.0),
            size: 19.0,
            ink: TEXT,
        },
        // Orange with black, the island's colors for what stops a sound.
        Tone::Stop => KeyLook {
            base: color("#FF9F0A", 1.0),
            hover: color("#FFB340", 1.0),
            size: 17.0,
            ink: "#000000",
        },
    };
    (k.base, k.hover, k.size, k.ink)
}

fn clock_text(node: &Node, unix_ms: u64) -> Option<String> {
    match node {
        Node::Clock { clock, .. } => Some(clock.text(unix_ms, clock.precision)),
        _ => None,
    }
}

/// The page's texts that change in place, with their style, in the order they are drawn; a
/// spin's value has none.
fn collect_texts(node: &Node, unix_ms: u64, out: &mut Vec<(String, Option<Style>)>) {
    match node {
        Node::Column(children)
        | Node::Row(children)
        | Node::Grid {
            cells: children, ..
        }
        | Node::List { rows: children, .. } => {
            children.iter().for_each(|c| collect_texts(c, unix_ms, out))
        }
        Node::Tap { child, .. } | Node::Swipe { child, .. } => collect_texts(child, unix_ms, out),
        Node::Text { text, style, .. } => out.push((text.clone(), Some(*style))),
        Node::Spin { text, .. } => out.push((text.clone(), None)),
        Node::Clock {
            digits: Digits::Plain,
            ..
        } => out.extend(clock_text(node, unix_ms).map(|t| (t, Some(Style::Display)))),
        Node::Clock {
            digits: Digits::Inline,
            ..
        } => out.extend(clock_text(node, unix_ms).map(|t| (t, Some(Style::Body)))),
        _ => {}
    }
}

impl Scene {
    fn measure_style(&self) -> impl Fn(&str, Style) -> f32 + '_ {
        |text, st| self.comp.measure(text, text_style(st))
    }

    pub fn page_height(&self, page: &Page) -> f32 {
        let measure = self.measure_style();
        page_size(&lay_page(&page.body, &measure)).1
    }

    pub(super) fn apps_size(&self, model: &Model) -> (f32, f32) {
        match model.apps.as_ref().and_then(|a| a.page.as_ref()) {
            Some(page) => {
                let measure = self.measure_style();
                page_size(&lay_page(&page.page.body, &measure))
            }
            None => row_size(),
        }
    }

    pub(super) fn build_app_page(&self, model: &Model, content: &mut Content) -> Result<()> {
        let Some(page) = model.apps.as_ref().and_then(|a| a.page.as_ref()) else {
            return Ok(());
        };
        let measure = self.measure_style();
        let body = lay_page(&page.page.body, &measure);
        (content.width, content.height) = page_size(&body);
        let root = content.root.clone();
        let mut parts = Parts::new();

        self.bar_button(&root, PAD, Glyph::Back, Hit::AppBack, content, &mut parts)?;
        let st = style(13.0, false, MUTED);
        let corner_room = if page.page.corner.is_some() {
            BAR + 8.0
        } else {
            0.0
        };
        let title = self.comp.fit(
            page.title,
            st,
            menu::WIDTH - 2.0 * PAD - BAR - 8.0 - corner_room,
        );
        let title = self.comp.text(&title, st, self.scale)?;
        self.place(
            &root,
            &title.visual,
            PAD + BAR + 8.0,
            PAD + self.comp.center_top(&title, BAR),
        )?;
        if let Some((symbol, action)) = page.page.corner {
            self.bar_button(
                &root,
                menu::WIDTH - PAD - BAR,
                super::live::glyph(symbol),
                Hit::App(action),
                content,
                &mut parts,
            )?;
        }

        self.draw_laid(&body, &root, (0.0, 0.0), page, content, &mut parts)?;
        let layer = self.comp.container()?;
        root.Children()?.InsertAtTop(&layer)?;
        self.draw_toast(&layer, page.page.toast.as_deref(), content.height)?;
        parts.toast = Some((layer, page.page.toast.clone()));
        content.app = Some(parts);
        Ok(())
    }

    /// A dark pill over the page's bottom, above its tabs; no text, no pill.
    fn draw_toast(&self, layer: &ContainerVisual, text: Option<&str>, page_h: f32) -> Result<()> {
        layer.Children()?.RemoveAll()?;
        let Some(text) = text else {
            return Ok(());
        };
        let st = style(13.0, false, TEXT);
        let shown = self
            .comp
            .fit(text, st, menu::WIDTH - 2.0 * PAD - 2.0 * TOAST_PAD);
        let t = self.comp.text(&shown, st, self.scale)?;
        let w = t.width + 2.0 * TOAST_PAD;
        let rect = Rect {
            x: (menu::WIDTH - w) / 2.0,
            y: page_h - PAD - TABS - TOAST_GAP - TOAST,
            w,
            h: TOAST,
        };
        let pill = self.rounded_cell(layer, rect, TOAST / 2.0, color("#3A3A3C", 1.0))?;
        t.visual.SetOffset(v3(
            super::snap(TOAST_PAD, self.scale),
            super::snap(self.comp.center_top(&t, TOAST), self.scale),
        ))?;
        pill.0.Children()?.InsertAtTop(&t.visual)?;
        Ok(())
    }

    /// A round button of the page's bar: the ‹ at the left, the app's own at the right.
    fn bar_button(
        &self,
        root: &ContainerVisual,
        x: f32,
        glyph: Glyph,
        hit: Hit,
        content: &mut Content,
        parts: &mut Parts,
    ) -> Result<()> {
        let rect = Rect {
            x,
            y: PAD,
            w: BAR,
            h: BAR,
        };
        let cell = self.rounded_cell(root, rect, BAR / 2.0, color("#FFFFFF", 0.12))?;
        let sign = self.comp.glyph(glyph, 14.0, color(TEXT, 1.0), self.scale)?;
        sign.SetOffset(v3((BAR - 14.0) / 2.0, (BAR - 14.0) / 2.0))?;
        cell.0.Children()?.InsertAtTop(&sign)?;
        parts
            .presses
            .push((hit.clone(), cell.0.cast()?, KEY_PRESSED));
        content.hits.push((
            Rect {
                x: x - 6.0,
                y: PAD - 6.0,
                w: BAR + 12.0,
                h: BAR + 12.0,
            },
            hit,
        ));
        Ok(())
    }

    /// `origin` is where `parent` sits in the page: a tapped area and a list are containers of
    /// their own.
    fn draw_laid(
        &self,
        laid: &Laid,
        parent: &ContainerVisual,
        origin: (f32, f32),
        page: &PageModel,
        content: &mut Content,
        parts: &mut Parts,
    ) -> Result<()> {
        let r = laid.rect;
        let local = Rect {
            x: r.x - origin.0,
            y: r.y - origin.1,
            ..r
        };
        match laid.node {
            Node::Row(_) => {
                // A text at the row's end may grow to the left up to its neighbour's letters: it
                // changes in place, and its first width was only its first value's.
                let mut free_from = local.x;
                for part in &laid.parts {
                    let first = parts.texts.len();
                    self.draw_laid(part, parent, origin, page, content, parts)?;
                    let own = matches!(part.node, Node::Text { .. }).then_some(first);
                    if let (Node::Text { align: Align::End, .. }, Some(t)) =
                        (part.node, own.and_then(|i| parts.texts.get_mut(i)))
                    {
                        let right = t.rect.x + t.rect.w;
                        t.rect.x = free_from;
                        t.rect.w = right - free_from;
                    }
                    free_from = match (part.node, own.and_then(|i| parts.texts.get(i))) {
                        (Node::Text { align: Align::Start, .. }, Some(t)) => {
                            t.rect.x + t.text.width + layout::GAP
                        }
                        _ => part.rect.x - origin.0 + part.rect.w + layout::GAP,
                    };
                }
            }
            Node::Column(_) | Node::Grid { .. } => {
                for part in &laid.parts {
                    self.draw_laid(part, parent, origin, page, content, parts)?;
                }
            }
            Node::Tap { action, .. } => {
                let area = self.comp.container()?;
                area.SetSize(v2(r.w, r.h))?;
                area.SetCenterPoint(v3(r.w / 2.0, r.h / 2.0))?;
                self.place(parent, &area, local.x, local.y)?;
                for part in &laid.parts {
                    self.draw_laid(part, &area, (r.x, r.y), page, content, parts)?;
                }
                let hit = Hit::App(*action);
                parts.presses.push((hit.clone(), area.cast()?, TAP_PRESSED));
                // The area's own parts (a switch inside it) were pushed first: they are found first.
                content.hits.push((r, hit));
            }
            Node::Swipe { .. } => self.draw_swipe(laid, parent, origin, page, content, parts)?,
            Node::Text { text, style, align } => {
                self.page_text(text, *style, *align, parent, local, r, parts)?;
            }
            Node::Button {
                face,
                action,
                tone,
                state,
            } => {
                let (mut base, mut hover, size, ink) = key_look(*tone);
                if *state == State::Chosen {
                    (base, hover) = (color(ACCENT, 0.32), color(ACCENT, 0.4));
                }
                let cell = self.rounded_cell(parent, local, KEY_RADIUS, base)?;
                if *state == State::Chosen {
                    self.ring_on(&cell.0, r, KEY_RADIUS, 1.5)?;
                }
                let (visual, w, h) = match face {
                    Face::Label(label) => {
                        let text = self.comp.text(label, style(size, false, ink), self.scale)?;
                        (text.visual, text.width, text.height)
                    }
                    Face::Symbol(symbol) => {
                        let glyph = self.comp.glyph(
                            super::live::glyph(*symbol),
                            SYMBOL,
                            color(ink, 1.0),
                            self.scale,
                        )?;
                        (glyph, SYMBOL, SYMBOL)
                    }
                };
                visual.SetOffset(v3(
                    super::snap((r.w - w) / 2.0, self.scale),
                    super::snap((r.h - h) / 2.0, self.scale),
                ))?;
                cell.0.Children()?.InsertAtTop(&visual)?;
                if *state == State::Off {
                    cell.0.SetOpacity(0.3)?;
                } else {
                    let hit = Hit::App(*action);
                    content.buttons.push(Button {
                        fill: cell.1,
                        rect: r,
                        hit: hit.clone(),
                        base,
                        hover,
                    });
                    parts
                        .presses
                        .push((hit.clone(), cell.0.cast()?, KEY_PRESSED));
                    content.hits.push((r, hit));
                }
            }
            Node::Progress(value) => {
                self.rounded_cell(parent, local, r.h / 2.0, color("#FFFFFF", 0.2))?;
                let filled = Rect {
                    w: (r.w * value.clamp(0.0, 1.0)).max(r.h),
                    ..local
                };
                self.rounded_cell(parent, filled, r.h / 2.0, color(TEXT, 1.0))?;
            }
            Node::Spacer | Node::Fill => {}
            Node::Switch { on, action } => {
                let track_color = if *on {
                    color("#30D158", 1.0)
                } else {
                    color("#FFFFFF", 0.2)
                };
                let cell = self.rounded_cell(parent, local, SWITCH_H / 2.0, track_color)?;
                let knob = self.page_disc(KNOB, color("#FFFFFF", 1.0))?;
                knob.SetOffset(v3(knob_x(*on), (SWITCH_H - KNOB) / 2.0))?;
                cell.0.Children()?.InsertAtTop(&knob)?;
                let hit = Hit::App(*action);
                parts
                    .presses
                    .push((hit.clone(), cell.0.cast()?, KEY_PRESSED));
                content.hits.push((r, hit));
                parts.switches.push(SwitchPart {
                    knob: knob.cast()?,
                    track: cell.1,
                });
            }
            Node::Tabs(tabs) => self.tabs(tabs, parent, local, r, content)?,
            Node::List { .. } => self.draw_list(laid, parent, origin, page, content, parts)?,
            Node::Clock { clock, digits } => {
                let text = clock.text(page.unix_ms, clock.precision);
                match digits {
                    Digits::Plain => self.page_text(
                        &text,
                        Style::Display,
                        Align::Center,
                        parent,
                        local,
                        r,
                        parts,
                    )?,
                    Digits::Inline => {
                        self.page_text(&text, Style::Body, Align::End, parent, local, r, parts)?
                    }
                    Digits::Segments => {
                        let (_, width) = segments::cells(&text);
                        let display = segments::Display::new(
                            &self.comp,
                            parent,
                            &text,
                            local.x + (r.w - width) / 2.0,
                            local.y + (r.h - segments::HEIGHT) / 2.0,
                            self.scale,
                        )?;
                        parts.segments.push(display);
                    }
                }
            }
            Node::Dial {
                utc_offset_ms,
                size,
            } => {
                let offset = utc_offset_ms.unwrap_or(page.utc_offset_ms);
                let date = time::weekday_day(page.unix_ms, offset);
                let s = dial_size(*size);
                dial::build(
                    &self.comp,
                    parent,
                    local.x + (r.w - s) / 2.0,
                    local.y,
                    s,
                    time::day_ms(page.unix_ms, offset),
                    &date,
                    self.scale,
                )?;
            }
            Node::Field {
                text,
                placeholder,
                action,
                ..
            } => {
                let holder = self.comp.container()?;
                self.place(parent, &holder, 0.0, 0.0)?;
                let edit = page.edit.filter(|e| e.action == *action);
                field::draw(
                    &self.comp,
                    &holder,
                    local,
                    text,
                    placeholder,
                    edit,
                    self.scale,
                )?;
                // The clear button first: it is found before the field.
                if !text.is_empty() {
                    content
                        .hits
                        .push((field::clear_rect(r), Hit::FieldClear(*action)));
                }
                content.hits.push((r, Hit::Field(*action)));
                parts.fields.push(FieldPart {
                    holder,
                    rect: local,
                    action: *action,
                    shown: text.clone(),
                });
            }
            Node::Spin {
                text,
                up,
                down,
                choose,
                chosen,
                unit,
            } => self.spin(
                (text, *up, *down, *choose, *chosen, unit),
                parent,
                local,
                r,
                content,
                parts,
            )?,
            Node::Toggle {
                title,
                text,
                symbol,
                on,
                busy,
                fill,
                action,
            } => self.draw_toggle(
                ((title, text), *symbol, *on, *busy, *fill, *action),
                parent,
                local,
                r,
                content,
                parts,
            )?,
            Node::Round {
                symbol,
                action,
                state,
            } => self.draw_round((*symbol, *action, *state), parent, local, r, content, parts)?,
            Node::Steps { steps, chosen } => {
                self.draw_steps((steps, *chosen), parent, local, r, parts)?
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn page_text(
        &self,
        text: &str,
        style: Style,
        align: Align,
        parent: &ContainerVisual,
        local: Rect,
        r: Rect,
        parts: &mut Parts,
    ) -> Result<()> {
        let (shown, size) = self.fit_text(text, style, r.w);
        let st = TextStyle {
            size,
            ..text_style(style)
        };
        let visual = self.comp.text(&shown, st, self.scale)?;
        let x = aligned(local.x, r.w, visual.width, align);
        self.place(
            parent,
            &visual.visual,
            x,
            local.y + self.comp.center_top(&visual, r.h),
        )?;
        parts.texts.push(PageText {
            text: visual,
            rect: local,
            align,
            style: Some(style),
            size,
        });
        Ok(())
    }

    fn tabs(
        &self,
        tabs: &[Tab],
        parent: &ContainerVisual,
        local: Rect,
        r: Rect,
        content: &mut Content,
    ) -> Result<()> {
        let rule = self.comp.compositor.CreateSpriteVisual()?;
        rule.SetBrush(&self.comp.brush(color(LINE.0, LINE.1))?)?;
        rule.SetSize(v2(r.w, 1.0 / self.scale))?;
        self.place(parent, &rule, local.x, local.y)?;
        // The tabs reach nearly to the island's edges: a long label needs the room.
        let reach = PAD - 4.0;
        let n = tabs.len().max(1) as f32;
        let cell = (r.w + 2.0 * reach) / n;
        let widest = tabs
            .iter()
            .map(|t| self.comp.measure(&t.label, style(TAB_LABEL, false, MUTED)))
            .fold(0.0, f32::max);
        let room = cell - 4.0;
        let size = if widest > room {
            (TAB_LABEL * room / widest).max(TAB_LABEL_MIN)
        } else {
            TAB_LABEL
        };
        let st_for = |chosen: bool| style(size, false, if chosen { ACCENT } else { MUTED });
        for (i, tab) in tabs.iter().enumerate() {
            let x = local.x - reach + i as f32 * cell;
            let ink = if tab.chosen { ACCENT } else { MUTED };
            let sign = self.comp.glyph(
                super::live::glyph(tab.symbol),
                TAB_SIGN,
                color(ink, 1.0),
                self.scale,
            )?;
            let sign_x = x + (cell - TAB_SIGN) / 2.0;
            self.place(parent, &sign, sign_x, local.y + 8.0)?;
            if tab.busy {
                let dot = self.page_disc(6.0, color("#FF9F0A", 1.0))?;
                self.place(parent, &dot, sign_x + TAB_SIGN - 3.0, local.y + 7.0)?;
            }
            let st = st_for(tab.chosen);
            let label = self.comp.fit(&tab.label, st, room);
            let t = self.comp.text(&label, st, self.scale)?;
            self.place(
                parent,
                &t.visual,
                x + (cell - t.width) / 2.0,
                local.y + 8.0 + TAB_SIGN + 2.0 + self.comp.center_top(&t, 14.0),
            )?;
            content.hits.push((
                Rect {
                    x: r.x - reach + i as f32 * cell,
                    y: r.y,
                    w: cell,
                    h: r.h,
                },
                Hit::App(tab.action),
            ));
        }
        Ok(())
    }

    fn spin(
        &self,
        (text, up, down, choose, chosen, unit): (&str, Action, Action, Action, bool, &str),
        parent: &ContainerVisual,
        local: Rect,
        r: Rect,
        content: &mut Content,
        parts: &mut Parts,
    ) -> Result<()> {
        let w = r.w.min(96.0);
        let x = (r.w - w) / 2.0;
        let arrows = [
            (up, 0.0, Glyph::ChevronUp),
            (down, SPIN - SPIN_ARROW, Glyph::ChevronDown),
        ];
        for (action, dy, glyph) in arrows {
            let rect = Rect {
                x: local.x + x,
                y: local.y + dy,
                w,
                h: SPIN_ARROW,
            };
            let cell = self.rounded_cell(parent, rect, SPIN_ARROW / 2.0, color("#FFFFFF", 0.0))?;
            let sign = self
                .comp
                .glyph(glyph, 14.0, color(MUTED, 1.0), self.scale)?;
            sign.SetOffset(v3((w - 14.0) / 2.0, (SPIN_ARROW - 14.0) / 2.0))?;
            cell.0.Children()?.InsertAtTop(&sign)?;
            let page_rect = Rect {
                x: r.x + x,
                y: r.y + dy,
                w,
                h: SPIN_ARROW,
            };
            let hit = Hit::App(action);
            content.buttons.push(Button {
                fill: cell.1,
                rect: page_rect,
                hit: hit.clone(),
                base: color("#FFFFFF", 0.0),
                hover: color("#FFFFFF", 0.1),
            });
            parts
                .presses
                .push((hit.clone(), cell.0.cast()?, KEY_PRESSED));
            content.hits.push((page_rect, hit));
        }
        let value = Rect {
            x: local.x + x,
            y: local.y + SPIN_ARROW + SPIN_GAP,
            w,
            h: SPIN_VALUE,
        };
        let cell = self.rounded_cell(parent, value, 16.0, color("#FFFFFF", 0.16))?;
        let ring = self.ring_on(&cell.0, value, 16.0, 2.0)?;
        ring.SetStrokeBrush(
            &self
                .comp
                .brush(color(ACCENT, if chosen { 1.0 } else { 0.0 }))?,
        )?;
        // A unit takes the box's bottom; the digits are centered in what is left.
        let digits = Rect {
            h: if unit.is_empty() {
                SPIN_VALUE
            } else {
                SPIN_VALUE - SPIN_UNIT
            },
            ..value
        };
        let st = spin_style();
        let t = self.comp.text(text, st, self.scale)?;
        let tx = value.x + (w - t.width) / 2.0;
        self.place(
            parent,
            &t.visual,
            tx,
            digits.y + self.comp.center_top(&t, digits.h),
        )?;
        parts.texts.push(PageText {
            text: t,
            rect: digits,
            align: Align::Center,
            style: None,
            size: st.size,
        });
        if !unit.is_empty() {
            let st = style(11.0, false, MUTED);
            let u = self.comp.text(unit, st, self.scale)?;
            self.place(
                parent,
                &u.visual,
                value.x + (w - u.width) / 2.0,
                digits.y + digits.h - 4.0 + self.comp.center_top(&u, SPIN_UNIT),
            )?;
        }
        let page_value = Rect {
            x: r.x + x,
            y: r.y + SPIN_ARROW + SPIN_GAP,
            w,
            h: SPIN_VALUE,
        };
        content.hits.push((page_value, Hit::App(choose)));
        parts.spins.push(SpinPart {
            ring,
            rect: Rect {
                x: r.x + x,
                y: r.y,
                w,
                h: SPIN,
            },
            up,
            down,
        });
        Ok(())
    }

    /// A ring along a rounded cell's edge, inside it; its brush is returned to recolor it.
    fn ring_on(
        &self,
        cell: &ContainerVisual,
        r: Rect,
        radius: f32,
        thickness: f32,
    ) -> Result<windows::UI::Composition::CompositionSpriteShape> {
        let c = &self.comp.compositor;
        let shape = c.CreateShapeVisual()?;
        shape.SetSize(v2(r.w, r.h))?;
        let geometry = c.CreateRoundedRectangleGeometry()?;
        let half = thickness / 2.0;
        geometry.SetOffset(v2(half, half))?;
        geometry.SetSize(v2(r.w - thickness, r.h - thickness))?;
        geometry.SetCornerRadius(v2(radius - half, radius - half))?;
        let sprite = c.CreateSpriteShapeWithGeometry(&geometry)?;
        sprite.SetStrokeBrush(&self.comp.brush(color(ACCENT, 1.0))?)?;
        sprite.SetStrokeThickness(thickness)?;
        shape.Shapes()?.Append(&sprite)?;
        cell.Children()?.InsertAtTop(&shape)?;
        Ok(sprite)
    }

    fn page_disc(
        &self,
        d: f32,
        fill: windows::UI::Color,
    ) -> Result<windows::UI::Composition::ShapeVisual> {
        let c = &self.comp.compositor;
        let shape = c.CreateShapeVisual()?;
        shape.SetSize(v2(d, d))?;
        let geometry = c.CreateEllipseGeometry()?;
        geometry.SetCenter(v2(d / 2.0, d / 2.0))?;
        geometry.SetRadius(v2(d / 2.0, d / 2.0))?;
        let sprite = c.CreateSpriteShapeWithGeometry(&geometry)?;
        sprite.SetFillBrush(&self.comp.brush(fill)?)?;
        shape.Shapes()?.Append(&sprite)?;
        Ok(shape)
    }

    /// A rounded rectangle in a container that scales around its middle; the fill is returned
    /// for the hover.
    pub(super) fn rounded_cell(
        &self,
        parent: &ContainerVisual,
        rect: Rect,
        radius: f32,
        fill: windows::UI::Color,
    ) -> Result<(ContainerVisual, CompositionColorBrush)> {
        let c = &self.comp.compositor;
        let cell = c.CreateContainerVisual()?;
        cell.SetSize(v2(rect.w, rect.h))?;
        cell.SetCenterPoint(v3(rect.w / 2.0, rect.h / 2.0))?;
        let shape = c.CreateShapeVisual()?;
        shape.SetSize(v2(rect.w, rect.h))?;
        let geometry = c.CreateRoundedRectangleGeometry()?;
        geometry.SetSize(v2(rect.w, rect.h))?;
        geometry.SetCornerRadius(v2(radius, radius))?;
        let brush = self.comp.brush(fill)?;
        let sprite = c.CreateSpriteShapeWithGeometry(&geometry)?;
        sprite.SetFillBrush(&brush)?;
        shape.Shapes()?.Append(&sprite)?;
        cell.Children()?.InsertAtTop(&shape)?;
        self.place(parent, &cell, rect.x, rect.y)?;
        Ok((cell, brush))
    }

    /// A display number shrinks to fit its line; any text that still doesn't fit loses its end.
    fn fit_text(&self, text: &str, style: Style, width: f32) -> (String, f32) {
        let st = text_style(style);
        let mut size = st.size;
        if style == Style::Display {
            let natural = self.comp.measure(text, st);
            if natural > width {
                size = (st.size * width / natural).floor().max(DISPLAY_MIN);
            }
        }
        let st = TextStyle { size, ..st };
        (self.comp.fit(text, st, width), size)
    }

    pub(super) fn update_app_page(&self, model: &Model, content: &mut Content) -> Result<()> {
        let (Some(parts), Some(page)) = (
            &mut content.app,
            model.apps.as_ref().and_then(|a| a.page.as_ref()),
        ) else {
            return Ok(());
        };
        let body = &page.page.body;
        if let Some((layer, shown)) = &mut parts.toast
            && *shown != page.page.toast
        {
            self.draw_toast(layer, page.page.toast.as_deref(), content.height)?;
            *shown = page.page.toast.clone();
        }
        let mut texts = Vec::new();
        collect_texts(body, page.unix_ms, &mut texts);
        for (shown, (text, style)) in parts.texts.iter_mut().zip(&texts) {
            if let Some(style) = *style
                && shown.style != Some(style)
            {
                let color = text_style(style).color;
                self.comp
                    .set_text_color(&mut shown.text, color, self.scale)?;
                shown.style = Some(style);
            }
            let (fitted, size) = match shown.style {
                Some(style) => self.fit_text(text, style, shown.rect.w),
                None => (text.clone(), shown.size),
            };
            if size != shown.size {
                self.comp.set_text_size(&mut shown.text, size, self.scale)?;
                shown.size = size;
            }
            self.comp.set_text(&mut shown.text, &fitted, self.scale)?;
            let x = aligned(shown.rect.x, shown.rect.w, shown.text.width, shown.align);
            shown.text.visual.SetOffset(v3(
                super::snap(x, self.scale),
                super::snap(
                    shown.rect.y + self.comp.center_top(&shown.text, shown.rect.h),
                    self.scale,
                ),
            ))?;
        }

        let mut found = Found::default();
        find(body, &mut found);
        for (display, text) in parts.segments.iter_mut().zip(
            found
                .segments
                .iter()
                .map(|c| c.text(page.unix_ms, c.precision)),
        ) {
            display.set(&self.comp, &text, self.scale)?;
        }
        for (part, on) in parts.switches.iter_mut().zip(&found.switches) {
            self.comp.animate_vector3(
                &part.knob,
                "Offset",
                v3(knob_x(*on), (SWITCH_H - KNOB) / 2.0),
                LATCH,
            )?;
            let to = if *on {
                color("#30D158", 1.0)
            } else {
                color("#FFFFFF", 0.2)
            };
            self.comp.animate_color(&part.track, to, LATCH)?;
        }
        for (part, chosen) in parts.spins.iter().zip(&found.spins) {
            part.ring.SetStrokeBrush(
                &self
                    .comp
                    .brush(color(ACCENT, if *chosen { 1.0 } else { 0.0 }))?,
            )?;
        }
        for (part, (text, placeholder)) in parts.fields.iter_mut().zip(&found.fields) {
            let edit = page.edit.filter(|e| e.action == part.action);
            field::draw(
                &self.comp,
                &part.holder,
                part.rect,
                text,
                placeholder,
                edit,
                self.scale,
            )?;
            part.shown = text.to_string();
        }
        for (part, state) in parts.toggles.iter_mut().zip(&found.toggles) {
            self.update_toggle(part, *state)?;
        }
        for (part, state) in parts.rounds.iter().zip(&found.rounds) {
            self.update_round(part, *state)?;
        }
        for (part, chosen) in parts.steps.iter_mut().zip(&found.steps) {
            self.update_steps(part, *chosen)?;
        }
        if let Some(list) = &mut parts.list {
            self.scroll_list(list, page.scroll, &mut content.hits)?;
        }
        Ok(())
    }

    pub(super) fn press_app(
        &self,
        parts: &Parts,
        was: Option<&Hit>,
        now: Option<&Hit>,
    ) -> Result<()> {
        for (hit, visual, k) in &parts.presses {
            let (before, after) = (was == Some(hit), now == Some(hit));
            if before == after {
                continue;
            }
            let k = if after { *k } else { 1.0 };
            self.comp
                .animate_vector3(visual, "Scale", scale(k, k), PRESS)?;
        }
        Ok(())
    }

    fn page_parts(&self) -> Option<(&Parts, f32)> {
        let content = self.content.as_ref()?;
        let left = (self.frame_width - content.width) / 2.0;
        Some((content.app.as_ref()?, left))
    }

    /// The arrows of the value under the point, or a slider's next and previous steps, for
    /// the wheel.
    pub fn spin_under(&self, x: f32, y: f32) -> Option<(Action, Action)> {
        let (parts, left) = self.page_parts()?;
        let spin = parts
            .spins
            .iter()
            .find(|s| s.rect.contains(x - left, y))
            .map(|s| (s.up, s.down));
        spin.or_else(|| {
            parts
                .steps
                .iter()
                .find(|s| s.rect.contains(x - left, y))
                .map(StepsPart::turns)
        })
    }

    /// A slider of steps is under the point.
    pub fn steps_under(&self, x: f32, y: f32) -> bool {
        self.page_parts()
            .is_some_and(|(parts, left)| parts.steps.iter().any(|s| s.rect.contains(x - left, y)))
    }

    /// The step of the page's slider nearest to `x`, for a press and a drag along it.
    pub fn step_at(&self, x: f32) -> Option<Action> {
        let (parts, left) = self.page_parts()?;
        parts.steps.first().map(|s| s.step_at(x - left))
    }

    /// The character boundary of a field under the point's `x`.
    pub fn field_index(&self, action: Action, x: f32) -> Option<usize> {
        let (parts, left) = self.page_parts()?;
        let part = parts.fields.iter().find(|f| f.action == action)?;
        let (start, _) = field::text_box(part.rect);
        Some(field::index_at(&self.comp, &part.shown, x - left - start))
    }
}

const PRESS: Motion = LATCH;

fn knob_x(on: bool) -> f32 {
    if on { SWITCH_W - KNOB - 3.0 } else { 3.0 }
}

/// What changes in place, in the order it is drawn.
#[derive(Default)]
struct Found<'a> {
    segments: Vec<&'a time::Clock>,
    switches: Vec<bool>,
    spins: Vec<bool>,
    fields: Vec<(&'a str, &'a str)>,
    toggles: Vec<((&'a str, &'a str), bool, bool, f32)>,
    rounds: Vec<State>,
    steps: Vec<usize>,
}

fn find<'a>(node: &'a Node, found: &mut Found<'a>) {
    match node {
        Node::Column(children)
        | Node::Row(children)
        | Node::Grid {
            cells: children, ..
        }
        | Node::List { rows: children, .. } => children.iter().for_each(|c| find(c, found)),
        Node::Tap { child, .. } | Node::Swipe { child, .. } => find(child, found),
        Node::Clock {
            clock,
            digits: Digits::Segments,
        } => found.segments.push(clock),
        Node::Switch { on, .. } => found.switches.push(*on),
        Node::Spin { chosen, .. } => found.spins.push(*chosen),
        Node::Field {
            text, placeholder, ..
        } => found.fields.push((text, placeholder)),
        Node::Toggle {
            title,
            text,
            on,
            busy,
            fill,
            ..
        } => found.toggles.push(((title, text), *on, *busy, *fill)),
        Node::Round { state, .. } => found.rounds.push(*state),
        Node::Steps { chosen, .. } => found.steps.push(*chosen),
        _ => {}
    }
}
