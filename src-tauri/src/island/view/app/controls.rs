//! The recording panel's parts on an app's page: a large round switch with a ring that fills (how
//! much is gathered) and its two lines, a round key with a sign, a slider with a dot per step.
//! Their state changes in place: the disc lights up, the ring winds on and rewinds, the lines
//! change, the knob slides.

use super::super::super::comp::{Motion, Text, color, v2, v3};
use super::super::{
    Button, Content, Hit, LATCH, MUTED, Rect, Scene, TEXT,
    panel::{FILL, FILL_HOVER, SLIDE},
    style,
};
use super::{KEY_PRESSED, Parts, layout::TOGGLE};
use crate::apps::ui::{Action, State, Symbol};
use windows::{
    UI::Composition::{
        CompositionColorBrush, CompositionEllipseGeometry, CompositionRoundedRectangleGeometry,
        ContainerVisual, Visual,
    },
    core::{Interface, Result},
};

const RING: f32 = 3.0;
const DISC: f32 = 36.0;
const SIGN: f32 = 18.0;
/// Between the switch and its lines, and between the lines' letters.
const LINES_GAP: f32 = 12.0;
const LINE_GAP: f32 = 3.0;
const KNOB: f32 = 24.0;
const KNOB_INSET: f32 = 2.0;
const DOT: f32 = 4.0;
const WAITING: &str = "#3A3A3C";
const RING_TRACK: &str = "#2C2C2E";
/// The slider's part up to the knob: lighter than the island, darker than the knob.
const STEPS_FILL: (&str, f32) = ("#FFFFFF", 0.78);
const OFF_OPACITY: f32 = 0.35;
/// The ring while the switch is on but waits.
const PALE: f32 = 0.45;
/// The ring follows the buffer at the pace it is told (once a second); a save rewinds it.
const WIND: Motion = Motion::linear(900);
const REWIND: Motion = Motion::curve(460, 0.3, 0.0, 0.2, 1.0);
/// A drop of the ring this large is a save, not the buffer's step.
const REWOUND: f32 = 0.05;

fn title_style() -> super::super::super::comp::TextStyle {
    style(15.0, true, TEXT)
}

fn text_style() -> super::super::super::comp::TextStyle {
    style(12.0, false, MUTED)
}

pub(super) struct TogglePart {
    disc: CompositionColorBrush,
    track: CompositionColorBrush,
    ring: CompositionEllipseGeometry,
    ink: CompositionColorBrush,
    lit: Visual,
    dim: Visual,
    signs: ContainerVisual,
    fill: f32,
    title: Text,
    text: Text,
    /// The lines' box, in the parent's space.
    lines: Rect,
}

pub(super) struct RoundPart {
    cell: Visual,
}

pub(super) struct StepsPart {
    /// In the page's space: a press or the wheel over it picks the steps.
    pub(super) rect: Rect,
    steps: Vec<Action>,
    pub(super) chosen: usize,
    knob: Visual,
    fill: CompositionRoundedRectangleGeometry,
    dots: Vec<CompositionColorBrush>,
}

impl StepsPart {
    /// The wheel's (up, down): a longer step, a shorter one.
    pub(super) fn turns(&self) -> (Action, Action) {
        let last = self.steps.len().saturating_sub(1);
        (
            self.steps[(self.chosen + 1).min(last)],
            self.steps[self.chosen.saturating_sub(1)],
        )
    }

    /// The step nearest to `x` (the page's space), wherever the pointer is: a drag may leave the
    /// slider's height.
    pub(super) fn step_at(&self, x: f32) -> Action {
        let n = self.steps.len();
        let travel = self.rect.w - KNOB - 2.0 * KNOB_INSET;
        let along = (x - self.rect.x - KNOB_INSET - KNOB / 2.0) / travel.max(1.0);
        let i = (along * n.saturating_sub(1) as f32).round().clamp(0.0, (n - 1) as f32);
        self.steps[i as usize]
    }
}

fn disc_color(on: bool, busy: bool) -> windows::UI::Color {
    match (on, busy) {
        (true, true) => color(TEXT, 1.0),
        (true, false) => color(WAITING, 1.0),
        (false, _) => color(FILL, 1.0),
    }
}

fn track_color(on: bool) -> windows::UI::Color {
    color(if on { RING_TRACK } else { FILL }, 1.0)
}

fn ink_color(busy: bool, fill: f32) -> windows::UI::Color {
    // A ring with nothing in it would still show its round caps as a dot.
    let alpha = match (fill > 0.0, busy) {
        (false, _) => 0.0,
        (true, true) => 1.0,
        (true, false) => PALE,
    };
    color("#FFFFFF", alpha)
}

fn knob_x(i: usize, n: usize, w: f32) -> f32 {
    let travel = w - KNOB - 2.0 * KNOB_INSET;
    KNOB_INSET + travel * i as f32 / n.saturating_sub(1).max(1) as f32
}

