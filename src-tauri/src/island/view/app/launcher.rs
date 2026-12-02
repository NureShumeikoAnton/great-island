//! The row of apps pulled up from the island (`Mode::Apps`): a colored tile per app that is on,
//! in the catalog's order, and a + last that opens the settings on the apps' section.

use super::super::super::comp::color;
use super::super::super::comp::v3;
use super::super::super::glyph::Glyph;
use super::super::{Button, Content, Hit, MUTED, Model, Rect, Scene, TEXT, style};
use super::{KEY_PRESSED, Parts, key_look, layout::PAD};
use crate::{
    apps::{Icon, ui::Tone},
    lang::tr,
};
use windows::{
    UI::Composition::Visual,
    core::{Interface, Result},
};

const TILE: f32 = 44.0;
const TILE_RADIUS: f32 = 12.0;
const TILE_ICON: f32 = 22.0;
const TILE_COLUMN: f32 = 68.0;
const TILE_GAP: f32 = 6.0;
const TILE_LABEL_GAP: f32 = 6.0;
const TILE_LABEL: f32 = 14.0;

pub struct AppTile {
    pub title: String,
    pub icon: Icon,
}

struct TileLook {
    glyph: Glyph,
    /// At rest and under the cursor.
    fill: (windows::UI::Color, windows::UI::Color),
    sign: windows::UI::Color,
}

/// The glyph and the color of an app's tile, as the settings window colors its sections.
fn tile_look(icon: Icon) -> (Glyph, &'static str) {
    match icon {
        Icon::Calculator => (Glyph::Calculator, "#FF9F0A"),
        Icon::Siren => (Glyph::Siren, "#FF453A"),
        Icon::Clock => (Glyph::ClockFace, "#5E5CE6"),
    }
}

pub(super) fn row_size() -> (f32, f32) {
    (
        super::super::menu::WIDTH,
        2.0 * PAD + TILE + TILE_LABEL_GAP + TILE_LABEL,
    )
}

impl Scene {
    pub(in super::super) fn build_apps_row(
        &self,
        model: &Model,
        content: &mut Content,
    ) -> Result<()> {
        (content.width, content.height) = row_size();
        let mut presses = Vec::new();
        let tiles = model.apps.as_ref().map_or(&[][..], |a| a.tiles);
        for (i, tile) in tiles.iter().enumerate() {
            let (glyph, hex) = tile_look(tile.icon);
            let look = TileLook {
                glyph,
                fill: (color(hex, 1.0), color(hex, 0.82)),
                sign: color("#FFFFFF", 1.0),
            };
            self.tile(i, &tile.title, look, Hit::Launch(i), content, &mut presses)?;
        }
        let (base, hover, _, _) = key_look(Tone::Plain);
        let add = TileLook {
            glyph: Glyph::Plus,
            fill: (base, hover),
            sign: color(TEXT, 1.0),
        };
        let label = tr!("apps_row.add");
        self.tile(
            tiles.len(),
            &label,
            add,
            Hit::AddApps,
            content,
            &mut presses,
        )?;
        let mut parts = Parts::new();
        parts.presses = presses;
        content.app = Some(parts);
        Ok(())
    }

    /// `i` = the place in the row.
    fn tile(
        &self,
        i: usize,
        title: &str,
        look: TileLook,
        hit: Hit,
        content: &mut Content,
        presses: &mut Vec<(Hit, Visual, f32)>,
    ) -> Result<()> {
        let x = PAD + i as f32 * (TILE_COLUMN + TILE_GAP);
        let rect = Rect {
            x: x + (TILE_COLUMN - TILE) / 2.0,
            y: PAD,
            w: TILE,
            h: TILE,
        };
        let square = self.rounded_cell(&content.root, rect, TILE_RADIUS, look.fill.0)?;
        let icon = self
            .comp
            .glyph(look.glyph, TILE_ICON, look.sign, self.scale)?;
        icon.SetOffset(v3((TILE - TILE_ICON) / 2.0, (TILE - TILE_ICON) / 2.0))?;
        square.0.Children()?.InsertAtTop(&icon)?;
        let st = style(11.0, false, MUTED);
        let label = self.comp.fit(title, st, TILE_COLUMN);
        let width = self.comp.measure(&label, st);
        self.label(
            &content.root,
            &label,
            st,
            x + (TILE_COLUMN - width) / 2.0,
            PAD + TILE + TILE_LABEL_GAP,
        )?;
        content.buttons.push(Button {
            fill: square.1,
            rect,
            hit: hit.clone(),
            base: look.fill.0,
            hover: look.fill.1,
        });
        presses.push((hit.clone(), square.0.cast()?, KEY_PRESSED));
        content.hits.push((
            Rect {
                x,
                y: PAD,
                w: TILE_COLUMN,
                h: TILE + TILE_LABEL_GAP + TILE_LABEL,
            },
            hit,
        ));
        Ok(())
    }
}
