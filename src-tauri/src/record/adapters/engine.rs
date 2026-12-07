//! The recording thread: the screen's feed → (scaled) → encoder → the file, with the sound
//! inputs' packets mixed into the sound track on the way and a dissolve after a pause.
//!
//! Frames stay on the video card the whole way. The thread sleeps between frames;
//! frames arrive only when the screen changes.

use super::super::{FADE_MS, Fade};
use super::{encoder::Encoder, fade::Mixer};
use crate::{
    capture::{
        Image, Source,
        adapters::{
            encode::open_encoder,
            feed::{Disk, Feed, Timeline, Waiter},
            scale::Scaler,
            sound::{Heard, Listening, Note},
            videos as files,
        },
        sound::{MIX_EVERY, MIX_LAG, Track, frames as frames_in},
        video::{Clock, Pacer, Recipe, SECOND},
    },
    fault::{Cause, Failed},
    gpu, journal,
    lang::tr,
    mf::Session,
};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::{
    Win32::Graphics::Direct3D11::ID3D11Texture2D,
    core::{Error, Result},
};

const THREAD: &str = "record";
const RESCUE_WAIT: Duration = Duration::from_secs(3);

/// The running recording, reachable when the process is going down.
static LIVE: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
static WRITING: AtomicBool = AtomicBool::new(false);

