//! App settings: the reminder list and general parameters, stored as JSON in the app config folder;
//! and the page the settings window opens on.

use crate::{
    apps::prefs::{self, AppPrefs},
    hotkey::Hotkey,
    lang::{self, Lang, tr, tr_for},
    record::choice::Choice,
    text::compose::Breaks,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// A reminder's sound; "none" is silence. `sound.rs` has a voice for each of the others.
pub const TONES: [&str; 9] = [
    "none", "bell", "soft", "drop", "kalimba", "breath", "bowl", "bubble", "chime",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub name: String,
    pub color: String,
    /// One of [`TONES`]; an unknown one becomes "bell".
    pub tone: String,
    pub interval_min: u32,
    pub duration_sec: u32,
    pub enabled: bool,
    pub reset_on_idle: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub reminders: Vec<Reminder>,
    pub volume: f32,
    pub idle_min: u32,
    /// Show the collapsed island always (otherwise only during a reminder).
    pub show_island: bool,
    /// A monitor's device name, like `\\.\DISPLAY2`; empty = the island follows the cursor.
    pub island_monitor: String,
    pub fullscreen: Fullscreen,
    pub player: bool,
    pub announce_tracks: bool,
    /// 0 = never.
    pub silent_drop_min: u32,
    /// A dimmed island stays live: bars move, track time and timer seconds tick. Otherwise everything
    /// freezes into a static picture and the process doesn't wake up for animation.
    pub live_when_dimmed: bool,
    pub keep_screen_on: bool,
    /// Decorative animations. For now the only one is the wave from the island when an area
    /// selection opens.
    pub animations: bool,
    /// Corner marks around the area of a recording.
    pub area_marks: bool,
    /// Empty = the system Screenshots folder.
    pub screenshot_dir: String,
    pub screenshot_key: Option<Hotkey>,
    /// A screenshot of an area picked first.
    pub area_key: Option<Hotkey>,
    pub viewer_bar: ViewerBar,
    pub shot_clipboard: bool,
    /// Empty = the default folder under Videos.
    pub recordings_dir: String,
    pub record_key: Option<Hotkey>,
    pub scan_key: Option<Hotkey>,
    /// A recognition language's tag ("ru", "en-US"), chosen on the scanner's status; empty =
    /// the first of Windows' languages that has one. Changed only by the island.
    pub scan_language: String,
    /// Changed only by the island.
    pub scan_breaks: Breaks,
    /// Changed only by the island's pre-start panel.
    #[serde(flatten)]
    pub record: Choice,
    /// The video window's sound, 0–1, kept by the island when the window closes.
    pub video_volume: f32,
    pub video_muted: bool,
    /// The video window's length shows the time left instead.
    pub video_remaining: bool,
    pub autostart: bool,
    /// Look for a new version by itself (a day apart, in a quiet moment). The manual check stays.
    pub check_updates: bool,
    pub language: Language,
    pub notify_low_charge: bool,
    /// Plugged in, unplugged, charged, slow charging.
    pub notify_charging: bool,
    /// Fast drain on battery, high load without it.
    pub notify_usage: bool,
    pub notify_downloads: bool,
    /// Headphones and other Bluetooth devices that play sound connected or left.
    pub notify_devices: bool,
    pub notify_device_battery: bool,
    /// Windows moved the sound or the microphone to another device.
    pub notify_audio_switch: bool,
    pub battery_percent: bool,
    pub clock_seconds: bool,
    /// Space on a photo or a video in Explorer opens it in the viewer.
    pub explorer_space: bool,
    #[serde(deserialize_with = "prefs::lenient")]
    pub apps: AppPrefs,
}

/// The island reads it once at start: a change applies after a restart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Ru,
    Uk,
    /// Also what an unknown value becomes: one unknown word must not reset all the settings.
    #[default]
    #[serde(other)]
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViewerBar {
    /// Aliases: the first version of the setting had both variants as strips.
    #[default]
    #[serde(alias = "compact", alias = "regular")]
    Strip,
    Floating,
}

/// Behavior in fullscreen. The reminder sound plays regardless.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fullscreen {
    Show,
    Alerts,
    #[default]
    Hide,
}

impl Default for Settings {
    fn default() -> Self {
        Self::named_in(lang::current())
    }
}

