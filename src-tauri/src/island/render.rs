//! From the island's state to the picture: which view is on ([`Mode`]), the model the scene
//! draws from, and the redraw. The scene (`view`) draws what the model says and nothing else.
//!
//! A new view gets its line in `activity_mode` (when it is on) and in `view_input` (what it shows).

use super::{
    App,
    apps::AppsInput,
    capture::Card,
    log,
    record_panel::PanelInput,
    scan::ScanInput,
    timers,
    view::{
        AppModel, AppsModel, CardModel, DeviceModel, DownloadModel, FileModel, LiveModel, Mode,
        Model, Modes, PageModel, PlayerForm, PlayerModel, ProblemModel, RecordModel, StripModel,
        SystemModel, UpdateLook, UpdateModel, has_list,
    },
};
use crate::{
    apps::Reading,
    capture::Image,
    control::{ControlId, Item},
    devices,
    download::Progress,
    fault::Level,
    gesture::Dir,
    media::{Icon, LevelSource, Session},
    notify::Notice,
    persist,
    scheduler::Snapshot,
    stage::{Activity, NoticeKind, Sheet},
};
use std::sync::Arc;

const PURGE_DELAY_MS: u32 = 250;

/// A copy of what the scene needs: the model refers to it, not to the island,
/// so the scene can be changed while the model is alive.
pub(super) struct ViewInput {
    snapshot: Snapshot,
    mode: Mode,
    frozen: bool,
    skipping: Option<String>,
    session: Option<Session>,
    headphones: bool,
    decorative: bool,
    copied: bool,
    pub(super) dots: Option<(usize, usize)>,
    controls: Vec<Item>,
    now_ms: u64,
    modes: Modes,
    card: Option<Card>,
    viewing: Option<Arc<Image>>,
    viewing_play: Option<bool>,
    record: Option<RecordModel>,
    countdown: Option<u32>,
    /// A problem: is it critical, what went wrong, why.
    problem: Option<(bool, String, String)>,
    /// An update notice: its look, what happened, what to do.
    update: Option<(UpdateLook, String, String)>,
    panel: Option<PanelInput>,
    system: Option<SystemInput>,
    strip: Option<StripModel>,
    download: Option<DownloadInput>,
    device: Option<(devices::Notice, bool)>,
    scan: Option<ScanInput>,
    apps: Option<AppsInput>,
    live: Option<LiveInput>,
}

/// An app's notice or its ribbon page: see `view::LiveModel`.
struct LiveInput {
    symbol: crate::apps::ui::Symbol,
    tint: crate::apps::ui::Tint,
    title: String,
    text: String,
    value: String,
    keys: Vec<(
        String,
        crate::apps::ui::Action,
        crate::apps::ui::Tone,
        Option<crate::apps::ui::Symbol>,
    )>,
}

struct DownloadInput {
    coming: Option<Progress>,
    /// Newest last.
    files: Vec<FileInput>,
    decor: bool,
}

struct FileInput {
    name: String,
    bytes: u64,
    source: Option<String>,
    picture: Option<Arc<Icon>>,
}

/// A system notice with its apps' names and icons, in its order.
struct SystemInput {
    notice: Notice,
    apps: Vec<(String, Option<Arc<Icon>>, u8)>,
    decor: bool,
}

