//! The local time and the relative time of a time value, such as `3 min ago`. The grid
//! keeps the text of the database; the row window and the status bar show this text.

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Utc};

/// The local form of a time value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeInfo {
    /// The time in the zone of the machine. A value without a zone has none: it shows
    /// no conversion.
    pub local: Option<String>,
    /// The distance to now, such as `3 min ago` or `in 2 h`.
    pub relative: String,
}

/// Reads a time text: RFC 3339, an SQL timestamp with or without an offset, or a date.
/// A value without an offset counts as a time in the zone `local`, for the relative
/// text only. Other text gives `None`.
pub fn time_info(text: &str, now: DateTime<Utc>, local: FixedOffset) -> Option<TimeInfo> {
    let text = text.trim();
    // A time starts with a four-digit year and a dash. This check keeps the parse of
    // other text cheap.
    let bytes = text.as_bytes();
    if bytes.len() < 10 || !bytes[..4].iter().all(u8::is_ascii_digit) || bytes[4] != b'-' {
        return None;
    }
    if let Some(time) = zoned(text) {
        let utc = time.with_timezone(&Utc);
        return Some(TimeInfo {
            local: Some(
                utc.with_timezone(&local)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string(),
            ),
            relative: relative(now, utc),
        });
    }
    let naive = naive(text)?;
    let utc = local
        .from_local_datetime(&naive)
        .single()?
        .with_timezone(&Utc);
    Some(TimeInfo {
        local: None,
        relative: relative(now, utc),
    })
}

/// Reads a time text with the clock and the zone of the machine.
pub fn time_info_now(text: &str) -> Option<TimeInfo> {
    let now = chrono::Local::now();
    time_info(text, now.with_timezone(&Utc), *now.offset())
}

fn zoned(text: &str) -> Option<DateTime<FixedOffset>> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(time);
    }
    ["%Y-%m-%d %H:%M:%S%.f%#z", "%Y-%m-%dT%H:%M:%S%.f%#z"]
        .into_iter()
        .find_map(|format| DateTime::parse_from_str(text, format).ok())
}

fn naive(text: &str) -> Option<NaiveDateTime> {
    let time = [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
    ]
    .into_iter()
    .find_map(|format| NaiveDateTime::parse_from_str(text, format).ok());
    if time.is_some() {
        return time;
    }
    (text.len() == 10)
        .then(|| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok())
        .flatten()?
        .and_hms_opt(0, 0, 0)
}

/// Writes the distance from `now` to `time` in the largest whole unit.
pub fn relative(now: DateTime<Utc>, time: DateTime<Utc>) -> String {
    let seconds = now.signed_duration_since(time).num_seconds();
    let past = seconds >= 0;
    let seconds = seconds.unsigned_abs();
    if seconds < 45 {
        return crate::text::TIME_NOW.to_owned();
    }
    let (count, unit) = match seconds {
        s if s < 3_600 => ((s + 30) / 60, "min"),
        s if s < 86_400 => (s / 3_600, "h"),
        s if s < 30 * 86_400 => (s / 86_400, "d"),
        s if s < 365 * 86_400 => (s / (30 * 86_400), "mo"),
        s => (s / (365 * 86_400), "y"),
    };
    let count = count.max(1);
    if past {
        crate::text::time_ago(count, unit)
    } else {
        crate::text::time_in(count, unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap()
    }

    fn zone(hours: i32) -> FixedOffset {
        FixedOffset::east_opt(hours * 3_600).unwrap()
    }

    #[test]
    fn a_zoned_value_shows_the_local_time_and_the_distance() {
        let info = time_info("2026-12-18 11:57:00+00", now(), zone(-3)).unwrap();
        assert_eq!(info.local.as_deref(), Some("2026-12-18 08:57:00"));
        assert_eq!(info.relative, "3 min ago");
        let info = time_info("2026-12-18T14:00:00Z", now(), zone(0)).unwrap();
        assert_eq!(info.relative, "in 2 h");
    }

    #[test]
    fn a_value_without_a_zone_uses_the_machine_zone_only_for_the_distance() {
        let info = time_info("2026-12-18 09:00:00", now(), zone(-3)).unwrap();
        assert_eq!(info.local, None);
        assert_eq!(info.relative, "just now");
        let info = time_info("2026-12-13", now(), zone(0)).unwrap();
        assert_eq!(info.relative, "5 d ago");
    }

    #[test]
    fn large_distances_use_months_and_years() {
        assert_eq!(
            time_info("2026-09-01", now(), zone(0)).unwrap().relative,
            "3 mo ago"
        );
        assert_eq!(
            time_info("2024-01-01", now(), zone(0)).unwrap().relative,
            "2 y ago"
        );
    }

    #[test]
    fn other_text_is_not_a_time() {
        assert_eq!(time_info("12345", now(), zone(0)), None);
        assert_eq!(time_info("2026-13-45 xx", now(), zone(0)), None);
    }
}
