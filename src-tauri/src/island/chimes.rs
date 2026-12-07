//! A notice's sound waits for the notice to reach the screen. A feature gives the sound with the
//! notice (`chime_with`, before posting it); it plays when the notice first shows, so two notices
//! never sound over each other and one that never shows (gone stale, cut in on while waiting) stays
//! silent. A notice already on screen that gets new content sounds at once.

use super::App;
use crate::{apps::Ring, sound, stage::NoticeKind};

pub(super) enum NoticeSound {
    Cue(sound::Cue),
    Tone(String, sound::Kind),
    /// Loops until the notice is answered (`app_news.rs` stops it).
    Ring(Ring),
}

#[derive(Default)]
pub(super) struct Chimes {
    waiting: Vec<(NoticeKind, NoticeSound)>,
}

impl App {
    pub(super) fn chime_with(&mut self, kind: NoticeKind, chime: NoticeSound) {
        if self.stage.shown().notice.is_some_and(|n| n.kind == kind) {
            self.play_chime(chime);
            return;
        }
        self.chimes.waiting.retain(|(k, _)| *k != kind);
        self.chimes.waiting.push((kind, chime));
    }

    /// Call after the stage changes.
    pub(super) fn sync_chimes(&mut self) {
        let shown = self.stage.shown().notice.map(|n| n.kind);
        for kind in self.stage.take_appeared() {
            if Some(kind) != shown {
                continue;
            }
            if let Some(i) = self.chimes.waiting.iter().position(|(k, _)| *k == kind) {
                let (_, chime) = self.chimes.waiting.remove(i);
                self.play_chime(chime);
            }
        }
        let stage = &self.stage;
        self.chimes.waiting.retain(|(k, _)| stage.has(*k));
    }

    fn play_chime(&mut self, chime: NoticeSound) {
        let volume = self.settings.volume;
        match chime {
            NoticeSound::Cue(cue) => sound::cue(cue, volume),
            NoticeSound::Tone(tone, kind) => sound::play(&tone, kind, volume),
            NoticeSound::Ring(ring) => self.start_ring(ring),
        }
    }
}
