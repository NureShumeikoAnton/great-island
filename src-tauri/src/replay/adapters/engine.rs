//! The replay's thread: the screen's feed → (scaled) → the card's encoder → the ring on disk,
//! with the sound inputs mixed and encoded to AAC on the way. A save cuts the ring and writes
//! the clip on a thread of its own, so the ring keeps filling meanwhile.
//!
//! Frames stay on the video card until they are encoded. The thread sleeps between frames;
//! frames arrive only when the screen changes.

use super::{
    super::ring::{Kind, Outcome, Packet, Ring},
    clip::{self, TypeBlob},
    sound::SoundEncoder,
    store::Store,
    video::{Encoded, VideoEncoder},
};
use crate::{
    capture::{
        Image, Source,
        adapters::{
            encode::open_encoder,
            feed::{Disk, Feed, Timeline, Waiter},
            free_stamped,
            scale::Scaler,
            sound::{Heard, Listening, Note},
        },
        sound::{MIX_EVERY, MIX_LAG, Track, frames as frames_in},
        video::{Clock, Pacer, Plan, Recipe, SECOND},
    },
    fault::{Cause, Failed},
    gpu,
    mf::{Session, step},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
/// A save waits this long for its keyframe and its sound, then ends with what there is.
const SAVE_WAIT: Duration = Duration::from_secs(3);

pub enum Event {
    /// The mode runs; the video card's encoder by its name.
    Started { encoder: String },
    Saved {
        path: PathBuf,
        duration_ms: u64,
        bytes: u64,
        /// The video's own size.
        size: (u32, u32),
        thumb: Option<Image>,
    },
    /// The press came right after a save, or before anything was recorded.
    Nothing,
    /// The mode goes on; this clip wasn't written.
    SaveFailed(Failed),
    /// The mode has ended by itself, or never started.
    Stopped(Failed),
    Sound(Note),
    /// HEVC could not be opened: the replay encodes in H.264.
    FellBack(Failed),
}

/// What the probe and the island read while the mode runs.
#[derive(Default)]
pub struct Stats {
    pub frames: AtomicU64,
    /// Frames the encoder had no room for.
    pub dropped: AtomicU64,
    /// Bytes the ring's files take on disk.
    pub disk: AtomicU64,
    /// Recorded time the ring holds, ms.
    pub held_ms: AtomicU64,
}

#[derive(Clone)]
pub struct Setup {
    /// Its sound is what will really be heard: without the microphone if it is missing.
    pub recipe: Recipe,
    /// Seconds kept.
    pub length: u32,
    pub thumb_width: u32,
    pub ring: PathBuf,
}

struct Written {
    result: std::result::Result<PathBuf, Failed>,
    duration: u64,
    size: (u32, u32),
    thumb: Option<Image>,
}

enum Msg {
    Frame,
    Heard(Heard),
    Lost,
    Save { dir: PathBuf, stem: String },
    Written(Written),
    Pause,
    Resume,
    Mute(bool),
    Length(u32),
    Clear,
    Stop,
}

/// The running mode. Dropping it stops the mode and empties the ring.
pub struct Engine {
    tx: Sender<Msg>,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
    stats: Arc<Stats>,
}

impl Engine {
    /// `notify` is called from the replay's thread when there is an [`Event`].
    pub fn start(
        source: Source,
        setup: Setup,
        notify: impl Fn() + Send + 'static,
    ) -> std::result::Result<Self, Failed> {
        let (tx, rx) = mpsc::channel();
        let (out, events) = mpsc::channel();
        let stats = Arc::new(Stats::default());
        let (inner, shared) = (tx.clone(), stats.clone());
        let thread = std::thread::Builder::new()
            .name("replay".into())
            .spawn(move || {
                let report = move |event| {
                    let _ = out.send(event);
                    notify();
                };
                if let Err(failed) = run(source, setup, inner, rx, &shared, &report) {
                    report(Event::Stopped(failed));
                }
            })?;
        Ok(Self {
            tx,
            events,
            thread: Some(thread),
            stats,
        })
    }

    /// Saves what came since the last save, up to the length, as `<dir>/<stem>.mp4`.
    pub fn save(&self, dir: &Path, stem: &str) {
        let _ = self.tx.send(Msg::Save {
            dir: dir.to_path_buf(),
            stem: stem.to_string(),
        });
    }

    /// The ring stops filling and keeps what it has.
    pub fn pause(&self) {
        let _ = self.tx.send(Msg::Pause);
    }

    pub fn resume(&self) {
        let _ = self.tx.send(Msg::Resume);
    }

    /// Only in the replay: the microphone itself stays on for other programs.
    pub fn mute(&self, muted: bool) {
        let _ = self.tx.send(Msg::Mute(muted));
    }

    pub fn set_length(&self, seconds: u32) {
        let _ = self.tx.send(Msg::Length(seconds));
    }

    /// The buffer starts over: nothing from before stays (a lock, sleep).
    pub fn clear(&self) {
        let _ = self.tx.send(Msg::Clear);
    }

    pub fn drain(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    source: Source,
    setup: Setup,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    stats: &Stats,
    report: &dyn Fn(Event),
) -> std::result::Result<(), Failed> {
    let _media = Session::start()?;
    Replay::open(source, setup, tx, report)?.run(&rx, stats, report)
}

struct Pending {
    dir: PathBuf,
    stem: String,
    until: Instant,
}

struct Replay {
    feed: Feed,
    scaler: Option<Scaler>,
    plan: Plan,
    video: VideoEncoder,
    sound: SoundEncoder,
    audio_type: TypeBlob,
    _listening: Option<Listening>,
    track: Track,
    store: Store,
    ring: Ring,
    tx: Sender<Msg>,
    thumb_width: u32,
    /// The first keyframe the encoder gave: the stream's parameter sets are at its head.
    first_key: Option<Vec<u8>>,
    pending: Option<Pending>,
    /// A clip is being written: the segments from this one on must stay.
    pinned: Option<u32>,
    force_key: bool,
}

impl Replay {
    fn open(
        source: Source,
        setup: Setup,
        tx: Sender<Msg>,
        report: &dyn Fn(Event),
    ) -> std::result::Result<Self, Failed> {
        let graphics_failed = |e| Failed::because(Cause::Graphics, e);
        let device = gpu::video_device().map_err(graphics_failed)?;
        let manager = gpu::manager(&device).map_err(graphics_failed)?;
        let (on_frame, lost) = (tx.clone(), tx.clone());
        let (feed, mut plan) = Feed::open(
            &device,
            source,
            setup.recipe.format,
            move || {
                let _ = on_frame.send(Msg::Frame);
            },
            move || {
                let _ = lost.send(Msg::Lost);
            },
        )?;
        let video = open_encoder(
            &mut plan,
            |plan| VideoEncoder::new(&device, &manager, plan),
            |failed| report(Event::FellBack(failed)),
        )?;
        let scaler = Scaler::for_plan(&device, &plan).map_err(graphics_failed)?;
        let sound = step(SoundEncoder::new(), Cause::Unsupported)?;
        let audio_type = step(
            sound.output_type().and_then(|t| TypeBlob::of(&t)),
            Cause::Unsupported,
        )?;
        let store = Store::open(&setup.ring)?;
        // Started before the picture: the inputs take a moment to open, and what they hear
        // before the first frame is dropped by its stamp.
        let heard = tx.clone();
        let listening = Listening::to(&setup.recipe, move |h| {
            let _ = heard.send(Msg::Heard(h));
        })?;
        feed.start()?;
        report(Event::Started {
            encoder: video.name.clone(),
        });
        Ok(Self {
            feed,
            scaler,
            plan,
            video,
            sound,
            audio_type,
            _listening: listening,
            track: Track::new(setup.recipe.sound, setup.recipe.balance),
            store,
            ring: Ring::new(setup.length),
            tx,
            thumb_width: setup.thumb_width,
            first_key: None,
            pending: None,
            pinned: None,
            force_key: true,
        })
    }

    fn run(
        mut self,
        rx: &Receiver<Msg>,
        stats: &Stats,
        report: &dyn Fn(Event),
    ) -> std::result::Result<(), Failed> {
        let time = Timeline::start();
        let mut mix_due = MIX_EVERY;
        let mut clock = Clock::start(0);
        let mut pacer = Pacer::new(self.plan.fps, SECOND);
        let mut disk = Disk::new(self.store.dir().to_path_buf());
        let waiter = Waiter::open();
        loop {
            let msg = match waiter.next(rx, &pacer, clock.is_paused(), mix_due, time.now()) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            let t = time.now();
            match msg {
                Some(Msg::Frame) => {
                    if self.feed.take()? {
                        return Err(Failed::new(Cause::DisplayChanged));
                    }
                    if self.feed.has_frame() && !clock.is_paused() && pacer.arrived(t) {
                        self.put(&mut pacer, t, &clock, stats)?;
                    }
                }
                Some(Msg::Heard(Heard::Packet { input, at, samples })) => {
                    self.track.push(input, time.frame_of(at), &samples);
                }
                Some(Msg::Heard(Heard::Note(note))) => report(Event::Sound(note)),
                Some(Msg::Pause) => {
                    clock.pause(t);
                    self.track.pause(frames_in(t));
                }
                Some(Msg::Resume) => {
                    clock.resume(t);
                    self.track.resume(frames_in(t));
                    // What comes after a pause starts a keyframe: the ring may start there.
                    self.force_key = true;
                    pacer.resumed();
                    pacer.hurry();
                }
                Some(Msg::Mute(true)) => self.track.mute(frames_in(t)),
                Some(Msg::Mute(false)) => self.track.unmute(frames_in(t)),
                Some(Msg::Length(seconds)) => self.ring.set_keep(seconds),
                Some(Msg::Clear) => {
                    self.ring.clear();
                    self.store.clear()?;
                    self.pending = None;
                    self.force_key = true;
                }
                Some(Msg::Save { dir, stem }) => {
                    if self.pending.is_none() && self.pinned.is_none() {
                        self.ring.ask(clock.elapsed(t));
                        self.pending = Some(Pending {
                            dir,
                            stem,
                            until: Instant::now() + SAVE_WAIT,
                        });
                        self.force_key = true;
                        pacer.hurry();
                    }
                }
                Some(Msg::Written(written)) => {
                    self.pinned = None;
                    report(match written.result {
                        Ok(path) => Event::Saved {
                            bytes: std::fs::metadata(&path).map_or(0, |m| m.len()),
                            path,
                            duration_ms: written.duration / 10_000,
                            size: written.size,
                            thumb: written.thumb,
                        },
                        Err(failed) => Event::SaveFailed(failed),
                    });
                }
                Some(Msg::Lost) => return Err(Failed::new(Cause::MonitorGone)),
                Some(Msg::Stop) => return Ok(()),
                None => {
                    if self.feed.has_frame()
                        && !clock.is_paused()
                        && pacer.due().is_some_and(|due| t >= due)
                    {
                        self.put(&mut pacer, t, &clock, stats)?;
                    }
                }
            }
            for frame in self.video.take()? {
                if frame.key && self.first_key.is_none() {
                    self.first_key = Some(frame.bytes.clone());
                }
                self.keep(Kind::Video, &frame, report)?;
            }
            if clock.is_paused() {
                mix_due = t + MIX_EVERY;
            } else if t >= mix_due {
                mix_due = t + MIX_EVERY;
                let until = frames_in(t.saturating_sub(MIX_LAG));
                for frame in self.sound.put(&self.track.take(until))? {
                    self.keep(Kind::Audio, &frame, report)?;
                }
            }
            if self.pending.as_ref().is_some_and(|p| Instant::now() >= p.until)
                && let Some(outcome) = self.ring.close()
            {
                self.saved(outcome, report)?;
            }
            if let Some(oldest) = self.ring.oldest_segment() {
                self.store
                    .drop_before(self.pinned.map_or(oldest, |p| p.min(oldest)));
            }
            stats.disk.store(self.store.bytes(), Ordering::Relaxed);
            stats
                .held_ms
                .store(self.ring.held() / 10_000, Ordering::Relaxed);
            if disk.full() {
                return Err(Failed::new(Cause::DiskFull));
            }
        }
    }

    fn put(
        &mut self,
        pacer: &mut Pacer,
        t: u64,
        clock: &Clock,
        stats: &Stats,
    ) -> std::result::Result<(), Failed> {
        let frame = match &mut self.scaler {
            Some(scaler) => scaler.scale(self.feed.latest())?,
            None => self.feed.latest(),
        };
        let at = clock.elapsed(pacer.wrote(t));
        let taken = self.video.put(frame, at, self.force_key)?;
        if taken {
            self.force_key = false;
            stats.frames.fetch_add(1, Ordering::Relaxed);
        } else {
            stats.dropped.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    fn keep(
        &mut self,
        kind: Kind,
        frame: &Encoded,
        report: &dyn Fn(Event),
    ) -> std::result::Result<(), Failed> {
        let spot = self.store.write(&frame.bytes, frame.time)?;
        let packet = Packet {
            kind,
            time: frame.time,
            duration: frame.duration,
            key: frame.key,
            spot,
        };
        if let Some(outcome) = self.ring.push(packet) {
            self.saved(outcome, report)?;
        }
        Ok(())
    }

    /// The ring has cut a clip, or found nothing new: the clip goes to its own thread.
    fn saved(&mut self, outcome: Outcome, report: &dyn Fn(Event)) -> std::result::Result<(), Failed> {
        let Some(pending) = self.pending.take() else {
            return Ok(());
        };
        let cut = match outcome {
            Outcome::Clip(cut) => cut,
            Outcome::Nothing => {
                report(Event::Nothing);
                return Ok(());
            }
        };
        let thumb = self.feed.thumb(self.thumb_width);
        let size = (self.plan.width, self.plan.height);
        let video_type = self.video.output_type().and_then(|t| {
            clip::video_type(&t, self.plan.codec, self.first_key.as_deref().unwrap_or(&[]))
        });
        let video_type = match video_type {
            Ok(t) => t,
            Err(e) => {
                report(Event::SaveFailed(e.into()));
                return Ok(());
            }
        };
        self.pinned = cut.first_segment();
        let (audio_type, ring, tx) = (self.audio_type.clone(), self.store.dir().to_path_buf(), self.tx.clone());
        let spawned = std::thread::Builder::new()
            .name("replay-clip".into())
            .spawn(move || {
                let result = std::fs::create_dir_all(&pending.dir)
                    .map_err(Failed::from)
                    .and_then(|()| {
                        let path = free_stamped(&pending.dir, &pending.stem, "mp4");
                        let written = Session::start()
                            .and_then(|_media| clip::write(&path, &cut, &video_type, &audio_type, &ring));
                        match written {
                            Ok(()) => Ok(path),
                            Err(failed) => {
                                let _ = std::fs::remove_file(&path);
                                Err(failed)
                            }
                        }
                    });
                let _ = tx.send(Msg::Written(Written {
                    result,
                    duration: cut.duration(),
                    size,
                    thumb,
                }));
            });
        if let Err(e) = spawned {
            self.pinned = None;
            report(Event::SaveFailed(e.into()));
        }
        Ok(())
    }
}
