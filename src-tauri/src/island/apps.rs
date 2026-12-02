//! The apps on the island (the layer is `crate::apps`).
//!
//! 1. The list follows the settings file: an app switched on is made and told `Started`, one
//!    switched off is dropped with its timers (its page closes); the rest keep their state and
//!    hear `Values` when their settings changed. A connector turned on after the start says
//!    "Service connected" (`app_news.rs`).
//! 2. The island pulled up (with the mouse or two fingers) opens the row of apps that are on,
//!    in the catalog's order, and a + last that opens the settings on the apps' section; it
//!    closes by a pull down or, like the control center, when the cursor leaves it. With no app
//!    on, the pull up leads nowhere.
//! 3. A tile opens the app's page in the row's place. An app that wants the keyboard gets it:
//!    the island takes the focus, and gives it back to the window that had it when the page
//!    closes. A press on the island while the page is open takes it again.
//! 4. The page stays while the cursor is away, unless its app gives it a time to close (the
//!    clock: 3 s); never while a field types or an editor is open. Such a page closes at once
//!    when a press elsewhere takes the keyboard from it. The ‹ goes back to the row; Esc closes
//!    the row too. A closed page ends what the user did in an app that lives one opening (the
//!    calculator): the island makes it anew (`Manifest::lifetime`).
//! 5. Every effect an app asks for is checked against its manifest first (`apps::host`); a
//!    refusal is the app's bug: a journal line. Timers share one Windows timer
//!    (`host::Timers`); a connector's request runs on a thread of its own and its answer comes
//!    back as `WM_APPS`. A service that stops answering is reported once, until it answers.
//! 6. After every event the island asks the app what it shows outside its page: a notice, a
//!    page of the ribbon, a badge (`app_news.rs`).

use super::{
    App,
    app_field::Presses,
    app_row::RowScroll,
    app_swipe::SwipeDrag,
    timers,
    view::{AppTile, FieldEdit},
    window::WM_APPS,
};
use crate::{
    apps::{
        Applet, Context, Effect, Event, Key, Kind, Live, catalog,
        host::{self, Refusal, Timers},
        net::{Request, Response},
        prefs::Values,
        ui::Page,
    },
    capture::adapters::SystemClipboard,
    fault::{Failed, Fault, What},
    journal,
    lang::tr,
    persist, platform,
    settings::StartPage,
    stage::Sheet,
    update::adapters::http,
};
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{
            GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
        },
        WindowsAndMessaging::{GetForegroundWindow, IsWindow, PostMessageW, SetForegroundWindow},
    },
};

/// A feed of a whole country is a few dozen KB; anything far bigger is not an answer.
const ANSWER_LIMIT: usize = 4 * 1024 * 1024;

pub(super) struct Apps {
    /// The apps that are on, in the row's order.
    pub(super) list: Vec<Slot>,
    pub(super) open: Option<usize>,
    /// The field that has the keyboard, and where its caret is.
    pub(super) edit: Option<FieldEdit>,
    /// How far the page's list is scrolled.
    pub(super) scroll: f32,
    /// How far the row of tiles is scrolled.
    pub(super) row_scroll: f32,
    pub(super) presses: Presses,
    /// A row of the page's list is pressed, maybe to be swiped away.
    pub(super) swipe: Option<SwipeDrag>,
    /// The row of tiles is pressed, maybe to be dragged sideways.
    pub(super) row_drag: Option<RowScroll>,
    /// The page's slider of steps is held: the step it stands on now.
    pub(super) stepping: Option<crate::apps::ui::Action>,
    /// The window that had the keyboard before a page took it, as a number.
    focus_back: Option<isize>,
    /// The page was opened from the ribbon: the ‹ goes back there, not to the row.
    pub(super) from_ribbon: bool,
    timers: Timers,
    answers: (Sender<Answer>, Receiver<Answer>),
}

pub(super) struct Slot {
    pub(super) app: Box<dyn Applet>,
    pub(super) id: &'static str,
    /// The settings as the app last heard them: a change is an `Event::Values`.
    values: Values,
    pub(super) live: Option<Live>,
    /// Its service failed and that was said: said again only after an answer.
    failing: bool,
    /// Its state could not be written and that was said: said again only after a save worked.
    save_failing: bool,
}

struct Answer {
    app: &'static str,
    tag: u16,
    result: Result<Response, Failed>,
}

impl Default for Apps {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            open: None,
            edit: None,
            scroll: 0.0,
            row_scroll: 0.0,
            presses: Presses::default(),
            swipe: None,
            row_drag: None,
            stepping: None,
            focus_back: None,
            from_ribbon: false,
            timers: Timers::default(),
            answers: channel(),
        }
    }
}

