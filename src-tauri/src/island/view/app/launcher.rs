//! The row of apps pulled up from the island (`Mode::Apps`): a colored tile per app that is on,
//! in the catalog's order, and a + last that opens the settings on the apps' section. More tiles
//! than fit scroll sideways: the strip glides under the wheel and follows a drag, and a thin bar
//! under it shows where the row is, for a moment at the opening and while it scrolls.

use super::super::super::comp::{Motion, color, v2, v3};
use super::super::super::glyph::Glyph;
use super::super::{Button, Content, Hit, MUTED, Model, Rect, Scene, TEXT, style};
use super::{KEY_PRESSED, Parts, key_look, layout::PAD};
use crate::{
    apps::{Icon, ui::Tone},
    lang::tr,
};
use windows::{
    UI::Composition::{ContainerVisual, Visual},
    core::{Interface, Result},
};

const TILE: f32 = 44.0;
const TILE_RADIUS: f32 = 12.0;
const TILE_ICON: f32 = 22.0;
const TILE_COLUMN: f32 = 68.0;
const TILE_GAP: f32 = 6.0;
const TILE_LABEL_GAP: f32 = 6.0;
const TILE_LABEL: f32 = 14.0;
const GLIDE: Motion = Motion::curve(220, 0.22, 1.0, 0.36, 1.0);
const BAR: f32 = 3.0;
/// Under the labels, in the row's bottom padding.
const BAR_BOTTOM: f32 = 5.0;
const BAR_COLOR: (&str, f32) = ("#FFFFFF", 1.0);
/// The share of the row's width the bar travels, centred.
const BAR_TRACK: f32 = 0.8;
/// The bar stays this long after the row opens or stops moving, then fades.
const BAR_STAYS_MS: u32 = 1500;
const BAR_FADE: Motion = Motion::linear(300);

