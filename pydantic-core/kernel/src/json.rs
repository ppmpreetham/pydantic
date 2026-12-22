//! JSON boundary: parse via jiter (the same parser the parent crate uses, so
//! int/float/ordering semantics are identical) and convert between [`Value`]
//! and `serde_json::Value`. A repeated object key keeps its first position and
//! its last value, as in the dict `json.loads` builds.

use std::collections::hash_map::Entry;

use ahash::AHashMap;
use jiter::JsonValue;

use crate::value::{Int, Value};

use num_bigint::BigInt;

/// Objects up to this size look for repeated keys without building an index.
const SCAN_LIMIT: usize = 16;

/// Parse JSON bytes into a [`Value`] — port of the jiter parse used by
/// `SchemaValidator::validate_json`.
pub fn parse_json(json: &[u8]) -> Result<Value, String> {
    let mut jiter = jiter::Jiter::new(json);
    let value = jiter
        .next_value()
        .map_err(|e| e.to_string())?;
    // like `validate_json`, data after the value is an error
    jiter.finish().map_err(|e| e.to_string())?;
    jiter_to_value(&value)
}

/// Convert a borrowed jiter value into an owned kernel `Value`.
pub fn jiter_to_value(value: &JsonValue<'_>) -> Result<Value, String> {
    Ok(match value {
        JsonValue::Null => Value::Null,
        JsonValue::Bool(b) => Value::Bool(*b),
        JsonValue::Int(i) => Value::Int(Int::I64(*i)),
        JsonValue::BigInt(b) => Value::Int(Int::Big(b.clone())),
        JsonValue::Float(f) => Value::Float(*f),
        JsonValue::Str(s) => Value::Str(s.to_string()),
        JsonValue::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                out.push(jiter_to_value(item)?);
            }
            Value::Array(out)
        }
        JsonValue::Object(entries) => {
            let mut out: Vec<(String, Value)> = Vec::with_capacity(entries.len());
            // small objects find a repeated key by scanning, large ones through an index
            let mut index = (entries.len() > SCAN_LIMIT).then(|| AHashMap::with_capacity(entries.len()));
            for (key, value) in entries.iter() {
                let value = jiter_to_value(value)?;
                let seen = match &mut index {
                    Some(index) => match index.entry(key.as_ref()) {
                        Entry::Occupied(slot) => Some(*slot.get()),
                        Entry::Vacant(slot) => {
                            slot.insert(out.len());
                            None
                        }
                    },
                    None => out.iter().position(|(seen, _)| seen == key.as_ref()),
                };
                match seen {
                    Some(at) => out[at].1 = value,
                    None => out.push((key.to_string(), value)),
                }
            }
            Value::Object(out)
        }
    })
}

/// Convert a [`Value`] into a `serde_json::Value` (arbitrary-precision ints
/// stay numbers, temporal values become their ISO strings).
pub fn value_to_serde(value: &Value) -> serde_json::Value {
    match value {
        Value::Null => serde_json::Value::Null,
        Value::Bool(b) => (*b).into(),
        Value::Int(i) => match i {
            Int::I64(i) => (*i).into(),
            Int::Big(b) => serde_json::Number::from_string_unchecked(b.to_string()).into(),
        },
        Value::Float(f) => (*f).into(),
        Value::Str(s) => serde_json::Value::String(s.clone()),
        Value::Bytes(b) => serde_json::Value::String(String::from_utf8_lossy(b).into_owned()),
        Value::Array(items) => serde_json::Value::Array(items.iter().map(value_to_serde).collect()),
        Value::Object(entries) => {
            let mut map = serde_json::Map::new();
            for (k, v) in entries {
                map.insert(k.clone(), value_to_serde(v));
            }
            serde_json::Value::Object(map)
        }
        Value::Date(d) => serde_json::Value::String(d.to_string()),
        Value::Time(t) => serde_json::Value::String(t.to_string()),
        Value::DateTime(dt) => serde_json::Value::String(dt.to_string()),
        Value::Duration(d) => serde_json::Value::String(d.to_string()),
    }
}

/// Render a validated scalar as an object key (used by `dict` when the key
/// validator coerces the key to a non-string scalar).
pub fn scalar_key(value: &Value) -> String {
    match value {
        Value::Str(s) => s.clone(),
        other => crate::value::python_repr(other),
    }
}

/// Convert a `serde_json::Value` into a [`Value`] (used when schemas or
/// inputs arrive through serde, e.g. via `pythonize`).
pub fn serde_to_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(Int::I64(i))
            } else if let Some(u) = n.as_u64() {
                Value::Int(Int::Big(BigInt::from(u)))
            } else if let Some(f) = n.as_f64() {
                // with arbitrary_precision the raw digits are preserved in the
                // display; prefer exact BigInt parsing before lossy f64
                match num_bigint::BigInt::parse_bytes(n.to_string().as_bytes(), 10) {
                    Some(b) => Value::Int(Int::Big(b)),
                    None => Value::Float(f),
                }
            } else {
                Value::Str(n.to_string())
            }
        }
        serde_json::Value::String(s) => Value::Str(s.clone()),
        serde_json::Value::Array(items) => Value::Array(items.iter().map(serde_to_value).collect()),
        serde_json::Value::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), serde_to_value(v)))
                .collect(),
        ),
    }
}
