//! Error model, ported 1:1 from the parent crate's `src/errors/`.
//!
//! `ErrorType` variants, their snake-case names, the python/json message
//! templates and the rendered `ctx` dicts are byte-for-byte identical to
//! `pydantic-core` so that `ValidationError.errors()` and `Display` output
//! match the Python extension exactly.

use std::fmt;

use num_bigint::BigInt;
use serde::{Deserialize, Serialize};
use strum_macros::{Display as StrumDisplay, EnumIter};

use crate::value::{Value, python_repr, truncate_repr};

pub type ValResult<T> = Result<T, ValError>;

/// Which input model a validation was started from — mirrors `InputType`
/// and selects between `message_template_python` and `message_template_json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Python,
    Json,
}

/// Mirrors `crate::errors::Number` — the typed context payload of numeric errors.
#[derive(Clone, Debug, PartialEq)]
pub enum Number {
    Int(i64),
    BigInt(BigInt),
    Float(f64),
    String(String),
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Number::Int(i) => write!(f, "{i}"),
            Number::BigInt(i) => write!(f, "{i}"),
            Number::Float(s) => write!(f, "{s}"),
            Number::String(s) => write!(f, "{s}"),
        }
    }
}

impl Default for Number {
    fn default() -> Self {
        Number::Int(0)
    }
}

impl From<crate::value::Int> for Number {
    fn from(i: crate::value::Int) -> Self {
        match i {
            crate::value::Int::I64(i) => Number::Int(i),
            crate::value::Int::Big(b) => Number::BigInt(b),
        }
    }
}

impl From<f64> for Number {
    fn from(f: f64) -> Self {
        Number::Float(f)
    }
}

/// One location item: a field/alias name or a sequence index.
/// Mirrors `crate::errors::LocItem`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LocItem {
    S(String),
    I(i64),
}

impl fmt::Display for LocItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocItem::S(s) => write!(f, "{s}"),
            LocItem::I(i) => write!(f, "{i}"),
        }
    }
}

impl From<&str> for LocItem {
    fn from(s: &str) -> Self {
        LocItem::S(s.to_string())
    }
}

impl From<String> for LocItem {
    fn from(s: String) -> Self {
        LocItem::S(s)
    }
}

impl From<i64> for LocItem {
    fn from(i: i64) -> Self {
        LocItem::I(i)
    }
}

/// Error location, stored reversed so that "adding an outer item" is a push —
/// identical to `crate::errors::Location`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Location(Vec<LocItem>);

impl Location {
    /// Create from items in display order (root first).
    pub fn new(items: Vec<LocItem>) -> Self {
        let mut loc = Location(Vec::with_capacity(items.len()));
        for item in items {
            loc.with_outer(item);
        }
        loc
    }

    pub fn with_outer(&mut self, item: LocItem) {
        self.0.push(item);
    }

    pub fn push_front(&mut self, item: LocItem) {
        self.0.insert(0, item);
    }

    /// Location in display order (root first).
    pub fn to_vec(&self) -> Vec<LocItem> {
        self.0.iter().rev().cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let items: Vec<String> = self.0.iter().rev().map(|i| i.to_string()).collect();
        write!(f, "{}", items.join("."))
    }
}

