//! System state on the island:
//! - **indicator**: a short 30 px capsule for 2 s when sound or microphone was toggled not from the island
//!   (key, tray): the icon and what happened;
//! - **mode badges**: a small moon and cup in the collapsed island while Do Not Disturb and Keep awake are on,
//!   a circle with "!" while there is a problem not yet seen, a red battery with its
//!   percentage below 10% on battery, and an app's grey sign while something goes on in it.

use super::super::glyph::Glyph;
use super::system::{BADGE_BATTERY, Battery, Fx, battery_top, battery_width};
use super::{Content, MUTED, Scene, TEXT, menu, snap, style};
use crate::control::ControlId;
use crate::lang::tr;
use std::borrow::Cow;
use windows::{UI::Composition::ContainerVisual, core::Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    pub quiet: bool,
    pub awake: bool,
    pub problem: bool,
    /// The critical charge's percentage.
    pub battery: Option<u8>,
    /// The apps' signs while something goes on in them (an air raid alert, the replay), in the
    /// row's order, each with whether it is paler: the activity waits.
    pub apps: [Option<(crate::apps::Icon, bool)>; APP_BADGES],
}

/// The apps' signs on the collapsed island at most.
pub const APP_BADGES: usize = 3;

impl Modes {
    /// Each sign and whether it is paler.
    fn glyphs(self) -> impl Iterator<Item = (Glyph, bool)> {
        let apps = self.apps.into_iter().flatten().map(|(icon, dim)| {
            let glyph = match icon {
                crate::apps::Icon::Calculator => Glyph::Calculator,
                crate::apps::Icon::Siren => Glyph::Siren,
                crate::apps::Icon::Clock => Glyph::ClockFace,
                crate::apps::Icon::Replay => Glyph::InstantReplay,
            };
            (glyph, dim)
        });
        [
            self.problem.then_some((Glyph::Problem, false)),
            self.quiet.then_some((Glyph::Moon, false)),
            self.awake.then_some((Glyph::Coffee, false)),
        ]
        .into_iter()
        .flatten()
        .chain(apps)
    }
}

const BADGE: f32 = 12.0;
const DIM_BADGE: f32 = 0.45;
const BADGE_GAP: f32 = 5.0;
const BADGES_AFTER: f32 = 10.0;
const CRITICAL: &str = "#FF453A";
const PERCENT_GAP: f32 = 4.0;

fn glyphs_width(modes: Modes) -> f32 {
    let n = modes.glyphs().count() as f32;
    if n == 0.0 {
        0.0
    } else {
        n * BADGE + (n - 1.0) * BADGE_GAP + BADGES_AFTER
    }
}

fn percent_style() -> super::super::comp::TextStyle {
    super::super::comp::TextStyle {
        tabular: true,
        ..style(12.0, true, CRITICAL)
    }
}

const INDICATOR_ICON: f32 = 16.0;
const INDICATOR_LEFT: f32 = 12.0;
const INDICATOR_GAP: f32 = 8.0;
const INDICATOR_RIGHT: f32 = 14.0;

fn indicator_text(id: ControlId, off: bool) -> (Cow<'static, str>, Glyph) {
    match (id, off) {
        (ControlId::Microphone, true) => (tr!("status.microphone_off"), Glyph::MicrophoneOff),
        (ControlId::Microphone, false) => (tr!("status.microphone_on"), Glyph::Microphone),
        (_, true) => (tr!("status.muted"), Glyph::Muted),
        (_, false) => (tr!("status.sound_on"), Glyph::Volume),
    }
}

impl Scene {
    pub(super) fn badges_width(&self, modes: Modes) -> f32 {
        glyphs_width(modes) + modes.battery.map_or(0.0, |p| self.battery_badge_width(p))
    }

    fn battery_badge_width(&self, percent: u8) -> f32 {
        battery_width(BADGE_BATTERY, false)
            + PERCENT_GAP
            + self.comp.measure(&format!("{percent}%"), percent_style())
            + BADGES_AFTER
    }

