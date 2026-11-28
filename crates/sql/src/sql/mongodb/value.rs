//! The values of the MongoDB shell text. A document keeps the order of its fields,
//! because MongoDB reads the command name from the first field and a sort from the
//! order of its fields.

/// A field list in the order of the text.
pub type Document = Vec<(String, Value)>;

/// One value of the shell text. The driver converts it to BSON. Values that need a
/// library to check, such as a date text or a decimal, stay as text here, and the
/// driver refuses a bad text before the command runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int32(i32),
    Int64(i64),
    Double(f64),
    /// The text of a `Decimal128`.
    Decimal(String),
    String(String),
    /// 24 hexadecimal digits, or `None` for a new id.
    ObjectId(Option<String>),
    Date(DateValue),
    Regex {
        pattern: String,
        flags: String,
    },
    Binary {
        subtype: u8,
        base64: String,
    },
    /// The text of a UUID, or `None` for a new random UUID.
    Uuid(Option<String>),
    Timestamp {
        time: u32,
        increment: u32,
    },
    MinKey,
    MaxKey,
    Array(Vec<Value>),
    Document(Document),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DateValue {
    /// The time of the run.
    Now,
    /// Milliseconds since 1970.
    Millis(i64),
    /// An ISO 8601 text, such as `2026-01-02` or `2026-01-02T03:04:05Z`.
    Text(String),
}

impl Value {
    pub fn as_document(&self) -> Option<&Document> {
        match self {
            Value::Document(document) => Some(document),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// Returns a whole number, also from a double without a fraction.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int32(number) => Some(i64::from(*number)),
            Value::Int64(number) => Some(*number),
            #[allow(clippy::cast_possible_truncation)]
            Value::Double(number) if number.fract() == 0.0 && number.abs() < 9.0e15 => {
                Some(*number as i64)
            }
            _ => None,
        }
    }
}

/// Returns the value of a field.
pub fn field<'a>(document: &'a Document, name: &str) -> Option<&'a Value> {
    document
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// Writes a JSON string literal. A control character takes the `\u` form, so the text
/// cannot send a terminal sequence.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    push_json_string(&mut out, text);
    out
}

pub fn push_json_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
