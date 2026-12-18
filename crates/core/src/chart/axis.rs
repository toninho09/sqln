//! The times and the numbers of a chart: reading a time cell, and the text of the axis
//! labels. Times are UTC, as the grid shows them.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, TimeZone, Utc};

use super::Bucket;

/// The most buckets of an automatic interval.
const MAX_BUCKETS: f64 = 120.0;
/// The widths of an automatic interval and the steps of a time axis, in seconds.
const BUCKET_WIDTHS: [f64; 22] = [
    1.0,
    2.0,
    5.0,
    10.0,
    15.0,
    30.0,
    60.0,
    120.0,
    300.0,
    600.0,
    900.0,
    1800.0,
    3600.0,
    7200.0,
    10_800.0,
    21_600.0,
    43_200.0,
    86_400.0,
    172_800.0,
    604_800.0,
    2_592_000.0,
    31_536_000.0,
];
const MINUTE: f64 = 60.0;
const HOUR: f64 = 3600.0;
const DAY: f64 = 86_400.0;
const WEEK: f64 = 604_800.0;
/// The width of a month for the text of an interval.
const MONTH: f64 = 2_592_000.0;
/// 1970-01-01 was a Thursday: a week that starts on Monday starts 3 days earlier.
const MONDAY_OFFSET: f64 = 3.0 * DAY;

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

/// The width of an automatic interval: the smallest width that splits `span` seconds in
/// at most 120 buckets.
pub fn auto_bucket(span: f64) -> f64 {
    BUCKET_WIDTHS
        .iter()
        .copied()
        .find(|width| span / width <= MAX_BUCKETS)
        .unwrap_or(BUCKET_WIDTHS[BUCKET_WIDTHS.len() - 1])
}

/// The width of an interval in seconds. A month counts 30 days; `auto` is the width of
/// the automatic interval.
pub fn bucket_width(bucket: Bucket, auto: f64) -> f64 {
    match bucket {
        Bucket::Auto => auto,
        Bucket::Minute => MINUTE,
        Bucket::Hour => HOUR,
        Bucket::Day => DAY,
        Bucket::Week => WEEK,
        Bucket::Month => MONTH,
    }
}

/// The start of the interval that holds `time`, in UTC. A week starts on Monday, and a
/// month on its first day.
pub fn bucket_start(time: f64, bucket: Bucket, auto: f64) -> f64 {
    let floor = |width: f64| (time / width).floor() * width;
    match bucket {
        Bucket::Auto => floor(auto),
        Bucket::Minute => floor(MINUTE),
        Bucket::Hour => floor(HOUR),
        Bucket::Day => floor(DAY),
        Bucket::Week => ((time + MONDAY_OFFSET) / WEEK).floor() * WEEK - MONDAY_OFFSET,
        Bucket::Month => DateTime::<Utc>::from_timestamp(time.floor() as i64, 0)
            .and_then(|at| {
                Utc.with_ymd_and_hms(at.year(), at.month(), 1, 0, 0, 0)
                    .single()
            })
            .map_or_else(|| floor(DAY), |start| start.timestamp() as f64),
    }
}

/// The text of the start of an interval, as a bar label.
pub fn bucket_label(start: f64, bucket: Bucket, auto: f64) -> String {
    let format = match bucket {
        Bucket::Month => "%Y-%m",
        Bucket::Day | Bucket::Week => "%Y-%m-%d",
        Bucket::Hour => "%Y-%m-%d %H:00",
        Bucket::Minute => "%Y-%m-%d %H:%M",
        Bucket::Auto if auto >= DAY => "%Y-%m-%d",
        Bucket::Auto if auto >= MINUTE => "%Y-%m-%d %H:%M",
        Bucket::Auto => "%Y-%m-%d %H:%M:%S",
    };
    DateTime::<Utc>::from_timestamp_millis((start * 1000.0).round() as i64)
        .map_or_else(|| value_label(start), |at| at.format(format).to_string())
}

/// The text of the start of an interval with its weekday when the interval is a day or a
/// week, such as `2026-12-07 (Mon)`.
pub fn bucket_example(start: f64, bucket: Bucket, auto: f64) -> String {
    let label = bucket_label(start, bucket, auto);
    let days = match bucket {
        Bucket::Day | Bucket::Week => true,
        Bucket::Auto => auto == DAY || auto == WEEK,
        _ => false,
    };
    match DateTime::<Utc>::from_timestamp_millis((start * 1000.0).round() as i64) {
        Some(at) if days => format!("{label} ({})", at.format("%a")),
        _ => label,
    }
}

