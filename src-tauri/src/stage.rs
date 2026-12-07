//! What the island shows: the activity ribbon, the background and notices over it.
//!
//! Two layers: the **background** is the activity visible at rest, chosen by rest priorities or by the
//! user's swipe (a manual choice is remembered while it differs from the automatic one); **notices**
//! are shows over the background, for a few seconds or while relevant. They have their own queue and
//! priority, unrelated to the rest priority: e.g. a calendar event is nearly top as a notice and
//! nearly last at rest.
//!
//! One notice at a time: the shown one plays out its time and the most important waiting one
//! follows. Only a superior notice (an answer to the user's own action, a reminder, a ringing
//! alarm, a problem) cuts in over an ordinary one, and a timed one cut in on is gone for good. A
//! state (the viewer open, a recording, a download coming) only sits under the queue: whatever
//! outranks it shows over it, and it comes back after.
//!
//! Pure logic: time comes in as milliseconds.

use crate::gesture::{Dir, Edges};

/// The ribbon's order: timers, player, then the apps' pages as they came. Priorities never reorder it, so swiping is predictable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Timers,
    Player,
    /// A page an app shows while something goes on in it (an air raid alert, a running timer).
    App(AppPage),
}

/// The stage only tells pages apart: what they show is the island's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppPage {
    pub app: &'static str,
    pub tag: u16,
}

pub const REST_TIMERS: u8 = 10;
pub const REST_PLAYING: u8 = 20;
/// Something the user started in an app (a timer) shows at rest before the music.
pub const REST_APP: u8 = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Absent,
    Rest(u8),
    /// In the ribbon, but reachable only by swipe: e.g. a paused player.
    SwipeOnly,
    /// Out of the ribbon, but its page can still be shown: it stays while the cursor is on it
    /// (a stopwatch reset from its keys).
    Ended,
}

impl Presence {
    fn in_ribbon(self) -> bool {
        matches!(self, Self::Rest(_) | Self::SwipeOnly)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Alert,
    /// After Done the timers stay visible for 1.5 s: it shows the countdown restarted.
    AlertDone,
    Track,
    /// Music was just paused: shows the player didn't vanish, it stopped.
    Paused,
    Sound,
    Microphone,
    /// Screenshot shutter: a short countdown before the shot. Whoever posted it takes the shot.
    Shutter,
    Shot,
    /// The screenshot viewer is open. Not news but a state: it holds while the window is open.
    /// Any notice shows over it and leaves, and the state is back under it.
    Viewing,
    /// Held until the scanner closes; only a reminder and a problem show over it, other news waits.
    Scan,
    Countdown,
    Recording,
    Clip,
    Discarded,
    /// A check for an update is running: held until it ends.
    UpdateChecking,
    /// The check found nothing.
    UpdateDone,
    /// The answer to a button of the update window: postponed or skipped.
    UpdateAnswer,
    Warning,
    Failure,
    /// System notices (`crate::notify`), one per slot: a newer one replaces the shown one.
    LowCharge,
    CriticalCharge,
    /// Plugged in, unplugged, charged.
    Power,
    SlowCharge,
    /// Fast drain or high load.
    Usage,
    /// A download is coming: a state, held until nothing comes any more.
    Downloading,
    Download,
    /// Devices (`crate::devices`): connected with the picture and the battery, left, low.
    DeviceConnected,
    DeviceDisconnected,
    DeviceLow,
    /// Windows moved the sound or the microphone to another device.
    AudioSwitch,
    /// An app's news (`apps::Notice`) the user must not miss: it passes Do Not Disturb.
    AppUrgent,
    AppNews,
    /// An app's notice that rings until one of its keys is pressed (an alarm clock).
    AppRinging,
    /// The same for what is not urgent (a timer that ran out): it rings by the usual rules, and
    /// in Do Not Disturb it shows silently.
    AppDue,
}

impl NoticeKind {
    /// Whose news it is. `None` = a system indicator: it belongs to no activity and shows over whichever is on screen.
    pub fn activity(self) -> Option<Activity> {
        match self {
            Self::Alert | Self::AlertDone => Some(Activity::Timers),
            Self::Track | Self::Paused => Some(Activity::Player),
            Self::Sound
            | Self::Microphone
            | Self::Shutter
            | Self::Shot
            | Self::Viewing
            | Self::Scan
            | Self::Countdown
            | Self::Recording
            | Self::Clip
            | Self::Discarded
            | Self::UpdateChecking
            | Self::UpdateDone
            | Self::UpdateAnswer
            | Self::Warning
            | Self::Failure
            | Self::LowCharge
            | Self::CriticalCharge
            | Self::Power
            | Self::SlowCharge
            | Self::Usage
            | Self::Downloading
            | Self::Download
            | Self::DeviceConnected
            | Self::DeviceDisconnected
            | Self::DeviceLow
            | Self::AudioSwitch
            | Self::AppUrgent
            | Self::AppNews
            | Self::AppRinging
            | Self::AppDue => None,
        }
    }

    fn priority(self) -> u8 {
        match self {
            // An air raid alert goes before a reminder: the reminder waits a few seconds.
            // The user set it to ring: before an air raid alert, which stays up for minutes.
            Self::AppRinging => 102,
            Self::AppUrgent => 101,
            // The user's own timer: before ordinary news, after a reminder and the alerts.
            Self::AppDue => 63,
            Self::Alert => 100,
            // Right after a reminder: the computer is about to go off.
            Self::CriticalCharge => 95,
            Self::AlertDone => 90,
            // A problem comes before the card it is about: "stopped, disk full", then the file.
            Self::Failure => 86,
            Self::Warning => 85,
            // The user works with it right now; a problem still comes first.
            Self::Scan => 84,
            // A screenshot answers the button just pressed: more important than news.
            Self::Shutter | Self::Shot | Self::Countdown | Self::Clip => 80,
            Self::Sound | Self::Microphone | Self::Discarded => 70,
            // Answers the cable just plugged in, like the sound indicator.
            Self::AudioSwitch => 70,
            // Answers the plug just pulled, like the sound indicator.
            Self::Power => 70,
            Self::LowCharge | Self::DeviceLow => 62,
            Self::SlowCharge => 61,
            Self::UpdateAnswer => 75,
            Self::UpdateDone => 65,
            Self::UpdateChecking => 35,
            Self::Track
            | Self::Usage
            | Self::Download
            | Self::DeviceConnected
            | Self::DeviceDisconnected
            | Self::AppNews => 60,
            Self::Paused => 40,
            // A state ranks lowest: news briefly sits over it.
            Self::Viewing => 10,
            // Over the viewer status, under a recording: three states, one place.
            Self::Downloading => 11,
            // Recording hides the viewer status while it runs: both can't fit.
            Self::Recording => 12,
        }
    }