    pub(super) fn badges(&self, root: &ContainerVisual, x: f32, modes: Modes) -> Result<()> {
        let mut x = x;
        if let Some(percent) = modes.battery {
            let battery = Battery {
                percent,
                hex: CRITICAL,
                fx: Fx::Still,
                plus: false,
            };
            let at = (x, battery_top(BADGE_BATTERY, 15.0));
            self.battery(root, at, BADGE_BATTERY, battery, false)?;
            let label = self
                .comp
                .text(&format!("{percent}%"), percent_style(), self.scale)?;
            let text_x = x + battery_width(BADGE_BATTERY, false) + PERCENT_GAP;
            self.place(
                root,
                &label.visual,
                text_x,
                self.comp.center_top(&label, 30.0),
            )?;
            x += self.battery_badge_width(percent);
        }
        for (i, (glyph, dim)) in modes.glyphs().enumerate() {
            let alpha = if dim { DIM_BADGE } else { 1.0 };
            let icon = self
                .comp
                .glyph(glyph, BADGE, super::color(MUTED, alpha), self.scale)?;
            self.place(
                root,
                &icon,
                x + i as f32 * (BADGE + BADGE_GAP),
                (30.0 - BADGE) / 2.0,
            )?;
        }
        Ok(())
    }

    pub(super) fn indicator_width(&self, id: ControlId, off: bool) -> f32 {
        let (text, _) = indicator_text(id, off);
        INDICATOR_LEFT
            + INDICATOR_ICON
            + INDICATOR_GAP
            + self.comp.measure(&text, style(13.0, true, TEXT))
            + INDICATOR_RIGHT
    }

    pub(super) fn build_indicator(
        &self,
        id: ControlId,
        off: bool,
        content: &mut Content,
    ) -> Result<()> {
        let root = content.root.clone();
        content.width = self.indicator_width(id, off).round();
        content.height = 30.0;
        let (text, glyph) = indicator_text(id, off);
        let tint = if off { menu::MUTE_ICON } else { TEXT };
        let icon = self
            .comp
            .glyph(glyph, INDICATOR_ICON, super::color(tint, 1.0), self.scale)?;
        self.place(&root, &icon, INDICATOR_LEFT, (30.0 - INDICATOR_ICON) / 2.0)?;
        let label = self.comp.text(&text, style(13.0, true, TEXT), self.scale)?;
        let x = INDICATOR_LEFT + INDICATOR_ICON + INDICATOR_GAP;
        self.place(&root, &label.visual, x, 0.0)?;
        label.visual.SetOffset(super::v3(
            snap(x, self.scale),
            snap(self.comp.center_top(&label, 30.0), self.scale),
        ))?;
        Ok(())
    }

    pub(super) fn discarded_width(&self) -> f32 {
        INDICATOR_LEFT
            + INDICATOR_ICON
            + INDICATOR_GAP
            + self.comp.measure(&discarded(), style(13.0, true, TEXT))
            + INDICATOR_RIGHT
    }

    pub(super) fn build_discarded(&self, content: &mut Content) -> Result<()> {
        let root = content.root.clone();
        content.width = self.discarded_width().round();
        content.height = 30.0;
        let icon = self.comp.glyph(
            Glyph::Trash,
            INDICATOR_ICON,
            super::color(MUTED, 1.0),
            self.scale,
        )?;
        self.place(&root, &icon, INDICATOR_LEFT, (30.0 - INDICATOR_ICON) / 2.0)?;
        let label = self
            .comp
            .text(&discarded(), style(13.0, true, TEXT), self.scale)?;
        let x = INDICATOR_LEFT + INDICATOR_ICON + INDICATOR_GAP;
        self.place(&root, &label.visual, x, 0.0)?;
        label.visual.SetOffset(super::v3(
            snap(x, self.scale),
            snap(self.comp.center_top(&label, 30.0), self.scale),
        ))?;
        Ok(())
    }
}

fn discarded() -> Cow<'static, str> {
    tr!("status.recording_deleted")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_take_room_only_when_on() {
        assert_eq!(glyphs_width(Modes::default()), 0.0);
        let both = Modes {
            quiet: true,
            awake: true,
            ..Modes::default()
        };
        assert_eq!(glyphs_width(both), 12.0 * 2.0 + 5.0 + 10.0);
    }
}
