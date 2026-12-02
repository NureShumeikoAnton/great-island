//! A line the user types into on an app's page (`ui::Node::Field`): the island's filled field,
//! a blue ring while it has the keyboard, the caret and the selection, a clear button at the end
//! while it holds text. The editing itself (keys, mouse, clipboard) is `island/app_field.rs`;
//! this only draws a state and finds a character under the pointer.

use super::super::comp::{Comp, TextStyle, color, v2, v3};
use super::super::glyph::Glyph;
use super::{MUTED, Rect, TEXT, style};
use crate::apps::ui::Action;
use windows::{
    UI::Composition::{ContainerVisual, Visual},
    core::{Interface, Result},
};

pub const HEIGHT: f32 = 40.0;
const RADIUS: f32 = 12.0;
const LEFT: f32 = 14.0;
const CLEAR: f32 = 20.0;
const CLEAR_RIGHT: f32 = 10.0;
const CARET_W: f32 = 1.5;
const CARET_H: f32 = 18.0;
const ACCENT: &str = "#0A84FF";

/// The field the keyboard is in, and where: character indices, `anchor` the selection's other
/// end (equal to `caret` — nothing selected).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldEdit {
    pub action: Action,
    pub caret: usize,
    pub anchor: usize,
}

pub fn text_style() -> TextStyle {
    style(14.0, false, TEXT)
}

pub fn clear_rect(r: Rect) -> Rect {
    Rect {
        x: r.x + r.w - CLEAR_RIGHT - CLEAR,
        y: r.y + (r.h - CLEAR) / 2.0,
        w: CLEAR,
        h: CLEAR,
    }
}

/// Where the text starts, and how wide it may be.
pub fn text_box(r: Rect) -> (f32, f32) {
    (r.x + LEFT, r.w - LEFT - CLEAR_RIGHT - CLEAR - 8.0)
}

/// The character boundary nearest to `x` (measured from the text's start).
pub fn index_at(comp: &Comp, text: &str, x: f32) -> usize {
    let st = text_style();
    let mut best = (0, x.abs());
    for (i, (at, _)) in text.char_indices().enumerate().skip(1) {
        let d = (comp.measure(&text[..at], st) - x).abs();
        if d < best.1 {
            best = (i, d);
        }
    }
    let d = (comp.measure(text, st) - x).abs();
    if d < best.1 {
        best = (text.chars().count(), d);
    }
    best.0
}

fn prefix(text: &str, chars: usize) -> &str {
    match text.char_indices().nth(chars) {
        Some((at, _)) => &text[..at],
        None => text,
    }
}

/// Draws the field's insides into `holder` (emptied first): the fill, the ring, the selection,
/// the text or the placeholder, the caret and the clear button. `r` is in the holder's space.
pub fn draw(
    comp: &Comp,
    holder: &ContainerVisual,
    r: Rect,
    text: &str,
    placeholder: &str,
    edit: Option<FieldEdit>,
    scale: f32,
) -> Result<()> {
    holder.Children()?.RemoveAll()?;
    let c = &comp.compositor;
    let shape = c.CreateShapeVisual()?;
    shape.SetSize(v2(r.w, r.h))?;
    let geometry = c.CreateRoundedRectangleGeometry()?;
    geometry.SetSize(v2(r.w, r.h))?;
    geometry.SetCornerRadius(v2(RADIUS, RADIUS))?;
    let sprite = c.CreateSpriteShapeWithGeometry(&geometry)?;
    sprite.SetFillBrush(&comp.brush(color("#FFFFFF", 0.16))?)?;
    if edit.is_some() {
        // Inset by half the stroke, so the ring stays inside the field.
        geometry.SetOffset(v2(1.0, 1.0))?;
        geometry.SetSize(v2(r.w - 2.0, r.h - 2.0))?;
        sprite.SetStrokeBrush(&comp.brush(color(ACCENT, 1.0))?)?;
        sprite.SetStrokeThickness(2.0)?;
    }
    shape.Shapes()?.Append(&sprite)?;
    put(holder, &shape, r.x, r.y)?;

    let (x, width) = text_box(r);
    let st = text_style();
    if let Some(e) = edit
        && e.caret != e.anchor
    {
        let (a, b) = (e.caret.min(e.anchor), e.caret.max(e.anchor));
        let from = comp.measure(prefix(text, a), st);
        let to = comp.measure(prefix(text, b), st);
        let band = c.CreateSpriteVisual()?;
        band.SetBrush(&comp.brush(color(ACCENT, 0.4))?)?;
        band.SetSize(v2((to - from).min(width - from), CARET_H + 2.0))?;
        put(holder, &band, x + from, r.y + (r.h - CARET_H - 2.0) / 2.0)?;
    }
    if text.is_empty() {
        let shown = comp.fit(placeholder, style(14.0, false, MUTED), width);
        let t = comp.text(&shown, style(14.0, false, MUTED), scale)?;
        put(holder, &t.visual, x, r.y + comp.center_top(&t, r.h))?;
    } else {
        let shown = comp.fit(text, st, width);
        let t = comp.text(&shown, st, scale)?;
        put(holder, &t.visual, x, r.y + comp.center_top(&t, r.h))?;
        let clear = clear_rect(r);
        let disc = c.CreateShapeVisual()?;
        disc.SetSize(v2(CLEAR, CLEAR))?;
        let circle = c.CreateEllipseGeometry()?;
        circle.SetCenter(v2(CLEAR / 2.0, CLEAR / 2.0))?;
        circle.SetRadius(v2(CLEAR / 2.0, CLEAR / 2.0))?;
        let fill = c.CreateSpriteShapeWithGeometry(&circle)?;
        fill.SetFillBrush(&comp.brush(color("#FFFFFF", 0.28))?)?;
        disc.Shapes()?.Append(&fill)?;
        put(holder, &disc, clear.x, clear.y)?;
        let cross = comp.glyph(Glyph::Close, 12.0, color("#000000", 1.0), scale)?;
        put(holder, &cross, clear.x + 4.0, clear.y + 4.0)?;
    }
    if let Some(e) = edit {
        let at = comp.measure(prefix(text, e.caret), st).min(width);
        let caret = c.CreateSpriteVisual()?;
        caret.SetBrush(&comp.brush(color(ACCENT, 1.0))?)?;
        caret.SetSize(v2(CARET_W, CARET_H))?;
        put(holder, &caret, x + at, r.y + (r.h - CARET_H) / 2.0)?;
        // Windows' caret blinks about twice a second; the compositor does it alone.
        comp.scalar_keys(
            &caret,
            "Opacity",
            &[
                (0.0, 1.0, super::super::comp::Motion::linear(0)),
                (0.5, 1.0, super::super::comp::Motion::linear(0)),
                (0.5001, 0.0, super::super::comp::Motion::linear(0)),
                (1.0, 0.0, super::super::comp::Motion::linear(0)),
            ],
            1060,
            0,
            None,
        )?;
    }
    Ok(())
}

fn put(holder: &ContainerVisual, visual: &impl Interface, x: f32, y: f32) -> Result<()> {
    let visual: Visual = visual.cast()?;
    visual.SetOffset(v3(x, y))?;
    holder.Children()?.InsertAtTop(&visual)
}