    /// How long a notice stays on screen. `None` = until the source removes it.
    fn duration_ms(self) -> Option<u64> {
        match self {
            Self::Alert
            | Self::Shutter
            | Self::Viewing
            | Self::Scan
            | Self::Countdown
            | Self::Recording
            | Self::UpdateChecking
            | Self::Downloading
            | Self::AppRinging
            | Self::AppDue => None,
            Self::UpdateDone => Some(3000),
            Self::UpdateAnswer => Some(5000),
            Self::AlertDone => Some(1500),
            Self::Shot | Self::Clip => Some(6000),
            Self::Sound | Self::Microphone | Self::Discarded => Some(2000),
            Self::Warning => Some(3000),
            Self::Failure => Some(5000),
            Self::Track => Some(5000),
            Self::Paused => Some(4000),
            // Each holds 1-1.5 s after its battery's or gauge's animation ends (`view/system.rs`).
            Self::LowCharge => Some(4000),
            Self::CriticalCharge => Some(6000),
            Self::Power => Some(4000),
            Self::SlowCharge => Some(5000),
            Self::Usage => Some(7000),
            Self::Download => Some(4000),
            // The connection's animation takes ~2 s of it (`view/device.rs`).
            Self::DeviceConnected => Some(5000),
            Self::DeviceDisconnected | Self::AudioSwitch => Some(2500),
            Self::DeviceLow => Some(3000),
            Self::AppUrgent => Some(10_000),
            Self::AppNews => Some(5000),
        }
    }

    /// How long a notice may wait in the queue; `None` — as long as it takes. Longer is stale: a track
    /// announce that waited behind a reminder is useless after the break.
    fn max_wait_ms(self) -> Option<u64> {
        match self {
            // A screenshot waits to be shown: its fate can only be decided on the card.
            Self::Alert
            | Self::Shutter
            | Self::Shot
            | Self::Viewing
            | Self::Scan
            | Self::Countdown
            | Self::Recording
            | Self::Clip
            // A problem is not news that goes stale: it waits until it can be shown.
            | Self::UpdateAnswer
            | Self::Warning
            | Self::Failure
            // The charge is still that low when the way is clear.
            | Self::CriticalCharge
            // Still coming when the way is clear.
            | Self::Downloading
            // Still true when the way is clear: an alert lasts long.
            | Self::AppUrgent
            | Self::AppRinging
            | Self::AppDue
            | Self::AppNews => None,
            // Nobody wants "checking" or "up to date" after the moment has passed.
            Self::UpdateChecking => Some(500),
            Self::UpdateDone => Some(2000),
            // An answer to a press is pointless once the press is forgotten.
            Self::AlertDone | Self::Paused | Self::Sound | Self::Microphone | Self::Discarded => {
                Some(1000)
            }
            Self::Power | Self::AudioSwitch => Some(1000),
            // News of the moment: still worth showing after the notice ahead of it.
            Self::Track
            | Self::LowCharge
            | Self::SlowCharge
            | Self::Usage
            | Self::Download
            | Self::DeviceConnected
            | Self::DeviceDisconnected
            | Self::DeviceLow => Some(10_000),
        }
    }

    /// A priority notice breaks through the island being hidden from the tray,
    /// as Windows priority notifications break through Do Not Disturb.
    pub fn is_priority(self) -> bool {
        matches!(
            self,
            Self::Alert | Self::Failure | Self::CriticalCharge | Self::AppUrgent | Self::AppRinging
        )
    }

    /// Shown over a fullscreen app whatever the fullscreen setting says.
    pub fn breaks_fullscreen(self) -> bool {
        self == Self::CriticalCharge
    }

    pub fn is_problem(self) -> bool {
        matches!(self, Self::Warning | Self::Failure)
    }

    /// Passes the island's Do Not Disturb: a priority notice and replies to the user's own actions
    /// (Done, sound muted by key). Self-arriving news (track announce, player pause) doesn't pass.
    fn passes_quiet(self) -> bool {
        !matches!(
            self,
            Self::Track
                | Self::Paused
                | Self::UpdateChecking
                | Self::UpdateDone
                | Self::LowCharge
                | Self::Power
                | Self::SlowCharge
                | Self::Usage
                | Self::Downloading
                | Self::Download
                | Self::DeviceConnected
                | Self::DeviceDisconnected
                | Self::DeviceLow
                | Self::AudioSwitch
                | Self::AppNews
        )
    }

    /// Cuts in over an ordinary notice at once, instead of waiting for it to end. Superior
    /// notices don't cut in over each other: they wait by priority.
    fn superior(self) -> bool {
        matches!(
            self,
            Self::Shutter
                | Self::Shot
                | Self::Countdown
                | Self::Clip
                | Self::Discarded
                | Self::Sound
                | Self::Microphone
                | Self::Scan
                | Self::Alert
                | Self::AlertDone
                | Self::AppRinging
                | Self::AppUrgent
                | Self::CriticalCharge
                | Self::Warning
                | Self::Failure
                | Self::UpdateAnswer
                | Self::Power
                | Self::AudioSwitch
        )
    }

    /// Held by the island while something goes on, under the queue rather than in it.
    fn state(self) -> bool {
        matches!(
            self,
            Self::Viewing | Self::Scan | Self::Recording | Self::Downloading | Self::UpdateChecking
        )
    }

    /// A reminder can't be swiped away: it is closed by Done or by time; an alarm and a timer's
    /// end wait for one of their keys; the shutter and the countdown are about to act.
    fn swipeable(self) -> bool {
        !matches!(
            self,
            Self::Alert | Self::Shutter | Self::Countdown | Self::AppRinging | Self::AppDue
        )
    }

    /// Swiped away, it follows the finger and flies off (left, right or up), and only a longer
    /// swipe takes it: a card holds the file just made, a stray move must not lose it.
    fn flings(self) -> bool {
        matches!(self, Self::Shot | Self::Clip)
    }

    /// A state held by the island: it can't be swiped away or paged through,
    /// but the control center opens over it.
    fn fixed(self) -> bool {
        matches!(self, Self::Viewing | Self::Scan | Self::Recording)
    }

