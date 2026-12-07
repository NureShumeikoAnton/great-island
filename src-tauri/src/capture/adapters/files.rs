//! A file name a capture can still take, and the free space where it goes.

use std::path::{Path, PathBuf};
use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};

/// "<stem>.<ext>" in `dir`; if taken, "<stem> (2).<ext>" and so on: a copy of the user's file.
pub fn free_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    free(dir, stem, ext, |n| format!("{stem} ({n}).{ext}"))
}

/// A capture's own name, spaceless: "<stem>.<ext>", then "<stem>_2.<ext>" and so on.
pub fn free_stamped(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    free(dir, stem, ext, |n| format!("{stem}_{n}.{ext}"))
}

fn free(dir: &Path, stem: &str, ext: &str, nth: impl Fn(u32) -> String) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(nth(n)))
        .find(|p| !p.exists())
        .expect("a free name exists")
}

pub fn free_space(dir: &Path) -> Option<u64> {
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut free), None, None) }.ok()?;
    Some(free)
}
