use super::*;
use serde_json::json;

const DECLARATIVE: &str = include_str!("../../../docs/plugins/examples/declarative-todo.json");
const WASM: &str = include_str!("../../../docs/plugins/examples/wasm-analyzer.json");
const TRUSTED: &str = include_str!("../../../docs/plugins/examples/trusted-process.json");
const SANDBOXED: &str = include_str!("../../../docs/plugins/examples/sandboxed-process.json");
const SANDBOXED_CAPABILITIES: &str =
    include_str!("../../../docs/plugins/examples/sandboxed-process-capabilities.json");

fn code_manifest() -> serde_json::Value {
    json!({
        "manifestVersion": 1,
        "id": "com.example.code",
        "name": "Example Code",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "wasm", "component": "plugin.wasm"},
        "activation": ["onStartup"]
    })
}

fn parse_value(value: serde_json::Value) -> Result<PluginManifest, ManifestError> {
    parse_manifest(&serde_json::to_string(&value).expect("serialize test manifest"))
}

fn violations(value: serde_json::Value) -> Vec<ContractViolation> {
    match parse_value(value) {
        Err(ManifestError::Invalid(issues)) => issues,
        other => panic!("expected validation violations, got: {other:?}"),
    }
}

fn assert_field(issues: &[ContractViolation], field_prefix: &str, fragment: &str) {
    assert!(
        issues
            .iter()
            .any(|issue| issue.field.starts_with(field_prefix) && issue.message.contains(fragment)),
        "expected violation at {field_prefix:?} containing {fragment:?}, got {issues:?}"
    );
}

#[test]
fn documented_examples_parse_and_report_their_runtime() {
    let todo = parse_manifest(DECLARATIVE).expect("declarative example");
    assert_eq!(todo.id, "com.example.todo");
    assert_eq!(todo.version.to_string(), "0.1.0");
    assert_eq!(todo.runtime, PluginRuntime::Declarative);
    assert_eq!(todo.contributes.commands.len(), 1);
    assert_eq!(todo.contributes.settings.len(), 2);

    let wasm = parse_manifest(WASM).expect("wasm example");
    assert_eq!(wasm.id, "com.example.analyzer");
    assert_eq!(wasm.version.to_string(), "1.2.0-beta.1");
    assert!(matches!(wasm.runtime, PluginRuntime::Wasm { .. }));
    assert_eq!(wasm.dependencies.len(), 1);
    assert_eq!(wasm.permissions.len(), 5);

    let trusted = parse_manifest(TRUSTED).expect("trusted example");
    assert!(matches!(
        trusted.runtime,
        PluginRuntime::TrustedProcess { .. }
    ));
    assert_eq!(trusted.activation, vec![PluginActivation::Startup]);

    let sandboxed = parse_manifest(SANDBOXED).expect("sandboxed example");
    assert!(matches!(
        sandboxed.runtime,
        PluginRuntime::SandboxedProcess { .. }
    ));
    assert_eq!(sandboxed.activation, vec![PluginActivation::Startup]);
    let broker = parse_manifest(SANDBOXED_CAPABILITIES).expect("sandboxed capability example");
    assert!(matches!(
        broker.runtime,
        PluginRuntime::SandboxedProcess { .. }
    ));
    assert_eq!(broker.permissions.len(), 5);
}

#[test]
fn unknown_fields_and_invalid_json_are_rejected() {
    let mut value = code_manifest();
    value["unexpected"] = json!(true);
    assert!(matches!(parse_value(value), Err(ManifestError::Json(_))));
    assert!(matches!(parse_manifest("{"), Err(ManifestError::Json(_))));
}

