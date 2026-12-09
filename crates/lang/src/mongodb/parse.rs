//! Reads one statement of the MongoDB shell subset of SQLN. The reader accepts the
//! value forms of `mongosh` and the wrappers of Extended JSON.

use std::collections::HashSet;

use super::value::{DateValue, Document, Value, field};

/// The deepest nesting of arrays and documents. A deeper text cannot fill the stack.
const MAX_DEPTH: usize = 100;

/// An error of the text. `offset` is the byte position in the statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub offset: usize,
}

/// One method call of a chain, such as `sort({a: 1})`.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub name: String,
    pub args: Vec<Value>,
    /// The byte position of the name.
    pub offset: usize,
}

/// What a statement acts on.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// `show dbs` or `show databases`.
    ShowDatabases,
    /// `show collections` or `show tables`.
    ShowCollections,
    /// `use <name>`. The session refuses it, because the console has a selector.
    Use(String),
    /// A method of `db`, such as `db.runCommand({...})`.
    Database(Call),
    /// A method chain of a collection, such as `db.users.find().sort({a: 1})`.
    Collection { name: String, calls: Vec<Call> },
}

/// One statement. `database` is the name of `db.getSiblingDB("name")`.
#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    pub database: Option<String>,
    pub action: Action,
}

/// Reads one statement. A `;` at the end is permitted.
pub fn parse(text: &str) -> Result<Shell, ParseError> {
    let mut reader = Reader::new(text);
    let shell = reader.statement()?;
    reader.skip_blank()?;
    if reader.peek() == Some(b';') {
        reader.pos += 1;
        reader.skip_blank()?;
    }
    if reader.pos < text.len() {
        return Err(reader.error("Write one command in each statement."));
    }
    Ok(shell)
}

/// Reads one value, such as the text of a filter field. Blank text is an empty document.
pub fn parse_value(text: &str) -> Result<Value, ParseError> {
    let mut reader = Reader::new(text);
    reader.skip_blank()?;
    if reader.pos == text.len() {
        return Ok(Value::Document(Vec::new()));
    }
    let value = reader.value(0)?;
    reader.skip_blank()?;
    if reader.pos < text.len() {
        return Err(reader.error("Write one value."));
    }
    Ok(value)
}

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

/// A name takes letters only, so a typographic quote is an error, not a part of a name.
fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_alphanumeric()
}

impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn error(&self, message: &str) -> ParseError {
        self.error_at(message, self.pos)
    }

    fn error_at(&self, message: &str, offset: usize) -> ParseError {
        ParseError {
            message: message.to_owned(),
            offset,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// Skips spaces, line ends, and comments.
    fn skip_blank(&mut self) -> Result<(), ParseError> {
        loop {
            while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
                self.pos += 1;
            }
            let rest = &self.bytes[self.pos..];
            if rest.starts_with(b"//") {
                self.pos = self.bytes[self.pos..]
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map_or(self.bytes.len(), |at| self.pos + at);
            } else if rest.starts_with(b"/*") {
                let start = self.pos;
                match self.text[self.pos + 2..].find("*/") {
                    Some(at) => self.pos += 2 + at + 2,
                    None => return Err(self.error_at("Close the comment with */.", start)),
                }
            } else {
                return Ok(());
            }
        }
    }

    fn expect(&mut self, byte: u8, message: &str) -> Result<(), ParseError> {
        self.skip_blank()?;
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(message))
        }
    }

    /// Reads a name, such as `db`, `find`, or `$gt`.
    fn name(&mut self) -> Option<&'a str> {
        if !self.at_name() {
            return None;
        }
        let rest = &self.text[self.pos..];
        let end = rest.find(|c| !is_name_char(c)).unwrap_or(rest.len());
        self.pos += end;
        Some(&rest[..end])
    }

    fn at_name(&self) -> bool {
        self.text[self.pos..].starts_with(is_name_start)
    }

    fn statement(&mut self) -> Result<Shell, ParseError> {
        self.skip_blank()?;
        let start = self.pos;
        let Some(first) = self.name() else {
            return Err(self.error("Start the command with db, show, or use."));
        };
        match first {
            "show" => {
                self.skip_blank()?;
                let at = self.pos;
                let action = match self.name() {
                    Some("dbs" | "databases") => Action::ShowDatabases,
                    Some("collections" | "tables") => Action::ShowCollections,
                    _ => {
                        return Err(self.error_at(
                            "Use show dbs, show databases, show collections, or show tables.",
                            at,
                        ));
                    }
                };
                Ok(Shell {
                    database: None,
                    action,
                })
            }
            "use" => {
                self.skip_blank()?;
                let name = self.name().unwrap_or_default().to_owned();
                Ok(Shell {
                    database: None,
                    action: Action::Use(name),
                })
            }
            "db" => self.database_chain(),
            _ => Err(self.error_at("Start the command with db, show, or use.", start)),
        }
    }

    /// Reads the part after `db`.
    fn database_chain(&mut self) -> Result<Shell, ParseError> {
        let mut database = None;
        let mut collection: Option<String> = None;
        let mut path: Vec<&str> = Vec::new();
        loop {
            self.skip_blank()?;
            match self.peek() {
                Some(b'[') if collection.is_none() && path.is_empty() => {
                    self.pos += 1;
                    self.skip_blank()?;
                    let name = self.string_literal()?;
                    self.expect(b']', "Close the collection name with ].")?;
                    collection = Some(name);
                }
                Some(b'.') => {
                    self.pos += 1;
                    self.skip_blank()?;
                    let at = self.pos;
                    let Some(name) = self.name() else {
                        return Err(self.error("Write a name after the dot."));
                    };
                    self.skip_blank()?;
                    if self.peek() != Some(b'(') {
                        if collection.is_some() {
                            return Err(self.error_at("Call a method of the collection.", at));
                        }
                        path.push(name);
                        continue;
                    }
                    let args = self.arguments()?;
                    let call = Call {
                        name: name.to_owned(),
                        args,
                        offset: at,
                    };
                    if collection.is_none() && !path.is_empty() {
                        collection = Some(path.join("."));
                        path.clear();
                    }
                    match collection.take() {
                        Some(name) => {
                            let calls = self.chain(call)?;
                            return Ok(Shell {
                                database,
                                action: Action::Collection { name, calls },
                            });
                        }
                        None => match call.name.as_str() {
                            "getSiblingDB" if database.is_none() => {
                                database = Some(one_text(&call, "getSiblingDB")?);
                            }
                            "getCollection" => {
                                collection = Some(one_text(&call, "getCollection")?);
                            }
                            _ => {
                                self.skip_blank()?;
                                if self.peek() == Some(b'.') {
                                    return Err(
                                        self.error("This method of db does not take a method.")
                                    );
                                }
                                return Ok(Shell {
                                    database,
                                    action: Action::Database(call),
                                });
                            }
                        },
                    }
                }
                _ => {
                    return Err(self.error("Write a method call, such as db.users.find()."));
                }
            }
        }
    }

    /// Reads the calls after the first method of a collection.
    fn chain(&mut self, first: Call) -> Result<Vec<Call>, ParseError> {
        let mut calls = vec![first];
        loop {
            let before = self.pos;
            self.skip_blank()?;
            if self.peek() != Some(b'.') {
                self.pos = before;
                return Ok(calls);
            }
            self.pos += 1;
            self.skip_blank()?;
            let at = self.pos;
            let Some(name) = self.name() else {
                return Err(self.error("Write a method name after the dot."));
            };
            self.skip_blank()?;
            if self.peek() != Some(b'(') {
                return Err(self.error_at("Call the method with parentheses.", at));
            }
            let args = self.arguments()?;
            calls.push(Call {
                name: name.to_owned(),
                args,
                offset: at,
            });
        }
    }

    /// Reads `(value, value, ...)`.
    fn arguments(&mut self) -> Result<Vec<Value>, ParseError> {
        self.expect(b'(', "Open the arguments with (.")?;
        let mut args = Vec::new();
        loop {
            self.skip_blank()?;
            if self.peek() == Some(b')') {
                self.pos += 1;
                return Ok(args);
            }
            args.push(self.value(0)?);
            self.skip_blank()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b')') => {}
                _ => return Err(self.error("Write a comma or ) after the argument.")),
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, ParseError> {
        if depth > MAX_DEPTH {
            return Err(self.error("The value has too many levels."));
        }
        self.skip_blank()?;
        let start = self.pos;
        match self.peek() {
            None => Err(self.error("Write a value.")),
            Some(b'{') => {
                let document = self.document(depth)?;
                extended(document).map_err(|message| self.error_at(&message, start))
            }
            Some(b'[') => self.array(depth),
            Some(b'"' | b'\'') => Ok(Value::String(self.string_literal()?)),
            Some(b'/') => self.regex(),
            Some(b'-' | b'+' | b'.' | b'0'..=b'9') => self.number(),
            Some(_) if self.at_name() => self.word_value(depth),
            Some(_) => Err(self.error("Write a value.")),
        }
    }

    fn document(&mut self, depth: usize) -> Result<Document, ParseError> {
        self.pos += 1;
        let mut document = Vec::new();
        let mut names = HashSet::new();
        loop {
            self.skip_blank()?;
            match self.peek() {
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(document);
                }
                None => return Err(self.error("Close the document with }.")),
                _ => {}
            }
            let start = self.pos;
            let key = self.key()?;
            // The driver keeps the last value of a repeated field, and the read rule
            // reads the first one.
            if !names.insert(key.clone()) {
                return Err(self.error_at("Write each field name once.", start));
            }
            self.expect(b':', "Write : after the field name.")?;
            let value = self.value(depth + 1)?;
            document.push((key, value));
            self.skip_blank()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {}
                _ => return Err(self.error("Write a comma or } after the field.")),
            }
        }
    }

    fn key(&mut self) -> Result<String, ParseError> {
        match self.peek() {
            Some(b'"' | b'\'') => self.string_literal(),
            Some(byte) if byte.is_ascii_digit() => {
                let start = self.pos;
                while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    self.pos += 1;
                }
                Ok(self.text[start..self.pos].to_owned())
            }
            _ => match self.name() {
                Some(name) => Ok(name.to_owned()),
                None => Err(self.error("Write a field name.")),
            },
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, ParseError> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_blank()?;
            match self.peek() {
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                None => return Err(self.error("Close the array with ].")),
                _ => {}
            }
            items.push(self.value(depth + 1)?);
            self.skip_blank()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {}
                _ => return Err(self.error("Write a comma or ] after the item.")),
            }
        }
    }

    /// Reads a string in single or double quotes, with the escapes of JavaScript.
    fn string_literal(&mut self) -> Result<String, ParseError> {
        let start = self.pos;
        let Some(quote @ (b'"' | b'\'')) = self.peek() else {
            return Err(self.error("Write a text in quotes."));
        };
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(byte) = self.peek() else {
                return Err(self.error_at("Close the text with its quote.", start));
            };
            match byte {
                b'\n' => return Err(self.error_at("Close the text with its quote.", start)),
                b'\\' => {
                    self.pos += 1;
                    self.escape(&mut out)?;
                }
                _ if byte == quote => {
                    self.pos += 1;
                    return Ok(out);
                }
                _ => {
                    let rest = &self.text[self.pos..];
                    let end = rest.find(['\\', '\n', quote as char]).unwrap_or(rest.len());
                    out.push_str(&rest[..end]);
                    self.pos += end;
                }
            }
        }
    }

    fn escape(&mut self, out: &mut String) -> Result<(), ParseError> {
        let at = self.pos - 1;
        let Some(c) = self.text[self.pos..].chars().next() else {
            return Err(self.error_at("Write a character after the backslash.", at));
        };
        self.pos += c.len_utf8();
        match c {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'v' => out.push('\u{b}'),
            '0' => out.push('\0'),
            '\n' => {}
            'x' => {
                let code = self.hex(2, at)?;
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            'u' => {
                let first = self.hex(4, at)?;
                let code = if (0xd800..0xdc00).contains(&first)
                    && self.text[self.pos..].starts_with("\\u")
                {
                    let next = self.pos;
                    self.pos += 2;
                    let second = self.hex(4, at)?;
                    if (0xdc00..0xe000).contains(&second) {
                        0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00)
                    } else {
                        self.pos = next;
                        first
                    }
                } else {
                    first
                };
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            other => out.push(other),
        }
        Ok(())
    }

    fn hex(&mut self, count: usize, at: usize) -> Result<u32, ParseError> {
        let digits = self
            .text
            .get(self.pos..self.pos + count)
            .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(|| self.error_at("Write hexadecimal digits after the escape.", at))?;
        self.pos += count;
        u32::from_str_radix(digits, 16).map_err(|_| self.error_at("Write a valid escape.", at))
    }

    /// Reads `/pattern/flags`.
    fn regex(&mut self) -> Result<Value, ParseError> {
        let start = self.pos;
        self.pos += 1;
        let mut class = false;
        loop {
            match self.peek() {
                None | Some(b'\n') => {
                    return Err(self.error_at("Close the regular expression with /.", start));
                }
                Some(b'\\') => self.pos += 2,
                Some(b'[') => {
                    class = true;
                    self.pos += 1;
                }
                Some(b']') => {
                    class = false;
                    self.pos += 1;
                }
                Some(b'/') if !class => break,
                Some(_) => self.pos += 1,
            }
        }
        let pattern = self.text[start + 1..self.pos.min(self.text.len())].to_owned();
        self.pos += 1;
        let flags_start = self.pos;
        while self.peek().is_some_and(|byte| byte.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        let flags = self.text[flags_start..self.pos].to_owned();
        if let Some(bad) = flags.chars().find(|c| !"imsxlu".contains(*c)) {
            return Err(self.error_at(&format!("The flag {bad} is not valid."), flags_start));
        }
        Ok(Value::Regex { pattern, flags })
    }

    /// Reads a number of JavaScript. A whole number in the 32-bit range is an `Int32`,
    /// and other numbers are doubles, as in `mongosh`.
    fn number(&mut self) -> Result<Value, ParseError> {
        let start = self.pos;
        let negative = match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                true
            }
            Some(b'+') => {
                self.pos += 1;
                false
            }
            _ => false,
        };
        self.skip_blank()?;
        if let Some(word) = self.name() {
            return match word {
                "Infinity" if negative => Ok(Value::Double(f64::NEG_INFINITY)),
                "Infinity" => Ok(Value::Double(f64::INFINITY)),
                "NaN" => Ok(Value::Double(f64::NAN)),
                _ => Err(self.error_at("Write a number.", start)),
            };
        }
        let digits_start = self.pos;
        if self.text[self.pos..].starts_with("0x") || self.text[self.pos..].starts_with("0X") {
            self.pos += 2;
            let hex_start = self.pos;
            while self.peek().is_some_and(|byte| byte.is_ascii_hexdigit()) {
                self.pos += 1;
            }
            let number = i64::from_str_radix(&self.text[hex_start..self.pos], 16)
                .map_err(|_| self.error_at("Write a number.", start))?;
            return Ok(whole(if negative { -number } else { number }));
        }
        let mut fraction = false;
        while let Some(byte) = self.peek() {
            match byte {
                b'0'..=b'9' => self.pos += 1,
                b'.' | b'e' | b'E' => {
                    fraction = true;
                    self.pos += 1;
                }
                b'+' | b'-' if matches!(self.bytes[self.pos - 1], b'e' | b'E') => self.pos += 1,
                _ => break,
            }
        }
        let digits = &self.text[digits_start..self.pos];
        if self.at_name() {
            return Err(self.error_at("Write a number.", start));
        }
        let number: f64 = digits
            .parse()
            .map_err(|_| self.error_at("Write a number.", start))?;
        let number = if negative { -number } else { number };
        if !fraction
            && let Ok(whole_number) =
                format!("{}{digits}", if negative { "-" } else { "" }).parse::<i64>()
        {
            return Ok(whole(whole_number));
        }
        Ok(Value::Double(number))
    }

    /// Reads a word value: a constant or a helper call such as `ObjectId("…")`.
    fn word_value(&mut self, depth: usize) -> Result<Value, ParseError> {
        let start = self.pos;
        let mut word = self.name().unwrap_or_default();
        if word == "new" {
            self.skip_blank()?;
            word = self.name().unwrap_or_default();
        }
        match word {
            "true" => return Ok(Value::Bool(true)),
            "false" => return Ok(Value::Bool(false)),
            "null" | "undefined" => return Ok(Value::Null),
            "Infinity" => return Ok(Value::Double(f64::INFINITY)),
            "NaN" => return Ok(Value::Double(f64::NAN)),
            _ => {}
        }
        self.skip_blank()?;
        if self.peek() != Some(b'(') {
            return Err(self.error_at(&format!("{word} is not a known value."), start));
        }
        let args = self.helper_arguments(depth)?;
        helper(word, &args).map_err(|message| self.error_at(&message, start))
    }

    fn helper_arguments(&mut self, depth: usize) -> Result<Vec<Value>, ParseError> {
        self.pos += 1;
        let mut args = Vec::new();
        loop {
            self.skip_blank()?;
            if self.peek() == Some(b')') {
                self.pos += 1;
                return Ok(args);
            }
            args.push(self.value(depth + 1)?);
            self.skip_blank()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b')') => {}
                _ => return Err(self.error("Write a comma or ) after the argument.")),
            }
        }
    }
}

