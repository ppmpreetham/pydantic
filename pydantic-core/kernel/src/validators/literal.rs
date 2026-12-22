//! Ports of `src/validators/literal.rs` and `src/validators/enum_.rs`.

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::{Int, Value, python_repr};

use num_traits::FromPrimitive;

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

/// Python `==` between an enum member's value and an input, which pydantic's enum lookup uses:
/// a bool or a float also equals an int of the same value (`True == 1`, `1.0 == 1`).
fn python_equal(member: &Value, input: &Value) -> bool {
    match (member, input) {
        (Value::Str(member), Value::Str(input)) => member == input,
        (Value::Float(member), Value::Float(input)) => member == input,
        (Value::Float(float), other) | (other, Value::Float(float)) => {
            integer(other).is_some_and(|int| float_equals_int(*float, &int))
        }
        (member, input) => match (integer(member), integer(input)) {
            (Some(member), Some(input)) => member.cmp_to(&input).is_eq(),
            _ => false,
        },
    }
}

/// A bool or an int as the integer Python compares it as.
fn integer(value: &Value) -> Option<Int> {
    match value {
        Value::Bool(flag) => Some(Int::I64(i64::from(*flag))),
        Value::Int(int) => Some(int.clone()),
        _ => None,
    }
}

/// Exact, like Python: a float equals an int only when it is integral and has the same value.
fn float_equals_int(float: f64, int: &Int) -> bool {
    float.fract() == 0.0 && num_bigint::BigInt::from_f64(float).is_some_and(|whole| whole == int.as_bigint())
}

impl Validator for EnumValidator {
    fn validate(&self, input: &Value, _state: &mut ValidationState) -> ValResult<Value> {
        // mirror: the first member equal to the input (its value) is the output
        if let Some(member) = self.members.iter().find(|member| python_equal(member, input)) {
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
