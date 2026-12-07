//! What apps show outside their pages (the layer is `crate::apps`; the apps themselves are
//! `apps.rs`).
//!
//! 1. A notice: urgent (`NoticeKind::AppUrgent`: it passes Do Not Disturb and goes before a
//!    reminder), ordinary (`AppNews`), or ringing: its sound loops and it stays until one of
//!    its keys is pressed or the app withdraws it. An urgent ring (`AppRinging`, an alarm clock)
//!    goes before everything and through Do Not Disturb; another (`AppDue`, a timer that ran
//!    out) follows the usual rules and shows silently in Do Not Disturb. A newer one of the same kind
//!    takes the shown one's place. Its sound plays only if the notice got onto the stage; one
//!    marked `over_fullscreen` shows over a fullscreen app whatever the island's setting.
//! 2. A key of a notice takes the notice away and comes to its app as a press.
//! 3. "Service connected": the island's own notice when the user turns a connector on.
//! 4. While an app has something going on, it has pages in the ribbon (`Activity::App`, known
//!    by the app's name for each). The island only tells the ribbon what each page is now; the
//!    ribbon puts a new one at the end. One the user started (a timer) shows at rest; the rest
//!    are reached by a swipe; one where nothing goes on any more stays only while the cursor is
//!    on it (`Presence::Ended`). A press on one opens the app's page and tells the app which it
//!    was; its keys (a timer's Pause) come to the app with the page closed. Its badge is a grey
//!    sign on the collapsed island, next to the moon.

use super::{App, chimes::NoticeSound, view::APP_BADGES};
use crate::{
    apps::{Chime, Event, Icon, Manifest, Notice, Reach, Ribbon, ui::Action, ui::Symbol, ui::Tint},
    control::ControlId,
    lang::tr,
    sound,
    stage::{Activity, AppPage, NoticeKind, Presence, REST_APP, Sheet},
};

#[derive(Default)]
pub(super) struct AppNews {
    urgent: Option<Posted>,
    news: Option<Posted>,
    ringing: Option<Posted>,
    due: Option<Posted>,
    /// A ring loops: it stops when its notice leaves the stage.
    sounding: bool,
}

struct Posted {
    app: &'static str,
    notice: Notice,
}

const KINDS: [NoticeKind; 4] = [
    NoticeKind::AppRinging,
    NoticeKind::AppDue,
    NoticeKind::AppUrgent,
    NoticeKind::AppNews,
];

impl AppNews {
    fn slot(&mut self, kind: NoticeKind) -> &mut Option<Posted> {
        match kind {
            NoticeKind::AppRinging => &mut self.ringing,
            NoticeKind::AppDue => &mut self.due,
            NoticeKind::AppUrgent => &mut self.urgent,
            _ => &mut self.news,
        }
    }

    fn get(&self, kind: NoticeKind) -> Option<&Posted> {
        match kind {
            NoticeKind::AppRinging => self.ringing.as_ref(),
            NoticeKind::AppDue => self.due.as_ref(),
            NoticeKind::AppUrgent => self.urgent.as_ref(),
            NoticeKind::AppNews => self.news.as_ref(),
            _ => None,
        }
    }
}

fn kind_of(notice: &Notice) -> NoticeKind {
    if notice.ring.is_some() && notice.urgent {
        NoticeKind::AppRinging
    } else if notice.ring.is_some() {
        NoticeKind::AppDue
    } else if notice.urgent {
        NoticeKind::AppUrgent
    } else {
        NoticeKind::AppNews
    }
}

fn cue(chime: Chime) -> sound::Cue {
    match chime {
        Chime::Alarm => sound::Cue::Alarm,
        Chime::Caution => sound::Cue::Caution,
        Chime::Clear => sound::Cue::Clear,
    }
}

impl App {
    pub(super) fn show_app_notice(&mut self, app: &'static str, notice: Notice) {
        let kind = kind_of(&notice);
        let (chime, ring) = (notice.sound, notice.ring);
        *self.app_news.slot(kind) = Some(Posted { app, notice });
        // Only what passes Do Not Disturb rings in it; a timer's end shows there silently.
        let quiet = self.controls.is_on(ControlId::DoNotDisturb) && kind == NoticeKind::AppDue;
        if !quiet {
            if let Some(ring) = ring {
                self.chime_with(kind, NoticeSound::Ring(ring));
            } else if let Some(chime) = chime {
                self.chime_with(kind, NoticeSound::Cue(cue(chime)));
            }
        }
        let now = self.now_ms();
        self.stage.post(kind, now);
        // A newer notice of a shown kind keeps the stage as it is: the content still changed.
        self.after_stage(true);
    }

    pub(super) fn withdraw_app_notice(&mut self, app: &'static str, tag: u16) {
        let mut changed = false;
        for kind in KINDS {
            if self
                .app_news
                .get(kind)
                .is_some_and(|p| p.app == app && p.notice.tag == tag)
            {
                *self.app_news.slot(kind) = None;
                let now = self.now_ms();
                changed |= self.stage.end(kind, now);
            }
        }
        self.after_stage(changed);
    }

