//! Parquet files. A column with a declared numeric, boolean, date, or timestamp type
//! uses the Arrow type; any other column keeps the database text, or the bytes of a
//! binary column. The writer never guesses a type from the first rows, so a column
//! without a declared type never fails on a later row. A value that its declared type
//! cannot hold, such as `infinity` in a PostgreSQL timestamp, fails the export with a
//! `CAST` hint.

use std::io::{self, Write};
use std::sync::Arc;

use arrow_array::builder::{
    BinaryBuilder, BooleanBuilder, Date32Builder, Decimal128Builder, Float64Builder, Int64Builder,
    StringBuilder, TimestampMicrosecondBuilder,
};
use arrow_array::{ArrayRef, RecordBatch};
use arrow_schema::{DataType, Field, Schema, TimeUnit};
use chrono::{NaiveDate, NaiveDateTime};
use parquet::arrow::ArrowWriter;

use crate::grid::{Value, hex};
use crate::text;

/// The time zone of a timestamp column with a time zone. Each value moves to UTC.
const UTC: &str = "UTC";

/// Rows and bytes that wait before a batch goes to the file.
const BATCH_ROWS: usize = 1024;
const BATCH_BYTES: usize = 4 * 1024 * 1024;

enum Cell {
    Null,
    Text(String),
    Number(String),
    Binary {
        bytes: Vec<u8>,
        text: Option<String>,
    },
}

impl Cell {
    fn bytes(&self) -> usize {
        match self {
            Self::Null => 0,
            Self::Text(text) | Self::Number(text) => text.len(),
            Self::Binary { bytes, .. } => bytes.len(),
        }
    }

