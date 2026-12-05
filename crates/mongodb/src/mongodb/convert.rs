//! Converts the values of the shell text to BSON, and BSON to the cells of the grid.
//! The writer keeps the order of the fields, because the JSON of SQLN sorts the keys.

use std::str::FromStr;

use base64::Engine as _;
use mongodb::bson::raw::CString;
use mongodb::bson::spec::BinarySubtype;
use mongodb::bson::{self, Binary, Bson, DateTime, Decimal128, Document, Regex, Timestamp};

use crate::grid::{RowWriter, Value as Cell};
use crate::sql::mongodb::{DateValue, Value, push_json_string};

/// The largest whole number that a double holds without a doubt, 2^53 - 1.
const MAX_PLAIN_INT64: u64 = (1 << 53) - 1;

/// Converts a document of the shell text. A bad text, such as a date that is not ISO
/// 8601, returns the reason.
pub fn document(fields: &[(String, Value)]) -> Result<Document, String> {
    let mut document = Document::new();
    for (key, value) in fields {
        document.insert(key.clone(), bson_value(value)?);
    }
    Ok(document)
}

fn bson_value(value: &Value) -> Result<Bson, String> {
    Ok(match value {
        Value::Null => Bson::Null,
        Value::Bool(flag) => Bson::Boolean(*flag),
        Value::Int32(number) => Bson::Int32(*number),
        Value::Int64(number) => Bson::Int64(*number),
        Value::Double(number) => Bson::Double(*number),
        Value::Decimal(text) => Bson::Decimal128(
            Decimal128::from_str(text.trim())
                .map_err(|_| format!("{text} is not a valid decimal."))?,
        ),
        Value::String(text) => Bson::String(text.clone()),
        Value::ObjectId(None) => Bson::ObjectId(bson::oid::ObjectId::new()),
        Value::ObjectId(Some(hex)) => Bson::ObjectId(
            bson::oid::ObjectId::parse_str(hex)
                .map_err(|_| "An ObjectId needs 24 hexadecimal digits.".to_owned())?,
        ),
        Value::Date(date) => Bson::DateTime(date_time(date)?),
        Value::Regex { pattern, flags } => {
            let mut options: Vec<char> = flags.chars().collect();
            options.sort_unstable();
            // A BSON text cannot hold a zero byte.
            let text = |value: String| {
                CString::try_from(value)
                    .map_err(|_| "A regular expression cannot hold a zero character.".to_owned())
            };
            Bson::RegularExpression(Regex {
                pattern: text(pattern.clone())?,
                options: text(options.into_iter().collect())?,
            })
        }
        Value::Binary { subtype, base64 } => Bson::Binary(Binary {
            subtype: BinarySubtype::from(*subtype),
            bytes: base64::engine::general_purpose::STANDARD
                .decode(base64.trim())
                .map_err(|_| "The binary value is not valid base64.".to_owned())?,
        }),
        Value::Uuid(text) => {
            let uuid = match text {
                None => bson::Uuid::new(),
                Some(text) => bson::Uuid::parse_str(text)
                    .map_err(|_| format!("{text} is not a valid UUID."))?,
            };
            Bson::Binary(Binary::from_uuid(uuid))
        }
        Value::Timestamp { time, increment } => Bson::Timestamp(Timestamp {
            time: *time,
            increment: *increment,
        }),
        Value::MinKey => Bson::MinKey,
        Value::MaxKey => Bson::MaxKey,
        Value::Array(items) => Bson::Array(items.iter().map(bson_value).collect::<Result<_, _>>()?),
        Value::Document(fields) => Bson::Document(document(fields)?),
    })
}

fn date_time(date: &DateValue) -> Result<DateTime, String> {
    match date {
        DateValue::Now => Ok(DateTime::now()),
        DateValue::Millis(millis) => Ok(DateTime::from_millis(*millis)),
        DateValue::Text(text) => {
            let text = text.trim();
            // `mongosh` reads a date without a time as the start of the day in UTC.
            let full = if text.len() == 10 {
                format!("{text}T00:00:00Z")
            } else {
                text.to_owned()
            };
            DateTime::parse_rfc3339_str(&full).map_err(|_| {
                format!("{text} is not an ISO 8601 date, such as 2026-01-02T03:04:05Z.")
            })
        }
    }
}

/// Writes a document as relaxed Extended JSON on one line.
pub fn json(document: &Document) -> String {
    let mut out = String::new();
    write_document(&mut out, document);
    out
}

fn write_document(out: &mut String, document: &Document) {
    out.push('{');
    for (index, (key, value)) in document.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        push_json_string(out, key);
        out.push_str(": ");
        write_value(out, value);
    }
    out.push('}');
}

