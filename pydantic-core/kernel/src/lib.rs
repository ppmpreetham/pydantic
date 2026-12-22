//! # pydantic-core-kernel
//!
//! The pure-Rust kernel of [pydantic-core](https://github.com/pydantic/pydantic-core):
//! schema-driven validation and serialization with **zero Python dependency**.
//!
//! This crate mirrors the semantics of the `_pydantic_core` extension module —
//! the same coercion rules (lax/strict), the same error types, message
//! templates, locations and smart-union scoring — but the whole engine is
//! usable from any Rust project, with no Python interpreter involved.
//!
//! ## Quick start
//!
//! Build a schema once (from JSON, or with the Rust builders), then validate
//! per request:
//!
//! ```no_run
//! use pydantic_core_kernel::{CompiledSchema, CoreSchema, SerializeConfig, Value};
//!
//! // a FastAPI-style request model
//! let schema = CoreSchema::model(
//!     "User",
//!     CoreSchema::typed_dict("User", vec![
//!         CoreSchema::field("name", CoreSchema::str(), true),
//!         CoreSchema::field("age", CoreSchema::int(), false),
//!     ]),
//! );
//! let compiled = CompiledSchema::with_title(&schema, None, "User")?;
//!
//! // per request: raw JSON body in, Value out — no Python round-trip
//! let value = compiled.validate_json(br#"{"name": " Anne ", "age": "42"}"#)?;
//! let json = compiled.serialize_json(&value, &SerializeConfig::default())?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! ## Relationship to pydantic-core
//!
//! The parent crate (`_pydantic_core`) validates Python objects through a
//! PyO3 extension; this kernel is the decoupling of that engine's logic from
//! CPython. Parity notes and the coverage matrix live in `kernel/README.md`.

pub mod build;
pub mod definitions;
pub mod error;
pub mod json;
pub mod schema;
pub mod serialize;
pub mod state;
pub mod validators;
pub mod value;

pub use build::{build_validator, CompiledSchema};
pub use definitions::{DefinitionRef, Definitions, DefinitionsBuilder, SchemaError, SchemaResult};
pub use error::{
    ErrorDetail, ErrorType, InputKind, LocItem, Location, Number, ValError, ValLineError, ValidationError,
    ValResult, DEFAULT_ERROR_URL_PREFIX,
};
pub use schema::{CoreConfig, CoreSchema, ExtraBehavior, TemporalConstraints, TypedDictField};
pub use serialize::{SerError, SerializeConfig};
pub use state::{Exactness, ValidationState};
pub use value::{Int, Value};
