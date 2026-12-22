//! Schema compilation — the kernel's port of `build_validator` and the
//! `validator_match!` dispatch in `src/validators/mod.rs`, replacing Python
//! dict schema reading with the Rust-native [`CoreSchema`] AST.

use std::sync::Arc;

use regex::Regex;

use crate::definitions::{DefinitionsBuilder, SchemaError, SchemaResult};
use crate::error::{ErrorType, InputKind, ValError, ValLineError, ValResult, ValidationError};
use crate::schema::{CoreConfig, CoreSchema, ExtraBehavior, TemporalConstraints, TypedDictField};
use crate::serialize::SerializeConfig;
use crate::state::ValidationState;
use crate::value::Value;
use crate::validators::*;

/// Compile a core schema into a validator tree, mirroring `build_validator`.
pub fn build_validator(
    schema: &CoreSchema,
    config: Option<&CoreConfig>,
    definitions: &mut DefinitionsBuilder<Arc<KValidator>>,
) -> SchemaResult<Arc<KValidator>> {
    let validator: KValidator = match schema {
        CoreSchema::Str {
            strict,
            pattern,
            min_length,
            max_length,
            strip_whitespace,
            to_upper,
            to_lower,
            coerce_numbers_to_str,
            ascii_only,
        } => {
            let strip = strip_whitespace.or(config.and_then(|c| c.str_strip_whitespace)).unwrap_or(false);
            let up = to_upper.or(config.and_then(|c| c.str_to_upper)).unwrap_or(false);
            let down = to_lower.or(config.and_then(|c| c.str_to_lower)).unwrap_or(false);
            let coerce = coerce_numbers_to_str
                .or(config.and_then(|c| c.coerce_numbers_to_str))
                .unwrap_or(false);
            let ascii = ascii_only.unwrap_or(false);
            if str_::is_constrained(pattern, min_length, max_length, strip, up, down, ascii) {
                let regex = match pattern {
                    Some(p) => Some(Regex::new(p).map_err(|e| SchemaError(format!("Invalid pattern: {e}")))?),
                    None => None,
                };
                KValidator::StrConstrained(Box::new(str_::StrConstrainedValidator {
                    strict: is_strict(*strict, config),
                    pattern: regex,
                    max_length: *max_length,
                    min_length: *min_length,
                    strip_whitespace: strip,
                    to_lower: down,
                    to_upper: up,
                    coerce_numbers_to_str: coerce,
                    ascii_only: ascii,
                }))
            } else {
                KValidator::Str(str_::StrValidator {
                    strict: is_strict(*strict, config),
                    coerce_numbers_to_str: coerce,
                })
            }
        }
        CoreSchema::Int {
            strict,
            multiple_of,
            le,
            lt,
            ge,
            gt,
        } => match int::is_constrained(multiple_of, le, lt, ge, gt) {
            Some((multiple_of, le, lt, ge, gt)) => {
                KValidator::ConstrainedInt(Box::new(int::ConstrainedIntValidator {
                    strict: is_strict(*strict, config),
                    multiple_of,
                    le,
                    lt,
                    ge,
                    gt,
                }))
            }
            None => KValidator::Int(int::IntValidator {
                strict: is_strict(*strict, config),
            }),
        },
        CoreSchema::Float {
            strict,
            allow_inf_nan,
            multiple_of,
            le,
            lt,
            ge,
            gt,
        } => match float::is_constrained(multiple_of, le, lt, ge, gt) {
            Some((multiple_of, le, lt, ge, gt)) => {
                KValidator::ConstrainedFloat(Box::new(float::ConstrainedFloatValidator {
                    strict: is_strict(*strict, config),
                    allow_inf_nan: allow_inf_nan.unwrap_or(false),
                    multiple_of,
                    le,
                    lt,
                    ge,
                    gt,
                }))
            }
            None => KValidator::Float(float::FloatValidator {
                strict: is_strict(*strict, config),
                allow_inf_nan: allow_inf_nan.unwrap_or(false),
            }),
        },
        CoreSchema::Bool { strict } => KValidator::Bool(bool_::BoolValidator {
            strict: is_strict(*strict, config),
        }),
        CoreSchema::None => KValidator::None(bool_::NoneValidator),
        CoreSchema::Bytes {
            strict,
            mode,
            min_length,
            max_length,
        } => {
            let mode = match mode.as_deref().map(bytes::BytesMode::from_str_opt) {
                Some(Some(m)) => m,
                Some(None) => {
                    return Err(SchemaError(format!(
                        "Invalid bytes mode: '{mode:?}', expected utf8, base64 or hex"
                    )))
                }
                None => bytes::BytesMode::Utf8,
            };
            KValidator::Bytes(Box::new(bytes::BytesValidator {
                strict: is_strict(*strict, config),
                mode,
                min_length: *min_length,
                max_length: *max_length,
            }))
        }
        CoreSchema::List {
            items_schema,
            min_length,
            max_length,
            strict,
        } => KValidator::List(Box::new(list::ListValidator {
            strict: is_strict(*strict, config),
            items_validator: match items_schema {
                Some(s) => Some(build_validator(s, config, definitions)?),
                None => None,
            },
            min_length: *min_length,
            max_length: *max_length,
        })),
        CoreSchema::Set {
            items_schema,
            min_length,
            max_length,
            strict,
        } => KValidator::Set(Box::new(list::SetValidator {
            strict: is_strict(*strict, config),
            items_validator: match items_schema {
                Some(s) => Some(build_validator(s, config, definitions)?),
                None => None,
            },
            min_length: *min_length,
            max_length: *max_length,
        })),
        CoreSchema::Dict {
            keys_schema,
            values_schema,
            min_length,
            max_length,
            strict,
            fail_fast,
        } => KValidator::Dict(Box::new(dict::DictValidator {
            strict: is_strict(*strict, config),
            key_validator: match keys_schema {
                Some(s) => Some(build_validator(s, config, definitions)?),
                None => None,
            },
            value_validator: match values_schema {
                Some(s) => Some(build_validator(s, config, definitions)?),
                None => None,
            },
            min_length: *min_length,
            max_length: *max_length,
            fail_fast: fail_fast.unwrap_or(false),
        })),
        CoreSchema::Literal { expected } => {
            if expected.is_empty() {
                return Err(SchemaError("expected must have at least one item".to_string()));
            }
            KValidator::Literal(literal::LiteralValidator::new(expected))
        }
        CoreSchema::Enum { members } => {
            if members.is_empty() {
                return Err(SchemaError("members must have at least one item".to_string()));
            }
            KValidator::Enum(literal::EnumValidator::new(members.clone()))
        }
        // `model-field` is a field wrapper: transparent when built standalone
        CoreSchema::ModelField { schema, .. } => {
            return build_validator(schema, config, definitions);
        }
        CoreSchema::Nullable { schema, .. } => {
            KValidator::Nullable(Box::new(with_default::NullableValidator {
                schema: build_validator(schema, config, definitions)?,
            }))
        }
        CoreSchema::WithDefault {
            schema,
            default,
            validate_default,
            omit_on_error,
            ..
        }
        | CoreSchema::Default {
            schema,
            default,
            validate_default,
            omit_on_error,
            ..
        } => KValidator::WithDefault(Box::new(with_default::WithDefaultValidator {
            validator: match schema {
                Some(s) => Some(build_validator(s, config, definitions)?),
                None => None,
            },
            default: default.clone().unwrap_or(Value::Null),
            validate_default: validate_default.unwrap_or(false),
            omit_on_error: omit_on_error.unwrap_or(false),
        })),
        CoreSchema::TypedDict {
            cls_name,
            config: own_config,
            fields,
            extras_schema,
            extra_behavior,
        } => {
            // a typed dict returns its defaults as they are, so the kernel must be able to build them
            if let Some(field) = fields.iter().find(|field| has_python_default(&field.schema)) {
                return Err(SchemaError(format!(
                    "typed-dict field '{}' has a default built in Python",
                    field.name
                )));
            }
            KValidator::TypedDict(Box::new(build_typed_dict(
                cls_name.as_deref(),
                own_config.as_ref(),
                *extra_behavior,
                fields,
                extras_schema.as_deref(),
                definitions,
            )?))
        }
        CoreSchema::ModelFields { fields, extras_schema } => {
            // pydantic >= 2.12 wraps each field in a `model-field` node (which
            // may carry a validation_alias); requiredness: a bare field is
            // required, a `default`-wrapped field is not
            let td_fields: Vec<TypedDictField> = fields
                .iter()
                .map(|(name, field_schema)| match field_schema {
                    CoreSchema::ModelField {
                        schema: inner,
                        validation_alias,
                    } => TypedDictField {
                        name: name.clone(),
                        schema: inner.clone(),
                        required: !matches!(
                            inner.as_ref(),
                            CoreSchema::WithDefault { .. } | CoreSchema::Default { .. }
                        ),
                        validation_alias: validation_alias.clone(),
                    },
                    other => TypedDictField {
                        name: name.clone(),
                        schema: Box::new(other.clone()),
                        required: !matches!(
                            other,
                            CoreSchema::WithDefault { .. } | CoreSchema::Default { .. }
                        ),
                        validation_alias: None,
                    },
                })
                .collect();
            // a missing model field is left out, and the caller builds its default
            KValidator::TypedDict(Box::new(build_typed_dict(
                None,
                config,
                None,
                &td_fields,
                extras_schema.as_deref(),
                definitions,
            )?))
        }
        CoreSchema::Model { name, config: own_config, schema: inner } => {
            let inner_validator = build_validator(inner, own_config.as_ref(), definitions)?;
            KValidator::Model(Box::new(typed_dict::ModelValidator {
                name: name.clone().unwrap_or_else(|| "Model".to_string()),
                inner: inner_validator,
            }))
        }
        CoreSchema::Union { choices, mode } => {
            if choices.is_empty() {
                return Err(SchemaError("One or more union choices required".to_string()));
            }
            let built: Vec<Arc<KValidator>> = choices
                .iter()
                .map(|c| build_validator(c, config, definitions))
                .collect::<SchemaResult<_>>()?;
            if built.len() == 1 {
                // mirror: single choice collapses to the choice itself
                return Ok(built.into_iter().next().expect("len checked"));
            }
            let descr = built
                .iter()
                .map(|v| v.get_name())
                .collect::<Vec<_>>()
                .join(",");
            let mode = match mode.as_deref() {
                Some("left-to-right") => union::UnionMode::LeftToRight,
                _ => union::UnionMode::Smart,
            };
            KValidator::Union(Box::new(union::UnionValidator {
                mode,
                choices: built.into_iter().map(|v| (v, None)).collect(),
                name: format!("union[{descr}]"),
            }))
        }
        CoreSchema::TaggedUnion {
            discriminator,
            choices,
            ..
        } => {
            if choices.is_empty() {
                return Err(SchemaError("One or more tagged union choices required".to_string()));
            }
            let paths: Vec<String> = match discriminator {
                serde_json::Value::String(s) => vec![s.clone()],
                serde_json::Value::Array(items) => items
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .ok_or_else(|| SchemaError("discriminator lookup paths must be strings".to_string()))
                    })
                    .collect::<SchemaResult<_>>()?,
                _ => {
                    return Err(SchemaError(
                        "only lookup-path discriminators are supported by the kernel".to_string(),
                    ))
                }
            };
            let discriminator_repr = match paths.len() {
                1 => format!("'{}'", paths[0]),
                _ => paths.join("|"),
            };
            let mut built_choices = Vec::with_capacity(choices.len());
            let mut tags_repr = String::new();
            for (i, (tag, choice_schema)) in choices.iter().enumerate() {
                if i > 0 {
                    tags_repr.push_str(", ");
                }
                tags_repr.push_str(&crate::value::python_repr(&Value::Str(tag.clone())));
                built_choices.push((tag.clone(), build_validator(choice_schema, config, definitions)?));
            }
            let tags: Vec<String> = built_choices.iter().map(|(tag, _)| tag.clone()).collect();
            KValidator::TaggedUnion(Box::new(tagged_union::TaggedUnionValidator {
                discriminator: paths,
                discriminator_repr,
                choices: built_choices,
                tags_repr,
                name: format!("tagged-union[{}]", tags.join(",")),
            }))
        }
        CoreSchema::Json { schema } => KValidator::Json(Box::new(json::JsonValidator {
            schema: build_validator(schema, config, definitions)?,
        })),
        CoreSchema::JsonOrPython { json, python } => KValidator::JsonOrPython(Box::new(json::JsonOrPythonValidator {
            json_schema: build_validator(json, config, definitions)?,
            python_schema: build_validator(python, config, definitions)?,
        })),
        CoreSchema::LaxOrStrict {
            lax_schema,
            strict_schema,
        } => KValidator::LaxOrStrict(Box::new(json::LaxOrStrictValidator {
            lax_schema: build_validator(lax_schema, config, definitions)?,
            strict_schema: build_validator(strict_schema, config, definitions)?,
        })),
        CoreSchema::DefinitionRef { schema_ref } => KValidator::DefinitionRef(Box::new(
            definition_ref::DefinitionRefValidator {
                schema_ref: schema_ref.clone(),
                slot: definitions.get_definition(schema_ref).slot(),
            },
        )),
        CoreSchema::Definitions { definitions: defs, schema } => {
            // reserve slots first so recursive refs can be handed out
            for (id, _) in defs {
                definitions.get_definition(id);
            }
            for (id, def_schema) in defs {
                let v = build_validator(def_schema, config, definitions)?;
                definitions.define(id, v)?;
            }
            return build_validator(schema, config, definitions);
        }
        CoreSchema::Date { strict, constraints } => {
            refuse_temporal_constraints("date", constraints, config)?;
            KValidator::Date(temporal::DateValidator {
                strict: is_strict(*strict, config),
            })
        }
        CoreSchema::Time { strict, constraints } => {
            refuse_temporal_constraints("time", constraints, config)?;
            KValidator::Time(temporal::TimeValidator {
                strict: is_strict(*strict, config),
            })
        }
        CoreSchema::Datetime { strict, constraints } => {
            refuse_temporal_constraints("datetime", constraints, config)?;
            KValidator::Datetime(temporal::DatetimeValidator {
                strict: is_strict(*strict, config),
            })
        }
        CoreSchema::TimeDelta { strict, constraints } => {
            refuse_temporal_constraints("timedelta", constraints, config)?;
            KValidator::TimeDelta(temporal::TimeDeltaValidator {
                strict: is_strict(*strict, config),
            })
        }
        CoreSchema::FunctionBefore { .. } | CoreSchema::FunctionAfter { .. } => {
            return Err(SchemaError(
                "function validators (function-before/function-after) require Python callables and are not \
                 supported by the pure-Rust kernel"
                    .to_string(),
            ))
        }
    };
    Ok(Arc::new(validator))
}

