//! World time's places: Windows' time zones, through a port (the adapter is
//! `adapters/zones.rs`). A place is stored by the zone's key, which never changes; its name is
//! Windows' display name without the offset in front, in the language of Windows.

use crate::fault::Failed;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    /// Windows' key name, "Tokyo Standard Time": what is stored.
    pub key: String,
    /// "(UTC+09:00) Osaka, Sapporo, Tokyo".
    pub display: String,
}

pub trait Zones {
    fn list(&self) -> Result<Vec<Zone>, Failed>;
    /// The zone's distance from UTC at that moment, summer time included.
    fn offset(&self, key: &str, unix_ms: u64) -> Result<i64, Failed>;
    fn here(&self) -> Result<String, Failed>;
}

/// "UTC+02:00", "UTC−03:30", "UTC" at no distance.
pub fn utc_label(offset_ms: i64) -> String {
    if offset_ms == 0 {
        return "UTC".into();
    }
    let sign = if offset_ms > 0 { '+' } else { '−' };
    let minutes = offset_ms.unsigned_abs() / 60_000;
    format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The display name without "(UTC+09:00) " in front: the offset is shown apart, as it is now.
pub fn name(display: &str) -> &str {
    match display
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(") "))
    {
        Some((_, name)) => name,
        None => display,
    }
}

pub fn matches(display: &str, query: &str) -> bool {
    let name = display.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| name.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_loses_its_offset_in_front() {
        assert_eq!(
            name("(UTC+09:00) Осака, Саппоро, Токио"),
            "Осака, Саппоро, Токио"
        );
        assert_eq!(
            name("(UTC) Coordinated Universal Time"),
            "Coordinated Universal Time"
        );
        assert_eq!(name("Kyiv"), "Kyiv");
    }

    #[test]
    fn the_distance_from_utc_reads_as_windows_writes_it() {
        assert_eq!(utc_label(2 * 3_600_000), "UTC+02:00");
        assert_eq!(utc_label(-(3 * 3_600_000 + 1_800_000)), "UTC−03:30");
        assert_eq!(utc_label(0), "UTC");
    }

    #[test]
    fn a_search_finds_every_word_anywhere() {
        let tokyo = "(UTC+09:00) Осака, Саппоро, Токио";
        assert!(matches(tokyo, "токио"));
        assert!(matches(tokyo, "саппоро осака"));
        assert!(!matches(tokyo, "киев"));
        assert!(matches(tokyo, ""));
    }
}
