//! The row of apps scrolled sideways, once it has more tiles than fit (the look is
//! `view/app/launcher.rs`).
//!
//! 1. A sideways wheel (a touchpad's two fingers, a tilted wheel) glides the strip.
//! 2. A press on the row is an ordinary press at first: a click still opens the tile.
//! 3. A move mostly sideways, past a few pixels, makes it a drag: the press is let go (nothing
//!    opens) and the strip follows the cursor. An up or down move stays the pull that closes the
//!    row.

use super::{App, log};
use crate::stage::Sheet;
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;

/// A move this far, mostly sideways, starts the drag.
const START: f32 = 8.0;
/// A notch of the wheel (120) moves the strip about a tile.
const NOTCH: f32 = 74.0;

pub(super) struct RowScroll {
    from: (f32, f32),
    start: f32,
    dragging: bool,
}

impl App {
    fn row_shown(&self) -> bool {
        self.stage.shown().sheet == Some(Sheet::Apps)
            && !self.app_open()
            && self.scene.row_most() > 0.0
    }

    /// `true` — the wheel scrolled the row.
    pub(super) fn row_wheel(&mut self, delta: i32, horizontal: bool) -> bool {
        if !horizontal || !self.row_shown() {
            return false;
        }
        let to = self.apps.row_scroll + delta as f32 / 120.0 * NOTCH;
        self.row_to(to, true);
        true
    }

    pub(super) fn row_press(&mut self, x: f32, y: f32) {
        self.apps.row_drag = self.row_shown().then_some(RowScroll {
            from: (x, y),
            start: self.apps.row_scroll,
            dragging: false,
        });
    }

    /// `true` — the move is the drag's: nothing else is asked.
    pub(super) fn row_move(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = &mut self.apps.row_drag else {
            return false;
        };
        let (dx, dy) = (x - drag.from.0, y - drag.from.1);
        if !drag.dragging {
            if dy.abs() > START && dy.abs() >= dx.abs() {
                self.apps.row_drag = None;
                return false;
            }
            if dx.abs() <= START || dx.abs() < 2.0 * dy.abs() {
                return false;
            }
            drag.dragging = true;
            // The press turns into the drag: the tile under it must not open on the release.
            self.pointer.pressed = None;
            log(self.scene.set_pressed(None));
            let _ = self.pointer.gestures.cancel();
        }
        let to = drag.start - dx;
        self.row_to(to, false);
        true
    }

    fn row_to(&mut self, to: f32, glide: bool) {
        match self.scene.scroll_row(to, glide) {
            Ok(at) => self.apps.row_scroll = at,
            Err(e) => log(Err(e)),
        }
    }

    pub(super) fn row_cancel(&mut self) {
        self.apps.row_drag = None;
    }

    /// `true` — the release was the drag's.
    pub(super) fn row_release(&mut self) -> bool {
        let Some(drag) = self.apps.row_drag.take() else {
            return false;
        };
        if !drag.dragging {
            return false;
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        true
    }
}
