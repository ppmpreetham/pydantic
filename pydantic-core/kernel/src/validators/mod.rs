//! Validators, ported from the parent crate's `src/validators/`.
//!
//! The parent crate abstracts its two input models (Python objects and jiter
//! JSON values) behind the `Input<'py>` trait. The kernel instead projects
//! both onto [`Value`] and records the originating input kind in the
//! [`ValidationState`]; the `coerce_*` helpers below mirror the
//! `validate_*` methods of `input_python.rs` / `input_json.rs` (including
//! exactness) for the types the kernel models.

pub mod bool_;
pub mod bytes;
pub mod definition_ref;
pub mod dict;
pub mod float;
pub mod int;
pub mod json;
pub mod list;
pub mod literal;
pub mod str_;
pub mod tagged_union;
pub mod temporal;
pub mod typed_dict;
pub mod union;
pub mod with_default;

use std::sync::Arc;

use num_bigint::BigInt;

use crate::error::{ErrorType, InputKind, Number, ValError, ValResult};
use crate::state::{Exactness, ValidationState, ValidationMatch};
use crate::value::{Int, Value};

/// Mirror of the parent crate's `Validator` trait, with `Value` replacing
/// `Py<PyAny>` as the success type.
pub trait Validator: Send + Sync + std::fmt::Debug {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value>;

    /// Name used for union choice labels (mirrors `get_name`).
    fn get_name(&self) -> &str;

    /// Default value if this validator can produce one (only `with-default`).
    /// Mirrors `default_value`: `Ok(None)` means "no default".
    fn default_value(&self, _state: &mut ValidationState) -> ValResult<Option<Value>> {
        Ok(None)
    }
}

/// Mirror of `CombinedValidator` — the closed set of compiled validators.
#[derive(Debug)]
pub enum KValidator {
    Str(str_::StrValidator),
    StrConstrained(Box<str_::StrConstrainedValidator>),
    Int(int::IntValidator),
    ConstrainedInt(Box<int::ConstrainedIntValidator>),
    Float(float::FloatValidator),
    ConstrainedFloat(Box<float::ConstrainedFloatValidator>),
    Bool(bool_::BoolValidator),
    None(bool_::NoneValidator),
    Bytes(Box<bytes::BytesValidator>),
    List(Box<list::ListValidator>),
    Set(Box<list::SetValidator>),
    Dict(Box<dict::DictValidator>),
    TypedDict(Box<typed_dict::TypedDictValidator>),
    Model(Box<typed_dict::ModelValidator>),
    Literal(literal::LiteralValidator),
    Enum(literal::EnumValidator),
    WithDefault(Box<with_default::WithDefaultValidator>),
    Nullable(Box<with_default::NullableValidator>),
    Union(Box<union::UnionValidator>),
    TaggedUnion(Box<tagged_union::TaggedUnionValidator>),
    Json(Box<json::JsonValidator>),
    JsonOrPython(Box<json::JsonOrPythonValidator>),
    LaxOrStrict(Box<json::LaxOrStrictValidator>),
    DefinitionRef(Box<definition_ref::DefinitionRefValidator>),
    Date(temporal::DateValidator),
    Time(temporal::TimeValidator),
    Datetime(temporal::DatetimeValidator),
    TimeDelta(temporal::TimeDeltaValidator),
}