/// What the scene needs from the apps, copied: see `render::ViewInput`.
pub(super) struct AppsInput {
    pub(super) tiles: Vec<AppTile>,
    pub(super) row_scroll: f32,
    pub(super) page: Option<PageInput>,
}

pub(super) struct PageInput {
    pub(super) id: &'static str,
    /// The bar's: the page's own, or the app's name.
    pub(super) title: String,
    pub(super) page: Page,
    pub(super) unix_ms: u64,
    pub(super) utc_offset_ms: i64,
    pub(super) scroll: f32,
    pub(super) edit: Option<FieldEdit>,
}

fn short(manifest: &crate::apps::Manifest) -> String {
    if manifest.short.is_empty() {
        manifest.title.clone()
    } else {
        manifest.short.clone()
    }
}

impl App {
    /// At start (`booting`), after the settings file changed and after the country did.
    pub(super) fn sync_apps(&mut self) {
        let wanted = catalog::on(&self.settings.apps, self.region.now);
        let wanted_ids: Vec<&'static str> = wanted.iter().map(|a| a.manifest().id).collect();
        let open_id = self.apps.open.map(|i| self.apps.list[i].id);
        if open_id.is_some_and(|id| !wanted_ids.contains(&id)) {
            self.close_app();
        }
        for gone in self
            .apps
            .list
            .iter()
            .filter(|s| !wanted_ids.contains(&s.id))
        {
            self.apps.timers.drop_app(gone.id);
        }
        let mut old = std::mem::take(&mut self.apps.list);
        let mut started = Vec::new();
        for app in wanted {
            let manifest = app.manifest();
            let values = Values::resolve(&manifest.fields, self.settings.apps.get(manifest.id));
            match old.iter().position(|s| s.id == manifest.id) {
                Some(at) => {
                    let mut slot = old.remove(at);
                    let changed = slot.values != values;
                    slot.values = values;
                    self.apps.list.push(slot);
                    if changed {
                        started.push((self.apps.list.len() - 1, Event::Values));
                    }
                }
                None => {
                    let mut app = app;
                    if let Some(state) = persist::load_app_state(manifest.id) {
                        app.restore(&state);
                    }
                    self.apps.list.push(Slot {
                        app,
                        id: manifest.id,
                        values,
                        live: None,
                        failing: false,
                        save_failing: false,
                    });
                    started.push((self.apps.list.len() - 1, Event::Started));
                    if !self.problems.booting && matches!(manifest.kind, Kind::Connector(_)) {
                        self.show_connected(&manifest);
                    }
                }
            }
        }
        self.apps.open = open_id.and_then(|id| self.apps.list.iter().position(|s| s.id == id));
        if self.apps.list.is_empty() && self.stage.shown().sheet == Some(Sheet::Apps) {
            self.close_menu();
        }
        for (i, event) in started {
            self.send_to(i, event);
        }
        self.sync_app_keys();
        self.sync_live();
    }

    /// The global keys the apps that are on have set: (app, field, key), in the row's order.
    pub(super) fn app_hotkeys(&self) -> Vec<(&'static str, &'static str, crate::hotkey::Hotkey)> {
        let mut keys = Vec::new();
        for slot in &self.apps.list {
            for field in slot.app.manifest().fields {
                if field.kind == crate::apps::prefs::FieldKind::Hotkey
                    && let Some(key) = slot.values.hotkey(field.key)
                {
                    keys.push((slot.id, field.key, key));
                }
            }
        }
        keys
    }

    /// An app's global key was pressed.
    pub(super) fn on_app_hotkey(&mut self, app: &'static str, field: &'static str) {
        if let Some(i) = self.apps.list.iter().position(|s| s.id == app) {
            self.app_event(i, Event::Hotkey(field));
        }
    }

    pub(super) fn has_apps(&self) -> bool {
        !self.apps.list.is_empty()
    }

    pub(super) fn app_open(&self) -> bool {
        self.apps.open.is_some()
    }

    /// How long after the cursor leaves the open page closes; `None` — it stays: the app wants
    /// it so, or the user is typing or in an editor.
    pub(super) fn page_close_away(&self) -> Option<u32> {
        let i = self.apps.open?;
        let ms = self.apps.list[i].app.manifest().close_away_ms?;
        let editing =
            self.apps.edit.is_some() || self.open_page().is_some_and(|p| p.back.is_some());
        (!editing).then_some(ms)
    }