impl Settings {
    fn named_in(lang: Lang) -> Self {
        Self {
            reminders: vec![
                reminder(
                    "stretch",
                    &tr_for!(lang, "reminder.stretch"),
                    "#FF9F0A",
                    "bell",
                    50,
                    30,
                    true,
                ),
                reminder(
                    "eyes",
                    &tr_for!(lang, "reminder.eyes"),
                    "#64D2FF",
                    "soft",
                    20,
                    20,
                    true,
                ),
                reminder(
                    "water",
                    &tr_for!(lang, "reminder.water"),
                    "#0A84FF",
                    "drop",
                    60,
                    15,
                    false,
                ),
            ],
            volume: 0.6,
            idle_min: 5,
            show_island: true,
            island_monitor: String::new(),
            fullscreen: Fullscreen::default(),
            player: true,
            announce_tracks: true,
            silent_drop_min: 10,
            live_when_dimmed: false,
            keep_screen_on: true,
            animations: true,
            area_marks: true,
            screenshot_dir: String::new(),
            screenshot_key: Some(Hotkey::print_screen()),
            area_key: None,
            viewer_bar: ViewerBar::default(),
            shot_clipboard: false,
            recordings_dir: String::new(),
            record_key: None,
            scan_key: None,
            scan_language: String::new(),
            scan_breaks: Breaks::default(),
            record: Choice::default(),
            video_volume: 1.0,
            video_muted: false,
            video_remaining: false,
            autostart: false,
            check_updates: true,
            language: Language::default(),
            notify_low_charge: true,
            notify_charging: true,
            notify_usage: true,
            notify_downloads: true,
            notify_devices: true,
            notify_device_battery: true,
            notify_audio_switch: true,
            battery_percent: false,
            clock_seconds: true,
            explorer_space: true,
            apps: AppPrefs::new(),
        }
    }
}

fn reminder(
    id: &str,
    name: &str,
    color: &str,
    tone: &str,
    interval_min: u32,
    duration_sec: u32,
    reset_on_idle: bool,
) -> Reminder {
    Reminder {
        id: id.into(),
        name: name.into(),
        color: color.into(),
        tone: tone.into(),
        interval_min,
        duration_sec,
        enabled: true,
        reset_on_idle,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    Restored,
    Reset,
}

fn parse(text: &str) -> Option<Settings> {
    serde_json::from_str::<Settings>(text)
        .ok()
        .map(Settings::sanitized)
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("backup.json")
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        Self::recover(path).0
    }

    fn first_run(installed: Option<Language>) -> Self {
        let choice = installed.unwrap_or_default();
        Self {
            language: choice,
            ..Self::named_in(lang::resolve(choice))
        }
    }

    /// Reads the settings. A good file is copied aside each time it is read. A damaged
    /// one is moved to `settings.broken.json` — never overwritten by the next save — and
    /// that copy takes its place; with no copy, defaults. No file at all is the first run.
    pub fn recover(path: &Path) -> (Self, Option<Recovery>) {
        Self::recover_with(path, lang::installer_choice)
    }

    fn recover_with(
        path: &Path,
        installed: impl FnOnce() -> Option<Language>,
    ) -> (Self, Option<Recovery>) {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return (Self::first_run(installed()), None);
            }
            Err(_) => String::new(),
        };
        let backup = backup_path(path);
        if let Some(settings) = parse(&text) {
            if fs::read_to_string(&backup).ok().as_deref() != Some(text.as_str()) {
                let _ = fs::write(&backup, &text);
            }
            return (settings, None);
        }
        let _ = fs::rename(path, path.with_extension("broken.json"));
        let copy = fs::read_to_string(&backup)
            .ok()
            .and_then(|text| parse(&text).map(|settings| (settings, text)));
        match copy {
            Some((settings, text)) => {
                let _ = fs::write(path, text);
                (settings, Some(Recovery::Restored))
            }
            None => (Self::default(), Some(Recovery::Reset)),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self)?;
        // Via a temp file: the island reads settings from another process and must never see a half-written file.
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(tmp, path)
    }

    /// The settings window saves its whole copy, which may be older than the island's last
    /// change: what the island owns (the panel's choice, the video window's sound and length,
    /// the scanner's language and line breaks) is taken from the file.
    pub fn keeping_panel(mut self, path: &Path) -> Self {
        let file = Self::load(path);
        self.record = file.record;
        self.scan_language = file.scan_language;
        self.scan_breaks = file.scan_breaks;
        self.video_volume = file.video_volume;
        self.video_muted = file.video_muted;
        self.video_remaining = file.video_remaining;
        self
    }

    pub fn sanitized(mut self) -> Self {
        self.volume = self.volume.clamp(0.0, 1.0);
        self.idle_min = self.idle_min.clamp(1, 120);
        self.silent_drop_min = self.silent_drop_min.min(240);
        for r in &mut self.reminders {
            r.interval_min = r.interval_min.clamp(1, 600);
            r.duration_sec = r.duration_sec.clamp(5, 300);
            r.name = r.name.trim().to_string();
            if r.name.is_empty() {
                r.name = tr!("reminder.unnamed").into();
            }
            if !TONES.contains(&r.tone.as_str()) {
                r.tone = "bell".into();
            }
        }
        if self
            .screenshot_key
            .as_ref()
            .is_some_and(|k| k.check().is_some())
        {
            self.screenshot_key = None;
        }
        // One key can't do two things: the screenshot keeps it, then the area screenshot.
        if self
            .area_key
            .as_ref()
            .is_some_and(|k| k.check().is_some() || Some(k) == self.screenshot_key.as_ref())
        {
            self.area_key = None;
        }
        if self.record_key.as_ref().is_some_and(|k| {
            k.check().is_some()
                || Some(k) == self.screenshot_key.as_ref()
                || Some(k) == self.area_key.as_ref()
        }) {
            self.record_key = None;
        }
        if self.scan_key.as_ref().is_some_and(|k| {
            k.check().is_some()
                || Some(k) == self.screenshot_key.as_ref()
                || Some(k) == self.area_key.as_ref()
                || Some(k) == self.record_key.as_ref()
        }) {
            self.scan_key = None;
        }
        let mut seen = std::collections::HashSet::new();
        self.reminders
            .retain(|r| !r.id.is_empty() && seen.insert(r.id.clone()));
        self
    }
}

