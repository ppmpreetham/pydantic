//! Port of `src/validators/int.rs`.

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::{Int, Value};

use super::{Validator, coerce_int, int_constraint};

#[derive(Debug)]
pub struct IntValidator {
    pub strict: bool,
}

impl Validator for IntValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let i = coerce_int(input, strict, state)?.unpack(state);
        Ok(Value::Int(i))
    }

    fn get_name(&self) -> &str {
        "int"
    }
}

/// Mirror of `ConstrainedIntValidator`.
#[derive(Debug)]
pub struct ConstrainedIntValidator {
    pub strict: bool,
    pub multiple_of: Option<Int>,
    pub le: Option<Int>,
    pub lt: Option<Int>,
    pub ge: Option<Int>,
    pub gt: Option<Int>,
}

impl Validator for ConstrainedIntValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let int_value = coerce_int(input, strict, state)?.unpack(state);

        if let Some(multiple_of) = &self.multiple_of
            && !int_value.rem_is_zero(multiple_of)
        {
            return Err(ValError::new(
                ErrorType::MultipleOf {
                    multiple_of: multiple_of.clone().into(),
                },
                input,
            ));
        }
        if let Some(le) = &self.le
            && int_value.cmp_to(le) != std::cmp::Ordering::Less
            && int_value.cmp_to(le) != std::cmp::Ordering::Equal
        {
            return Err(ValError::new(
                ErrorType::LessThanEqual { le: le.clone().into() },
                input,
            ));
        }
        if let Some(lt) = &self.lt
            && int_value.cmp_to(lt) != std::cmp::Ordering::Less
        {
            return Err(ValError::new(ErrorType::LessThan { lt: lt.clone().into() }, input));
        }
        if let Some(ge) = &self.ge
            && int_value.cmp_to(ge) == std::cmp::Ordering::Less
        {
            return Err(ValError::new(
                ErrorType::GreaterThanEqual { ge: ge.clone().into() },
                input,
            ));
        }
        if let Some(gt) = &self.gt
            && (int_value.cmp_to(gt) == std::cmp::Ordering::Less
                || int_value.cmp_to(gt) == std::cmp::Ordering::Equal)
        {
            return Err(ValError::new(ErrorType::GreaterThan { gt: gt.clone().into() }, input));
        }

        Ok(Value::Int(int_value))
    }

    fn get_name(&self) -> &str {
        "constrained-int"
    }
}

/// The four comparison constraints plus multiple_of.
pub type IntConstraints = (Option<Int>, Option<Int>, Option<Int>, Option<Int>, Option<Int>);

pub fn is_constrained(
    multiple_of: &Option<crate::value::Value>,
    le: &Option<crate::value::Value>,
    lt: &Option<crate::value::Value>,
    ge: &Option<crate::value::Value>,
    gt: &Option<crate::value::Value>,
) -> Option<IntConstraints> {
    if multiple_of.is_some() || le.is_some() || lt.is_some() || ge.is_some() || gt.is_some() {
        Some((
            multiple_of.as_ref().and_then(int_constraint),
            le.as_ref().and_then(int_constraint),
            lt.as_ref().and_then(int_constraint),
            ge.as_ref().and_then(int_constraint),
            gt.as_ref().and_then(int_constraint),
        ))
    } else {
        None
    }
}
