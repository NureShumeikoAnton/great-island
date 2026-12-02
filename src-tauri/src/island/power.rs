//! The power state several features read: the battery (`notify.rs`) and Energy saver (the
//! instant replay waits through it, `replay.rs`).
//!
//! 1. At start: the power events on the island's window, then the first reading.
//! 2. WM_POWERBROADCAST (the charger, every percent, Energy saver, waking up) reads it once;
//!    the battery and the replay hear it after. Back from sleep, the clock is checked too.
//! 3. The battery's minute sample reads it again through the same door.

use super::App;
use crate::{
    journal,
    lang::tr,
    notify::{adapters::power, battery::Reading},
};

/// PBT_APMRESUMEAUTOMATIC: back from sleep, with or without a user.
const RESUMED: usize = 0x12;

#[derive(Default)]
pub(super) struct Power {
    events: Option<power::Events>,
    reading: Option<Reading>,
    /// Said in the journal once; a success clears it.
    read_failing: bool,
}

impl App {
    pub(super) fn start_power(&mut self) {
        // Energy saver exists without a battery too: the events are wanted on any computer.
        match power::subscribe(self.island) {
            Ok(events) => self.power.events = Some(events),
            Err(failed) => journal::warn(tr!("journal.power_events_failed", error = failed.detail)),
        }
        self.read_power();
    }

    pub(super) fn stop_power(&mut self) {
        self.power.events = None;
    }

    /// WM_POWERBROADCAST.
    pub(super) fn on_power(&mut self, event: usize) {
        self.read_power();
        self.on_battery();
        self.sync_replay();
        if event == RESUMED {
            self.on_clock_changed();
        }
    }

    /// Reads the power state anew; `None` — Windows didn't say.
    pub(super) fn read_power(&mut self) -> Option<Reading> {
        match power::read() {
            Ok(reading) => {
                self.power.read_failing = false;
                self.power.reading = Some(reading);
            }
            Err(failed) => {
                if !std::mem::replace(&mut self.power.read_failing, true) {
                    journal::warn(tr!("journal.battery_unreadable", error = failed.detail));
                }
                self.power.reading = None;
            }
        }
        self.power.reading
    }

    /// As last read.
    pub(super) fn power_reading(&self) -> Option<Reading> {
        self.power.reading
    }

    pub(super) fn saver_on(&self) -> bool {
        self.power.reading.is_some_and(|r| r.saver)
    }
}
