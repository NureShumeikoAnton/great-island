//! Typing into a field of an app's page (`ui::Node::Field`; the look is `view/field.rs`).
//!
//! 1. A press on a field gives it the keyboard and puts the caret where it was pressed; a drag
//!    selects, a double press selects the word. A press anywhere else on the page takes the
//!    keyboard from the field.
//! 2. The island edits the text itself: characters in any layout, Backspace and Delete, the
//!    arrows, Home and End (with Shift to select), Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V. Every change
//!    goes to the app as `Event::Edited`, and the field shows what the app gives back.
//! 3. Enter goes to the app as a key; Esc is the page's back. The × at the field's end clears
//!    it. The text never passes the field's `max` characters: a paste is cut there.

use super::{App, view::FieldEdit};
use crate::{
    apps::{
        Event,
        ui::{Action, Node},
    },
    capture::adapters::SystemClipboard,
    fault::{Fault, What},
};
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        GetDoubleClickTime, GetKeyState, VK_A, VK_C, VK_CONTROL, VK_END, VK_HOME, VK_LEFT,
        VK_RIGHT, VK_SHIFT, VK_V, VK_X,
    },
    WindowsAndMessaging::GetMessageTime,
};

/// The last press on a field, to tell a double press: when, which field, where.
#[derive(Default)]
pub(super) struct Presses {
    last: Option<(i32, Action, usize)>,
    pub(super) selecting: bool,
}

fn find_field(node: &Node, action: Action) -> Option<(&str, u16)> {
    match node {
        Node::Field {
            text,
            action: a,
            max,
            ..
        } if *a == action => Some((text, *max)),
        Node::Column(children)
        | Node::Row(children)
        | Node::Grid {
            cells: children, ..
        }
        | Node::List { rows: children, .. } => children.iter().find_map(|c| find_field(c, action)),
        Node::Tap { child, .. } => find_field(child, action),
        _ => None,
    }
}

fn byte_at(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(i, _)| i)
}

/// The word around `at` (characters): letters and digits, or one other character.
fn word(text: &str, at: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let is_word = |c: char| c.is_alphanumeric();
    if chars.is_empty() {
        return (0, 0);
    }
    let at = at.min(chars.len() - 1);
    if !is_word(chars[at]) {
        return (at, at + 1);
    }
    let start = (0..at)
        .rev()
        .take_while(|&i| is_word(chars[i]))
        .last()
        .unwrap_or(at);
    let end = (at..chars.len())
        .take_while(|&i| is_word(chars[i]))
        .last()
        .unwrap_or(at)
        + 1;
    (start, end)
}

/// The text with `edit`'s selection replaced by `insert`, cut to `max` characters, and the
/// caret after what went in.
pub(super) fn replaced(text: &str, edit: FieldEdit, insert: &str, max: u16) -> (String, usize) {
    let (a, b) = (edit.caret.min(edit.anchor), edit.caret.max(edit.anchor));
    let kept = text.chars().count() - (b - a);
    let room = usize::from(max).saturating_sub(kept);
    let insert: String = insert
        .chars()
        .filter(|c| !c.is_control())
        .take(room)
        .collect();
    let mut out = String::with_capacity(text.len() + insert.len());
    out.push_str(&text[..byte_at(text, a)]);
    out.push_str(&insert);
    out.push_str(&text[byte_at(text, b)..]);
    (out, a + insert.chars().count())
}

impl App {
    fn field(&self, action: Action) -> Option<(String, u16)> {
        let page = self.open_page()?;
        find_field(&page.body, action).map(|(t, m)| (t.to_string(), m))
    }

    pub(super) fn field_press(&mut self, action: Action, x: f32) {
        let Some((text, _)) = self.field(action) else {
            return;
        };
        let caret = self.scene.field_index(action, x).unwrap_or(0);
        let time = unsafe { GetMessageTime() };
        let double = self.apps.presses.last.is_some_and(|(t, a, c)| {
            a == action
                && c == caret
                && time.wrapping_sub(t) as u32 <= unsafe { GetDoubleClickTime() }
        });
        self.apps.presses.last = Some((time, action, caret));
        self.apps.edit = Some(if double {
            let (start, end) = word(&text, caret);
            FieldEdit {
                action,
                caret: end,
                anchor: start,
            }
        } else {
            FieldEdit {
                action,
                caret,
                anchor: caret,
            }
        });
        self.apps.presses.selecting = !double;
        self.render();
    }

    /// The pointer moves with the button down after a press on a field: the selection follows.
    pub(super) fn field_drag(&mut self, x: f32) {
        let Some(edit) = self.apps.edit else {
            return;
        };
        if let Some(caret) = self.scene.field_index(edit.action, x)
            && caret != edit.caret
        {
            self.apps.edit = Some(FieldEdit { caret, ..edit });
            self.render();
        }
    }

    pub(super) fn field_clear(&mut self, action: Action) {
        self.apps.edit = Some(FieldEdit {
            action,
            caret: 0,
            anchor: 0,
        });
        self.commit(action, String::new(), 0);
    }

    /// A press elsewhere on the page: the field lets the keyboard go.
    pub(super) fn leave_field(&mut self) {
        if self.apps.edit.take().is_some() {
            self.render();
        }
    }

