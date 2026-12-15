//! Parquet files. Numeric columns declared by the result use Arrow numeric types;
//! text and binary columns keep the database text and bytes.

use std::io::{self, Write};
use std::sync::Arc;

use arrow_array::builder::{
    BinaryBuilder, Decimal128Builder, Float64Builder, Int64Builder, StringBuilder,
};
use arrow_array::{ArrayRef, RecordBatch};
use arrow_schema::{DataType, Field, Schema};
use parquet::arrow::ArrowWriter;

use crate::grid::{Value, hex};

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
    Decimal { precision: u8, scale: i8 },
}

impl Kind {
    fn from_type(ty: &str) -> Option<Self> {
        let lower = ty.trim().to_ascii_lowercase();
        if lower.contains("bytea") || lower.contains("blob") || lower.contains("binary") {
            return Some(Self::Binary);
        }
        let base = lower.split(['(', ' ']).next().unwrap_or("");
        match base {
            "bigint" | "int8" => {
                if lower.contains("unsigned") {
                    None
                } else {
                    Some(Self::Int64)
                }
            }
            "integer" | "int" | "int4" | "smallint" | "int2" | "tinyint" | "mediumint"
            | "serial" | "bigserial" | "smallserial" | "int64" | "int32" | "int16" | "long" => {
                Some(Self::Int64)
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
        }
    }

    fn append(&mut self, cell: &Cell) -> Result<(), String> {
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
                let text = text.ok_or_else(|| "a binary value in an integer column".to_owned())?;
                let value = text
                    .parse::<i64>()
                    .map_err(|_| format!("{text} is not an integer"))?;
                builder.append_value(value);
                Ok(())
            }
            Self::Float64(builder) => {
                let text = text.ok_or_else(|| "a binary value in a float column".to_owned())?;
                let value = text
                    .parse::<f64>()
                    .map_err(|_| format!("{text} is not a number"))?;
                builder.append_value(value);
                Ok(())
            }
            Self::Decimal {
                builder,
                precision,
                scale,
            } => {
                let text = text.ok_or_else(|| "a binary value in a decimal column".to_owned())?;
                let value = decimal_value(text, *scale)
                    .ok_or_else(|| format!("{text} is not a decimal with scale {scale}"))?;
                if !fits_precision(value, *precision) {
                    return Err(format!("{text} exceeds decimal precision {precision}"));
                }
                builder.append_value(value);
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

    fn infer_kind(&self, col: usize) -> Kind {
        let mut binary = false;
        let mut numbers = false;
        let mut all_numbers = true;
        let mut all_int = true;
        let mut all_float = true;
        for row in &self.probe {
            match row.get(col) {
                None | Some(Cell::Null) => {}
                Some(Cell::Binary { text: None, .. }) => {
                    binary = true;
                    all_numbers = false;
                }
                Some(Cell::Binary { .. }) | Some(Cell::Text(_)) => all_numbers = false,
                Some(Cell::Number(text)) => {
                    numbers = true;
                    all_int &= text.parse::<i64>().is_ok();
                    all_float &= text.parse::<f64>().is_ok();
                }
            }
        }
        if binary {
            Kind::Binary
        } else if all_numbers && numbers && all_int {
            Kind::Int64
        } else if all_numbers && numbers && all_float {
            Kind::Float64
        } else {
            Kind::Text
        }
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
            if let Err(reason) = builder.append(cell) {
                let name = self.columns.get(index).map_or("", String::as_str);
                return Err(io::Error::other(format!("Column {name}: {reason}")));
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
