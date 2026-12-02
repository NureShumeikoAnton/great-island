//! The list of an app's page: its rows under a clip, scrolled by the wheel, with a hairline
//! between rows; a row that a drag takes away (`Node::Swipe`) slides over its trash. The drag
//! itself is `island/app_swipe.rs`.

use super::super::super::comp::{color, v2, v3};
use super::super::super::glyph::Glyph;
use super::super::{Content, Hit, MUTED, Rect, Scene, style};
use super::{
    BAD, LINE, PageModel, Parts,
    layout::{LIST_PAD, Laid, shifted},
};
use crate::apps::ui::{Action, Node};
use windows::{
    UI::Composition::{ContainerVisual, Visual},
    core::{Interface, Result},
};

/// How far the list's clip reaches past its rows on each side. The rows' container is moved
/// back by as much, wherever its offset is set: otherwise the rows stand left of the page.
const LIST_BLEED: f32 = 6.0;
/// A row dragged this share of its width to either side is taken away.
const SWIPE_COMMIT: f32 = 0.4;
const TRASH: f32 = 20.0;

pub(super) struct ListPart {
    inner: ContainerVisual,
    view: Rect,
    /// The rows' own height: how far it can scroll.
    content: f32,
    /// The rows' hits at no scroll.
    hits: Vec<(Rect, Hit)>,
    scroll: f32,
}

pub(super) struct SwipePart {
    row: Visual,
    trash: Visual,
    /// Where the row sits in the list's container, not dragged.
    home: (f32, f32),
    /// In the list's own space, from its top.
    rect: Rect,
    action: Action,
}

/// The part's rect and where it goes in `parent`, which sits at `origin` in the page.
fn placed(laid: &Laid, origin: (f32, f32)) -> (Rect, Rect) {
    let r = laid.rect;
    let local = Rect {
        x: r.x - origin.0,
        y: r.y - origin.1,
        ..r
    };
    (r, local)
}

impl Scene {
    pub(super) fn draw_swipe(
        &self,
        laid: &Laid,
        parent: &ContainerVisual,
        origin: (f32, f32),
        page: &PageModel,
        content: &mut Content,
        parts: &mut Parts,
    ) -> Result<()> {
        let Node::Swipe { action, .. } = laid.node else {
            return Ok(());
        };
        let (r, local) = placed(laid, origin);
        // The trash first, under the row: the row's drag uncovers it.
        let trash = self
            .comp
            .glyph(Glyph::Trash, TRASH, color(BAD, 1.0), self.scale)?;
        trash.SetOpacity(0.0)?;
        self.place(
            parent,
            &trash,
            local.x + r.w - TRASH - 4.0,
            local.y + (r.h - TRASH) / 2.0,
        )?;
        let row = self.comp.container()?;
        row.SetSize(v2(r.w, r.h))?;
        self.place(parent, &row, local.x, local.y)?;
        for part in &laid.parts {
            self.draw_laid(part, &row, (r.x, r.y), page, content, parts)?;
        }
        parts.swipes.push(SwipePart {
            row: row.cast()?,
            trash: trash.cast()?,
            home: (local.x, local.y),
            rect: r,
            action: *action,
        });
        Ok(())
    }

    pub(super) fn draw_list(
        &self,
        laid: &Laid,
        parent: &ContainerVisual,
        origin: (f32, f32),
        page: &PageModel,
        content: &mut Content,
        parts: &mut Parts,
    ) -> Result<()> {
        let Node::List { rows, empty } = laid.node else {
            return Ok(());
        };
        let (r, local) = placed(laid, origin);
        let view = self.comp.container()?;
        view.SetSize(v2(r.w + 2.0 * LIST_BLEED, r.h))?;
        view.SetClip(&self.comp.compositor.CreateInsetClip()?)?;
        // A little wider than the rows: a pressed row grows past its edge.
        self.place(parent, &view, local.x - LIST_BLEED, local.y)?;
        let inner = self.comp.container()?;
        inner.SetOffset(v3(LIST_BLEED, 0.0))?;
        view.Children()?.InsertAtTop(&inner)?;
        let hits_from = content.hits.len();
        let buttons_from = content.buttons.len();
        let mut bottom: f32 = 0.0;
        for (k, part) in laid.parts.iter().enumerate() {
            let shifted = shifted(part, r.x, 0.0);
            self.draw_laid(&shifted, &inner, (r.x, 0.0), page, content, parts)?;
            bottom = part.rect.y + part.rect.h + LIST_PAD;
            if k + 1 < laid.parts.len() {
                let rule = self.comp.compositor.CreateSpriteVisual()?;
                rule.SetBrush(&self.comp.brush(color(LINE.0, LINE.1))?)?;
                rule.SetSize(v2(r.w, 1.0 / self.scale))?;
                self.place(&inner, &rule, 0.0, bottom)?;
            }
        }
        if rows.is_empty() {
            let st = style(13.0, false, MUTED);
            let shown = self.comp.fit(empty, st, r.w);
            let t = self.comp.text(&shown, st, self.scale)?;
            self.place(
                &inner,
                &t.visual,
                (r.w - t.width) / 2.0,
                self.comp.center_top(&t, r.h),
            )?;
        }
        // Rows don't light up under the cursor: they are rows, not keys.
        content.buttons.truncate(buttons_from);
        let row_hits: Vec<(Rect, Hit)> = content
            .hits
            .split_off(hits_from)
            .into_iter()
            .map(|(rect, hit)| {
                (
                    Rect {
                        y: rect.y + r.y,
                        ..rect
                    },
                    hit,
                )
            })
            .collect();
        let mut list = ListPart {
            inner,
            view: r,
            content: bottom,
            hits: row_hits,
            scroll: 0.0,
        };
        list.scroll = page.scroll.clamp(0.0, list.most());
        list.inner.SetOffset(v3(LIST_BLEED, -list.scroll))?;
        visible_list_hits(&list, &mut content.hits);
        parts.list = Some(list);
        Ok(())
    }

