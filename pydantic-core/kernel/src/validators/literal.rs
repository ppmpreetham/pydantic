//! Ports of `src/validators/literal.rs` and `src/validators/enum_.rs`.

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::{Int, Value, python_repr};

use super::Validator;

/// Port of `expected_repr`: `a`, `a or b`, `a, b or c`.
pub fn expected_repr(reprs: &[String]) -> String {
    let (last, rest) = reprs.split_last().expect("at least one literal");
    let mut out = String::new();
    for (i, arg) in rest.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(arg);
    }
    if !rest.is_empty() {
        out.push_str(" or ");
    }
    out.push_str(last);
    out
}

/// Mirror of `LiteralValidator` with the specialized lookups for bools, ints
/// and strings (the types JSON can express).
#[derive(Debug)]
pub struct LiteralValidator {
    expected_bool: Vec<bool>,
    expected_int: Vec<i64>,
    expected_str: Vec<String>,
    expected_repr: String,
}

impl LiteralValidator {
    pub fn new(expected: &[Value]) -> Self {
        let mut expected_bool = Vec::new();
        let mut expected_int = Vec::new();
        let mut expected_str = Vec::new();
        let reprs: Vec<String> = expected.iter().map(python_repr).collect();
        for value in expected {
            match value {
                Value::Bool(b) => expected_bool.push(*b),
                Value::Int(i) => {
                    if let Some(i64_value) = i.as_i64() {
                        expected_int.push(i64_value);
                    }
                }
                Value::Str(s) => expected_str.push(s.clone()),
                _ => {}
            }
        }
        Self {
            expected_bool,
            expected_int,
            expected_str,
            expected_repr: expected_repr(&reprs),
        }
    }
}

impl Validator for LiteralValidator {
    fn validate(&self, input: &Value, _state: &mut ValidationState) -> ValResult<Value> {
        let matched = match input {
            Value::Bool(b) => self.expected_bool.contains(b),
            Value::Int(i) => match i {
                Int::I64(i) => self.expected_int.contains(i),
                Int::Big(_) => false,
            },
            Value::Str(s) => self.expected_str.contains(s),
            _ => false,
        };
        if matched {
            Ok(input.clone())
        } else {
            Err(ValError::new(
                ErrorType::LiteralError {
                    expected: self.expected_repr.clone(),
                },
                input,
            ))
        }
    }

    fn get_name(&self) -> &str {
        "literal"
    }
}

/// Mirror of `EnumValidator` over member values.
#[derive(Debug)]
pub struct EnumValidator {
    members: Vec<Value>,
    expected_repr: String,
}

impl EnumValidator {
    pub fn new(members: Vec<Value>) -> Self {
        let reprs: Vec<String> = members.iter().map(python_repr).collect();
        Self {
            members,
            expected_repr: expected_repr(&reprs),
        }
    }
}

impl Validator for EnumValidator {
    fn validate(&self, input: &Value, _state: &mut ValidationState) -> ValResult<Value> {
        let matched = match input {
            Value::Bool(b) => self.members.iter().any(|m| matches!(m, Value::Bool(mb) if mb == b)),
            Value::Int(i) => self
                .members
                .iter()
                .any(|m| matches!(m, Value::Int(mi) if mi.cmp_to(i) == std::cmp::Ordering::Equal)),
            Value::Str(s) => self.members.iter().any(|m| matches!(m, Value::Str(ms) if ms == s)),
            _ => false,
        };
        if matched {
            // mirror: the enum member (its value) is the output
            let member = self
                .members
                .iter()
                .find(|m| match (m, input) {
                    (Value::Bool(mb), Value::Bool(ib)) => mb == ib,
                    (Value::Int(mi), Value::Int(ii)) => mi.cmp_to(ii) == std::cmp::Ordering::Equal,
                    (Value::Str(ms), Value::Str(is)) => ms == is,
                    _ => false,
                })
                .expect("matched member must exist");
            Ok(member.clone())
        } else {
            Err(ValError::new(
                ErrorType::Enum {
                    expected: self.expected_repr.clone(),
                },
                input,
            ))
        }
    }

    fn get_name(&self) -> &str {
        "enum"
    }
}
