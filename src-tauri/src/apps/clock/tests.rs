use super::*;
use crate::{
    apps::prefs::{Prefs, Values},
    fault::Failed,
    lang::{self, Lang},
};
use zones::Zone;

/// Tuesday 24 November 2026, 10:00 in Kyiv (UTC+2).
const NOW: u64 = 1_795_507_200_000;
const KYIV: i64 = 2 * 3_600_000;
const HOUR: u64 = 3_600_000;

struct FakeZones;

impl Zones for FakeZones {
    fn list(&self) -> Result<Vec<Zone>, Failed> {
        Ok(vec![
            Zone {
                key: "Tokyo Standard Time".into(),
                display: "(UTC+09:00) Осака, Саппоро, Токио".into(),
            },
            Zone {
                key: "GMT Standard Time".into(),
                display: "(UTC+00:00) Дублин, Эдинбург, Лиссабон, Лондон".into(),
            },
            Zone {
                key: "FLE Standard Time".into(),
                display: "(UTC+02:00) Хельсинки, Киев, Рига".into(),
            },
        ])
    }

    fn offset(&self, key: &str, _: u64) -> Result<i64, Failed> {
        Ok(if key.starts_with("Tokyo") {
            9 * HOUR as i64
        } else {
            0
        })
    }

    fn here(&self) -> Result<String, Failed> {
        Ok("FLE Standard Time".into())
    }
}

fn values(stored: serde_json::Value) -> Values {
    let app = Clock::with(Box::new(FakeZones));
    let prefs: Prefs = serde_json::from_value(serde_json::json!({ "values": stored })).unwrap();
    Values::resolve(&app.manifest().fields, Some(&prefs))
}

fn cx(values: &Values, now: u64) -> Context<'_> {
    Context {
        now: 0,
        unix_ms: now,
        utc_offset_ms: KYIV,
        values,
    }
}

fn clock(v: &Values) -> Clock {
    let mut c = Clock::with(Box::new(FakeZones));
    c.update(Event::Started, &cx(v, NOW));
    c
}

fn press(c: &mut Clock, v: &Values, code: u16, now: u64) -> Vec<Effect> {
    c.update(Event::Press(Action(code)), &cx(v, now))
}

fn notices(fx: &[Effect]) -> Vec<&Notice> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Notify(n) => Some(n),
            _ => None,
        })
        .collect()
}

fn planned(fx: &[Effect]) -> Option<u64> {
    fx.iter().find_map(|e| match e {
        Effect::After { timer: PLAN, ms } => Some(*ms),
        _ => None,
    })
}

#[test]
fn a_timer_rings_at_its_end_and_stops_after_five_minutes() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        press(&mut c, &v, PRESET + 2, NOW);
        let fx = press(&mut c, &v, START, NOW);
        assert_eq!(planned(&fx), Some(5 * 60_000));
        assert!(
            fx.contains(&Effect::Save),
            "a running timer survives a restart"
        );

        let fx = c.update(Event::Timer(PLAN), &cx(&v, NOW + 5 * 60_000));
        let rung = notices(&fx);
        assert_eq!(rung.len(), 1);
        assert_eq!(rung[0].ring, Some(Ring::Timer));
        assert!(!rung[0].urgent, "a timer rings by the usual rules");
        assert_eq!(rung[0].keys.len(), 2);

        let fx = c.update(Event::Timer(PLAN), &cx(&v, NOW + 10 * 60_000));
        assert!(fx.contains(&Effect::Withdraw { tag: TIMER_TAG }));
        assert_eq!(c.saved.timer.run, Run::Idle);
    });
}

#[test]
fn a_minute_more_from_the_notice_starts_it_again() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        press(&mut c, &v, PRESET, NOW);
        press(&mut c, &v, START, NOW);
        c.update(Event::Timer(PLAN), &cx(&v, NOW + 60_000));
        let fx = press(&mut c, &v, MORE, NOW + 70_000);
        assert!(fx.contains(&Effect::Withdraw { tag: TIMER_TAG }));
        assert_eq!(c.saved.timer.run, Run::Running { end: NOW + 130_000 });
    });
}

