//! Rust-native core schema AST.
//!
//! Field names match the schema dicts `pydantic_core.core_schema.*` produces,
//! so a core schema serialized to JSON (e.g. via `pythonize` from a
//! `__pydantic_core_schema__` dict) deserializes directly into [`CoreSchema`].
//! Schemas can also be constructed in Rust via the builder helpers.

use serde::Deserialize;

use crate::value::Value;

/// The constraint keys of the `date`, `time`, `datetime` and `timedelta` schemas. The kernel does
/// not check them, so building a schema that sets one fails and the caller validates it elsewhere;
/// ignoring them would accept values that pydantic rejects.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TemporalConstraints {
    #[serde(default)]
    le: Option<serde_json::Value>,
    #[serde(default)]
    lt: Option<serde_json::Value>,
    #[serde(default)]
    ge: Option<serde_json::Value>,
    #[serde(default)]
    gt: Option<serde_json::Value>,
    #[serde(default)]
    now_op: Option<serde_json::Value>,
    #[serde(default)]
    now_utc_offset: Option<serde_json::Value>,
    #[serde(default)]
    tz_constraint: Option<serde_json::Value>,
    #[serde(default)]
    microseconds_precision: Option<String>,
    #[serde(default)]
    val_temporal_unit: Option<String>,
}

impl TemporalConstraints {
    /// The first constraint the kernel cannot check, if any. The kernel implements only the
    /// default microsecond and timestamp handling, `truncate` and `infer`. Upstream reads
    /// `microseconds_precision` from the schema, else the config, and `val_temporal_unit` only
    /// from the config, so a schema unit cannot vouch for the config's.
    pub fn unsupported(&self, config: Option<&CoreConfig>) -> Option<&'static str> {
        let precision = (self.microseconds_precision.as_deref())
            .or_else(|| config.and_then(|config| config.microseconds_precision.as_deref()));
        let other_unit = |unit: Option<&str>| unit.is_some_and(|value| value != "infer");
        let config_unit = config.and_then(|config| config.val_temporal_unit.as_deref());
        [
            ("le", self.le.is_some()),
            ("lt", self.lt.is_some()),
            ("ge", self.ge.is_some()),
            ("gt", self.gt.is_some()),
            ("now_op", self.now_op.is_some()),
            ("now_utc_offset", self.now_utc_offset.is_some()),
            ("tz_constraint", self.tz_constraint.is_some()),
            (
                "microseconds_precision",
                precision.is_some_and(|value| value != "truncate"),
            ),
            (
                "val_temporal_unit",
                other_unit(self.val_temporal_unit.as_deref()) || other_unit(config_unit),
            ),
        ]
        .into_iter()
        .find_map(|(key, set)| set.then_some(key))
    }
}

/// Model-level config — mirrors the subset of `CoreConfig` the kernel's
/// validators consume. Unknown keys (title, ser_json_*, ...) are ignored:
/// real pydantic config dicts carry many more.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct CoreConfig {
    pub strict: Option<bool>,
    #[serde(alias = "extra_fields_behavior")]
    pub extra_behavior: Option<ExtraBehavior>,
    pub loc_by_alias: Option<bool>,
    pub validate_by_alias: Option<bool>,
    pub validate_by_name: Option<bool>,
    pub str_strip_whitespace: Option<bool>,
    pub str_to_upper: Option<bool>,
    pub str_to_lower: Option<bool>,
    pub coerce_numbers_to_str: Option<bool>,
    /// Read only to refuse the temporal handling the kernel does not implement.
    pub val_temporal_unit: Option<String>,
    pub microseconds_precision: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtraBehavior {
    Allow,
    #[default]
    Ignore,
    Forbid,
}

/// Per-field information for `typed-dict` schemas. Custom `Deserialize` keeps
/// field declaration order when the source map is order-preserving.
#[derive(Clone, Debug)]
pub struct TypedDictField {
    pub name: String,
    pub schema: Box<CoreSchema>,
    pub required: bool,
    pub validation_alias: Option<String>,
}