    fn from_value(value: Value<'_>) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Text(text) => Self::Text(text.to_owned()),
            Value::Number(text) => Self::Number(text.to_owned()),
            Value::Binary(binary) => Self::Binary {
                bytes: binary.bytes().to_vec(),
                text: binary.text().map(str::to_owned),
            },
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Binary,
    Int64,
    Float64,
    Decimal {
        precision: u8,
        scale: i8,
    },
    Boolean,
    Date,
    /// A timestamp in microseconds. `utc` is true for a type with a time zone.
    Timestamp {
        utc: bool,
    },
}

/// The type inside the ClickHouse wrappers `Nullable(...)` and `LowCardinality(...)`.
fn unwrap_type(mut ty: &str) -> &str {
    loop {
        let lower = ty.to_ascii_lowercase();
        let inner = ["nullable(", "lowcardinality("]
            .iter()
            .find(|wrapper| lower.starts_with(*wrapper))
            .and_then(|wrapper| ty[wrapper.len()..].strip_suffix(')'));
        match inner {
            Some(inner) => ty = inner.trim(),
            None => return ty,
        }
    }
}

impl Kind {
    fn from_type(ty: &str) -> Option<Self> {
        let lower = unwrap_type(ty.trim()).to_ascii_lowercase();
        if lower.contains("bytea") || lower.contains("blob") || lower.contains("binary") {
            return Some(Self::Binary);
        }
        let base = lower.split(['(', ' ']).next().unwrap_or("");
        let unsigned = lower.contains("unsigned");
        let zone = lower.contains("with time zone");
        match base {
            "bigint" | "int8" if unsigned => Some(Self::Decimal {
                precision: 20,
                scale: 0,
            }),
            "uint64" => Some(Self::Decimal {
                precision: 20,
                scale: 0,
            }),
            "integer" | "int" | "int4" | "smallint" | "int2" | "tinyint" | "mediumint"
            | "serial" | "bigserial" | "smallserial" | "int64" | "int32" | "int16" | "long"
            | "bigint" | "int8" | "uint8" | "uint16" | "uint32" => Some(Self::Int64),
            "bool" | "boolean" => Some(Self::Boolean),
            "date" | "date32" => Some(Self::Date),
            "timestamptz" => Some(Self::Timestamp { utc: true }),
            "timestamp" => Some(Self::Timestamp { utc: zone }),
            "datetime" | "datetime64" | "datetime2" | "timestamp_ntz" => {
                Some(Self::Timestamp { utc: false })
            }
            "real" | "float" | "float4" | "float8" | "double" | "float64" | "float32" => {
                Some(Self::Float64)
            }
            "numeric" | "decimal" | "dec" => {
                let open = lower.find('(')?;
                let close = lower[open + 1..].find(')')?;
                let inner = &lower[open + 1..open + 1 + close];
                let mut parts = inner.split(',').map(|part| part.trim().parse::<i16>().ok());
                let precision = parts.next().flatten()?;
                let scale = parts.next().flatten().unwrap_or(0);
                if (1..=38).contains(&precision) && (0..=precision).contains(&scale) {
                    Some(Self::Decimal {
                        precision: precision as u8,
                        scale: scale as i8,
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn data_type(self) -> DataType {
        match self {
            Self::Text => DataType::Utf8,
            Self::Binary => DataType::Binary,
            Self::Int64 => DataType::Int64,
            Self::Float64 => DataType::Float64,
            Self::Decimal { precision, scale } => DataType::Decimal128(precision, scale),
            Self::Boolean => DataType::Boolean,
            Self::Date => DataType::Date32,
            Self::Timestamp { utc } => {
                DataType::Timestamp(TimeUnit::Microsecond, utc.then(|| UTC.into()))
            }
        }
    }
}

enum Builder {
    Text(StringBuilder),
    Binary(BinaryBuilder),
    Int64(Int64Builder),
    Float64(Float64Builder),
    Decimal {
        builder: Decimal128Builder,
        precision: u8,
        scale: i8,
    },
    Boolean(BooleanBuilder),
    Date(Date32Builder),
    Timestamp {
        builder: TimestampMicrosecondBuilder,
        utc: bool,
    },
}

fn boolean_value(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "t" | "true" | "1" => Some(true),
        "f" | "false" | "0" => Some(false),
        _ => None,
    }
}

/// The days of a `YYYY-MM-DD` date since 1970-01-01.
fn date_value(text: &str) -> Option<i32> {
    let date = NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()?;
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1)?;
    i32::try_from(date.signed_duration_since(epoch).num_days()).ok()
}

fn naive_timestamp(text: &str) -> Option<NaiveDateTime> {
    let text = text.trim().replacen('T', " ", 1);
    NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S%.f").ok()
}

/// The seconds of an offset such as `+00`, `-03:00`, `+0530`, or `+00:53:28`.
fn offset_seconds(offset: &str) -> Option<i64> {
    let (sign, rest) = match offset.as_bytes().first()? {
        b'+' => (1, &offset[1..]),
        b'-' => (-1, &offset[1..]),
        _ => return None,
    };
    let digits: String = rest.chars().filter(|ch| *ch != ':').collect();
    if !digits.bytes().all(|digit| digit.is_ascii_digit()) || ![2, 4, 6].contains(&digits.len()) {
        return None;
    }
    let part = |range: std::ops::Range<usize>| digits.get(range).map_or(Ok(0), str::parse::<i64>);
    let (hours, minutes, seconds) = (part(0..2).ok()?, part(2..4).ok()?, part(4..6).ok()?);
    (hours < 24 && minutes < 60 && seconds < 60)
        .then_some(sign * (hours * 3600 + minutes * 60 + seconds))
}

/// The microseconds since the epoch of a timestamp. With `utc`, the text needs an
/// offset or `Z`, and the value moves to UTC; without it, the text has no offset.
fn timestamp_value(text: &str, utc: bool) -> Option<i64> {
    let text = text.trim();
    if !utc {
        return Some(naive_timestamp(text)?.and_utc().timestamp_micros());
    }
    let (local, offset) = if let Some(local) = text.strip_suffix(['Z', 'z']) {
        (local, 0)
    } else {
        // The offset starts after the date, so the dashes of the date stay.
        let start = text.get(10..)?.rfind(['+', '-'])? + 10;
        (&text[..start], offset_seconds(&text[start..])?)
    };
    let micros = naive_timestamp(local)?.and_utc().timestamp_micros();
    micros.checked_sub(offset.checked_mul(1_000_000)?)
}

fn decimal_value(text: &str, scale: i8) -> Option<i128> {
    let text = text.trim();
    let (negative, text) = if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text)
    };
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(index) => (&text[..index], text[index + 1..].parse::<i32>().ok()?),
        None => (text, 0),
    };
    let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if integer.is_empty() && fraction.is_empty() {
        return None;
    }
    if !integer
        .bytes()
        .chain(fraction.bytes())
        .all(|digit| digit.is_ascii_digit())
    {
        return None;
    }
    let digits = if fraction.is_empty() {
        integer.to_owned()
    } else if integer.is_empty() {
        fraction.to_owned()
    } else {
        format!("{integer}{fraction}")
    };
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    let value: i128 = digits.parse::<i128>().ok()?;
    let shift = exponent - fraction.len() as i32 + i32::from(scale);
    let value = if shift >= 0 {
        value.checked_mul(10i128.checked_pow(shift as u32)?)?
    } else {
        let divisor = 10i128.checked_pow((-shift) as u32)?;
        if value % divisor != 0 {
            return None;
        }
        value / divisor
    };
    Some(if negative { -value } else { value })
}

fn fits_precision(value: i128, precision: u8) -> bool {
    10i128
        .checked_pow(u32::from(precision))
        .is_some_and(|limit| value.unsigned_abs() < limit as u128)
}

impl Builder {
    fn new(kind: Kind) -> Self {
        match kind {
            Kind::Text => Self::Text(StringBuilder::new()),
            Kind::Binary => Self::Binary(BinaryBuilder::new()),
            Kind::Int64 => Self::Int64(Int64Builder::new()),
            Kind::Float64 => Self::Float64(Float64Builder::new()),
            Kind::Decimal { precision, scale } => Self::Decimal {
                builder: Decimal128Builder::new(),
                precision,
                scale,
            },
            Kind::Boolean => Self::Boolean(BooleanBuilder::new()),
            Kind::Date => Self::Date(Date32Builder::new()),
            Kind::Timestamp { utc } => Self::Timestamp {
                builder: Self::timestamp_builder(utc),
                utc,
            },
        }
    }

