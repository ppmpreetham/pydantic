//! Port of `src/validators/float.rs`.

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::{Validator, coerce_float, float_constraint};

#[derive(Debug)]
pub struct FloatValidator {
    pub strict: bool,
    pub allow_inf_nan: bool,
}

impl Validator for FloatValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let f = coerce_float(input, strict, state)?.unpack(state);
        if !self.allow_inf_nan && !f.is_finite() {
            return Err(ValError::new(ErrorType::FiniteNumber, input));
        }
        Ok(Value::Float(f))
    }

    fn get_name(&self) -> &str {
        "float"
    }
}

/// Mirror of `ConstrainedFloatValidator`.
#[derive(Debug)]
pub struct ConstrainedFloatValidator {
    pub strict: bool,
    pub allow_inf_nan: bool,
    pub multiple_of: Option<f64>,
    pub le: Option<f64>,
    pub lt: Option<f64>,
    pub ge: Option<f64>,
    pub gt: Option<f64>,
}

impl Validator for ConstrainedFloatValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let f = coerce_float(input, strict, state)?.unpack(state);

        if !self.allow_inf_nan && !f.is_finite() {
            return Err(ValError::new(ErrorType::FiniteNumber, input));
        }
        if let Some(multiple_of) = self.multiple_of
            && f % multiple_of != 0.0
        {
            return Err(ValError::new(
                ErrorType::MultipleOf {
                    multiple_of: multiple_of.into(),
                },
                input,
            ));
        }
        if let Some(le) = self.le
            && f > le
        {
            return Err(ValError::new(ErrorType::LessThanEqual { le: le.into() }, input));
        }
        if let Some(lt) = self.lt
            && f >= lt
        {
            return Err(ValError::new(ErrorType::LessThan { lt: lt.into() }, input));
        }
        if let Some(ge) = self.ge
            && f < ge
        {
            return Err(ValError::new(ErrorType::GreaterThanEqual { ge: ge.into() }, input));
        }
        if let Some(gt) = self.gt
            && f <= gt
        {
            return Err(ValError::new(ErrorType::GreaterThan { gt: gt.into() }, input));
        }

        Ok(Value::Float(f))
    }

    fn get_name(&self) -> &str {
        "constrained-float"
    }
}

/// The four comparison constraints plus multiple_of.
pub type FloatConstraints = (Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>);

pub fn is_constrained(
    multiple_of: &Option<crate::value::Value>,
    le: &Option<crate::value::Value>,
    lt: &Option<crate::value::Value>,
    ge: &Option<crate::value::Value>,
    gt: &Option<crate::value::Value>,
) -> Option<FloatConstraints> {
    if multiple_of.is_some() || le.is_some() || lt.is_some() || ge.is_some() || gt.is_some() {
        Some((
            multiple_of.as_ref().and_then(float_constraint),
            le.as_ref().and_then(float_constraint),
            lt.as_ref().and_then(float_constraint),
            ge.as_ref().and_then(float_constraint),
            gt.as_ref().and_then(float_constraint),
        ))
    } else {
        None
    }
}
