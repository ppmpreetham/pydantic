//! Shared schema definitions (recursion support), mirroring the design of the
//! parent crate's Python-free `src/definitions.rs`.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// A reference to a definition that may not be built yet (created while the
/// definition itself is being built — this is what makes recursive models
/// work).
pub struct DefinitionRef<T> {
    slot: Arc<OnceLock<T>>,
}

impl<T> Clone for DefinitionRef<T> {
    fn clone(&self) -> Self {
        Self {
            slot: self.slot.clone(),
        }
    }
}

impl<T> DefinitionRef<T> {
    pub fn get(&self) -> Option<&T> {
        self.slot.get()
    }

    /// The underlying shared slot (used by `definition-ref` validators).
    pub(crate) fn slot(&self) -> Arc<OnceLock<T>> {
        self.slot.clone()
    }
}

/// Collects definitions during the build pass.
pub struct DefinitionsBuilder<T> {
    slots: HashMap<String, Arc<OnceLock<T>>>,
}

impl<T> Default for DefinitionsBuilder<T> {
    fn default() -> Self {
        Self {
            slots: HashMap::new(),
        }
    }
}

impl<T: Clone> DefinitionsBuilder<T> {
    /// Get (or create) the slot for `key` and hand back a reference to it.
    pub fn get_definition(&mut self, key: &str) -> DefinitionRef<T> {
        let slot = self
            .slots
            .entry(key.to_string())
            .or_insert_with(|| Arc::new(OnceLock::new()))
            .clone();
        DefinitionRef { slot }
    }

    /// Define `key` as `value`; the slot must already exist (i.e. someone
    /// referenced it while building, as pydantic always does).
    pub fn define(&mut self, key: &str, value: T) -> Result<(), SchemaError> {
        match self.slots.get(key) {
            Some(slot) => {
                slot.set(value)
                    .map_err(|_| SchemaError(format!("duplicate definition: '{key}'")))?;
                Ok(())
            }
            None => Err(SchemaError(format!("invalid definition: '{key}' was not referenced before being defined"))),
        }
    }

    /// Verify every referenced definition was actually defined; call before
    /// `finish` so unresolved refs fail at build time, not validate time.
    pub fn verify_all(&self) -> SchemaResult<()> {
        for (key, slot) in &self.slots {
            if slot.get().is_none() {
                return Err(SchemaError(format!("definition '{key}' was referenced but never defined")));
            }
        }
        Ok(())
    }

    pub fn finish(self) -> Definitions<T> {
        Definitions {
            slots: self.slots,
        }
    }
}

/// Frozen set of definitions available at validation time.
pub struct Definitions<T> {
    slots: HashMap<String, Arc<OnceLock<T>>>,
}

impl<T> Definitions<T> {
    pub fn get(&self, key: &str) -> Option<DefinitionRef<T>> {
        self.slots.get(key).map(|slot| DefinitionRef { slot: slot.clone() })
    }
}

/// Error raised while compiling a schema (mirrors `SchemaError` upstream).
#[derive(Debug, Clone)]
pub struct SchemaError(pub String);

impl std::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SchemaError {}

pub type SchemaResult<T> = Result<T, SchemaError>;
