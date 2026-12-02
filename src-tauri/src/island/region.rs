//! Which country the island is in (the rules are `crate::region`).
//!
//! 1. Read at start, before the apps are made.
//! 2. Read again on every settings broadcast from Windows: changing "Country or region" sends
//!    one, and the read is cheap enough not to sort the broadcasts.
//! 3. A change remakes the list of apps: one no longer offered closes and is dropped, one offered
//!    again comes back with its stored settings.
//! 4. A failed read counts as an unknown country, which gets no app bound to countries. It goes
//!    to the journal only (nothing the user asked for, nothing to do), once until a read succeeds.

use super::App;
use crate::{journal, lang::tr, platform, region::Region};

#[derive(Default)]
pub(super) struct UserRegion {
    pub(super) now: Region,
    failing: bool,
}

impl UserRegion {
    /// Whether the country changed.
    fn read(&mut self) -> bool {
        let region = match platform::user_region() {
            Ok(region) => {
                self.failing = false;
                region
            }
            Err(failed) => {
                if !self.failing {
                    journal::warn(tr!("journal.region_unreadable", error = failed.detail));
                }
                self.failing = true;
                Region::UNKNOWN
            }
        };
        std::mem::replace(&mut self.now, region) != region
    }
}

impl App {
    /// At start, before `sync_apps`.
    pub(super) fn read_region(&mut self) {
        self.region.read();
    }

    pub(super) fn on_setting_change(&mut self) {
        // PrtSc could have been handed to the island or given back to Snipping Tool.
        self.sync_shot_key();
        if self.region.read() {
            self.sync_apps();
            self.relayout();
        }
    }
}
