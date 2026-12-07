//! The window clause at the end of a PromQL or a LogQL statement: `OVER 6h STEP 1m`, `OVER A..B`,
//! or `AT <time>`. The reads and writes of the durations and the times live here, so
//! the driver and the range bar reuse them.

/// The window of a statement. The times are Unix seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Window {
    /// An instant query at a time.
    At(f64),
    /// A range query between two times. The step is always set: the text of the clause
    /// sets it, or `auto_step` picks it.
    Range { start: f64, end: f64, step: f64 },
}

/// The full steps that `auto_step` picks from, in seconds. One of each unit: `y` is
/// 365 days and `w` is 7 days.
/// The list is in ascending order, because `auto_step` takes the first step that fits.
const STEPS: [f64; 20] = [
    1.0, 2.0, 5.0, 10.0, 15.0, 30.0, //
    60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, //
    3600.0, 7200.0, 18000.0, 36000.0, 54000.0, //
    86400.0, 108000.0, 604800.0,
];

/// The largest number of points that a range query draws per series.
const MAX_POINTS: f64 = 240.0;

/// The duration units, from the largest. `y` is 365 days and `w` is 7 days, as
/// Prometheus reads them.
const UNITS: [(&str, f64); 7] = [
    ("y", 31_536_000.0),
    ("w", 604_800.0),
    ("d", 86_400.0),
    ("h", 3_600.0),
    ("m", 60.0),
    ("s", 1.0),
    ("ms", 0.001),
];

/// Returns true when the character can be part of the name of a metric or a label.
pub(crate) fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == ':'
}

/// Returns the step of a range query over `range_seconds`. The step keeps the points
/// at `MAX_POINTS` or below, rounded up to a full step.
pub fn auto_step(range_seconds: f64) -> f64 {
    // Rounding both ends to milliseconds can increase the range.
    let range_seconds = (range_seconds * 1000.0).ceil() / 1000.0;
    STEPS
        .into_iter()
        .find(|step| range_seconds / *step < MAX_POINTS)
        .unwrap_or_else(|| {
            const WEEK: f64 = 604_800.0;
            (range_seconds / ((MAX_POINTS - 1.0) * WEEK)).ceil() * WEEK
        })
}

/// Reads the size of one duration unit, in seconds. `ms` comes first, so the `m` of
/// `ms` does not read as a minute.
fn unit_size(rest: &str) -> Option<(&'static str, f64)> {
    if rest.starts_with("ms") {
        return Some(("ms", 0.001));
    }
    UNITS
        .iter()
        .copied()
        .find(|(unit, _)| rest.starts_with(unit))
}

/// Reads a duration in the format of Prometheus, such as `5m` or `1h30m`. The units
/// are `ms`, `s`, `m`, `h`, `d`, `w`, and `y`. Returns the seconds.
pub fn parse_duration(text: &str) -> Option<f64> {
    if text.is_empty() {
        return None;
    }
    let mut total = 0.0;
    let mut rest = text;
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let (unit, size) = unit_size(&rest[digits..])?;
        total += rest[..digits].parse::<f64>().ok()? * size;
        rest = &rest[digits + unit.len()..];
    }
    Some(total)
}

/// Writes seconds in the duration format of Prometheus, such as `15s`, `5m`, or
/// `1h30m`.
pub fn duration_text(seconds: f64) -> String {
    let mut rest = (seconds * 1000.0).round() as i64;
    if rest <= 0 {
        return "0s".to_owned();
    }
    let mut text = String::new();
    for (unit, size) in UNITS {
        let size = (size * 1000.0) as i64;
        let count = rest / size;
        if count > 0 {
            rest -= count * size;
            text.push_str(&count.to_string());
            text.push_str(unit);
        }
    }
    text
}

/// Reads a time as RFC 3339 or Unix seconds. Returns Unix seconds if the server
/// can read the time in UTC.
pub fn parse_time(text: &str) -> Option<f64> {
    let seconds = if let Ok(seconds) = text.parse::<f64>() {
        seconds
    } else {
        let time = chrono::DateTime::parse_from_rfc3339(text).ok()?;
        time.timestamp_millis() as f64 / 1000.0
    };
    is_time(seconds).then_some(seconds)
}

pub(crate) fn is_time(seconds: f64) -> bool {
    utc_time(seconds).is_some()
}

fn utc_time(seconds: f64) -> Option<chrono::DateTime<chrono::Utc>> {
    use chrono::Datelike;

    if !seconds.is_finite() {
        return None;
    }
    let millis = (seconds * 1000.0).round() as i64;
    // RFC 3339 requires a four-digit year.
    chrono::DateTime::from_timestamp_millis(millis).filter(|time| (0..=9999).contains(&time.year()))
}

/// Writes Unix seconds as an RFC 3339 time in UTC. The server keeps milliseconds.
pub fn rfc3339(seconds: f64) -> String {
    utc_time(seconds).map_or_else(String::new, |time| {
        if time.timestamp_subsec_millis() == 0 {
            time.format("%Y-%m-%dT%H:%M:%SZ").to_string()
        } else {
            time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
        }
    })
}
