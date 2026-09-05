//! Ports of `src/validators/with_default.rs` and `src/validators/nullable.rs`.

use std::sync::Arc;

use crate::error::{ValError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::Validator;

/// Mirror of `WithDefaultValidator`.
#[derive(Debug)]
pub struct WithDefaultValidator {
    pub validator: Option<Arc<super::KValidator>>,
    pub default: Value,
    pub validate_default: bool,
    pub omit_on_error: bool,
}

impl WithDefaultValidator {
    pub fn has_default(&self) -> bool {
        true
    }
}

impl Validator for WithDefaultValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        match &self.validator {
            Some(validator) => {
                let result = validator.validate(input, state);
                if self.omit_on_error && result.is_err() {
                    return Err(ValError::Omit);
                }
                result
            }
            None => Ok(self.default.clone()),
        }
    }

    fn default_value(&self, state: &mut ValidationState) -> ValResult<Option<Value>> {
        if self.validate_default
            && let Some(validator) = &self.validator
        {
            return validator.validate(&self.default, state).map(Some);
        }
        Ok(Some(self.default.clone()))
    }

    fn get_name(&self) -> &str {
        "default"
    }
}

/// Mirror of `NullableValidator`.
#[derive(Debug)]
pub struct NullableValidator {
    pub schema: Arc<super::KValidator>,
}

impl Validator for NullableValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        if matches!(input, Value::Null) {
            return Ok(Value::Null);
        }
        self.schema.validate(input, state)
    }

    fn get_name(&self) -> &str {
        "nullable"
    }
}
