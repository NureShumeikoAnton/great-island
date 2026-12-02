//! The ring of encoded packets: what is kept, and where a saved clip starts and ends.
//!
//! Packets come in recorded time (pauses cut out), each with the place of its bytes on disk.
//! The ring keeps the chosen length and a little more, from a keyframe on.
//!
//! A save never repeats what an earlier save took and leaves no gap after it. The press asks
//! for a keyframe; the clip ends just before it and the next clip may start on it. The clip
//! closes once the sound has caught up with that keyframe: sound packets arrive later than
//! the picture.

use crate::capture::video::SECOND;
use std::collections::VecDeque;

/// Shorter than this is not a clip: the press says there are no new frames.
pub const MIN_CLIP: u64 = SECOND;
/// Kept beyond the length: a clip starts on the keyframe before its first second, and the
/// sound may still be catching up while a clip waits to close.
const MARGIN: u64 = 5 * SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
}

/// Where a packet's bytes are: a segment file and the range in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub segment: u32,
    pub offset: u64,
    pub len: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet {
    pub kind: Kind,
    pub time: u64,
    pub duration: u64,
    pub key: bool,
    pub spot: Spot,
}

impl Packet {
    fn end(&self) -> u64 {
        self.time + self.duration
    }

    /// A sound packet belongs to the clip its middle falls into: two clips in a row share
    /// none and miss none.
    fn middle(&self) -> u64 {
        self.time + self.duration / 2
    }
}

/// A clip to write: `[start, end)` of recorded time, its packets in time order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub start: u64,
    pub end: u64,
    pub packets: Vec<Packet>,
}

impl Cut {
    pub fn duration(&self) -> u64 {
        self.end - self.start
    }

    pub fn first_segment(&self) -> Option<u32> {
        self.packets.iter().map(|p| p.spot.segment).min()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Clip(Cut),
    /// Less than [`MIN_CLIP`] since the last save, or nothing recorded yet.
    Nothing,
}

pub struct Ring {
    video: VecDeque<Packet>,
    audio: VecDeque<Packet>,
    keep: u64,
    /// Where the last clip ended: the next one starts there at the earliest.
    saved_to: Option<u64>,
    /// A save waits for the next keyframe from this moment on.
    asked: Option<u64>,
    /// The keyframe a clip ends before; it closes when the sound reaches it.
    closing: Option<u64>,
}

impl Ring {
    pub fn new(keep_seconds: u32) -> Self {
        Self {
            video: VecDeque::new(),
            audio: VecDeque::new(),
            keep: u64::from(keep_seconds) * SECOND,
            saved_to: None,
            asked: None,
            closing: None,
        }
    }

    /// A shorter length drops what is older at the next packet; a longer one fills up from now.
    pub fn set_keep(&mut self, seconds: u32) {
        self.keep = u64::from(seconds) * SECOND;
    }

    /// Everything goes: the buffer starts over (a lock, sleep, a recording).
    pub fn clear(&mut self) {
        *self = Self {
            keep: self.keep,
            ..Self::new(0)
        };
    }

    pub fn is_empty(&self) -> bool {
        self.video.is_empty()
    }

    /// Recorded time the ring holds, counted from the last save.
    pub fn held(&self) -> u64 {
        match (self.video.front(), self.video.back()) {
            (Some(first), Some(last)) => {
                let from = self.saved_to.unwrap_or(0).max(first.time);
                last.end().saturating_sub(from).min(self.keep)
            }
            _ => 0,
        }
    }

    /// A save is pressed at `now` (recorded time): the next keyframe from then on ends the clip.
    pub fn ask(&mut self, now: u64) {
        if self.asked.is_none() && self.closing.is_none() {
            self.asked = Some(now);
        }
    }

    pub fn is_saving(&self) -> bool {
        self.asked.is_some() || self.closing.is_some()
    }

    pub fn push(&mut self, packet: Packet) -> Option<Outcome> {
        if packet.kind == Kind::Video
            && packet.key
            && self.asked.is_some_and(|at| packet.time >= at)
        {
            self.asked = None;
            self.closing = Some(packet.time);
        }
        match packet.kind {
            Kind::Video => self.video.push_back(packet),
            Kind::Audio => self.audio.push_back(packet),
        }
        let outcome = match self.closing {
            Some(end) if self.audio.back().is_some_and(|a| a.end() >= end) => {
                self.closing = None;
                Some(self.cut(end))
            }
            _ => None,
        };
        self.trim();
        outcome
    }

    /// Ends a save that can't wait any longer: the encoder gave no keyframe, or the sound
    /// stopped coming. The clip ends after the last frame.
    pub fn close(&mut self) -> Option<Outcome> {
        let end = match (self.closing.take(), self.asked.take()) {
            (Some(end), _) => end,
            (None, Some(_)) => self.video.back()?.end(),
            (None, None) => return None,
        };
        Some(self.cut(end))
    }

