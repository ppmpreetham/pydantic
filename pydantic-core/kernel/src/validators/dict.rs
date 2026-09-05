//! Port of `src/validators/dict.rs`.

use std::sync::Arc;

use crate::error::{ErrorType, ValError, ValLineError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::Validator;

#[derive(Debug)]
pub struct DictValidator {
    pub strict: bool,
    pub key_validator: Option<Arc<super::KValidator>>,
    pub value_validator: Option<Arc<super::KValidator>>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    pub fail_fast: bool,
}

impl Validator for DictValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let _ = state.strict_or(self.strict);
        let entries = match input {
            Value::Object(entries) => entries,
            _ => return Err(ValError::new(ErrorType::DictType, input)),
        };

        let mut output: Vec<(String, Value)> = Vec::with_capacity(entries.len());
        let mut errors: Vec<ValLineError> = Vec::new();

        for (key, value) in entries {
            let output_key = if let Some(key_validator) = &self.key_validator {
                match key_validator.validate(&Value::Str(key.clone()), state) {
                    Ok(Value::Str(s)) => Some(s),
                    Ok(other) => Some(crate::json::scalar_key(&other)),
                    Err(ValError::LineErrors(line_errors)) => {
                        for err in line_errors {
                            // mirror: "[key]" outer, then the key itself
                            errors.push(
                                err.with_outer_location("[key]")
                                    .with_outer_location(key.as_str()),
                            );
                        }
                        None
                    }
                    Err(ValError::Omit) => None,
                    Err(err) => return Err(err),
                }
            } else {
                Some(key.clone())
            };

            if self.fail_fast && !errors.is_empty() {
                break;
            }

            let output_value = if let Some(value_validator) = &self.value_validator {
                match value_validator.validate(value, state) {
                    Ok(value) => Some(value),
                    Err(ValError::LineErrors(line_errors)) => {
                        for err in line_errors {
                            errors.push(err.with_outer_location(key.as_str()));
                        }
                        None
                    }
                    Err(ValError::Omit) => None,
                    Err(err) => return Err(err),
                }
            } else {
                Some(value.clone())
            };

            if self.fail_fast && !errors.is_empty() {
                break;
            }

            if let (Some(k), Some(v)) = (output_key, output_value) {
                output.push((k, v));
            }
        }

        if errors.is_empty() {
            super::list::length_check(input, "Dictionary", self.min_length, self.max_length, output.len())?;
            Ok(Value::Object(output))
        } else {
            Err(ValError::LineErrors(errors))
        }
    }

    fn get_name(&self) -> &str {
        "dict"
    }
}
