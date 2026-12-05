//! Converts CQL values to grid cells, and the text of a parameter to a CQL value.

use std::fmt::Write as _;
use std::net::IpAddr;

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Timelike as _};
use scylla::cluster::metadata::{ColumnType, NativeType};
use scylla::value::{
    Counter, CqlDate, CqlDecimal, CqlTime, CqlTimestamp, CqlTimeuuid, CqlValue, CqlVarint,
};

use crate::connector::ExecError;
use crate::grid::{MAX_EXPONENT, RowWriter, Value};
use crate::sql::parameters::{Kind, Parameter};
use crate::text;

/// The days between the zero of a CQL `date` and 1970-01-01.
const DATE_ZERO: i64 = 1 << 31;

/// Writes one cell. A number keeps the number form of the grid, and a collection is CQL
/// literal text.
pub fn push_cell(row: &mut RowWriter, value: Option<&CqlValue>) {
    let Some(value) = value else {
        row.push(Value::Null);
        return;
    };
    match value {
        CqlValue::Ascii(text) | CqlValue::Text(text) => row.push(Value::Text(text)),
        CqlValue::Blob(bytes) => row.push(Value::binary(bytes)),
        CqlValue::Empty => row.push(Value::Text("")),
        CqlValue::TinyInt(_)
        | CqlValue::SmallInt(_)
        | CqlValue::Int(_)
        | CqlValue::BigInt(_)
        | CqlValue::Counter(_)
        | CqlValue::Varint(_)
        | CqlValue::Decimal(_)
        | CqlValue::Float(_)
        | CqlValue::Double(_) => row.push(Value::Number(&scalar(value))),
        _ => row.push(Value::Text(&scalar(value))),
    }
}

/// Returns the text of a value without quotes. A collection has the form of a literal.
pub fn scalar(value: &CqlValue) -> String {
    match value {
        CqlValue::Ascii(text) | CqlValue::Text(text) => text.clone(),
        CqlValue::Boolean(value) => value.to_string(),
        CqlValue::Blob(bytes) => hex(bytes),
        CqlValue::Empty => String::new(),
        CqlValue::TinyInt(number) => number.to_string(),
        CqlValue::SmallInt(number) => number.to_string(),
        CqlValue::Int(number) => number.to_string(),
        CqlValue::BigInt(number) | CqlValue::Counter(Counter(number)) => number.to_string(),
        CqlValue::Varint(number) => integer_text(number.as_signed_bytes_be_slice()),
        CqlValue::Decimal(number) => {
            let (bytes, scale) = number.as_signed_be_bytes_slice_and_exponent();
            decimal_text(bytes, scale)
        }
        CqlValue::Float(number) => number.to_string(),
        CqlValue::Double(number) => number.to_string(),
        CqlValue::Timestamp(CqlTimestamp(millis)) => DateTime::from_timestamp_millis(*millis)
            .map_or_else(
                || millis.to_string(),
                |time| time.format("%Y-%m-%d %H:%M:%S%.3fZ").to_string(),
            ),
        CqlValue::Date(CqlDate(days)) => i64::from(*days)
            .checked_sub(DATE_ZERO)
            .and_then(|days| {
                NaiveDate::from_ymd_opt(1970, 1, 1)?
                    .checked_add_signed(chrono::Duration::days(days))
            })
            .map_or_else(|| days.to_string(), |date| date.to_string()),
        CqlValue::Time(CqlTime(nanos)) => time_text(*nanos),
        CqlValue::Duration(duration) => format!(
            "{}mo{}d{}ns",
            duration.months, duration.days, duration.nanoseconds
        ),
        CqlValue::Inet(address) => address.to_string(),
        CqlValue::Uuid(uuid) => uuid.to_string(),
        CqlValue::Timeuuid(uuid) => uuid.to_string(),
        _ => literal(value),
    }
}

/// Writes a value as CQL literal text, as a collection holds it.
fn literal(value: &CqlValue) -> String {
    let mut out = String::new();
    write_literal(&mut out, Some(value));
    out
}

