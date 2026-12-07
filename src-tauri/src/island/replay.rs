//! The instant replay on the island: the engine the Instant replay app asks for.
//!
//! 1. The app sends its terms (on, length, when it runs); the engine starts on the monitor with
//!    the island, with the recording's quality and sound, and the collapsed island shows the
//!    app's grey badge. A monitor or resolution that changes starts the engine again.
//! 2. It waits, keeping what it has, while Windows' energy saver is on or no fullscreen app is in
//!    front, if the app's settings say so (the badge pales). A screen recording stops it: the
//!    ring starts over when the recording ends. A lock or sleep keeps the ring: the lock screen
//!    itself is never captured.
//! 3. The app's key or round button saves: the clip goes to the app's folder (Windows' clips
//!    folder by default), named after the fullscreen program in front at that moment and, if the
//!    app says so, into a folder of its own; it ends in the same card as a recording, titled as
//!    a replay. A press right after a save, or during a
//!    recording, says there is nothing to save.
//! 4. The app hears every change, and each second the buffer's time while its page is open.
//!
//! The engine and its rules are `crate::replay`; what the replay shares with the recording and
//! the screenshot (the card, hiding the island) is `capture.rs`, Energy saver is `power.rs`.

use super::{App, window::WM_REPLAY};
use crate::{
    apps::Event as AppEvent,
    capture::{
        Source,
        adapters::{
            self as system,
            sound::microphone_ready,
            videos::{replays_dir, usable_dir},
        },
        video::{Plan, Recipe, Take},
    },
    fault::{Cause, Fault, What},
    journal,
    lang::tr,
    replay::{
        Order, State, Status, Target, Terms, Wait,
        adapters::{Engine, Event, Setup, default_dir, front},
        front::name,
    },
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::PostMessageW,
};

const APP: &str = "replay";

/// What the engine was started with: a change in what the video is made with starts it again;
/// the recording's own choices (the countdown, the dissolve) don't.
#[derive(Clone, PartialEq)]
struct Started {
    source: Source,
    recipe: Recipe,
}

#[derive(Default)]
pub(super) struct Replay {
    engine: Option<Engine>,
    started: Option<Started>,
    /// What the app asked for; `None` — off.
    terms: Option<Terms>,
    state: State,
    /// The engine has sent `Started`: a failure after it is a stop, before it a start that failed.
    running: bool,
    /// Why the ring stands still now, as the engine was told.
    paused: Option<Wait>,
}

impl App {
    pub(super) fn on_replay_order(&mut self, order: Order) {
        match order {
            Order::Run(terms) => {
                let fresh = self.replay.terms.is_none() || self.replay.state == State::Failed;
                self.replay.terms = Some(terms);
                if fresh {
                    self.replay.state = State::Off;
                }
                self.sync_replay();
            }
            Order::Stop => {
                self.replay.terms = None;
                self.sync_replay();
            }
            Order::Save(target) => self.save_replay(&target),
        }
    }

    /// Brings the engine in line with what the app wants and what goes on: a recording, energy
    /// saver, a fullscreen app, the recording's settings.
    pub(super) fn sync_replay(&mut self) {
        let before = (self.replay.state, self.replay.paused);
        // The app switched off in the settings takes its replay with it.
        if !self.apps.list.iter().any(|s| s.id == APP) {
            self.replay.terms = None;
        }
        match self.replay.terms {
            None => self.stop_replay(State::Off),
            Some(_) if self.recording_on() => self.stop_replay(State::Waiting(Wait::Recording)),
            Some(_) if self.replay.state == State::Failed => {}
            Some(terms) => {
                let wanted = Started {
                    source: self.capture_source(),
                    recipe: self.settings.record.recipe(),
                };
                let same = self.replay.started.as_ref().is_some_and(|s| {
                    s.recipe == wanted.recipe && s.source.monitor == wanted.source.monitor
                });
                if self.replay.engine.is_some() && !same {
                    self.stop_replay(State::Off);
                }
                if self.replay.engine.is_none() {
                    self.start_replay(terms, wanted);
                }
                if let Some(engine) = &self.replay.engine {
                    engine.set_length(terms.length);
                    let wait = if terms.saver_pauses && self.saver_on() {
                        Some(Wait::Saver)
                    } else if terms.fullscreen_only && !self.fullscreen {
                        Some(Wait::Fullscreen)
                    } else {
                        None
                    };
                    if wait != self.replay.paused {
                        match wait {
                            Some(_) => engine.pause(),
                            None => engine.resume(),
                        }
                        self.replay.paused = wait;
                    }
                    if self.replay.running {
                        self.replay.state = wait.map_or(State::Running, State::Waiting);
                    }
                }
            }
        }
        if (self.replay.state, self.replay.paused) != before {
            self.tell_replay_app();
        }
    }

