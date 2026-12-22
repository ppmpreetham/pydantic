//! Ports of `src/validators/{date,time,datetime,timedelta}.rs` and the temporal parts of
//! `src/input/{datetime,input_json,input_python}.rs`, built on `speedate` like the parent crate.
//! Schemas with temporal constraints are refused when they are built, so only parsing is here.

use num_traits::ToPrimitive;
use speedate::{
    Date, DateConfig, DateTime, DateTimeConfig, Duration, MicrosecondsPrecisionOverflowBehavior, ParseError, Time,
    TimeConfig, TimestampUnit,
};
use strum::EnumMessage;

use crate::error::{ErrorType, InputKind, ValError, ValResult};
use crate::state::{Exactness, ValidationMatch, ValidationState};
use crate::value::{Int, Value};

use super::Validator;

/// How pydantic parses temporal strings by default: extra microsecond digits are truncated, and a
/// number in a string is a UTC timestamp.
const TEXT_TIME: TimeConfig = TimeConfig {
    microseconds_precision_overflow_behavior: MicrosecondsPrecisionOverflowBehavior::Truncate,
    unix_timestamp_offset: Some(0),
};
const TEXT_DATETIME: DateTimeConfig = DateTimeConfig {
    timestamp_unit: TimestampUnit::Infer,
    time_config: TEXT_TIME,
};
const TEXT_DATE: DateConfig = DateConfig {
    timestamp_unit: TimestampUnit::Infer,
};
/// How pydantic reads a number as a timestamp: in UTC, with speedate's default precision handling.
const STAMP_TIME: TimeConfig = TimeConfig {
    microseconds_precision_overflow_behavior: MicrosecondsPrecisionOverflowBehavior::Error,
    unix_timestamp_offset: Some(0),
};
const STAMP_DATETIME: DateTimeConfig = DateTimeConfig {
    timestamp_unit: TimestampUnit::Infer,
    time_config: STAMP_TIME,
};
const MIDNIGHT: Time = Time {
    hour: 0,
    minute: 0,
    second: 0,
    microsecond: 0,
    tz_offset: None,
};

/// A number input as pydantic reads it for a temporal type.
enum Number {
    Int(i64),
    Float(f64),
    /// A JSON integer too large for an `i64`.
    Big,
}

/// JSON numbers are read as they are. Python ones are read the way pyo3 extracts them: an `i64`,
/// else a float, where an int too large for a float is not a number. A bool is never one here.
fn number(input: &Value, kind: InputKind) -> Option<Number> {
    match (input, kind) {
        (Value::Int(Int::I64(int)), _) => Some(Number::Int(*int)),
        (Value::Float(float), _) => Some(Number::Float(*float)),
        (Value::Int(Int::Big(_)), InputKind::Json) => Some(Number::Big),
        (Value::Int(Int::Big(big)), InputKind::Python) => {
            big.to_f64().filter(|float| float.is_finite()).map(Number::Float)
        }
        _ => None,
    }
}

/// The text a temporal parser reads, and how exact a match is: a JSON string is the type's usual
/// form, while a Python `str` or `bytes` is a lax conversion that strict mode refuses.
fn text(input: &Value, kind: InputKind, strict: bool) -> Option<(&[u8], Exactness)> {
    match (input, kind) {
        (Value::Str(text), InputKind::Json) => Some((text.as_bytes(), Exactness::Strict)),
        (Value::Str(text), InputKind::Python) if !strict => Some((text.as_bytes(), Exactness::Lax)),
        (Value::Bytes(bytes), InputKind::Python) if !strict => Some((bytes, Exactness::Lax)),
        _ => None,
    }
}

/// A speedate error with pydantic's wording for it.
fn parse_error(input: &Value, err: &ParseError, error_type: fn(String) -> ErrorType) -> ValError {
    ValError::new(
        error_type(err.get_documentation().unwrap_or_default().to_owned()),
        input,
    )
}

