//! The Rust-native data model used by the kernel.
//!
//! This mirrors the two input models of the parent crate: Python objects
//! (`input_python.rs`) and `jiter::JsonValue` (`input_json.rs`) are both
//! projected onto [`Value`], and the `InputKind` recorded in the validation
//! state selects the same coercion rules / error message templates the parent
//! crate picks per input model.

use std::fmt;

use ahash::{AHashMap, RandomState};
use num_bigint::BigInt;
use num_traits::ToPrimitive;

/// Arbitrary-size integer, mirroring `crate::input::Int` in the parent crate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Int {
    I64(i64),
    Big(BigInt),
}

impl Int {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Int::I64(i) => Some(*i),
            Int::Big(big) => big.to_i64(),
        }
    }

    pub fn as_bigint(&self) -> BigInt {
        match self {
            Int::I64(i) => BigInt::from(*i),
            Int::Big(big) => big.clone(),
        }
    }

    pub fn to_f64(&self) -> f64 {
        match self {
            Int::I64(i) => *i as f64,
            Int::Big(big) => big.to_f64().unwrap_or(f64::NAN),
        }
    }

    pub fn cmp_to(&self, other: &Int) -> std::cmp::Ordering {
        match (self, other) {
            (Int::I64(a), Int::I64(b)) => a.cmp(b),
            _ => self.as_bigint().cmp(&other.as_bigint()),
        }
    }

    /// Remainder of `self % other`, mirroring `impl Rem for Int` semantics:
    /// the result is 0 iff `self` is a multiple of `other`.
    pub fn rem_is_zero(&self, other: &Int) -> bool {
        match (self, other) {
            (Int::I64(a), Int::I64(b)) => a % b == 0,
            _ => self.as_bigint() % other.as_bigint() == BigInt::from(0),
        }
    }
}

impl fmt::Display for Int {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Int::I64(i) => write!(f, "{i}"),
            Int::Big(big) => write!(f, "{big}"),
        }
    }
}

impl From<i64> for Int {
    fn from(i: i64) -> Self {
        Int::I64(i)
    }
}

impl From<BigInt> for Int {
    fn from(i: BigInt) -> Self {
        Int::Big(i)
    }
}

/// The kernel's universal value type: the union of everything pydantic-core
/// can consume or produce on the JSON / native-Rust path.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(Int),
    Float(f64),
    Str(String),
    Bytes(Vec<u8>),
    Array(Vec<Value>),
    /// Insertion-ordered object. Parsed JSON has no repeated keys: like `json.loads`, the first
    /// position and the last value win.
    Object(Vec<(String, Value)>),
    Date(speedate::Date),
    Time(speedate::Time),
    DateTime(speedate::DateTime),
    Duration(speedate::Duration),
}

impl Value {
    /// Python type name, as surfaced by `input_type=` in error output
    /// (the parent crate uses `PyAny::get_type().qualname()`).
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "NoneType",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "str",
            Value::Bytes(_) => "bytes",
            Value::Array(_) => "list",
            Value::Object(_) => "dict",
            Value::Date(_) => "date",
            Value::Time(_) => "time",
            Value::DateTime(_) => "datetime",
            Value::Duration(_) => "timedelta",
        }
    }

    /// Look up a key in an object (first occurrence, like `dict.get_item`).
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Length in the Python sense (chars for strings) where applicable.
    pub fn len(&self) -> Option<usize> {
        match self {
            Value::Str(s) => Some(s.chars().count()),
            Value::Bytes(b) => Some(b.len()),
            Value::Array(a) => Some(a.len()),
            Value::Object(o) => Some(o.len()),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> Option<bool> {
        self.len().map(|l| l == 0)
    }
}

/// Python-style `repr()` for error display (`input_value=...`), mirroring
/// `safe_repr` output for the types the kernel models.
pub fn python_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => python_float_repr(*f),
        Value::Str(s) => python_str_repr(s),
        Value::Bytes(b) => format!("b'{}'", escape_bytes(b)),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(python_repr).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(entries) => {
            let inner: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}: {}", python_str_repr(k), python_repr(v)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
        Value::Date(d) => format!("datetime.date({}, {}, {})", d.year, d.month, d.day),
        Value::Time(t) => python_time_repr(t),
        Value::DateTime(dt) => python_datetime_repr(dt),
        Value::Duration(d) => python_duration_repr(d),
    }
}

