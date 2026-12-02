//! What an app shows outside its page: its notice (`Mode::AppNotice`: a tinted disc with the
//! sign, the title, a line and the notice's keys under them) and its page of the ribbon
//! (`Mode::Ribbon`: collapsed the sign and the value, under the cursor the whole card). The value
//! changes in place: a running time ticks without the card being built again.

use super::super::comp::{Text, color, v3};
use super::super::glyph::Glyph;
use super::{Button, Content, Hit, MUTED, Model, Rect, Scene, TEXT, dots_space, snap, style};
use crate::apps::ui::{Action, Symbol, Tint, Tone};
use windows::core::Result;

pub struct LiveModel<'a> {
    pub symbol: Symbol,
    pub tint: Tint,
    pub title: &'a str,
    pub text: &'a str,
    /// The ribbon's value (a duration); empty for a notice.
    pub value: &'a str,
    /// The key's name, its press, its look and its sign: signs on all go in the card's row.
    pub keys: &'a [(String, Action, Tone, Option<Symbol>)],
}

const CARD_WIDTH: f32 = 300.0;
/// A card with round keys in its row: the title keeps its room.
const WIDE_CARD: f32 = 340.0;
const ROUND_KEY: f32 = 32.0;
const ROUND_SIGN: f32 = 16.0;
const ROUND_GAP: f32 = 6.0;
const CARD_HEIGHT: f32 = 60.0;
const PAD: f32 = 12.0;
const DISC: f32 = 36.0;
const SIGN: f32 = 18.0;
const TEXT_GAP: f32 = 12.0;
const VALUE_GAP: f32 = 10.0;
const KEY: f32 = 40.0;
const KEY_GAP: f32 = 8.0;
const COLLAPSED_SIGN: f32 = 16.0;
const COLLAPSED_LEFT: f32 = 12.0;
const COLLAPSED_GAP: f32 = 7.0;
const COLLAPSED_RIGHT: f32 = 14.0;

pub fn glyph(symbol: Symbol) -> Glyph {
    match symbol {
        Symbol::Backspace => Glyph::Backspace,
        Symbol::Siren => Glyph::Siren,
        Symbol::Warning => Glyph::Warning,
        Symbol::Check => Glyph::Check,
        Symbol::Timer => Glyph::Sector,
        Symbol::Stopwatch => Glyph::Timer,
        Symbol::AlarmClock => Glyph::AlarmClock,
        Symbol::Globe => Glyph::Globe,
        Symbol::Plus => Glyph::Plus,
        Symbol::Trash => Glyph::Trash,
        Symbol::Up => Glyph::ChevronUp,
        Symbol::Down => Glyph::ChevronDown,
        Symbol::Play => Glyph::Play,
        Symbol::Pause => Glyph::Pause,
        Symbol::Again => Glyph::Replay,
        Symbol::Flag => Glyph::Flag,
        Symbol::Replay => Glyph::InstantReplay,
        Symbol::Save => Glyph::Save,
    }
}

fn tint_colors(tint: Tint) -> (&'static str, &'static str) {
    match tint {
        Tint::Alarm => ("#FF453A", "#FFFFFF"),
        // White on yellow doesn't read.
        Tint::Caution => ("#FFD60A", "#000000"),
        Tint::Clear => ("#30D158", "#FFFFFF"),
        Tint::Due => ("#FF9F0A", "#FFFFFF"),
    }
}

fn value_style() -> super::super::comp::TextStyle {
    super::super::comp::TextStyle {
        tabular: true,
        ..style(13.0, true, TEXT)
    }
}

/// The value drawn now, and where it is anchored: by its right edge on the card, by its left on
/// the collapsed island.
pub(super) struct Parts {
    value: Option<Text>,
    right: Option<f32>,
    left: f32,
    y: f32,
}

/// Every key has a sign: they are round, in the card's row, and the card keeps its height.
fn signs(live: &LiveModel) -> bool {
    !live.keys.is_empty() && live.keys.iter().all(|k| k.3.is_some())
}

fn card_width(live: &LiveModel) -> f32 {
    if signs(live) { WIDE_CARD } else { CARD_WIDTH }
}

fn card_height(live: &LiveModel) -> f32 {
    if live.keys.is_empty() || signs(live) {
        CARD_HEIGHT
    } else {
        CARD_HEIGHT + KEY + PAD
    }
}

impl Scene {
    pub(super) fn live_size(&self, model: &Model, open: bool) -> (f32, f32) {
        match model.live.as_ref() {
            Some(live) if !open => (
                (COLLAPSED_LEFT
                    + COLLAPSED_SIGN
                    + COLLAPSED_GAP
                    + self.comp.measure(live.value, value_style())
                    + COLLAPSED_RIGHT)
                    .round(),
                30.0,
            ),
            Some(live) => (card_width(live), card_height(live) + dots_space(model)),
            None => (CARD_WIDTH, CARD_HEIGHT + dots_space(model)),
        }
    }