fn nan_check(input: &Value, value: f64, error_type: fn(String) -> ErrorType) -> ValResult<()> {
    if value.is_nan() {
        return Err(ValError::new(error_type("NaN values not permitted".to_owned()), input));
    }
    Ok(())
}

fn date_parsing(error: String) -> ErrorType {
    ErrorType::DateParsing { error }
}

fn time_parsing(error: String) -> ErrorType {
    ErrorType::TimeParsing { error }
}

fn datetime_parsing(error: String) -> ErrorType {
    ErrorType::DatetimeParsing { error }
}

fn timedelta_parsing(error: String) -> ErrorType {
    ErrorType::TimeDeltaParsing { error }
}

/// Port of `validate_date` for both input kinds.
fn date_match(input: &Value, kind: InputKind, strict: bool) -> ValResult<ValidationMatch<Date>> {
    if let Value::Date(date) = input {
        return Ok(ValidationMatch::exact(*date));
    }
    let Some((bytes, exactness)) = text(input, kind, strict) else {
        return Err(ValError::new(ErrorType::DateType, input));
    };
    match Date::parse_bytes_with_config(bytes, &TEXT_DATE) {
        Ok(value) => Ok(ValidationMatch { value, exactness }),
        Err(err) => Err(parse_error(input, &err, date_parsing)),
    }
}

/// Port of `validate_datetime` for both input kinds.
fn datetime_match(input: &Value, kind: InputKind, strict: bool) -> ValResult<ValidationMatch<DateTime>> {
    if let Value::DateTime(datetime) = input {
        return Ok(ValidationMatch::exact(*datetime));
    }
    if let Some((bytes, exactness)) = text(input, kind, strict) {
        return match DateTime::parse_bytes_with_config(bytes, &TEXT_DATETIME) {
            Ok(value) => Ok(ValidationMatch { value, exactness }),
            Err(err) => Err(parse_error(input, &err, datetime_parsing)),
        };
    }
    if !strict {
        let parsed = match number(input, kind) {
            Some(Number::Int(timestamp)) => Some(DateTime::from_timestamp_with_config(timestamp, 0, &STAMP_DATETIME)),
            Some(Number::Float(timestamp)) => {
                nan_check(input, timestamp, datetime_parsing)?;
                Some(DateTime::from_float_with_config(timestamp, &STAMP_DATETIME))
            }
            Some(Number::Big) | None => None,
        };
        if let Some(parsed) = parsed {
            return parsed
                .map(ValidationMatch::lax)
                .map_err(|err| parse_error(input, &err, datetime_parsing));
        }
        if let (Value::Date(date), InputKind::Python) = (input, kind) {
            return Ok(ValidationMatch::lax(DateTime {
                date: *date,
                time: MIDNIGHT,
            }));
        }
    }
    Err(ValError::new(ErrorType::DatetimeType, input))
}

/// Renames the parse errors of a fallback parser, as pydantic does. Without a parse error the
/// fallback's errors are dropped, and the caller reports its own.
fn rename_parse_errors(err: ValError, rename: fn(&mut ErrorType) -> bool) -> ValResult<()> {
    let ValError::LineErrors(mut errors) = err else {
        return Ok(());
    };
    let mut renamed = false;
    for error in &mut errors {
        renamed |= rename(&mut error.error_type);
    }
    if renamed {
        Err(ValError::LineErrors(errors))
    } else {
        Ok(())
    }
}

/// Port of `date_from_datetime`: in lax mode a datetime at midnight is a date.
fn date_from_datetime(input: &Value, kind: InputKind) -> ValResult<Option<Date>> {
    let datetime = match datetime_match(input, kind, false) {
        Ok(datetime) => datetime.value,
        Err(err) => {
            rename_parse_errors(err, |error| match error {
                ErrorType::DatetimeParsing { error: text } => {
                    *error = ErrorType::DateFromDatetimeParsing {
                        error: std::mem::take(text),
                    };
                    true
                }
                _ => false,
            })?;
            return Ok(None);
        }
    };
    let time = datetime.time;
    if (time.hour, time.minute, time.second, time.microsecond) == (0, 0, 0, 0) {
        Ok(Some(datetime.date))
    } else {
        Err(ValError::new(ErrorType::DateFromDatetimeInexact, input))
    }
}