fn python_time_repr(t: &speedate::Time) -> String {
    let mut out = format!("datetime.time({}, {}", t.hour, t.minute);
    if t.second != 0 || t.microsecond != 0 {
        out.push_str(&format!(", {}", t.second));
    }
    if t.microsecond != 0 {
        out.push_str(&format!(", {}", t.microsecond));
    }
    if let Some(tz) = t.tz_offset {
        out.push_str(&format!(", tzinfo={}", python_tz_repr(tz)));
    }
    out.push(')');
    out
}

fn python_datetime_repr(dt: &speedate::DateTime) -> String {
    let d = &dt.date;
    let t = &dt.time;
    let mut out = format!("datetime.datetime({}, {}, {}, {}, {}", d.year, d.month, d.day, t.hour, t.minute);
    if t.second != 0 || t.microsecond != 0 {
        out.push_str(&format!(", {}", t.second));
    }
    if t.microsecond != 0 {
        out.push_str(&format!(", {}", t.microsecond));
    }
    if let Some(tz) = t.tz_offset {
        out.push_str(&format!(", tzinfo={}", python_tz_repr(tz)));
    }
    out.push(')');
    out
}

fn python_tz_repr(tz_offset_seconds: i32) -> String {
    if tz_offset_seconds == 0 {
        "datetime.timezone.utc".to_string()
    } else {
        format!(
            "datetime.timezone(datetime.timedelta(seconds={tz_offset_seconds}))"
        )
    }
}

fn python_duration_repr(d: &speedate::Duration) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(3);
    if d.day != 0 {
        parts.push(format!("days={}", d.day));
    }
    if d.second != 0 {
        parts.push(format!("seconds={}", d.second));
    }
    if d.microsecond != 0 {
        parts.push(format!("microseconds={}", d.microsecond));
    }
    if parts.is_empty() {
        parts.push("days=0".to_string());
    }
    let sign = if d.positive { "" } else { "-" };
    format!("datetime.timedelta({sign}{})", parts.join(", "))
}

/// Python `repr` of a float: shortest round-trip, but always with a `.0` for
/// integral values (Rust's `Display` omits it, Python's `repr` doesn't).
fn python_float_repr(f: f64) -> String {
    if f.is_finite() {
        let s = f.to_string();
        if !s.contains('.') && !s.contains('e') && !s.contains('E') {
            format!("{s}.0")
        } else {
            s
        }
    } else if f.is_nan() {
        "nan".to_string()
    } else if f > 0.0 {
        "inf".to_string()
    } else {
        "-inf".to_string()
    }
}

fn python_str_repr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        match c {
            '\'' => out.push_str("\\'"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

fn escape_bytes(b: &[u8]) -> String {
    b.iter()
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                (byte as char).to_string()
            } else {
                format!("\\x{byte:02x}")
            }
        })
        .collect()
}

/// Truncate a rendered repr to `limit` bytes, mirroring the parent crate's
/// `write_truncated_to_limited_bytes` used for error display.
pub fn truncate_repr(s: &str, limit: usize) -> String {
    if s.len() <= limit {
        s.to_string()
    } else {
        let mut end = limit;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &s[..end])
    }
}

/// The key serde_json's `arbitrary_precision` uses to pass a number through a map.
const SERDE_JSON_NUMBER: &str = "$serde_json::private::Number";

/// Objects up to this size find a repeated key by scanning their entries.
const SCAN_LIMIT: usize = 16;

/// Builds a [`Value::Object`] the way `json.loads` builds a dict: a repeated key keeps its first
/// position and takes the later value. Past [`SCAN_LIMIT`] entries, a key-hash index finds
/// repeats, so a wide object is not scanned once per key.
pub(crate) struct ObjectBuilder {
    entries: Vec<(String, Value)>,
    /// Each key hash, with the position of the first entry that has it.
    index: Option<(RandomState, AHashMap<u64, usize>)>,
}