/// A core schema, mirroring the schema types the kernel supports.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type")]
pub enum CoreSchema {
    #[serde(rename = "str")]
    Str {
        #[serde(default)]
        strict: Option<bool>,
        #[serde(default)]
        pattern: Option<String>,
        #[serde(default)]
        min_length: Option<usize>,
        #[serde(default)]
        max_length: Option<usize>,
        #[serde(default)]
        strip_whitespace: Option<bool>,
        #[serde(default)]
        to_upper: Option<bool>,
        #[serde(default)]
        to_lower: Option<bool>,
        #[serde(default)]
        coerce_numbers_to_str: Option<bool>,
        #[serde(default)]
        ascii_only: Option<bool>,
    },
    #[serde(rename = "int")]
    Int {
        #[serde(default)]
        strict: Option<bool>,
        #[serde(default)]
        multiple_of: Option<Value>,
        #[serde(default)]
        le: Option<Value>,
        #[serde(default)]
        lt: Option<Value>,
        #[serde(default)]
        ge: Option<Value>,
        #[serde(default)]
        gt: Option<Value>,
    },
    #[serde(rename = "float")]
    Float {
        #[serde(default)]
        strict: Option<bool>,
        #[serde(default)]
        allow_inf_nan: Option<bool>,
        #[serde(default)]
        multiple_of: Option<Value>,
        #[serde(default)]
        le: Option<Value>,
        #[serde(default)]
        lt: Option<Value>,
        #[serde(default)]
        ge: Option<Value>,
        #[serde(default)]
        gt: Option<Value>,
    },
    #[serde(rename = "bool")]
    Bool {
        #[serde(default)]
        strict: Option<bool>,
    },
    #[serde(rename = "none")]
    None,
    #[serde(rename = "bytes")]
    Bytes {
        #[serde(default)]
        strict: Option<bool>,
        /// `val_json_bytes` / `val_bytes` mode: utf8 (default), base64, hex
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        min_length: Option<usize>,
        #[serde(default)]
        max_length: Option<usize>,
    },
    #[serde(rename = "list")]
    List {
        #[serde(default, deserialize_with = "deserialize_boxed_opt")]
        items_schema: Option<Box<CoreSchema>>,
        #[serde(default)]
        min_length: Option<usize>,
        #[serde(default)]
        max_length: Option<usize>,
        #[serde(default)]
        strict: Option<bool>,
    },
    #[serde(rename = "set")]
    Set {
        #[serde(default, deserialize_with = "deserialize_boxed_opt")]
        items_schema: Option<Box<CoreSchema>>,
        #[serde(default)]
        min_length: Option<usize>,
        #[serde(default)]
        max_length: Option<usize>,
        #[serde(default)]
        strict: Option<bool>,
    },
    #[serde(rename = "dict")]
    Dict {
        #[serde(default, deserialize_with = "deserialize_boxed_opt")]
        keys_schema: Option<Box<CoreSchema>>,
        #[serde(default, deserialize_with = "deserialize_boxed_opt")]
        values_schema: Option<Box<CoreSchema>>,
        #[serde(default)]
        min_length: Option<usize>,
        #[serde(default)]
        max_length: Option<usize>,
        #[serde(default)]
        strict: Option<bool>,
        #[serde(default)]
        fail_fast: Option<bool>,
    },
    #[serde(rename = "literal")]
    Literal { expected: Vec<Value> },
    #[serde(rename = "enum")]
    Enum {
        /// enum member values (the `.value` of each member)
        #[serde(default)]
        members: Vec<Value>,
    },
    #[serde(rename = "nullable")]
    Nullable {
        #[serde(deserialize_with = "deserialize_boxed")]
        schema: Box<CoreSchema>,
        #[serde(default)]
        strict: Option<bool>,
    },
    /// pydantic 2.12 spells `with-default` as `default`
    #[serde(rename = "default")]
    Default {
        #[serde(default, deserialize_with = "deserialize_boxed_opt")]
        schema: Option<Box<CoreSchema>>,
        #[serde(default)]
        default: Option<Value>,
        #[serde(default)]
        validate_default: Option<bool>,
        #[serde(default)]
        omit_on_error: Option<bool>,
    },
    /// field wrapper produced by `model-fields` in pydantic >= 2.12
    #[serde(rename = "model-field")]
    ModelField {
        #[serde(deserialize_with = "deserialize_boxed")]
        schema: Box<CoreSchema>,
        #[serde(default)]
        validation_alias: Option<String>,
    },
    #[serde(rename = "with-default")]
    WithDefault {
        #[serde(default, deserialize_with = "deserialize_boxed_opt")]
        schema: Option<Box<CoreSchema>>,
        #[serde(default)]
        default: Option<Value>,
        #[serde(default)]
        validate_default: Option<bool>,
        #[serde(default)]
        omit_on_error: Option<bool>,
    },
    #[serde(rename = "typed-dict")]
    TypedDict {
        #[serde(default)]
        cls_name: Option<String>,
        #[serde(default)]
        config: Option<CoreConfig>,
        #[serde(deserialize_with = "deserialize_fields")]
        fields: Vec<TypedDictField>,
        #[serde(default)]
        extras_schema: Option<Box<CoreSchema>>,
    },
    #[serde(rename = "model")]
    Model {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        config: Option<CoreConfig>,
        #[serde(deserialize_with = "deserialize_boxed")]
        schema: Box<CoreSchema>,
    },
    #[serde(rename = "model-fields")]
    ModelFields {
        /// `model-fields` maps field name -> schema directly; requiredness is
        /// expressed by wrapping in `with-default`.
        #[serde(deserialize_with = "deserialize_fields_plain")]
        fields: Vec<(String, CoreSchema)>,
        #[serde(default)]
        extras_schema: Option<Box<CoreSchema>>,
    },
    #[serde(rename = "union")]
    Union {
        choices: Vec<CoreSchema>,
        #[serde(default)]
        mode: Option<String>,
    },
    #[serde(rename = "tagged-union")]
    TaggedUnion {
        /// string field name, or an array of lookup keys
        discriminator: serde_json::Value,
        /// tag -> schema, in declaration order
        #[serde(deserialize_with = "deserialize_schema_map")]
        choices: Vec<(String, CoreSchema)>,
        #[serde(default)]
        from_attributes: Option<bool>,
    },
    #[serde(rename = "json")]
    Json {
        #[serde(deserialize_with = "deserialize_boxed")]
        schema: Box<CoreSchema>,
    },
    #[serde(rename = "json-or-python")]
    JsonOrPython {
        #[serde(deserialize_with = "deserialize_boxed")]
        json: Box<CoreSchema>,
        #[serde(deserialize_with = "deserialize_boxed")]
        python: Box<CoreSchema>,
    },
    #[serde(rename = "lax-or-strict")]
    LaxOrStrict {
        #[serde(deserialize_with = "deserialize_boxed")]
        lax_schema: Box<CoreSchema>,
        #[serde(deserialize_with = "deserialize_boxed")]
        strict_schema: Box<CoreSchema>,
    },
    #[serde(rename = "definition-ref")]
    DefinitionRef { schema_ref: String },
    #[serde(rename = "definitions")]
    Definitions {
        #[serde(default, deserialize_with = "deserialize_schema_map")]
        definitions: Vec<(String, CoreSchema)>,
        #[serde(deserialize_with = "deserialize_boxed")]
        schema: Box<CoreSchema>,
    },
    #[serde(rename = "date")]
    Date {
        #[serde(default)]
        strict: Option<bool>,
        #[serde(flatten)]
        constraints: TemporalConstraints,
    },
    #[serde(rename = "time")]
    Time {
        #[serde(default)]
        strict: Option<bool>,
        #[serde(flatten)]
        constraints: TemporalConstraints,
    },
    #[serde(rename = "datetime")]
    Datetime {
        #[serde(default)]
        strict: Option<bool>,
        #[serde(flatten)]
        constraints: TemporalConstraints,
    },
    #[serde(rename = "timedelta")]
    TimeDelta {
        #[serde(default)]
        strict: Option<bool>,
        #[serde(flatten)]
        constraints: TemporalConstraints,
    },
    #[serde(rename = "function-before")]
    FunctionBefore {
        #[serde(deserialize_with = "deserialize_boxed")]
        schema: Box<CoreSchema>,
    },
    #[serde(rename = "function-after")]
    FunctionAfter {
        #[serde(deserialize_with = "deserialize_boxed")]
        schema: Box<CoreSchema>,
    },
}

