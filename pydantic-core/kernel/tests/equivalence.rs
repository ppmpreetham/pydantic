//! Equivalence tests: expectations ported from the parent crate's Python test
//! suite (`pydantic-core/tests/test_validators/*.py`) and the Rust semantics
//! of `input_python.rs` / `input_json.rs`. Each case asserts the same value,
//! error `type`, `loc`, `msg` and `ctx` the `_pydantic_core` extension
//! produces for the equivalent schema and JSON input.

use pydantic_core_kernel::{CompiledSchema, CoreSchema, LocItem, SerializeConfig, Value};
use serde_json::json;

/// Compile a schema from its JSON form — the same path consumers use when
/// converting a Python `__pydantic_core_schema__` dict via `pythonize`.
fn compile(schema_json: &serde_json::Value) -> CompiledSchema {
    let schema = CoreSchema::from_json(schema_json.clone()).expect("schema should load");
    CompiledSchema::with_title(&schema, None, "Model").expect("schema should compile")
}

fn compile_titled(schema_json: &serde_json::Value, title: &str) -> CompiledSchema {
    let schema = CoreSchema::from_json(schema_json.clone()).expect("schema should load");
    CompiledSchema::with_title(&schema, None, title).expect("schema should compile")
}

fn first_error(schema: &CompiledSchema, input: &[u8]) -> serde_json::Value {
    let e = schema.validate_json(input).err().expect("expected validation failure");
    let details = e.errors();
    assert_eq!(details.len(), 1, "expected exactly one error, got {:?}", details);
    serde_json::to_value(&details[0]).expect("serializable")
}

fn err_type(detail: &serde_json::Value) -> String {
    detail["type"].as_str().expect("type").to_string()
}

fn err_msg(detail: &serde_json::Value) -> String {
    detail["msg"].as_str().expect("msg").to_string()
}

// ---------------------------------------------------------------------------
// str
// ---------------------------------------------------------------------------

#[test]
fn test_str_basic() {
    let schema = compile(&json!({"type": "str"}));
    let v = schema.validate_json(b"\"foo\"").unwrap();
    assert_eq!(v, Value::Str("foo".into()));
}

#[test]
fn test_str_error() {
    let schema = compile(&json!({"type": "str"}));
    let d = first_error(&schema, b"123");
    assert_eq!(err_type(&d), "string_type");
    assert_eq!(err_msg(&d), "Input should be a valid string");
    assert_eq!(d["input"], json!(123));
}

#[test]
fn test_str_constrained_too_short_long() {
    let schema = compile(&json!({"type": "str", "min_length": 5}));
    let d = first_error(&schema, b"\"abc\"");
    assert_eq!(err_type(&d), "string_too_short");
    assert_eq!(err_msg(&d), "String should have at least 5 characters");
    assert_eq!(d["ctx"], json!({"min_length": 5}));

    let schema = compile(&json!({"type": "str", "max_length": 2}));
    let d = first_error(&schema, b"\"abc\"");
    assert_eq!(err_type(&d), "string_too_long");
    assert_eq!(err_msg(&d), "String should have at most 2 characters");
    // singular: min_length 1
    let schema = compile(&json!({"type": "str", "min_length": 1}));
    let d = first_error(&schema, b"\"\"");
    assert_eq!(err_msg(&d), "String should have at least 1 character");
}

#[test]
fn test_str_pattern() {
    let schema = compile(&json!({"type": "str", "pattern": "^[a-z]+$"}));
    let v = schema.validate_json(b"\"abc\"").unwrap();
    assert_eq!(v, Value::Str("abc".into()));
    let d = first_error(&schema, b"\"abC\"");
    assert_eq!(err_type(&d), "string_pattern_mismatch");
    assert_eq!(err_msg(&d), "String should match pattern '^[a-z]+$'");
    assert_eq!(d["ctx"], json!({"pattern": "^[a-z]+$"}));
}

#[test]
fn test_str_strip_and_case() {
    let schema = compile(&json!({"type": "str", "strip_whitespace": true, "to_upper": true}));
    let v = schema.validate_json(b"\"  foo  \"").unwrap();
    assert_eq!(v, Value::Str("FOO".into()));
}

#[test]
fn test_str_coerce_numbers() {
    // no coercion by default
    let schema = compile(&json!({"type": "str"}));
    let d = first_error(&schema, b"123");
    assert_eq!(err_type(&d), "string_type");
    // coerce_numbers_to_str
    let schema = compile(&json!({"type": "str", "coerce_numbers_to_str": true}));
    let v = schema.validate_json(b"123").unwrap();
    assert_eq!(v, Value::Str("123".into()));
    // bools are never coerced to str
    let d = first_error(&schema, b"true");
    assert_eq!(err_type(&d), "string_type");
}

#[test]
fn test_str_ascii_only() {
    let schema = compile(&json!({"type": "str", "ascii_only": true}));
    let d = first_error(&schema, "\"\u{e9}\"".as_bytes());
    assert_eq!(err_type(&d), "string_not_ascii");
    assert_eq!(err_msg(&d), "String should contain only ASCII characters");
}

// ---------------------------------------------------------------------------
// int
// ---------------------------------------------------------------------------

#[test]
fn test_int_basic_and_lax() {
    let schema = compile(&json!({"type": "int"}));
    assert_eq!(schema.validate_json(b"1").unwrap(), Value::Int(1i64.into()));
    // lax: string coercion (matches pydantic lax mode on the JSON path)
    assert_eq!(schema.validate_json(b"\"1\"").unwrap(), Value::Int(1i64.into()));
    assert_eq!(schema.validate_json(b"\" 1 \"").unwrap(), Value::Int(1i64.into()));
    assert_eq!(schema.validate_json(b"\"1_000\"").unwrap(), Value::Int(1000i64.into()));
    assert_eq!(schema.validate_json(b"\"1.0\"").unwrap(), Value::Int(1i64.into()));
    assert_eq!(schema.validate_json(b"true").unwrap(), Value::Int(1i64.into()));
}