    fn timestamp_builder(utc: bool) -> TimestampMicrosecondBuilder {
        TimestampMicrosecondBuilder::new().with_timezone_opt(utc.then_some(UTC))
    }

    /// Adds one cell. A value that the declared type cannot hold returns its text, or
    /// `None` for bytes.
    fn append(&mut self, cell: &Cell) -> Result<(), Option<String>> {
        let text = match cell {
            Cell::Text(text) | Cell::Number(text) => Some(text.as_str()),
            Cell::Binary { .. } => None,
            Cell::Null => {
                match self {
                    Self::Text(builder) => builder.append_null(),
                    Self::Binary(builder) => builder.append_null(),
                    Self::Int64(builder) => builder.append_null(),
                    Self::Float64(builder) => builder.append_null(),
                    Self::Decimal { builder, .. } => builder.append_null(),
                    Self::Boolean(builder) => builder.append_null(),
                    Self::Date(builder) => builder.append_null(),
                    Self::Timestamp { builder, .. } => builder.append_null(),
                }
                return Ok(());
            }
        };
        match self {
            Self::Text(builder) => match cell {
                Cell::Text(text) | Cell::Number(text) => {
                    builder.append_value(text);
                    Ok(())
                }
                Cell::Binary {
                    text: Some(text), ..
                } => {
                    builder.append_value(text);
                    Ok(())
                }
                Cell::Binary { bytes, text: None } => {
                    builder.append_value(hex(bytes));
                    Ok(())
                }
                Cell::Null => Ok(()),
            },
            Self::Binary(builder) => match cell {
                Cell::Text(text) | Cell::Number(text) => {
                    builder.append_value(text.as_bytes());
                    Ok(())
                }
                Cell::Binary { bytes, .. } => {
                    builder.append_value(bytes);
                    Ok(())
                }
                Cell::Null => Ok(()),
            },
            Self::Int64(builder) => {
                builder.append_value(parsed(text, |text| text.parse::<i64>().ok())?);
                Ok(())
            }
            Self::Float64(builder) => {
                builder.append_value(parsed(text, |text| text.parse::<f64>().ok())?);
                Ok(())
            }
            Self::Decimal {
                builder,
                precision,
                scale,
            } => {
                let value = parsed(text, |text| {
                    decimal_value(text, *scale).filter(|value| fits_precision(*value, *precision))
                })?;
                builder.append_value(value);
                Ok(())
            }
            Self::Boolean(builder) => {
                builder.append_value(parsed(text, boolean_value)?);
                Ok(())
            }
            Self::Date(builder) => {
                builder.append_value(parsed(text, date_value)?);
                Ok(())
            }
            Self::Timestamp { builder, utc } => {
                let utc = *utc;
                builder.append_value(parsed(text, |text| timestamp_value(text, utc))?);
                Ok(())
            }
        }
    }