/// All known validation error types used by the kernel, mirroring the parent
/// crate's `ErrorType`. Names (snake_case) and message templates are identical.
#[derive(Clone, Debug, PartialEq, StrumDisplay, EnumIter)]
#[strum(serialize_all = "snake_case")]
pub enum ErrorType {
    Missing,
    ExtraForbidden,
    InvalidKey,
    ModelType { class_name: String },
    ModelAttributesType,
    NoneRequired,
    RecursionLoop,
    JsonType,
    JsonInvalid { error: String },
    GreaterThan { gt: Number },
    GreaterThanEqual { ge: Number },
    LessThan { lt: Number },
    LessThanEqual { le: Number },
    MultipleOf { multiple_of: Number },
    FiniteNumber,
    TooShort {
        field_type: String,
        min_length: usize,
        actual_length: usize,
    },
    TooLong {
        field_type: String,
        max_length: usize,
        actual_length: Option<usize>,
    },
    StringType,
    StringUnicode,
    StringTooShort { min_length: usize },
    StringTooLong { max_length: usize },
    StringPatternMismatch { pattern: String },
    StringNotAscii,
    Enum { expected: String },
    DictType,
    ListType,
    TupleType,
    SetType,
    BoolType,
    BoolParsing,
    IntType,
    IntParsing,
    IntParsingSize,
    IntFromFloat,
    FloatType,
    FloatParsing,
    BytesType,
    BytesTooShort { min_length: usize },
    BytesTooLong { max_length: usize },
    BytesInvalidEncoding { encoding: String, encoding_error: String },
    ValueError { error: String },
    LiteralError { expected: String },
    DateType,
    DateParsing { error: String },
    DateFromDatetimeParsing { error: String },
    DateFromDatetimeInexact,
    TimeType,
    TimeParsing { error: String },
    DatetimeType,
    DatetimeParsing { error: String },
    DatetimeFromDateParsing { error: String },
    TimezoneNaive,
    TimezoneAware,
    TimeDeltaType,
    TimeDeltaParsing { error: String },
    UnionTagInvalid {
        discriminator: String,
        tag: String,
        expected_tags: String,
    },
    UnionTagNotFound { discriminator: String },
    CustomError {
        error_type: String,
        message_template: String,
        context: Option<Value>,
    },
}

/// Convenience defaults mirroring `ErrorTypeDefaults` in the parent crate.
impl ErrorType {
    pub const MISSING: ErrorType = ErrorType::Missing;
}

fn plural_s(value: usize) -> &'static str {
    if value == 1 { "" } else { "s" }
}

fn replace(template: &str, key: &str, value: &str) -> String {
    template.replace(&format!("{{{key}}}"), value)
}