/// Port of `datetime_from_date`: in lax mode a date is a datetime at midnight.
fn datetime_from_date(input: &Value, kind: InputKind) -> ValResult<Option<DateTime>> {
    match date_match(input, kind, false) {
        Ok(date) => Ok(Some(DateTime {
            date: date.value,
            time: MIDNIGHT,
        })),
        Err(err) => {
            rename_parse_errors(err, |error| match error {
                ErrorType::DateParsing { error: text } => {
                    *error = ErrorType::DatetimeFromDateParsing {
                        error: std::mem::take(text),
                    };
                    true
                }
                _ => false,
            })?;
            Ok(None)
        }
    }
}

/// Port of `int_as_time`.
fn int_as_time(input: &Value, timestamp: i64, microseconds: u32) -> ValResult<Time> {
    let seconds = match u32::try_from(timestamp) {
        Ok(seconds) => seconds,
        Err(_) if timestamp < 0 => {
            return Err(ValError::new(
                time_parsing("time in seconds should be positive".to_owned()),
                input,
            ));
        }
        // speedate reports anything past a day
        Err(_) => u32::MAX,
    };
    Time::from_timestamp_with_config(seconds, microseconds, &STAMP_TIME)
        .map_err(|err| parse_error(input, &err, time_parsing))
}

/// Port of `float_as_time`.
fn float_as_time(input: &Value, timestamp: f64) -> ValResult<Time> {
    nan_check(input, timestamp, time_parsing)?;
    let microseconds = timestamp.fract().abs() * 1_000_000.0;
    int_as_time(input, timestamp.floor() as i64, microseconds.round() as u32)
}

/// Port of `int_as_duration`.
fn int_as_duration(input: &Value, total_seconds: i64) -> ValResult<Duration> {
    let positive = total_seconds >= 0;
    let total_seconds = total_seconds.unsigned_abs();
    // the number of days can exceed `u32::MAX`, which a cast would wrap
    let Ok(days) = u32::try_from(total_seconds / 86_400) else {
        return Err(parse_error(input, &ParseError::DurationDaysTooLarge, timedelta_parsing));
    };
    let seconds = (total_seconds % 86_400) as u32;
    Duration::new(positive, days, seconds, 0).map_err(|err| parse_error(input, &err, timedelta_parsing))
}

/// Port of `float_as_duration`.
fn float_as_duration(input: &Value, total_seconds: f64) -> ValResult<Duration> {
    nan_check(input, total_seconds, timedelta_parsing)?;
    let positive = total_seconds >= 0.0;
    let total_seconds = total_seconds.abs();
    let microsecond = total_seconds.fract() * 1_000_000.0;
    let days = (total_seconds / 86_400.0) as u32;
    let seconds = total_seconds as u64 % 86_400;
    Duration::new(positive, days, seconds as u32, microsecond.round() as u32)
        .map_err(|err| parse_error(input, &err, timedelta_parsing))
}

/// speedate accepts year 0, which Python's `date` cannot hold; upstream fails while converting the
/// value to Python, with this message.
fn reject_year_zero(input: &Value, date: Date, error_type: fn(String) -> ErrorType) -> ValResult<()> {
    if date.year == 0 {
        return Err(ValError::new(error_type("year 0 is out of range".to_owned()), input));
    }
    Ok(())
}

/// speedate bounds only the day count, so it accepts a negative duration just past
/// `timedelta.min`. Python cannot build that `timedelta`: upstream raises `OverflowError` there,
/// and the kernel reports it as a parsing error with the same text.
fn reject_below_timedelta_min(input: &Value, duration: &Duration) -> ValResult<()> {
    if !duration.positive && duration.day == 999_999_999 && (duration.second, duration.microsecond) != (0, 0) {
        return Err(ValError::new(
            timedelta_parsing("days=-1000000000; must have magnitude <= 999999999".to_owned()),
            input,
        ));
    }
    Ok(())
}

