//! Screen recording: everything that does not need Windows.
//!
//! - [`choice`] — what the next recording will be like (the pre-start panel), [`panel`] — what
//!   a press in that panel does, [`meter`] — the bars of the microphone it listens to;
//! - [`Fade`] — the dissolve after a pause;
//!
//! What to record (`Source`), the video's plan, its pacing and clock, the sound and the status
//! of the file come from `capture`: the screenshot and the instant replay use the same. The
//! Windows side (the file's encoder, the dissolve, files) lives in `adapters/`.

pub mod adapters;
pub mod choice;
pub mod meter;
pub mod panel;

use crate::{capture::Stamp, lang::tr};

pub const FADE_MS: u64 = 400;

#[derive(Clone, Copy, Debug)]
pub struct Fade {
    start: u64,
    length: u64,
}

impl Fade {
    pub fn new(start: u64, length: u64) -> Self {
        Self {
            start,
            length: length.max(1),
        }
    }

    /// How much of the old picture still shows at `now`: from 1 down to 0, eased at
    /// both ends. `None` — the dissolve is over.
    pub fn old(&self, now: u64) -> Option<f32> {
        let t = now.saturating_sub(self.start) as f32 / self.length as f32;
        (t < 1.0).then_some(1.0 - t * t * (3.0 - 2.0 * t))
    }
}

/// A stem like the screenshots' names: prefix, date and time ("<prefix>_2026-11-12_201530").
pub fn file_stem(stamp: &Stamp) -> String {
    stamp.named(&tr!("file.recording"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_goes_from_the_old_picture_to_the_new() {
        let fade = Fade::new(1000, 400);
        assert_eq!(fade.old(1000), Some(1.0));
        assert_eq!(fade.old(1200), Some(0.5));
        let late = fade.old(1350).expect("still fading");
        assert!(late > 0.0 && late < 0.1);
        assert_eq!(fade.old(1400), None);
        assert_eq!(fade.old(5000), None);
    }

    #[test]
    fn stem_is_like_screenshots() {
        let stamp = Stamp {
            year: 2026,
            month: 11,
            day: 2,
            hour: 9,
            minute: 5,
            second: 7,
        };
        crate::lang::with(crate::lang::Lang::Ru, || {
            assert_eq!(file_stem(&stamp), "Запись_экрана_2026-11-02_090507");
        });
        crate::lang::with(crate::lang::Lang::En, || {
            assert_eq!(file_stem(&stamp), "Screen_recording_2026-11-02_090507");
        });
    }

}