impl Validator for KValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        match self {
            KValidator::Str(v) => v.validate(input, state),
            KValidator::StrConstrained(v) => v.validate(input, state),
            KValidator::Int(v) => v.validate(input, state),
            KValidator::ConstrainedInt(v) => v.validate(input, state),
            KValidator::Float(v) => v.validate(input, state),
            KValidator::ConstrainedFloat(v) => v.validate(input, state),
            KValidator::Bool(v) => v.validate(input, state),
            KValidator::None(v) => v.validate(input, state),
            KValidator::Bytes(v) => v.validate(input, state),
            KValidator::List(v) => v.validate(input, state),
            KValidator::Set(v) => v.validate(input, state),
            KValidator::Dict(v) => v.validate(input, state),
            KValidator::TypedDict(v) => v.validate(input, state),
            KValidator::Model(v) => v.validate(input, state),
            KValidator::Literal(v) => v.validate(input, state),
            KValidator::Enum(v) => v.validate(input, state),
            KValidator::WithDefault(v) => v.validate(input, state),
            KValidator::Nullable(v) => v.validate(input, state),
            KValidator::Union(v) => v.validate(input, state),
            KValidator::TaggedUnion(v) => v.validate(input, state),
            KValidator::Json(v) => v.validate(input, state),
            KValidator::JsonOrPython(v) => v.validate(input, state),
            KValidator::LaxOrStrict(v) => v.validate(input, state),
            KValidator::DefinitionRef(v) => v.validate(input, state),
            KValidator::Date(v) => v.validate(input, state),
            KValidator::Time(v) => v.validate(input, state),
            KValidator::Datetime(v) => v.validate(input, state),
            KValidator::TimeDelta(v) => v.validate(input, state),
        }
    }

    fn get_name(&self) -> &str {
        match self {
            KValidator::Str(_) => "str",
            KValidator::StrConstrained(_) => "str",
            KValidator::Int(_) => "int",
            KValidator::ConstrainedInt(_) => "constrained-int",
            KValidator::Float(_) => "float",
            KValidator::ConstrainedFloat(_) => "constrained-float",
            KValidator::Bool(_) => "bool",
            KValidator::None(_) => "none",
            KValidator::Bytes(_) => "bytes",
            KValidator::List(_) => "list",
            KValidator::Set(_) => "set",
            KValidator::Dict(_) => "dict",
            KValidator::TypedDict(v) => v.get_name(),
            KValidator::Model(v) => v.get_name(),
            KValidator::Literal(_) => "literal",
            KValidator::Enum(_) => "enum",
            KValidator::WithDefault(v) => v.get_name(),
            KValidator::Nullable(v) => v.get_name(),
            KValidator::Union(v) => v.get_name(),
            KValidator::TaggedUnion(v) => v.get_name(),
            KValidator::Json(v) => v.get_name(),
            KValidator::JsonOrPython(_) => "json-or-python",
            KValidator::LaxOrStrict(_) => "lax-or-strict",
            KValidator::DefinitionRef(v) => v.get_name(),
            KValidator::Date(_) => "date",
            KValidator::Time(_) => "time",
            KValidator::Datetime(_) => "datetime",
            KValidator::TimeDelta(_) => "timedelta",
        }
    }

    fn default_value(&self, state: &mut ValidationState) -> ValResult<Option<Value>> {
        match self {
            KValidator::WithDefault(v) => v.default_value(state),
            _ => Ok(None),
        }
    }
}

// ---------------------------------------------------------------------------
// shared schema-config helpers (mirror build_tools.rs)
// ---------------------------------------------------------------------------

/// Mirror of `is_strict(schema, config)`.
pub fn is_strict(schema_strict: Option<bool>, config: Option<&crate::schema::CoreConfig>) -> bool {
    schema_strict.or(config.and_then(|c| c.strict)).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// coercion layer — mirrors Input::validate_* for both input kinds
// ---------------------------------------------------------------------------


/// Mirror of `Input::validate_str(strict, coerce_numbers_to_str)`.
pub fn coerce_str<'a>(
    input: &'a Value,
    strict: bool,
    coerce_numbers_to_str: bool,
    state: &ValidationState,
) -> ValResult<ValidationMatch<std::borrow::Cow<'a, str>>> {
    use std::borrow::Cow;
    match input {
        Value::Str(s) => match state.input_kind {
            // JSON strings are a "converting input" (see input_json.rs) => strict, not exact
            InputKind::Json => Ok(ValidationMatch::strict(Cow::Borrowed(s))),
            InputKind::Python => Ok(ValidationMatch::exact(Cow::Borrowed(s))),
        },
        Value::Bytes(b) if !strict => match std::str::from_utf8(b) {
            Ok(s) => Ok(ValidationMatch::lax(Cow::Owned(s.to_string()))),
            Err(_) => Err(ValError::new(ErrorType::StringUnicode, input)),
        },
        Value::Int(i) if !strict && coerce_numbers_to_str => {
            Ok(ValidationMatch::lax(Cow::Owned(i.to_string())))
        }
        Value::Float(f) if !strict && coerce_numbers_to_str => {
            Ok(ValidationMatch::lax(Cow::Owned(f.to_string())))
        }
        _ => Err(ValError::new(ErrorType::StringType, input)),
    }
}

/// Mirror of `Input::validate_int(strict)`.
pub fn coerce_int(input: &Value, strict: bool, _state: &ValidationState) -> ValResult<ValidationMatch<Int>> {
    match input {
        Value::Int(i) => Ok(ValidationMatch::exact(i.clone())),
        Value::Bool(b) if !strict => Ok(ValidationMatch::lax(Int::I64(*b as i64))),
        Value::Float(f) if !strict => float_as_int(input, *f).map(ValidationMatch::lax),
        Value::Str(s) if !strict => str_as_int(input, s),
        _ => Err(ValError::new(ErrorType::IntType, input)),
    }
}

