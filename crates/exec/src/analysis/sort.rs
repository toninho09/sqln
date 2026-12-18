//! The order of loaded rows by the values of one column, for a click on a header.

use std::borrow::Cow;
use std::cmp::Ordering;

use crate::compare::data::decimal_form;
use crate::grid::{ResultTable, Value};

/// The value of a cell as the order compares it.
enum Key<'a> {
    Number(Number<'a>),
    Text(&'a str),
    Binary(&'a [u8]),
    Null,
}

/// A number in the plain form of `decimal`, such as `-12.5`, with its sign and the
/// length of its whole part. The compare reads the two parts without a search for the point.
struct Number<'a> {
    text: Cow<'a, str>,
    negative: bool,
    whole_len: usize,
}

impl<'a> Number<'a> {
    fn new(text: Cow<'a, str>) -> Self {
        let negative = text.starts_with('-');
        let digits = &text[usize::from(negative)..];
        let whole_len = digits
            .split_once('.')
            .map_or(digits.len(), |(whole, _)| whole.len());
        Self {
            text,
            negative,
            whole_len,
        }
    }

    fn whole(&self) -> &str {
        &self.text[usize::from(self.negative)..self.whole_len + usize::from(self.negative)]
    }

    /// The fraction without its point. `decimal` removes the zeros at its end, so the
    /// compare of the digits is the compare of the numbers.
    fn fraction(&self) -> &str {
        let text = &self.text[usize::from(self.negative)..];
        text.get(self.whole_len..)
            .and_then(|rest| rest.strip_prefix('.'))
            .unwrap_or("")
    }
}

impl Ord for Number<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        // A negative number comes first, and among two negative numbers the larger module
        // comes first.
        other.negative.cmp(&self.negative).then_with(|| {
            let order = self
                .whole()
                .len()
                .cmp(&other.whole().len())
                .then_with(|| self.whole().cmp(other.whole()))
                .then_with(|| self.fraction().cmp(other.fraction()));
            if self.negative {
                order.reverse()
            } else {
                order
            }
        })
    }
}

impl PartialEq for Number<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Number<'_> {}

impl PartialOrd for Number<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Key<'_> {
    /// Numbers come first, then text, then bytes, and `NULL` comes last.
    fn rank(&self) -> u8 {
        match self {
            Key::Number(_) => 0,
            Key::Text(_) => 1,
            Key::Binary(_) => 2,
            Key::Null => 3,
        }
    }
}

impl Ord for Key<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Key::Number(a), Key::Number(b)) => a.cmp(b),
            (Key::Text(a), Key::Text(b)) => a.cmp(b),
            (Key::Binary(a), Key::Binary(b)) => a.cmp(b),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

impl PartialEq for Key<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Key<'_> {}

impl PartialOrd for Key<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn key(value: Option<Value<'_>>) -> Key<'_> {
    match value {
        Some(Value::Number(text)) => {
            decimal_form(text).map_or(Key::Text(text), |text| Key::Number(Number::new(text)))
        }
        Some(Value::Text(text)) => Key::Text(text),
        Some(Value::Binary(bytes)) => Key::Binary(bytes.bytes()),
        Some(Value::Null) | None => Key::Null,
    }
}

/// The largest fraction length of a number in the fast order. A larger fraction goes
/// to the general order.
const MAX_FRACTION: u32 = 18;

const RADIX_BITS: u32 = 8;
const RADIX: usize = 1 << RADIX_BITS;
const RADIX_MASK: u64 = (RADIX - 1) as u64;

const POW10: [u64; 19] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
    10_000_000_000,
    100_000_000_000,
    1_000_000_000_000,
    10_000_000_000_000,
    100_000_000_000_000,
    1_000_000_000_000_000,
    10_000_000_000_000_000,
    100_000_000_000_000_000,
    1_000_000_000_000_000_000,
];

/// A number of the fast order: its digits as one integer, the number of fraction digits,
/// and its sign.
#[derive(Debug, PartialEq, Eq)]
struct NumPart {
    magnitude: u64,
    fraction_len: u32,
    negative: bool,
}

enum PlainScan {
    Value {
        magnitude: u64,
        fraction_len: u32,
        negative: bool,
    },
    TooBig,
    NotPlain,
}

