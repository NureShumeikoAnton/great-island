//! The instant replay on Windows: the video card's encoder, Windows' AAC encoder, the ring's
//! files, writing a clip, the thread that runs them, and the program in front at a save. The island assembles them; the
//! capture, the sound inputs and the video's plan are `capture`'s. Also the test that runs the
//! engine alone on someone's computer and reports to the developer.

mod clip;
mod engine;
pub mod front;
pub mod probe;
mod sound;
mod store;
mod video;

pub use engine::{Engine, Event, Setup, Stats};
pub use store::default_dir;