    /// WM_KEYDOWN while a field has the keyboard; `true` — the field took the key.
    pub(super) fn field_key(&mut self, key: u16) -> bool {
        let Some(edit) = self.apps.edit else {
            return false;
        };
        let Some((text, max)) = self.field(edit.action) else {
            self.apps.edit = None;
            return false;
        };
        let down = |vk: u16| unsafe { GetKeyState(i32::from(vk)) } < 0;
        let (ctrl, shift) = (down(VK_CONTROL.0), down(VK_SHIFT.0));
        let len = text.chars().count();
        let moved = |caret: usize| FieldEdit {
            caret,
            anchor: if shift { edit.anchor } else { caret },
            ..edit
        };
        let (a, b) = (edit.caret.min(edit.anchor), edit.caret.max(edit.anchor));
        let selected = || text.chars().skip(a).take(b - a).collect::<String>();
        match key {
            k if k == VK_LEFT.0 => {
                let to = if !shift && a != b {
                    a
                } else {
                    edit.caret.saturating_sub(1)
                };
                self.apps.edit = Some(moved(to));
            }
            k if k == VK_RIGHT.0 => {
                let to = if !shift && a != b {
                    b
                } else {
                    (edit.caret + 1).min(len)
                };
                self.apps.edit = Some(moved(to));
            }
            k if k == VK_HOME.0 => self.apps.edit = Some(moved(0)),
            k if k == VK_END.0 => self.apps.edit = Some(moved(len)),
            k if k == VK_A.0 && ctrl => {
                self.apps.edit = Some(FieldEdit {
                    caret: len,
                    anchor: 0,
                    ..edit
                });
            }
            k if (k == VK_C.0 || k == VK_X.0) && ctrl => {
                if a == b {
                    return true;
                }
                if let Err(failed) = SystemClipboard::new(self.island).put_text(&selected()) {
                    self.report(Fault::new(What::Copy, failed));
                    return true;
                }
                if k == VK_X.0 {
                    let (out, caret) = replaced(&text, edit, "", max);
                    self.commit(edit.action, out, caret);
                    return true;
                }
            }
            k if k == VK_V.0 && ctrl => {
                // A failed read pastes nothing: the press has no answer to give.
                let pasted = SystemClipboard::new(self.island).text().unwrap_or_default();
                let line = pasted.lines().next().unwrap_or_default().to_string();
                let (out, caret) = replaced(&text, edit, &line, max);
                self.commit(edit.action, out, caret);
                return true;
            }
            k if k == windows::Win32::UI::Input::KeyboardAndMouse::VK_BACK.0 => {
                let edit = if a == b && a > 0 {
                    FieldEdit {
                        anchor: a - 1,
                        ..edit
                    }
                } else {
                    edit
                };
                let (out, caret) = replaced(&text, edit, "", max);
                self.commit(edit.action, out, caret);
                return true;
            }
            k if k == windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE.0 => {
                let edit = if a == b && b < len {
                    FieldEdit {
                        caret: a,
                        anchor: b + 1,
                        ..edit
                    }
                } else {
                    edit
                };
                let (out, caret) = replaced(&text, edit, "", max);
                self.commit(edit.action, out, caret);
                return true;
            }
            _ => return false,
        }
        self.render();
        true
    }

    /// WM_CHAR while a field has the keyboard; `true` — it went into the field.
    pub(super) fn field_char(&mut self, c: char) -> bool {
        let Some(edit) = self.apps.edit else {
            return false;
        };
        let Some((text, max)) = self.field(edit.action) else {
            return false;
        };
        let (out, caret) = replaced(&text, edit, &c.to_string(), max);
        if out != text {
            self.commit(edit.action, out, caret);
        }
        true
    }

    fn commit(&mut self, action: Action, text: String, caret: usize) {
        self.apps.edit = Some(FieldEdit {
            action,
            caret,
            anchor: caret,
        });
        if let Some(i) = self.apps.open {
            self.app_event(i, Event::Edited { action, text });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(caret: usize, anchor: usize) -> FieldEdit {
        FieldEdit {
            action: Action(1),
            caret,
            anchor,
        }
    }

    #[test]
    fn typing_replaces_the_selection_and_moves_the_caret() {
        assert_eq!(replaced("Подъём", at(6, 6), "!", 40), ("Подъём!".into(), 7));
        assert_eq!(replaced("Подъём", at(0, 3), "Вс", 40), ("Всъём".into(), 2));
        assert_eq!(replaced("ab", at(1, 1), "\u{7}x", 40), ("axb".into(), 2));
    }

    #[test]
    fn a_paste_is_cut_at_the_field_s_limit() {
        assert_eq!(replaced("abc", at(3, 3), "defgh", 5), ("abcde".into(), 5));
        assert_eq!(replaced("abc", at(0, 3), "defgh", 4), ("defg".into(), 4));
    }

    #[test]
    fn a_double_press_takes_the_word() {
        assert_eq!(word("Созвон с командой", 3), (0, 6));
        assert_eq!(word("Созвон с командой", 6), (6, 7), "the space alone");
        assert_eq!(word("Созвон с командой", 17), (9, 17));
    }
}