    /// A notice, or the ribbon's page under the cursor: under the ribbon's dots, like every page
    /// of the ribbon.
    pub(super) fn build_live_card(
        &self,
        model: &Model,
        hit: Option<Hit>,
        content: &mut Content,
    ) -> Result<()> {
        let dots = dots_space(model);
        (content.width, content.height) = self.live_size(model, true);
        let Some(live) = model.live.as_ref() else {
            return Ok(());
        };
        let root = content.root.clone();
        let card = card_width(live);
        self.dots(&root, card, model)?;
        let (fill, sign) = tint_colors(live.tint);
        let c = &self.comp.compositor;
        let disc = c.CreateShapeVisual()?;
        disc.SetSize(super::v2(DISC, DISC))?;
        let geometry = c.CreateEllipseGeometry()?;
        geometry.SetCenter(super::v2(DISC / 2.0, DISC / 2.0))?;
        geometry.SetRadius(super::v2(DISC / 2.0, DISC / 2.0))?;
        let shape = c.CreateSpriteShapeWithGeometry(&geometry)?;
        shape.SetFillBrush(&self.comp.brush(color(fill, 1.0))?)?;
        disc.Shapes()?.Append(&shape)?;
        let top = dots + (CARD_HEIGHT - DISC) / 2.0;
        self.place(&root, &disc, PAD, top)?;
        let icon = self
            .comp
            .glyph(glyph(live.symbol), SIGN, color(sign, 1.0), self.scale)?;
        self.place(
            &root,
            &icon,
            PAD + (DISC - SIGN) / 2.0,
            top + (DISC - SIGN) / 2.0,
        )?;

        let left = PAD + DISC + TEXT_GAP;
        let mut right = card - PAD - 2.0;
        let ribbon = hit.is_some();
        if signs(live) {
            right = self.round_keys(live, card, dots, ribbon, content)? - VALUE_GAP;
        }
        let mut parts = Parts {
            value: None,
            right: Some(right),
            left: 0.0,
            y: 0.0,
        };
        if !live.value.is_empty() {
            let width = self.comp.measure(live.value, value_style());
            let value = self.comp.text(live.value, value_style(), self.scale)?;
            let y = dots + CARD_HEIGHT / 2.0 - self.comp.cap_middle(value_style());
            self.place(&root, &value.visual, right - width, y)?;
            parts.y = y;
            parts.value = Some(value);
            // Room for the value's widest form: a stopwatch that gains an hour.
            right -= width.max(self.comp.measure("0:00:00", value_style())) + VALUE_GAP;
        }
        let title_style = style(14.0, true, TEXT);
        let text_style = style(12.0, false, MUTED);
        let title = self.comp.fit(live.title, title_style, right - left);
        let text = self.comp.fit(live.text, text_style, right - left);
        let title = self.comp.text(&title, title_style, self.scale)?;
        if live.text.is_empty() {
            let y = dots + CARD_HEIGHT / 2.0 - self.comp.cap_middle(title_style);
            self.place(&root, &title.visual, left, y)?;
        } else {
            let text = self.comp.text(&text, text_style, self.scale)?;
            let y = snap(
                dots + self.comp.stack_top(&title, &text, 2.0, CARD_HEIGHT),
                self.scale,
            );
            self.place(&root, &title.visual, left, y)?;
            self.place(&root, &text.visual, left, y + title.height + 2.0)?;
        }
        if !signs(live) {
            self.notice_keys(live, dots + CARD_HEIGHT, ribbon, content)?;
        }
        if let Some(hit) = hit {
            content.hits.push((
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: card,
                    h: CARD_HEIGHT + dots,
                },
                hit,
            ));
        }
        content.live = Some(parts);
        Ok(())
    }

    /// Round keys with signs at the card's right end, in the middle of its height. Returns where
    /// the first one starts: the value goes left of it.
    fn round_keys(
        &self,
        live: &LiveModel,
        card: f32,
        dots: f32,
        ribbon: bool,
        content: &mut Content,
    ) -> Result<f32> {
        let n = live.keys.len() as f32;
        let first = card - PAD - n * ROUND_KEY - (n - 1.0) * ROUND_GAP;
        let root = content.root.clone();
        for (i, (_, action, tone, symbol)) in live.keys.iter().enumerate() {
            let Some(symbol) = symbol else { continue };
            let rect = Rect {
                x: first + i as f32 * (ROUND_KEY + ROUND_GAP),
                y: dots + (CARD_HEIGHT - ROUND_KEY) / 2.0,
                w: ROUND_KEY,
                h: ROUND_KEY,
            };
            let (base, hover, _, ink) = super::app::key_look(*tone);
            let cell = self.rounded_cell(&root, rect, ROUND_KEY / 2.0, base)?;
            let sign = self
                .comp
                .glyph(glyph(*symbol), ROUND_SIGN, color(ink, 1.0), self.scale)?;
            let inset = (ROUND_KEY - ROUND_SIGN) / 2.0;
            sign.SetOffset(v3(inset, inset))?;
            cell.0.Children()?.InsertAtTop(&sign)?;
            let hit = if ribbon {
                Hit::RibbonKey(*action)
            } else {
                Hit::NoticeKey(*action)
            };
            content.buttons.push(Button {
                fill: cell.1,
                rect,
                hit: hit.clone(),
                base,
                hover,
            });
            content.hits.push((rect, hit));
        }
        Ok(first)
    }

    /// `ribbon` — the keys of a ribbon's page, not of a notice.
    fn notice_keys(
        &self,
        live: &LiveModel,
        y: f32,
        ribbon: bool,
        content: &mut Content,
    ) -> Result<()> {
        let n = live.keys.len();
        if n == 0 {
            return Ok(());
        }
        let width = (CARD_WIDTH - 2.0 * PAD - KEY_GAP * (n - 1) as f32) / n as f32;
        let root = content.root.clone();
        for (i, (label, action, tone, _)) in live.keys.iter().enumerate() {
            let rect = Rect {
                x: PAD + i as f32 * (width + KEY_GAP),
                y,
                w: width,
                h: KEY,
            };
            let (base, hover, size, ink) = super::app::key_look(*tone);
            let cell = self.rounded_cell(&root, rect, 13.0, base)?;
            let st = style(size.min(16.0), false, ink);
            let shown = self.comp.fit(label, st, width - 12.0);
            let text = self.comp.text(&shown, st, self.scale)?;
            text.visual.SetOffset(v3(
                snap((width - text.width) / 2.0, self.scale),
                snap(self.comp.center_top(&text, KEY), self.scale),
            ))?;
            cell.0.Children()?.InsertAtTop(&text.visual)?;
            let hit = if ribbon {
                Hit::RibbonKey(*action)
            } else {
                Hit::NoticeKey(*action)
            };
            content.buttons.push(Button {
                fill: cell.1,
                rect,
                hit: hit.clone(),
                base,
                hover,
            });
            content.hits.push((rect, hit));
        }
        Ok(())
    }

    /// The ribbon's page at rest: the sign in its color and the value.
    pub(super) fn build_live_collapsed(&self, model: &Model, content: &mut Content) -> Result<()> {
        let Some(live) = model.live.as_ref() else {
            (content.width, content.height) = (30.0, 30.0);
            return Ok(());
        };
        (content.width, content.height) = self.live_size(model, false);
        let root = content.root.clone();
        let (fill, _) = tint_colors(live.tint);
        let icon = self.comp.glyph(
            glyph(live.symbol),
            COLLAPSED_SIGN,
            color(fill, 1.0),
            self.scale,
        )?;
        self.place(&root, &icon, COLLAPSED_LEFT, (30.0 - COLLAPSED_SIGN) / 2.0)?;
        let value = self.comp.text(live.value, value_style(), self.scale)?;
        let x = COLLAPSED_LEFT + COLLAPSED_SIGN + COLLAPSED_GAP;
        let y = 15.0 - self.comp.cap_middle(value_style());
        value
            .visual
            .SetOffset(v3(snap(x, self.scale), snap(y, self.scale)))?;
        root.Children()?.InsertAtTop(&value.visual)?;
        content.live = Some(Parts {
            value: Some(value),
            right: None,
            left: x,
            y,
        });
        Ok(())
    }

    /// The value of the ribbon's page: a running time reads anew.
    pub(super) fn update_live(&self, model: &Model, content: &mut Content) -> Result<()> {
        let (Some(live), Some(parts)) = (model.live.as_ref(), content.live.as_mut()) else {
            return Ok(());
        };
        let Some(value) = parts.value.as_mut() else {
            return Ok(());
        };
        self.comp.set_text(value, live.value, self.scale)?;
        let x = match parts.right {
            Some(right) => right - value.width,
            None => parts.left,
        };
        value
            .visual
            .SetOffset(v3(snap(x, self.scale), snap(parts.y, self.scale)))?;
        if parts.right.is_none() {
            (content.width, content.height) = self.live_size(model, false);
        }
        Ok(())
    }
}

/// The card's structure without its value: a ticking time updates in place.
pub(super) fn key(live: Option<&LiveModel>) -> String {
    live.map_or_else(String::new, |l| {
        let keys: Vec<String> = l
            .keys
            .iter()
            .map(|(t, a, _, s)| format!("{t}{}{s:?}", a.0))
            .collect();
        format!(
            "{:?}|{:?}|{}|{}|{}|{}",
            l.symbol,
            l.tint,
            l.title,
            l.text,
            l.value.is_empty(),
            keys.join(",")
        )
    })
}