/// Reads a text that is already in its plain form, as `is_plain` accepts it. It scans the
/// bytes one time and reads the digits at the same time.
fn scan_plain(text: &str) -> PlainScan {
    let bytes = text.as_bytes();
    let (negative, digits) = match bytes.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, bytes),
    };
    if digits.is_empty() {
        return PlainScan::NotPlain;
    }
    let mut point = false;
    let mut whole_len = 0usize;
    let mut fraction_len = 0usize;
    let mut first_whole = 0u8;
    let mut last_fraction = 0u8;
    let mut magnitude = 0u64;
    let mut overflow = false;
    for &byte in digits {
        if byte == b'.' {
            if point {
                return PlainScan::NotPlain;
            }
            point = true;
            continue;
        }
        if !byte.is_ascii_digit() {
            return PlainScan::NotPlain;
        }
        if point {
            fraction_len += 1;
            last_fraction = byte;
        } else {
            if whole_len == 0 {
                first_whole = byte;
            }
            whole_len += 1;
        }
        if !overflow {
            match magnitude
                .checked_mul(10)
                .and_then(|value| value.checked_add(u64::from(byte - b'0')))
            {
                Some(value) => magnitude = value,
                None => overflow = true,
            }
        }
    }
    if whole_len == 0 {
        return PlainScan::NotPlain;
    }
    if whole_len > 1 && first_whole == b'0' {
        return PlainScan::NotPlain;
    }
    if point && (fraction_len == 0 || last_fraction == b'0') {
        return PlainScan::NotPlain;
    }
    if negative && whole_len == 1 && first_whole == b'0' && !point {
        return PlainScan::NotPlain;
    }
    if overflow || fraction_len > u32::MAX as usize {
        return PlainScan::TooBig;
    }
    PlainScan::Value {
        magnitude,
        fraction_len: fraction_len as u32,
        negative,
    }
}