impl ErrorType {
    /// Mirrors `message_template_python` — strings copied verbatim.
    pub fn message_template_python(&self) -> &'static str {
        match self {
            Self::JsonInvalid { .. } => "Invalid JSON: {error}",
            Self::JsonType { .. } => "JSON input should be string, bytes or bytearray",
            Self::RecursionLoop { .. } => "Recursion error - cyclic reference detected",
            Self::Missing { .. } => "Field required",
            Self::ExtraForbidden { .. } => "Extra inputs are not permitted",
            Self::InvalidKey { .. } => "Keys should be strings",
            Self::ModelType { .. } => "Input should be a valid dictionary or instance of {class_name}",
            Self::ModelAttributesType { .. } => "Input should be a valid dictionary or object to extract fields from",
            Self::NoneRequired { .. } => "Input should be None",
            Self::GreaterThan { .. } => "Input should be greater than {gt}",
            Self::GreaterThanEqual { .. } => "Input should be greater than or equal to {ge}",
            Self::LessThan { .. } => "Input should be less than {lt}",
            Self::LessThanEqual { .. } => "Input should be less than or equal to {le}",
            Self::MultipleOf { .. } => "Input should be a multiple of {multiple_of}",
            Self::FiniteNumber { .. } => "Input should be a finite number",
            Self::TooShort { .. } => {
                "{field_type} should have at least {min_length} item{expected_plural} after validation, not {actual_length}"
            }
            Self::TooLong { .. } => {
                "{field_type} should have at most {max_length} item{expected_plural} after validation, not {actual_length}"
            }
            Self::StringType { .. } => "Input should be a valid string",
            Self::StringUnicode { .. } => {
                "Input should be a valid string, unable to parse raw data as a unicode string"
            }
            Self::StringTooShort { .. } => "String should have at least {min_length} character{expected_plural}",
            Self::StringTooLong { .. } => "String should have at most {max_length} character{expected_plural}",
            Self::StringPatternMismatch { .. } => "String should match pattern '{pattern}'",
            Self::StringNotAscii { .. } => "String should contain only ASCII characters",
            Self::Enum { .. } => "Input should be {expected}",
            Self::DictType { .. } => "Input should be a valid dictionary",
            Self::ListType { .. } => "Input should be a valid list",
            Self::TupleType { .. } => "Input should be a valid tuple",
            Self::SetType { .. } => "Input should be a valid set",
            Self::BoolType { .. } => "Input should be a valid boolean",
            Self::BoolParsing { .. } => "Input should be a valid boolean, unable to interpret input",
            Self::IntType { .. } => "Input should be a valid integer",
            Self::IntParsing { .. } => "Input should be a valid integer, unable to parse string as an integer",
            Self::IntFromFloat { .. } => "Input should be a valid integer, got a number with a fractional part",
            Self::IntParsingSize { .. } => "Unable to parse input string as an integer, exceeded maximum size",
            Self::FloatType { .. } => "Input should be a valid number",
            Self::FloatParsing { .. } => "Input should be a valid number, unable to parse string as a number",
            Self::BytesType { .. } => "Input should be a valid bytes",
            Self::BytesTooShort { .. } => "Data should have at least {min_length} byte{expected_plural}",
            Self::BytesTooLong { .. } => "Data should have at most {max_length} byte{expected_plural}",
            Self::BytesInvalidEncoding { .. } => "Data should be valid {encoding}: {encoding_error}",
            Self::ValueError { .. } => "Value error, {error}",
            Self::LiteralError { .. } => "Input should be {expected}",
            Self::DateType { .. } => "Input should be a valid date",
            Self::DateParsing { .. } => "Input should be a valid date in the format YYYY-MM-DD, {error}",
            Self::DateFromDatetimeParsing { .. } => "Input should be a valid date or datetime, {error}",
            Self::DateFromDatetimeInexact { .. } => {
                "Datetimes provided to dates should have zero time - e.g. be exact dates"
            }
            Self::TimeType { .. } => "Input should be a valid time",
            Self::TimeParsing { .. } => "Input should be in a valid time format, {error}",
            Self::DatetimeType { .. } => "Input should be a valid datetime",
            Self::DatetimeParsing { .. } => "Input should be a valid datetime, {error}",
            Self::DatetimeFromDateParsing { .. } => "Input should be a valid datetime or date, {error}",
            Self::TimezoneNaive { .. } => "Input should not have timezone info",
            Self::TimezoneAware { .. } => "Input should have timezone info",
            Self::TimeDeltaType { .. } => "Input should be a valid timedelta",
            Self::TimeDeltaParsing { .. } => "Input should be a valid timedelta, {error}",
            Self::UnionTagInvalid { .. } => {
                "Input tag '{tag}' found using {discriminator} does not match any of the expected tags: {expected_tags}"
            }
            Self::UnionTagNotFound { .. } => "Unable to extract tag using discriminator {discriminator}",
            Self::CustomError { .. } => "",
        }
    }

    /// Mirrors `message_template_json` — JSON-only template overrides.
    pub fn message_template_json(&self) -> &'static str {
        match self {
            Self::NoneRequired { .. } => "Input should be null",
            Self::ListType { .. } | Self::TupleType { .. } | Self::SetType { .. } => "Input should be a valid array",
            Self::ModelType { .. } | Self::ModelAttributesType { .. } | Self::DictType { .. } => "Input should be an object",
            Self::TimeDeltaType { .. } => "Input should be a valid duration",
            Self::TimeDeltaParsing { .. } => "Input should be a valid duration, {error}",
            _ => self.message_template_python(),
        }
    }

    pub fn type_string(&self) -> String {
        match self {
            Self::CustomError { error_type, .. } => error_type.clone(),
            _ => self.to_string(),
        }
    }

    /// Mirrors `render_message` — same placeholder substitution.
    pub fn render_message(&self, input_kind: InputKind) -> String {
        let tmpl = match input_kind {
            InputKind::Python => self.message_template_python(),
            InputKind::Json => self.message_template_json(),
        };
        match self {
            Self::JsonInvalid { error } => replace(tmpl, "error", error),
            Self::ModelType { class_name } => replace(tmpl, "class_name", class_name),
            Self::GreaterThan { gt } => replace(tmpl, "gt", &gt.to_string()),
            Self::GreaterThanEqual { ge } => replace(tmpl, "ge", &ge.to_string()),
            Self::LessThan { lt } => replace(tmpl, "lt", &lt.to_string()),
            Self::LessThanEqual { le } => replace(tmpl, "le", &le.to_string()),
            Self::MultipleOf { multiple_of } => replace(tmpl, "multiple_of", &multiple_of.to_string()),
            Self::TooShort {
                field_type,
                min_length,
                actual_length,
            } => {
                let expected_plural = plural_s(*min_length);
                tmpl.to_string()
                    .replace("{field_type}", field_type)
                    .replace("{min_length}", &min_length.to_string())
                    .replace("{expected_plural}", expected_plural)
                    .replace("{actual_length}", &actual_length.to_string())
            }
            Self::TooLong {
                field_type,
                max_length,
                actual_length,
            } => {
                let expected_plural = plural_s(*max_length);
                let actual = actual_length.map_or_else(|| "more".to_string(), |v| v.to_string());
                tmpl.to_string()
                    .replace("{field_type}", field_type)
                    .replace("{max_length}", &max_length.to_string())
                    .replace("{expected_plural}", expected_plural)
                    .replace("{actual_length}", &actual)
            }
            Self::StringTooShort { min_length } | Self::BytesTooShort { min_length } => {
                let expected_plural = plural_s(*min_length);
                replace(&replace(tmpl, "min_length", &min_length.to_string()), "expected_plural", expected_plural)
            }
            Self::StringTooLong { max_length } | Self::BytesTooLong { max_length } => {
                let expected_plural = plural_s(*max_length);
                replace(&replace(tmpl, "max_length", &max_length.to_string()), "expected_plural", expected_plural)
            }
            Self::StringPatternMismatch { pattern } => replace(tmpl, "pattern", pattern),
            Self::Enum { expected } | Self::LiteralError { expected } => replace(tmpl, "expected", expected),
            Self::BytesInvalidEncoding {
                encoding,
                encoding_error,
            } => replace(&replace(tmpl, "encoding", encoding), "encoding_error", encoding_error),
            Self::ValueError { error } => replace(tmpl, "error", error),
            Self::DateParsing { error }
            | Self::DateFromDatetimeParsing { error }
            | Self::TimeParsing { error }
            | Self::DatetimeParsing { error }
            | Self::DatetimeFromDateParsing { error } => replace(tmpl, "error", error),
            Self::TimeDeltaParsing { error } => replace(tmpl, "error", error),
            Self::UnionTagInvalid {
                discriminator,
                tag,
                expected_tags,
            } => replace(&replace(&replace(tmpl, "discriminator", discriminator), "tag", tag), "expected_tags", expected_tags),
            Self::UnionTagNotFound { discriminator } => replace(tmpl, "discriminator", discriminator),
            Self::CustomError {
                message_template,
                context,
                ..
            } => render_custom_message(message_template, context.as_ref()),
            _ => tmpl.to_string(),
        }
    }

    /// The `ctx` dict surfaced in `errors()` output — mirrors `py_dict`.
    pub fn ctx_map(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        let mut map = serde_json::Map::new();
        match self {
            Self::GreaterThan { gt } => {
                map.insert("gt".into(), number_to_json(gt));
            }
            Self::GreaterThanEqual { ge } => {
                map.insert("ge".into(), number_to_json(ge));
            }
            Self::LessThan { lt } => {
                map.insert("lt".into(), number_to_json(lt));
            }
            Self::LessThanEqual { le } => {
                map.insert("le".into(), number_to_json(le));
            }
            Self::MultipleOf { multiple_of } => {
                map.insert("multiple_of".into(), number_to_json(multiple_of));
            }
            Self::TooShort {
                field_type,
                min_length,
                actual_length,
            } => {
                map.insert("field_type".into(), serde_json::Value::String(field_type.clone()));
                map.insert("min_length".into(), (*min_length as u64).into());
                map.insert("actual_length".into(), (*actual_length as u64).into());
            }
            Self::TooLong {
                field_type,
                max_length,
                actual_length,
            } => {
                map.insert("field_type".into(), serde_json::Value::String(field_type.clone()));
                map.insert("max_length".into(), (*max_length as u64).into());
                if let Some(actual) = actual_length {
                    map.insert("actual_length".into(), (*actual as u64).into());
                }
            }
            Self::StringTooShort { min_length } | Self::BytesTooShort { min_length } => {
                map.insert("min_length".into(), (*min_length as u64).into());
            }
            Self::StringTooLong { max_length } | Self::BytesTooLong { max_length } => {
                map.insert("max_length".into(), (*max_length as u64).into());
            }
            Self::StringPatternMismatch { pattern } => {
                map.insert("pattern".into(), serde_json::Value::String(pattern.clone()));
            }
            Self::Enum { expected } | Self::LiteralError { expected } => {
                map.insert("expected".into(), serde_json::Value::String(expected.clone()));
            }
            Self::BytesInvalidEncoding {
                encoding,
                encoding_error,
            } => {
                map.insert("encoding".into(), serde_json::Value::String(encoding.clone()));
                map.insert("encoding_error".into(), serde_json::Value::String(encoding_error.clone()));
            }
            Self::ValueError { error } | Self::JsonInvalid { error } => {
                map.insert("error".into(), serde_json::Value::String(error.clone()));
            }
            Self::ModelType { class_name } => {
                map.insert("class_name".into(), serde_json::Value::String(class_name.clone()));
            }
            Self::DateParsing { error }
            | Self::DateFromDatetimeParsing { error }
            | Self::TimeParsing { error }
            | Self::DatetimeParsing { error }
            | Self::DatetimeFromDateParsing { error } => {
                map.insert("error".into(), serde_json::Value::String(error.clone()));
            }
            Self::TimeDeltaParsing { error } => {
                map.insert("error".into(), serde_json::Value::String(error.clone()));
            }
            Self::UnionTagInvalid {
                discriminator,
                tag,
                expected_tags,
            } => {
                map.insert("discriminator".into(), serde_json::Value::String(discriminator.clone()));
                map.insert("tag".into(), serde_json::Value::String(tag.clone()));
                map.insert("expected_tags".into(), serde_json::Value::String(expected_tags.clone()));
            }
            Self::UnionTagNotFound { discriminator } => {
                map.insert("discriminator".into(), serde_json::Value::String(discriminator.clone()));
            }
            Self::CustomError { context, .. } => {
                return context.as_ref().map(value_to_json_map);
            }
            _ => return None,
        }
        if map.is_empty() {
            None
        } else {
            Some(map)
        }
    }
}