fn dot_color(i: usize, chosen: usize) -> windows::UI::Color {
    if i <= chosen {
        color("#000000", 0.28)
    } else {
        color("#FFFFFF", 0.3)
    }
}

impl Scene {
    fn place_lines(&self, title: &mut Text, text: &mut Text, lines: Rect, said: (&str, &str)) -> Result<()> {
        let fitted = self.comp.fit(said.0, title_style(), lines.w);
        self.comp.set_text(title, &fitted, self.scale)?;
        let fitted = self.comp.fit(said.1, text_style(), lines.w);
        self.comp.set_text(text, &fitted, self.scale)?;
        let top = lines.y + self.comp.stack_top(title, text, LINE_GAP, lines.h);
        title
            .visual
            .SetOffset(v3(super::super::snap(lines.x, self.scale), super::super::snap(top, self.scale)))?;
        text.visual.SetOffset(v3(
            super::super::snap(lines.x, self.scale),
            super::super::snap(top + title.height + LINE_GAP, self.scale),
        ))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_toggle(
        &self,
        (said, symbol, on, busy, fill, action): ((&str, &str), Symbol, bool, bool, f32, Action),
        parent: &ContainerVisual,
        local: Rect,
        r: Rect,
        content: &mut Content,
        parts: &mut Parts,
    ) -> Result<()> {
        let d = TOGGLE;
        let cell = self.comp.container()?;
        cell.SetSize(v2(d, d))?;
        cell.SetCenterPoint(v3(d / 2.0, d / 2.0))?;
        self.place(parent, &cell, local.x, local.y)?;

        // Starts at 12 o'clock and goes clockwise, as the timers' rings.
        let ring = self.ring_of((track_color(on), ink_color(busy, fill)), d, RING)?;
        ring.arc.SetTrimEnd(fill)?;
        cell.Children()?.InsertAtTop(&ring.visual)?;

        let disc = self.comp.brush(disc_color(on, busy))?;
        let disc_shape = self.disc(DISC, &disc)?;
        disc_shape.SetOffset(v3((d - DISC) / 2.0, (d - DISC) / 2.0))?;
        cell.Children()?.InsertAtTop(&disc_shape)?;

        let signs = self.comp.container()?;
        signs.SetSize(v2(SIGN, SIGN))?;
        signs.SetCenterPoint(v3(SIGN / 2.0, SIGN / 2.0))?;
        signs.SetOffset(v3((d - SIGN) / 2.0, (d - SIGN) / 2.0))?;
        let glyph = super::super::live::glyph(symbol);
        let lit = self
            .comp
            .glyph(glyph, SIGN, color("#000000", 1.0), self.scale)?;
        let dim = self.comp.glyph(glyph, SIGN, color(MUTED, 1.0), self.scale)?;
        lit.SetOpacity(if busy { 1.0 } else { 0.0 })?;
        dim.SetOpacity(if busy { 0.0 } else { 1.0 })?;
        signs.Children()?.InsertAtTop(&lit)?;
        signs.Children()?.InsertAtTop(&dim)?;
        cell.Children()?.InsertAtTop(&signs)?;

        let lines = Rect {
            x: local.x + d + LINES_GAP,
            y: local.y,
            w: (r.w - d - LINES_GAP).max(0.0),
            h: d,
        };
        let mut title = self.comp.text("", title_style(), self.scale)?;
        let mut text = self.comp.text("", text_style(), self.scale)?;
        parent.Children()?.InsertAtTop(&title.visual)?;
        parent.Children()?.InsertAtTop(&text.visual)?;
        self.place_lines(&mut title, &mut text, lines, said)?;

        // The switch takes the press on its lines too: they say what it does.
        let hit = Hit::App(action);
        parts.presses.push((hit.clone(), cell.cast()?, KEY_PRESSED));
        content.hits.push((r, hit));
        parts.toggles.push(TogglePart {
            disc,
            track: ring.track,
            ring: ring.arc,
            ink: ring.ink,
            lit: lit.cast()?,
            dim: dim.cast()?,
            signs,
            fill,
            title,
            text,
            lines,
        });
        Ok(())
    }

    pub(super) fn update_toggle(
        &self,
        part: &mut TogglePart,
        (said, on, busy, fill): ((&str, &str), bool, bool, f32),
    ) -> Result<()> {
        self.comp.animate_color(&part.disc, disc_color(on, busy), LATCH)?;
        self.comp.animate_color(&part.track, track_color(on), LATCH)?;
        self.comp
            .animate_color(&part.ink, ink_color(busy, fill.max(part.fill)), LATCH)?;
        part.lit.SetOpacity(if busy { 1.0 } else { 0.0 })?;
        part.dim.SetOpacity(if busy { 0.0 } else { 1.0 })?;
        if fill + REWOUND < part.fill {
            self.comp.animate_scalar(&part.ring, "TrimEnd", fill, REWIND)?;
            self.comp.animate_scalar_from(
                &part.signs,
                "RotationAngleInDegrees",
                0.0,
                -360.0,
                REWIND,
            )?;
        } else if fill != part.fill {
            self.comp.animate_scalar(&part.ring, "TrimEnd", fill, WIND)?;
        }
        part.fill = fill;
        self.place_lines(&mut part.title, &mut part.text, part.lines, said)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_round(
        &self,
        (symbol, action, state): (Symbol, Action, State),
        parent: &ContainerVisual,
        local: Rect,
        r: Rect,
        content: &mut Content,
        parts: &mut Parts,
    ) -> Result<()> {
        let (base, hover) = (color(FILL, 1.0), color(FILL_HOVER, 1.0));
        let cell = self.rounded_cell(parent, local, r.h / 2.0, base)?;
        let sign = self.comp.glyph(
            super::super::live::glyph(symbol),
            SIGN,
            color(TEXT, 1.0),
            self.scale,
        )?;
        sign.SetOffset(v3((r.w - SIGN) / 2.0, (r.h - SIGN) / 2.0))?;
        cell.0.Children()?.InsertAtTop(&sign)?;
        cell.0
            .SetOpacity(if state == State::Off { OFF_OPACITY } else { 1.0 })?;
        // The key takes presses while it is off too: the app ignores them, and the page
        // isn't rebuilt when the key comes back.
        let hit = Hit::App(action);
        content.buttons.push(Button {
            fill: cell.1,
            rect: r,
            hit: hit.clone(),
            base,
            hover,
        });
        parts.presses.push((hit.clone(), cell.0.cast()?, KEY_PRESSED));
        content.hits.push((r, hit));
        parts.rounds.push(RoundPart {
            cell: cell.0.cast()?,
        });
        Ok(())
    }

    pub(super) fn update_round(&self, part: &RoundPart, state: State) -> Result<()> {
        let to = if state == State::Off { OFF_OPACITY } else { 1.0 };
        self.comp.animate_scalar(&part.cell, "Opacity", to, LATCH)
    }

    /// No hit of its own: a press and a drag are the input's (`steps_under`, `step_at`).
    pub(super) fn draw_steps(
        &self,
        (steps, chosen): (&[Action], usize),
        parent: &ContainerVisual,
        local: Rect,
        r: Rect,
        parts: &mut Parts,
    ) -> Result<()> {
        let c = &self.comp.compositor;
        let n = steps.len();
        let (track, _) = self.rounded_cell(parent, local, r.h / 2.0, color(FILL, 1.0))?;

        let shape = c.CreateShapeVisual()?;
        shape.SetSize(v2(r.w, r.h))?;
        let fill = c.CreateRoundedRectangleGeometry()?;
        fill.SetSize(v2(knob_x(chosen, n, r.w) + KNOB + KNOB_INSET, r.h))?;
        fill.SetCornerRadius(v2(r.h / 2.0, r.h / 2.0))?;
        let sprite = c.CreateSpriteShapeWithGeometry(&fill)?;
        sprite.SetFillBrush(&self.comp.brush(color(STEPS_FILL.0, STEPS_FILL.1))?)?;
        shape.Shapes()?.Append(&sprite)?;
        track.Children()?.InsertAtTop(&shape)?;

        let mut dots = Vec::with_capacity(n);
        for i in 0..n {
            let brush = self.comp.brush(dot_color(i, chosen))?;
            let dot = self.disc(DOT, &brush)?;
            dot.SetOffset(v3(
                knob_x(i, n, r.w) + (KNOB - DOT) / 2.0,
                (r.h - DOT) / 2.0,
            ))?;
            track.Children()?.InsertAtTop(&dot)?;
            dots.push(brush);
        }

        let knob = self.disc(KNOB, &self.comp.brush(color("#FFFFFF", 1.0))?)?;
        knob.SetOffset(v3(knob_x(chosen, n, r.w), (r.h - KNOB) / 2.0))?;
        track.Children()?.InsertAtTop(&knob)?;

        parts.steps.push(StepsPart {
            rect: r,
            steps: steps.to_vec(),
            chosen,
            knob: knob.cast()?,
            fill,
            dots,
        });
        Ok(())
    }

    pub(super) fn update_steps(&self, part: &mut StepsPart, chosen: usize) -> Result<()> {
        if part.chosen == chosen {
            return Ok(());
        }
        let (n, w, h) = (part.steps.len(), part.rect.w, part.rect.h);
        let x = knob_x(chosen, n, w);
        self.comp
            .animate_vector3(&part.knob, "Offset", v3(x, (h - KNOB) / 2.0), SLIDE)?;
        self.comp
            .animate_vector2(&part.fill, "Size", v2(x + KNOB + KNOB_INSET, h), SLIDE)?;
        for (i, dot) in part.dots.iter().enumerate() {
            self.comp.animate_color(dot, dot_color(i, chosen), SLIDE)?;
        }
        part.chosen = chosen;
        Ok(())
    }
}