/// Mirror of `Input::validate_float(strict)`.
pub fn coerce_float(input: &Value, strict: bool, _state: &ValidationState) -> ValResult<ValidationMatch<f64>> {
    match input {
        Value::Float(f) => Ok(ValidationMatch::exact(*f)),
        Value::Int(i) => Ok(ValidationMatch::strict(i.to_f64())),
        Value::Bool(b) if !strict => Ok(ValidationMatch::lax(if *b { 1.0 } else { 0.0 })),
        Value::Str(s) if !strict => str_as_float(input, s).map(ValidationMatch::lax),
        _ => Err(ValError::new(ErrorType::FloatType, input)),
    }
}

/// Mirror of `Input::validate_bool(strict)`.
pub fn coerce_bool(input: &Value, strict: bool, _state: &ValidationState) -> ValResult<ValidationMatch<bool>> {
    match input {
        Value::Bool(b) => Ok(ValidationMatch::exact(*b)),
        Value::Str(s) if !strict => str_as_bool(input, s).map(ValidationMatch::lax),
        Value::Int(i) if !strict => int_as_bool(input, i).map(ValidationMatch::lax),
        Value::Float(f) if !strict => match float_as_int(input, *f) {
            Ok(Int::I64(i)) => int_as_bool(input, &Int::I64(i)).map(ValidationMatch::lax),
            Ok(i) => int_as_bool(input, &i).map(ValidationMatch::lax),
            Err(_) => Err(ValError::new(ErrorType::BoolType, input)),
        },
        _ => Err(ValError::new(ErrorType::BoolType, input)),
    }
}

/// Mirror of `Input::validate_bytes(strict, mode)`.
pub fn coerce_bytes(
    input: &Value,
    strict: bool,
    mode: bytes::BytesMode,
    state: &ValidationState,
) -> ValResult<ValidationMatch<Vec<u8>>> {
    match input {
        Value::Bytes(b) => Ok(ValidationMatch::exact(b.clone())),
        Value::Str(s) => {
            // json path yields strict (input_json.rs), python path lax
            let exactness = match state.input_kind {
                InputKind::Json => Exactness::Strict,
                InputKind::Python => {
                    if strict {
                        return Err(ValError::new(ErrorType::BytesType, input));
                    }
                    Exactness::Lax
                }
            };
            match bytes::deserialize_string(mode, s) {
                Ok(b) => Ok(ValidationMatch {
                    value: b,
                    exactness,
                }),
                Err(error_type) => Err(ValError::new(error_type, input)),
            }
        }
        _ => Err(ValError::new(ErrorType::BytesType, input)),
    }
}

// ---------------------------------------------------------------------------
// lax coercion helpers — ports of input/shared.rs (Python-free upstream)
// ---------------------------------------------------------------------------

/// Port of `str_as_bool`.
pub fn str_as_bool(input: &Value, s: &str) -> ValResult<bool> {
    if s == "0"
        || s.eq_ignore_ascii_case("f")
        || s.eq_ignore_ascii_case("n")
        || s.eq_ignore_ascii_case("no")
        || s.eq_ignore_ascii_case("off")
        || s.eq_ignore_ascii_case("false")
    {
        Ok(false)
    } else if s == "1"
        || s.eq_ignore_ascii_case("t")
        || s.eq_ignore_ascii_case("y")
        || s.eq_ignore_ascii_case("on")
        || s.eq_ignore_ascii_case("yes")
        || s.eq_ignore_ascii_case("true")
    {
        Ok(true)
    } else {
        Err(ValError::new(ErrorType::BoolParsing, input))
    }
}

/// Port of `int_as_bool`.
pub fn int_as_bool(input: &Value, int: &Int) -> ValResult<bool> {
    let is_zero = matches!(int, Int::I64(0)) || matches!(int, Int::Big(b) if *b == BigInt::from(0));
    let is_one = matches!(int, Int::I64(1)) || matches!(int, Int::Big(b) if *b == BigInt::from(1));
    if is_zero {
        Ok(false)
    } else if is_one {
        Ok(true)
    } else {
        Err(ValError::new(ErrorType::BoolParsing, input))
    }
}

/// Port of `strip_underscores`.
fn strip_underscores(s: &str) -> Option<String> {
    if s.starts_with('_') || s.ends_with('_') || !s.contains('_') || s.contains("__") {
        None
    } else {
        Some(s.replace('_', ""))
    }
}

