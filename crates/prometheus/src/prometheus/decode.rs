//! Limits the JSON tree before it allocates its values.

use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use crate::connector::{ErrorKind, ExecError};
use crate::text;

pub(super) fn too_large() -> ExecError {
    ExecError::with_kind(ErrorKind::Resource, text::PROMETHEUS_TOO_LARGE)
}

pub(super) fn value(body: &Vec<u8>, limit: usize) -> Result<Value, ExecError> {
    // Serde JSON reuses a buffer for escaped strings. It can grow to twice the
    // length of the longest string. Unescaped strings borrow from the body.
    let scratch = if body.contains(&b'\\') {
        body.len().saturating_mul(2).max(8)
    } else {
        0
    };
    let bytes = limit
        .checked_sub(body.capacity().saturating_add(scratch))
        .ok_or_else(too_large)?;
    let mut budget = Budget { bytes, full: false };
    let mut input = serde_json::Deserializer::from_slice(body);
    let value = Decode(&mut budget)
        .deserialize(&mut input)
        .and_then(|value| input.end().map(|()| value));
    value.map_err(|_| {
        if budget.full {
            too_large()
        } else {
            ExecError::new(text::PROMETHEUS_BAD_ANSWER)
        }
    })
}

struct Budget {
    bytes: usize,
    full: bool,
}

impl Budget {
    fn charge<E: de::Error>(&mut self, bytes: usize) -> Result<(), E> {
        if let Some(left) = self.bytes.checked_sub(bytes) {
            self.bytes = left;
            Ok(())
        } else {
            self.full = true;
            Err(E::custom(text::PROMETHEUS_TOO_LARGE))
        }
    }
}

struct Decode<'a>(&'a mut Budget);

impl<'de> DeserializeSeed<'de> for Decode<'_> {
    type Value = Value;

    fn deserialize<D: de::Deserializer<'de>>(self, de: D) -> Result<Value, D::Error> {
        // A vector can allocate space for four slots at its first insertion.
        self.0.charge(4 * size_of::<Value>())?;
        de.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Decode<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Value, E> {
        self.0.charge(value.len())?;
        Ok(Value::String(value.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut list = Vec::new();
        while let Some(value) = seq.next_element_seed(Decode(self.0))? {
            list.push(value);
        }
        Ok(Value::Array(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key_seed(Key(self.0))? {
            // Allow for the first B-tree node, even in a map with only one key.
            if object.is_empty() {
                self.0.charge(768)?;
            }
            let value = map.next_value_seed(Decode(self.0))?;
            object.insert(key, value);
        }
        Ok(Value::Object(object))
    }
}

struct Key<'a>(&'a mut Budget);

impl<'de> DeserializeSeed<'de> for Key<'_> {
    type Value = String;

    fn deserialize<D: de::Deserializer<'de>>(self, de: D) -> Result<String, D::Error> {
        de.deserialize_str(self)
    }
}

impl Visitor<'_> for Key<'_> {
    type Value = String;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON object key")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<String, E> {
        // Allow space for keys, values and links in nodes added by a split.
        self.0.charge(160usize.saturating_add(value.len()))?;
        Ok(value.to_owned())
    }
}