/// The tiles' strip and where each tile's press lies before it is scrolled.
pub(in super::super) struct RowPart {
    strip: ContainerVisual,
    tiles: Vec<(Rect, Hit)>,
    /// How far the strip scrolls at most.
    most: f32,
    /// The bar and its width; `None` — all the tiles fit.
    bar: Option<(ContainerVisual, f32)>,
}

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
        Icon::Replay => (Glyph::InstantReplay, "#FF375F"),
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
        // Clipped at the island's edges: a tile past them peeks out, so the row says it goes on.
        let frame = self.comp.container()?;
        frame.SetSize(v2(content.width, content.height))?;
        frame.SetClip(&self.comp.compositor.CreateInsetClip()?)?;
        content.root.Children()?.InsertAtTop(&frame)?;
        let strip = self.comp.container()?;
        frame.Children()?.InsertAtTop(&strip)?;
        let mut places = Vec::new();
        for (i, tile) in tiles.iter().enumerate() {
            let (glyph, hex) = tile_look(tile.icon);
            let look = TileLook {
                glyph,
                fill: (color(hex, 1.0), color(hex, 0.82)),
                sign: color("#FFFFFF", 1.0),
            };
            places.push(self.tile(&strip, i, &tile.title, look, Hit::Launch(i), content, &mut presses)?);
        }
        let (base, hover, _, _) = key_look(Tone::Plain);
        let add = TileLook {
            glyph: Glyph::Plus,
            fill: (base, hover),
            sign: color(TEXT, 1.0),
        };
        let label = tr!("apps_row.add");
        places.push(self.tile(
            &strip,
            tiles.len(),
            &label,
            add,
            Hit::AddApps,
            content,
            &mut presses,
        )?);
        let end = PAD + places.len() as f32 * (TILE_COLUMN + TILE_GAP) - TILE_GAP + PAD;
        let most = (end - content.width).max(0.0);
        let bar = if most > 0.0 {
            let w = content.width * BAR_TRACK * content.width / end;
            let rect = Rect {
                x: 0.0,
                y: content.height - BAR_BOTTOM - BAR,
                w,
                h: BAR,
            };
            let (cell, _) =
                self.rounded_cell(&frame, rect, BAR / 2.0, color(BAR_COLOR.0, BAR_COLOR.1))?;
            Some((cell, w))
        } else {
            None
        };
        let mut parts = Parts::new();
        parts.presses = presses;
        parts.row = Some(RowPart {
            strip,
            tiles: places,
            most,
            bar,
        });
        content.app = Some(parts);
        let scroll = model.apps.as_ref().map_or(0.0, |a| a.row_scroll);
        self.place_row(content, scroll, false)?;
        Ok(())
    }

    /// How far the row scrolls at most; 0 — all of it fits.
    pub fn row_most(&self) -> f32 {
        self.content
            .as_ref()
            .and_then(|c| c.app.as_ref()?.row.as_ref())
            .map_or(0.0, |r| r.most)
    }

    /// Scrolls the row to `to` (kept within it), gliding or at once; the presses follow the
    /// tiles. Returns where it stands.
    pub fn scroll_row(&mut self, to: f32, glide: bool) -> Result<f32> {
        let Some(mut content) = self.content.take() else {
            return Ok(0.0);
        };
        let placed = self.place_row(&mut content, to, glide);
        self.content = Some(content);
        placed
    }

    fn place_row(&self, content: &mut Content, to: f32, glide: bool) -> Result<f32> {
        let Some(row) = content.app.as_ref().and_then(|a| a.row.as_ref()) else {
            return Ok(0.0);
        };
        let at = to.clamp(0.0, row.most);
        if glide {
            self.comp
                .animate_vector3(&row.strip, "Offset", v3(-at, 0.0), GLIDE)?;
        } else {
            self.comp.stop(&row.strip, "Offset")?;
            row.strip.SetOffset(v3(-at, 0.0))?;
        }
        if let Some((bar, w)) = &row.bar {
            let track = content.width * BAR_TRACK;
            let x = (content.width - track) / 2.0 + (track - w) * at / row.most;
            let y = content.height - BAR_BOTTOM - BAR;
            if glide {
                self.comp.animate_vector3(bar, "Offset", v3(x, y), GLIDE)?;
            } else {
                self.comp.stop(bar, "Offset")?;
                bar.SetOffset(v3(x, y))?;
            }
            // Shown at once, gone a while after the last move.
            self.comp.stop(bar, "Opacity")?;
            bar.SetOpacity(1.0)?;
            self.comp
                .animate_scalar_after(bar, "Opacity", 0.0, BAR_FADE, BAR_STAYS_MS)?;
        }
        for (rect, hit) in &row.tiles {
            let moved = Rect { x: rect.x - at, ..*rect };
            if let Some(h) = content.hits.iter_mut().find(|(_, h)| h == hit) {
                h.0 = moved;
            }
            if let Some(b) = content.buttons.iter_mut().find(|b| b.hit == *hit) {
                b.rect = Rect {
                    x: moved.x + (TILE_COLUMN - TILE) / 2.0,
                    y: PAD,
                    w: TILE,
                    h: TILE,
                };
            }
        }
        Ok(at)
    }

    /// `i` = the place in the row. Returns where its press lies, unscrolled.
    #[allow(clippy::too_many_arguments)]
    fn tile(
        &self,
        strip: &ContainerVisual,
        i: usize,
        title: &str,
        look: TileLook,
        hit: Hit,
        content: &mut Content,
        presses: &mut Vec<(Hit, Visual, f32)>,
    ) -> Result<(Rect, Hit)> {
        let x = PAD + i as f32 * (TILE_COLUMN + TILE_GAP);
        let rect = Rect {
            x: x + (TILE_COLUMN - TILE) / 2.0,
            y: PAD,
            w: TILE,
            h: TILE,
        };
        let square = self.rounded_cell(strip, rect, TILE_RADIUS, look.fill.0)?;
        let icon = self
            .comp
            .glyph(look.glyph, TILE_ICON, look.sign, self.scale)?;
        icon.SetOffset(v3((TILE - TILE_ICON) / 2.0, (TILE - TILE_ICON) / 2.0))?;
        square.0.Children()?.InsertAtTop(&icon)?;
        let st = style(11.0, false, MUTED);
        let label = self.comp.fit(title, st, TILE_COLUMN);
        let width = self.comp.measure(&label, st);
        self.label(
            strip,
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
        let place = Rect {
            x,
            y: PAD,
            w: TILE_COLUMN,
            h: TILE + TILE_LABEL_GAP + TILE_LABEL,
        };
        content.hits.push((place, hit.clone()));
        Ok((place, hit))
    }
}