#[derive(Debug)]
pub struct DateValidator {
    pub strict: bool,
}

impl Validator for DateValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let date = match date_match(input, state.input_kind, strict) {
            Ok(date) => date.unpack(state),
            Err(errors @ ValError::LineErrors(_)) if !strict => {
                state.floor_exactness(Exactness::Lax);
                date_from_datetime(input, state.input_kind)?.ok_or(errors)?
            }
            Err(err) => return Err(err),
        };
        reject_year_zero(input, date, date_parsing)?;
        Ok(Value::Date(date))
    }

    fn get_name(&self) -> &str {
        "date"
    }
}

#[derive(Debug)]
pub struct DatetimeValidator {
    pub strict: bool,
}

impl Validator for DatetimeValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let datetime = match datetime_match(input, state.input_kind, strict) {
            Ok(datetime) => datetime.unpack(state),
            Err(errors @ ValError::LineErrors(_)) if !strict => {
                state.floor_exactness(Exactness::Lax);
                datetime_from_date(input, state.input_kind)?.ok_or(errors)?
            }
            Err(err) => return Err(err),
        };
        reject_year_zero(input, datetime.date, datetime_parsing)?;
        Ok(Value::DateTime(datetime))
    }

    fn get_name(&self) -> &str {
        "datetime"
    }
}

#[derive(Debug)]
pub struct TimeValidator {
    pub strict: bool,
}

impl Validator for TimeValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let kind = state.input_kind;
        let time = if let Value::Time(time) = input {
            ValidationMatch::exact(*time)
        } else if let Some((bytes, exactness)) = text(input, kind, strict) {
            let value = Time::parse_bytes_with_config(bytes, &TEXT_TIME)
                .map_err(|err| parse_error(input, &err, time_parsing))?;
            ValidationMatch { value, exactness }
        } else {
            match number(input, kind).filter(|_| !strict) {
                Some(Number::Int(seconds)) => ValidationMatch::lax(int_as_time(input, seconds, 0)?),
                Some(Number::Float(seconds)) => ValidationMatch::lax(float_as_time(input, seconds)?),
                Some(Number::Big) => return Err(parse_error(input, &ParseError::TimeTooLarge, time_parsing)),
                None => return Err(ValError::new(ErrorType::TimeType, input)),
            }
        };
        Ok(Value::Time(time.unpack(state)))
    }

    fn get_name(&self) -> &str {
        "time"
    }
}

#[derive(Debug)]
pub struct TimeDeltaValidator {
    pub strict: bool,
}

impl Validator for TimeDeltaValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let kind = state.input_kind;
        let duration = if let Value::Duration(duration) = input {
            ValidationMatch::exact(duration.clone())
        } else if let Some((bytes, exactness)) = text(input, kind, strict) {
            let value = Duration::parse_bytes_with_config(bytes, &TEXT_TIME)
                .map_err(|err| parse_error(input, &err, timedelta_parsing))?;
            ValidationMatch { value, exactness }
        } else {
            // a Python bool is an int here, unlike for the other temporal types
            let number = match (input, kind) {
                (Value::Bool(flag), InputKind::Python) => Some(Number::Int(i64::from(*flag))),
                _ => number(input, kind),
            };
            match number.filter(|_| !strict) {
                Some(Number::Int(seconds)) => ValidationMatch::lax(int_as_duration(input, seconds)?),
                Some(Number::Float(seconds)) => ValidationMatch::lax(float_as_duration(input, seconds)?),
                Some(Number::Big) | None => return Err(ValError::new(ErrorType::TimeDeltaType, input)),
            }
        };
        let duration = duration.unpack(state);
        reject_below_timedelta_min(input, &duration)?;
        Ok(Value::Duration(duration))
    }

    fn get_name(&self) -> &str {
        "timedelta"
    }
}