/// Reads any decimal text that `decimal` accepts into the fast form, without a copy.
/// It returns `None` when the text is not a number or when the general order must read it.
fn scan_decimal(text: &str) -> Option<NumPart> {
    let text = text.trim();
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mantissa, mut exponent) = match rest.find(['e', 'E']) {
        Some(at) => (&rest[..at], rest[at + 1..].parse::<i64>().ok()?),
        None => (rest, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if (whole.is_empty() && fraction.is_empty()) || !digits_only(whole) || !digits_only(fraction) {
        return None;
    }
    exponent = exponent.checked_sub(i64::try_from(fraction.len()).ok()?)?;
    let whole_bytes = whole.as_bytes();
    let fraction_bytes = fraction.as_bytes();
    let total = whole_bytes.len() + fraction_bytes.len();
    let byte_at = |index: usize| {
        if index < whole_bytes.len() {
            whole_bytes[index]
        } else {
            fraction_bytes[index - whole_bytes.len()]
        }
    };
    let mut start = 0;
    while start < total && byte_at(start) == b'0' {
        start += 1;
    }
    let mut end = total;
    while end > start && byte_at(end - 1) == b'0' {
        end -= 1;
        exponent = exponent.checked_add(1)?;
    }
    if start == end {
        return Some(NumPart {
            magnitude: 0,
            fraction_len: 0,
            negative: false,
        });
    }
    if exponent.unsigned_abs() > crate::grid::MAX_EXPONENT as u64 {
        return None;
    }
    let mut magnitude = 0u64;
    for index in start..end {
        let digit = u64::from(byte_at(index) - b'0');
        magnitude = magnitude
            .checked_mul(10)
            .and_then(|value| value.checked_add(digit))?;
    }
    if exponent >= 0 {
        let exponent = usize::try_from(exponent).ok()?;
        if exponent > MAX_FRACTION as usize {
            return None;
        }
        magnitude = magnitude.checked_mul(POW10[exponent])?;
        Some(NumPart {
            magnitude,
            fraction_len: 0,
            negative,
        })
    } else {
        let fraction_len = exponent.unsigned_abs();
        if fraction_len > u64::from(MAX_FRACTION) {
            return None;
        }
        Some(NumPart {
            magnitude,
            fraction_len: fraction_len as u32,
            negative,
        })
    }
}

/// Returns the parts of a number for the fast order, or `None` when the general order
/// must read it.
fn fast_part(text: &str) -> Option<NumPart> {
    match scan_plain(text) {
        PlainScan::Value {
            magnitude,
            fraction_len,
            negative,
        } => {
            if fraction_len > MAX_FRACTION || magnitude > i64::MAX as u64 {
                return None;
            }
            Some(NumPart {
                magnitude,
                fraction_len,
                negative,
            })
        }
        PlainScan::TooBig => None,
        PlainScan::NotPlain => scan_decimal(text).filter(|part| part.magnitude <= i64::MAX as u64),
    }
}

#[derive(Clone, Copy)]
struct Record {
    key: u64,
    index: usize,
}

/// A stable radix order of `records` by `key`, from `min` to `max`. The bits above the
/// range of the keys are equal for each record, so the passes skip them.
fn radix_sort(records: &mut Vec<Record>, min: u64, max: u64) {
    let span = max - min;
    if span == 0 {
        return;
    }
    let bits = (u64::BITS - span.leading_zeros()) as usize;
    let passes = bits.div_ceil(RADIX_BITS as usize);
    let mut buffer = vec![Record { key: 0, index: 0 }; records.len()];
    let mut counts = [0usize; RADIX];
    for pass in 0..passes {
        counts.fill(0);
        let shift = pass * RADIX_BITS as usize;
        for record in records.iter() {
            let digit = ((record.key.wrapping_sub(min) >> shift) & RADIX_MASK) as usize;
            counts[digit] += 1;
        }
        let mut sum = 0;
        for count in counts.iter_mut() {
            let size = *count;
            *count = sum;
            sum += size;
        }
        for record in records.iter() {
            let digit = ((record.key.wrapping_sub(min) >> shift) & RADIX_MASK) as usize;
            let place = counts[digit];
            buffer[place] = *record;
            counts[digit] = place + 1;
        }
        std::mem::swap(records, &mut buffer);
    }
}

fn tie_ordered(run: &[Record], tie: &[usize]) -> bool {
    run.windows(2).all(|pair| {
        let a = pair[0].index;
        let b = pair[1].index;
        tie.get(a).cmp(&tie.get(b)).then_with(|| a.cmp(&b)).is_le()
    })
}

/// Orders a table when every value of `column` is a number of the fast form. It returns
/// `None` for any other table, and the general order reads it.
fn sorted_numbers(
    table: &ResultTable,
    column: usize,
    descending: bool,
    tie: &[usize],
) -> Option<Vec<usize>> {
    let mut parts = Vec::with_capacity(table.rows.len());
    let mut max_fraction = 0u32;
    for row in &table.rows {
        let Some(Value::Number(text)) = row.get(column) else {
            return None;
        };
        let part = fast_part(text)?;
        max_fraction = max_fraction.max(part.fraction_len);
        parts.push(part);
    }
    // Without a row, the keys have no minimum and the radix order has no range.
    if parts.is_empty() {
        return Some(Vec::new());
    }
    let mut records = Vec::with_capacity(parts.len());
    let mut min = u64::MAX;
    let mut max = 0u64;
    for (index, part) in parts.into_iter().enumerate() {
        let scale = POW10[(max_fraction - part.fraction_len) as usize];
        let scaled = part.magnitude.checked_mul(scale)?;
        if scaled > i64::MAX as u64 {
            return None;
        }
        let signed = if part.negative {
            -(scaled as i64)
        } else {
            scaled as i64
        };
        let key = (signed as u64) ^ (1u64 << 63);
        let key = if descending { !key } else { key };
        min = min.min(key);
        max = max.max(key);
        records.push(Record { key, index });
    }
    radix_sort(&mut records, min, max);
    let mut start = 0;
    while start < records.len() {
        let key = records[start].key;
        let mut end = start + 1;
        while end < records.len() && records[end].key == key {
            end += 1;
        }
        if end - start > 1 && !tie_ordered(&records[start..end], tie) {
            records[start..end].sort_unstable_by(|a, b| {
                tie.get(a.index)
                    .cmp(&tie.get(b.index))
                    .then_with(|| a.index.cmp(&b.index))
            });
        }
        start = end;
    }
    Some(records.into_iter().map(|record| record.index).collect())
}

/// Returns the rows of `table` in the order of `column`, as indexes of the current rows.
/// The descending order is the exact reverse, so `NULL` comes first. Equal values keep
/// the order of `tie`, the place of each row in the read.
pub fn sorted_rows(
    table: &ResultTable,
    column: usize,
    descending: bool,
    tie: &[usize],
) -> Vec<usize> {
    if let Some(order) = sorted_numbers(table, column, descending, tie) {
        return order;
    }
    sorted_rows_general(table, column, descending, tie)
}

fn sorted_rows_general(
    table: &ResultTable,
    column: usize,
    descending: bool,
    tie: &[usize],
) -> Vec<usize> {
    // Each key is next to the index of its row, so the sort compares the keys without a
    // read of the table.
    let mut keys: Vec<(Key<'_>, usize)> = table
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| (key(row.get(column)), index))
        .collect();
    keys.sort_unstable_by(|(a, index_a), (b, index_b)| {
        let by_value = a.cmp(b);
        let by_value = if descending {
            by_value.reverse()
        } else {
            by_value
        };
        by_value
            .then_with(|| tie.get(*index_a).cmp(&tie.get(*index_b)))
            // The index makes the order total, so the unstable sort gives the order of a
            // stable sort.
            .then_with(|| index_a.cmp(index_b))
    });
    keys.into_iter().map(|(_, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compare::data::decimal_form;
    use crate::grid::{ResultTable, RowWriter};

    fn table_values<'a>(values: impl IntoIterator<Item = Value<'a>>) -> ResultTable {
        let rows = values
            .into_iter()
            .map(|value| {
                let mut writer = RowWriter::default();
                writer.push(value);
                writer.finish()
            })
            .collect();
        let mut table = ResultTable::new(vec!["v".to_owned()]);
        table.rows = rows;
        table
    }

    fn table_numbers<'a>(values: impl IntoIterator<Item = &'a str>) -> ResultTable {
        table_values(values.into_iter().map(Value::Number))
    }

    fn xorshift(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    /// Every text of up to 5 bytes from a small alphabet gives the same fast part as the
    /// decimal form of the general order.
    #[test]
    fn the_fast_reader_matches_the_decimal_form() {
        const ALPHABET: [char; 9] = ['0', '1', '9', '.', '-', '+', 'e', 'E', ' '];
        let mut texts = vec![String::new()];
        for _ in 0..5 {
            let mut longer = Vec::new();
            for text in &texts {
                for byte in ALPHABET {
                    longer.push(format!("{text}{byte}"));
                }
            }
            texts.extend(longer);
        }
        texts.extend(
            [
                "NaN",
                "Infinity",
                "1e",
                "1e999999",
                "1e19",
                "1e-19",
                "1e18",
                "1e-18",
                "-0",
                "-0.0",
                " 12.50 ",
                "12345678901234567890",
                "0.0000000000000000001",
                "9007199254740993",
                "9223372036854775807",
                "-9223372036854775807",
            ]
            .map(str::to_owned),
        );
        for text in &texts {
            let expected = decimal_form(text).and_then(|form| match scan_plain(&form) {
                PlainScan::Value {
                    magnitude,
                    fraction_len,
                    negative,
                } if fraction_len <= MAX_FRACTION && magnitude <= i64::MAX as u64 => {
                    Some(NumPart {
                        magnitude,
                        fraction_len,
                        negative,
                    })
                }
                _ => None,
            });
            assert_eq!(fast_part(text), expected, "{text:?}");
        }
    }

    fn sample_numbers() -> Vec<String> {
        let mut state = 0x1234_5678_9ABC_DEF0u64;
        let mut values = vec![
            "0".to_owned(),
            "-0".to_owned(),
            "-0.0".to_owned(),
            "0.5".to_owned(),
            ".5".to_owned(),
            "1e1".to_owned(),
            "10.00".to_owned(),
            "10.5".to_owned(),
            "10.50".to_owned(),
            "-2.5".to_owned(),
            "-2.50".to_owned(),
        ];
        for index in 0..500 {
            let first = xorshift(&mut state);
            let second = xorshift(&mut state);
            let whole = first % 1_000_000_000;
            let fraction = (second >> 32) % 100_000;
            let sign = if first & 1 == 0 { "-" } else { "" };
            let text = match index % 6 {
                0 => format!("{sign}{whole}.{fraction:05}"),
                1 => format!("{sign}{whole}.{fraction}"),
                2 => format!("{sign}{whole:09}.{fraction:05}"),
                3 => format!(" {sign}{whole}.{fraction:05} "),
                4 => format!("{sign}{whole}"),
                _ => format!("{sign}{whole}e-{}", fraction % 5),
            };
            values.push(text);
        }
        values
    }

    #[test]
    fn the_fast_order_matches_the_general_order() {
        let values = sample_numbers();
        let table = table_numbers(values.iter().map(String::as_str));
        let count = values.len();
        let mut random_tie: Vec<usize> = (0..count).collect();
        let mut shuffle = 0xCAFE_BABE_DEAD_BEEFu64;
        for index in (1..count).rev() {
            let other = (xorshift(&mut shuffle) % (index as u64 + 1)) as usize;
            random_tie.swap(index, other);
        }
        let ties = vec![
            (0..count).collect(),
            (0..count).rev().collect(),
            random_tie,
            Vec::new(),
            (0..count).map(|index| index % 7).collect(),
            (0..count / 2)
                .map(|index| (count - index) % count)
                .collect(),
        ];
        assert!(
            sorted_numbers(&table, 0, false, &ties[0]).is_some(),
            "the fast order reads the sample"
        );
        for descending in [false, true] {
            for tie in &ties {
                assert_eq!(
                    sorted_rows(&table, 0, descending, tie),
                    sorted_rows_general(&table, 0, descending, tie),
                    "descending {descending}, tie {tie:?}"
                );
            }
        }
    }

    #[test]
    fn an_empty_table_has_an_empty_order() {
        let table = table_numbers(std::iter::empty());
        assert_eq!(
            sorted_numbers(&table, 0, false, &[]),
            Some(Vec::new()),
            "the fast order accepts a table without rows"
        );
        for descending in [false, true] {
            assert_eq!(sorted_rows(&table, 0, descending, &[]), Vec::<usize>::new());
        }
    }

    #[test]
    fn the_general_order_puts_numbers_text_and_bytes_in_turn_and_null_last() {
        let table = table_values([
            Value::Number("10.5"),
            Value::Text("5"),
            Value::Number("-2.5"),
            Value::Null,
            Value::Number("NaN"),
            Value::Text("10"),
            Value::Number("1e999999"),
            Value::binary(b"ab"),
            Value::Text("ab"),
            Value::Number("2"),
            Value::Number("-0.5"),
            Value::Number("1.05e1"),
            Value::Null,
        ]);
        let tie: Vec<usize> = (0..table.rows.len()).collect();
        assert!(
            sorted_numbers(&table, 0, false, &tie).is_none(),
            "a text, bytes, or a NULL refuse the fast order"
        );
        // `-2.5`, `-0.5`, `2`, then the two `10.5` in the order of the read. Then the texts
        // by their bytes: `10`, `1e999999`, `5`, `NaN`, `ab`. Then the bytes, then the `NULL`.
        assert_eq!(
            sorted_rows(&table, 0, false, &tie),
            [2, 10, 9, 0, 11, 5, 6, 1, 4, 8, 7, 3, 12]
        );
        // Descending reverses the values. The equal values keep the order of the read.
        assert_eq!(
            sorted_rows(&table, 0, true, &tie),
            [3, 12, 7, 8, 4, 1, 6, 5, 0, 11, 9, 10, 2]
        );
        let count = table.rows.len();
        for descending in [false, true] {
            for tie in [
                (0..count).collect::<Vec<usize>>(),
                (0..count).rev().collect(),
                Vec::new(),
                vec![3, 1, 2],
            ] {
                assert_eq!(
                    sorted_rows(&table, 0, descending, &tie),
                    sorted_rows_general(&table, 0, descending, &tie),
                    "descending {descending}, tie {tie:?}"
                );
            }
        }
    }

    #[test]
    fn the_fast_order_keeps_the_whole_i64_range() {
        let table = table_numbers([
            "9223372036854775807",
            "-9223372036854775807",
            "9223372036854775806",
            "-9223372036854775806",
            "0",
            "1",
            "-1",
        ]);
        let count = table.rows.len();
        let tie: Vec<usize> = (0..count).rev().collect();
        assert!(sorted_numbers(&table, 0, false, &tie).is_some());
        for descending in [false, true] {
            assert_eq!(
                sorted_rows(&table, 0, descending, &tie),
                sorted_rows_general(&table, 0, descending, &tie)
            );
        }
    }

    #[test]
    fn a_number_outside_the_fast_form_uses_the_general_order() {
        let table = table_numbers([
            "1e19",
            "2",
            "-9223372036854775808",
            "100000000000000000000000000000000000",
            "1",
        ]);
        let tie: Vec<usize> = (0..table.rows.len()).collect();
        assert!(sorted_numbers(&table, 0, false, &tie).is_none());
        for descending in [false, true] {
            assert_eq!(
                sorted_rows(&table, 0, descending, &tie),
                sorted_rows_general(&table, 0, descending, &tie)
            );
        }
    }
}