/// A closed list, so the argument never becomes script in the web view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartPage {
    Apps,
}

impl StartPage {
    pub const ARG: &str = "--page=";

    /// The page's id in `src/settings/Navigator.tsx`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Apps => "apps",
        }
    }

    pub fn from_args(args: &[String]) -> Option<Self> {
        let id = args.iter().find_map(|a| a.strip_prefix(Self::ARG))?;
        [Self::Apps].into_iter().find(|p| p.id() == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_start_page_is_taken() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let apps = args(&["exe", "--settings", "--page=apps"]);
        assert_eq!(StartPage::from_args(&apps), Some(StartPage::Apps));
        assert_eq!(
            StartPage::from_args(&args(&["--page=x\";alert(1)//"])),
            None
        );
        assert_eq!(StartPage::from_args(&args(&["--settings"])), None);
    }

    /// An unknown value would reset all settings, reminders included.
    #[test]
    fn old_viewer_bar_names_still_load() {
        for old in ["compact", "regular", "strip"] {
            let text = format!(r#"{{"viewerBar":"{old}","volume":0.3}}"#);
            let settings: Settings = serde_json::from_str(&text).expect("читается");
            assert_eq!(settings.viewer_bar, ViewerBar::Strip);
            assert_eq!(settings.volume, 0.3);
        }
    }

    /// Old settings with no key get PrtSc; an explicit "no key" stays.
    #[test]
    fn screenshot_key_defaults_to_print_screen() {
        let old: Settings = serde_json::from_str(r#"{"volume":0.3}"#).expect("читается");
        assert_eq!(old.screenshot_key, Some(Hotkey::print_screen()));
        let none: Settings = serde_json::from_str(r#"{"screenshotKey":null}"#).expect("читается");
        assert_eq!(none.screenshot_key, None);
    }

    #[test]
    fn every_tone_survives_and_an_unknown_one_becomes_the_bell() {
        let reminders = TONES
            .iter()
            .chain(["gong"].iter())
            .map(|tone| Reminder {
                id: tone.to_string(),
                name: "Eyes".into(),
                color: "#64D2FF".into(),
                tone: tone.to_string(),
                interval_min: 20,
                duration_sec: 20,
                enabled: true,
                reset_on_idle: true,
            })
            .collect();
        let settings = Settings {
            reminders,
            ..Settings::default()
        };
        let tones: Vec<_> = settings
            .sanitized()
            .reminders
            .into_iter()
            .map(|r| r.tone)
            .collect();
        assert_eq!(&tones[..TONES.len()], TONES);
        assert_eq!(tones[TONES.len()], "bell");
    }

    /// Whatever an app left in its entry, the rest of the settings stay.
    #[test]
    fn a_broken_app_entry_resets_nothing_else() {
        let text = r#"{"volume":0.3,"apps":{"calculator":{"on":false},"weather":{"on":"yes"}}}"#;
        let settings: Settings = serde_json::from_str(text).expect("читается");
        assert_eq!(settings.volume, 0.3);
        assert_eq!(settings.apps["calculator"].on, Some(false));
        assert!(!settings.apps.contains_key("weather"));
        let again: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(again, settings);
    }

    /// Settings saved before screen recording keep everything and get no record key.
    #[test]
    fn old_settings_load_without_recording() {
        let old: Settings =
            serde_json::from_str(r#"{"volume":0.3,"viewerBar":"floating"}"#).expect("читается");
        assert_eq!(old.volume, 0.3);
        assert_eq!(old.viewer_bar, ViewerBar::Floating);
        assert_eq!(old.record_key, None);
        assert_eq!(old.area_key, None);
        assert!(old.animations);
        assert!(old.area_marks);
        assert_eq!(old.record, Choice::default());
        assert!(old.record.fade);
        assert_eq!(old.recordings_dir, "");
        assert_eq!(old.island_monitor, "");
        assert!(old.check_updates);
        assert_eq!(old.video_volume, 1.0);
        assert!(!old.video_muted);
        assert!(!old.video_remaining);
        assert!(old.notify_low_charge && old.notify_charging && old.notify_usage);
        assert!(old.notify_downloads);
        assert!(old.notify_devices && old.notify_device_battery && old.notify_audio_switch);
        assert!(!old.battery_percent && old.clock_seconds);
        assert!(!old.shot_clipboard);
        assert!(old.explorer_space);
        assert!(old.apps.is_empty());
        assert_eq!(old.scan_key, None);
        assert_eq!(old.scan_language, "");
        assert_eq!(old.scan_breaks, Breaks::Keep);
    }

    /// The recording choices were flat switches before the panel; they keep their keys.
    #[test]
    fn recording_choices_keep_their_flat_keys() {
        let old: Settings = serde_json::from_str(
            r#"{"volume":0.3,"recordCountdown":true,"recordFade":false,"recordSound":"both"}"#,
        )
        .expect("loads");
        assert_eq!(old.volume, 0.3);
        assert_eq!(old.record.countdown.seconds(), 3);
        assert!(!old.record.fade);
        assert_eq!(old.record.sound, crate::capture::sound::Sound::Both);
        let text = serde_json::to_string(&old).expect("writes");
        assert!(text.contains(r#""recordSound":"both""#), "{text}");
        assert!(!text.contains(r#""record":"#), "{text}");
    }

    #[test]
    fn the_panel_choice_survives_a_stale_settings_window() {
        let dir = std::env::temp_dir().join(format!("bi-panel-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut island = Settings::default();
        island.record.countdown = island.record.countdown.next();
        island.save(&path).expect("saves");
        let window = Settings {
            volume: 0.2,
            ..Settings::default()
        };
        let saved = window.keeping_panel(&path);
        assert_eq!(saved.volume, 0.2);
        assert_eq!(saved.record.countdown.seconds(), 3);
        let _ = fs::remove_dir_all(dir);
    }

    /// An unknown language must not take the reminders down with it.
    #[test]
    fn language_loads_from_old_and_unknown_values() {
        let old: Settings = serde_json::from_str(r#"{"volume":0.3}"#).expect("loads");
        assert_eq!(old.language, Language::Auto);
        for (text, expected) in [
            ("ru", Language::Ru),
            ("en", Language::En),
            ("uk", Language::Uk),
            ("auto", Language::Auto),
            ("de", Language::Auto),
            ("", Language::Auto),
        ] {
            let json = format!(r#"{{"language":"{text}","volume":0.3}}"#);
            let settings: Settings = serde_json::from_str(&json).expect("loads");
            assert_eq!(settings.language, expected, "{text:?}");
            assert_eq!(settings.volume, 0.3);
        }
        let saved = serde_json::to_string(&Settings::default()).expect("saves");
        assert!(saved.contains(r#""language":"auto""#));
    }

    #[test]
    fn default_reminders_are_named_in_the_current_language() {
        let names = |lang| {
            crate::lang::with(lang, || {
                Settings::default()
                    .reminders
                    .into_iter()
                    .map(|r| r.name)
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(names(crate::lang::Lang::Ru), ["Разминка", "Глаза", "Вода"]);
        assert_eq!(names(crate::lang::Lang::En), ["Stretch", "Eyes", "Water"]);
        assert_eq!(names(crate::lang::Lang::Uk), ["Розминка", "Очі", "Вода"]);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("great-island-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("папка");
        dir.join("settings.json")
    }

    #[test]
    fn damaged_settings_come_back_from_the_last_good_copy() {
        let path = scratch("restore");
        let good = Settings {
            volume: 0.3,
            ..Settings::default()
        };
        good.save(&path).expect("сохраняется");
        assert_eq!(Settings::recover(&path), (good.clone(), None));

        fs::write(&path, "{ это не настройки").expect("пишется");
        let (settings, recovery) = Settings::recover(&path);
        assert_eq!(recovery, Some(Recovery::Restored));
        assert_eq!(settings, good);
        assert!(path.with_extension("broken.json").exists());
        assert_eq!(Settings::recover(&path), (good, None));
    }

    #[test]
    fn damaged_settings_without_a_copy_reset_once() {
        let path = scratch("reset");
        fs::write(&path, "половина фай").expect("пишется");
        let (settings, recovery) = Settings::recover(&path);
        assert_eq!(recovery, Some(Recovery::Reset));
        assert_eq!(settings, Settings::default());
        assert!(path.with_extension("broken.json").exists());
        assert_eq!(Settings::recover(&path).1, None);
    }

    #[test]
    fn first_run_is_not_a_problem() {
        let path = scratch("first");
        assert_eq!(
            Settings::recover_with(&path, || None),
            (Settings::default(), None)
        );
        assert!(!path.with_extension("broken.json").exists());
    }

    /// Russian picked in the installer on an English Windows.
    #[test]
    fn first_run_follows_the_installers_language() {
        let path = scratch("installed");
        let (settings, recovery) = Settings::recover_with(&path, || Some(Language::Ru));
        assert_eq!(recovery, None);
        assert_eq!(settings.language, Language::Ru);
        assert_eq!(settings.reminders[0].name, "Разминка");
        let (english, _) = Settings::recover_with(&path, || Some(Language::En));
        assert_eq!(english.reminders[0].name, "Stretch");
    }

    #[test]
    fn record_key_gives_way_to_the_screenshot() {
        let mut settings = Settings {
            record_key: Some(Hotkey::print_screen()),
            ..Settings::default()
        };
        settings = settings.sanitized();
        assert_eq!(settings.record_key, None);
        assert_eq!(settings.screenshot_key, Some(Hotkey::print_screen()));
    }

    #[test]
    fn keys_give_way_in_order_shot_area_record() {
        let key = Hotkey {
            code: "KeyA".into(),
            ctrl: true,
            alt: false,
            shift: true,
            win: false,
        };
        let shared = Settings {
            area_key: Some(Hotkey::print_screen()),
            ..Settings::default()
        };
        assert_eq!(shared.sanitized().area_key, None);
        let settings = Settings {
            area_key: Some(key.clone()),
            record_key: Some(key.clone()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.area_key, Some(key.clone()));
        assert_eq!(settings.record_key, None);
        let scan = Settings {
            record_key: Some(key.clone()),
            scan_key: Some(key.clone()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(scan.scan_key, None, "the scanner gives way last");
    }

    #[test]
    fn the_scanner_choices_stay_the_islands() {
        let dir = std::env::temp_dir().join(format!("gi-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let island = Settings {
            scan_language: "en-US".into(),
            scan_breaks: Breaks::Join,
            ..Settings::default()
        };
        island.save(&path).unwrap();
        let window = Settings::default().keeping_panel(&path);
        assert_eq!(window.scan_language, "en-US");
        assert_eq!(window.scan_breaks, Breaks::Join);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