    /// The segment files before this one hold nothing the ring keeps.
    pub fn oldest_segment(&self) -> Option<u32> {
        [self.video.front(), self.audio.front()]
            .into_iter()
            .flatten()
            .map(|p| p.spot.segment)
            .min()
    }

    fn cut(&mut self, end: u64) -> Outcome {
        let from = end.saturating_sub(self.keep);
        let wanted = self.saved_to.map_or(from, |saved| saved.max(from));
        // On the keyframe at or before the wanted start, else the first one there is.
        let start = self
            .video
            .iter()
            .rev()
            .find(|p| p.key && p.time <= wanted)
            .or_else(|| self.video.iter().find(|p| p.key))
            .map(|p| p.time);
        let Some(start) = start.filter(|&start| end >= start + MIN_CLIP) else {
            return Outcome::Nothing;
        };
        let video = self
            .video
            .iter()
            .filter(|p| p.time >= start && p.time < end);
        let audio = self
            .audio
            .iter()
            .filter(|p| p.middle() >= start && p.middle() < end);
        let mut packets: Vec<Packet> = video.chain(audio).copied().collect();
        packets.sort_by_key(|p| (p.time, p.kind == Kind::Audio));
        self.saved_to = Some(end);
        Outcome::Clip(Cut {
            start,
            end,
            packets,
        })
    }

