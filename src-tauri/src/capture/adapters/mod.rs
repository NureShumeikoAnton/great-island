//! The Windows side the captures share (the screenshot, the recording, the instant replay, the
//! text scanner): the clipboard, file names, free space, the screen and grabbing it, the sound
//! inputs; for a video, the screen's feed, scaling a frame and what the encoders share. What
//! only one of them needs stays in its own `adapters/`; the shell side of files (known folders,
//! opening, Explorer) is shared wider, in `crate::files`.

mod clipboard;
pub mod encode;
pub mod feed;
mod files;
mod grab;
pub mod graphics;
pub mod scale;
mod screen;
pub mod sound;
pub mod videos;

pub use crate::files::adapters::{known_folder, open, show_in_folder};
pub use clipboard::SystemClipboard;
pub use files::{free_name, free_space, free_stamped};
pub use grab::capture;
pub use screen::{hide_from_capture, now, screen_rect, wait_for_hiding, whole_monitor};