impl ViewInput {
    pub(super) fn model(&self) -> Model<'_> {
        Model {
            snapshot: &self.snapshot,
            mode: self.mode,
            frozen: self.frozen,
            skipping: self.skipping.as_deref(),
            player: self.session.as_ref().map(|session| PlayerModel {
                session,
                now_unix_ms: persist::now_ms(),
                headphones: self.headphones,
                decorative: self.decorative,
                copied: self.copied,
            }),
            dots: self.dots,
            controls: &self.controls,
            now_ms: self.now_ms,
            modes: self.modes,
            card: self.card.as_ref().map(|card| CardModel {
                thumb: &card.thumb,
                status: card.status,
                phase: card.phase,
                video: card.video,
            }),
            viewing: self.viewing.as_ref(),
            viewing_play: self.viewing_play,
            record: self.record,
            countdown: self.countdown,
            problem: self
                .problem
                .as_ref()
                .map(|(critical, title, reason)| ProblemModel {
                    critical: *critical,
                    title,
                    reason,
                }),
            update: self
                .update
                .as_ref()
                .map(|(look, title, reason)| UpdateModel {
                    look: *look,
                    title,
                    reason,
                }),
            panel: self.panel.as_ref().map(PanelInput::model),
            system: self.system.as_ref().map(|s| SystemModel {
                notice: &s.notice,
                apps: s
                    .apps
                    .iter()
                    .map(|(name, icon, percent)| AppModel {
                        name,
                        icon: icon.as_deref(),
                        percent: *percent,
                    })
                    .collect(),
                decor: s.decor,
            }),
            strip: self.strip,
            download: self.download.as_ref().map(|d| DownloadModel {
                coming: d.coming.as_ref(),
                files: d
                    .files
                    .iter()
                    .map(|f| FileModel {
                        name: &f.name,
                        bytes: f.bytes,
                        source: f.source.as_deref(),
                        picture: f.picture.as_deref(),
                    })
                    .collect(),
                decor: d.decor,
            }),
            device: self.device.as_ref().map(|(notice, decor)| DeviceModel {
                notice,
                decor: *decor,
            }),
            scan: self.scan.as_ref().map(ScanInput::model),
            apps: self.apps.as_ref().map(|a| AppsModel {
                tiles: &a.tiles,
                row_scroll: a.row_scroll,
                page: a.page.as_ref().map(|p| PageModel {
                    id: p.id,
                    title: &p.title,
                    page: &p.page,
                    unix_ms: p.unix_ms,
                    utc_offset_ms: p.utc_offset_ms,
                    scroll: p.scroll,
                    edit: p.edit,
                }),
            }),
            live: self.live.as_ref().map(|l| LiveModel {
                symbol: l.symbol,
                tint: l.tint,
                title: &l.title,
                text: &l.text,
                value: &l.value,
                keys: &l.keys,
            }),
        }
    }
}

impl App {
    fn mode(&self) -> Mode {
        match self.stage.shown().sheet {
            Some(Sheet::Controls) => match self.record_panel.page() {
                Some(page) => Mode::RecordPanel(page),
                None => Mode::Menu,
            },
            Some(Sheet::Apps) if self.app_open() => Mode::App,
            Some(Sheet::Apps) => Mode::Apps,
            None => self.activity_mode(),
        }
    }

    pub(super) fn activity_mode(&self) -> Mode {
        let shown = self.stage.shown();
        let notice = shown.notice.map(|n| n.kind);
        let indicator = |id| Mode::Indicator(id, self.controls.is_on(id));
        match shown.activity {
            _ if notice == Some(NoticeKind::Alert) && self.scheduler.has_alert() => Mode::Alert,
            _ if notice.is_some_and(NoticeKind::is_problem) && self.problems.shown.is_some() => {
                Mode::Problem {
                    open: self.expanded,
                }
            }
            _ if notice == Some(NoticeKind::Scan) && self.scan_shown() => Mode::Scan {
                list: self.scan_list_open(),
            },
            _ if notice == Some(NoticeKind::Sound) => indicator(ControlId::Sound),
            _ if notice == Some(NoticeKind::Microphone) => indicator(ControlId::Microphone),
            _ if notice == Some(NoticeKind::Shutter) => Mode::Shutter,
            _ if notice == Some(NoticeKind::Shot) && self.shots.taken.is_some() => Mode::Card,
            _ if notice == Some(NoticeKind::Countdown) && self.recording.countdown.is_some() => {
                Mode::Countdown
            }
            _ if notice == Some(NoticeKind::Recording) && self.recording.live.is_some() => {
                Mode::Recording
            }
            _ if notice == Some(NoticeKind::Clip) && self.clip.is_some() => Mode::Card,
            _ if notice == Some(NoticeKind::Discarded) => Mode::Discarded,
            _ if matches!(
                notice,
                Some(
                    NoticeKind::UpdateChecking | NoticeKind::UpdateDone | NoticeKind::UpdateAnswer
                )
            ) && self.update_notice().is_some() =>
            {
                Mode::Update
            }
            _ if notice == Some(NoticeKind::Download) && !self.downloads.shelf.is_empty() => {
                Mode::Download {
                    open: self.expanded,
                }
            }
            _ if notice == Some(NoticeKind::Downloading) && self.downloads.coming.is_some() => {
                Mode::Downloading
            }
            _ if self.system_notice().is_some() => Mode::System {
                open: self.expanded && self.system_notice().is_some_and(has_list),
            },
            _ if self.device_notice().is_some() => Mode::Device,
            _ if self.app_notice().is_some() => Mode::AppNotice,
            _ if notice == Some(NoticeKind::Viewing) => Mode::Viewing,
            Activity::Timers if self.expanded || self.reminders.skip.is_some() => Mode::Expanded,
            Activity::Timers => Mode::Collapsed,
            Activity::Player if self.expanded => self.player_card(),
            Activity::Player if notice == Some(NoticeKind::Track) => {
                Mode::Player(PlayerForm::Announce)
            }
            Activity::Player => Mode::Player(PlayerForm::Collapsed),
            Activity::App(page) => Mode::Ribbon {
                open: self.expanded,
                page,
            },
        }
    }