    fn start_replay(&mut self, terms: Terms, started: Started) {
        // HWND can't cross threads, a number can.
        let service = self.service.0 as isize;
        let notify = move || unsafe {
            let _ = PostMessageW(
                Some(HWND(service as *mut _)),
                WM_REPLAY,
                WPARAM(0),
                LPARAM(0),
            );
        };
        let recipe = &started.recipe;
        let setup = Setup {
            recipe: Recipe {
                // A missing microphone is the recording's to say; the replay goes on without it.
                sound: match microphone_ready(recipe.microphone.as_deref()) {
                    Ok(()) => recipe.sound,
                    Err(_) => recipe.sound.without_microphone(),
                },
                ..recipe.clone()
            },
            length: terms.length,
            thumb_width: super::capture::PREVIEW_WIDTH,
            ring: default_dir(),
        };
        system::hide_from_capture(self.island, true);
        match Engine::start(started.source, setup, notify) {
            Ok(engine) => {
                self.replay.engine = Some(engine);
                self.replay.started = Some(started);
                self.replay.running = false;
                self.replay.paused = None;
            }
            Err(failed) => {
                self.replay.state = State::Failed;
                self.sync_capture_hiding();
                self.report(Fault::new(What::ReplayStart, failed));
            }
        }
    }

    /// The engine goes with its ring; `state` is what the app hears.
    fn stop_replay(&mut self, state: State) {
        if self.replay.engine.take().is_some() {
            self.sync_capture_hiding();
        }
        self.replay.started = None;
        self.replay.running = false;
        self.replay.paused = None;
        self.replay.state = state;
    }

    pub(super) fn replay_runs(&self) -> bool {
        self.replay.engine.is_some()
    }

    fn save_replay(&mut self, target: &Target) {
        let Some(engine) = &self.replay.engine else {
            if self.replay.terms.is_some() && self.recording_on() {
                self.report(Fault::of(What::ReplayNothing, Cause::Busy));
            }
            return;
        };
        let (base, fallback) = usable_dir(&target.dir, replays_dir());
        let app = front::fullscreen().as_ref().and_then(name);
        let (dir, stem) = target.place(&base, app.as_deref(), &system::now());
        engine.save(&dir, &stem);
        if let Some(failed) = fallback {
            self.report(Fault::new(What::ReplayFolder, failed));
        }
    }

    /// `WM_REPLAY`: what the engine says.
    pub(super) fn on_replay_events(&mut self) {
        let events = match &self.replay.engine {
            Some(engine) => engine.drain(),
            None => return,
        };
        for event in events {
            match event {
                Event::Started { encoder } => {
                    journal::info(tr!("journal.replay_started", encoder = encoder));
                    self.replay.running = true;
                    self.replay.state = self.replay.paused.map_or(State::Running, State::Waiting);
                    self.tell_replay_app();
                }
                Event::Saved {
                    path,
                    duration_ms,
                    bytes,
                    size,
                    thumb,
                } => {
                    journal::info(tr!(
                        "journal.replay_saved",
                        seconds = duration_ms / 1000,
                        kb = bytes / 1024
                    ));
                    // The card takes the open page's place: a sheet would keep it waiting behind.
                    if self.stage.shown().sheet.is_some() {
                        self.close_app();
                        self.close_menu();
                    }
                    let take = Take::new(path, duration_ms, bytes, size);
                    let changed = self.post_clip(take, thumb, true);
                    self.after_stage(changed);
                    self.tell_replay_app();
                }
                Event::Nothing => self.report(Fault::of(What::ReplayNothing, Cause::Missing)),
                Event::SaveFailed(failed) => self.report(Fault::new(What::ReplaySave, failed)),
                Event::Stopped(failed) => {
                    let was_running = self.replay.running;
                    self.stop_replay(State::Off);
                    if matches!(failed.cause, Cause::DisplayChanged | Cause::MonitorGone) {
                        // The ring can't go on at another size: it starts over on the island's monitor.
                        journal::info(tr!("journal.replay_restarted", cause = failed.cause.code()));
                    } else {
                        self.replay.state = State::Failed;
                        let what = if was_running {
                            What::ReplayStopped
                        } else {
                            What::ReplayStart
                        };
                        self.report(Fault::new(what, failed));
                    }
                    self.sync_replay();
                    self.tell_replay_app();
                    return;
                }
                Event::Sound(note) => journal::info(tr!("journal.replay_sound", note = format!("{note:?}"))),
                Event::FellBack(failed) => {
                    journal::warn(tr!("journal.replay_hevc", error = failed.detail));
                }
            }
        }
    }

    /// Once a second: the buffer's time, while the app's page is open.
    pub(super) fn tick_replay(&mut self) {
        let open = self
            .apps
            .open
            .is_some_and(|i| self.apps.list[i].id == APP);
        if open && self.replay.engine.is_some() {
            self.tell_replay_app();
        }
    }

    fn tell_replay_app(&mut self) {
        let Some(i) = self.apps.list.iter().position(|s| s.id == APP) else {
            return;
        };
        let held_ms = self
            .replay
            .engine
            .as_ref()
            .map_or(0, |e| e.stats().held_ms.load(std::sync::atomic::Ordering::Relaxed));
        let per_minute_mb = Plan::new(
            self.capture_source().area,
            (u32::MAX, u32::MAX),
            self.settings.record.recipe().format,
        )
        .map_or(0, |plan| plan.megabytes_per_minute());
        let status = Status {
            state: self.replay.state,
            held_ms,
            per_minute_mb,
        };
        self.app_event(i, AppEvent::Replay(status));
    }

    /// Quitting: the ring is emptied with the engine.
    pub(super) fn finish_replay(&mut self) {
        self.replay.engine = None;
    }
}