#[test]
fn test_int_errors() {
    let schema = compile(&json!({"type": "int"}));
    let d = first_error(&schema, b"\"abc\"");
    assert_eq!(err_type(&d), "int_parsing");
    assert_eq!(
        err_msg(&d),
        "Input should be a valid integer, unable to parse string as an integer"
    );
    let d = first_error(&schema, b"1.5");
    assert_eq!(err_type(&d), "int_from_float");
    assert_eq!(err_msg(&d), "Input should be a valid integer, got a number with a fractional part");
    let d = first_error(&schema, b"\"1.5\"");
    assert_eq!(err_type(&d), "int_parsing");
    let d = first_error(&schema, b"null");
    assert_eq!(err_type(&d), "int_type");
    assert_eq!(err_msg(&d), "Input should be a valid integer");
}

#[test]
fn test_int_strict() {
    let schema = compile(&json!({"type": "int", "strict": true}));
    assert_eq!(schema.validate_json(b"1").unwrap(), Value::Int(1i64.into()));
    let d = first_error(&schema, b"\"1\"");
    assert_eq!(err_type(&d), "int_type");
    let d = first_error(&schema, b"true");
    assert_eq!(err_type(&d), "int_type");
}

#[test]
fn test_int_constrained() {
    let schema = compile(&json!({"type": "int", "ge": 18}));
    let d = first_error(&schema, b"17");
    assert_eq!(err_type(&d), "greater_than_equal");
    assert_eq!(err_msg(&d), "Input should be greater than or equal to 18");
    assert_eq!(d["ctx"], json!({"ge": 18}));

    let schema = compile(&json!({"type": "int", "le": 10}));
    let d = first_error(&schema, b"11");
    assert_eq!(err_type(&d), "less_than_equal");

    let schema = compile(&json!({"type": "int", "gt": 0}));
    let d = first_error(&schema, b"0");
    assert_eq!(err_type(&d), "greater_than");

    let schema = compile(&json!({"type": "int", "lt": 0}));
    let d = first_error(&schema, b"0");
    assert_eq!(err_type(&d), "less_than");

    let schema = compile(&json!({"type": "int", "multiple_of": 7}));
    let d = first_error(&schema, b"10");
    assert_eq!(err_type(&d), "multiple_of");
    assert_eq!(err_msg(&d), "Input should be a multiple of 7");

    // passing constraint
    let schema = compile(&json!({"type": "int", "ge": 18, "le": 100}));
    assert_eq!(schema.validate_json(b"42").unwrap(), Value::Int(42i64.into()));
}

// ---------------------------------------------------------------------------
// float
// ---------------------------------------------------------------------------

#[test]
fn test_float_basic() {
    let schema = compile(&json!({"type": "float"}));
    assert_eq!(schema.validate_json(b"1.5").unwrap(), Value::Float(1.5));
    assert_eq!(schema.validate_json(b"1").unwrap(), Value::Float(1.0));
    assert_eq!(schema.validate_json(b"\"1.5\"").unwrap(), Value::Float(1.5));
    let d = first_error(&schema, b"\"abc\"");
    assert_eq!(err_type(&d), "float_parsing");
}

#[test]
fn test_float_inf_nan() {
    // raw Infinity/NaN are not valid JSON - jiter (pydantic's parser)
    // rejects them at parse time, like SchemaValidator.validate_json upstream
    let schema = compile(&json!({"type": "float"}));
    let d = first_error(&schema, b"Infinity");
    assert_eq!(err_type(&d), "json_invalid");
    // allow_inf_nan governs float VALUES (the native path)
    let strict_schema = compile(&json!({"type": "float"}));
    let e = strict_schema
        .validate_value(&Value::Float(f64::INFINITY))
        .err()
        .unwrap();
    assert_eq!(e.errors()[0].r#type, "finite_number");
    let schema = compile(&json!({"type": "float", "allow_inf_nan": true}));
    let v = schema.validate_value(&Value::Float(f64::INFINITY)).unwrap();
    assert!(matches!(v, Value::Float(f) if f.is_infinite()));
}

// ---------------------------------------------------------------------------
// bool / none
// ---------------------------------------------------------------------------

#[test]
fn test_bool_lax() {
    let schema = compile(&json!({"type": "bool"}));
    assert_eq!(schema.validate_json(b"true").unwrap(), Value::Bool(true));
    assert_eq!(schema.validate_json(b"\"true\"").unwrap(), Value::Bool(true));
    assert_eq!(schema.validate_json(b"\"Yes\"").unwrap(), Value::Bool(true));
    assert_eq!(schema.validate_json(b"\"off\"").unwrap(), Value::Bool(false));
    assert_eq!(schema.validate_json(b"1").unwrap(), Value::Bool(true));
    assert_eq!(schema.validate_json(b"0").unwrap(), Value::Bool(false));
    let d = first_error(&schema, b"2");
    assert_eq!(err_type(&d), "bool_parsing");
    assert_eq!(err_msg(&d), "Input should be a valid boolean, unable to interpret input");
}

#[test]
fn test_bool_strict() {
    let schema = compile(&json!({"type": "bool", "strict": true}));
    assert_eq!(schema.validate_json(b"true").unwrap(), Value::Bool(true));
    let d = first_error(&schema, b"1");
    assert_eq!(err_type(&d), "bool_type");
    assert_eq!(err_msg(&d), "Input should be a valid boolean");
}

#[test]
fn test_none() {
    let schema = compile(&json!({"type": "none"}));
    assert_eq!(schema.validate_json(b"null").unwrap(), Value::Null);
    let d = first_error(&schema, b"1");
    assert_eq!(err_type(&d), "none_required");
    // JSON template override
    assert_eq!(err_msg(&d), "Input should be null");
}

// ---------------------------------------------------------------------------
// bytes
// ---------------------------------------------------------------------------

#[test]
fn test_bytes_utf8_and_base64() {
    let schema = compile(&json!({"type": "bytes"}));
    let v = schema.validate_json(b"\"foo\"").unwrap();
    assert_eq!(v, Value::Bytes(b"foo".to_vec()));

    let schema = compile(&json!({"type": "bytes", "mode": "base64"}));
    let v = schema.validate_json(b"\"aGVsbG8=\"").unwrap();
    assert_eq!(v, Value::Bytes(b"hello".to_vec()));
    let d = first_error(&schema, b"\"not!base64\"");
    assert_eq!(err_type(&d), "bytes_invalid_encoding");
}

// ---------------------------------------------------------------------------
// list / set
// ---------------------------------------------------------------------------

#[test]
fn test_list_items_and_loc() {
    let schema = compile(&json!({"type": "list", "items_schema": {"type": "int"}}));
    let v = schema.validate_json(b"[1, \"2\", 3]").unwrap();
    assert_eq!(v, Value::Array(vec![Value::Int(1i64.into()), Value::Int(2i64.into()), Value::Int(3i64.into())]));

    let e = schema.validate_json(b"[1, \"a\"]").err().unwrap();
    let details = e.errors();
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].r#type, "int_parsing");
    assert_eq!(details[0].loc, vec![LocItem::I(1)]);
}