#[test]
fn a_timer_that_ended_in_sleep_is_told_quietly() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        press(&mut c, &v, START, NOW);
        let fx = c.update(Event::Clock, &cx(&v, NOW + HOUR));
        let told = notices(&fx);
        assert_eq!(told[0].title, "Таймер закончился в 10:05");
        assert_eq!(told[0].ring, None);
        assert_eq!(c.saved.timer.run, Run::Idle);
    });
}

fn add_alarm(c: &mut Clock, v: &Values, h: u8, now: u64) {
    press(c, v, NEW, now);
    let e = c.editor.as_mut().unwrap();
    e.alarm.h = h;
    e.alarm.m = 0;
    press(c, v, SAVE, now);
}

#[test]
fn an_alarm_rings_urgently_with_its_own_sound_and_snoozes() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({ "snooze": "5" }));
        let mut c = clock(&v);
        add_alarm(&mut c, &v, 10, NOW);
        press(&mut c, &v, NEW, NOW);
        // From the melody on: rising, barrel organ, march.
        for _ in 0..2 {
            press(&mut c, &v, SOUND, NOW);
        }
        let fx = press(&mut c, &v, SOUND, NOW);
        assert!(
            fx.contains(&Effect::Preview(Ring::March)),
            "heard as picked"
        );
        let e = c.editor.as_mut().unwrap();
        e.alarm.h = 11;
        press(&mut c, &v, SAVE, NOW);

        let fx = c.update(Event::Timer(PLAN), &cx(&v, NOW + HOUR));
        let rung = notices(&fx);
        assert_eq!(rung[0].title, "Будильник · 11:00");
        assert_eq!(rung[0].ring, Some(Ring::March));
        assert!(rung[0].urgent);
        assert!(!c.saved.alarms[1].on, "a one-time alarm turns itself off");

        let fx = press(&mut c, &v, SNOOZE, NOW + HOUR + 10_000);
        assert_eq!(planned(&fx), Some(5 * 60_000));
        let told = notices(&fx);
        assert_eq!(told[0].title, "Будильник отложен");
        assert_eq!(told[0].text, "Зазвонит в 11:05");
        assert_eq!(told[0].tag, SNOOZE_TAG);
        let fx = c.update(Event::Timer(PLAN), &cx(&v, NOW + HOUR + 310_000));
        assert_eq!(notices(&fx)[0].title, "Будильник · 11:00", "it rings again");
        assert_eq!(notices(&fx)[0].ring, Some(Ring::March), "with its sound");
        assert!(fx.contains(&Effect::Withdraw { tag: SNOOZE_TAG }));
    });
}

#[test]
fn a_snooze_is_turned_off_from_its_notice() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        add_alarm(&mut c, &v, 11, NOW);
        c.update(Event::Timer(PLAN), &cx(&v, NOW + HOUR));
        press(&mut c, &v, SNOOZE, NOW + HOUR);
        let fx = press(&mut c, &v, SNOOZE_OFF, NOW + HOUR + 1_000);
        assert!(fx.contains(&Effect::Withdraw { tag: SNOOZE_TAG }));
        assert!(c.saved.snooze.is_none());
        assert_eq!(planned(&fx), None, "nothing is due any more");
    });
}

#[test]
fn a_drag_takes_an_alarm_away() {
    let v = values(serde_json::json!({}));
    let mut c = clock(&v);
    add_alarm(&mut c, &v, 6, NOW);
    add_alarm(&mut c, &v, 8, NOW);
    press(&mut c, &v, TAB_ALARM, NOW);
    let page = c.page(&cx(&v, NOW));
    assert!(page.body.actions().contains(&Action(REMOVE + 1)));
    press(&mut c, &v, REMOVE, NOW);
    assert_eq!(c.saved.alarms.len(), 1);
    assert_eq!(c.saved.alarms[0].h, 8);
}

#[test]
fn the_timer_is_set_in_hours_minutes_and_seconds() {
    let v = values(serde_json::json!({}));
    let mut c = clock(&v);
    press(&mut c, &v, T_SPIN + 2, NOW);
    for d in "013005".chars() {
        c.update(Event::Key(Key::Char(d)), &cx(&v, NOW));
    }
    assert_eq!(c.saved.timer.set, HOUR + 30 * 60_000 + 5_000);
    press(&mut c, &v, T_SPIN + 6, NOW);
    assert_eq!(c.saved.timer.set, HOUR + 30 * 60_000 + 6_000, "a second up");
    let fx = press(&mut c, &v, START, NOW);
    assert_eq!(planned(&fx), Some(HOUR + 30 * 60_000 + 6_000));
}

