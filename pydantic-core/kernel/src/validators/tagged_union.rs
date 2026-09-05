//! Port of `src/validators/union.rs::TaggedUnionValidator` (lookup-paths
//! discriminators only — the function discriminator requires Python).

use std::sync::Arc;

use crate::error::{ErrorType, ValError, ValResult};
use crate::state::ValidationState;
use crate::value::Value;

use super::Validator;

/// Mirror of `TaggedUnionValidator` with `Discriminator::LookupPaths` — for
/// the JSON-facing kernel this is the single/multi-key string discriminator.
#[derive(Debug)]
pub struct TaggedUnionValidator {
    /// discriminator lookup keys, e.g. `["kind"]` for a field named `kind`
    pub discriminator: Vec<String>,
    pub discriminator_repr: String,
    pub choices: Vec<(String, Arc<super::KValidator>)>,
    pub tags_repr: String,
    pub name: String,
}

impl Validator for TaggedUnionValidator {
    fn validate(&self, input: &Value, state: &mut ValidationState) -> ValResult<Value> {
        // extract the tag value via the discriminator lookup keys
        let mut tag_value: Option<&Value> = None;
        for key in &self.discriminator {
            if let Some(v) = input.get(key) {
                tag_value = Some(v);
                break;
            }
        }

        let Some(tag_value) = tag_value else {
            return Err(ValError::new(
                ErrorType::UnionTagNotFound {
                    discriminator: self.discriminator_repr.clone(),
                },
                input,
            ));
        };

        // the tag must be a string (strict, mirroring the strict str lookup
        // of the discriminator upstream); non-string tags are "not found"
        let Value::Str(tag) = tag_value else {
            return Err(ValError::new(
                ErrorType::UnionTagNotFound {
                    discriminator: self.discriminator_repr.clone(),
                },
                input,
            ));
        };
        let choice = self
            .choices
            .iter()
            .find(|(candidate, _)| candidate == tag)
            .map(|(_, validator)| validator);

        match choice {
            Some(validator) => validator.validate(input, state),
            None => Err(ValError::new(
                ErrorType::UnionTagInvalid {
                    discriminator: self.discriminator_repr.clone(),
                    // ctx carries the raw tag; the template adds the quotes
                    tag: tag.clone(),
                    expected_tags: self.tags_repr.clone(),
                },
                input,
            )),
        }
    }

    fn get_name(&self) -> &str {
        &self.name
    }
}