/// Whether a field's default is built in Python: a `default_factory`, or a default with no JSON
/// form, which the caller marks the same way.
fn has_python_default(schema: &CoreSchema) -> bool {
    matches!(
        schema,
        CoreSchema::WithDefault {
            default_factory: Some(_),
            ..
        } | CoreSchema::Default {
            default_factory: Some(_),
            ..
        }
    )
}

/// Fails the build for a temporal schema with a constraint the kernel does not check.
fn refuse_temporal_constraints(
    schema_type: &str,
    constraints: &TemporalConstraints,
    config: Option<&CoreConfig>,
) -> SchemaResult<()> {
    match constraints.unsupported(config) {
        Some(key) => Err(SchemaError(format!(
            "the kernel does not check `{key}` on `{schema_type}` schemas"
        ))),
        None => Ok(()),
    }
}

fn build_typed_dict(
    cls_name: Option<&str>,
    config: Option<&CoreConfig>,
    extra_behavior: Option<ExtraBehavior>,
    fields: &[TypedDictField],
    extras_schema: Option<&CoreSchema>,
    definitions: &mut DefinitionsBuilder<Arc<KValidator>>,
) -> SchemaResult<typed_dict::TypedDictValidator> {
    let extra_behavior = extra_behavior
        .or_else(|| config.and_then(|c| c.extra_behavior))
        .unwrap_or(ExtraBehavior::Ignore);
    let extras_validator = match (extras_schema, extra_behavior) {
        (Some(s), ExtraBehavior::Allow) => Some(build_validator(s, config, definitions)?),
        (Some(_), _) => {
            return Err(SchemaError(
                "extras_schema can only be used if extra_behavior=allow".to_string(),
            ))
        }
        (None, _) => None,
    };
    let built_fields = fields
        .iter()
        .map(|field| {
            Ok(typed_dict::TypedDictFieldV {
                name: field.name.clone(),
                alias: field.validation_alias.clone(),
                required: field.required,
                validator: build_validator(&field.schema, config, definitions)?,
            })
        })
        .collect::<SchemaResult<Vec<_>>>()?;
    Ok(typed_dict::TypedDictValidator {
        fields: built_fields,
        extra_behavior,
        extras_validator,
        strict: is_strict(None, config),
        loc_by_alias: config.and_then(|c| c.loc_by_alias).unwrap_or(true),
        validate_by_alias: config.and_then(|c| c.validate_by_alias).unwrap_or(true),
        validate_by_name: config.and_then(|c| c.validate_by_name).unwrap_or(false),
        cls_name: cls_name.map(str::to_string),
    })
}

