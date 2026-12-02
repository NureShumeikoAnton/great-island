//! Taking a row of an app's list away by a drag (`ui::Node::Swipe`; the look is in
//! `view/app.rs`).
//!
//! 1. A press on such a row is an ordinary press at first: a click still opens the row.
//! 2. A move mostly sideways, past a few pixels, makes it a drag: the press is let go (nothing
//!    opens), the row follows the cursor either way and the trash comes out on the side it uncovers. A move
//!    mostly up or down leaves the row alone.
//! 3. Let go past the trash's full color (`SWIPE_COMMIT` of the width in `view/app/list.rs`): the app hears
//!    the row's action and the row is gone. Short of it, the row slides back.

use super::{App, log};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;

/// A move this far, mostly sideways, starts the drag.
const START: f32 = 8.0;

pub(super) struct SwipeDrag {
    row: usize,
    from: (f32, f32),
    dragging: bool,
}

impl App {
    pub(super) fn swipe_press(&mut self, x: f32, y: f32) {
        self.apps.swipe = self.scene.swipe_under(x, y).map(|row| SwipeDrag {
            row,
            from: (x, y),
            dragging: false,
        });
    }

    /// `true` — the move is the drag's: nothing else is asked.
    pub(super) fn swipe_move(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = &mut self.apps.swipe else {
            return false;
        };
        let (dx, dy) = (x - drag.from.0, y - drag.from.1);
        if !drag.dragging {
            if dy.abs() > START && dy.abs() >= dx.abs() {
                self.apps.swipe = None;
                return false;
            }
            if dx.abs() <= START || dx.abs() < 2.0 * dy.abs() {
                return false;
            }
            drag.dragging = true;
            // The press turns into the drag: what it pressed must not open on the release.
            self.pointer.pressed = None;
            log(self.scene.set_pressed(None));
            let _ = self.pointer.gestures.cancel();
        }
        let row = drag.row;
        log(self.scene.slide_row(row, dx).map(|_| ()));
        true
    }

    /// `true` — the release was the drag's.
    pub(super) fn swipe_release(&mut self, x: f32) -> bool {
        let Some(drag) = self.apps.swipe.take() else {
            return false;
        };
        if !drag.dragging {
            return false;
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        match self.scene.slide_row(drag.row, x - drag.from.0) {
            Ok(true) => {
                if let Some(action) = self.scene.swipe_action(drag.row) {
                    self.app_press(action);
                }
            }
            _ => log(self.scene.settle_row(drag.row)),
        }
        true
    }

    /// The mouse was taken away mid-drag: the row goes back.
    pub(super) fn swipe_cancel(&mut self) {
        if let Some(drag) = self.apps.swipe.take()
            && drag.dragging
        {
            log(self.scene.settle_row(drag.row));
        }
    }
}