/// The process is crashing in another thread: ask the recording to close its file and
/// give it a moment. An MP4 that is not closed has no index and does not play.
pub fn rescue() {
    if std::thread::current().name() == Some(THREAD) {
        return;
    }
    let Ok(live) = LIVE.try_lock() else {
        return;
    };
    let Some(tx) = live.as_ref() else {
        return;
    };
    let _ = tx.send(Msg::Stop);
    let deadline = Instant::now() + RESCUE_WAIT;
    while WRITING.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub enum Event {
    Started,
    Finished {
        path: PathBuf,
        duration_ms: u64,
        bytes: u64,
        /// The video's own size.
        size: (u32, u32),
        thumb: Option<Image>,
        ending: Ending,
    },
    Cancelled,
    /// No file. "started" — it broke after frames were already being written.
    Failed {
        started: bool,
        failed: Failed,
    },
    /// The recording goes on; something changed with its sound.
    Sound(Note),
    /// HEVC could not be opened: the recording goes in H.264.
    FellBack(Failed),
}

pub enum Ending {
    Asked,
    Stopped(Cause),
    Broken(Failed),
}

enum Msg {
    Frame,
    Heard(Heard),
    Lost,
    Pause,
    Resume,
    Mute(bool),
    Stop,
    Cancel,
}

#[derive(Clone)]
pub struct Setup {
    pub thumb_width: u32,
    /// Its sound is what will really be heard: without the microphone if it is missing.
    pub recipe: Recipe,
    /// Dissolve after a pause.
    pub fade: bool,
}

/// A running recording. Dropping it stops the recording and keeps the file.
pub struct Engine {
    tx: Sender<Msg>,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
    path: PathBuf,
}

impl Engine {
    /// Start recording `source` into a new file in `dir`.
    /// `notify` is called from the recording thread when there is an [`Event`].
    pub fn start(
        source: Source,
        dir: &Path,
        stem: &str,
        setup: Setup,
        notify: impl Fn() + Send + 'static,
    ) -> std::result::Result<Self, Failed> {
        let path = files::reserve(dir, stem)?;
        let (tx, rx) = mpsc::channel();
        let (out, events) = mpsc::channel();
        let frames = tx.clone();
        let file = path.clone();
        let thread = std::thread::Builder::new()
            .name(THREAD.into())
            .spawn(move || {
                WRITING.store(true, Ordering::Release);
                let report = move |event| {
                    let _ = out.send(event);
                    notify();
                };
                let event = run(source, &file, setup, frames, rx, &report);
                WRITING.store(false, Ordering::Release);
                report(event);
            })?;
        if let Ok(mut live) = LIVE.lock() {
            *live = Some(tx.clone());
        }
        Ok(Self {
            tx,
            events,
            thread: Some(thread),
            path,
        })
    }

    pub fn pause(&self) {
        let _ = self.tx.send(Msg::Pause);
    }

    pub fn resume(&self) {
        let _ = self.tx.send(Msg::Resume);
    }

    /// Only in this recording: the microphone itself stays on for other programs.
    pub fn mute(&self, muted: bool) {
        let _ = self.tx.send(Msg::Mute(muted));
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Msg::Stop);
    }

    pub fn cancel(&self) {
        let _ = self.tx.send(Msg::Cancel);
    }

    pub fn drain(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    pub fn bytes(&self) -> u64 {
        std::fs::metadata(&self.path).map_or(0, |m| m.len())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        if let Ok(mut live) = LIVE.lock() {
            *live = None;
        }
        let _ = self.tx.send(Msg::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    source: Source,
    path: &Path,
    setup: Setup,
    frames: Sender<Msg>,
    rx: Receiver<Msg>,
    report: &dyn Fn(Event),
) -> Event {
    let _media = match Session::start() {
        Ok(media) => media,
        Err(failed) => {
            let _ = std::fs::remove_file(path);
            return Event::Failed {
                started: false,
                failed,
            };
        }
    };
    let started = Cell::new(false);
    let on_start = || {
        started.set(true);
        report(Event::Started);
    };
    let on_sound = |note| report(Event::Sound(note));
    let on_fallback = |failed| report(Event::FellBack(failed));
    let says = Says {
        start: &on_start,
        sound: &on_sound,
        fallback: &on_fallback,
    };
    match record(source, path, setup, frames, &rx, &says) {
        Ok(event) => event,
        Err(failed) => {
            let _ = std::fs::remove_file(path);
            Event::Failed {
                started: started.get(),
                failed,
            }
        }
    }
}

enum End {
    Asked,
    Stopped(Cause),
    Discard,
    Broken(Error),
}

/// What the recording thread tells the island while it records.
struct Says<'a> {
    start: &'a dyn Fn(),
    sound: &'a dyn Fn(Note),
    fallback: &'a dyn Fn(Failed),
}

fn record(
    source: Source,
    path: &Path,
    setup: Setup,
    frames: Sender<Msg>,
    rx: &Receiver<Msg>,
    says: &Says,
) -> std::result::Result<Event, Failed> {
    let Setup {
        thumb_width,
        recipe,
        fade,
    } = setup;
    let device = gpu::video_device().map_err(|e| Failed::because(Cause::Graphics, e))?;
    let (on_frame, lost) = (frames.clone(), frames.clone());
    let (mut feed, mut plan) = Feed::open(
        &device,
        source,
        recipe.format,
        move || {
            let _ = on_frame.send(Msg::Frame);
        },
        move || {
            let _ = lost.send(Msg::Lost);
        },
    )?;
    let crop = (plan.crop.width, plan.crop.height);
    let mut encoder = open_encoder(
        &mut plan,
        |plan| Encoder::new(&device, path, plan),
        says.fallback,
    )?;
    let mut scaler =
        Scaler::for_plan(&device, &plan).map_err(|e| Failed::because(Cause::Graphics, e))?;
    // Started before the picture: the inputs take a moment to open, and what they hear
    // before the first frame is dropped by its stamp.
    let heard = frames.clone();
    let listening = Listening::to(&recipe, move |h| {
        let _ = heard.send(Msg::Heard(h));
    })?;
    feed.start()?;
    (says.start)();

    let time = Timeline::start();
    let mut track = Track::new(recipe.sound, recipe.balance);
    let mut mix_due = MIX_EVERY;
    let mut clock = Clock::start(0);
    let mut pacer = Pacer::new(plan.fps, SECOND);
    // Made on the first pause: two more frame-size textures on the video card.
    let mut mixer: Option<Mixer> = None;
    let mut held = false;
    let mut dissolve: Option<Fade> = None;
    let mut disk = Disk::new(path.parent().map(Path::to_path_buf).unwrap_or_default());
    let mut out = Out {
        encoder: &mut encoder,
        scaler: scaler.as_mut(),
        pacer: &mut pacer,
    };

    // A failure past this point ends the recording but keeps what is already written.
    let waiter = Waiter::open();
    let mut frames_loop = || -> Result<End> {
        loop {
            let msg = match waiter.next(rx, out.pacer, clock.is_paused(), mix_due, time.now()) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(End::Asked),
            };
            match msg {
                Some(Msg::Frame) => {
                    if feed.take()? {
                        return Ok(End::Stopped(Cause::DisplayChanged));
                    }
                    let t = time.now();
                    if feed.has_frame() && !clock.is_paused() && out.pacer.arrived(t) {
                        out.put(feed.latest(), mixer.as_ref(), &mut dissolve, t, &clock)?;
                    }
                }
                Some(Msg::Heard(Heard::Packet { input, at, samples })) => {
                    track.push(input, time.frame_of(at), &samples);
                }
                Some(Msg::Heard(Heard::Note(note))) => (says.sound)(note),
                Some(Msg::Pause) => {
                    let t = time.now();
                    clock.pause(t);
                    track.pause(frames_in(t));
                    if fade && feed.has_frame() && !held {
                        if mixer.is_none() {
                            mixer = Mixer::new(&device, feed.latest(), crop)
                                .inspect_err(|e| {
                                    journal::warn(tr!("journal.pause_dissolve_failed", error = e))
                                })
                                .ok();
                        }
                        if let Some(mixer) = &mixer {
                            mixer.hold(feed.context(), feed.latest());
                            held = true;
                        }
                    }
                }
                Some(Msg::Resume) => {
                    let t = time.now();
                    clock.resume(t);
                    out.pacer.resumed();
                    track.resume(frames_in(t));
                    if std::mem::take(&mut held) {
                        dissolve = Some(Fade::new(t, FADE_MS * SECOND / 1000));
                    }
                    if feed.has_frame() {
                        out.put(feed.latest(), mixer.as_ref(), &mut dissolve, t, &clock)?;
                    }
                }
                Some(Msg::Mute(true)) => track.mute(frames_in(time.now())),
                Some(Msg::Mute(false)) => track.unmute(frames_in(time.now())),
                Some(Msg::Stop) => return Ok(End::Asked),
                Some(Msg::Lost) => return Ok(End::Stopped(Cause::MonitorGone)),
                Some(Msg::Cancel) => return Ok(End::Discard),
                None => {
                    let t = time.now();
                    if feed.has_frame()
                        && !clock.is_paused()
                        && out.pacer.due().is_some_and(|due| t >= due)
                    {
                        out.put(feed.latest(), mixer.as_ref(), &mut dissolve, t, &clock)?;
                    }
                }
            }
            let t = time.now();
            if t >= mix_due {
                mix_due = t + MIX_EVERY;
                let until = frames_in(t.saturating_sub(MIX_LAG));
                out.encoder.write_sound(&track.take(until))?;
            }
            if disk.full() {
                return Ok(End::Stopped(Cause::DiskFull));
            }
        }
    };
    let end = frames_loop().unwrap_or_else(End::Broken);

    feed.close();
    drop(listening);
    let t = time.now();
    let duration = clock.elapsed(t);
    // What the inputs had no time to deliver is silence. A refused tail only leaves the
    // track short, and closing the file must not wait on it.
    let _ = encoder.write_sound(&track.take(frames_in(t)));
    let ending = match end {
        End::Discard => {
            drop(encoder);
            let _ = std::fs::remove_file(path);
            return Ok(Event::Cancelled);
        }
        End::Asked => Ending::Asked,
        End::Stopped(cause) => Ending::Stopped(cause),
        End::Broken(e) => Ending::Broken(e.into()),
    };
    if !feed.has_frame() {
        drop(encoder);
        let _ = std::fs::remove_file(path);
        return match ending {
            // Stopped before the first frame: nothing was recorded, nothing is lost.
            Ending::Asked => Ok(Event::Cancelled),
            Ending::Stopped(cause) => Err(Failed::because(cause, tr!("journal.no_frames"))),
            Ending::Broken(failed) => Err(failed),
        };
    }
    if let Err(e) = encoder.finish(duration) {
        // What broke the recording explains more than the file that then failed to close.
        return Err(match ending {
            Ending::Broken(failed) => failed,
            _ => e.into(),
        });
    }
    Ok(Event::Finished {
        path: path.to_path_buf(),
        duration_ms: duration / 10_000,
        bytes: std::fs::metadata(path).map_or(0, |m| m.len()),
        size: (plan.width, plan.height),
        thumb: feed.thumb(thumb_width),
        ending,
    })
}

struct Out<'a> {
    encoder: &'a mut Encoder,
    scaler: Option<&'a mut Scaler>,
    pacer: &'a mut Pacer,
}

impl Out<'_> {
    /// The live picture `latest`, or during a dissolve its mix with the picture from before the
    /// pause. `t` — the thread's own time.
    fn put(
        &mut self,
        latest: &ID3D11Texture2D,
        mixer: Option<&Mixer>,
        dissolve: &mut Option<Fade>,
        t: u64,
        clock: &Clock,
    ) -> Result<()> {
        let old = dissolve.and_then(|fade| fade.old(t));
        let frame = match (old, mixer) {
            (Some(old), Some(mixer)) => mixer.mix(old).unwrap_or_else(|e| {
                journal::warn(tr!("journal.pause_dissolve_failed", error = e));
                latest
            }),
            _ => latest,
        };
        let frame = match &mut self.scaler {
            Some(scaler) => scaler.scale(frame)?,
            None => frame,
        };
        let slot = self.pacer.wrote(t);
        self.encoder.write(frame, clock.elapsed(slot))?;
        if old.is_some() {
            // A still screen sends no frames: the dissolve needs every slot.
            self.pacer.hurry();
        } else {
            *dissolve = None;
        }
        Ok(())
    }
}
