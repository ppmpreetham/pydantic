//! Serialization — the kernel's subset of `src/serializers/`: model fields
//! with aliases, `exclude_none`, and inferred primitives. Output is JSON,
//! matching `model_dump_json` for the supported subset.

use crate::json::value_to_serde;
use crate::value::Value;

/// Serialization options (mirror of the runtime args of `model_dump_json`).
#[derive(Debug, Clone, Default)]
pub struct SerializeConfig {
    pub by_alias: bool,
    pub exclude_none: bool,
}

/// Serialization failure (mirrors `SerError` upstream conceptually).
#[derive(Debug, Clone)]
pub struct SerError(pub String);

impl std::fmt::Display for SerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SerError {}

/// Serialize a (typically validated) value to JSON. When `aliases` is given
/// (root-model schemas), object output uses model field order and alias keys.
pub fn to_json(
    value: &Value,
    config: &SerializeConfig,
    aliases: Option<&[(String, Option<String>)]>,
    extra_allowed: bool,
) -> Result<String, SerError> {
    let doc = match (aliases, value) {
        (Some(aliases), Value::Object(_)) => {
            let mut map = serde_json::Map::with_capacity(aliases.len());
            let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::with_capacity(aliases.len());
            for (name, alias) in aliases {
                if let Some(v) = value.get(name) {
                    if config.exclude_none && matches!(v, Value::Null) {
                        continue;
                    }
                    let key = if config.by_alias {
                        alias.as_deref().unwrap_or(name)
                    } else {
                        name.as_str()
                    };
                    map.insert(key.to_string(), value_to_serde(v));
                    seen.insert(name.as_str());
                }
            }
            if extra_allowed
                && let Value::Object(entries) = value
            {
                for (k, v) in entries {
                    if !seen.contains(k.as_str()) && !(config.exclude_none && matches!(v, Value::Null)) {
                        map.insert(k.clone(), value_to_serde(v));
                    }
                }
            }
            serde_json::Value::Object(map)
        }
        _ => value_to_serde(value),
    };
    serde_json::to_string(&doc).map_err(|e| SerError(e.to_string()))
}