impl ObjectBuilder {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
            index: None,
        }
    }

    pub(crate) fn insert(&mut self, key: impl AsRef<str> + Into<String>, value: Value) {
        if self.index.is_none() && self.entries.len() == SCAN_LIMIT {
            let hasher = RandomState::new();
            let mut index = AHashMap::with_capacity(SCAN_LIMIT * 2);
            for (at, (seen, _)) in self.entries.iter().enumerate() {
                index.entry(hasher.hash_one(seen.as_str())).or_insert(at);
            }
            self.index = Some((hasher, index));
        }
        let key_text = key.as_ref();
        let found = match &mut self.index {
            None => self.entries.iter().position(|(seen, _)| seen == key_text),
            Some((hasher, index)) => {
                let hash = hasher.hash_one(key_text);
                match index.get(&hash) {
                    Some(&at) if self.entries[at].0 == key_text => Some(at),
                    // another key with the same hash
                    Some(_) => self.entries.iter().position(|(seen, _)| seen == key_text),
                    None => {
                        index.insert(hash, self.entries.len());
                        None
                    }
                }
            }
        };
        match found {
            Some(at) => self.entries[at].1 = value,
            None => self.entries.push((key.into(), value)),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn finish(self) -> Value {
        Value::Object(self.entries)
    }
}

// ---------------------------------------------------------------------------
// serde support — schemas (and error details) carry `Value` leaves, so it
// participates in `CoreSchema`'s derive(Deserialize). Objects serialize as
// maps (pair order preserved); big ints are JSON numbers; temporal values use
// their ISO strings; bytes are lossy UTF-8. Note a `Value` deserialized from JSON can only produce
// JSON-representable variants.
// ---------------------------------------------------------------------------

impl serde::Serialize for Value {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        match self {
            Value::Null => serializer.serialize_none(),
            Value::Bool(b) => serializer.serialize_bool(*b),
            Value::Int(Int::I64(i)) => serializer.serialize_i64(*i),
            // the exact digits as a JSON number, as pydantic writes a big int
            Value::Int(Int::Big(b)) => serde_json::Number::from_string_unchecked(b.to_string()).serialize(serializer),
            Value::Float(f) => serializer.serialize_f64(*f),
            Value::Str(s) => serializer.serialize_str(s),
            Value::Bytes(b) => serializer.serialize_str(&String::from_utf8_lossy(b)),
            Value::Array(items) => serializer.collect_seq(items.iter()),
            Value::Object(entries) => {
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (k, v) in entries {
                    map.serialize_entry(k, v)?;
                }
                map.end()
            }
            Value::Date(d) => serializer.serialize_str(&d.to_string()),
            Value::Time(t) => serializer.serialize_str(&t.to_string()),
            Value::DateTime(dt) => serializer.serialize_str(&dt.to_string()),
            Value::Duration(d) => serializer.serialize_str(&d.to_string()),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Value {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ValueVisitor;

        impl<'de> serde::de::Visitor<'de> for ValueVisitor {
            type Value = Value;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_none<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_bool<E>(self, b: bool) -> Result<Value, E> {
                Ok(Value::Bool(b))
            }

            fn visit_i64<E>(self, i: i64) -> Result<Value, E> {
                Ok(Value::Int(Int::I64(i)))
            }

            fn visit_u64<E>(self, u: u64) -> Result<Value, E> {
                // canonicalize to I64 when it fits (mirrors jiter's Int(i64))
                if u <= i64::MAX as u64 {
                    Ok(Value::Int(Int::I64(u as i64)))
                } else {
                    Ok(Value::Int(Int::Big(BigInt::from(u))))
                }
            }

            fn visit_i128<E>(self, i: i128) -> Result<Value, E> {
                Ok(Value::Int(Int::Big(BigInt::from(i))))
            }

            fn visit_u128<E>(self, u: u128) -> Result<Value, E> {
                Ok(Value::Int(Int::Big(BigInt::from(u))))
            }

            fn visit_f64<E>(self, f: f64) -> Result<Value, E> {
                Ok(Value::Float(f))
            }

            fn visit_str<E>(self, s: &str) -> Result<Value, E> {
                Ok(Value::Str(s.to_string()))
            }

            fn visit_string<E>(self, s: String) -> Result<Value, E> {
                Ok(Value::Str(s))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
                let mut out = Vec::with_capacity(access.size_hint().unwrap_or(0));
                while let Some(item) = access.next_element()? {
                    out.push(item);
                }
                Ok(Value::Array(out))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
                let mut object = ObjectBuilder::with_capacity(access.size_hint().unwrap_or(0));
                while let Some(key) = access.next_key::<String>()? {
                    // serde_json's `arbitrary_precision` passes a number as a one-entry map
                    if object.is_empty() && key == SERDE_JSON_NUMBER {
                        let digits: String = access.next_value()?;
                        let number = serde_json::Number::from_string_unchecked(digits);
                        return Ok(crate::json::serde_to_value(&serde_json::Value::Number(number)));
                    }
                    object.insert(key, access.next_value()?);
                }
                Ok(object.finish())
            }
        }

        deserializer.deserialize_any(ValueVisitor)
    }
}
