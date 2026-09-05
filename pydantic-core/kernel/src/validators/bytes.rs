//! Port of `src/validators/bytes.rs` and the `ValBytesMode` config.

use base64::Engine;
use base64::engine::general_purpose::GeneralPurpose;
use base64::engine::{DecodePaddingMode, GeneralPurposeConfig};
use base64::alphabet;

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::{Validator, coerce_bytes};

const URL_SAFE_OPTIONAL_PADDING: GeneralPurpose = GeneralPurpose::new(
    &alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);
const STANDARD_OPTIONAL_PADDING: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Mirror of `BytesMode` (serialization side is `utf8` only in the kernel for now).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BytesMode {
    #[default]
    Utf8,
    Base64,
    Hex,
}

impl BytesMode {
    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "utf8" => Some(Self::Utf8),
            "base64" => Some(Self::Base64),
            "hex" => Some(Self::Hex),
            _ => None,
        }
    }
}

/// Mirror of `ValBytesMode::deserialize_string` — identical decode semantics
/// and error contexts (URL-safe first, standard fallback on `/`/`+`).
pub fn deserialize_string(mode: BytesMode, s: &str) -> Result<Vec<u8>, ErrorType> {
    match mode {
        BytesMode::Utf8 => Ok(s.as_bytes().to_vec()),
        BytesMode::Base64 => URL_SAFE_OPTIONAL_PADDING
            .decode(s)
            .or_else(|err| match err {
                base64::DecodeError::InvalidByte(_, b'/' | b'+') => STANDARD_OPTIONAL_PADDING.decode(s),
                _ => Err(err),
            })
            .map_err(|err| ErrorType::BytesInvalidEncoding {
                encoding: "base64".to_string(),
                encoding_error: err.to_string(),
            }),
        BytesMode::Hex => hex::decode(s).map_err(|err| ErrorType::BytesInvalidEncoding {
            encoding: "hex".to_string(),
            encoding_error: err.to_string(),
        }),
    }
}

/// Mirror of `BytesValidator` (constrained only — unconstrained bytes always
/// has constraints fields `None`, folded into one struct here).
#[derive(Debug)]
pub struct BytesValidator {
    pub strict: bool,
    pub mode: BytesMode,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
}

impl Validator for BytesValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let strict = state.strict_or(self.strict);
        let b = coerce_bytes(input, strict, self.mode, state)?.unpack(state);

        if let Some(min_length) = self.min_length
            && b.len() < min_length
        {
            return Err(ValError::new(ErrorType::BytesTooShort { min_length }, input));
        }
        if let Some(max_length) = self.max_length
            && b.len() > max_length
        {
            return Err(ValError::new(ErrorType::BytesTooLong { max_length }, input));
        }
        Ok(Value::Bytes(b))
    }

    fn get_name(&self) -> &str {
        "bytes"
    }
}
