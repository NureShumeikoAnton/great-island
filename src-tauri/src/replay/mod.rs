//! Instant replay: the last minutes of the screen kept on disk while the mode is on, saved as a
//! video by a key. Everything that does not need Windows.
//!
//! - [`ring`] — what is kept and where a saved clip starts and ends: a save takes only what came
//!   after the previous one, and two saves in a row join without a gap;
//! - [`front`] — the fullscreen program in front, named for the clip;
//! - [`annexb`] — the stream's parameter sets, for the MP4's header;
//! - [`LENGTHS`] — the lengths the user picks from, and what each costs on disk;
//! - [`Target`] — where a saved clip goes and what it is called, by the program in front.
//!
//! The picture, the sound and the quality are the recording's: `capture` has what both use.
//! The Windows side (the encoders, the ring's files, writing the clip, the thread) is in
//! `adapters/`.

pub mod adapters;
pub mod annexb;
pub mod front;
pub mod ring;

use crate::{capture::Stamp, lang::tr};
use std::path::{Path, PathBuf};

/// Seconds, the slider's steps.
pub const LENGTHS: [u32; 7] = [30, 60, 120, 180, 300, 600, 900];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// On, or the same mode with new terms: the ring keeps what it has.
    Run(Terms),
    Stop,
    Save(Target),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    /// Empty — Windows' clips folder.
    pub dir: String,
    /// A folder for each program, and one for the clips with none in front.
    pub by_app: bool,
}

impl Target {
    /// The clip's folder under `base` and its file name. `app` — the fullscreen program in front
    /// at the save, as `capture::front` names it.
    pub fn place(&self, base: &Path, app: Option<&str>, stamp: &Stamp) -> (PathBuf, String) {
        let stem = match app {
            Some(app) => stamp.named(app),
            None => stamp.named(&tr!("file.replay")),
        };
        let dir = match (self.by_app, app) {
            (false, _) => base.to_path_buf(),
            (true, Some(app)) => base.join(app),
            (true, None) => base.join(&*tr!("folder.desktop")),
        };
        (dir, stem)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terms {
    /// Seconds kept.
    pub length: u32,
    pub fullscreen_only: bool,
    pub saver_pauses: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    /// Recorded time the ring holds since the last save, ms.
    pub held_ms: u64,
    pub per_minute_mb: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Off,
    Running,
    /// The ring keeps what it has and doesn't fill.
    Waiting(Wait),
    /// It couldn't start or stopped by itself; the island has said why.
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Saver,
    Fullscreen,
    /// A screen recording runs: the ring starts over after it.
    Recording,
}

/// About how many megabytes the ring takes on disk at `length` seconds, for the recording's
/// weight of a minute.
pub fn megabytes(length: u32, per_minute: u32) -> u32 {
    (u64::from(length) * u64::from(per_minute)).div_ceil(60) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{self, Lang};

    const STAMP: Stamp = Stamp {
        year: 2026,
        month: 12,
        day: 7,
        hour: 14,
        minute: 30,
        second: 0,
    };

    #[test]
    fn a_clip_is_named_and_filed_by_the_program_in_front() {
        lang::with(Lang::Ru, || {
            let base = Path::new("C:/Clips");
            let split = Target {
                dir: String::new(),
                by_app: true,
            };
            assert_eq!(
                split.place(base, Some("Cyberpunk 2077"), &STAMP),
                (
                    base.join("Cyberpunk 2077"),
                    "Cyberpunk_2077_2026-12-07_143000".to_string()
                )
            );
            assert_eq!(
                split.place(base, None, &STAMP),
                (base.join("Desktop"), "Повтор_2026-12-07_143000".to_string())
            );
            let flat = Target {
                by_app: false,
                ..split
            };
            assert_eq!(
                flat.place(base, Some("Cyberpunk 2077"), &STAMP).0,
                base.to_path_buf()
            );
        });
    }

    #[test]
    fn the_cost_follows_the_length() {
        assert_eq!(megabytes(30, 9), 5);
        assert_eq!(megabytes(120, 9), 18);
        assert_eq!(megabytes(900, 9), 135);
        assert!(LENGTHS.windows(2).all(|w| w[0] < w[1]));
    }
}
