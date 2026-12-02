//! Running times apps show (`apps::time::Clock`), refreshed by the island itself: on the open
//! page and on an app's page of the ribbon, at the precision the view shows, only while it is on
//! screen. Expanded, a stopwatch's hundredths; collapsed, seconds; on a dimmed island at rest,
//! minutes, every 30 s. Nothing is refreshed for what is not on screen.

use super::{App, timers, view::Mode};
use crate::{
    apps::{
        Reading,
        time::{Clock, Precision},
        ui::Node,
    },
    persist,
};

/// Never a busier timer than this, whatever the precision: the screen doesn't show more.
const FASTEST_MS: u64 = 16;

fn clocks<'a>(node: &'a Node, out: &mut Vec<&'a Clock>) {
    match node {
        Node::Clock { clock, .. } => out.push(clock),
        Node::Column(children)
        | Node::Row(children)
        | Node::Grid {
            cells: children, ..
        }
        | Node::List { rows: children, .. } => children.iter().for_each(|c| clocks(c, out)),
        Node::Tap { child, .. } | Node::Swipe { child, .. } => clocks(child, out),
        _ => {}
    }
}

impl App {
    pub(super) fn ribbon_precision(&self, mode: Mode, open: bool) -> Precision {
        if self.frozen(mode) {
            Precision::Minutes
        } else if open {
            Precision::Hundredths
        } else {
            Precision::Seconds
        }
    }

    /// After every render: the timer is set for the nearest change of a time on screen.
    pub(super) fn arm_app_clock(&self, mode: Mode) {
        let now = persist::now_ms();
        let next = match mode {
            Mode::Ribbon { open, page } => self.ribbon(page).and_then(|(_, r)| match &r.value {
                Reading::Clock(clock) => clock.next_change(now, self.ribbon_precision(mode, open)),
                Reading::Text(_) => None,
            }),
            Mode::App => self.open_page().and_then(|page| {
                let mut found = Vec::new();
                clocks(&page.body, &mut found);
                found
                    .into_iter()
                    .filter_map(|c| c.next_change(now, c.precision))
                    .min()
            }),
            _ => None,
        };
        match next {
            Some(at) => {
                let wait = at
                    .saturating_sub(now)
                    .clamp(FASTEST_MS, u64::from(u32::MAX));
                self.set_timer(timers::APP_CLOCK, wait as u32);
            }
            None => self.kill_timer(timers::APP_CLOCK),
        }
    }

    pub(super) fn on_app_clock_timer(&mut self) {
        self.kill_timer(timers::APP_CLOCK);
        self.render();
    }
}
