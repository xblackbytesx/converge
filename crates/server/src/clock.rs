//! Time and time zones (jiff). One place for the conversions the server
//! needs, so handlers never touch the calendar arithmetic themselves.
//!
//! Database timestamps (`timestamptz`) are read and bound through
//! `jiff_sqlx::Timestamp` (sqlx has no jiff feature); `Ts` and `ts` below
//! keep that wrapper at the query edge.

use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};

pub use jiff_sqlx::Timestamp as Ts;
use jiff_sqlx::ToSqlx;

/// The time zone database is compiled in (`tzdb-bundle-always`), so zone
/// names never depend on the host or the image.
pub type Tz = TimeZone;

/// Now, as a database value.
pub fn now_ts() -> Ts {
    Timestamp::now().to_sqlx()
}

/// A jiff timestamp as a database value.
pub fn ts(t: Timestamp) -> Ts {
    t.to_sqlx()
}

/// `days` whole days from now (24-hour days: expiries are durations).
pub fn days_from_now(days: i64) -> Timestamp {
    Timestamp::now() + SignedDuration::from_hours(days * 24)
}

/// A zone by IANA name, or None when the database has no such zone.
pub fn zone(name: &str) -> Option<Tz> {
    jiff::tz::db().get(name).ok()
}

/// A stored zone name, falling back to UTC (the column is checked on save).
pub fn zone_or_utc(name: &str) -> Tz {
    zone(name).unwrap_or(TimeZone::UTC)
}

/// The zone's IANA name, as people chose it.
pub fn zone_name(tz: &Tz) -> &str {
    tz.iana_name().unwrap_or("UTC")
}

/// Every zone name, sorted, for the settings picker.
pub fn zone_names() -> Vec<String> {
    let mut names: Vec<String> = jiff::tz::db().available().map(|n| n.to_string()).collect();
    names.sort();
    names
}

/// The calendar date of `t` in `tz`.
pub fn local_date(t: Timestamp, tz: &Tz) -> Date {
    t.to_zoned_datetime(tz.clone()).date()
}

/// The first moment of `d` in `tz` (a DST gap at midnight moves to the
/// first moment that exists).
pub fn start_of(d: Date, tz: &Tz) -> Timestamp {
    d.to_zoned_datetime(tz.clone())
        .and_then(|z| z.start_of_day())
        .map(|z| z.timestamp())
        .unwrap_or_else(|_| d.to_zoned_datetime(TimeZone::UTC).map(|z| z.timestamp()).unwrap_or(Timestamp::UNIX_EPOCH))
}

/// Days since 0001-01-01 in `tz`: the day number the token counters use.
pub fn day_number(t: Timestamp, tz: &Tz) -> i32 {
    let d = local_date(t, tz);
    (date(1, 1, 1).duration_until(d).as_secs() / 86_400) as i32
}

/// From `t` until the next midnight in `tz` (a plain day if that fails).
pub fn until_midnight(t: Timestamp, tz: &Tz) -> std::time::Duration {
    local_date(t, tz)
        .tomorrow()
        .ok()
        .map(|d| t.duration_until(start_of(d, tz)))
        .and_then(|d| std::time::Duration::try_from(d).ok())
        .unwrap_or(std::time::Duration::from_secs(86_400))
}

/// `t` in `tz` with a strftime pattern.
pub fn format(t: Timestamp, tz: &Tz, pattern: &str) -> String {
    t.to_zoned_datetime(tz.clone()).strftime(pattern).to_string()
}

/// `n` days after `d` (saturates at the calendar's end).
pub fn add_days(d: Date, n: i64) -> Date {
    d.checked_add(n.days()).unwrap_or(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_and_day_numbers_follow_the_zone() {
        let ams = zone("Europe/Amsterdam").unwrap();
        let t: Timestamp = "2026-11-02T22:30:00Z".parse().unwrap();
        assert_eq!(local_date(t, &ams), date(2026, 11, 2));
        assert_eq!(until_midnight(t, &ams).as_secs(), 1800);
        let next: Timestamp = "2026-11-02T23:00:01Z".parse().unwrap();
        assert_eq!(day_number(next, &ams), day_number(t, &ams) + 1);
        assert_eq!(zone_name(&ams), "Europe/Amsterdam");
        assert!(zone("Mars/Olympus").is_none());
    }

    #[test]
    fn a_dst_gap_at_midnight_starts_the_day_at_one() {
        // Santiago skips 00:00-01:00 when DST starts (2026-09-06).
        let scl = zone("America/Santiago").unwrap();
        let start = start_of(date(2026, 9, 6), &scl);
        assert_eq!(format(start, &scl, "%H:%M"), "01:00");
    }

    #[test]
    fn zone_names_include_the_common_ones() {
        let names = zone_names();
        assert!(names.iter().any(|n| n == "Europe/Amsterdam"));
        assert!(names.iter().any(|n| n == "UTC"));
    }
}