#[test]
fn manifest_and_api_versions_are_checked_separately() {
    let mut value = code_manifest();
    value["manifestVersion"] = json!(2);
    assert!(matches!(
        parse_value(value),
        Err(ManifestError::Incompatible(
            CompatibilityError::ManifestVersion {
                declared: 2,
                supported: 1
            }
        ))
    ));

    let mut value = code_manifest();
    value["apiVersion"] = json!(2);
    assert!(matches!(
        parse_value(value),
        Err(ManifestError::Incompatible(
            CompatibilityError::ApiVersion {
                declared: 2,
                supported: &[1]
            }
        ))
    ));

    let mut future = parse_manifest(&code_manifest().to_string()).unwrap();
    future.api_version = 2;
    let future_host = HostContract::new(1, &[1, 2]);
    assert!(check_compatibility(&future, future_host).is_ok());
}

#[test]
fn plugin_id_must_be_reverse_dns_and_globally_scoped() {
    let mut value = code_manifest();
    value["id"] = json!("local");
    assert_field(&violations(value), "id", "反向域名");

    let mut value = code_manifest();
    value["id"] = json!("Com.Example.Todo");
    assert_field(&violations(value), "id", "段");
}

#[test]
fn declarative_requires_contributions_and_no_activation() {
    let mut value = json!({
        "manifestVersion": 1,
        "id": "com.example.empty",
        "name": "Empty",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "declarative"}
    });
    let issues = violations(value.clone());
    assert_field(&issues, "contributes", "至少提供一条静态贡献");

    value["activation"] = json!(["onStartup"]);
    value["contributes"] = json!({
        "commands": [{"id": "empty.run", "title": "Run"}]
    });
    value["permissions"] = json!(["commands"]);
    let issues = violations(value);
    assert_field(&issues, "activation", "不能声明 activation");
}

#[test]
fn code_plugins_need_explicit_activation_and_relative_entry_paths() {
    let mut value = code_manifest();
    value["activation"] = json!([]);
    assert_field(&violations(value.clone()), "activation", "必须显式声明");

    value["activation"] = json!(["onStartup"]);
    value["runtime"] = json!({"type": "wasm", "component": "/tmp/plugin.wasm"});
    assert_field(&violations(value.clone()), "runtime.component", "相对路径");

    value["runtime"] = json!({"type": "wasm", "component": "../plugin.wasm"});
    assert_field(&violations(value), "runtime.component", "`..`");
}

#[test]
fn sandboxed_process_requires_package_relative_program_and_matching_process_grant() {
    let value: serde_json::Value = serde_json::from_str(SANDBOXED).unwrap();

    for program in ["cmd.exe", "bin/host.exe", "../host.exe", r"C:\host.exe"] {
        let mut invalid = value.clone();
        invalid["runtime"]["program"] = json!(program);
        let issues = violations(invalid);
        assert!(
            issues.iter().any(|issue| issue.field == "runtime.program"),
            "{program:?} should be rejected: {issues:?}"
        );
    }

    let mut windows_relative = value.clone();
    windows_relative["runtime"]["program"] = json!(r".\host.exe");
    windows_relative["permissions"][1]["constraints"]["program"] = json!(r".\host.exe");
    assert!(parse_value(windows_relative).is_ok());

    let mut missing_grant = value.clone();
    missing_grant["permissions"] = json!(["commands"]);
    let issues = violations(missing_grant);
    assert_field(&issues, "runtime", "process 权限");

    let mut mismatched_grant = value.clone();
    mismatched_grant["permissions"] = json!([
        "commands",
        {"name": "process", "constraints": {"program": "./other.exe"}}
    ]);
    let issues = violations(mismatched_grant);
    assert_field(&issues, "runtime", "process 权限");

    let mut mismatched_args = value;
    mismatched_args["permissions"] = json!([
        "commands",
        {"name": "process", "constraints": {"program": "./host.exe", "args": ["--other"]}}
    ]);
    let issues = violations(mismatched_args);
    assert_field(&issues, "runtime", "process 权限");
}