fn number_to_json(n: &Number) -> serde_json::Value {
    match n {
        Number::Int(i) => (*i).into(),
        Number::BigInt(b) => serde_json::Number::from_string_unchecked(b.to_string()).into(),
        Number::Float(f) => (*f).into(),
        Number::String(s) => serde_json::Value::String(s.clone()),
    }
}

fn value_to_json_map(value: &Value) -> serde_json::Map<String, serde_json::Value> {
    let mut map = serde_json::Map::new();
    if let Value::Object(entries) = value {
        for (k, v) in entries {
            map.insert(k.clone(), crate::json::value_to_serde(v));
        }
    }
    map
}

/// Renders pydantic custom error messages: `{placeholder}` substitution from
/// the context object (mirrors `PydanticCustomError::format_message`).
fn render_custom_message(message_template: &str, context: Option<&Value>) -> String {
    let Some(Value::Object(entries)) = context else {
        return message_template.to_string();
    };
    let mut out = message_template.to_string();
    for (key, value) in entries {
        out = out.replace(&format!("{{{key}}}"), &python_repr(value));
    }
    out
}

/// A single validation failure — mirrors `ValLineError`.
#[derive(Clone, Debug)]
pub struct ValLineError {
    pub error_type: ErrorType,
    /// stored reversed; add outer items by pushing
    pub location: Location,
    pub input_value: Value,
}