    /// A swipe only takes it away. Reminders and track news page with their activity, so they are excluded.
    fn dismissable(self) -> bool {
        self.activity().is_none() && self.swipeable() && !self.fixed()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownNotice {
    /// Same id = same show: an extension doesn't restart the appear animation.
    pub id: u64,
    pub kind: NoticeKind,
}

/// What is pulled out of the island over the ribbon: down the control center, up the apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    Controls,
    Apps,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub activity: Activity,
    pub notice: Option<ShownNotice>,
    pub sheet: Option<Sheet>,
}

#[derive(Debug)]
struct Notice {
    id: u64,
    kind: NoticeKind,
    posted: u64,
    /// When it first reached the screen. The deadline keeps running even if it is covered.
    shown_at: Option<u64>,
}

pub struct Stage {
    /// In the ribbon's order. The timers and the player are always here; an app's page only
    /// while it is in the ribbon or kept under the cursor.
    ribbon: Vec<(Activity, Presence)>,
    manual: Option<Activity>,
    /// The page the cursor is on, kept after it stopped showing at rest or left the ribbon: the
    /// island doesn't change under the cursor. Until the cursor leaves or the user swipes.
    linger: Option<Activity>,
    notices: Vec<Notice>,
    held: bool,
    sheet: Option<Sheet>,
    quiet: bool,
    next_id: u64,
    shown: Shown,
    /// Notices that reached the screen for the first time since the island last asked: their
    /// sound plays now.
    appeared: Vec<NoticeKind>,
}

impl Default for Stage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage {
    pub fn new() -> Self {
        Self {
            ribbon: vec![
                (Activity::Timers, Presence::Rest(REST_TIMERS)),
                (Activity::Player, Presence::Absent),
            ],
            manual: None,
            linger: None,
            notices: Vec::new(),
            held: false,
            sheet: None,
            quiet: false,
            next_id: 1,
            shown: Shown {
                activity: Activity::Timers,
                notice: None,
                sheet: None,
            },
            appeared: Vec::new(),
        }
    }

    pub fn shown(&self) -> Shown {
        self.shown
    }

    pub fn presence(&self, activity: Activity) -> Presence {
        self.ribbon
            .iter()
            .find(|(a, _)| *a == activity)
            .map_or(Presence::Absent, |(_, p)| *p)
    }

    pub fn app_pages(&self) -> impl Iterator<Item = AppPage> + '_ {
        self.order().filter_map(|a| match a {
            Activity::App(page) => Some(page),
            _ => None,
        })
    }

    fn order(&self) -> impl Iterator<Item = Activity> + '_ {
        self.ribbon.iter().map(|(a, _)| *a)
    }

    /// All state-changing methods return true if what is on screen changed.
    pub fn set_presence(&mut self, activity: Activity, presence: Presence, now: u64) -> bool {
        let under_cursor = self.held
            && self.sheet.is_none()
            && self.shown.notice.is_none()
            && self.shown.activity == activity;
        match self.ribbon.iter_mut().find(|(a, _)| *a == activity) {
            Some(entry) => entry.1 = presence,
            None if presence.in_ribbon() => self.ribbon.push((activity, presence)),
            None => {}
        }
        match presence {
            Presence::SwipeOnly | Presence::Ended if under_cursor => self.linger = Some(activity),
            Presence::Absent if self.linger == Some(activity) => self.linger = None,
            _ => {}
        }
        if !presence.in_ribbon() {
            self.notices.retain(|n| n.kind.activity() != Some(activity));
        }
        self.settle(now)
    }

    /// A new notice. If one already exists it is extended, not shown again.
    pub fn post(&mut self, kind: NoticeKind, now: u64) -> bool {
        if kind.activity().is_some_and(|a| !self.present(a)) {
            return false;
        }
        // In quiet mode such news doesn't wait in the queue: it is no longer needed afterwards.
        if self.quiet && !kind.passes_quiet() {
            return false;
        }
        match self.notices.iter_mut().find(|n| n.kind == kind) {
            Some(n) if n.shown_at.is_some() => n.shown_at = Some(now),
            Some(n) => n.posted = now,
            None => {
                self.notices.push(Notice {
                    id: self.next_id,
                    kind,
                    posted: now,
                    shown_at: None,
                });
                self.next_id += 1;
            }
        }
        self.settle(now)
    }

    pub fn end(&mut self, kind: NoticeKind, now: u64) -> bool {
        self.notices.retain(|n| n.kind != kind);
        self.settle(now)
    }

    pub fn take_appeared(&mut self) -> Vec<NoticeKind> {
        std::mem::take(&mut self.appeared)
    }

    pub fn has(&self, kind: NoticeKind) -> bool {
        self.notices.iter().any(|n| n.kind == kind)
    }

    pub fn hold(&mut self, held: bool, now: u64) -> bool {
        self.held = held;
        if !held {
            self.linger = None;
        }
        self.settle(now)
    }

    pub fn tick(&mut self, now: u64) -> bool {
        self.settle(now)
    }

    /// A sheet opens over everything except a reminder; one replaces the other.
    /// While it is open, non-priority notices wait in the queue.
    pub fn open_sheet(&mut self, sheet: Sheet, now: u64) -> bool {
        if !self.can_swipe() {
            return false;
        }
        // Whoever reaches for a sheet has seen the problem: it must not push the sheet away.
        self.notices.retain(|n| !n.kind.is_problem());
        self.sheet = Some(sheet);
        self.settle(now)
    }

    pub fn close_sheet(&mut self, now: u64) -> bool {
        self.sheet = None;
        self.settle(now)
    }

    /// Do Not Disturb: turning it on removes a shown self-arriving news item.
    pub fn set_quiet(&mut self, quiet: bool, now: u64) -> bool {
        self.quiet = quiet;
        if quiet {
            self.notices.retain(|n| n.kind.passes_quiet());
        }
        self.settle(now)
    }

    pub fn can_swipe(&self) -> bool {
        self.shown.notice.is_none_or(|n| n.kind.swipeable())
    }

    pub fn neighbor(&self, dir: Dir) -> Option<Activity> {
        let order: Vec<Activity> = self.order().collect();
        let i = order
            .iter()
            .position(|&a| a == self.shown.activity)
            .unwrap_or(0);
        let present = |a: &&Activity| self.present(**a);
        match dir {
            Dir::Prev => order[..i].iter().rev().find(present).copied(),
            Dir::Next => order[i + 1..].iter().find(present).copied(),
        }
    }

    pub fn ribbon_position(&self) -> (usize, usize) {
        let present: Vec<Activity> = self.order().filter(|&a| self.present(a)).collect();
        let current = present
            .iter()
            .position(|&a| a == self.shown.activity)
            .unwrap_or(0);
        (present.len(), current)
    }