#[test]
fn too_much_typed_is_the_most_a_part_takes() {
    let v = values(serde_json::json!({}));
    let mut c = clock(&v);
    press(&mut c, &v, T_SPIN + 2, NOW);
    for d in "999999".chars() {
        c.update(Event::Key(Key::Char(d)), &cx(&v, NOW));
    }
    assert_eq!(c.saved.timer.set, (23 * 3600 + 59 * 60 + 59) * 1000);
}

#[test]
fn a_set_alarm_says_how_long_until_it_rings() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        press(&mut c, &v, TAB_ALARM, NOW);
        press(&mut c, &v, NEW, NOW);
        let e = c.editor.as_mut().unwrap();
        (e.alarm.h, e.alarm.m) = (17, 25);
        let fx = press(&mut c, &v, SAVE, NOW);
        assert_eq!(
            c.page(&cx(&v, NOW)).toast.as_deref(),
            Some("До будильника 7 ч 25 мин")
        );
        assert!(fx.contains(&Effect::After {
            timer: TOAST,
            ms: TOAST_MS
        }));
        c.update(Event::Timer(TOAST), &cx(&v, NOW + TOAST_MS));
        assert_eq!(c.page(&cx(&v, NOW)).toast, None);
    });
}

#[test]
fn an_alarm_unanswered_for_ten_minutes_is_missed() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        add_alarm(&mut c, &v, 11, NOW);
        c.update(Event::Timer(PLAN), &cx(&v, NOW + HOUR));
        let fx = c.update(Event::Timer(PLAN), &cx(&v, NOW + HOUR + 10 * 60_000));
        assert!(fx.contains(&Effect::Withdraw { tag: ALARM_TAG }));
        assert_eq!(notices(&fx)[0].title, "Пропущен будильник 11:00");
        assert_eq!(notices(&fx)[0].text, "Звонил 10 минут");
    });
}

#[test]
fn an_alarm_due_in_sleep_is_missed_without_a_ring() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        add_alarm(&mut c, &v, 11, NOW);
        let fx = c.update(Event::Clock, &cx(&v, NOW + 3 * HOUR));
        let told = notices(&fx);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].title, "Пропущен будильник 11:00");
        assert_eq!(told[0].ring, None);
        assert!(c.ringing.is_none());
    });
}

#[test]
fn the_editor_types_hours_then_minutes() {
    let v = values(serde_json::json!({}));
    let mut c = clock(&v);
    press(&mut c, &v, NEW, NOW);
    for d in "0730".chars() {
        c.update(Event::Key(Key::Char(d)), &cx(&v, NOW));
    }
    let e = c.editor.as_ref().unwrap();
    assert_eq!((e.alarm.h, e.alarm.m), (7, 30));
    press(&mut c, &v, M_DOWN, NOW);
    press(&mut c, &v, DAY + 6, NOW);
    c.update(
        Event::Edited {
            action: Action(NAME),
            text: "Пробежка".into(),
        },
        &cx(&v, NOW),
    );
    c.update(Event::Key(Key::Enter), &cx(&v, NOW));
    assert!(c.editor.is_none());
    let a = &c.saved.alarms[0];
    assert_eq!(
        (a.h, a.m, a.days, a.name.as_str()),
        (7, 29, 0b100_0000, "Пробежка")
    );
}

#[test]
fn the_page_keeps_one_height_on_every_tab() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({ "cities": ["Tokyo Standard Time"] }));
        let mut c = clock(&v);
        for tab in [TAB_TIMER, TAB_STOPWATCH, TAB_ALARM, TAB_WORLD] {
            press(&mut c, &v, tab, NOW);
            assert!(c.page(&cx(&v, NOW)).body.flexible() > 0, "tab {tab}");
        }
        press(&mut c, &v, NEW, NOW);
        let page = c.page(&cx(&v, NOW));
        assert_eq!(page.back, Some(Action(CANCEL)));
        assert!(page.body.flexible() > 0, "the editor too");
    });
}

