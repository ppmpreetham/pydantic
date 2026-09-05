//! Ports of `src/validators/typed_dict.rs` and `src/validators/model.rs`.

use std::sync::Arc;

use crate::error::{ErrorType, LocItem, ValError, ValLineError, ValResult};
use crate::schema::ExtraBehavior;
use crate::state::ValidationState;
use crate::value::Value;

use super::Validator;

#[derive(Debug)]
pub struct TypedDictFieldV {
    pub name: String,
    pub alias: Option<String>,
    pub required: bool,
    pub validator: Arc<super::KValidator>,
}

/// Mirror of `TypedDictValidator`.
#[derive(Debug)]
pub struct TypedDictValidator {
    pub fields: Vec<TypedDictFieldV>,
    pub extra_behavior: ExtraBehavior,
    pub extras_validator: Option<Arc<super::KValidator>>,
    pub strict: bool,
    pub loc_by_alias: bool,
    pub validate_by_alias: bool,
    pub validate_by_name: bool,
    pub cls_name: Option<String>,
}

impl TypedDictValidator {
    /// The lookup key(s) for a field in precedence order — mirrors
    /// `LookupPathCollection::lookup_paths` for the common single-key case.
    /// The field name doubles as the alias when no `validation_alias` is set.
    fn lookup_keys<'a>(&'a self, field: &'a TypedDictFieldV) -> Vec<&'a str> {
        let mut keys = Vec::with_capacity(2);
        if self.validate_by_alias {
            keys.push(field.alias.as_deref().unwrap_or(field.name.as_str()));
        }
        if self.validate_by_name && field.alias.is_some() {
            // the name path only adds a distinct key when an alias exists
            keys.push(field.name.as_str());
        }
        keys
    }

    /// Location used for errors on this field — mirrors
    /// `LookupPathCollection::error_loc` with `loc_by_alias`.
    fn error_loc(&self, field: &TypedDictFieldV) -> LocItem {
        if self.loc_by_alias
            && self.validate_by_alias
            && let Some(alias) = &field.alias
        {
            LocItem::S(alias.clone())
        } else {
            LocItem::S(field.name.clone())
        }
    }
}

impl Validator for TypedDictValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let _ = state.strict_or(self.strict);
        let entries = match input {
            Value::Object(entries) => entries,
            _ => return Err(ValError::new(ErrorType::DictType, input)),
        };

        let mut output: Vec<(String, Value)> = Vec::with_capacity(self.fields.len());
        let mut errors: Vec<ValLineError> = Vec::new();
        let mut fields_set_count: usize = 0;
        // keys literally consumed by lookups — the extras pass skips only
        // these (upstream `used_keys`: an alias match does NOT mark the field
        // name as used, so both present => the name is "extra")
        let mut used_keys: ahash::AHashSet<String> = ahash::AHashSet::with_capacity(self.fields.len());

        // first pass: known fields, in schema order (mirror of the field loop)
        for field in &self.fields {
            let keys = self.lookup_keys(field);
            let found = keys.iter().find_map(|key| {
                entries
                    .iter()
                    .find(|(k, _)| k == *key)
                    .map(|(_, v)| (*key, v))
            });

            if let Some((matched_key, value)) = found {
                // key is "used" whether or not validation passes
                used_keys.insert(matched_key.to_string());
                match field.validator.validate(value, state) {
                    Ok(value) => {
                        output.push((field.name.clone(), value));
                        fields_set_count += 1;
                    }
                    Err(ValError::Omit) => {}
                    Err(ValError::LineErrors(line_errors)) => {
                        for err in line_errors {
                            // mirror apply_error_loc: alias loc if matched by alias
                            // and loc_by_alias, else the field name
                            let used_alias = self.validate_by_alias
                                && field.alias.as_deref() == Some(matched_key);
                            let loc = if used_alias && self.loc_by_alias {
                                LocItem::S(matched_key.to_string())
                            } else {
                                LocItem::S(field.name.clone())
                            };
                            errors.push(err.with_outer_location(loc));
                        }
                    }
                    Err(err) => return Err(err),
                }
                continue;
            }

            // missing: fall back to the default value
            match field.validator.default_value(state) {
                Ok(Some(value)) => {
                    output.push((field.name.clone(), value));
                }
                Ok(None) => {
                    if field.required {
                        errors.push(ValLineError::new_with_full_loc(
                            ErrorType::Missing,
                            input.clone(),
                            crate::error::Location::new(vec![self.error_loc(field)]),
                        ));
                    }
                }
                Err(ValError::Omit) => {}
                Err(ValError::LineErrors(line_errors)) => {
                    for err in line_errors {
                        // note: always the field name here, never the alias
                        // (mirrors upstream, where this can only happen if the
                        // default value itself fails validation)
                        errors.push(err);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        state.add_fields_set(fields_set_count);

        // second pass: extra keys (mirror of ValidateExtras)
        if self.extra_behavior != ExtraBehavior::Ignore {
            for (raw_key, value) in entries {
                if used_keys.contains(raw_key) {
                    continue;
                }
                match self.extra_behavior {
                    ExtraBehavior::Forbid => {
                        errors.push(ValLineError::new_with_loc(
                            ErrorType::ExtraForbidden,
                            value.clone(),
                            LocItem::S(raw_key.clone()),
                        ));
                    }
                    ExtraBehavior::Ignore => {}
                    ExtraBehavior::Allow => match &self.extras_validator {
                        Some(validator) => match validator.validate(value, state) {
                            Ok(v) => output.push((raw_key.clone(), v)),
                            Err(ValError::LineErrors(line_errors)) => {
                                for err in line_errors {
                                    errors.push(err.with_outer_location(raw_key.as_str()));
                                }
                            }
                            Err(ValError::Omit) => {}
                            Err(err) => return Err(err),
                        },
                        None => output.push((raw_key.clone(), value.clone())),
                    },
                }
            }
        }

        if errors.is_empty() {
            Ok(Value::Object(output))
        } else {
            Err(ValError::LineErrors(errors))
        }
    }

    fn get_name(&self) -> &str {
        self.cls_name.as_deref().unwrap_or("typed-dict")
    }
}

/// Mirror of `ModelValidator` — for the kernel there are no Python instances,
/// so this is the `ModelType` type-check wrapper around the inner validator
/// (typically a `typed-dict`).
#[derive(Debug)]
pub struct ModelValidator {
    pub name: String,
    pub inner: Arc<super::KValidator>,
}

impl Validator for ModelValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        match input {
            Value::Object(_) => {
                // mirror: non-instance inputs floor exactness to Strict
                state.floor_exactness(crate::state::Exactness::Strict);
                self.inner.validate(input, state)
            }
            _ => Err(ValError::new(
                ErrorType::ModelType {
                    class_name: self.name.clone(),
                },
                input,
            )),
        }
    }

    fn get_name(&self) -> &str {
        &self.name
    }
}