#[test]
fn test_list_length() {
    let schema = compile(&json!({"type": "list", "items_schema": {"type": "int"}, "min_length": 3}));
    let d = first_error(&schema, b"[1, 2]");
    assert_eq!(err_type(&d), "too_short");
    assert_eq!(
        err_msg(&d),
        "List should have at least 3 items after validation, not 2"
    );
    assert_eq!(d["ctx"], json!({"field_type": "List", "min_length": 3, "actual_length": 2}));
}

#[test]
fn test_list_type_error() {
    let schema = compile(&json!({"type": "list"}));
    let d = first_error(&schema, b"123");
    assert_eq!(err_type(&d), "list_type");
    // JSON template override
    assert_eq!(err_msg(&d), "Input should be a valid array");
}

#[test]
fn test_set_dedup() {
    let schema = compile(&json!({"type": "set", "items_schema": {"type": "int"}}));
    let v = schema.validate_json(b"[1, 2, 1]").unwrap();
    assert_eq!(v, Value::Array(vec![Value::Int(1i64.into()), Value::Int(2i64.into())]));
}

// ---------------------------------------------------------------------------
// dict
// ---------------------------------------------------------------------------

#[test]
fn test_dict_basic() {
    let schema = compile(&json!({
        "type": "dict",
        "keys_schema": {"type": "str"},
        "values_schema": {"type": "int"},
    }));
    let v = schema.validate_json(b"{\"a\": 1, \"b\": \"2\"}").unwrap();
    assert_eq!(v.get("a"), Some(&Value::Int(1i64.into())));
    assert_eq!(v.get("b"), Some(&Value::Int(2i64.into())));

    let e = schema.validate_json(b"{\"a\": \"x\"}").err().unwrap();
    assert_eq!(e.errors()[0].r#type, "int_parsing");
    assert_eq!(e.errors()[0].loc, vec![LocItem::S("a".into())]);
}

// ---------------------------------------------------------------------------
// literal / enum
// ---------------------------------------------------------------------------

#[test]
fn test_literal() {
    let schema = compile(&json!({"type": "literal", "expected": ["a", "b"]}));
    assert_eq!(schema.validate_json(b"\"a\"").unwrap(), Value::Str("a".into()));
    let d = first_error(&schema, b"\"c\"");
    assert_eq!(err_type(&d), "literal_error");
    assert_eq!(err_msg(&d), "Input should be 'a' or 'b'");

    let schema = compile(&json!({"type": "literal", "expected": ["a", "b", "c"]}));
    let d = first_error(&schema, b"\"d\"");
    assert_eq!(err_msg(&d), "Input should be 'a', 'b' or 'c'");
}

#[test]
fn test_enum() {
    let schema = compile(&json!({"type": "enum", "members": ["red", "green"]}));
    let v = schema.validate_json(b"\"red\"").unwrap();
    assert_eq!(v, Value::Str("red".into()));
    let d = first_error(&schema, b"\"blue\"");
    assert_eq!(err_type(&d), "enum");
    assert_eq!(err_msg(&d), "Input should be 'red' or 'green'");
}

// ---------------------------------------------------------------------------
// nullable / optional (with-default)
// ---------------------------------------------------------------------------

#[test]
fn test_nullable() {
    let schema = compile(&json!({"type": "nullable", "schema": {"type": "int"}}));
    assert_eq!(schema.validate_json(b"null").unwrap(), Value::Null);
    assert_eq!(schema.validate_json(b"5").unwrap(), Value::Int(5i64.into()));
    let d = first_error(&schema, b"\"x\"");
    assert_eq!(err_type(&d), "int_parsing");
}

// ---------------------------------------------------------------------------
// typed-dict / model
// ---------------------------------------------------------------------------

fn user_schema() -> serde_json::Value {
    // the shape pydantic generates for a BaseModel with an optional field:
    // config on the model, inner model-fields; optional fields are wrapped
    // in with-default
    json!({
        "type": "model",
        "name": "User",
        "config": {"extra_behavior": "ignore"},
        "schema": {
            "type": "model-fields",
            "fields": {
                "name": {"type": "str"},
                "age": {"type": "with-default", "default": null, "schema": {"type": "int"}},
            },
        },
    })
}

#[test]
fn test_model_basic() {
    let schema = compile(&user_schema());
    let v = schema.validate_json(b"{\"name\": \"John\", \"age\": \"23\"}").unwrap();
    // field order follows schema order; lax coercion of "23"
    assert_eq!(v, Value::Object(vec![
        ("name".into(), Value::Str("John".into())),
        ("age".into(), Value::Int(23i64.into())),
    ]));
}

#[test]
fn test_model_missing_field() {
    let schema = compile_titled(&user_schema(), "User");
    let e = schema.validate_json(b"{\"age\": 1}").err().unwrap();
    let details = e.errors();
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].r#type, "missing");
    assert_eq!(details[0].msg, "Field required");
    assert_eq!(details[0].loc, vec![LocItem::S("name".into())]);
}

