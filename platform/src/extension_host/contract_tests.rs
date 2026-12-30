//! 规范清单契约与机器可读 JSON Schema 的一致性门禁。
//! 文档示例、Rust 校验器和 schema 必须接受相同的基础清单。

use serde_json::Value;

use keyide_plugin_api::{MANIFEST_SCHEMA_JSON, ManifestError, parse_manifest};

const DECLARATIVE: &str = include_str!("../../../docs/plugins/examples/declarative-todo.json");
const WASM: &str = include_str!("../../../docs/plugins/examples/wasm-analyzer.json");
const TRUSTED: &str = include_str!("../../../docs/plugins/examples/trusted-process.json");
const SANDBOXED: &str = include_str!("../../../docs/plugins/examples/sandboxed-process.json");
const SANDBOXED_CAPABILITIES: &str =
    include_str!("../../../docs/plugins/examples/sandboxed-process-capabilities.json");

fn schema_errors(validator: &jsonschema::Validator, text: &str) -> Vec<String> {
    let instance: Value = serde_json::from_str(text).expect("example is JSON");
    validator
        .iter_errors(&instance)
        .map(|error| format!("{}: {}", error.instance_path(), error))
        .collect()
}

#[test]
fn published_schema_and_rust_validator_accept_documented_examples() {
    let schema: Value = serde_json::from_str(MANIFEST_SCHEMA_JSON).expect("schema is JSON");
    let validator = jsonschema::validator_for(&schema).expect("schema is valid Draft 2020-12");
    for (name, text) in [
        ("declarative-todo", DECLARATIVE),
        ("wasm-analyzer", WASM),
        ("trusted-process", TRUSTED),
        ("sandboxed-process", SANDBOXED),
        ("sandboxed-process-capabilities", SANDBOXED_CAPABILITIES),
    ] {
        assert!(
            schema_errors(&validator, text).is_empty(),
            "{name} failed JSON Schema: {:?}",
            schema_errors(&validator, text)
        );
        parse_manifest(text).unwrap_or_else(|error| panic!("{name} failed contract: {error}"));
    }
}

#[test]
fn published_schema_rejects_unknown_top_level_fields() {
    let schema: Value = serde_json::from_str(MANIFEST_SCHEMA_JSON).expect("schema is JSON");
    let validator = jsonschema::validator_for(&schema).expect("schema is valid");
    let mut instance: Value = serde_json::from_str(DECLARATIVE).expect("example is JSON");
    instance["unexpectedProperty"] = Value::Bool(true);
    let text = serde_json::to_string(&instance).expect("serialize");
    assert!(!schema_errors(&validator, &text).is_empty());
    assert!(matches!(parse_manifest(&text), Err(ManifestError::Json(_))));
}
