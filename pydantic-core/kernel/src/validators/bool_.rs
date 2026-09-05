//! Ports of `src/validators/bool.rs` and `src/validators/none.rs`.

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::{Validator, coerce_bool};

#[derive(Debug)]
pub struct BoolValidator {
    pub strict: bool,
}

impl Validator for BoolValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let b = coerce_bool(input, strict, state)?.unpack(state);
        Ok(Value::Bool(b))
    }

    fn get_name(&self) -> &str {
        "bool"
    }
}

/// Mirror of `NoneValidator`.
#[derive(Debug)]
pub struct NoneValidator;

impl Validator for NoneValidator {
    fn validate(&self, input: &Value, _state: &mut ValidationState) -> ValResult<Value> {
        match input {
            Value::Null => Ok(Value::Null),
            _ => Err(ValError::new(ErrorType::NoneRequired, input)),
        }
    }

    fn get_name(&self) -> &str {
        "none"
    }
}
