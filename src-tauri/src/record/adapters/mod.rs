//! Recording on Windows: the engine, the file's encoder, the dissolve. The island assembles
//! them; the capture, the sound inputs, scaling and the videos' folder are `capture`'s.
//! Also what the pre-start panel needs from Windows: the microphones and a meter.

mod encoder;
mod engine;
mod fade;
mod microphones;

pub use engine::{Ending, Engine, Event, Setup, rescue};
pub use microphones::{Hearing, Meter, microphones};
