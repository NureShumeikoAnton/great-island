# Changelog

English mirror of [CHANGELOG.md](CHANGELOG.md), which is the original and is written in Russian. Format: loosely [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [SemVer](https://semver.org/).
New entries go at the top under "Unreleased" and move under a version number when an installer is built. Versions before 0.6.1 are only in the Russian file.

## Unreleased

## 0.10.3 — 2026-12-07

### Added

- Instant replay: a clips folder of its own, Windows' "Captures" by default.
- Instant replay: a clip from a fullscreen program is named after it and goes to a folder with its name (the "Folders by app" setting).

### Changed

- Screenshot, recording and clip names use "_" instead of spaces.
- Notices show one at a time: the next appears when the previous has ended, and its sound plays as it appears.
- An answer to your action, a reminder, an alarm, an air raid alert and a problem cut in on an ordinary notice, and the cut one no longer comes back.
- A screenshot or recording card can be swiped left, right or up: it follows the finger and flies off only after a long swipe.
- A problem can be swiped away.
- Row of apps: a swipe that starts on a tile is now read, a click still opens the app.
- The row of apps' bar is white and travels the middle 80% of the width.

### Fixed

- Notice sounds no longer play over each other.
- An assigned key no longer shows a conflict with itself, and a match with another key of the island or an app is always shown.
- Screen recording and instant replay no longer lose frames: the video runs at exactly 30 or 60 frames a second, at even intervals.

## 0.10.2 — 2026-12-02

### Added

- The "Instant replay" app: the last minutes of the screen are saved as a video by a key.
- Settings window: a "For developers" section with an instant replay test that saves a report.

### Changed

- The row of apps scrolls sideways when the apps don't fit.

### Fixed

- The position of the text in the update window.
- Settings window: the apps' switches stand in one column, the rows' lines under their names are no longer cut.

## 0.10.1 — 2026-12-02

### Added

- The "Clock" app: a timer, a stopwatch with hundredths, up to 50 alarms with a sound of their own and repeat days and world time with analog dials; the timer and the stopwatch are pages of the ribbon, an alarm rings through Do Not Disturb too.
- Row of apps: the "Add…" tile opens the "Apps & Connectors" section of the settings.

### Changed

- The "Air raid alerts" connector is available only when the country in Windows settings is Ukraine.

### Fixed

- An error shown again no longer closes an open app's page.
- An app's page and its card on the ribbon no longer blink when a press changes their keys.

## 0.10.0 — 2026-11-23

### Added

- Apps: swiping the island up opens a row of apps, the first one is the calculator; the settings have an "Apps & Connectors" section.
- The "Air raid alerts" connector: notices of an alert and its end at the chosen place, a ribbon page while the alert lasts.

### Fixed

- Text on the island sits right in the middle: in notices, badges, the recording panel, the player and the timers.

## 0.9.0 — 2026-11-22

### Added

- Ukrainian language: the island, the settings window, the installer and the changelog.
- Text scanner: text and QR codes on the screen are selected and copied; a button in the control center and its own key.

## 0.8.4 — 2026-11-20

### Added

- The island opens photos and videos from the disk: through "Open with" and with Space in Explorer.
- A window opened with Space follows the selected file in Explorer.
- The "Open photos and videos with Space in Explorer" setting.

## 0.8.3 — 2026-11-20

### Added

- A microphone button on the island during a recording: it mutes the microphone in the recording only.
- The "Copy the screenshot to the clipboard" setting: every screenshot is in the clipboard at once.

### Changed

- The update window opens at once and no longer depends on WebView2.

## 0.8.2 — 2026-11-19

### Added

- A notice when Bluetooth headphones connect: the buds and the case drawn with a silver sheen, the battery under them.
- Notices when a device disconnects, a device runs low, and the sound or the microphone switches.
- "Device connections", "Device battery" and "Audio device changes" switches in the Notifications section.

### Fixed

- The island no longer folds right away after a swipe that went past its edge.

## 0.8.1 — 2026-11-18

### Added

- Download notices: the progress on the collapsed island, the downloaded file to open or show in Explorer.

### Changed

- A swipe over a notice in any direction takes it away, without paging the island or opening the control center.

### Fixed

- The update window is no longer cut off at the bottom, and its buttons sit evenly without extra spacing.
- Two-line island cards (update, failure, reminder, screenshot, recording): the text is now centered vertically.

## 0.8.0 — 2026-11-18

### Added

- System notices on the island: low and critical battery charge, the charger plugged in and unplugged, fully charged and slow charging.
- A fast battery drain notice, or a high load notice without a battery or on the charger, with the apps that load the processor.
- A red battery with its percentage in the collapsed island at 10% and below.
- A "Notifications" section in the settings.
- Under the control center's buttons: the time, the time left on battery and the charging state; the seconds and the battery percentage are switched in the island's settings.

### Fixed

- Quitting the island now closes the settings window too.

## 0.7.5 — 2026-11-17

### Added

- Five new reminder sounds (Kalimba, Breath, Bowl, Bubble, Chime) and a "No sound" choice.
- A journal in the settings: problems by day with the code and Windows' answer; a click on a line copies it; the journal can be cleared.

### Changed

- The settings are laid out in sections, and changes are saved at once.
- The update window fades in, can be dragged with the mouse and shows the app's icon.
- An update found opens its window at once, without waiting for a minute with no mouse or keyboard.

### Fixed

- The update check at start no longer ends in silence.
- Pressing "Check for updates" during the check at start is no longer lost.

## 0.7.4 — 2026-11-17

### Changed

- The video editor takes almost half the memory.

### Fixed

- After a save, the video editor's timeline shows the frames and the wave of the saved video, not the original one.

## 0.7.3 — 2026-11-17

### Fixed

- Screenshot editor: the back arrow leaves the editor after edits.
- Screenshot editor: when the window widens to fit the toolbar, the buttons and the picture settle to the new size.
- Touchpad: a two-finger swipe in the opposite direction works at once, without a pause.
- Screenshot on an HDR monitor: the colors are no longer washed out.

## 0.7.2 — 2026-11-17

### Changed

- The update check also runs when the island starts, as soon as nothing important goes on, and then once a day. It used to be skipped at start when one had already run that day. If the network is not up yet (the island starts with Windows), the check at start is tried again an hour later.

## 0.7.1 — 2026-11-17

A small fix to the player.

### Fixed

- Player: a swipe that starts on the title or the artist is now read, the downward one included. That area used to only copy the text, so no gesture started on it. A press without movement still copies.

## 0.7.0 — 2026-11-17

Updates, a license and a new name.

### Changed
- The project is renamed from Break Island to Great Island. The new name is everywhere: windows, the tray icon, the installer (`Great Island_…_x64-setup.exe`), `great-island.exe`, the settings folder `%APPDATA%\com.greatisland.app`, the registry key `Software\Great Island`. Settings of the old version are not carried over; uninstall the old "Break Island" before installing.

### Added
- The license is GPL-3.0-or-later (the `LICENSE` file): the code may be used and changed, but a changed version stays open.
- Updates. At start and then once a day the island looks for a new version, when there has been a minute without mouse or keyboard and nothing important is going on (a recording, the editor, a viewer, a fullscreen app, a reminder). While it checks, a spinner "Checking for updates" turns on the island, then a check mark "Up to date". A newer version opens a window in the middle of the screen, "Update available", with the changes in the language of the interface and the buttons Install, Postpone for an hour and (a patch only) Skip. It can be postponed for a day after the first showing; the island says when it will remind you and until when you can still postpone, and after that only Install is left. After Skip that version is not offered any more; it can be installed by hand from "About". The installer is downloaded, its signature is checked with the key built into the app, and only then it is run: the island closes, the version is installed, the island starts again. The language and the settings stay as they were.
- "About" at the end of the settings: the version and the license, "Check for updates" (it offers a skipped version too), the switch "Check for updates automatically" and links to the project page, the changelog and the license. A manual check is seen on the island as well, like one by the clock: a spinner, a check mark, and a notice when it fails; there is one state of the update, and the island, the update window and the settings only show it. The spinner turns at least once, and the update window fades in at its final size.

## 0.6.1 — 2026-11-17

Fixes after the first round of testing, and a choice of the monitor for the island.

### Added
- The "Island on" setting: by default the island follows the cursor to the monitor you are working on, or it can be pinned to one of the monitors. The island moves only while it rests quietly (not expanded, no card, no recording, no viewer window, no area selection); it checks once a second. A screenshot or recording started with a key takes the monitor under the cursor at the moment of the press. A reminder appears on the pinned monitor, or, when nothing is pinned, where the cursor is. If the pinned monitor is unplugged, the island stays on the main one.
- A journal for diagnosing other people's computers: "a media player appeared: …" for every new Windows player, and a "loudness for …" line when the island did not find the player's sound (Yandex Browser); when the Sound or Microphone button of the control center is refused, the journal and the notice name the device and the Windows error code.

### Fixed
- The expanded island with no reminders no longer clips the "Turn on reminders in Settings" text: the island is wider than the text.
- Video window: after the window closes, the background reading of thumbnails and sound for the editor stops instead of reading the recording to the end (each reader held a decoder of its own on the video card).
- Video editor: fragments with a transition no longer lie over each other. The blocks sit side by side, as without a transition, and the transition is a circle between them; each block gives half of its length to the transition.
- "Show in folder" for a file that no longer exists (deleted or moved) opens the folder it was in. If the folder is gone too, the island reports an error.
- Video editor: a large fragment can be dropped into the trash by any part: it is enough that it touches the trash, not only its middle.