/// Port of `str_as_int` — uses jiter's `NumberInt` parser, exactly like the
/// parent crate, for identical number semantics.
pub fn str_as_int(input: &Value, s: &str) -> ValResult<ValidationMatch<Int>> {
    match jiter::NumberInt::try_from(s.as_bytes()) {
        Ok(jiter::NumberInt::Int(i)) => return Ok(ValidationMatch::lax(Int::I64(i))),
        Ok(jiter::NumberInt::BigInt(b)) => return Ok(ValidationMatch::lax(Int::Big(b))),
        Err(e) => {
            if e.error_type == jiter::JsonErrorType::NumberOutOfRange {
                return Err(ValError::new(ErrorType::IntParsingSize, input));
            }
        }
    }

    if let Some(cleaned) = clean_int_str(s) {
        match jiter::NumberInt::try_from(cleaned.as_bytes()) {
            Ok(jiter::NumberInt::Int(i)) => Ok(ValidationMatch::lax(Int::I64(i))),
            Ok(jiter::NumberInt::BigInt(b)) => Ok(ValidationMatch::lax(Int::Big(b))),
            Err(_) => Err(ValError::new(ErrorType::IntParsing, input)),
        }
    } else {
        Err(ValError::new(ErrorType::IntParsing, input))
    }
}

/// Port of `str_as_float`.
pub fn str_as_float(input: &Value, s: &str) -> ValResult<f64> {
    match s.trim().parse::<f64>() {
        Ok(f) => Ok(f),
        Err(_) => match strip_underscores(s).and_then(|stripped| stripped.parse::<f64>().ok()) {
            Some(f) => Ok(f),
            None => Err(ValError::new(ErrorType::FloatParsing, input)),
        },
    }
}

/// Port of `clean_int_str`.
fn clean_int_str(mut s: &str) -> Option<std::borrow::Cow<'_, str>> {
    use std::borrow::Cow;
    let len_before = s.len();

    s = s.trim();

    if let Some(suffix) = s.strip_prefix('+') {
        if suffix.starts_with('-') {
            return None;
        }
        s = suffix;
    }

    let mut is_negative = false;
    if let Some(suffix) = s.strip_prefix('-') {
        if suffix.starts_with('-') || suffix.starts_with('+') {
            return None;
        }
        is_negative = true;
        s = suffix;
    }

    s = strip_leading_zeros(s)?;

    if let Some(i) = s.find('.') {
        let decimal_part = &s[i + 1..];
        if !decimal_part.is_empty() && decimal_part.chars().all(|c| c == '0') {
            s = &s[..i];
        }
    }

    if let Some(stripped) = strip_underscores(s) {
        return Some(match is_negative {
            true => Cow::Owned(format!("-{stripped}")),
            false => Cow::Owned(stripped),
        });
    }

    if len_before == s.len() {
        return None;
    }

    Some(match is_negative {
        true => Cow::Owned(format!("-{s}")),
        false => Cow::Borrowed(s),
    })
}

/// Port of `strip_leading_zeros`.
fn strip_leading_zeros(s: &str) -> Option<&str> {
    let mut char_iter = s.char_indices();
    match char_iter.next() {
        Some((_, '0')) => (),
        Some((_, c)) if ('1'..='9').contains(&c) || c == '-' => return Some(s),
        _ => return None,
    }
    for (i, c) in char_iter {
        match c {
            '0' | '_' => (),
            '1'..='9' | '-' => return Some(&s[i..]),
            '.' => return Some(&s[(i - 1)..]),
            _ => return None,
        }
    }
    Some(&s[s.len() - 1..])
}

/// Port of `float_as_int`.
pub fn float_as_int(input: &Value, float: f64) -> ValResult<Int> {
    if float.is_infinite() || float.is_nan() {
        Err(ValError::new(ErrorType::FiniteNumber, input))
    } else if float % 1.0 != 0.0 {
        Err(ValError::new(ErrorType::IntFromFloat, input))
    } else if (i64::MIN as f64) < float && float < (i64::MAX as f64) {
        Ok(Int::I64(float as i64))
    } else {
        Err(ValError::new(ErrorType::IntParsingSize, input))
    }
}

/// Convert a schema-level numeric constraint into an `Int` (mirrors
/// `validate_as_int` which extracts i64/f64 from the schema).
pub fn int_constraint(value: &Value) -> Option<Int> {
    match value {
        Value::Int(i) => Some(i.clone()),
        Value::Float(f) if f.fract() == 0.0 && f.is_finite() && *f >= i64::MIN as f64 && *f <= i64::MAX as f64 => {
            Some(Int::I64(*f as i64))
        }
        _ => None,
    }
}

pub fn float_constraint(value: &Value) -> Option<f64> {
    match value {
        Value::Int(i) => Some(i.to_f64()),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

/// Number for error contexts (mirrors errors::Number conversions).
pub fn number_ctx(value: &Value) -> Option<Number> {
    match value {
        Value::Int(i) => Some(i.clone().into()),
        Value::Float(f) => Some((*f).into()),
        Value::Str(s) => Some(Number::String(s.clone())),
        _ => None,
    }
}

/// Short alias used across validator modules.
pub type VRef = Arc<KValidator>;