fn whole(number: i64) -> Value {
    match i32::try_from(number) {
        Ok(small) => Value::Int32(small),
        #[allow(clippy::cast_precision_loss)]
        Err(_) => Value::Double(number as f64),
    }
}

fn one_text(call: &Call, method: &str) -> Result<String, ParseError> {
    match call.args.as_slice() {
        [Value::String(name)] if !name.is_empty() => Ok(name.clone()),
        _ => Err(ParseError {
            message: format!("{method} takes one name in quotes."),
            offset: call.offset,
        }),
    }
}

fn hex_id(text: &str) -> Result<String, String> {
    if text.len() == 24 && text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(text.to_ascii_lowercase())
    } else {
        Err("An ObjectId needs 24 hexadecimal digits.".to_owned())
    }
}

fn number_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Int32(number) => Some(number.to_string()),
        Value::Int64(number) => Some(number.to_string()),
        Value::Double(number) => Some(number.to_string()),
        _ => None,
    }
}

fn u32_of(value: &Value) -> Option<u32> {
    value.as_i64().and_then(|number| u32::try_from(number).ok())
}

/// Builds the value of a helper call, such as `ISODate("2026-01-02")`.
fn helper(name: &str, args: &[Value]) -> Result<Value, String> {
    match (name, args) {
        ("ObjectId", []) => Ok(Value::ObjectId(None)),
        ("ObjectId", [Value::String(text)]) => Ok(Value::ObjectId(Some(hex_id(text)?))),
        ("ISODate" | "Date", []) => Ok(Value::Date(DateValue::Now)),
        ("ISODate" | "Date", [Value::String(text)]) => {
            Ok(Value::Date(DateValue::Text(text.clone())))
        }
        ("ISODate" | "Date", [number]) if number.as_i64().is_some() => Ok(Value::Date(
            DateValue::Millis(number.as_i64().unwrap_or_default()),
        )),
        ("NumberInt" | "Int32", [value]) => number_text(value)
            .and_then(|text| text.trim().parse::<i32>().ok())
            .map(Value::Int32)
            .ok_or_else(|| format!("{name} takes a 32-bit whole number.")),
        ("NumberLong" | "Long", [value]) => number_text(value)
            .and_then(|text| text.trim().parse::<i64>().ok())
            .map(Value::Int64)
            .ok_or_else(|| format!("{name} takes a 64-bit whole number.")),
        ("NumberDecimal" | "Decimal128", [value]) => number_text(value)
            .map(Value::Decimal)
            .ok_or_else(|| format!("{name} takes a number or a number in quotes.")),
        ("Double", [value]) => number_text(value)
            .and_then(|text| text.trim().parse::<f64>().ok())
            .map(Value::Double)
            .ok_or_else(|| "Double takes a number.".to_owned()),
        ("UUID", []) => Ok(Value::Uuid(None)),
        ("UUID", [Value::String(text)]) => Ok(Value::Uuid(Some(text.clone()))),
        ("BinData", [subtype, Value::String(base64)]) => {
            let subtype = subtype
                .as_i64()
                .and_then(|number| u8::try_from(number).ok())
                .ok_or("BinData takes a subtype from 0 to 255.")?;
            Ok(Value::Binary {
                subtype,
                base64: base64.clone(),
            })
        }
        ("Timestamp", [time, increment]) => match (u32_of(time), u32_of(increment)) {
            (Some(time), Some(increment)) => Ok(Value::Timestamp { time, increment }),
            _ => Err("Timestamp takes two whole numbers.".to_owned()),
        },
        ("Timestamp", [Value::Document(parts)]) => {
            match (
                field(parts, "t").and_then(u32_of),
                field(parts, "i").and_then(u32_of),
            ) {
                (Some(time), Some(increment)) => Ok(Value::Timestamp { time, increment }),
                _ => Err("Timestamp takes {t: …, i: …}.".to_owned()),
            }
        }
        ("MinKey", []) => Ok(Value::MinKey),
        ("MaxKey", []) => Ok(Value::MaxKey),
        ("RegExp", [Value::String(pattern)]) => Ok(Value::Regex {
            pattern: pattern.clone(),
            flags: String::new(),
        }),
        ("RegExp", [Value::String(pattern), Value::String(flags)]) => Ok(Value::Regex {
            pattern: pattern.clone(),
            flags: flags.clone(),
        }),
        (
            "ObjectId" | "ISODate" | "Date" | "NumberInt" | "Int32" | "NumberLong" | "Long"
            | "NumberDecimal" | "Decimal128" | "Double" | "UUID" | "BinData" | "Timestamp"
            | "MinKey" | "MaxKey" | "RegExp",
            _,
        ) => Err(format!("The arguments of {name} are not valid.")),
        _ => Err(format!("{name} is not a known function.")),
    }
}