    /// The list moved to `scroll` (as far as it goes), with the hits of the rows now in view.
    pub(super) fn scroll_list(
        &self,
        list: &mut ListPart,
        scroll: f32,
        hits: &mut Vec<(Rect, Hit)>,
    ) -> Result<()> {
        let scroll = scroll.clamp(0.0, list.most());
        if scroll == list.scroll {
            return Ok(());
        }
        list.scroll = scroll;
        list.inner.SetOffset(v3(LIST_BLEED, -scroll))?;
        let gone: Vec<Hit> = list.hits.iter().map(|(_, h)| h.clone()).collect();
        hits.retain(|(_, h)| !gone.contains(h));
        visible_list_hits(list, hits);
        Ok(())
    }

    /// How far the page's list can scroll, if the point is over it.
    pub fn list_under(&self, x: f32, y: f32) -> Option<f32> {
        let (parts, left) = self.page_parts()?;
        let list = parts.list.as_ref()?;
        list.view.contains(x - left, y).then(|| list.most())
    }

    /// The row of the list under the point that a drag can take away, by its place.
    pub fn swipe_under(&self, x: f32, y: f32) -> Option<usize> {
        let (parts, left) = self.page_parts()?;
        let list = parts.list.as_ref()?;
        if !list.view.contains(x - left, y) {
            return None;
        }
        parts.swipes.iter().position(|s| {
            Rect {
                y: s.rect.y + list.view.y - list.scroll,
                ..s.rect
            }
            .contains(x - left, y)
        })
    }

    /// `true` = let go here, the row goes.
    pub fn slide_row(&self, i: usize, dx: f32) -> Result<bool> {
        let Some(s) = self.page_parts().and_then(|(p, _)| p.swipes.get(i)) else {
            return Ok(false);
        };
        s.row.SetOffset(v3(s.home.0 + dx, s.home.1))?;
        let x = if dx < 0.0 {
            s.home.0 + s.rect.w - TRASH - 4.0
        } else {
            s.home.0 + 4.0
        };
        s.trash
            .SetOffset(v3(x, s.home.1 + (s.rect.h - TRASH) / 2.0))?;
        let commit = s.rect.w * SWIPE_COMMIT;
        s.trash.SetOpacity((dx.abs() / commit).min(1.0))?;
        Ok(dx.abs() >= commit)
    }

    pub fn settle_row(&self, i: usize) -> Result<()> {
        let Some(s) = self.page_parts().and_then(|(p, _)| p.swipes.get(i)) else {
            return Ok(());
        };
        self.comp.animate_vector3(
            &s.row,
            "Offset",
            v3(s.home.0, s.home.1),
            super::super::LATCH,
        )?;
        s.trash.SetOpacity(0.0)?;
        Ok(())
    }

    pub fn swipe_action(&self, i: usize) -> Option<Action> {
        self.page_parts()?.0.swipes.get(i).map(|s| s.action)
    }
}

impl ListPart {
    fn most(&self) -> f32 {
        (self.content - self.view.h).max(0.0)
    }
}

/// The list's hits that are in view at its scroll, cut to the view. They go before the page's
/// own, in their order: a row's switch is found before the row.
fn visible_list_hits(list: &ListPart, hits: &mut Vec<(Rect, Hit)>) {
    let view = list.view;
    let visible: Vec<(Rect, Hit)> = list
        .hits
        .iter()
        .filter_map(|(rect, hit)| {
            let top = (rect.y - list.scroll).max(view.y);
            let bottom = (rect.y - list.scroll + rect.h).min(view.y + view.h);
            (bottom > top).then(|| {
                (
                    Rect {
                        y: top,
                        h: bottom - top,
                        ..*rect
                    },
                    hit.clone(),
                )
            })
        })
        .collect();
    hits.splice(0..0, visible);
}