// ---------------------------------------------------------------------------
// custom deserializers preserving declaration order of mapping-shaped fields
// ---------------------------------------------------------------------------

fn deserialize_fields<'de, D>(deserializer: D) -> Result<Vec<TypedDictField>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let map: Vec<(String, serde_json::Value)> = ordered_map(deserializer)?;
    map.into_iter()
        .map(|(name, info)| {
            let schema = info
                .get("schema")
                .cloned()
                .ok_or_else(|| serde::de::Error::custom(format!("field '{name}' missing 'schema'")))?;
            let inner: CoreSchema =
                serde_json::from_value(schema).map_err(serde::de::Error::custom)?;
            Ok(TypedDictField {
                name,
                schema: Box::new(inner),
                required: info.get("required").and_then(|r| r.as_bool()).unwrap_or(true),
                validation_alias: info
                    .get("validation_alias")
                    .and_then(|a| a.as_str().map(str::to_string)),
            })
        })
        .collect()
}

fn deserialize_fields_plain<'de, D>(deserializer: D) -> Result<Vec<(String, CoreSchema)>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    ordered_map::<D>(deserializer)?
        .into_iter()
        .map(|(name, schema)| {
            let parsed: CoreSchema = serde_json::from_value(schema).map_err(serde::de::Error::custom)?;
            Ok((name, parsed))
        })
        .collect()
}

