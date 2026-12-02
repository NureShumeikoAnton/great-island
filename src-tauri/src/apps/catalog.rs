//! Every app the island has, in the launcher's order, which of them the user's country gets,
//! and which of those are on.

use super::{
    Applet, Lifetime, alarm::Alarm, calculator::Calculator, clock::Clock, prefs,
    prefs::AppPrefs, replay::Replay,
};
use crate::region::Region;

pub fn all() -> Vec<Box<dyn Applet>> {
    vec![
        Box::new(Calculator::default()),
        Box::new(Alarm::default()),
        Box::new(Clock::default()),
        Box::new(Replay::default()),
    ]
}

/// The apps offered in the user's country: the settings window lists these.
pub fn here(region: Region) -> Vec<Box<dyn Applet>> {
    all()
        .into_iter()
        .filter(|app| app.manifest().regions.offers(region))
        .collect()
}

/// The apps the user has on, in the launcher's order. One that is off, or not offered in the
/// country, is not created at all: it gets no events, keeps no timers and reaches nothing.
pub fn on(prefs: &AppPrefs, region: Region) -> Vec<Box<dyn Applet>> {
    here(region)
        .into_iter()
        .filter(|app| {
            let m = app.manifest();
            prefs::is_on(&m.kind, prefs.get(m.id))
        })
        .collect()
}

/// After its page closed: an app that lives one opening is made anew, the others go on.
pub fn after_page(app: &mut Box<dyn Applet>) {
    let manifest = app.manifest();
    if manifest.lifetime == Lifetime::Page
        && let Some(fresh) = all().into_iter().find(|a| a.manifest().id == manifest.id)
    {
        *app = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{Context, Event, Key, prefs::Values};
    use crate::lang::{self, Lang};
    use std::collections::BTreeSet;

    #[test]
    fn ids_are_unique_and_plain() {
        let ids: Vec<&str> = all().iter().map(|a| a.manifest().id).collect();
        assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
        for id in ids {
            assert!(!id.is_empty());
            assert!(
                id.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{id}"
            );
        }
    }

    #[test]
    fn every_app_has_a_title_in_every_language() {
        for lang in [Lang::En, Lang::Ru, Lang::Uk] {
            lang::with(lang, || {
                for app in all() {
                    let m = app.manifest();
                    assert!(
                        !m.title.is_empty() && !m.title.starts_with("app."),
                        "{}",
                        m.id
                    );
                }
            });
        }
    }

    #[test]
    fn a_page_s_actions_are_its_own() {
        for app in all() {
            let m = app.manifest();
            let values = Values::resolve(&m.fields, None);
            let page = app.page(&Context::bare(&values));
            let actions = page.body.actions();
            let distinct: BTreeSet<u16> = actions.iter().map(|a| a.0).collect();
            assert_eq!(distinct.len(), actions.len(), "{}", m.id);
        }
    }

    #[test]
    fn the_calculator_starts_from_zero_at_every_opening() {
        let values = Values::default();
        let cx = Context::bare(&values);
        let mut app = all().remove(0);
        assert_eq!(app.manifest().id, "calculator");
        let fresh = app.page(&cx);
        app.update(Event::Key(Key::Char('7')), &cx);
        assert_ne!(app.page(&cx), fresh);
        after_page(&mut app);
        assert_eq!(app.page(&cx), fresh);
    }

    fn ids(apps: &[Box<dyn Applet>]) -> Vec<&'static str> {
        apps.iter().map(|a| a.manifest().id).collect()
    }

    fn switched(id: &str, on: bool) -> AppPrefs {
        let mut prefs = AppPrefs::new();
        prefs.insert(
            id.into(),
            prefs::Prefs {
                on: Some(on),
                ..Default::default()
            },
        );
        prefs
    }

    #[test]
    fn an_app_switched_off_is_not_created() {
        assert!(ids(&on(&AppPrefs::new(), Region::UNKNOWN)).contains(&"calculator"));
        let off = switched("calculator", false);
        assert!(!ids(&on(&off, Region::UNKNOWN)).contains(&"calculator"));
    }

    #[test]
    fn air_raid_alerts_are_offered_only_in_ukraine() {
        let ua = Region::parse("UA");
        let us = Region::parse("US");
        assert!(ids(&here(ua)).contains(&"air_alarm"));
        assert!(!ids(&here(us)).contains(&"air_alarm"));
        assert!(ids(&here(us)).contains(&"calculator"));
        let alarm_on = switched("air_alarm", true);
        assert!(ids(&on(&alarm_on, ua)).contains(&"air_alarm"));
        assert!(!ids(&on(&alarm_on, us)).contains(&"air_alarm"));
    }

    #[test]
    fn a_country_the_island_cant_tell_gets_no_country_s_app() {
        let unknown = ids(&here(Region::UNKNOWN));
        assert!(unknown.contains(&"calculator"));
        assert!(!unknown.contains(&"air_alarm"));
    }
}
