//! Port of `src/validators/list.rs` (and `set.rs`).

use std::sync::Arc;

use crate::error::{ErrorType, ValError, ValLineError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::Validator;

/// Mirror of the `length_check!` macro.
pub(crate) fn length_check(
    input: &Value,
    field_type: &str,
    min_length: Option<usize>,
    max_length: Option<usize>,
    actual_length: usize,
) -> ValResult<()> {
    if let Some(min_length) = min_length
        && actual_length < min_length
    {
        return Err(ValError::new(
            ErrorType::TooShort {
                field_type: field_type.to_string(),
                min_length,
                actual_length,
            },
            input,
        ));
    }
    if let Some(max_length) = max_length
        && actual_length > max_length
    {
        return Err(ValError::new(
            ErrorType::TooLong {
                field_type: field_type.to_string(),
                max_length,
                actual_length: Some(actual_length),
            },
            input,
        ));
    }
    Ok(())
}

#[derive(Debug)]
pub struct ListValidator {
    pub strict: bool,
    pub items_validator: Option<Arc<super::KValidator>>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
}

impl Validator for ListValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let _ = state.strict_or(self.strict);
        let items = match input {
            Value::Array(items) => items,
            _ => return Err(ValError::new(ErrorType::ListType, input)),
        };

        let mut output = Vec::with_capacity(items.len());
        let mut errors: Vec<ValLineError> = Vec::new();

        if let Some(items_validator) = &self.items_validator {
            for (index, item) in items.iter().enumerate() {
                match items_validator.validate(item, state) {
                    Ok(value) => output.push(value),
                    Err(ValError::LineErrors(line_errors)) => {
                        for err in line_errors {
                            errors.push(err.with_outer_location(index as i64));
                        }
                    }
                    Err(ValError::Omit) => {}
                    Err(err) => return Err(err),
                }
            }
        } else {
            output.extend(items.iter().cloned());
        }

        if errors.is_empty() {
            length_check(input, "List", self.min_length, self.max_length, output.len())?;
            Ok(Value::Array(output))
        } else {
            Err(ValError::LineErrors(errors))
        }
    }

    fn get_name(&self) -> &str {
        "list"
    }
}

/// Mirror of `SetValidator`. JSON has no set type; a list input is accepted
/// (mirroring the JSON path) and the output is de-duplicated preserving first
/// occurrence order.
#[derive(Debug)]
pub struct SetValidator {
    pub strict: bool,
    pub items_validator: Option<Arc<super::KValidator>>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
}

impl Validator for SetValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let _ = state.strict_or(self.strict);
        let items = match input {
            Value::Array(items) => items,
            _ => return Err(ValError::new(ErrorType::SetType, input)),
        };

        let mut output = Vec::with_capacity(items.len());
        let mut errors: Vec<ValLineError> = Vec::new();

        if let Some(items_validator) = &self.items_validator {
            for (index, item) in items.iter().enumerate() {
                match items_validator.validate(item, state) {
                    Ok(value) => output.push(value),
                    Err(ValError::LineErrors(line_errors)) => {
                        for err in line_errors {
                            errors.push(err.with_outer_location(index as i64));
                        }
                    }
                    Err(ValError::Omit) => {}
                    Err(err) => return Err(err),
                }
            }
        } else {
            output.extend(items.iter().cloned());
        }

        if errors.is_empty() {
            length_check(input, "Set", self.min_length, self.max_length, output.len())?;
            // de-duplicate, preserving first occurrence
            let mut deduped = Vec::with_capacity(output.len());
            for value in output {
                if !deduped.contains(&value) {
                    deduped.push(value);
                }
            }
            Ok(Value::Array(deduped))
        } else {
            Err(ValError::LineErrors(errors))
        }
    }

    fn get_name(&self) -> &str {
        "set"
    }
}
