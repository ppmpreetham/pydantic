//! Port of `src/validators/definitions.rs` — resolves a shared definition at
//! validation time (this is what makes recursive models work).

use std::sync::{Arc, OnceLock};

use crate::error::ValResult;
use crate::state::ValidationState;
use crate::value::Value;

use super::Validator;

/// Mirror of `DefinitionRefValidator`. The slot is filled by the builder
/// before `CompiledSchema::new` returns, so resolution cannot fail later.
#[derive(Debug)]
pub struct DefinitionRefValidator {
    pub schema_ref: String,
    pub slot: Arc<OnceLock<Arc<super::KValidator>>>,
}

impl Validator for DefinitionRefValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        let validator = self
            .slot
            .get()
            .expect("definition must be resolved during CompiledSchema::new");
        validator.validate(input, state)
    }

    fn get_name(&self) -> &str {
        &self.schema_ref
    }
}