#[test]
fn sandboxed_process_accepts_only_read_only_capability_permissions() {
    let base: serde_json::Value = serde_json::from_str(SANDBOXED).unwrap();
    let allowed = [
        (
            "filesystem",
            json!({"roots": ["workspace:src"], "read": true}),
        ),
        ("network", json!({"hosts": ["api.example.com"]})),
        ("secrets", json!({"keys": ["token"]})),
    ];
    let mut value = base.clone();
    let mut permissions = value["permissions"].as_array().cloned().unwrap();
    for (name, constraints) in &allowed {
        permissions.push(json!({"name": name, "constraints": constraints}));
    }
    value["permissions"] = json!(permissions);
    let manifest = parse_value(value).expect("read-only native broker permissions");
    assert_eq!(manifest.permissions.len(), 5);

    let mut write = base;
    let mut permissions = write["permissions"].as_array().cloned().unwrap();
    permissions.push(json!({
        "name": "filesystem",
        "constraints": {"roots": ["workspace:src"], "read": true, "write": true}
    }));
    write["permissions"] = json!(permissions);
    let issues = violations(write);
    assert_field(&issues, "permissions[2]", "write");
    assert_field(&issues, "permissions[2]", "sandboxed_process");

    let mut reserved = serde_json::from_str::<serde_json::Value>(SANDBOXED).unwrap();
    reserved["runtime"]["env"] = json!({ "KEYIDE_SANDBOX_BROKER_V1_REQUEST": "41" });
    assert_field(&violations(reserved), "runtime.env", "保留");
}

#[test]
fn permissions_reject_unbounded_dangerous_capabilities() {
    for permission in ["filesystem", "network", "process"] {
        let mut value = code_manifest();
        value["permissions"] = json!([permission]);
        assert_field(
            &violations(value),
            "permissions[0]",
            "必须提供结构化 constraints",
        );
    }
}

#[test]
fn filesystem_roots_are_workspace_scoped_and_readable_or_writable() {
    let mut value = code_manifest();
    value["permissions"] = json!([
        {"name": "filesystem", "constraints": {"roots": ["/etc"], "read": true}}
    ]);
    assert_field(&violations(value.clone()), "permissions[0]", "workspace");

    value["permissions"] = json!([
        {"name": "filesystem", "constraints": {"roots": ["workspace:../secret"], "read": true}}
    ]);
    assert_field(&violations(value.clone()), "permissions[0]", "安全");

    value["permissions"] = json!([
        {"name": "filesystem", "constraints": {"roots": ["workspace"], "read": false}}
    ]);
    assert_field(
        &violations(value.clone()),
        "permissions[0]",
        "read 或 write",
    );

    value["permissions"] = json!([
        {"name": "filesystem", "constraints": {"roots": ["workspace:src"], "write": true}}
    ]);
    assert!(parse_value(value).is_ok());
}

#[test]
fn network_hosts_require_bounded_host_patterns() {
    for host in [
        "*",
        "https://api.example.com",
        "api..example.com",
        "api.example.com:443",
    ] {
        let mut value = code_manifest();
        value["permissions"] = json!([
            {"name": "network", "constraints": {"hosts": [host]}}
        ]);
        assert_field(&violations(value), "permissions[0]", "network host");
    }
    let mut value = code_manifest();
    value["permissions"] = json!([
        {"name": "network", "constraints": {"hosts": ["api.example.com", "*.cdn.example.com"]}}
    ]);
    assert!(parse_value(value).is_ok());
}

#[test]
fn contribution_permissions_and_ids_are_enforced() {
    let mut value = code_manifest();
    value["contributes"] = json!({
        "commands": [{"id": "code.run", "title": "Run"}],
        "settings": [{"key": "code.enabled", "title": "Enabled", "kind": {"type": "boolean"}}]
    });
    let issues = violations(value.clone());
    assert_field(&issues, "contributes.commands[0]", "commands");
    assert_field(&issues, "contributes.settings[0]", "settings");

    value["permissions"] = json!([
        {"name": "commands", "constraints": {"ids": ["other.command"]}},
        "settings"
    ]);
    assert_field(&violations(value.clone()), "contributes.commands[0]", "ids");

    value["permissions"] = json!(["commands", "settings"]);
    assert!(parse_value(value).is_ok());
}

