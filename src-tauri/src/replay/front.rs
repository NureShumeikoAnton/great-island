//! The program in front at the moment of a save: its name for the clip's file and folder
//! ("Cyberpunk 2077"), or none when it isn't a program of its own on the screen (a browser, a
//! messenger, a player showing something else full screen).

/// What Windows says about the fullscreen window in front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Front {
    /// The full path of its exe.
    pub exe: String,
    /// The exe's "File description"; `None` — it has none.
    pub description: Option<String>,
    pub title: String,
}

/// Programs that go full screen to show something else: a page, a call, a film. Lowercase exe
/// file names.
const NOT_APPS: &[&str] = &[
    // Browsers.
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "opera.exe",
    "brave.exe",
    "vivaldi.exe",
    "browser.exe",
    "arc.exe",
    "zen.exe",
    "floorp.exe",
    "librewolf.exe",
    "waterfox.exe",
    "iexplore.exe",
    // Messengers and calls.
    "discord.exe",
    "discordptb.exe",
    "discordcanary.exe",
    "telegram.exe",
    "whatsapp.exe",
    "whatsapp.root.exe",
    "viber.exe",
    "signal.exe",
    "slack.exe",
    "teams.exe",
    "ms-teams.exe",
    "zoom.exe",
    "skype.exe",
    // Players.
    "vlc.exe",
    "mpc-hc.exe",
    "mpc-hc64.exe",
    "mpc-be.exe",
    "mpc-be64.exe",
    "potplayer.exe",
    "potplayer64.exe",
    "potplayermini.exe",
    "potplayermini64.exe",
    "mpv.exe",
    "wmplayer.exe",
    "microsoft.media.player.exe",
    "video.ui.exe",
    "spotify.exe",
    // Launchers and Windows itself.
    "steam.exe",
    "steamwebhelper.exe",
    "explorer.exe",
    "great-island.exe",
];

/// Programs that only host the real one: its name is in the window's title ("Minecraft 1.21"
/// runs in javaw.exe, a Store app in ApplicationFrameHost.exe).
const HOSTS: &[&str] = &[
    "java.exe",
    "javaw.exe",
    "applicationframehost.exe",
    "python.exe",
    "pythonw.exe",
];

/// Longer names are cut: a title can be a whole sentence.
const MAX_CHARS: usize = 60;

/// Names Windows keeps for devices: a file or a folder can't be called that.
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

/// The program's name as a file or a folder can carry it; `None` — not a program of its own, or
/// nothing usable is left of its name.
pub fn name(front: &Front) -> Option<String> {
    let exe = exe_name(&front.exe);
    if NOT_APPS.contains(&exe.as_str()) {
        return None;
    }
    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
    let description = front
        .description
        .as_deref()
        .filter(|d| !HOSTS.contains(&exe.as_str()) && !d.trim().eq_ignore_ascii_case(stem));
    let cleaned = description
        .and_then(clean)
        .or_else(|| clean(&front.title))?;
    Some(cleaned)
}

/// Without what a file name can't hold, spaces collapsed, cut on a word where it can be.
fn clean(text: &str) -> Option<String> {
    let kept: String = text
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let mut name = String::new();
    for word in words {
        let next = if name.is_empty() {
            word.to_string()
        } else {
            format!("{name} {word}")
        };
        if next.chars().count() > MAX_CHARS {
            if name.is_empty() {
                name = word.chars().take(MAX_CHARS).collect();
            }
            break;
        }
        name = next;
    }
    // A name can't end in a dot or a space.
    let name = name.trim_end_matches(['.', ' ']).to_string();
    let reserved = RESERVED.iter().any(|r| r.eq_ignore_ascii_case(&name));
    (!name.is_empty() && !reserved).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front(exe: &str, description: Option<&str>, title: &str) -> Front {
        Front {
            exe: exe.into(),
            description: description.map(Into::into),
            title: title.into(),
        }
    }

    #[test]
    fn a_game_is_named_by_its_description() {
        let game = front(
            r"D:\Games\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe",
            Some("Cyberpunk 2077"),
            "Cyberpunk 2077 (C) 2020 by CD Projekt RED",
        );
        assert_eq!(name(&game).as_deref(), Some("Cyberpunk 2077"));
    }

    #[test]
    fn without_a_description_or_with_its_exe_name_the_title_names_it() {
        assert_eq!(
            name(&front(r"C:\g\Game.exe", None, "Hollow Knight")).as_deref(),
            Some("Hollow Knight")
        );
        assert_eq!(
            name(&front(r"C:\g\hl2.exe", Some("hl2"), "Half-Life 2")).as_deref(),
            Some("Half-Life 2")
        );
    }

    #[test]
    fn a_host_gives_the_title() {
        let minecraft = front(
            r"C:\Java\bin\javaw.exe",
            Some("Java(TM) Platform SE binary"),
            "Minecraft 1.21.4",
        );
        assert_eq!(name(&minecraft).as_deref(), Some("Minecraft 1.21.4"));
    }

    #[test]
    fn browsers_messengers_and_players_are_not_apps() {
        for exe in [r"C:\x\chrome.exe", r"C:\x\Discord.exe", r"C:\x\vlc.exe", r"C:\x\Telegram.exe"] {
            assert_eq!(name(&front(exe, Some("Something"), "A video")), None, "{exe}");
        }
    }

    #[test]
    fn a_name_loses_what_a_file_name_cant_hold_and_is_cut_on_a_word() {
        assert_eq!(
            name(&front(r"C:\g\a.exe", Some("  Halo: Reach  "), "")).as_deref(),
            Some("Halo Reach")
        );
        assert_eq!(
            name(&front(r"C:\g\a.exe", Some("Who?..."), "")).as_deref(),
            Some("Who")
        );
        let long = "word ".repeat(30);
        let cut = name(&front(r"C:\g\a.exe", Some(&long), "")).expect("a name");
        assert!(cut.chars().count() <= MAX_CHARS && cut.ends_with("word"), "{cut}");
    }

    #[test]
    fn nothing_usable_is_no_name() {
        assert_eq!(name(&front(r"C:\g\a.exe", None, "  ")), None);
        assert_eq!(name(&front(r"C:\g\a.exe", Some("***"), "con")), None);
    }
}