    pub(super) fn view_input(&self, mode: Mode) -> ViewInput {
        ViewInput {
            snapshot: self.scheduler.snapshot(),
            mode,
            frozen: self.frozen(mode),
            skipping: self.reminders.skip.as_ref().map(|s| s.id.clone()),
            session: match mode {
                Mode::Player(_) => self.player.tracker.current().cloned(),
                _ => None,
            },
            headphones: self.player.headphones,
            decorative: self.player.meter.source() == LevelSource::None,
            copied: self.player.copied,
            dots: mode.ribbon_open().then(|| self.stage.ribbon_position()),
            controls: match mode {
                Mode::Menu => self.controls.items(),
                _ => Vec::new(),
            },
            now_ms: self.now_ms(),
            modes: Modes {
                quiet: self.controls.is_on(ControlId::DoNotDisturb),
                awake: self.controls.is_on(ControlId::KeepAwake),
                problem: !self.problems.missed.is_empty(),
                battery: self.battery_badge(),
                apps: self.app_badges(),
            },
            card: match mode {
                Mode::Card => self.card(),
                _ => None,
            },
            viewing: match mode {
                Mode::Viewing => self.viewing_thumb(),
                _ => None,
            },
            viewing_play: match mode {
                Mode::Viewing => self.viewing_play(),
                _ => None,
            },
            record: match (mode, &self.recording.live) {
                (Mode::Recording, Some(live)) => {
                    let now = self.now_ms();
                    Some(RecordModel {
                        elapsed_ms: live.elapsed(now),
                        paused: live.still(),
                        bytes: live.bytes(),
                        hover: self.expanded,
                        muted: live.muted(),
                    })
                }
                _ => None,
            },
            countdown: self.recording.countdown,
            problem: match (mode, &self.problems.shown) {
                (Mode::Problem { .. }, Some(shown)) => Some((
                    shown.fault.level() == Level::Critical,
                    shown.fault.title().to_string(),
                    shown.fault.reason(),
                )),
                _ => None,
            },
            update: match mode {
                Mode::Update => self.update_notice(),
                _ => None,
            },
            panel: match mode {
                Mode::RecordPanel(_) => self.panel_input(),
                _ => None,
            },
            system: match mode {
                Mode::System { .. } => self.system_input(),
                _ => None,
            },
            strip: match mode {
                Mode::Menu => Some(self.strip_input()),
                _ => None,
            },
            download: match mode {
                Mode::Downloading | Mode::Download { .. } => Some(self.download_input()),
                _ => None,
            },
            device: match mode {
                Mode::Device => self
                    .device_notice()
                    .map(|n| (n.clone(), self.settings.animations)),
                _ => None,
            },
            scan: match mode {
                Mode::Scan { .. } => self.scan_input(),
                _ => None,
            },
            apps: match mode {
                Mode::Apps | Mode::App => Some(self.apps_input()),
                _ => None,
            },
            live: match mode {
                Mode::AppNotice => self.app_notice().map(|n| LiveInput {
                    symbol: n.symbol,
                    tint: n.tint,
                    title: n.title.clone(),
                    text: n.text.clone(),
                    value: String::new(),
                    keys: n
                        .keys
                        .iter()
                        .map(|k| (k.label.clone(), k.action, k.tone, k.symbol))
                        .collect(),
                }),
                Mode::Ribbon { open, page } => self.ribbon(page).map(|(_, r)| LiveInput {
                    symbol: r.symbol,
                    tint: r.tint,
                    title: r.title.clone(),
                    text: r.text.clone(),
                    value: match &r.value {
                        Reading::Text(text) => text.clone(),
                        Reading::Clock(clock) => {
                            clock.text(persist::now_ms(), self.ribbon_precision(mode, open))
                        }
                    },
                    keys: if open {
                        r.keys
                            .iter()
                            .map(|k| (k.label.clone(), k.action, k.tone, k.symbol))
                            .collect()
                    } else {
                        Vec::new()
                    },
                }),
                _ => None,
            },
        }
    }