    /// A key under the shown notice: the notice goes, its app hears the press.
    pub(super) fn press_notice_key(&mut self, action: Action) {
        let Some(kind) = self.stage.shown().notice.map(|n| n.kind) else {
            return;
        };
        let Some(app) = self.app_news.get(kind).map(|p| p.app) else {
            return;
        };
        *self.app_news.slot(kind) = None;
        let now = self.now_ms();
        let changed = self.stage.end(kind, now);
        self.after_stage(changed);
        if let Some(i) = self.apps.list.iter().position(|s| s.id == app) {
            self.app_event(i, Event::Press(action));
        }
    }

    pub(super) fn show_connected(&mut self, manifest: &Manifest) {
        let notice = Notice {
            text: manifest.title.clone(),
            ..Notice::new(Symbol::Check, Tint::Clear, tr!("apps.connected"))
        };
        self.show_app_notice(manifest.id, notice);
    }

    pub(super) fn app_notice(&self) -> Option<&Notice> {
        let kind = self.stage.shown().notice?.kind;
        self.app_news.get(kind).map(|p| &p.notice)
    }

    pub(super) fn app_notice_over_fullscreen(&self) -> bool {
        self.app_notice().is_some_and(|n| n.over_fullscreen)
    }

    /// After the stage changed: a notice that left it is forgotten, and its ring stops.
    pub(super) fn sync_app_news(&mut self) {
        for kind in KINDS {
            if !self.stage.has(kind) {
                *self.app_news.slot(kind) = None;
            }
        }
        let rings = self.app_news.ringing.is_some() || self.app_news.due.is_some();
        if !rings && std::mem::take(&mut self.app_news.sounding) {
            sound::silence();
        }
    }

    fn ribbons(&self) -> impl Iterator<Item = (AppPage, &Ribbon)> {
        self.apps.list.iter().flat_map(|s| {
            s.live.iter().flat_map(move |l| {
                l.ribbons.iter().map(move |r| {
                    let page = AppPage {
                        app: s.id,
                        tag: r.tag,
                    };
                    (page, r)
                })
            })
        })
    }

    /// The page and its app's place in the list.
    pub(super) fn ribbon(&self, page: AppPage) -> Option<(usize, &Ribbon)> {
        let i = self.apps.list.iter().position(|s| s.id == page.app)?;
        let live = self.apps.list[i].live.as_ref()?;
        live.ribbons
            .iter()
            .find(|r| r.tag == page.tag)
            .map(|r| (i, r))
    }

    pub(super) fn app_badges(&self) -> [Option<(Icon, bool)>; APP_BADGES] {
        let mut badges = [None; APP_BADGES];
        let shown = self.apps.list.iter().filter_map(|s| {
            let live = s.live.as_ref()?;
            Some((live.badge?, live.dim))
        });
        for (slot, badge) in badges.iter_mut().zip(shown) {
            *slot = Some(badge);
        }
        badges
    }

    /// Tells the ribbon what each app's page is now; where it goes is the ribbon's call.
    pub(super) fn sync_live(&mut self) {
        let mut wanted: Vec<(Activity, Presence)> = self
            .ribbons()
            .map(|(page, r)| {
                let presence = match r.reach {
                    Reach::Rest => Presence::Rest(REST_APP),
                    Reach::Swipe => Presence::SwipeOnly,
                    Reach::Ended => Presence::Ended,
                };
                (Activity::App(page), presence)
            })
            .collect();
        // A page no app gives any more (an alert that ended, an app turned off) leaves.
        let gone: Vec<(Activity, Presence)> = self
            .stage
            .app_pages()
            .filter(|&page| !wanted.iter().any(|(a, _)| *a == Activity::App(page)))
            .map(|page| (Activity::App(page), Presence::Absent))
            .collect();
        wanted.extend(gone);
        let now = self.now_ms();
        let mut changed = false;
        for (activity, presence) in wanted {
            if self.stage.presence(activity) != presence {
                changed |= self.stage.set_presence(activity, presence, now);
            }
        }
        if changed {
            self.after_stage(changed);
        }
    }

    pub(super) fn start_ring(&mut self, ring: crate::apps::Ring) {
        sound::ring(ring, self.settings.volume);
        self.app_news.sounding = true;
    }

    pub(super) fn app_ringing(&self) -> bool {
        self.app_news.sounding
    }

    /// A key on the app's page of the ribbon: the app hears it with its page closed.
    pub(super) fn press_ribbon_key(&mut self, action: Action) {
        let Activity::App(page) = self.stage.shown().activity else {
            return;
        };
        if let Some((i, _)) = self.ribbon(page) {
            self.app_event(i, Event::Press(action));
        }
    }

    pub(super) fn open_ribbon_app(&mut self) {
        let Activity::App(page) = self.stage.shown().activity else {
            return;
        };
        let Some((i, action)) = self.ribbon(page).map(|(i, r)| (i, r.action)) else {
            return;
        };
        let now = self.now_ms();
        let changed = self.stage.open_sheet(Sheet::Apps, now);
        self.after_stage(changed);
        if self.stage.shown().sheet == Some(Sheet::Apps) {
            self.launch_app(i);
            self.apps.from_ribbon = true;
            if let Some(action) = action {
                self.app_press(action);
            }
        }
    }
}