#[test]
fn host_launched_servers_and_debug_adapters_require_matching_process_grant() {
    let mut value = code_manifest();
    value["permissions"] = json!(["language", "debug_adapter"]);
    value["contributes"] = json!({
        "languages": [{
            "id": "example",
            "name": "Example",
            "server": {"command": "example-lsp", "args": ["--stdio"]}
        }],
        "debugAdapters": [{
            "id": "example-dap",
            "displayName": "Example DAP",
            "command": "example-dap",
            "args": ["--stdio"]
        }]
    });
    let issues = violations(value.clone());
    assert_field(&issues, "contributes.languages[0].server", "process");
    assert_field(&issues, "contributes.debugAdapters[0]", "process");

    value["permissions"] = json!([
        "language",
        "debug_adapter",
        {"name": "process", "constraints": {"program": "example-lsp", "args": ["--stdio"]}},
        {"name": "process", "constraints": {"program": "example-dap", "args": ["--stdio"]}}
    ]);
    assert!(parse_value(value).is_ok());
}

#[test]
fn settings_defaults_and_choice_values_are_validated() {
    let mut value = code_manifest();
    value["permissions"] = json!(["settings"]);
    value["contributes"] = json!({
        "settings": [{
            "key": "code.mode",
            "title": "Mode",
            "kind": {"type": "choice", "values": []},
            "default": "missing"
        }]
    });
    let issues = violations(value.clone());
    assert_field(&issues, "contributes.settings[0]", "值列表不能为空");
    assert_field(&issues, "contributes.settings[0].default", "默认值无效");

    value["contributes"] = json!({
        "settings": [{
            "key": "code.mode",
            "title": "Mode",
            "kind": {"type": "choice", "values": ["fast", "safe"]},
            "default": "fast"
        }]
    });
    assert!(parse_value(value).is_ok());
}

#[test]
fn duplicate_and_conflicting_dependencies_are_reported() {
    let mut value = code_manifest();
    value["dependencies"] = json!([
        {"id": "com.example.code"},
        {"id": "com.example.todo", "minVersion": "2.0.0", "maxVersion": "1.0.0"}
    ]);
    let issues = violations(value);
    assert_field(&issues, "dependencies[0]", "自身");
    assert_field(&issues, "dependencies[1]", "高于上界");
}

#[test]
fn permissions_serialize_with_simple_and_constrained_forms() {
    let simple: PluginPermission = serde_json::from_value(json!("commands")).unwrap();
    assert_eq!(simple, PluginPermission::simple(PermissionName::Commands));
    assert_eq!(serde_json::to_value(&simple).unwrap(), json!("commands"));

    let constrained: PluginPermission = serde_json::from_value(json!({
        "name": "network",
        "constraints": {"hosts": ["api.example.com"]}
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&constrained).unwrap(),
        json!({"name": "network", "constraints": {"hosts": ["api.example.com"]}})
    );
}

#[test]
fn semantic_version_ordering_and_validation() {
    let ordered = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0",
        "1.0.1",
        "1.1.0",
        "2.0.0",
    ];
    for pair in ordered.windows(2) {
        let left = PluginVersion::parse(pair[0]).unwrap();
        let right = PluginVersion::parse(pair[1]).unwrap();
        assert!(left < right, "{} should be < {}", pair[0], pair[1]);
    }
    assert_eq!(
        PluginVersion::parse("1.0.0+build.5").unwrap(),
        PluginVersion::parse("1.0.0").unwrap()
    );
    for invalid in [
        "1.0", "01.0.0", "1.0.0-", "1.0.0+", "1.0.0-01", "1.0.0.0", "v1.0.0",
    ] {
        assert!(
            PluginVersion::parse(invalid).is_err(),
            "{invalid:?} should be invalid"
        );
    }
}