fn write_literal(out: &mut String, value: Option<&CqlValue>) {
    let Some(value) = value else {
        out.push_str("null");
        return;
    };
    let list = |out: &mut String, open: char, items: &[CqlValue], close: char| {
        out.push(open);
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            write_literal(out, Some(item));
        }
        out.push(close);
    };
    match value {
        CqlValue::List(items) | CqlValue::Vector(items) => list(out, '[', items, ']'),
        CqlValue::Set(items) => list(out, '{', items, '}'),
        CqlValue::Map(pairs) => {
            out.push('{');
            for (index, (key, item)) in pairs.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_literal(out, Some(key));
                out.push_str(": ");
                write_literal(out, Some(item));
            }
            out.push('}');
        }
        CqlValue::Tuple(items) => {
            out.push('(');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_literal(out, item.as_ref());
            }
            out.push(')');
        }
        CqlValue::UserDefinedType { fields, .. } => {
            out.push('{');
            for (index, (name, item)) in fields.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                out.push_str(name);
                out.push_str(": ");
                write_literal(out, item.as_ref());
            }
            out.push('}');
        }
        CqlValue::Ascii(_)
        | CqlValue::Text(_)
        | CqlValue::Timestamp(_)
        | CqlValue::Date(_)
        | CqlValue::Time(_)
        | CqlValue::Inet(_) => {
            out.push('\'');
            out.push_str(&scalar(value).replace('\'', "''"));
            out.push('\'');
        }
        _ => out.push_str(&scalar(value)),
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn time_text(nanos: i64) -> String {
    let seconds = nanos.div_euclid(1_000_000_000);
    let fraction = nanos.rem_euclid(1_000_000_000);
    format!(
        "{:02}:{:02}:{:02}.{fraction:09}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// Writes a two's complement big-endian integer in base 10.
fn integer_text(bytes: &[u8]) -> String {
    let negative = bytes.first().is_some_and(|byte| byte & 0x80 != 0);
    let mut magnitude: Vec<u8> = bytes.to_vec();
    if negative {
        // The magnitude of a negative number is its complement plus one.
        for byte in &mut magnitude {
            *byte = !*byte;
        }
        for byte in magnitude.iter_mut().rev() {
            let (sum, carry) = byte.overflowing_add(1);
            *byte = sum;
            if !carry {
                break;
            }
        }
    }
    let mut digits = Vec::new();
    while magnitude.iter().any(|byte| *byte != 0) {
        let mut remainder = 0u32;
        for byte in &mut magnitude {
            let value = (remainder << 8) | u32::from(*byte);
            *byte = (value / 10) as u8;
            remainder = value % 10;
        }
        digits.push(b'0' + remainder as u8);
    }
    if digits.is_empty() {
        digits.push(b'0');
    }
    if negative {
        digits.push(b'-');
    }
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// Writes the value `unscaled × 10^-scale`. A positive scale follows Java
/// `BigDecimal.toString`: a small adjusted exponent uses the exponent form, so a large scale
/// keeps the text short. A negative scale still writes its zeros, unlike `BigDecimal.toString`.
/// Writes the digits with a point after the first digit. The digits are never empty.
fn mantissa(digits: &str) -> String {
    let (first, rest) = digits.split_at(1);
    if rest.is_empty() {
        first.to_owned()
    } else {
        format!("{first}.{rest}")
    }
}

fn decimal_text(bytes: &[u8], scale: i32) -> String {
    let integer = integer_text(bytes);
    let (sign, digits) = match integer.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", integer.as_str()),
    };
    // The exponent of the first digit.
    let adjusted = digits.len() as i64 - 1 - i64::from(scale);
    let Ok(scale) = usize::try_from(scale) else {
        // Above the limit, the text uses the exponent form and writes no zeros.
        if i64::from(scale).abs() > MAX_EXPONENT {
            return format!("{sign}{}E+{adjusted}", mantissa(digits));
        }
        let zeros = "0".repeat(scale.unsigned_abs() as usize);
        return format!("{sign}{digits}{zeros}");
    };
    if scale == 0 {
        return integer;
    }
    // Below -6, the text uses the exponent form.
    if adjusted < -6 {
        return format!("{sign}{}E{adjusted}", mantissa(digits));
    }
    let digits = format!("{digits:0>width$}", width = scale + 1);
    let (whole, fraction) = digits.split_at(digits.len() - scale);
    format!("{sign}{whole}.{fraction}")
}

/// Reads base-10 digits with an optional sign as a two's complement big-endian integer.
fn integer_bytes(text: &str) -> Option<Vec<u8>> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // The magnitude in base 256, the most significant byte first.
    let mut magnitude = vec![0u8];
    for digit in digits.bytes() {
        let mut carry = u32::from(digit - b'0');
        for byte in magnitude.iter_mut().rev() {
            let value = u32::from(*byte) * 10 + carry;
            *byte = (value & 0xff) as u8;
            carry = value >> 8;
        }
        while carry > 0 {
            magnitude.insert(0, (carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    // A sign bit needs room.
    if magnitude.first().is_some_and(|byte| byte & 0x80 != 0) {
        magnitude.insert(0, 0);
    }
    if negative {
        for byte in &mut magnitude {
            *byte = !*byte;
        }
        for byte in magnitude.iter_mut().rev() {
            let (sum, carry) = byte.overflowing_add(1);
            *byte = sum;
            if !carry {
                break;
            }
        }
    }
    Some(magnitude)
}

/// Reads a decimal number such as `-12.50` as its unscaled digits and its scale.
fn decimal_parts(text: &str) -> Option<(Vec<u8>, i32)> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let scale = i32::try_from(fraction.len()).ok()?;
    Some((integer_bytes(&format!("{whole}{fraction}"))?, scale))
}

fn timestamp(text: &str) -> Option<i64> {
    if let Ok(millis) = text.parse::<i64>() {
        return Some(millis);
    }
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(time.timestamp_millis());
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f%#z", "%Y-%m-%dT%H:%M:%S%.f%#z"] {
        if let Ok(time) = DateTime::parse_from_str(text, format) {
            return Some(time.timestamp_millis());
        }
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(time) = NaiveDateTime::parse_from_str(text, format) {
            return Some(time.and_utc().timestamp_millis());
        }
    }
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    Some(date.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis())
}

fn date(text: &str) -> Option<u32> {
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    let zero = NaiveDate::from_ymd_opt(1970, 1, 1)?;
    u32::try_from(date.signed_duration_since(zero).num_days() + DATE_ZERO).ok()
}

fn time(text: &str) -> Option<i64> {
    let time = NaiveTime::parse_from_str(text, "%H:%M:%S%.f").ok()?;
    Some(i64::from(time.num_seconds_from_midnight()) * 1_000_000_000 + i64::from(time.nanosecond()))
}

fn blob(text: &str) -> Option<Vec<u8>> {
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok())
        .collect()
}

/// Converts the text of a parameter to the type of its marker. A type without a text
/// form, such as a collection, is refused.
fn value_of(parameter: &Parameter, kind: &ColumnType<'_>) -> Result<Option<CqlValue>, ExecError> {
    if parameter.kind == Kind::Null {
        return Ok(None);
    }
    let ColumnType::Native(native) = kind else {
        return Err(ExecError::new(text::cassandra_no_parameter_type(
            &kind.to_string(),
        )));
    };
    let value = parameter.value.trim();
    let text = parameter.value.as_str();
    let converted = match native {
        NativeType::Ascii => Some(CqlValue::Ascii(text.to_owned())),
        NativeType::Text => Some(CqlValue::Text(text.to_owned())),
        NativeType::Boolean => match value.to_ascii_lowercase().as_str() {
            "true" => Some(CqlValue::Boolean(true)),
            "false" => Some(CqlValue::Boolean(false)),
            _ => None,
        },
        NativeType::TinyInt => value.parse().ok().map(CqlValue::TinyInt),
        NativeType::SmallInt => value.parse().ok().map(CqlValue::SmallInt),
        NativeType::Int => value.parse().ok().map(CqlValue::Int),
        NativeType::BigInt => value.parse().ok().map(CqlValue::BigInt),
        NativeType::Counter => value
            .parse()
            .ok()
            .map(|number| CqlValue::Counter(Counter(number))),
        NativeType::Float => value.parse().ok().map(CqlValue::Float),
        NativeType::Double => value.parse().ok().map(CqlValue::Double),
        NativeType::Varint => integer_bytes(value)
            .map(|bytes| CqlValue::Varint(CqlVarint::from_signed_bytes_be(bytes))),
        NativeType::Decimal => decimal_parts(value).map(|(bytes, scale)| {
            CqlValue::Decimal(CqlDecimal::from_signed_be_bytes_and_exponent(bytes, scale))
        }),
        NativeType::Uuid => value.parse().ok().map(CqlValue::Uuid),
        NativeType::Timeuuid => value
            .parse::<uuid::Uuid>()
            .ok()
            .map(|uuid| CqlValue::Timeuuid(CqlTimeuuid::from(uuid))),
        NativeType::Timestamp => {
            timestamp(value).map(|millis| CqlValue::Timestamp(CqlTimestamp(millis)))
        }
        NativeType::Date => date(value).map(|days| CqlValue::Date(CqlDate(days))),
        NativeType::Time => time(value).map(|nanos| CqlValue::Time(CqlTime(nanos))),
        NativeType::Inet => value.parse::<IpAddr>().ok().map(CqlValue::Inet),
        NativeType::Blob => blob(value).map(CqlValue::Blob),
        _ => {
            return Err(ExecError::new(text::cassandra_no_parameter_type(
                &native.to_string(),
            )));
        }
    };
    converted.map(Some).ok_or_else(|| {
        ExecError::new(text::cassandra_bad_parameter(
            &parameter.name,
            &native.to_string(),
        ))
    })
}

/// Converts each parameter to the type of its marker, in the order of the markers.
pub fn bind(
    markers: &[&ColumnType<'_>],
    parameters: &[Parameter],
) -> Result<Vec<Option<CqlValue>>, ExecError> {
    if markers.len() != parameters.len() {
        return Err(ExecError::new(text::cassandra_parameter_count(
            markers.len(),
            parameters.len(),
        )));
    }
    markers
        .iter()
        .zip(parameters)
        .map(|(kind, parameter)| value_of(parameter, kind))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_round_trip_through_their_bytes() {
        for text in [
            "0",
            "1",
            "-1",
            "127",
            "128",
            "-128",
            "-129",
            "255",
            "65536",
            "-98765432109876543210",
        ] {
            let bytes = integer_bytes(text).unwrap();
            assert_eq!(integer_text(&bytes), text, "{bytes:?}");
        }
    }

    #[test]
    fn decimals_keep_their_scale() {
        let (bytes, scale) = decimal_parts("-12.050").unwrap();
        assert_eq!(scale, 3);
        assert_eq!(decimal_text(&bytes, scale), "-12.050");
        assert_eq!(decimal_text(&integer_bytes("5").unwrap(), 3), "0.005");
        assert_eq!(decimal_text(&integer_bytes("5").unwrap(), -2), "500");
        assert_eq!(
            decimal_text(&integer_bytes("5").unwrap(), -4096).len(),
            4097
        );
        assert_eq!(decimal_text(&integer_bytes("5").unwrap(), -4097), "5E+4097");
        assert_eq!(
            decimal_text(&integer_bytes("-123").unwrap(), i32::MIN),
            "-1.23E+2147483650"
        );
    }

    #[test]
    fn decimals_below_one_millionth_use_the_exponent_form() {
        // The values follow Java BigDecimal.toString, as the Cassandra tools print them.
        assert_eq!(decimal_text(&integer_bytes("1").unwrap(), 6), "0.000001");
        assert_eq!(decimal_text(&integer_bytes("1").unwrap(), 7), "1E-7");
        assert_eq!(decimal_text(&integer_bytes("-123").unwrap(), 9), "-1.23E-7");
        assert_eq!(decimal_text(&integer_bytes("0").unwrap(), 7), "0E-7");
        // A scale near the largest i32 gives a short text, not a string of zeros.
        assert_eq!(
            decimal_text(&integer_bytes("5").unwrap(), i32::MAX),
            "5E-2147483647"
        );
    }

    #[test]
    fn dates_and_times_read_their_text_back() {
        let days = date("2026-12-03").unwrap();
        assert_eq!(scalar(&CqlValue::Date(CqlDate(days))), "2026-12-03");
        let nanos = time("13:05:09.000000042").unwrap();
        assert_eq!(
            scalar(&CqlValue::Time(CqlTime(nanos))),
            "13:05:09.000000042"
        );
        let millis = timestamp("2026-12-03 10:00:00.250Z").unwrap();
        assert_eq!(
            scalar(&CqlValue::Timestamp(CqlTimestamp(millis))),
            "2026-12-03 10:00:00.250Z"
        );
        assert_eq!(timestamp("2026-12-03T10:00:00.250+00:00"), Some(millis));
    }

    #[test]
    fn collections_use_the_literal_form() {
        let value = CqlValue::Map(vec![(
            CqlValue::Text("it's".to_owned()),
            CqlValue::List(vec![CqlValue::Int(1), CqlValue::Int(2)]),
        )]);
        assert_eq!(scalar(&value), "{'it''s': [1, 2]}");
        assert_eq!(scalar(&CqlValue::Blob(vec![0, 255])), "0x00ff");
        assert_eq!(blob("0x00ff"), Some(vec![0, 255]));
    }
}