fn write_wrapper(out: &mut String, key: &str, write: impl FnOnce(&mut String)) {
    out.push_str("{\"");
    out.push_str(key);
    out.push_str("\": ");
    write(out);
    out.push('}');
}

fn write_double(out: &mut String, number: f64) {
    if number.is_finite() {
        // A double keeps a fraction, so it reads back as a double.
        let text = format!("{number:?}");
        out.push_str(&text);
    } else {
        let text = if number.is_nan() {
            "NaN"
        } else if number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        };
        write_wrapper(out, "$numberDouble", |out| push_json_string(out, text));
    }
}

/// Writes the relaxed form of Extended JSON 2.0.
fn write_value(out: &mut String, value: &Bson) {
    match value {
        Bson::Double(number) => write_double(out, *number),
        Bson::String(text) | Bson::Symbol(text) => push_json_string(out, text),
        Bson::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_value(out, item);
            }
            out.push(']');
        }
        Bson::Document(document) => write_document(out, document),
        Bson::Boolean(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Bson::Null => out.push_str("null"),
        Bson::RegularExpression(regex) => write_wrapper(out, "$regularExpression", |out| {
            out.push_str("{\"pattern\": ");
            push_json_string(out, regex.pattern.as_str());
            out.push_str(", \"options\": ");
            push_json_string(out, regex.options.as_str());
            out.push('}');
        }),
        Bson::JavaScriptCode(code) => {
            write_wrapper(out, "$code", |out| push_json_string(out, code));
        }
        Bson::JavaScriptCodeWithScope(code) => {
            out.push_str("{\"$code\": ");
            push_json_string(out, &code.code);
            out.push_str(", \"$scope\": ");
            write_document(out, &code.scope);
            out.push('}');
        }
        Bson::Int32(number) => out.push_str(&number.to_string()),
        // A plain number beyond 2^53 reads back as a double, which loses digits.
        Bson::Int64(number) if number.unsigned_abs() > MAX_PLAIN_INT64 => {
            write_wrapper(out, "$numberLong", |out| {
                push_json_string(out, &number.to_string());
            });
        }
        Bson::Int64(number) => out.push_str(&number.to_string()),
        Bson::Timestamp(stamp) => write_wrapper(out, "$timestamp", |out| {
            out.push_str(&format!(
                "{{\"t\": {}, \"i\": {}}}",
                stamp.time, stamp.increment
            ));
        }),
        Bson::Binary(binary) => write_wrapper(out, "$binary", |out| {
            out.push_str("{\"base64\": ");
            push_json_string(
                out,
                &base64::engine::general_purpose::STANDARD.encode(&binary.bytes),
            );
            out.push_str(&format!(
                ", \"subType\": \"{:02x}\"}}",
                u8::from(binary.subtype)
            ));
        }),
        Bson::ObjectId(id) => write_wrapper(out, "$oid", |out| push_json_string(out, &id.to_hex())),
        Bson::DateTime(date) => {
            let millis = date.timestamp_millis();
            // The relaxed form writes an ISO text only for the years 1970 to 9999.
            match date.try_to_rfc3339_string() {
                Ok(text) if (0..253_402_300_800_000).contains(&millis) => {
                    write_wrapper(out, "$date", |out| push_json_string(out, &text));
                }
                _ => write_wrapper(out, "$date", |out| {
                    write_wrapper(out, "$numberLong", |out| {
                        push_json_string(out, &millis.to_string());
                    });
                }),
            }
        }
        Bson::Decimal128(decimal) => {
            write_wrapper(out, "$numberDecimal", |out| {
                push_json_string(out, &decimal.to_string())
            });
        }
        Bson::Undefined => out.push_str("{\"$undefined\": true}"),
        Bson::MaxKey => out.push_str("{\"$maxKey\": 1}"),
        Bson::MinKey => out.push_str("{\"$minKey\": 1}"),
        Bson::DbPointer(_) => out.push_str("{\"$dbPointer\": {}}"),
    }
}

/// Writes one value in a cell of the `value` column: a text, a number, or JSON.
pub fn push_cell(row: &mut RowWriter, value: &Bson) {
    match value {
        Bson::Null | Bson::Undefined => row.push(Cell::Null),
        Bson::String(text) => row.push(Cell::Text(text)),
        Bson::Int32(number) => row.push(Cell::Number(&number.to_string())),
        Bson::Int64(number) => row.push(Cell::Number(&number.to_string())),
        Bson::Double(number) if number.is_finite() => {
            row.push(Cell::Number(&number.to_string()));
        }
        Bson::Boolean(flag) => row.push(Cell::Text(if *flag { "true" } else { "false" })),
        other => {
            let mut out = String::new();
            write_value(&mut out, other);
            row.push(Cell::Text(&out));
        }
    }
}