    /// Where one can swipe from here. From a sheet only back the way it came, to close it: a
    /// sheet isn't a ribbon activity, so paging from it isn't allowed. Whether there are any apps
    /// to pull up is the island's to say.
    pub fn edges(&self) -> Edges {
        if !self.can_swipe() {
            return Edges::default();
        }
        if let Some(sheet) = self.sheet {
            return Edges {
                up: sheet == Sheet::Controls,
                down: sheet == Sheet::Apps,
                sheet: true,
                ..Edges::default()
            };
        }
        if self.shows_dismissable() {
            return Edges {
                dismiss: true,
                fling: self.shown.notice.is_some_and(|n| n.kind.flings()),
                ..Edges::default()
            };
        }
        if self.shows_fixed() {
            return Edges {
                down: true,
                up: true,
                ..Edges::default()
            };
        }
        Edges {
            prev: self.neighbor(Dir::Prev).is_some(),
            next: self.neighbor(Dir::Next).is_some(),
            down: true,
            up: true,
            sheet: false,
            dismiss: false,
            fling: false,
        }
    }

    pub fn dismiss(&mut self, now: u64) -> bool {
        match self.shown.notice {
            Some(shown) if self.shows_dismissable() => {
                self.notices.retain(|n| n.id != shown.id);
                self.settle(now)
            }
            _ => false,
        }
    }

    /// Swipe to a neighbour. The neighbour becomes the manual background choice; a shown notice is swiped away.
    pub fn step(&mut self, dir: Dir, now: u64) -> bool {
        if self.shows_dismissable() {
            return self.dismiss(now);
        }
        if !self.can_swipe() || self.sheet.is_some() || self.shows_fixed() {
            return false;
        }
        let Some(target) = self.neighbor(dir) else {
            return false;
        };
        if let Some(shown) = self.shown.notice {
            self.notices.retain(|n| n.id != shown.id);
        }
        self.manual = Some(target);
        self.linger = None;
        self.settle(now)
    }

    pub fn next_wake(&self) -> Option<u64> {
        let top = self.shown.notice.map(|n| n.id);
        self.notices
            .iter()
            .filter_map(|n| match n.shown_at {
                Some(_) if self.held && Some(n.id) == top => None,
                Some(at) => n.kind.duration_ms().map(|d| at + d),
                None => n.kind.max_wait_ms().map(|s| n.posted + s),
            })
            .min()
    }

    fn shows_dismissable(&self) -> bool {
        self.sheet.is_none() && self.shown.notice.is_some_and(|n| n.kind.dismissable())
    }

    fn shows_fixed(&self) -> bool {
        self.shown.notice.is_some_and(|n| n.kind.fixed())
    }

    fn present(&self, activity: Activity) -> bool {
        self.presence(activity).in_ribbon() || self.linger == Some(activity)
    }

    /// Background without a manual choice: the highest rest priority, on a tie the one further left in the ribbon.
    fn auto_rest(&self) -> Activity {
        let mut best = (Activity::Timers, 0u8);
        for &(a, presence) in &self.ribbon {
            if let Presence::Rest(p) = presence
                && p > best.1
            {
                best = (a, p);
            }
        }
        best.0
    }

    fn settle(&mut self, now: u64) -> bool {
        // An app's page that left the ribbon and isn't kept under the cursor gives up its place:
        // if it comes again, it comes at the end.
        let linger = self.linger;
        self.ribbon.retain(|&(a, p)| {
            matches!(a, Activity::Timers | Activity::Player) || p.in_ribbon() || linger == Some(a)
        });
        let top = self.shown.notice.map(|n| n.id);
        let held = self.held;
        self.notices.retain(|n| match n.shown_at {
            Some(_) if held && Some(n.id) == top => true,
            Some(at) => n.kind.duration_ms().is_none_or(|d| now < at + d),
            None => n.kind.max_wait_ms().is_none_or(|s| now < n.posted + s),
        });

        // A manual choice lives while it changes anything: if it matches the automatic one, forget it.
        if let Some(m) = self.manual
            && (!self.present(m) || m == self.auto_rest())
        {
            self.manual = None;
        }

        let background = self
            .linger
            .or(self.manual)
            .unwrap_or_else(|| self.auto_rest());
        let present: Vec<Activity> = self.order().filter(|&a| self.present(a)).collect();
        let sheet = self.sheet.is_some();
        // While a sheet is open only a priority notice can break through.
        let visible = |n: &&mut Notice| {
            n.kind.activity().is_none_or(|a| present.contains(&a))
                && (!sheet || n.kind.is_priority())
        };
        let best = self
            .notices
            .iter_mut()
            .enumerate()
            .filter(|(_, n)| visible(n))
            .max_by(|(_, a), (_, b)| {
                a.kind
                    .priority()
                    .cmp(&b.kind.priority())
                    .then(b.posted.cmp(&a.posted))
            })
            .map(|(i, _)| i);
        let on_screen = self.shown.notice.and_then(|shown| {
            self.notices
                .iter_mut()
                .enumerate()
                .find(|(_, n)| n.id == shown.id)
                .filter(|(_, n)| visible(n))
                .map(|(i, _)| i)
        });
        let pick = match (on_screen, best) {
            (Some(now_on), Some(best)) if now_on != best => {
                let (on, next) = (self.notices[now_on].kind, self.notices[best].kind);
                if on.state() {
                    Some(best)
                } else if next.superior() && !on.superior() {
                    // Cut in on: a timed show doesn't come back for the rest of its time; one
                    // held by its source (a timer's end) waits under it.
                    if on.duration_ms().is_some() {
                        self.notices.remove(now_on);
                        Some(if now_on < best { best - 1 } else { best })
                    } else {
                        Some(best)
                    }
                } else {
                    Some(now_on)
                }
            }
            (Some(now_on), _) => Some(now_on),
            (None, best) => best,
        };
        let shown = match pick.map(|i| &mut self.notices[i]) {
            Some(n) => {
                if n.shown_at.is_none() {
                    n.shown_at = Some(now);
                    self.appeared.push(n.kind);
                }
                if n.kind.is_priority() {
                    self.sheet = None;
                }
                Shown {
                    activity: n.kind.activity().unwrap_or(background),
                    notice: Some(ShownNotice {
                        id: n.id,
                        kind: n.kind,
                    }),
                    sheet: self.sheet,
                }
            }
            None => Shown {
                activity: background,
                notice: None,
                sheet: self.sheet,
            },
        };
        let changed = shown != self.shown;
        self.shown = shown;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Activity::*;
    use NoticeKind::*;

    fn kind(s: &Stage) -> Option<NoticeKind> {
        s.shown().notice.map(|n| n.kind)
    }

    fn playing(s: &mut Stage, now: u64) {
        s.set_presence(Player, Presence::Rest(REST_PLAYING), now);
    }

    /// 0: an air raid alert, 1: a timer, 2: a stopwatch.
    fn page(tag: u16) -> Activity {
        let app = if tag == 0 { "air_alarm" } else { "clock" };
        Activity::App(AppPage { app, tag })
    }

    #[test]
    fn timers_are_home() {
        let s = Stage::new();
        assert_eq!(s.shown().activity, Timers);
        assert_eq!(
            s.edges(),
            Edges {
                down: true,
                up: true,
                ..Edges::default()
            }
        );
        assert_eq!(s.ribbon_position(), (1, 0));
    }

    #[test]
    fn open_menu_only_closes_and_does_not_swipe() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        assert!(s.open_sheet(Sheet::Controls, 0));
        assert!(s.shown().sheet.is_some());
        assert_eq!(
            s.edges(),
            Edges {
                up: true,
                sheet: true,
                ..Edges::default()
            }
        );
        assert!(!s.step(Dir::Prev, 10));
        assert!(s.close_sheet(20));
        assert_eq!(
            (s.shown().activity, s.shown().sheet.is_some()),
            (Player, false)
        );
    }

