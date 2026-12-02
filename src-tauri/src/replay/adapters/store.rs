//! The ring's bytes on disk: segment files in a folder of their own. A new segment starts every
//! ten seconds of recorded time, so the old ones go as whole files.
//!
//! Nothing of the screen outlives the mode: the folder is emptied when the store closes, and
//! at the next start after a crash.

use super::super::ring::Spot;
use crate::capture::video::SECOND;
use crate::fault::Failed;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const SPAN: u64 = 10 * SECOND;
const EXT: &str = "part";

pub fn default_dir() -> PathBuf {
    std::env::temp_dir().join("Great Island").join("Replay")
}

fn path(dir: &Path, segment: u32) -> PathBuf {
    dir.join(format!("{segment:06}.{EXT}"))
}

/// Removes what a ring left there: only its own segment files.
fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().is_some_and(|e| e == EXT) {
            let _ = fs::remove_file(p);
        }
    }
}

pub struct Store {
    dir: PathBuf,
    file: File,
    segment: u32,
    offset: u64,
    /// Recorded time the current segment began at.
    began: Option<u64>,
    /// Segments before this one are already removed.
    lowest: u32,
    bytes: u64,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self, Failed> {
        fs::create_dir_all(dir)?;
        sweep(dir);
        Ok(Self {
            dir: dir.to_path_buf(),
            file: File::create(path(dir, 0))?,
            segment: 0,
            offset: 0,
            began: None,
            lowest: 0,
            bytes: 0,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn write(&mut self, bytes: &[u8], time: u64) -> Result<Spot, Failed> {
        match self.began {
            Some(began) if time >= began + SPAN => {
                self.file = File::create(path(&self.dir, self.segment + 1))?;
                self.segment += 1;
                self.offset = 0;
                self.began = Some(time);
            }
            None => self.began = Some(time),
            _ => {}
        }
        self.file.write_all(bytes)?;
        let spot = Spot {
            segment: self.segment,
            offset: self.offset,
            len: bytes.len() as u32,
        };
        self.offset += bytes.len() as u64;
        self.bytes += bytes.len() as u64;
        Ok(spot)
    }

    /// Removes the segments before `segment`, never the one being written. A file a clip
    /// is still reading stays until the next call.
    pub fn drop_before(&mut self, segment: u32) {
        let until = segment.min(self.segment);
        while self.lowest < until {
            let p = path(&self.dir, self.lowest);
            let size = fs::metadata(&p).map_or(0, |m| m.len());
            if fs::remove_file(&p).is_err() && p.exists() {
                return;
            }
            self.bytes = self.bytes.saturating_sub(size);
            self.lowest += 1;
        }
    }

    pub fn clear(&mut self) -> Result<(), Failed> {
        self.drop_before(self.segment);
        let old = path(&self.dir, self.segment);
        self.segment += 1;
        self.file = File::create(path(&self.dir, self.segment))?;
        let _ = fs::remove_file(old);
        self.lowest = self.segment;
        self.offset = 0;
        self.began = None;
        self.bytes = 0;
        Ok(())
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        sweep(&self.dir);
    }
}

/// Reads packets back for a clip, keeping the last segment file open.
pub struct Reader {
    dir: PathBuf,
    open: Option<(u32, File)>,
}

impl Reader {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            open: None,
        }
    }

    pub fn read(&mut self, spot: Spot) -> Result<Vec<u8>, Failed> {
        let file = match &mut self.open {
            Some((segment, file)) if *segment == spot.segment => file,
            _ => {
                let file = OpenOptions::new()
                    .read(true)
                    .open(path(&self.dir, spot.segment))?;
                &mut self.open.insert((spot.segment, file)).1
            }
        };
        file.seek(SeekFrom::Start(spot.offset))?;
        let mut bytes = vec![0; spot.len as usize];
        file.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}
