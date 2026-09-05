# pydantic-core-kernel

The **pure-Rust, Python-free kernel** of [pydantic-core](https://github.com/pydantic/pydantic-core):
schema-driven validation and serialization with **zero Python dependency**
(no pyo3, no interpreter, no GIL). It can be imported into any Rust project —
web servers, CLIs, embedded, wasm — while keeping the behavior of
`_pydantic_core` 1:1 for the subset it covers.

```
pydantic-core/
├── src/            # the PyO3 extension (unchanged, Python-facing)
└── kernel/         # this crate — the decoupled engine, no pyo3 anywhere
```

## Why this exists

pydantic-core's Rust engine is deliberately abstracted over its two input
models (Python objects and jiter JSON values) behind the `Input<'py>` trait —
but the *public surface* (`SchemaValidator`, `CombinedValidator`,
`ValResult<Py<PyAny>>`) is welded to CPython. Projects that already have the
data as Rust values or raw JSON (e.g. a Rust HTTP framework) still have to
cross into Python and back for every request.

The kernel cuts that wire: the same engine logic, compiled as an ordinary
Rust library.

## Quick start

```rust
use pydantic_core_kernel::{CompiledSchema, CoreSchema, SerializeConfig, Value};

// Build once at startup (build a schema in Rust, or deserialize one from
// JSON — see "Using pydantic core schemas" below).
let schema = CoreSchema::model(
    "User",
    CoreSchema::typed_dict("User", vec![
        CoreSchema::field("name", CoreSchema::str(), true),
        CoreSchema::field("age", CoreSchema::int(), false),
    ]),
);
let compiled = CompiledSchema::with_title(&schema, None, "User")?;

// Per request: raw JSON bytes in, Value out — no Python round-trip.
let value = compiled.validate_json(br#"{"name": "Anne", "age": "42"}"#)?;
assert_eq!(value.get("age"), Some(&Value::Int(42i64.into())));

// Errors are pydantic errors, byte for byte.
let err = compiled.validate_json(br#"{"name": 123}"#).unwrap_err();
assert_eq!(
    err.display_string(),
    "1 validation error for User\nname\n  \
     Input should be a valid string [type=string_type, input_value=123, input_type=int]"
);
for detail in err.errors() {
    // {type, loc, msg, input, ctx, url} — the exact `ValidationError.errors()` dict
}
let json = compiled.serialize_json(&value, &SerializeConfig::default())?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Architecture: how the decoupling works

| pydantic-core (PyO3)                 | kernel (pure Rust)                              |
| ------------------------------------ | ----------------------------------------------- |
| `Py<PyAny>` inputs/outputs           | [`Value`] (jiter-shaped data model + bytes/temporal) |
| `Input<'py>` trait (2 impls)         | [`Value`] + `InputKind` in the validation state |
| `CombinedValidator` + `enum_dispatch`| [`validators::KValidator`] + hand dispatch      |
| `build_validator(PyDict)`            | `build_validator(&CoreSchema)` (serde AST)      |
| `DefinitionsBuilder<Arc<CombinedValidator>>` | same design, Python-free                 |
| `ValError`/`ValLineError`/`ErrorType`| identical port (templates copied verbatim)      |
| `Exactness`/smart-union scoring      | identical port of `validate_smart`              |
| `SchemaValidator.validate_json`      | `CompiledSchema::validate_json` (jiter parse)   |
| `SchemaSerializer`                   | `CompiledSchema::serialize_json` (subset)       |

The load-bearing parity details ported from the parent:

- **Coercion rules** — `input_python.rs` / `input_json.rs` semantics per
  `InputKind`, including exactness (`Exact`/`Strict`/`Lax`), `str_as_int`
  (with underscore stripping and leading-zero rules), `float_as_int`,
  `str_as_bool` tables, and bytes decode modes (utf8/base64/hex, URL-safe
  first with standard fallback).
- **Error model** — `ErrorType` names, python/json message templates, `ctx`
  dicts, pluralization, reversed `Location` storage, and the
  `N validation error(s) for Title` display format with
  `input_value=`/`input_type=` (Python-style reprs, 50-byte truncation).
- **Smart union** — exact port of `validate_smart`: `fields_set_count` as the
  primary metric, `Exactness` as tie-breaker, `Omit` promotion, error labels
  from `get_name()`.
- **Typed-dict/model** — field lookup with `validation_alias` + `loc_by_alias`,
  `total`, extra behaviors (`allow`/`ignore`/`forbid`, extras validated by
  `extras_schema`), `fields_set` counting only validated fields, defaults
  via `default_value`, `ModelType` type-check with exactness floor.
- **JSON parsing** — [jiter](https://crates.io/crates/jiter), the same parser
  pydantic uses: insertion order + duplicate keys preserved, arbitrary-size
  ints, identical number laxity.

## Coverage (v0.1)

**Validators:** `str` (constraints: pattern/min/max/strip/to_upper/to_lower/
ascii_only/coerce_numbers_to_str), `int` (ge/le/gt/lt/multiple_of), `float`
(same + allow_inf_nan), `bool`, `none`, `bytes` (modes + lengths), `list`,
`set` (dedup), `dict` (keys/values/lengths/fail_fast), `literal`, `enum`,
`nullable`, `with-default`, `typed-dict`, `model`/`model-fields`, `union`
(smart + left-to-right), `tagged-union` (lookup-path discriminators), `json`,
`json-or-python`, `lax-or-strict`, `definition-ref` + `definitions`
(recursive models), `date`, `time`, `datetime`, `timedelta` (speedate).

**Serialization:** model fields with aliases, `exclude_none`, extra passthrough,
inferred primitives, temporal ISO strings — enough for request/response models.

**Not yet (falls back to an explicit build error, never silent wrongness):**
function validators (before/after/wrap), `call`, `generator`, `is-instance`,
Python `Enum` classes with non-primitive members, dataclasses/named-tuples,
URLs/UUIDs/decimals, `include`/`exclude` serialization filters, custom error
functions. The error model ships the full templates for these types so
adding them is incremental.

## Using pydantic core schemas

A `__pydantic_core_schema__` dict is data (as long as the model uses no
function validators). From a PyO3 app, convert it with `pythonize` into a
`serde_json::Value` and `CoreSchema::deserialize` it — field names match the
core schema keys exactly. Field/definition maps deserialize as *ordered*
pairs, so declaration order (which drives output order and error order) is
preserved when serde_json's `preserve_order` feature is enabled by the caller.

## Testing / parity

`kernel/tests/equivalence.rs` ports behavior vectors from the parent's test
suite — same inputs, same values, same error `type`/`loc`/`msg`/`ctx`/`url`,
same `Display` output. Run:

```bash
cargo test -p pydantic-core-kernel
```

The parent crate is unaffected: it remains the workspace root and its Python
behavior is untouched (`cargo check` at the workspace root verifies).

## Using it in another repo (e.g. fasterapi)

```toml
[dependencies]
pydantic-core-kernel = { path = "../pydantic/pydantic-core/kernel" }
# or, once published / vendored:
# pydantic-core-kernel = { git = "https://github.com/pydantic/pydantic" }
```

Recommended pattern for a Rust HTTP framework:

1. **Compile at registration time** — walk each route's request model,
   deserialize its core schema (or build one in Rust), and store the
   `CompiledSchema` in the route. Do not compile per request.
2. **Validate the body in Rust** — `compiled.validate_json(body_bytes)`
   replaces the `validate_json` Python call; on error,
   `err.errors()` serializes directly to the 422 response payload.
3. **Serialize responses in Rust** — `compiled.serialize_json` replaces the
   `model_dump_json` Python call for models the kernel covers.
4. **Fall back explicitly** — if compilation fails (function validators etc.),
   keep the existing Python path. Never mix per-request.

### fasterapi integration (already in place, opt-in)

`fasterapi` consumes the kernel through a single self-contained file:

- `fasterapi/src/ffi/kernel_validation.rs` — everything lives here: schema
  compilation cache (keyed by model class), nested-model detection, body
  validation, and Rust-built 422 responses.
- Wiring in existing sources is minimal and marked for removal:
  - `src/ffi/mod.rs`: one line — `pub mod kernel_validation;`
  - `src/ffi/pydantic.rs`: one marked block in `validate_json_with_pydantic`
    calling `maybe_validate_with_kernel(...)` first.
  - `Cargo.toml`: the `pydantic-core-kernel` path dep + `serde_json`.

Behavior is controlled by the environment flag **`FASTRAPI_KERNEL_VALIDATION=1`**
(off by default → identical to today):

- Invalid payloads: the 422 `detail` (same shape as
  `ValidationError.errors()`) is produced entirely in Rust — zero Python.
- Valid payloads for **flat** models: constructed via
  `Model.model_construct(**fields)` from the Rust-validated data — no
  pydantic validation call. Nested models fall back to Python until
  recursive construction is implemented.
- Schemas the kernel can't represent (function validators, non-JSON schema
  leaves) are detected at compile time and cached as "unsupported" → Python
  path, forever, for that model.

To remove the integration later: delete the file, the marked block, the
`mod` line, and the two Cargo.toml deps.
