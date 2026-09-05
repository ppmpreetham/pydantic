//! Ports of `src/validators/{date,time,datetime,timedelta}.rs` built on
//! `speedate` — the same parser the parent crate uses.

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::{Exactness, ValidationMatch, ValidationState};
use crate::value::Value;

use super::Validator;

/// Shared temporal coercion: string inputs parse via speedate (strict on the
/// JSON path, lax on the Python path), existing values are exact.
fn parse_temporal<T, F, G>(
    input: &Value,
    state: &ValidationState,
    type_error: ErrorType,
    parse_error: impl Fn(String) -> ErrorType,
    from_str: F,
    from_value: G,
) -> ValResult<ValidationMatch<T>>
where
    F: Fn(&str) -> Result<T, String>,
    G: Fn(&Value) -> Option<T>,
{
    match input {
        Value::Str(s) => match from_str(s) {
            Ok(v) => {
                let exactness = match state.input_kind {
                    crate::error::InputKind::Json => Exactness::Strict,
                    crate::error::InputKind::Python => Exactness::Lax,
                };
                Ok(ValidationMatch { value: v, exactness })
            }
            Err(error) => Err(ValError::new(parse_error(error), input)),
        },
        _ => match from_value(input) {
            Some(v) => Ok(ValidationMatch::exact(v)),
            None => Err(ValError::new(type_error, input)),
        },
    }
}

macro_rules! temporal_validator {
    ($name:ident, $variant:ident, $ty:ty, $type_error:expr, $parse_error:ident, $name_str:literal) => {
        #[derive(Debug)]
        pub struct $name {
            pub strict: bool,
        }

        impl Validator for $name {
            fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
                let _ = state.strict_or(self.strict);
                let m = parse_temporal(
                    input,
                    state,
                    $type_error,
                    |error| ErrorType::$parse_error { error },
                    |s| <$ty>::parse_str(s).map_err(|e| e.to_string()),
                    |v| match v {
                        Value::$variant(t) => Some(t.clone()),
                        _ => None,
                    },
                )?;
                Ok(Value::$variant(m.unpack(state)))
            }

            fn get_name(&self) -> &str {
                $name_str
            }
        }
    };
}

temporal_validator!(TimeValidator, Time, speedate::Time, ErrorType::TimeType, TimeParsing, "time");
temporal_validator!(
    TimeDeltaValidator,
    Duration,
    speedate::Duration,
    ErrorType::TimeDeltaType,
    TimeDeltaParsing,
    "timedelta"
);

/// Port of `date.rs`: on a lax parse failure, retry as datetime and retype
/// parse errors to `DateFromDatetimeParsing` (midnight datetimes are accepted
/// as exact dates).
#[derive(Debug)]
pub struct DateValidator {
    pub strict: bool,
}

impl Validator for DateValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let Value::Str(s) = input else {
            if let Value::Date(d) = input {
                return Ok(Value::Date(d.clone()));
            }
            return Err(ValError::new(ErrorType::DateType, input));
        };
        match speedate::Date::parse_str(s) {
            Ok(d) => {
                floor_temporal_exactness(state);
                Ok(Value::Date(d))
            }
            Err(date_err) => {
                if state.strict_or(self.strict) {
                    return Err(ValError::new(
                        ErrorType::DateParsing {
                            error: date_err.to_string(),
                        },
                        input,
                    ));
                }
                state.floor_exactness(Exactness::Lax);
                // date_from_datetime: try parsing as a datetime instead
                match speedate::DateTime::parse_str(s) {
                    Ok(dt) => {
                        let t = &dt.time;
                        if t.hour == 0 && t.minute == 0 && t.second == 0 && t.microsecond == 0 {
                            Ok(Value::Date(dt.date))
                        } else {
                            Err(ValError::new(ErrorType::DateFromDatetimeInexact, input))
                        }
                    }
                    Err(dt_err) => Err(ValError::new(
                        ErrorType::DateFromDatetimeParsing {
                            error: dt_err.to_string(),
                        },
                        input,
                    )),
                }
            }
        }
    }

    fn get_name(&self) -> &str {
        "date"
    }
}

/// Port of `datetime.rs`: on a lax parse failure, retry as date (midnight)
/// and retype parse errors to `DatetimeFromDateParsing`.
#[derive(Debug)]
pub struct DatetimeValidator {
    pub strict: bool,
}

impl Validator for DatetimeValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let Value::Str(s) = input else {
            if let Value::DateTime(dt) = input {
                return Ok(Value::DateTime(dt.clone()));
            }
            return Err(ValError::new(ErrorType::DatetimeType, input));
        };
        match speedate::DateTime::parse_str(s) {
            Ok(dt) => {
                floor_temporal_exactness(state);
                Ok(Value::DateTime(dt))
            }
            Err(datetime_err) => {
                if state.strict_or(self.strict) {
                    return Err(ValError::new(
                        ErrorType::DatetimeParsing {
                            error: datetime_err.to_string(),
                        },
                        input,
                    ));
                }
                state.floor_exactness(Exactness::Lax);
                // datetime_from_date: accept a bare date at midnight
                match speedate::Date::parse_str(s) {
                    Ok(d) => Ok(Value::DateTime(speedate::DateTime {
                        date: d,
                        time: speedate::Time { hour: 0, minute: 0, second: 0, microsecond: 0, tz_offset: None },
                    })),
                    Err(date_err) => Err(ValError::new(
                        ErrorType::DatetimeFromDateParsing {
                            error: date_err.to_string(),
                        },
                        input,
                    )),
                }
            }
        }
    }

    fn get_name(&self) -> &str {
        "datetime"
    }
}

/// JSON strings are "converting" inputs (Strict), Python strings are Lax.
fn floor_temporal_exactness(state: &mut ValidationState) {
    let exactness = match state.input_kind {
        crate::error::InputKind::Json => Exactness::Strict,
        crate::error::InputKind::Python => Exactness::Lax,
    };
    state.floor_exactness(exactness);
}