// ---------------------------------------------------------------------------
// CompiledSchema — the public entry point (mirror of the SchemaValidator
// pyclass, minus the Python-specific options)
// ---------------------------------------------------------------------------

/// A compiled schema, ready to validate. Build once (e.g. at startup), then
/// call `validate_json` / `validate_value` per request — no Python involved.
pub struct CompiledSchema {
    validator: Arc<KValidator>,
    title: String,
    /// field aliases of the root model (for serialization), if the root is a model
    aliases: Option<Vec<(String, Option<String>)>>,
    extra_allowed: bool,
}

impl std::fmt::Debug for CompiledSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompiledSchema").field("title", &self.title).finish()
    }
}

impl CompiledSchema {
    pub fn new(schema: &CoreSchema, config: Option<&CoreConfig>) -> SchemaResult<Self> {
        Self::with_title(schema, config, "Model")
    }

    pub fn with_title(
        schema: &CoreSchema,
        config: Option<&CoreConfig>,
        title: impl Into<String>,
    ) -> SchemaResult<Self> {
        let mut definitions = DefinitionsBuilder::default();
        let validator = build_validator(schema, config, &mut definitions)?;
        definitions.verify_all()?;
        definitions.finish();

        let (aliases, extra_allowed) = collect_model_fields(schema);
        Ok(Self {
            validator,
            title: title.into(),
            aliases,
            extra_allowed,
        })
    }