    fn download_input(&self) -> DownloadInput {
        let d = &self.downloads;
        DownloadInput {
            coming: d.coming.clone(),
            files: d
                .shelf
                .iter()
                .map(|f| FileInput {
                    name: f.name.clone(),
                    bytes: f.bytes,
                    source: f.source.clone(),
                    picture: f.picture.clone(),
                })
                .collect(),
            decor: self.settings.animations,
        }
    }

    fn system_input(&self) -> Option<SystemInput> {
        let notice = self.system_notice()?.clone();
        let apps = match &notice {
            Notice::Drain { apps, .. } | Notice::Load { apps, .. } => apps
                .iter()
                .map(|share| {
                    let face = self.face(&share.exe);
                    let name = face.map_or_else(|| share.exe.clone(), |f| f.name.clone());
                    (name, face.and_then(|f| f.icon.clone()), share.percent)
                })
                .collect(),
            _ => Vec::new(),
        };
        Some(SystemInput {
            notice,
            apps,
            decor: self.settings.animations,
        })
    }

    pub(super) fn neighbor_input(&self, dir: Dir) -> Option<ViewInput> {
        let activity = self.stage.neighbor(dir)?;
        let mode = match (activity, self.expanded) {
            (Activity::Timers, false) => Mode::Collapsed,
            (Activity::Timers, true) => Mode::Expanded,
            (Activity::Player, false) => Mode::Player(PlayerForm::Collapsed),
            (Activity::Player, true) => self.player_card(),
            (Activity::App(page), open) => Mode::Ribbon { open, page },
        };
        let mut input = self.view_input(mode);
        if let Some((count, current)) = input.dots {
            let next = match dir {
                Dir::Next => current + 1,
                Dir::Prev => current.saturating_sub(1),
            };
            input.dots = Some((count, next));
        }
        Some(input)
    }

    pub(super) fn render(&mut self) {
        let mode = self.mode();
        if mode == (Mode::Problem { open: true }) {
            self.mark_problem_seen();
        }
        self.update_rest(mode);
        self.note_player_card(mode);
        let input = self.view_input(mode);
        let model = input.model();
        match self.scene.render(&model) {
            Ok((size, rebuilt)) => {
                if rebuilt {
                    log(self.scene.sync_rings(&model));
                    self.purge_later();
                }
                self.set_shape(size);
            }
            Err(e) => log(Err(e)),
        }
        self.sync_bars();
        self.arm_app_clock(mode);
    }

    pub(super) fn sync_rings(&self) {
        let input = self.view_input(self.mode());
        log(self.scene.sync_rings(&input.model()));
    }

    /// The views that faded out are removed once their fade is over.
    pub(super) fn purge_later(&self) {
        self.set_timer(timers::PURGE, PURGE_DELAY_MS);
    }

    pub(super) fn on_purge_timer(&mut self) {
        self.kill_timer(timers::PURGE);
        log(self.scene.purge());
    }
}
