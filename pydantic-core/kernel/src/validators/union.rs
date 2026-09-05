//! Port of `src/validators/union.rs` — including the exact smart-union
//! scoring (fields_set_count primary, exactness tie-breaker).

use crate::error::{ValError, ValLineError, ValResult};
use crate::state::{Exactness, ValidationState};
use crate::value::Value;

use super::Validator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnionMode {
    Smart,
    LeftToRight,
}

#[derive(Debug)]
pub struct UnionValidator {
    pub mode: UnionMode,
    pub choices: Vec<(super::VRef, Option<String>)>,
    pub name: String,
}

impl Validator for UnionValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        match self.mode {
            UnionMode::Smart => self.validate_smart(input, state),
            UnionMode::LeftToRight => self.validate_left_to_right(input, state),
        }
    }

    fn get_name(&self) -> &str {
        &self.name
    }
}

impl UnionValidator {
    /// Faithful port of `UnionValidator::validate_smart`.
    fn validate_smart(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let old_exactness = state.exactness;
        let old_fields_set_count = state.fields_set_count;

        let mut errors: Vec<ValLineError> = Vec::new();
        let mut should_omit = false;

        let mut best_match: Option<(Value, Exactness, Option<usize>)> = None;

        for (choice, label) in &self.choices {
            state.exactness = Some(Exactness::Exact);
            state.fields_set_count = None;
            let result = choice.validate(input, state);
            match result {
                Ok(new_success) => match (state.exactness, state.fields_set_count) {
                    (Some(Exactness::Exact), None) => {
                        // exact match with no fields set data, return immediately
                        state.exactness = old_exactness;
                        state.fields_set_count = old_fields_set_count;
                        return Ok(new_success);
                    }
                    _ => {
                        let new_exactness = state.exactness.unwrap_or(Exactness::Lax);
                        let new_fields_set_count = state.fields_set_count;

                        // fields_set_count is the primary metric (higher wins);
                        // exactness breaks ties (see union.rs upstream)
                        let new_success_is_best_match =
                            best_match
                                .as_ref()
                                .is_none_or(|(_, cur_exactness, cur_fields_set_count)| {
                                    match (*cur_fields_set_count, new_fields_set_count) {
                                        (Some(cur), Some(new)) if cur != new => cur < new,
                                        _ => *cur_exactness < new_exactness,
                                    }
                                });

                        if new_success_is_best_match {
                            best_match = Some((new_success, new_exactness, new_fields_set_count));
                        }
                    }
                },
                Err(ValError::Omit) => {
                    if best_match.is_none() {
                        should_omit = true;
                    }
                }
                Err(ValError::LineErrors(line_errors)) => {
                    // if we don't yet know this validation will succeed, record the error
                    if best_match.is_none() {
                        let case_label = label.as_deref().unwrap_or(choice.get_name()).to_string();
                        for err in line_errors {
                            errors.push(err.with_outer_location(case_label.as_str()));
                        }
                    }
                }
                Err(err) => return Err(err),
            }
        }

        // restore previous validation state to prepare for any future validations
        state.exactness = old_exactness;
        state.fields_set_count = old_fields_set_count;

        if let Some((best_match_value, exactness, fields_set_count)) = best_match {
            state.floor_exactness(exactness);
            if let Some(count) = fields_set_count {
                state.add_fields_set(count);
            }
            return Ok(best_match_value);
        }
        // if there were no successful matches, but there was at least one omit, return omit instead of errors
        if should_omit {
            return Err(ValError::Omit);
        }
        Err(ValError::LineErrors(errors))
    }

    /// Faithful port of `UnionValidator::validate_left_to_right`.
    fn validate_left_to_right(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let mut errors: Vec<ValLineError> = Vec::new();

        for (validator, label) in &self.choices {
            match validator.validate(input, state) {
                Err(ValError::LineErrors(line_errors)) => {
                    let case_label = label.as_deref().unwrap_or(validator.get_name()).to_string();
                    for err in line_errors {
                        errors.push(err.with_outer_location(case_label.as_str()));
                    }
                }
                otherwise => return otherwise,
            }
        }

        Err(ValError::LineErrors(errors))
    }
}
