//! Video files of the recording and the instant replay: their folder, removing one, the shelf
//! for Ctrl+X.

use super::super::video::{FileClipboard, Shelf};
use crate::{
    capture::adapters::{SystemClipboard, free_stamped, known_folder},
    fault::{Cause, Failed},
    lang::{self, Lang, tr, tr_for},
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use windows::Win32::UI::Shell::{FOLDERID_AppCaptures, FOLDERID_Videos};

/// Recordings stashed by Ctrl+X live this long; the clipboard has moved on by then.
const SHELF_LIFE: Duration = Duration::from_secs(24 * 60 * 60);

/// Deletes a recording for good, bypassing the recycle bin (like a deleted screenshot).
pub fn remove(path: &Path) -> Result<(), Failed> {
    // The video window's player lets the file go a moment after it stops: a sharing violation
    // right after closing the window is waited out.
    let mut tries = 0;
    loop {
        match std::fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) && tries < 6 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

const ERROR_SHARING_VIOLATION: i32 = 32;

/// Videos\Screen Recordings, named in the interface language. A folder made under the other
/// language is reused, so switching language doesn't split the recordings.
pub fn default_dir() -> PathBuf {
    let videos = known_folder(&FOLDERID_Videos).unwrap_or_else(|| PathBuf::from("."));
    let current = lang::current();
    std::iter::once(current)
        .chain(Lang::ALL.into_iter().filter(|lang| *lang != current))
        .map(|lang| videos.join(&*tr_for!(lang, "folder.recordings")))
        .find(|dir| dir.is_dir())
        .unwrap_or_else(|| videos.join(&*tr!("folder.recordings")))
}

/// Videos\Captures, where Windows' Game Bar keeps its clips (Explorer shows it under a localized
/// name); it follows the folder if the user moved it.
pub fn replays_dir() -> PathBuf {
    known_folder(&FOLDERID_AppCaptures).unwrap_or_else(|| {
        known_folder(&FOLDERID_Videos)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Captures")
    })
}

/// Where to write: `custom` from the settings; empty — `default`. A custom folder that can't be
/// used gives way to the default one, with the reason.
pub fn usable_dir(custom: &str, default: PathBuf) -> (PathBuf, Option<Failed>) {
    let custom = custom.trim();
    if custom.is_empty() {
        return (default, None);
    }
    match fs::create_dir_all(custom) {
        Ok(()) => (PathBuf::from(custom), None),
        Err(e) => (default, Some(e.into())),
    }
}

pub fn reserve(dir: &Path, stem: &str) -> Result<PathBuf, Failed> {
    fs::create_dir_all(dir)?;
    Ok(free_stamped(dir, stem, "mp4"))
}

pub struct TempShelf {
    dir: PathBuf,
}

impl Default for TempShelf {
    fn default() -> Self {
        Self::new()
    }
}

impl TempShelf {
    pub fn new() -> Self {
        Self {
            dir: std::env::temp_dir().join("Great Island").join("Recordings"),
        }
    }

    pub fn sweep(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age > SHELF_LIFE);
            if old {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

impl Shelf for TempShelf {
    fn stash(&mut self, path: &Path) -> Result<PathBuf, Failed> {
        fs::create_dir_all(&self.dir)?;
        let name = path
            .file_name()
            .ok_or_else(|| Failed::new(Cause::Missing))?;
        let target = self.dir.join(name);
        if fs::rename(path, &target).is_ok() {
            return Ok(target);
        }
        // Another disk: rename can't move across volumes.
        match fs::copy(path, &target).and_then(|_| fs::remove_file(path)) {
            Ok(()) => Ok(target),
            Err(e) => {
                let _ = fs::remove_file(&target);
                Err(e.into())
            }
        }
    }
}

impl FileClipboard for SystemClipboard {
    fn put_file(&mut self, path: &Path) -> Result<(), Failed> {
        SystemClipboard::put_file(self, path)
    }
}