/// Reads a document of one Extended JSON wrapper, such as `{"$oid": "…"}`, as its
/// value. Other documents stay documents.
fn extended(document: Document) -> Result<Value, String> {
    Ok(wrapper(&document)?.unwrap_or(Value::Document(document)))
}

/// Returns the value of an Extended JSON wrapper, or `None` for another document.
fn wrapper(document: &Document) -> Result<Option<Value>, String> {
    let [(key, value)] = document.as_slice() else {
        return Ok(None);
    };
    let text = value.as_str();
    let typed = match (key.as_str(), value) {
        ("$oid", _) => Value::ObjectId(Some(hex_id(text.ok_or("$oid takes a text.")?)?)),
        ("$date", Value::String(text)) => Value::Date(DateValue::Text(text.clone())),
        ("$date", Value::Document(inner)) => match field(inner, "$numberLong") {
            Some(Value::String(millis)) => Value::Date(DateValue::Millis(
                millis
                    .parse()
                    .map_err(|_| "$numberLong takes a whole number.")?,
            )),
            _ => return Err("$date takes a text or {$numberLong: …}.".to_owned()),
        },
        ("$date", number) if number.as_i64().is_some() => {
            Value::Date(DateValue::Millis(number.as_i64().unwrap_or_default()))
        }
        ("$numberInt", _) => Value::Int32(
            text.and_then(|text| text.parse().ok())
                .ok_or("$numberInt takes a 32-bit whole number in quotes.")?,
        ),
        ("$numberLong", _) => Value::Int64(
            text.and_then(|text| text.parse().ok())
                .ok_or("$numberLong takes a 64-bit whole number in quotes.")?,
        ),
        ("$numberDouble", _) => Value::Double(match text {
            Some("Infinity") => f64::INFINITY,
            Some("-Infinity") => f64::NEG_INFINITY,
            Some("NaN") => f64::NAN,
            Some(text) => text
                .parse()
                .map_err(|_| "$numberDouble takes a number in quotes.")?,
            None => return Err("$numberDouble takes a number in quotes.".to_owned()),
        }),
        ("$numberDecimal", _) => Value::Decimal(
            text.ok_or("$numberDecimal takes a number in quotes.")?
                .to_owned(),
        ),
        ("$uuid", _) => Value::Uuid(Some(text.ok_or("$uuid takes a text.")?.to_owned())),
        ("$binary", Value::Document(inner)) => {
            let base64 = field(inner, "base64").and_then(Value::as_str);
            let subtype = field(inner, "subType")
                .and_then(Value::as_str)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            match (base64, subtype) {
                (Some(base64), Some(subtype)) => Value::Binary {
                    subtype,
                    base64: base64.to_owned(),
                },
                _ => return Err("$binary takes {base64: …, subType: …}.".to_owned()),
            }
        }
        ("$regularExpression", Value::Document(inner)) => {
            match (
                field(inner, "pattern").and_then(Value::as_str),
                field(inner, "options").and_then(Value::as_str),
            ) {
                (Some(pattern), Some(flags)) => Value::Regex {
                    pattern: pattern.to_owned(),
                    flags: flags.to_owned(),
                },
                _ => return Err("$regularExpression takes {pattern: …, options: …}.".to_owned()),
            }
        }
        ("$timestamp", Value::Document(inner)) => {
            match (
                field(inner, "t").and_then(u32_of),
                field(inner, "i").and_then(u32_of),
            ) {
                (Some(time), Some(increment)) => Value::Timestamp { time, increment },
                _ => return Err("$timestamp takes {t: …, i: …}.".to_owned()),
            }
        }
        ("$minKey", _) => Value::MinKey,
        ("$maxKey", _) => Value::MaxKey,
        _ => return Ok(None),
    };
    Ok(Some(typed))
}