/// Deserialize a JSON object as an ordered vec of pairs. Works with any
/// `serde_json` feature set; order is preserved when the deserializer's map
/// type is order-preserving.
fn ordered_map<'de, D>(deserializer: D) -> Result<Vec<(String, serde_json::Value)>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct OrderedMapVisitor;
    impl<'de> serde::de::Visitor<'de> for OrderedMapVisitor {
        type Value = Vec<(String, serde_json::Value)>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a JSON object")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::with_capacity(access.size_hint().unwrap_or(0));
            while let Some((k, v)) = access.next_entry::<String, serde_json::Value>()? {
                out.push((k, v));
            }
            Ok(out)
        }
    }
    deserializer.deserialize_map(OrderedMapVisitor)
}

fn deserialize_boxed<'de, D>(deserializer: D) -> Result<Box<CoreSchema>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Box::new(CoreSchema::deserialize(deserializer)?))
}

/// Deserialize a `tag -> schema` (or `id -> schema`) object into an ordered
/// vec of pairs.
fn deserialize_schema_map<'de, D>(deserializer: D) -> Result<Vec<(String, CoreSchema)>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    ordered_map::<D>(deserializer)?
        .into_iter()
        .map(|(tag, schema)| {
            let parsed: CoreSchema = serde_json::from_value(schema).map_err(serde::de::Error::custom)?;
            Ok((tag, parsed))
        })
        .collect()
}

fn deserialize_boxed_opt<'de, D>(deserializer: D) -> Result<Option<Box<CoreSchema>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt: Option<CoreSchema> = Option::deserialize(deserializer)?;
    Ok(opt.map(Box::new))
}

// ---------------------------------------------------------------------------
// builder helpers for constructing schemas in Rust
// ---------------------------------------------------------------------------

impl CoreSchema {
    pub fn str() -> CoreSchema {
        CoreSchema::Str {
            strict: None,
            pattern: None,
            min_length: None,
            max_length: None,
            strip_whitespace: None,
            to_upper: None,
            to_lower: None,
            coerce_numbers_to_str: None,
            ascii_only: None,
        }
    }

    pub fn int() -> CoreSchema {
        CoreSchema::Int {
            strict: None,
            multiple_of: None,
            le: None,
            lt: None,
            ge: None,
            gt: None,
        }
    }

    pub fn float() -> CoreSchema {
        CoreSchema::Float {
            strict: None,
            allow_inf_nan: None,
            multiple_of: None,
            le: None,
            lt: None,
            ge: None,
            gt: None,
        }
    }

    pub fn bool() -> CoreSchema {
        CoreSchema::Bool { strict: None }
    }

    pub fn list(items: Option<CoreSchema>) -> CoreSchema {
        CoreSchema::List {
            items_schema: items.map(Box::new),
            min_length: None,
            max_length: None,
            strict: None,
        }
    }

    pub fn dict(keys: Option<CoreSchema>, values: Option<CoreSchema>) -> CoreSchema {
        CoreSchema::Dict {
            keys_schema: keys.map(Box::new),
            values_schema: values.map(Box::new),
            min_length: None,
            max_length: None,
            strict: None,
            fail_fast: None,
        }
    }

    pub fn literal(expected: Vec<Value>) -> CoreSchema {
        CoreSchema::Literal { expected }
    }

    pub fn nullable(schema: CoreSchema) -> CoreSchema {
        CoreSchema::Nullable {
            schema: Box::new(schema),
            strict: None,
        }
    }

    pub fn optional(schema: CoreSchema, default: Option<Value>) -> CoreSchema {
        CoreSchema::WithDefault {
            schema: Some(Box::new(schema)),
            default,
            validate_default: None,
            omit_on_error: None,
        }
    }

    /// A `typed-dict` schema from ordered fields.
    pub fn typed_dict(cls_name: impl Into<String>, fields: Vec<TypedDictField>) -> CoreSchema {
        CoreSchema::TypedDict {
            cls_name: Some(cls_name.into()),
            config: None,
            fields,
            extras_schema: None,
        }
    }

    pub fn field(name: impl Into<String>, schema: CoreSchema, required: bool) -> TypedDictField {
        TypedDictField {
            name: name.into(),
            schema: Box::new(schema),
            required,
            validation_alias: None,
        }
    }

    pub fn model(name: impl Into<String>, inner: CoreSchema) -> CoreSchema {
        CoreSchema::Model {
            name: Some(name.into()),
            config: None,
            schema: Box::new(inner),
        }
    }

    pub fn union(choices: Vec<CoreSchema>) -> CoreSchema {
        CoreSchema::Union { choices, mode: None }
    }

    pub fn date() -> CoreSchema {
        CoreSchema::Date { strict: None, constraints: TemporalConstraints::default() }
    }

    pub fn datetime() -> CoreSchema {
        CoreSchema::Datetime { strict: None, constraints: TemporalConstraints::default() }
    }
}