    /// Validate raw JSON (the fasterapi request path): parse with jiter and
    /// validate, using the JSON message templates — exactly what
    /// `SchemaValidator.validate_json` does upstream.
    pub fn validate_json(&self, json: &[u8]) -> Result<Value, ValidationError> {
        let mut state = ValidationState::new(InputKind::Json);
        match validate_top(&self.validator, json, &mut state, true) {
            Ok(value) => Ok(value),
            Err(val_error) => Err(to_validation_error(val_error, &self.title, InputKind::Json)),
        }
    }

    /// Validate an already-parsed native [`Value`] (e.g. from sonic-rs or any
    /// Rust producer) using the Python message templates.
    pub fn validate_value(&self, value: &Value) -> Result<Value, ValidationError> {
        let mut state = ValidationState::new(InputKind::Python);
        match self.validator.validate(value, &mut state) {
            Ok(value) => Ok(value),
            Err(val_error) => Err(to_validation_error(val_error, &self.title, InputKind::Python)),
        }
    }

    /// Serialize a validated value to JSON, using the root model's field
    /// aliases when present (mirror of `model_dump_json` for the subset the
    /// kernel supports).
    pub fn serialize_json(&self, value: &Value, config: &SerializeConfig) -> Result<String, crate::serialize::SerError> {
        crate::serialize::to_json(value, config, self.aliases.as_deref(), self.extra_allowed)
    }

