//! An app page's slider of steps held and dragged (`ui::Node::Steps`; the look is
//! `view/app/controls.rs`, the wheel over it `input.rs`).
//!
//! 1. A press on the slider picks the step nearest to it at once, and holds the slider.
//! 2. While held, the step follows the cursor sideways, wherever it is: each new step is a press
//!    of its action, so the app hears every step on the way.
//! 3. The release lets the slider go; the step stays.

use super::App;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};

impl App {
    /// `true` — the press was the slider's.
    pub(super) fn steps_press(&mut self, x: f32, y: f32) -> bool {
        if !self.app_open() || !self.scene.steps_under(x, y) {
            return false;
        }
        let Some(step) = self.scene.step_at(x) else {
            return false;
        };
        self.apps.stepping = Some(step);
        unsafe {
            SetCapture(self.island);
        }
        self.app_press(step);
        true
    }

    /// `true` — the move was the slider's.
    pub(super) fn steps_drag(&mut self, x: f32) -> bool {
        let Some(last) = self.apps.stepping else {
            return false;
        };
        if let Some(step) = self.scene.step_at(x).filter(|s| *s != last) {
            self.apps.stepping = Some(step);
            self.app_press(step);
        }
        true
    }

    /// `true` — the release was the slider's.
    pub(super) fn steps_release(&mut self) -> bool {
        if self.apps.stepping.take().is_none() {
            return false;
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        true
    }

    pub(super) fn steps_cancel(&mut self) {
        self.apps.stepping = None;
    }
}