#[test]
fn world_time_reads_the_cities_from_the_settings() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({ "cities": ["Tokyo Standard Time", "Nowhere"] }));
        let c = clock(&v);
        assert_eq!(c.cities.len(), 1, "a zone Windows doesn't have is left out");
        assert_eq!(c.cities[0].name, "Осака, Саппоро, Токио");
        let found = c.lookup("cities", "токио");
        assert_eq!(found[0].value, "Tokyo Standard Time");
        assert_eq!(found[0].detail, "UTC+09:00");
        assert_eq!(
            c.describe("cities", "GMT Standard Time").unwrap().label,
            "Дублин, Эдинбург, Лиссабон, Лондон"
        );
    });
}

#[test]
fn the_ribbon_has_a_page_for_each_that_runs() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({}));
        let mut c = clock(&v);
        let live = c.live(&cx(&v, NOW)).unwrap();
        assert!(
            live.ribbons.iter().all(|r| r.reach == Reach::Ended),
            "idle: out of the ribbon, in their places"
        );
        press(&mut c, &v, START, NOW);
        press(&mut c, &v, SW_START, NOW);
        let live = c.live(&cx(&v, NOW + 1_000)).unwrap();
        assert_eq!(live.ribbons.len(), 2);
        assert!(live.ribbons.iter().all(|r| r.reach == Reach::Rest));
        assert_eq!(live.ribbons[1].action, Some(Action(SHOW_STOPWATCH)));
        assert_eq!(live.badge, None);
        let keys: Vec<Action> = live.ribbons[1].keys.iter().map(|k| k.action).collect();
        assert_eq!(
            keys,
            [Action(SW_LAP), Action(SW_PAUSE)],
            "used without the page"
        );
        press(&mut c, &v, PAUSE, NOW + 2_000);
        let live = c.live(&cx(&v, NOW + 3_000)).unwrap();
        assert_eq!(live.ribbons[0].keys[1].action, Action(RESUME));
        press(&mut c, &v, RESET, NOW + 4_000);
        press(&mut c, &v, SW_PAUSE, NOW + 4_000);
        let live = c.live(&cx(&v, NOW + 5_000)).unwrap();
        assert_eq!(live.ribbons[1].reach, Reach::Swipe, "paused");
        let reset = &live.ribbons[0];
        assert_eq!(reset.reach, Reach::Ended);
        let keys: Vec<Action> = reset.keys.iter().map(|k| k.action).collect();
        assert_eq!(keys, [Action(START)], "started again from the ribbon");
    });
}

#[test]
fn world_time_puts_a_pressed_city_in_focus() {
    lang::with(Lang::Ru, || {
        let v = values(serde_json::json!({ "cities": ["Tokyo Standard Time"] }));
        let mut c = clock(&v);
        press(&mut c, &v, TAB_WORLD, NOW);
        assert_eq!(
            c.focused().name,
            "Хельсинки, Киев, Рига",
            "the computer's own zone"
        );
        press(&mut c, &v, FOCUS, NOW);
        assert_eq!(c.focused().name, "Осака, Саппоро, Токио");
        let page = c.page(&cx(&v, NOW));
        assert!(
            page.body.actions().contains(&Action(FOCUS_HERE)),
            "here is a row now"
        );
        assert_eq!(page.corner, Some((Symbol::Plus, Action(ADD_CITY))));
        let fx = press(&mut c, &v, ADD_CITY, NOW);
        assert!(fx.contains(&Effect::OpenSettings));
        press(&mut c, &v, FOCUS_HERE, NOW);
        assert!(c.saved.focus.is_none());
    });
}

#[test]
fn what_is_kept_comes_back_after_a_restart() {
    let v = values(serde_json::json!({}));
    let mut c = clock(&v);
    add_alarm(&mut c, &v, 6, NOW);
    press(&mut c, &v, START, NOW);
    let state = c.state().unwrap();
    let mut again = Clock::with(Box::new(FakeZones));
    again.restore(&state);
    assert_eq!(again.saved, c.saved);
    again.restore(&serde_json::json!({ "alarms": "nonsense" }));
    assert_eq!(
        again.saved, c.saved,
        "a state that doesn't read changes nothing"
    );
}