    fn context<'a>(&self, values: &'a Values) -> Context<'a> {
        let unix_ms = persist::now_ms();
        Context {
            now: self.now_ms(),
            unix_ms,
            utc_offset_ms: platform::utc_offset_ms(unix_ms),
            values,
        }
    }

    /// The tallest page of the apps that are on: the island's window must hold it.
    pub(super) fn tallest_app(&self) -> f32 {
        self.apps
            .list
            .iter()
            .map(|s| {
                let cx = self.context(&s.values);
                self.scene.page_height(&s.app.page(&cx))
            })
            .fold(0.0, f32::max)
    }

    pub(super) fn apps_input(&self) -> AppsInput {
        let tiles = self
            .apps
            .list
            .iter()
            .map(|s| {
                let manifest = s.app.manifest();
                AppTile {
                    title: short(&manifest),
                    icon: manifest.icon,
                }
            })
            .collect();
        let page = self.apps.open.map(|i| {
            let slot = &self.apps.list[i];
            let manifest = slot.app.manifest();
            let cx = self.context(&slot.values);
            let page = slot.app.page(&cx);
            PageInput {
                id: slot.id,
                title: page.title.clone().unwrap_or_else(|| short(&manifest)),
                page,
                unix_ms: cx.unix_ms,
                utc_offset_ms: cx.utc_offset_ms,
                scroll: self.apps.scroll,
                edit: self.apps.edit,
            }
        });
        AppsInput {
            tiles,
            row_scroll: self.apps.row_scroll,
            page,
        }
    }

    pub(super) fn launch_app(&mut self, index: usize) {
        if index >= self.apps.list.len() {
            return;
        }
        self.apps.open = Some(index);
        self.apps.scroll = 0.0;
        self.apps.edit = None;
        if self.apps.list[index].app.manifest().keyboard {
            self.take_keyboard();
        }
        self.send_to(index, Event::Opened);
        self.after_apps();
    }

    pub(super) fn add_apps(&mut self) {
        self.close_menu();
        self.open_settings_on(Some(StartPage::Apps));
    }

    /// The ‹ and Esc: the page's own back (an editor's Cancel) if it has one, else out of it.
    pub(super) fn app_back(&mut self) {
        self.leave_field();
        match self.open_page().and_then(|p| p.back) {
            Some(action) => self.app_press(action),
            None => self.close_app(),
        }
    }

    pub(super) fn open_page(&self) -> Option<Page> {
        let slot = &self.apps.list[self.apps.open?];
        Some(slot.app.page(&self.context(&slot.values)))
    }

    /// Back to the row, or to the ribbon the page was opened from.
    pub(super) fn close_app(&mut self) {
        let Some(i) = self.apps.open else {
            return;
        };
        let to_ribbon = self.apps.from_ribbon;
        self.send_to(i, Event::Closed);
        self.end_page();
        self.after_apps();
        if to_ribbon {
            self.close_menu();
        } else if !self.pointer.inside {
            // Back in the row with the cursor away: the row goes the way the control center does.
            self.close_menu_soon();
        }
    }

    pub(super) fn app_press(&mut self, action: crate::apps::ui::Action) {
        if let Some(i) = self.apps.open {
            self.send_to(i, Event::Press(action));
        }
        self.after_apps();
    }

    /// The row is gone (a pull down, the cursor away, a capture that closed every sheet): so is
    /// the page.
    pub(super) fn sync_apps_sheet(&mut self) {
        if let Some(i) = self.apps.open
            && self.stage.shown().sheet != Some(Sheet::Apps)
        {
            self.send_to(i, Event::Closed);
            self.end_page();
        }
    }

    /// The page is gone, however it went: the keyboard goes back, and an app that lives one
    /// opening is made anew.
    fn end_page(&mut self) {
        let Some(i) = self.apps.open.take() else {
            return;
        };
        self.apps.from_ribbon = false;
        self.apps.scroll = 0.0;
        self.apps.edit = None;
        self.apps.presses.selecting = false;
        self.apps.swipe = None;
        self.give_keyboard_back();
        catalog::after_page(&mut self.apps.list[i].app);
    }

    /// A press on the island while a page that types is open: the keyboard comes back to it.
    pub(super) fn reclaim_keyboard(&mut self) {
        if self.page_types() && unsafe { GetForegroundWindow() } != self.island {
            unsafe {
                let _ = SetForegroundWindow(self.island);
            }
        }
    }

    /// WM_KEYDOWN on the island: the keys that type no character.
    pub(super) fn on_app_key(&mut self, wparam: WPARAM) {
        let (true, Some(i)) = (self.page_types(), self.apps.open) else {
            return;
        };
        if self.field_key(wparam.0 as u16) {
            return;
        }
        let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        let key = match wparam.0 as u16 {
            k if k == VK_ESCAPE.0 => {
                if self.open_page().is_some_and(|p| p.back.is_some()) {
                    self.app_back();
                } else {
                    self.close_app();
                    self.close_menu();
                }
                return;
            }
            k if k == VK_UP.0 => Key::Up,
            k if k == VK_DOWN.0 => Key::Down,
            k if k == VK_RETURN.0 => Key::Enter,
            k if k == VK_BACK.0 => Key::Backspace,
            k if k == VK_DELETE.0 => Key::Delete,
            k if k == u16::from(b'C') && ctrl => Key::Copy,
            _ => return,
        };
        self.send_to(i, Event::Key(key));
        self.after_apps();
    }

    /// WM_CHAR on the island: a typed character, after the layout. Control characters (Enter,
    /// Backspace, Ctrl+C) already came as keys.
    pub(super) fn on_app_char(&mut self, wparam: WPARAM) {
        let (true, Some(i)) = (self.page_types(), self.apps.open) else {
            return;
        };
        let Some(c) = char::from_u32(wparam.0 as u32).filter(|c| !c.is_control()) else {
            return;
        };
        if self.field_char(c) {
            return;
        }
        self.send_to(i, Event::Key(Key::Char(c)));
        self.after_apps();
    }

    fn page_types(&self) -> bool {
        self.apps
            .open
            .is_some_and(|i| self.apps.list[i].app.manifest().keyboard)
    }

    fn take_keyboard(&mut self) {
        let before = unsafe { GetForegroundWindow() };
        if before != self.island {
            self.apps.focus_back = Some(before.0 as isize);
        }
        unsafe {
            let _ = SetForegroundWindow(self.island);
        }
    }

    /// `WM_ACTIVATE`: a press elsewhere took the keyboard from the island. A page that closes
    /// when the cursor leaves closes at once, as the cursor is away; only a page that took the
    /// keyboard hears it.
    pub(super) fn on_keyboard_lost(&mut self) {
        if self.pointer.inside || self.page_close_away().is_none() {
            return;
        }
        self.close_app();
        self.close_menu();
    }

    /// Only if the island still has it: a window the user went to keeps it.
    fn give_keyboard_back(&mut self) {
        let Some(back) = self.apps.focus_back.take() else {
            return;
        };
        let back = HWND(back as *mut _);
        unsafe {
            if GetForegroundWindow() == self.island && IsWindow(Some(back)).as_bool() {
                let _ = SetForegroundWindow(back);
            }
        }
    }

    pub(super) fn on_apps_timer(&mut self) {
        self.kill_timer(timers::APPS);
        let open = self.apps.open.map(|i| self.apps.list[i].id);
        let due = self.apps.timers.due(self.now_ms(), open);
        for (id, timer) in due {
            if let Some(i) = self.apps.list.iter().position(|s| s.id == id) {
                self.send_to(i, Event::Timer(timer));
            }
        }
        self.arm_apps_timer();
        self.after_apps();
    }

    fn arm_apps_timer(&self) {
        match self.apps.timers.next() {
            Some(at) => {
                let ms = at
                    .saturating_sub(self.now_ms())
                    .clamp(1, u64::from(u32::MAX));
                self.set_timer(timers::APPS, ms as u32);
            }
            None => self.kill_timer(timers::APPS),
        }
    }

    /// `WM_APPS`: answers from the network. One for an app that was turned off meanwhile is
    /// dropped.
    pub(super) fn on_apps_answers(&mut self) {
        let answers: Vec<Answer> = self.apps.answers.1.try_iter().collect();
        for answer in answers {
            let Some(i) = self.apps.list.iter().position(|s| s.id == answer.app) else {
                continue;
            };
            match &answer.result {
                Err(failed) if !self.apps.list[i].failing => {
                    self.apps.list[i].failing = true;
                    self.report(Fault::new(What::Connector, failed.clone()));
                }
                Err(_) => {}
                Ok(_) => self.apps.list[i].failing = false,
            }
            self.send_to(
                i,
                Event::Fetched {
                    tag: answer.tag,
                    result: answer.result,
                },
            );
        }
        self.after_apps();
    }

    fn fetch(&self, app: &'static str, tag: u16, request: Request) {
        let sender = self.apps.answers.0.clone();
        // A HWND can't cross threads; a number can.
        let island = self.island.0 as isize;
        std::thread::spawn(move || {
            let result =
                http::get(&request.url, ANSWER_LIMIT).map(|body| Response { status: 200, body });
            if sender.send(Answer { app, tag, result }).is_ok() {
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(island as *mut _)), WM_APPS, WPARAM(0), LPARAM(0));
                }
            }
        });
    }

    pub(super) fn app_event(&mut self, i: usize, event: Event) {
        self.send_to(i, event);
        self.after_apps();
    }

    /// One event to one app, and what it asks for carried out. The caller redraws
    /// (`after_apps`).
    fn send_to(&mut self, i: usize, event: Event) {
        let now = self.now_ms();
        let unix_ms = persist::now_ms();
        let slot = &mut self.apps.list[i];
        let manifest = slot.app.manifest();
        let cx = Context {
            now,
            unix_ms,
            utc_offset_ms: platform::utc_offset_ms(unix_ms),
            values: &slot.values,
        };
        let effects = slot.app.update(event, &cx);
        let live = slot.app.live(&cx);
        slot.live = live;
        for effect in effects {
            if let Err(refusal) = host::admit(&manifest, &effect) {
                let reason = match refusal {
                    Refusal::NotAConnector => "not a connector".to_string(),
                    Refusal::Undeclared(host) => format!("undeclared host {host}"),
                };
                journal::warn(tr!(
                    "journal.app_refused",
                    id = manifest.id,
                    effect = effect_name(&effect),
                    reason = reason
                ));
                continue;
            }
            match effect {
                Effect::Copy(text) => {
                    if let Err(failed) = SystemClipboard::new(self.island).put_text(&text) {
                        self.report(Fault::new(What::Copy, failed));
                    }
                }
                Effect::Notify(notice) => self.show_app_notice(manifest.id, notice),
                Effect::Withdraw { tag } => self.withdraw_app_notice(manifest.id, tag),
                Effect::After { timer, ms } | Effect::Every { timer, ms } => {
                    let repeat = matches!(effect, Effect::Every { .. });
                    let now = self.now_ms();
                    self.apps.timers.set(manifest.id, timer, ms, repeat, now);
                    self.arm_apps_timer();
                }
                Effect::Stop { timer } => {
                    self.apps.timers.stop(manifest.id, timer);
                    self.arm_apps_timer();
                }
                Effect::Fetch { tag, request } => self.fetch(manifest.id, tag, request),
                Effect::Close if self.apps.open == Some(i) => self.end_page(),
                Effect::Close => {}
                Effect::Save => self.save_app(i),
                // One sound plays at a time: a preview would silence a ring.
                Effect::Preview(ring) if !self.app_ringing() => {
                    crate::sound::preview(ring, self.settings.volume);
                }
                Effect::Preview(_) => {}
                Effect::OpenSettings => {
                    self.close_app();
                    self.close_menu();
                    self.open_settings_on(Some(StartPage::Apps));
                }
                Effect::Replay(order) => self.on_replay_order(order),
            }
        }
    }

    /// Written at once: an alarm the user just set must survive a crash a minute later.
    fn save_app(&mut self, i: usize) {
        let slot = &mut self.apps.list[i];
        let Some(state) = slot.app.state() else {
            return;
        };
        match persist::save_app_state(slot.id, &state) {
            Ok(()) => slot.save_failing = false,
            Err(failed) if !slot.save_failing => {
                slot.save_failing = true;
                let title = slot.app.manifest().title;
                self.report(Fault::new(What::AppSave, failed).about(title));
            }
            Err(_) => {}
        }
    }

    /// The computer woke up, or its clock or time zone changed: every app plans again.
    pub(super) fn on_clock_changed(&mut self) {
        for i in 0..self.apps.list.len() {
            self.send_to(i, Event::Clock);
        }
        self.after_apps();
    }

    /// After the apps changed: what they show outside their pages, then the picture.
    fn after_apps(&mut self) {
        // A field the page no longer has lets the keyboard go; a page without a list is at its top.
        if let Some(page) = self.open_page() {
            if !page.body.has_list() {
                self.apps.scroll = 0.0;
            }
            if self
                .apps
                .edit
                .is_some_and(|e| !page.body.actions().contains(&e.action))
            {
                self.apps.edit = None;
            }
        }
        self.sync_live();
        self.render();
    }
}

fn effect_name(effect: &Effect) -> &'static str {
    match effect {
        Effect::Copy(_) => "Copy",
        Effect::Notify(_) => "Notify",
        Effect::After { .. } => "After",
        Effect::Every { .. } => "Every",
        Effect::Stop { .. } => "Stop",
        Effect::Withdraw { .. } => "Withdraw",
        Effect::Fetch { .. } => "Fetch",
        Effect::Save => "Save",
        Effect::Close => "Close",
        Effect::Preview(_) => "Preview",
        Effect::OpenSettings => "OpenSettings",
        Effect::Replay(_) => "Replay",
    }
}