    pub fn title(&self) -> &str {
        &self.title
    }
}

fn validate_top(
    validator: &Arc<KValidator>,
    json: &[u8],
    state: &mut ValidationState,
    _is_json: bool,
) -> ValResult<Value> {
    let parsed = crate::json::parse_json(json).map_err(|error| {
        // mirror upstream: the raw JSON is the error's input value
        ValError::LineErrors(vec![ValLineError::new(
            ErrorType::JsonInvalid { error },
            Value::Str(String::from_utf8_lossy(json).into_owned()),
        )])
    })?;
    validator.validate(&parsed, state)
}

fn to_validation_error(val_error: ValError, title: &str, input_kind: InputKind) -> ValidationError {
    match val_error {
        ValError::LineErrors(line_errors) => ValidationError::new(title, line_errors, input_kind),
        ValError::Omit | ValError::UseDefault => ValidationError::new(
            title,
            vec![ValLineError::new(
                ErrorType::CustomError {
                    error_type: "internal_error".to_string(),
                    message_template: "Validation unexpectedly returned omit/default at the top level".to_string(),
                    context: None,
                },
                Value::Null,
            )],
            input_kind,
        ),
    }
}

/// Extract root-model field aliases and extra behavior for serialization.
/// Field name -> optional validation alias, for the root model.
pub type ModelFieldAliases = Vec<(String, Option<String>)>;

fn collect_model_fields(schema: &CoreSchema) -> (Option<ModelFieldAliases>, bool) {
    match schema {
        CoreSchema::Model { config, schema: inner, .. } => {
            let (aliases, _) = collect_model_fields(inner);
            let extra_allowed = config.as_ref().and_then(|c| c.extra_behavior) == Some(ExtraBehavior::Allow);
            (aliases, extra_allowed)
        }
        CoreSchema::TypedDict { fields, config, .. } => {
            let aliases = fields
                .iter()
                .map(|f| (f.name.clone(), f.validation_alias.clone()))
                .collect();
            let extra_allowed = config.as_ref().and_then(|c| c.extra_behavior) == Some(ExtraBehavior::Allow);
            (Some(aliases), extra_allowed)
        }
        CoreSchema::ModelFields { fields, .. } => {
            let aliases = fields
                .iter()
                .map(|(name, field_schema)| match field_schema {
                    CoreSchema::ModelField {
                        validation_alias, ..
                    } => (name.clone(), validation_alias.clone()),
                    _ => (name.clone(), None),
                })
                .collect();
            // model-fields inherits the enclosing model's config via the
            // compile-time `config` argument, captured in the Model arm
            (Some(aliases), false)
        }
        _ => (None, false),
    }
}