impl ValLineError {
    pub fn new(error_type: ErrorType, input_value: Value) -> Self {
        Self {
            error_type,
            input_value,
            location: Location::default(),
        }
    }

    pub fn new_with_loc(error_type: ErrorType, input_value: Value, loc: LocItem) -> Self {
        Self {
            error_type,
            input_value,
            location: Location(vec![loc]),
        }
    }

    pub fn new_with_full_loc(error_type: ErrorType, input_value: Value, location: Location) -> Self {
        Self {
            error_type,
            input_value,
            location,
        }
    }

    pub fn with_outer_location(mut self, item: impl Into<LocItem>) -> Self {
        self.location.with_outer(item.into());
        self
    }

    pub fn with_type(mut self, error_type: ErrorType) -> Self {
        self.error_type = error_type;
        self
    }
}

/// Mirrors `ValError` (minus `InternalErr`, which cannot occur without Python).
#[derive(Clone, Debug)]
pub enum ValError {
    LineErrors(Vec<ValLineError>),
    Omit,
    UseDefault,
}

impl ValError {
    pub fn new(error_type: ErrorType, input: &Value) -> Self {
        ValError::LineErrors(vec![ValLineError::new(error_type, input.clone())])
    }

    pub fn new_with_loc(error_type: ErrorType, input: &Value, loc: impl Into<LocItem>) -> Self {
        ValError::LineErrors(vec![ValLineError::new_with_loc(error_type, input.clone(), loc.into())])
    }