    /// Keeps the length and the margin, from a keyframe on. A clip waiting to close keeps
    /// what it needs.
    fn trim(&mut self) {
        let Some(newest) = self.video.back().map(|p| p.end()) else {
            return;
        };
        let mut horizon = newest.saturating_sub(self.keep + MARGIN);
        if let Some(end) = self.closing {
            horizon = horizon.min(end.saturating_sub(self.keep + MARGIN));
        }
        let Some(first_key) = self
            .video
            .iter()
            .rev()
            .find(|p| p.key && p.time <= horizon)
            .map(|p| p.time)
        else {
            return;
        };
        while self.video.front().is_some_and(|p| p.time < first_key) {
            self.video.pop_front();
        }
        while self.audio.front().is_some_and(|p| p.middle() < first_key) {
            self.audio.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: u64 = SECOND / 10;
    const SOUND: u64 = SECOND / 20;

    fn spot(segment: u32) -> Spot {
        Spot {
            segment,
            offset: 0,
            len: 1,
        }
    }

    fn video(time: u64, key: bool) -> Packet {
        Packet {
            kind: Kind::Video,
            time,
            duration: FRAME,
            key,
            spot: spot((time / (10 * SECOND)) as u32),
        }
    }

    fn audio(time: u64) -> Packet {
        Packet {
            kind: Kind::Audio,
            time,
            duration: SOUND,
            key: true,
            spot: spot((time / (10 * SECOND)) as u32),
        }
    }

    /// Ten frames a second with a keyframe every second, sound in step, from `from` to `to`.
    fn feed(ring: &mut Ring, from: u64, to: u64, keys: &[u64]) -> Vec<Outcome> {
        let mut out = Vec::new();
        let mut t = from;
        while t < to {
            let key = t.is_multiple_of(SECOND) || keys.contains(&t);
            out.extend(ring.push(video(t, key)));
            out.extend(ring.push(audio(t)));
            out.extend(ring.push(audio(t + SOUND)));
            t += FRAME;
        }
        out
    }

    fn clip(outcome: &Outcome) -> &Cut {
        match outcome {
            Outcome::Clip(cut) => cut,
            Outcome::Nothing => panic!("a clip"),
        }
    }

    #[test]
    fn a_save_takes_the_length_up_to_the_next_keyframe() {
        let mut ring = Ring::new(10);
        feed(&mut ring, 0, 30 * SECOND, &[]);
        ring.ask(30 * SECOND + FRAME / 2);
        let out = feed(&mut ring, 30 * SECOND, 32 * SECOND, &[30 * SECOND + FRAME]);
        assert_eq!(out.len(), 1);
        let cut = clip(&out[0]);
        assert_eq!(cut.end, 30 * SECOND + FRAME, "ends before the asked keyframe");
        assert_eq!(cut.start, 20 * SECOND, "on the keyframe at the length");
        assert!(cut.packets.iter().all(|p| p.time >= cut.start && p.time < cut.end));
        assert_eq!(cut.packets[0].kind, Kind::Video, "the clip opens on its keyframe");
        assert!(cut.packets[0].key);
    }

    #[test]
    fn the_next_save_takes_only_what_is_new_and_joins_without_a_gap() {
        let mut ring = Ring::new(120);
        feed(&mut ring, 0, 600 * SECOND, &[]);
        ring.ask(600 * SECOND);
        let first = feed(&mut ring, 600 * SECOND, 601 * SECOND, &[]);
        let first = clip(&first[0]).clone();
        assert_eq!(first.duration(), 120 * SECOND);
        ring.ask(610 * SECOND + FRAME / 2);
        let key = 610 * SECOND + FRAME;
        let second = feed(&mut ring, 601 * SECOND, 612 * SECOND, &[key]);
        let second = clip(&second[0]);
        assert_eq!(second.start, first.end, "no gap, no overlap");
        assert_eq!(second.end, key);
        let firsts: Vec<_> = first.packets.iter().map(|p| (p.kind, p.time)).collect();
        assert!(
            second
                .packets
                .iter()
                .all(|p| !firsts.contains(&(p.kind, p.time))),
            "no packet in both"
        );
    }

    #[test]
    fn a_press_right_after_a_save_has_nothing_new() {
        let mut ring = Ring::new(60);
        feed(&mut ring, 0, 100 * SECOND, &[]);
        ring.ask(100 * SECOND);
        feed(&mut ring, 100 * SECOND, 100 * SECOND + FRAME, &[]);
        ring.ask(100 * SECOND + FRAME);
        let soon = feed(
            &mut ring,
            100 * SECOND + FRAME,
            100 * SECOND + 4 * FRAME,
            &[100 * SECOND + 3 * FRAME],
        );
        assert_eq!(soon, vec![Outcome::Nothing]);
    }

    #[test]
    fn a_short_buffer_gives_what_it_has() {
        let mut ring = Ring::new(120);
        feed(&mut ring, 0, 15 * SECOND, &[]);
        ring.ask(15 * SECOND);
        let out = feed(&mut ring, 15 * SECOND, 16 * SECOND, &[]);
        let cut = clip(&out[0]);
        assert_eq!((cut.start, cut.end), (0, 15 * SECOND));
        assert_eq!(ring.held(), SECOND, "counted from the save");
    }

    #[test]
    fn the_clip_waits_for_the_sound() {
        let mut ring = Ring::new(10);
        feed(&mut ring, 0, 19 * SECOND, &[]);
        let mut t = 19 * SECOND;
        while t < 20 * SECOND {
            assert_eq!(ring.push(video(t, t.is_multiple_of(SECOND))), None);
            t += FRAME;
        }
        ring.ask(20 * SECOND);
        assert_eq!(ring.push(video(20 * SECOND, true)), None, "the sound is behind");
        assert!(ring.is_saving());
        let mut out = None;
        let mut s = 19 * SECOND;
        while out.is_none() && s < 20 * SECOND {
            out = ring.push(audio(s));
            s += SOUND;
        }
        let out = out.expect("the sound caught up");
        assert_eq!(s, 20 * SECOND, "only once it reached the keyframe");
        let cut = clip(&out);
        let last_sound = cut.packets.iter().rfind(|p| p.kind == Kind::Audio);
        assert_eq!(last_sound.map(|p| p.time), Some(19 * SECOND + 19 * SOUND));
    }

    #[test]
    fn a_save_that_cannot_wait_ends_after_the_last_frame() {
        let mut ring = Ring::new(10);
        feed(&mut ring, 0, 20 * SECOND + 5 * FRAME, &[]);
        ring.ask(20 * SECOND + 5 * FRAME);
        let cut = ring.close().expect("asked");
        assert_eq!(clip(&cut).end, 20 * SECOND + 5 * FRAME);
        assert_eq!(ring.close(), None);
    }

    #[test]
    fn the_ring_keeps_the_length_from_a_keyframe() {
        let mut ring = Ring::new(10);
        feed(&mut ring, 0, 100 * SECOND, &[]);
        assert_eq!(ring.oldest_segment(), Some(8));
        assert_eq!(ring.video.front().map(|p| (p.time, p.key)), Some((85 * SECOND, true)));
        assert!(ring.audio.front().is_some_and(|p| p.time >= 85 * SECOND));
        ring.set_keep(5);
        feed(&mut ring, 100 * SECOND, 101 * SECOND, &[]);
        assert_eq!(ring.video.front().map(|p| p.time), Some(91 * SECOND));
    }

    #[test]
    fn clearing_forgets_the_last_save_too() {
        let mut ring = Ring::new(10);
        feed(&mut ring, 0, 20 * SECOND, &[]);
        ring.ask(20 * SECOND);
        feed(&mut ring, 20 * SECOND, 21 * SECOND, &[]);
        ring.clear();
        assert!(ring.is_empty());
        assert_eq!(ring.held(), 0);
        feed(&mut ring, 30 * SECOND, 45 * SECOND, &[]);
        ring.ask(45 * SECOND);
        let out = feed(&mut ring, 45 * SECOND, 46 * SECOND, &[]);
        assert_eq!(clip(&out[0]).start, 35 * SECOND);
    }
}