    #[test]
    fn the_apps_close_downward_and_one_sheet_replaces_the_other() {
        let mut s = Stage::new();
        assert!(s.open_sheet(Sheet::Apps, 0));
        assert_eq!(
            s.edges(),
            Edges {
                down: true,
                sheet: true,
                ..Edges::default()
            }
        );
        assert!(s.open_sheet(Sheet::Controls, 10));
        assert_eq!(s.shown().sheet, Some(Sheet::Controls));
        assert!(s.close_sheet(20));
        assert_eq!(s.shown().sheet, None);
    }

    #[test]
    fn a_ringing_notice_stays_until_answered_and_comes_through_everything() {
        let mut s = Stage::new();
        s.set_quiet(true, 0);
        s.open_sheet(Sheet::Apps, 0);
        assert!(s.post(NoticeKind::AppRinging, 10));
        let shown = s.shown();
        assert_eq!(shown.notice.map(|n| n.kind), Some(NoticeKind::AppRinging));
        assert_eq!(shown.sheet, None, "a priority notice closes the sheet");
        assert!(!s.step(Dir::Next, 20), "only its keys take it away");
        assert!(!s.tick(3_600_000));
        assert!(s.end(NoticeKind::AppRinging, 3_600_001));
        assert_eq!(s.shown().notice, None);
    }

    #[test]
    fn superior_notices_wait_for_each_other_and_none_is_lost() {
        let mut s = Stage::new();
        s.post(AppUrgent, 0);
        s.post(AppRinging, 10);
        assert_eq!(kind(&s), Some(AppUrgent), "an air raid alert isn't cut short");
        s.tick(10_000);
        assert_eq!(kind(&s), Some(AppRinging));
    }

    #[test]
    fn a_timer_s_end_waits_behind_a_reminder_and_shows_in_do_not_disturb() {
        let mut s = Stage::new();
        s.set_quiet(true, 0);
        assert!(s.post(NoticeKind::AppDue, 0));
        s.post(NoticeKind::AppUrgent, 10);
        assert_eq!(
            s.shown().notice.map(|n| n.kind),
            Some(NoticeKind::AppUrgent)
        );
        s.tick(60_000);
        assert_eq!(
            s.shown().notice.map(|n| n.kind),
            Some(NoticeKind::AppDue),
            "still there after the alert's seconds"
        );
        assert!(!NoticeKind::AppDue.is_priority());
    }