    fn finish(&mut self) -> Result<ArrayRef, String> {
        match self {
            Self::Text(builder) => Ok(Arc::new(builder.finish())),
            Self::Binary(builder) => Ok(Arc::new(builder.finish())),
            Self::Int64(builder) => Ok(Arc::new(builder.finish())),
            Self::Float64(builder) => Ok(Arc::new(builder.finish())),
            Self::Boolean(builder) => Ok(Arc::new(builder.finish())),
            Self::Date(builder) => Ok(Arc::new(builder.finish())),
            Self::Timestamp { builder, .. } => Ok(Arc::new(builder.finish())),
            Self::Decimal {
                builder,
                precision,
                scale,
            } => {
                let array = builder
                    .finish()
                    .with_precision_and_scale(*precision, *scale)
                    .map_err(|error| error.to_string())?;
                Ok(Arc::new(array))
            }
        }
    }
}

/// Parses the text of a cell, or returns the text that does not parse.
fn parsed<T>(
    text: Option<&str>,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, Option<String>> {
    let text = text.ok_or(None)?;
    parse(text).ok_or_else(|| Some(text.to_owned()))
}

fn schema(columns: &[String], kinds: &[Kind]) -> Arc<Schema> {
    let fields = columns
        .iter()
        .zip(kinds)
        .map(|(name, kind)| Field::new(name, kind.data_type(), true))
        .collect::<Vec<_>>();
    Arc::new(Schema::new(fields))
}

pub(crate) struct ParquetSink<W: Write + Send> {
    writer: Option<W>,
    columns: Vec<String>,
    /// The declared type of each column, for the message of a value that it refuses.
    types: Vec<String>,
    type_kinds: Vec<Option<Kind>>,
    probe: Vec<Vec<Cell>>,
    probe_bytes: usize,
    kinds: Vec<Kind>,
    builders: Vec<Builder>,
    batch_rows: usize,
    batch_bytes: usize,
    arrow: Option<ArrowWriter<W>>,
}

impl<W: Write + Send> ParquetSink<W> {
    pub(crate) fn new(writer: W, columns: &[String], types: &[Option<String>]) -> Self {
        let type_kinds = columns
            .iter()
            .enumerate()
            .map(|(index, _)| {
                types
                    .get(index)
                    .and_then(|ty| ty.as_deref())
                    .and_then(Kind::from_type)
            })
            .collect();
        Self {
            writer: Some(writer),
            columns: columns.to_vec(),
            types: (0..columns.len())
                .map(|index| types.get(index).cloned().flatten().unwrap_or_default())
                .collect(),
            type_kinds,
            probe: Vec::new(),
            probe_bytes: 0,
            kinds: Vec::new(),
            builders: Vec::new(),
            batch_rows: 0,
            batch_bytes: 0,
            arrow: None,
        }
    }

    pub(crate) fn push<'a>(&mut self, row: impl Iterator<Item = Value<'a>>) -> io::Result<()> {
        let cells = row.map(Cell::from_value).collect::<Vec<_>>();
        let bytes = cells.iter().map(Cell::bytes).sum();
        if self.arrow.is_none() {
            self.probe.push(cells);
            self.probe_bytes += bytes;
            if self.probe.len() >= BATCH_ROWS || self.probe_bytes >= BATCH_BYTES {
                self.start()?;
            }
            Ok(())
        } else {
            self.append_row(&cells, bytes)?;
            if self.batch_rows >= BATCH_ROWS || self.batch_bytes >= BATCH_BYTES {
                self.flush_batch()?;
            }
            Ok(())
        }
    }

    /// The kind of a column without a known declared type: bytes when the first rows
    /// hold bytes without text, and text otherwise. A number stays text, so a later
    /// row that is not a number, or a larger number, still fits.
    fn infer_kind(&self, col: usize) -> Kind {
        let binary = self
            .probe
            .iter()
            .any(|row| matches!(row.get(col), Some(Cell::Binary { text: None, .. })));
        if binary { Kind::Binary } else { Kind::Text }
    }

    fn start(&mut self) -> io::Result<()> {
        self.kinds = (0..self.columns.len())
            .map(|col| {
                self.type_kinds
                    .get(col)
                    .and_then(|kind| *kind)
                    .unwrap_or_else(|| self.infer_kind(col))
            })
            .collect();
        let schema = schema(&self.columns, &self.kinds);
        self.builders = self.kinds.iter().copied().map(Builder::new).collect();
        let writer = self
            .writer
            .take()
            .ok_or_else(|| io::Error::other("the Parquet writer is closed"))?;
        self.arrow = Some(
            ArrowWriter::try_new(writer, schema, None)
                .map_err(|error| io::Error::other(error.to_string()))?,
        );
        let probe = std::mem::take(&mut self.probe);
        self.probe_bytes = 0;
        for cells in probe {
            let bytes = cells.iter().map(Cell::bytes).sum();
            self.append_row(&cells, bytes)?;
        }
        self.flush_batch()
    }

    fn append_row(&mut self, cells: &[Cell], bytes: usize) -> io::Result<()> {
        for (index, builder) in self.builders.iter_mut().enumerate() {
            let cell = cells.get(index).unwrap_or(&Cell::Null);
            if let Err(value) = builder.append(cell) {
                let name = self.columns.get(index).map_or("", String::as_str);
                let ty = self.types.get(index).map_or("", String::as_str);
                return Err(io::Error::other(text::parquet_value_refused(
                    name,
                    value.as_deref(),
                    ty,
                )));
            }
        }
        self.batch_rows += 1;
        self.batch_bytes += bytes;
        Ok(())
    }

    fn flush_batch(&mut self) -> io::Result<()> {
        if self.batch_rows == 0 || self.arrow.is_none() {
            return Ok(());
        }
        let mut arrays = Vec::with_capacity(self.builders.len());
        for (index, builder) in self.builders.iter_mut().enumerate() {
            let array = builder.finish().map_err(|reason| {
                let name = self.columns.get(index).map_or("", String::as_str);
                io::Error::other(format!("Column {name}: {reason}"))
            })?;
            arrays.push(array);
        }
        let schema = schema(&self.columns, &self.kinds);
        let batch = RecordBatch::try_new(schema, arrays)
            .map_err(|error| io::Error::other(error.to_string()))?;
        if let Some(arrow) = &mut self.arrow {
            arrow
                .write(&batch)
                .map_err(|error| io::Error::other(error.to_string()))?;
        }
        self.batch_rows = 0;
        self.batch_bytes = 0;
        Ok(())
    }

    pub(crate) fn finish(mut self) -> io::Result<W> {
        if self.arrow.is_none() {
            self.start()?;
        }
        self.flush_batch()?;
        let arrow = self
            .arrow
            .take()
            .ok_or_else(|| io::Error::other("the Parquet writer is closed"))?;
        arrow
            .into_inner()
            .map_err(|error| io::Error::other(error.to_string()))
    }
}
