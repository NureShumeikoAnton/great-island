//! A notice taken away by the finger (a screenshot's or a recording's card): it follows it, held
//! back, and pales as it goes; let go far enough it flies off the way it went and the island moves
//! on, otherwise it comes back into place.

use super::super::comp::Motion;
use super::{Content, FADE_IN, FADE_OUT, Scene};
use windows::core::{HSTRING, Result};

const RETURN: Motion = Motion::curve(260, 0.22, 1.0, 0.36, 1.0);
/// Gathers speed as it leaves, the way a thrown card does.
const AWAY: Motion = Motion::curve(220, 0.4, 0.0, 1.0, 1.0);
/// At this distance it is as pale as it gets while still held.
const PALE_AT: f32 = 120.0;
const PALEST: f32 = 0.35;

fn set_slide(content: &Content, x: f32, y: f32) -> Result<()> {
    content.slide.InsertScalar(&HSTRING::from("X"), x)?;
    content.slide.InsertScalar(&HSTRING::from("Y"), y)
}

impl Scene {
    pub fn fling(&mut self, x: f32, y: f32) -> Result<()> {
        let Some(current) = &self.content else {
            return Ok(());
        };
        self.dragging = true;
        self.hovered = None;
        self.flung = (x, y);
        self.comp.stop(&current.slide, "X")?;
        self.comp.stop(&current.slide, "Y")?;
        set_slide(current, x, y)?;
        self.comp.stop(&current.root, "Opacity")?;
        let share = (x.hypot(y) / PALE_AT).min(1.0);
        current.root.SetOpacity(1.0 - (1.0 - PALEST) * share)
    }

    pub fn settle_fling(&mut self, away: bool) -> Result<()> {
        self.dragging = false;
        let (x, y) = std::mem::take(&mut self.flung);
        let Some(current) = &self.content else {
            return Ok(());
        };
        if away {
            let length = x.hypot(y).max(1.0);
            let reach = current.width.max(current.height);
            let (to_x, to_y) = (x / length * reach, y / length * reach);
            self.comp.animate_scalar(&current.slide, "X", to_x, AWAY)?;
            self.comp.animate_scalar(&current.slide, "Y", to_y, AWAY)?;
            self.comp
                .animate_scalar(&current.root, "Opacity", 0.0, FADE_OUT)
        } else {
            self.comp.animate_scalar(&current.slide, "X", 0.0, RETURN)?;
            self.comp.animate_scalar(&current.slide, "Y", 0.0, RETURN)?;
            self.comp
                .animate_scalar(&current.root, "Opacity", 1.0, FADE_IN)
        }
    }
}
