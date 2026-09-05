//! Ports of `src/validators/json.rs`, `json_or_python.rs` and `lax_or_strict.rs`.

use std::sync::Arc;

use crate::error::{ErrorType, InputKind, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::Validator;

/// Mirror of `JsonValidator`: parse the input string/bytes as JSON, then
/// validate the parsed value with the inner validator. Inner errors use the
/// JSON message templates (as upstream, where the parsed value is validated
/// via the jiter `Input` impl).
#[derive(Debug)]
pub struct JsonValidator {
    pub schema: Arc<super::KValidator>,
}

impl Validator for JsonValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let json_str = match input {
            Value::Str(s) => s.as_str(),
            Value::Bytes(b) => std::str::from_utf8(b)
                .map_err(|_| ValError::new(ErrorType::JsonInvalid {
                    error: "invalid utf-8".to_string(),
                }, input))?,
            _ => return Err(ValError::new(ErrorType::JsonType, input)),
        };

        let parsed = crate::json::parse_json(json_str.as_bytes())
            .map_err(|error| ValError::new(ErrorType::JsonInvalid { error }, input))?;

        // inner validation always uses JSON templates (mirrors the jiter path)
        let old_kind = state.input_kind;
        state.input_kind = InputKind::Json;
        let result = self.schema.validate(&parsed, state);
        state.input_kind = old_kind;
        result
    }

    fn get_name(&self) -> &str {
        "json"
    }
}

/// Mirror of `JsonOrPythonValidator`: the `json` branch applies to JSON input,
/// the `python` branch to native (kernel `Value`) input.
#[derive(Debug)]
pub struct JsonOrPythonValidator {
    pub json_schema: Arc<super::KValidator>,
    pub python_schema: Arc<super::KValidator>,
}

impl Validator for JsonOrPythonValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        match state.input_kind {
            InputKind::Json => self.json_schema.validate(input, state),
            InputKind::Python => self.python_schema.validate(input, state),
        }
    }

    fn get_name(&self) -> &str {
        "json-or-python"
    }
}

/// Mirror of `LaxOrStrictValidator`.
#[derive(Debug)]
pub struct LaxOrStrictValidator {
    pub lax_schema: Arc<super::KValidator>,
    pub strict_schema: Arc<super::KValidator>,
}

impl Validator for LaxOrStrictValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        if state.strict_or(false) {
            self.strict_schema.validate(input, state)
        } else {
            self.lax_schema.validate(input, state)
        }
    }

    fn get_name(&self) -> &str {
        "lax-or-strict"
    }
}