    pub fn with_outer_location(self, item: impl Into<LocItem>) -> Self {
        let loc_item: LocItem = item.into();
        match self {
            ValError::LineErrors(mut lines) => {
                for line in &mut lines {
                    line.location.with_outer(loc_item.clone());
                }
                ValError::LineErrors(lines)
            }
            other => other,
        }
    }
}

impl From<Vec<ValLineError>> for ValError {
    fn from(lines: Vec<ValLineError>) -> Self {
        ValError::LineErrors(lines)
    }
}

/// The public validation error — the kernel's stand-in for the
/// `ValidationError` pyclass, with identical `errors()` and `Display` output.
#[derive(Clone, Debug)]
pub struct ValidationError {
    pub title: String,
    pub line_errors: Vec<ValLineError>,
    pub input_kind: InputKind,
}

/// Default URL prefix used by `errors()` — pydantic passes its own versioned
/// prefix; consumers can override via `errors_with_url_prefix`.
pub const DEFAULT_ERROR_URL_PREFIX: &str = "https://errors.pydantic.dev/2/v/";

#[derive(Clone, Debug, Serialize)]
pub struct ErrorDetail {
    #[serde(rename = "type")]
    pub r#type: String,
    pub loc: Vec<LocItem>,
    pub msg: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ctx: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl ValidationError {
    pub fn new(title: impl Into<String>, line_errors: Vec<ValLineError>, input_kind: InputKind) -> Self {
        Self {
            title: title.into(),
            line_errors,
            input_kind,
        }
    }

    /// Mirrors `ValidationError.errors()` (include_url/include_context/include_input
    /// default to true, like pydantic's defaults).
    pub fn errors(&self) -> Vec<ErrorDetail> {
        self.errors_impl(true, true, true, DEFAULT_ERROR_URL_PREFIX)
    }

    pub fn errors_impl(
        &self,
        include_context: bool,
        include_input: bool,
        include_url: bool,
        url_prefix: &str,
    ) -> Vec<ErrorDetail> {
        self.line_errors
            .iter()
            .map(|line| {
                let is_custom = matches!(line.error_type, ErrorType::CustomError { .. });
                ErrorDetail {
                    r#type: line.error_type.type_string(),
                    loc: line.location.to_vec(),
                    msg: line.error_type.render_message(self.input_kind),
                    input: include_input.then(|| line.input_value.clone()),
                    ctx: if include_context {
                        line.error_type.ctx_map()
                    } else {
                        None
                    },
                    url: if include_url && !is_custom {
                        Some(format!("{}{}", url_prefix, line.error_type.type_string()))
                    } else {
                        None
                    },
                }
            })
            .collect()
    }

    /// Mirrors `ValidationError.__str__` / `display()`.
    pub fn display_string(&self) -> String {
        let mut output = format!(
            "{} validation error{} for {}\n",
            self.line_errors.len(),
            if self.line_errors.len() == 1 { "" } else { "s" },
            self.title
        );
        for (i, line) in self.line_errors.iter().enumerate() {
            output.push_str(&line.location.to_string());
            output.push_str("\n  ");
            output.push_str(&line.error_type.render_message(self.input_kind));
            output.push_str(&format!(" [type={}", line.error_type.type_string()));
            output.push_str(&format!(
                ", input_value={}, input_type={}]",
                truncate_repr(&python_repr(&line.input_value), 50),
                line.input_value.type_name(),
            ));
            if i < self.line_errors.len() - 1 {
                output.push('\n');
            }
        }
        output
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.display_string())
    }
}

impl std::error::Error for ValidationError {}