#[test]
fn test_model_wrong_type() {
    let schema = compile_titled(&user_schema(), "User");
    let d = first_error(&schema, b"123");
    assert_eq!(err_type(&d), "model_type");
    // JSON template for ModelType
    assert_eq!(err_msg(&d), "Input should be an object");
}

#[test]
fn test_model_display_matches_pydantic() {
    let schema = compile_titled(&user_schema(), "User");
    let e = schema.validate_json(b"{\"name\": 123}").err().unwrap();
    let display = e.display_string();
    assert_eq!(
        display,
        "1 validation error for User\nname\n  Input should be a valid string \
         [type=string_type, input_value=123, input_type=int]"
    );
}

#[test]
fn test_model_extra_forbid() {
    let schema = compile(&json!({
        "type": "model",
        "name": "User",
        "config": {"extra_behavior": "forbid"},
        "schema": {
            "type": "model-fields",
            "fields": {"name": {"type": "str"}},
        },
    }));
    let e = schema.validate_json(b"{\"name\": \"x\", \"extra_key\": 1}").err().unwrap();
    let details = e.errors();
    assert_eq!(details[0].r#type, "extra_forbidden");
    assert_eq!(details[0].msg, "Extra inputs are not permitted");
    assert_eq!(details[0].loc, vec![LocItem::S("extra_key".into())]);
    // input_value of the extra error is the extra value (mirrors upstream)
    assert_eq!(details[0].input, Some(Value::Int(1i64.into())));
}

#[test]
fn test_model_extra_allow() {
    let schema = compile(&json!({
        "type": "model",
        "name": "User",
        "config": {"extra_behavior": "allow"},
        "schema": {
            "type": "model-fields",
            "fields": {"name": {"type": "str"}},
        },
    }));
    let v = schema.validate_json(b"{\"name\": \"x\", \"other\": \"y\"}").unwrap();
    assert_eq!(v.get("other"), Some(&Value::Str("y".into())));
}

#[test]
fn test_model_alias() {
    let schema = compile(&json!({
        "type": "model",
        "name": "User",
        "schema": {
            "type": "typed-dict",
            "cls_name": "User",
            "fields": {
                "user_name": {"schema": {"type": "str"}, "required": true, "validation_alias": "userName"},
            },
        },
    }));
    let v = schema.validate_json(b"{\"userName\": \"x\"}").unwrap();
    // output uses the field name, not the alias
    assert_eq!(v.get("user_name"), Some(&Value::Str("x".into())));
    // errors point at the alias when loc_by_alias is true (default)
    let e = schema.validate_json(b"{}").err().unwrap();
    assert_eq!(e.errors()[0].loc, vec![LocItem::S("userName".into())]);
}

#[test]
fn test_model_default_value() {
    let schema = compile(&json!({
        "type": "model",
        "name": "User",
        "schema": {
            "type": "typed-dict",
            "cls_name": "User",
            "fields": {
                "name": {"schema": {"type": "str"}, "required": true},
                "age": {
                    "schema": {"type": "with-default", "default": 0, "schema": {"type": "int"}},
                    "required": false,
                },
            },
        },
    }));
    let v = schema.validate_json(b"{\"name\": \"x\"}").unwrap();
    assert_eq!(v.get("age"), Some(&Value::Int(0i64.into())));
}

#[test]
fn test_multiple_errors_and_url() {
    let schema = compile_titled(&user_schema(), "User");
    let e = schema.validate_json(b"{}").err().unwrap();
    let details = e.errors();
    assert_eq!(details.len(), 1); // age is optional; only name is missing
    assert_eq!(details[0].url, Some("https://errors.pydantic.dev/2/v/missing".into()));

    let schema = compile_titled(&json!({
        "type": "model",
        "name": "User",
        "schema": {
            "type": "model-fields",
            "fields": {
                "a": {"type": "int"},
                "b": {"type": "str"},
            },
        },
    }), "User");
    let e = schema.validate_json(b"{\"a\": \"x\", \"b\": 1}").err().unwrap();
    let details = e.errors();
    assert_eq!(details.len(), 2);
    assert_eq!(details[0].r#type, "int_parsing");
    assert_eq!(details[1].r#type, "string_type");
    let display = e.display_string();
    assert!(display.starts_with("2 validation errors for User\n"));
}

// ---------------------------------------------------------------------------
// union (smart scoring)
// ---------------------------------------------------------------------------

#[test]
fn test_union_smart_lax_vs_strict() {
    // int | str with JSON string "1": int is lax, str is strict → str wins
    let schema = compile(&json!({"type": "union", "choices": [{"type": "int"}, {"type": "str"}]}));
    let v = schema.validate_json(b"\"1\"").unwrap();
    assert_eq!(v, Value::Str("1".into()));
    // a real int goes to int
    let v = schema.validate_json(b"1").unwrap();
    assert_eq!(v, Value::Int(1i64.into()));
}

#[test]
fn test_union_exact_wins() {
    // bool | int: `true` is exact for bool, lax for int → bool wins
    let schema = compile(&json!({"type": "union", "choices": [{"type": "bool"}, {"type": "int"}]}));
    let v = schema.validate_json(b"true").unwrap();
    assert_eq!(v, Value::Bool(true));
}

#[test]
fn test_union_fields_set_count() {
    // two models: the one that matches more fields wins
    let schema = compile(&json!({
        "type": "union",
        "choices": [
            {"type": "model", "name": "A", "schema": {"type": "typed-dict", "cls_name": "A", "fields": {
                "a": {"schema": {"type": "int"}, "required": true},
            }}},
            {"type": "model", "name": "B", "schema": {"type": "typed-dict", "cls_name": "B", "fields": {
                "a": {"schema": {"type": "int"}, "required": true},
                "b": {"schema": {"type": "int"}, "required": true},
            }}},
        ],
    }));
    // input matches both schemas' required fields, but B sets more fields
    let v = schema.validate_json(b"{\"a\": 1, \"b\": 2}").unwrap();
    assert_eq!(v.get("b"), Some(&Value::Int(2i64.into())));
}

#[test]
fn test_union_left_to_right() {
    let schema = compile(&json!({
        "type": "union",
        "mode": "left-to-right",
        "choices": [{"type": "int"}, {"type": "str"}],
    }));
    let v = schema.validate_json(b"\"1\"").unwrap();
    assert_eq!(v, Value::Int(1i64.into()));
}

#[test]
fn test_union_error_labels() {
    let schema = compile(&json!({
        "type": "union",
        "choices": [{"type": "int"}, {"type": "bool"}],
    }));
    let e = schema.validate_json(b"\"abc\"").err().unwrap();
    let details = e.errors();
    assert_eq!(details.len(), 2);
    assert_eq!(details[0].loc, vec![LocItem::S("int".into())]);
    assert_eq!(details[1].loc, vec![LocItem::S("bool".into())]);
}

// ---------------------------------------------------------------------------
// tagged union
// ---------------------------------------------------------------------------

#[test]
fn test_tagged_union() {
    let schema = compile(&json!({
        "type": "tagged-union",
        "discriminator": "kind",
        "choices": {
            "cat": {"type": "model", "name": "Cat", "schema": {"type": "typed-dict", "cls_name": "Cat", "fields": {
                "kind": {"schema": {"type": "literal", "expected": ["cat"]}, "required": true},
                "meows": {"schema": {"type": "int"}, "required": true},
            }}},
            "dog": {"type": "model", "name": "Dog", "schema": {"type": "typed-dict", "cls_name": "Dog", "fields": {
                "kind": {"schema": {"type": "literal", "expected": ["dog"]}, "required": true},
                "barks": {"schema": {"type": "int"}, "required": true},
            }}},
        },
    }));
    let v = schema.validate_json(b"{\"kind\": \"dog\", \"barks\": 3}").unwrap();
    assert_eq!(v.get("barks"), Some(&Value::Int(3i64.into())));

    let d = first_error(&schema, b"{\"kind\": \"fish\", \"x\": 1}");
    assert_eq!(err_type(&d), "union_tag_invalid");
    assert_eq!(
        err_msg(&d),
        "Input tag 'fish' found using 'kind' does not match any of the expected tags: 'cat', 'dog'"
    );

    let d = first_error(&schema, b"{\"meows\": 1}");
    assert_eq!(err_type(&d), "union_tag_not_found");
    assert_eq!(err_msg(&d), "Unable to extract tag using discriminator 'kind'");
}

// ---------------------------------------------------------------------------
// temporal
// ---------------------------------------------------------------------------

#[test]
fn test_date_and_datetime() {
    let schema = compile(&json!({"type": "date"}));
    let v = schema.validate_json(b"\"2020-01-01\"").unwrap();
    assert!(matches!(v, Value::Date(d) if d.to_string() == "2020-01-01"));
    // upstream retypes the datetime-parse error (date.rs::date_from_datetime)
    let d = first_error(&schema, b"\"not-a-date\"");
    assert_eq!(err_type(&d), "date_from_datetime_parsing");

    let schema = compile(&json!({"type": "datetime"}));
    let v = schema.validate_json(b"\"2020-01-01T12:30:00Z\"").unwrap();
    assert!(matches!(v, Value::DateTime(_)));
    let d = first_error(&schema, b"true");
    assert_eq!(err_type(&d), "datetime_type");
}

/// Python-mode errors, the way consumers validate data `json.loads` produced.
fn python_error(schema: &CompiledSchema, input: &Value) -> serde_json::Value {
    let e = schema.validate_value(input).expect_err("expected validation failure");
    let details = e.errors();
    assert_eq!(details.len(), 1, "expected exactly one error, got {details:?}");
    serde_json::to_value(&details[0]).expect("serializable")
}

#[test]
fn test_datetime_from_numbers() {
    // int_as_datetime / float_as_datetime: lax numbers are UTC unix timestamps
    let schema = compile(&json!({"type": "datetime"}));
    let v = schema.validate_json(b"1700000000").unwrap();
    assert!(matches!(v, Value::DateTime(dt) if dt.to_string() == "2023-11-14T22:13:20Z"));
    let v = schema.validate_json(b"1700000000.5").unwrap();
    assert!(matches!(v, Value::DateTime(dt) if dt.time.microsecond == 500_000 && dt.time.tz_offset == Some(0)));
    // a number in a string is a UTC timestamp too
    let v = schema.validate_json(b"\"1700000000\"").unwrap();
    assert!(matches!(v, Value::DateTime(dt) if dt.time.tz_offset == Some(0)));
    // a JSON integer past i64 is not a number to the JSON parser
    let d = first_error(&schema, b"100000000000000000000");
    assert_eq!(err_type(&d), "datetime_type");
    // Python reads it as a float, which is out of range
    let big = Value::Int(pydantic_core_kernel::Int::Big("100000000000000000000".parse().unwrap()));
    let d = python_error(&schema, &big);
    assert_eq!(err_type(&d), "datetime_parsing");
    assert_eq!(
        err_msg(&d),
        "Input should be a valid datetime, dates after 9999 are not supported as unix timestamps"
    );
    // strict mode takes only strings from JSON
    let strict = compile(&json!({"type": "datetime", "strict": true}));
    assert_eq!(err_type(&first_error(&strict, b"1700000000")), "datetime_type");
}

#[test]
fn test_date_from_numbers() {
    let schema = compile(&json!({"type": "date"}));
    let v = schema.validate_json(b"0").unwrap();
    assert!(matches!(v, Value::Date(d) if d.to_string() == "1970-01-01"));
    let d = first_error(&schema, b"1700000000");
    assert_eq!(err_type(&d), "date_from_datetime_inexact");
    assert_eq!(err_type(&first_error(&schema, b"true")), "date_type");
}

#[test]
fn test_time_from_numbers() {
    let schema = compile(&json!({"type": "time"}));
    let v = schema.validate_json(b"3600").unwrap();
    assert!(matches!(v, Value::Time(t) if (t.hour, t.minute, t.tz_offset) == (1, 0, Some(0))));
    let v = schema.validate_json(b"3600.5").unwrap();
    assert!(matches!(v, Value::Time(t) if t.microsecond == 500_000));
    let d = first_error(&schema, b"-1");
    assert_eq!(
        err_msg(&d),
        "Input should be in a valid time format, time in seconds should be positive"
    );
    // speedate's documentation is the error text, not its variant name
    let d = first_error(&schema, b"\"3600\"");
    assert_eq!(
        err_msg(&d),
        "Input should be in a valid time format, input is too short"
    );
    assert_eq!(err_type(&first_error(&schema, b"true")), "time_type");
}

#[test]
fn test_timedelta_from_numbers() {
    let schema = compile(&json!({"type": "timedelta"}));
    let v = schema.validate_json(b"10").unwrap();
    assert!(matches!(v, Value::Duration(d) if d.positive && (d.day, d.second) == (0, 10)));
    let v = schema.validate_json(b"-3").unwrap();
    assert!(matches!(v, Value::Duration(d) if !d.positive && d.second == 3));
    let v = schema.validate_json(b"1.5").unwrap();
    assert!(matches!(v, Value::Duration(d) if (d.second, d.microsecond) == (1, 500_000)));
    // JSON mode calls it a duration, Python mode a timedelta
    let d = first_error(&schema, b"\"10\"");
    assert_eq!(
        err_msg(&d),
        "Input should be a valid duration, \"day\" identifier in duration not correctly formatted"
    );
    let d = python_error(&schema, &Value::Str("10".to_owned()));
    assert_eq!(
        err_msg(&d),
        "Input should be a valid timedelta, \"day\" identifier in duration not correctly formatted"
    );
    let too_large = "Input should be a valid timedelta, durations may not exceed 999,999,999 days";
    assert_eq!(err_msg(&python_error(&schema, &Value::Float(1e300))), too_large);
    assert_eq!(
        err_type(&first_error(&schema, b"100000000000000000000")),
        "time_delta_type"
    );
    let big = Value::Int(pydantic_core_kernel::Int::Big("100000000000000000000".parse().unwrap()));
    assert_eq!(err_msg(&python_error(&schema, &big)), too_large);
    // a Python bool is an int for timedelta; a JSON one is not a number
    let v = schema.validate_value(&Value::Bool(true)).unwrap();
    assert!(matches!(v, Value::Duration(d) if d.second == 1));
    assert_eq!(err_type(&first_error(&schema, b"true")), "time_delta_type");
}

#[test]
fn test_temporal_constraints_are_refused() {
    // the kernel does not check these, so the schema must not compile
    for schema in [
        json!({"type": "date", "gt": "2020-01-01"}),
        json!({"type": "date", "now_op": "past"}),
        json!({"type": "datetime", "tz_constraint": "aware"}),
        json!({"type": "datetime", "microseconds_precision": "error"}),
        json!({"type": "time", "le": "12:00:00"}),
        json!({"type": "timedelta", "ge": 5.0}),
        json!({"type": "date", "val_temporal_unit": "milliseconds"}),
    ] {
        let parsed: CoreSchema = serde_json::from_value(schema.clone()).expect("schema should deserialize");
        assert!(
            CompiledSchema::with_title(&parsed, None, "Model").is_err(),
            "{schema} should be refused"
        );
    }
    // pydantic's defaults are what the kernel implements
    compile(&json!({"type": "datetime", "microseconds_precision": "truncate", "val_temporal_unit": "infer"}));
}

#[test]
fn test_repeated_json_keys() {
    // like json.loads: the first position and the last value win
    let schema = compile(&json!({"type": "typed-dict", "fields": {
        "x": {"schema": {"type": "int"}, "required": true}
    }}));
    assert_eq!(
        schema.validate_json(br#"{"x": "bad", "x": 2}"#).unwrap().get("x"),
        Some(&Value::Int(2i64.into()))
    );
    assert_eq!(
        err_type(&first_error(&schema, br#"{"x": 1, "x": "bad"}"#)),
        "int_parsing"
    );

    let schema = compile(&json!({"type": "dict", "max_length": 2}));
    let v = schema.validate_json(br#"{"a": 1, "a": 2, "b": 3}"#).unwrap();
    assert_eq!(
        v,
        Value::Object(vec![
            ("a".to_owned(), Value::Int(2i64.into())),
            ("b".to_owned(), Value::Int(3i64.into()))
        ])
    );
    // objects past the scan limit use an index
    let keys: String = (0..20).map(|i| format!("\"k{i}\": {i}, ")).collect();
    let json = format!("{{{keys}\"k3\": 99}}");
    let Value::Object(entries) = compile(&json!({"type": "dict"}))
        .validate_json(json.as_bytes())
        .unwrap()
    else {
        panic!("expected an object");
    };
    assert_eq!(entries.len(), 20);
    assert_eq!(entries[3], ("k3".to_owned(), Value::Int(99i64.into())));
}

#[test]
fn test_temporal_config_options_are_refused() {
    // upstream reads these from the model config too
    for config in [
        json!({"val_temporal_unit": "milliseconds"}),
        json!({"microseconds_precision": "error"}),
    ] {
        let schema: CoreSchema = serde_json::from_value(json!({"type": "datetime"})).unwrap();
        let config: pydantic_core_kernel::CoreConfig = serde_json::from_value(config.clone()).unwrap();
        assert!(
            CompiledSchema::with_title(&schema, Some(&config), "Model").is_err(),
            "{config:?} should be refused"
        );
    }
    let schema: CoreSchema = serde_json::from_value(json!({"type": "timedelta"})).unwrap();
    let config: pydantic_core_kernel::CoreConfig =
        serde_json::from_value(json!({"val_temporal_unit": "infer", "microseconds_precision": "truncate"})).unwrap();
    assert!(CompiledSchema::with_title(&schema, Some(&config), "Model").is_ok());
}

#[test]
fn test_year_zero_is_rejected() {
    let date = compile(&json!({"type": "date"}));
    let datetime = compile(&json!({"type": "datetime"}));
    let d = first_error(&date, b"\"0000-01-01\"");
    assert_eq!(err_type(&d), "date_parsing");
    assert_eq!(
        err_msg(&d),
        "Input should be a valid date in the format YYYY-MM-DD, year 0 is out of range"
    );
    assert_eq!(err_type(&first_error(&date, b"-62167219200000")), "date_parsing");
    let d = first_error(&datetime, b"\"0000-01-01T00:00:00\"");
    assert_eq!(err_msg(&d), "Input should be a valid datetime, year 0 is out of range");
    assert!(date.validate_json(b"\"0001-01-01\"").is_ok());
}

#[test]
fn test_duration_below_timedelta_min_is_rejected() {
    let schema = compile(&json!({"type": "timedelta"}));
    for input in [&b"-86399999913601"[..], b"-86399999913601.0"] {
        assert_eq!(err_type(&first_error(&schema, input)), "time_delta_parsing");
    }
    assert!(schema.validate_json(b"-86399999913600").is_ok());
    // timedelta.max is 999999999 days, 23:59:59.999999, so the positive side keeps the remainder
    assert!(schema.validate_json(b"86399999913601").is_ok());
}

#[test]
fn test_repeated_keys_in_deserialized_values() {
    let value: Value = serde_json::from_str(r#"{"a": 1, "b": 2, "a": 3}"#).unwrap();
    assert_eq!(
        value,
        Value::Object(vec![
            ("a".to_owned(), Value::Int(3i64.into())),
            ("b".to_owned(), Value::Int(2i64.into()))
        ])
    );
}

#[test]
fn test_config_unit_is_checked_despite_schema_unit() {
    // upstream reads val_temporal_unit only from the config
    let schema: CoreSchema = serde_json::from_value(json!({"type": "datetime", "val_temporal_unit": "infer"})).unwrap();
    let config: pydantic_core_kernel::CoreConfig =
        serde_json::from_value(json!({"val_temporal_unit": "milliseconds"})).unwrap();
    assert!(CompiledSchema::with_title(&schema, Some(&config), "Model").is_err());
}

#[test]
fn test_deserialized_numbers_round_trip() {
    for text in [
        "1",
        "-5",
        "18446744073709551616",
        "100000000000000000000",
        "1.5",
        "[1.5, 18446744073709551616]",
    ] {
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(
            serde_json::to_string(&value).unwrap(),
            text.replace(", ", ","),
            "{text}"
        );
    }
    let value: Value = serde_json::from_str("18446744073709551616").unwrap();
    assert!(matches!(value, Value::Int(pydantic_core_kernel::Int::Big(_))));
    let value: Value = serde_json::from_str("1.5").unwrap();
    assert_eq!(value, Value::Float(1.5));
}

/// Whether a schema loads and compiles, the way a consumer sees it.
fn builds(schema_json: serde_json::Value) -> bool {
    CoreSchema::from_json(schema_json)
        .and_then(|schema| CompiledSchema::with_title(&schema, None, "Model"))
        .is_ok()
}

#[test]
fn test_unknown_schema_keys_are_refused() {
    // options the kernel does not read must not be ignored
    assert!(!builds(json!({"type": "str", "regex_engine": "python-re"})));
    assert!(!builds(
        json!({"type": "union", "choices": [{"type": "int"}, {"type": "str"}], "custom_error_type": "x"})
    ));
    assert!(!builds(
        json!({"type": "list", "items_schema": {"type": "int", "strict": true, "fail_fast": true}})
    ));
    assert!(!builds(
        json!({"type": "model", "schema": {"type": "model-fields", "fields": {}}, "config": {"hide_input_in_errors": true}})
    ));
    assert!(!builds(json!({"type": "decimal"})));
    // keys that never change validation, and data that only looks like a schema
    assert!(builds(
        json!({"type": "int", "ref": "x", "metadata": {"anything": 1}, "serialization": {"type": "function-plain"}})
    ));
    assert!(builds(
        json!({"type": "with-default", "schema": {"type": "dict"}, "default": {"type": "not-a-schema"}})
    ));
    assert!(builds(
        json!({"type": "model", "schema": {"type": "model-fields", "fields": {}}, "config": {"title": "M", "ser_json_timedelta": "float"}})
    ));
}

#[test]
fn test_python_built_defaults() {
    let factory_field = json!({"type": "with-default", "schema": {"type": "list"}, "default_factory": "python"});
    // a typed dict returns its defaults as they are, so it cannot use one built in Python
    assert!(!builds(json!({"type": "typed-dict", "fields": {
        "items": {"type": "typed-dict-field", "schema": factory_field, "required": false}
    }})));
    // a model leaves a missing field out for the caller to build
    let schema = compile(&json!({"type": "model", "schema": {"type": "model-fields", "fields": {
        "items": {"type": "model-field", "schema": factory_field}
    }}}));
    assert!(schema.validate_json(b"{}").is_ok());
}

#[test]
fn test_typed_dict_field_alias_lists_are_refused() {
    for alias in [json!(["x", "y"]), json!([["p", 0]])] {
        assert!(!builds(json!({"type": "typed-dict", "fields": {
            "a": {"type": "typed-dict-field", "schema": {"type": "int"}, "validation_alias": alias}
        }})));
    }
}

#[test]
fn test_typed_dict_schema_extra_behavior() {
    // the schema's own extra_behavior wins over the config, as upstream
    let schema = compile(&json!({"type": "typed-dict", "extra_behavior": "forbid", "fields": {
        "a": {"type": "typed-dict-field", "schema": {"type": "int"}}
    }}));
    assert_eq!(
        err_type(&first_error(&schema, br#"{"a": 1, "b": 2}"#)),
        "extra_forbidden"
    );
}

#[test]
fn test_enum_uses_python_equality() {
    // pydantic matches enum values with Python `==`
    let ints = compile(&json!({"type": "enum", "members": [1, "b"]}));
    for input in [&b"1"[..], b"1.0", b"true"] {
        assert_eq!(ints.validate_json(input).unwrap(), Value::Int(1i64.into()), "{input:?}");
    }
    assert!(ints.validate_json(b"\"1\"").is_err());
    assert!(ints.validate_json(b"2.5").is_err());
    let floats = compile(&json!({"type": "enum", "members": [1.0, 2.5]}));
    assert_eq!(floats.validate_json(b"1").unwrap(), Value::Float(1.0));
    assert_eq!(floats.validate_json(b"true").unwrap(), Value::Float(1.0));
    assert_eq!(floats.validate_json(b"2.5").unwrap(), Value::Float(2.5));
    // a str enum matches like a plain one; int enums also take numeric strings, so they are refused
    assert!(builds(json!({"type": "enum", "members": ["r"], "sub_type": "str"})));
    assert!(!builds(json!({"type": "enum", "members": [1], "sub_type": "int"})));
}

#[test]
fn test_big_int_serializes_as_number() {
    let big = Value::Int(pydantic_core_kernel::Int::Big("100000000000000000000".parse().unwrap()));
    assert_eq!(serde_json::to_string(&big).unwrap(), "100000000000000000000");
}

#[test]
fn test_trailing_json_data() {
    assert!(compile(&json!({"type": "int"})).validate_json(b"1 2").is_err());
    assert!(compile(&json!({"type": "int"})).validate_json(b" 1 \n").is_ok());
}

// ---------------------------------------------------------------------------
// definitions / recursion
// ---------------------------------------------------------------------------

#[test]
fn test_recursive_model() {
    let schema = compile(&json!({
        "type": "definitions",
        "definitions": {
            "node": {
                "type": "model",
                "name": "Node",
                "schema": {"type": "typed-dict", "cls_name": "Node", "fields": {
                    "value": {"schema": {"type": "int"}, "required": true},
                    "next": {"schema": {
                        "type": "nullable",
                        "schema": {"type": "definition-ref", "schema_ref": "node"},
                    }, "required": false},
                }},
            },
        },
        "schema": {"type": "definition-ref", "schema_ref": "node"},
    }));
    let v = schema
        .validate_json(b"{\"value\": 1, \"next\": {\"value\": 2, \"next\": null}}")
        .unwrap();
    assert_eq!(v.get("value"), Some(&Value::Int(1i64.into())));
    let next = v.get("next").unwrap();
    assert_eq!(next.get("value"), Some(&Value::Int(2i64.into())));
}

// ---------------------------------------------------------------------------
// serialization
// ---------------------------------------------------------------------------

#[test]
fn test_serialize_model_json() {
    let schema = compile_titled(&user_schema(), "User");
    let v = schema.validate_json(b"{\"name\": \"John\", \"age\": 23}").unwrap();
    let out = schema.serialize_json(&v, &SerializeConfig::default()).unwrap();
    assert_eq!(out, r#"{"name":"John","age":23}"#);

    // exclude_none
    let v = schema.validate_json(b"{\"name\": \"John\"}").unwrap();
    let out = schema
        .serialize_json(&v, &SerializeConfig { by_alias: false, exclude_none: true })
        .unwrap();
    assert_eq!(out, r#"{"name":"John"}"#);
}

// ---------------------------------------------------------------------------
// schema-from-JSON (the pythonize path)
// ---------------------------------------------------------------------------

#[test]
fn test_schema_from_json_document() {
    // exercises CoreSchema's Deserialize impl end-to-end, including ordered
    // fields maps and nested schemas
    let doc = json!({
        "type": "model",
        "name": "Order",
        "config": {"extra_behavior": "forbid"},
        "schema": {
            "type": "model-fields",
            "fields": {
                "id": {"type": "int", "ge": 1},
                "status": {"type": "literal", "expected": ["open", "closed"]},
                "tags": {"type": "list", "items_schema": {"type": "str"}},
                "note": {"type": "with-default", "default": null, "schema": {"type": "str"}},
            },
        },
    });
    let schema = compile_titled(&doc, "Order");
    let v = schema
        .validate_json(b"{\"id\": 1, \"status\": \"open\", \"tags\": [\"a\"]}")
        .unwrap();
    assert_eq!(v.get("note"), Some(&Value::Null));

    let e = schema.validate_json(b"{\"id\": 0, \"status\": \"open\"}").err().unwrap();
    assert_eq!(e.errors()[0].r#type, "greater_than_equal");
    assert_eq!(e.errors()[0].loc, vec![LocItem::S("id".into())]);
}

#[test]
fn test_unsupported_function_validator_fails_at_build() {
    let doc = json!({
        "type": "function-before",
        "function": null,
        "schema": {"type": "str"},
    });
    let schema: CoreSchema = serde_json::from_value(doc).unwrap();
    let result = CompiledSchema::with_title(&schema, None, "M");
    assert!(result.is_err());
    assert!(result.err().unwrap().to_string().contains("function validators"));
}

// ---------------------------------------------------------------------------
// used-key semantics: an alias match does NOT mark the field name as used,
// so when both are present the field name is "extra" (upstream used_keys)
// ---------------------------------------------------------------------------

#[test]
fn test_alias_and_name_both_present_is_extra() {
    let schema = compile_titled(&json!({
        "type": "model",
        "name": "User",
        "config": {"extra_behavior": "forbid", "validate_by_name": true},
        "schema": {
            "type": "typed-dict",
            "cls_name": "User",
            "config": {"extra_behavior": "forbid", "validate_by_name": true},
            "fields": {
                "user_name": {"schema": {"type": "str"}, "required": true, "validation_alias": "userName"},
            },
        },
    }), "User");
    let e = schema.validate_json(b"{\"userName\": \"a\", \"user_name\": \"b\"}").err().unwrap();
    let details = e.errors();
    assert_eq!(details[0].r#type, "extra_forbidden");
    assert_eq!(details[0].loc, vec![LocItem::S("user_name".into())]);
    // alias alone is fine, name alone is fine (validate_by_name)
    assert!(schema.validate_json(b"{\"userName\": \"a\"}").is_ok());
    assert!(schema.validate_json(b"{\"user_name\": \"a\"}").is_ok());
}
