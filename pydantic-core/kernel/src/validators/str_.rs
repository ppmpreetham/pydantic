//! Port of `src/validators/string.rs`.

use regex::Regex;

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::{Validator, coerce_str};

#[derive(Debug)]
pub struct StrValidator {
    pub strict: bool,
    pub coerce_numbers_to_str: bool,
}

impl Validator for StrValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let s = coerce_str(input, strict, self.coerce_numbers_to_str, state)?;
        Ok(Value::Str(s.unpack(state).into_owned()))
    }

    fn get_name(&self) -> &str {
        "str"
    }
}

/// Mirror of `StrConstrainedValidator`.
#[derive(Debug)]
pub struct StrConstrainedValidator {
    pub strict: bool,
    pub pattern: Option<Regex>,
    pub max_length: Option<usize>,
    pub min_length: Option<usize>,
    pub strip_whitespace: bool,
    pub to_lower: bool,
    pub to_upper: bool,
    pub coerce_numbers_to_str: bool,
    pub ascii_only: bool,
}

impl Validator for StrConstrainedValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let s = coerce_str(input, strict, self.coerce_numbers_to_str, state)?.unpack(state);

        let mut s: String = s.into_owned();
        if self.strip_whitespace {
            s = s.trim().to_string();
        }
        if self.to_upper {
            s = s.to_uppercase();
        } else if self.to_lower {
            s = s.to_lowercase();
        }

        // mirror: length only computed when a length constraint exists, counted in chars
        let str_len: Option<usize> = if self.min_length.is_some() | self.max_length.is_some() {
            Some(s.chars().count())
        } else {
            None
        };

        if let Some(min_length) = self.min_length
            && str_len.unwrap() < min_length
        {
            return Err(ValError::new(
                ErrorType::StringTooShort { min_length },
                input,
            ));
        }
        if let Some(max_length) = self.max_length
            && str_len.unwrap() > max_length
        {
            return Err(ValError::new(
                ErrorType::StringTooLong { max_length },
                input,
            ));
        }
        if let Some(pattern) = &self.pattern
            && !pattern.is_match(&s)
        {
            return Err(ValError::new(
                ErrorType::StringPatternMismatch {
                    pattern: pattern.as_str().to_string(),
                },
                input,
            ));
        }
        if self.ascii_only && !s.is_ascii() {
            return Err(ValError::new(ErrorType::StringNotAscii, input));
        }

        Ok(Value::Str(s))
    }

    fn get_name(&self) -> &str {
        "constrained-str"
    }
}

/// Decide whether a `str` schema needs the constrained validator, mirroring
/// `string.rs::build`.
pub fn is_constrained(
    pattern: &Option<String>,
    min_length: &Option<usize>,
    max_length: &Option<usize>,
    strip_whitespace: bool,
    to_upper: bool,
    to_lower: bool,
    ascii_only: bool,
) -> bool {
    pattern.is_some() || min_length.is_some() || max_length.is_some() || strip_whitespace || to_upper || to_lower || ascii_only
}
