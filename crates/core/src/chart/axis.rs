//! The times and the numbers of a chart: reading a time cell, and the text of the axis
//! labels. Times are UTC, as the grid shows them.

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};

/// Reads a time text as seconds since 1970 in UTC: RFC 3339, an SQL timestamp with or
/// without an offset, or a date. Other text gives `None`.
pub fn parse_time(text: &str) -> Option<f64> {
    let text = text.trim();
    // A time starts with a four-digit year and a dash. This check keeps the parse of
    // other text cheap.
    let bytes = text.as_bytes();
    if bytes.len() < 10 || !bytes[..4].iter().all(u8::is_ascii_digit) || bytes[4] != b'-' {
        return None;
    }
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(seconds(time.with_timezone(&Utc)));
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f%#z", "%Y-%m-%dT%H:%M:%S%.f%#z"] {
        if let Ok(time) = DateTime::parse_from_str(text, format) {
            return Some(seconds(time.with_timezone(&Utc)));
        }
    }
    for format in [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(time) = NaiveDateTime::parse_from_str(text, format) {
            return Some(seconds(Utc.from_utc_datetime(&time)));
        }
    }
    if bytes.len() == 10
        && let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d")
    {
        return Some(seconds(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?)));
    }
    None
}

fn seconds(time: DateTime<Utc>) -> f64 {
    time.timestamp() as f64 + f64::from(time.timestamp_subsec_nanos()) / 1e9
}

/// The text of a time on an axis whose window spans `span` seconds.
pub fn time_label(time: f64, span: f64) -> String {
    let Some(at) = DateTime::<Utc>::from_timestamp_millis((time * 1000.0).round() as i64) else {
        return value_label(time);
    };
    let format = if span < 120.0 {
        "%H:%M:%S"
    } else if span < 2.0 * 86_400.0 {
        "%H:%M"
    } else if span < 400.0 * 86_400.0 {
        "%m-%d %H:%M"
    } else {
        "%Y-%m-%d"
    };
    at.format(format).to_string()
}

/// The full text of one time, for the cursor of a chart.
pub fn time_text(time: f64) -> String {
    DateTime::<Utc>::from_timestamp_millis((time * 1000.0).round() as i64).map_or_else(
        || value_label(time),
        |at| at.format("%Y-%m-%d %H:%M:%S%.3fZ").to_string(),
    )
}

/// The labels of a time axis: the start, the middle, and the end.
pub fn time_labels(min: f64, max: f64) -> [String; 3] {
    let span = max - min;
    [
        time_label(min, span),
        time_label(min + span / 2.0, span),
        time_label(max, span),
    ]
}

/// The short text of a number on an axis, with an SI suffix for large and small values.
pub fn value_label(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let size = value.abs();
    if size == 0.0 {
        return "0".to_owned();
    }
    const UNITS: [(f64, &str); 4] = [(1e12, "T"), (1e9, "G"), (1e6, "M"), (1e3, "k")];
    for (scale, unit) in UNITS {
        if size >= scale {
            return format!("{}{unit}", short(value / scale));
        }
    }
    if size >= 0.01 {
        return short(value);
    }
    const SMALL: [(f64, &str); 3] = [(1e-3, "m"), (1e-6, "µ"), (1e-9, "n")];
    for (scale, unit) in SMALL {
        if size >= scale {
            return format!("{}{unit}", short(value / scale));
        }
    }
    format!("{value:.1e}")
}

/// A number with at most three significant digits and no trailing zeros.
fn short(value: f64) -> String {
    let decimals = match value.abs() {
        size if size >= 100.0 => 0,
        size if size >= 10.0 => 1,
        _ => 2,
    };
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}