    #[test]
    fn an_app_s_page_at_rest_goes_before_the_music() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        assert_eq!(s.shown().activity, Activity::Player);
        s.set_presence(page(1), Presence::Rest(REST_APP), 10);
        assert_eq!(s.shown().activity, page(1));
        assert_eq!(s.ribbon_position(), (3, 2));
    }

    #[test]
    fn track_waits_while_menu_is_open() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.open_sheet(Sheet::Controls, 0);
        s.post(Track, 100);
        assert_eq!(kind(&s), None);
        s.close_sheet(1000);
        assert_eq!(kind(&s), Some(Track));
    }

    #[test]
    fn indicator_shows_over_the_current_activity() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        assert!(s.post(Sound, 100));
        assert_eq!((s.shown().activity, kind(&s)), (Player, Some(Sound)));
        s.tick(2100);
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn quiet_drops_news_but_not_answers_to_the_user() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Track, 0);
        assert!(s.set_quiet(true, 10));
        assert_eq!(kind(&s), None, "показанный анонс снят");
        assert!(!s.post(Track, 20));
        assert!(!s.post(Paused, 30));
        assert!(s.post(Microphone, 40));
        assert_eq!(kind(&s), Some(Microphone));
        s.post(Alert, 50);
        s.tick(2040);
        assert_eq!(kind(&s), Some(Alert), "after the indicator's two seconds");
        s.set_quiet(false, 60);
        s.end(Alert, 70);
        assert!(s.post(Track, 3000));
    }

    #[test]
    fn screenshot_card_waits_for_the_alert_and_then_lasts() {
        let mut s = Stage::new();
        s.set_quiet(true, 0);
        assert!(s.post(Shutter, 0), "проходит «Не беспокоить»");
        assert!(!s.can_swipe());
        s.post(Alert, 100);
        s.end(Shutter, 500);
        s.post(Shot, 500);
        assert_eq!(kind(&s), Some(Alert));
        s.tick(60_000);
        assert!(s.has(Shot), "карточка не устаревает в очереди");
        s.end(Alert, 60_000);
        assert_eq!(kind(&s), Some(Shot));
        s.tick(66_000);
        assert!(!s.has(Shot));
    }

    #[test]
    fn viewing_stays_under_news_and_cannot_be_swiped_away() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        assert!(s.post(Viewing, 0));
        assert_eq!(kind(&s), Some(Viewing));
        assert_eq!(s.next_wake(), None, "держится, пока окно открыто");
        assert_eq!(
            s.edges(),
            Edges {
                down: true,
                up: true,
                ..Edges::default()
            },
            "ленту не листать, меню — можно"
        );
        assert!(!s.step(Dir::Prev, 10));

        s.post(Track, 100);
        assert_eq!(kind(&s), Some(Track), "новость поверх");
        s.tick(5100);
        assert_eq!(kind(&s), Some(Viewing), "и снова состояние");

        assert!(s.open_sheet(Sheet::Controls, 6000));
        assert!(s.shown().sheet.is_some());
        s.close_sheet(7000);
        assert_eq!(kind(&s), Some(Viewing));
        s.end(Viewing, 8000);
        assert_eq!((s.shown().activity, kind(&s)), (Player, None));
    }

    #[test]
    fn the_scanner_holds_news_back_but_not_a_reminder() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        assert!(s.post(Scan, 0));
        assert_eq!(s.next_wake(), None, "держится, пока сканер открыт");
        s.post(Track, 100);
        assert_eq!(kind(&s), Some(Scan), "новость ждёт");
        s.post(Alert, 200);
        assert_eq!(kind(&s), Some(Alert), "напоминание поверх");
        s.end(Alert, 300);
        assert_eq!(kind(&s), Some(Scan));
        s.end(Scan, 400);
        assert_eq!(kind(&s), Some(Track), "новость после сканера");
    }

    #[test]
    fn alert_closes_menu_and_menu_does_not_open_over_it() {
        let mut s = Stage::new();
        s.open_sheet(Sheet::Controls, 0);
        assert!(s.post(Alert, 100));
        assert!(!s.shown().sheet.is_some());
        assert_eq!(kind(&s), Some(Alert));
        assert!(!s.open_sheet(Sheet::Controls, 200));
        assert_eq!(s.edges(), Edges::default());
    }

    #[test]
    fn ribbon_position_counts_present_activities() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        assert_eq!(s.ribbon_position(), (2, 1));
        s.step(Dir::Prev, 10);
        assert_eq!(s.ribbon_position(), (2, 0));
    }

    #[test]
    fn playing_music_takes_rest_and_pause_returns_to_timers() {
        let mut s = Stage::new();
        assert!(s.set_presence(Player, Presence::Rest(REST_PLAYING), 0));
        assert_eq!(s.shown().activity, Player);
        assert!(s.set_presence(Player, Presence::SwipeOnly, 10));
        assert_eq!(s.shown().activity, Timers);
        assert_eq!(s.neighbor(Dir::Next), Some(Player));
    }

    #[test]
    fn track_notice_shows_player_for_five_seconds() {
        let mut s = Stage::new();
        s.set_presence(Player, Presence::SwipeOnly, 0);
        s.post(Track, 0);
        assert_eq!((s.shown().activity, kind(&s)), (Player, Some(Track)));
        assert_eq!(s.next_wake(), Some(5000));
        assert!(!s.tick(4999));
        assert!(s.tick(5000));
        assert_eq!((s.shown().activity, kind(&s)), (Timers, None));
    }

    #[test]
    fn repost_extends_the_same_notice() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Track, 0);
        let id = s.shown().notice.unwrap().id;
        s.post(Track, 2000);
        assert_eq!(s.shown().notice.unwrap().id, id);
        s.tick(6000);
        assert_eq!(kind(&s), Some(Track));
        s.tick(7000);
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn alert_overrides_everything_and_cannot_be_swiped() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Alert, 0);
        assert_eq!((s.shown().activity, kind(&s)), (Timers, Some(Alert)));
        assert!(!s.can_swipe());
        assert!(!s.step(Dir::Next, 10));

        s.end(Alert, 30_000);
        s.post(AlertDone, 30_000);
        assert_eq!(kind(&s), Some(AlertDone));
        s.tick(31_500);
        assert_eq!((s.shown().activity, kind(&s)), (Player, None));
    }

    #[test]
    fn track_waiting_behind_alert_goes_stale() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Alert, 0);
        s.post(Track, 1000);
        assert_eq!(kind(&s), Some(Alert));
        s.tick(10_000);
        s.end(Alert, 20_000);
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn track_preempted_by_alert_expires_meanwhile() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Track, 0);
        s.post(Alert, 1000);
        s.end(Alert, 6000);
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn pointer_on_island_keeps_notice_open() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Track, 0);
        s.hold(true, 1000);
        assert_eq!(s.next_wake(), None);
        s.tick(10_000);
        assert_eq!(kind(&s), Some(Track));
        assert!(s.hold(false, 11_000));
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn manual_choice_is_remembered_while_it_differs_from_auto() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        assert!(s.step(Dir::Prev, 0));
        assert_eq!(s.shown().activity, Timers);

        s.post(Track, 100);
        assert_eq!(s.shown().activity, Player);
        s.tick(5100);
        assert_eq!(s.shown().activity, Timers);

        // Music stopped: the automatic choice would also pick timers, so the manual choice is forgotten.
        s.set_presence(Player, Presence::SwipeOnly, 4000);
        playing(&mut s, 5000);
        assert_eq!(s.shown().activity, Player);
    }

    #[test]
    fn swipe_dismisses_shown_notice() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Track, 0);
        assert_eq!(kind(&s), Some(Track));
        s.step(Dir::Prev, 10);
        assert_eq!((s.shown().activity, kind(&s)), (Timers, None));
    }

    #[test]
    fn absent_activity_loses_notices_and_manual_choice() {
        let mut s = Stage::new();
        s.set_presence(Player, Presence::SwipeOnly, 0);
        s.step(Dir::Next, 0);
        s.post(Paused, 0);
        s.set_presence(Player, Presence::Absent, 10);
        assert_eq!((s.shown().activity, kind(&s)), (Timers, None));
        assert!(!s.post(Track, 20));
    }

    #[test]
    fn a_notice_waits_for_the_shown_one_to_end_and_goes_stale_in_time() {
        let mut s = Stage::new();
        s.set_presence(Player, Presence::SwipeOnly, 0);
        s.post(Paused, 0);
        s.post(Track, 100);
        assert_eq!(kind(&s), Some(Paused), "news doesn't cut in on news");
        s.tick(4000);
        assert_eq!(kind(&s), Some(Track));
        s.tick(9000);
        assert_eq!(kind(&s), None);
        s.post(Usage, 10_000);
        s.post(DeviceConnected, 10_050);
        s.post(Track, 10_100);
        s.tick(17_000);
        assert_eq!(kind(&s), Some(DeviceConnected), "the older of the two");
        s.tick(22_000);
        assert_eq!(kind(&s), None, "the track waited past its ten seconds");
    }

    #[test]
    fn a_superior_notice_cuts_in_and_the_cut_one_never_comes_back() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Track, 0);
        s.post(Sound, 100);
        assert_eq!(kind(&s), Some(Sound));
        s.tick(2100);
        assert_eq!(kind(&s), None, "the track's last three seconds are gone");
    }

    #[test]
    fn only_a_notice_s_first_showing_is_new() {
        let mut s = Stage::new();
        s.post(AppDue, 0);
        assert_eq!(s.take_appeared(), [AppDue]);
        s.post(Alert, 10);
        assert_eq!(kind(&s), Some(Alert), "a reminder cuts in on a timer's end");
        assert_eq!(s.take_appeared(), [Alert]);
        s.end(Alert, 20);
        assert_eq!(kind(&s), Some(AppDue), "held by its source, it comes back");
        assert!(s.take_appeared().is_empty(), "and doesn't sound again");
    }

    #[test]
    fn recording_stays_under_news_and_opens_the_menu() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Recording, 0);
        assert_eq!(kind(&s), Some(Recording));
        assert_eq!(s.next_wake(), None, "запись держится, пока её не остановят");
        assert!(!s.step(Dir::Next, 10));
        assert!(s.open_sheet(Sheet::Controls, 20));
        s.close_sheet(30);
        s.post(Alert, 40);
        assert_eq!(kind(&s), Some(Alert));
        s.end(Alert, 50);
        assert_eq!(kind(&s), Some(Recording));
    }

    #[test]
    fn problem_comes_before_the_card_and_the_card_follows() {
        let mut s = Stage::new();
        s.post(Recording, 0);
        assert!(s.post(Warning, 100));
        s.post(Clip, 100);
        assert_eq!(kind(&s), Some(Warning));
        s.tick(3100);
        // The card counts its six seconds from the moment it is seen.
        assert_eq!(kind(&s), Some(Clip));
        s.tick(9000);
        assert_eq!(kind(&s), Some(Clip));
        s.tick(9200);
        assert_eq!(kind(&s), Some(Recording));
    }

    #[test]
    fn problem_waits_for_the_alert_and_is_not_lost() {
        let mut s = Stage::new();
        s.post(Alert, 0);
        s.post(Failure, 100);
        assert_eq!(kind(&s), Some(Alert));
        s.end(Alert, 60_000);
        assert_eq!(kind(&s), Some(Failure));
        s.tick(64_900);
        assert_eq!(kind(&s), Some(Failure));
        s.tick(65_100);
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn failure_closes_the_menu_and_a_warning_waits_for_it() {
        let mut s = Stage::new();
        s.open_sheet(Sheet::Controls, 0);
        assert!(!s.post(Warning, 100));
        assert!(s.shown().sheet.is_some());
        assert!(s.post(Failure, 200));
        assert!(!s.shown().sheet.is_some());
        assert_eq!(kind(&s), Some(Failure));
        assert!(Failure.is_priority() && !Warning.is_priority());
    }

    #[test]
    fn opening_the_menu_dismisses_a_problem() {
        let mut s = Stage::new();
        s.post(Failure, 0);
        assert!(s.open_sheet(Sheet::Controls, 100));
        assert!(s.shown().sheet.is_some());
        assert!(!s.has(Failure));
    }

    #[test]
    fn hovered_problem_stays_and_a_swipe_dismisses_it() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Warning, 0);
        s.hold(true, 100);
        s.tick(60_000);
        assert_eq!(kind(&s), Some(Warning));
        s.hold(false, 60_000);
        assert_eq!(kind(&s), None);
        s.post(Failure, 61_000);
        assert!(s.can_swipe());
        s.step(Dir::Prev, 61_100);
        assert!(!s.has(Failure));
    }

    #[test]
    fn recording_hides_the_viewer_status_while_it_runs() {
        let mut s = Stage::new();
        s.post(Viewing, 0);
        s.post(Recording, 10);
        assert_eq!(kind(&s), Some(Recording));
        s.end(Recording, 20);
        assert_eq!(kind(&s), Some(Viewing));
    }

    #[test]
    fn clip_card_shows_over_recording_for_six_seconds() {
        let mut s = Stage::new();
        s.post(Recording, 0);
        s.post(Clip, 100);
        assert_eq!(kind(&s), Some(Clip));
        assert!(s.edges().dismiss && s.edges().fling, "it flies off a long swipe");
        s.tick(6100);
        assert_eq!(kind(&s), Some(Recording));
    }

    #[test]
    fn the_critical_charge_comes_right_after_a_reminder_and_through_everything() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Track, 0);
        s.post(Usage, 0);
        s.post(CriticalCharge, 10);
        assert_eq!(kind(&s), Some(CriticalCharge));
        s.post(Alert, 20);
        s.tick(6010);
        assert_eq!(kind(&s), Some(Alert), "right after it");

        let mut quiet = Stage::new();
        quiet.set_quiet(true, 0);
        for k in [LowCharge, Power, SlowCharge, Usage] {
            assert!(!quiet.post(k, 0), "{k:?}");
        }
        quiet.open_sheet(Sheet::Controls, 0);
        quiet.post(CriticalCharge, 0);
        assert_eq!(kind(&quiet), Some(CriticalCharge));
        assert!(!quiet.shown().sheet.is_some());
    }

    #[test]
    fn a_swipe_over_a_notice_only_takes_it_away() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Downloading, 0);
        s.post(Usage, 0);
        assert_eq!(
            s.edges(),
            Edges {
                dismiss: true,
                ..Edges::default()
            },
            "ни листать, ни открыть центр управления"
        );
        assert!(s.dismiss(100));
        assert_eq!((s.shown().activity, kind(&s)), (Player, Some(Downloading)));
        assert!(s.step(Dir::Prev, 200), "шаг тоже только убирает");
        assert_eq!((s.shown().activity, kind(&s)), (Player, None));

        s.post(Track, 300);
        assert!(!s.edges().dismiss, "анонс трека листается с плеером");
        assert!(!s.dismiss(400));
    }

    #[test]
    fn a_coming_download_holds_under_news_and_a_recording() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.post(Viewing, 0);
        s.post(Downloading, 0);
        assert_eq!(kind(&s), Some(Downloading), "над окном просмотра");
        assert_eq!(s.next_wake(), None, "держится, пока идёт загрузка");
        s.post(Download, 100);
        assert_eq!(kind(&s), Some(Download));
        s.post(Download, 3_000);
        s.tick(6_000);
        assert_eq!(kind(&s), Some(Download), "новый файл продлевает показ");
        s.tick(7_000);
        assert_eq!(kind(&s), Some(Downloading));
        s.post(Recording, 7_000);
        assert_eq!(kind(&s), Some(Recording), "запись важнее");
        s.end(Recording, 8_000);
        assert!(s.can_swipe());
        s.step(Dir::Prev, 8_100);
        assert!(!s.has(Downloading), "смахивается");

        let mut quiet = Stage::new();
        quiet.set_quiet(true, 0);
        assert!(!quiet.post(Downloading, 0));
        assert!(!quiet.post(Download, 0));
    }

    #[test]
    fn device_news_is_quiet_in_do_not_disturb_and_holds_through_its_animation() {
        let mut quiet = Stage::new();
        quiet.set_quiet(true, 0);
        for k in [DeviceConnected, DeviceDisconnected, DeviceLow, AudioSwitch] {
            assert!(!quiet.post(k, 0), "{k:?}");
        }
        let mut s = Stage::new();
        s.post(DeviceConnected, 0);
        s.tick(4_900);
        assert_eq!(kind(&s), Some(DeviceConnected));
        s.tick(5_100);
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn a_newer_system_notice_takes_the_place_of_the_shown_one() {
        let mut s = Stage::new();
        s.post(CriticalCharge, 0);
        let id = s.shown().notice.map(|n| n.id);
        s.post(CriticalCharge, 4_000);
        assert_eq!(s.shown().notice.map(|n| n.id), id);
        s.tick(9_000);
        assert_eq!(kind(&s), Some(CriticalCharge));
        s.tick(10_100);
        assert_eq!(kind(&s), None);
    }

    #[test]
    fn a_page_that_stops_resting_stays_under_the_cursor() {
        let mut s = Stage::new();
        s.set_presence(page(0), Presence::Rest(REST_APP), 0);
        assert_eq!(s.shown().activity, page(0));
        s.hold(true, 10);
        s.set_presence(page(0), Presence::SwipeOnly, 20);
        assert_eq!(s.shown().activity, page(0), "a stopwatch paused");
        s.hold(false, 30);
        assert_eq!(s.shown().activity, Activity::Timers, "the cursor left");
    }

    #[test]
    fn a_page_that_ended_under_the_cursor_stays_in_the_ribbon_until_it_leaves() {
        let mut s = Stage::new();
        s.set_presence(page(1), Presence::Rest(REST_APP), 0);
        s.hold(true, 10);
        s.set_presence(page(1), Presence::Ended, 20);
        assert_eq!(s.shown().activity, page(1), "a stopwatch reset");
        assert_eq!(s.ribbon_position(), (2, 1), "its dot stays");
        s.set_presence(page(1), Presence::Rest(REST_APP), 30);
        s.set_presence(page(1), Presence::Ended, 40);
        s.hold(false, 50);
        assert_eq!(s.shown().activity, Activity::Timers);
        assert_eq!(s.ribbon_position(), (1, 0));
        s.hold(true, 60);
        assert_eq!(s.shown().activity, Activity::Timers, "it doesn't come back");
    }

    #[test]
    fn a_page_kept_under_the_cursor_is_swiped_away_like_any() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.set_presence(page(0), Presence::Rest(REST_APP), 0);
        s.hold(true, 10);
        s.set_presence(page(0), Presence::SwipeOnly, 20);
        assert!(s.step(Dir::Prev, 30));
        assert_eq!(s.shown().activity, Player);
        s.step(Dir::Next, 40);
        assert_eq!(s.shown().activity, page(0));
        assert!(
            s.step(Dir::Prev, 50),
            "the paused page doesn't hold the swipe"
        );
        assert_eq!(s.shown().activity, Player);
    }

    #[test]
    fn a_page_that_ended_away_from_the_cursor_leaves_at_once() {
        let mut s = Stage::new();
        s.set_presence(page(0), Presence::Rest(REST_APP), 0);
        s.set_presence(page(0), Presence::Ended, 10);
        assert_eq!(s.shown().activity, Activity::Timers);
        assert_eq!(s.neighbor(Dir::Next), None);
    }

    fn order(s: &mut Stage, now: u64) -> Vec<Activity> {
        s.manual = Some(Timers);
        s.settle(now);
        let mut seen = vec![s.shown().activity];
        while s.step(Dir::Next, now) {
            seen.push(s.shown().activity);
        }
        seen
    }

    #[test]
    fn an_app_s_page_comes_at_the_end_and_keeps_its_place() {
        let mut s = Stage::new();
        playing(&mut s, 0);
        s.set_presence(page(1), Presence::Rest(REST_APP), 0);
        s.set_presence(page(2), Presence::SwipeOnly, 10);
        s.set_presence(page(0), Presence::SwipeOnly, 20);
        assert_eq!(
            order(&mut s, 30),
            [Timers, Player, page(1), page(2), page(0)],
            "an alert that came last is last, whatever the apps' order"
        );
        s.set_presence(page(1), Presence::Ended, 40);
        s.set_presence(page(1), Presence::Rest(REST_APP), 50);
        assert_eq!(
            order(&mut s, 60),
            [Timers, Player, page(2), page(0), page(1)],
            "a timer reset and started again comes at the end"
        );
    }

    #[test]
    fn a_page_that_comes_or_goes_leaves_the_others_where_they_are() {
        let mut s = Stage::new();
        s.set_presence(page(2), Presence::SwipeOnly, 0);
        s.step(Dir::Next, 10);
        assert_eq!(s.shown().activity, page(2), "a paused stopwatch, swiped to");
        s.set_presence(page(0), Presence::SwipeOnly, 20);
        assert_eq!(s.shown().activity, page(2));
        s.set_presence(page(0), Presence::Absent, 30);
        assert_eq!(s.shown().activity, page(2));
        assert_eq!(s.ribbon_position(), (2, 1));
    }

    #[test]
    fn a_page_started_again_under_the_cursor_keeps_its_place() {
        let mut s = Stage::new();
        s.set_presence(page(1), Presence::Rest(REST_APP), 0);
        s.set_presence(page(2), Presence::SwipeOnly, 0);
        s.hold(true, 10);
        s.set_presence(page(1), Presence::Ended, 20);
        s.set_presence(page(1), Presence::Rest(REST_APP), 30);
        s.hold(false, 40);
        assert_eq!(order(&mut s, 50), [Timers, page(1), page(2)]);
    }

    #[test]
    fn the_ribbon_takes_any_number_of_pages() {
        let mut s = Stage::new();
        for tag in 0..8 {
            s.set_presence(page(tag), Presence::SwipeOnly, 0);
        }
        assert_eq!(s.ribbon_position(), (9, 0));
    }
}