/// The width of an interval as text, such as `5m` or `1h`.
pub fn span_text(seconds: f64) -> String {
    const UNITS: [(f64, &str); 4] = [(DAY, "d"), (HOUR, "h"), (MINUTE, "m"), (1.0, "s")];
    let (size, unit) = UNITS
        .iter()
        .copied()
        .find(|(size, _)| seconds >= *size)
        .unwrap_or((1.0, "s"));
    format!("{}{unit}", value_label(seconds / size))
}

/// The ticks of an axis: round values (1, 2, or 5 times a power of ten) at most `count`
/// of them, and the bounds that the first and the last tick give. The ticks split the
/// bounds in equal parts. A flat range grows around its value.
pub fn nice_axis(min: f64, max: f64, count: usize) -> ((f64, f64), Vec<f64>) {
    let (min, max) = spread(min, max);
    let parts = count.max(2) - 1;
    let rough = (max - min) / parts as f64;
    let power = 10f64.powf(rough.log10().floor());
    let mut steps = [1.0, 2.0, 5.0, 10.0, 20.0]
        .into_iter()
        .map(|step| step * power);
    let step = steps
        .find(|step| ((max / step).ceil() - (min / step).floor()) as usize <= parts)
        .unwrap_or(power * 50.0);
    ticks_of(min, max, step)
}

/// The ticks of a time axis: round times at most `count` of them, and their bounds.
pub fn time_axis(min: f64, max: f64, count: usize) -> ((f64, f64), Vec<f64>) {
    let (min, max) = spread(min, max);
    let parts = count.max(2) - 1;
    match BUCKET_WIDTHS
        .iter()
        .copied()
        .find(|step| ((max / step).ceil() - (min / step).floor()) as usize <= parts)
    {
        Some(step) => ticks_of(min, max, step),
        None => nice_axis(min, max, count),
    }
}

fn ticks_of(min: f64, max: f64, step: f64) -> ((f64, f64), Vec<f64>) {
    let first = (min / step).floor() as i64;
    let last = ((max / step).ceil() as i64).max(first + 1);
    // An integer times the step keeps a tick such as 0.3 free of float noise.
    let ticks: Vec<f64> = (first..=last)
        .map(|index| index as f64 * step + 0.0)
        .collect();
    ((ticks[0], ticks[ticks.len() - 1]), ticks)
}

/// A range with room: a flat range grows around its value.
pub fn spread(min: f64, max: f64) -> (f64, f64) {
    if max > min {
        (min, max)
    } else if min == 0.0 {
        (0.0, 1.0)
    } else {
        let pad = min.abs() / 10.0;
        (min - pad, max + pad)
    }
}

/// The separator of the digit groups of a full number in a chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NumberFormat {
    /// `1 234 567.5`, with a narrow space.
    #[default]
    ThinSpace,
    /// `1,234,567.5`.
    Comma,
    /// `1.234.567,5`.
    Dot,
    /// `1234567.5`.
    Plain,
}

impl NumberFormat {
    pub const ALL: [Self; 4] = [Self::ThinSpace, Self::Comma, Self::Dot, Self::Plain];

    /// The separator of the groups and the decimal mark.
    fn marks(self) -> (Option<char>, char) {
        match self {
            Self::ThinSpace => (Some(THIN_SPACE), '.'),
            Self::Comma => (Some(','), '.'),
            Self::Dot => (Some('.'), ','),
            Self::Plain => (None, '.'),
        }
    }
}

/// The narrow no-break space between the digit groups. It takes one column.
pub const THIN_SPACE: char = '\u{202f}';
/// The most decimals of a full number.
const MAX_DECIMALS: usize = 6;

/// The full text of a number: every digit of the integer part in groups of three, and at
/// most six decimals, or more for a small number.
pub fn full_value(value: f64, format: NumberFormat) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let mut text = format!("{value}");
    if let Some(dot) = text.find('.')
        && text.len() - dot - 1 > MAX_DECIMALS
    {
        // A small number keeps its first significant digits.
        let size = value.abs();
        let decimals = if size >= 1.0 || size == 0.0 {
            MAX_DECIMALS
        } else {
            ((-size.log10()).ceil() as usize + MAX_DECIMALS - 1).min(340)
        };
        text = format!("{value:.decimals$}");
        text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    let (separator, decimal) = format.marks();
    let (sign, rest) = text
        .strip_prefix('-')
        .map_or(("", text.as_str()), |rest| ("-", rest));
    let (whole, fraction) = rest
        .split_once('.')
        .map_or((rest, None), |(whole, fraction)| (whole, Some(fraction)));
    let mut out = String::from(sign);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0
            && (whole.len() - index).is_multiple_of(3)
            && let Some(separator) = separator
        {
            out.push(separator);
        }
        out.push(digit);
    }
    if let Some(fraction) = fraction {
        out.push(decimal);
        out.push_str(fraction);
    }
    if out == "-0" { "0".to_owned() } else { out }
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
