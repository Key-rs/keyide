//! INF-P2.2a 合同测试：清单/版本/依赖解析、JSON-RPC 协议与客户端状态机、服务贡献装配。

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use futures::executor::block_on;
use serde_json::{Value, json};

use super::client::{ExtensionHostClient, HostError, HostEvent, HostEventStream};
use super::manifest::{
    EXTENSION_HOST_API_VERSION, ManifestError, RuntimeDependency, RuntimeDisabledReason,
    RuntimeHostEntry, RuntimePermission, RuntimePluginDescriptor, Version, VersionRange,
    load_manifest_dir, parse_runtime_manifest, resolve_runtime_plugins,
    validate_runtime_descriptor,
};
use super::protocol::{
    HostCommandContribution, HostCommandPlace, HostCommandToggle, HostContributions,
    HostDebugAdapterContribution, HostLanguageContribution, HostLanguageServer, HostLogLevel,
    HostSettingContribution, HostSettingKind, HostSettingScope, InitializeResult, JsonRpcMessage,
    METHOD_COMMAND_EXECUTE, METHOD_DID_CHANGE_CONFIGURATION, METHOD_INITIALIZE, METHOD_LOG, RpcId,
    error_response_value, success_response_value,
};
use super::service::HostStatus;

struct TransportFixture {
    client: ExtensionHostClient,
    events: HostEventStream,
    outgoing: Receiver<Value>,
}

fn fake_transport() -> TransportFixture {
    let (sender, outgoing) = mpsc::channel();
    let (client, events) = ExtensionHostClient::new(sender);
    TransportFixture {
        client,
        events,
        outgoing,
    }
}

fn recv_value(receiver: &Receiver<Value>) -> Value {
    receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("应收到发往 Extension Host 的消息")
}

fn temp_root(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "keyide-extension-host-{}-{}-{tag}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&root);
    root
}

#[test]
fn version_parse_order_and_range_bounds_are_strict() {
    assert_eq!(Version::parse("1.2.3").unwrap(), Version::new(1, 2, 3));
    assert_eq!(Version::parse(" 1.2 ").unwrap(), Version::new(1, 2, 0));
    assert_eq!(
        Version::parse("1.2.3-beta+meta").unwrap(),
        Version::new(1, 2, 3)
    );
    assert_eq!(Version::parse("2").unwrap(), Version::new(2, 0, 0));
    for invalid in ["", "1.x", "1.2.3.4", "v1.2.3", "-1.0.0"] {
        assert!(Version::parse(invalid).is_err(), "{invalid:?} 应无效");
    }
    assert!(Version::new(1, 2, 3) < Version::new(1, 10, 0));
    let range = VersionRange::new(Some(Version::new(1, 2, 0)), Some(Version::new(1, 3, 0)));
    assert!(range.contains(Version::new(1, 2, 0)));
    assert!(range.contains(Version::new(1, 3, 0)));
    assert!(!range.contains(Version::new(1, 1, 9)));
    assert!(!range.contains(Version::new(1, 3, 1)));
    assert!(VersionRange::default().is_unbounded());
}

#[test]
fn manifest_parses_valid_json_and_rejects_invalid_shapes() {
    let text = r#"{
        "id": "dev.fixture",
        "name": "Fixture Plugin",
        "version": "1.4.0",
        "api_version": 1,
        "description": "fixture host",
        "entry": {"program": "fixture-host", "args": ["--stdio"], "env": {"A": "1"}},
        "permissions": ["command", "settings", "debugAdapter"],
        "dependencies": [
            {"id": "dev.base", "min_version": "1.0.0", "max_version": "2.0.0"}
        ]
    }"#;
    let descriptor = parse_runtime_manifest(text, None).expect("合法清单");
    assert_eq!(descriptor.id, "dev.fixture");
    assert_eq!(descriptor.name, "Fixture Plugin");
    assert_eq!(descriptor.parsed_version().unwrap(), Version::new(1, 4, 0));
    assert_eq!(descriptor.api_version, EXTENSION_HOST_API_VERSION);
    assert_eq!(descriptor.entry.program, "fixture-host");
    assert_eq!(descriptor.entry.args, vec!["--stdio".to_string()]);
    assert_eq!(descriptor.entry.env.get("A").map(String::as_str), Some("1"));
    assert!(descriptor.has_permission(RuntimePermission::Command));
    assert!(!descriptor.has_permission(RuntimePermission::Language));
    assert_eq!(descriptor.dependencies.len(), 1);
    assert_eq!(
        descriptor.dependencies[0].version_range().unwrap(),
        VersionRange::new(Some(Version::new(1, 0, 0)), Some(Version::new(2, 0, 0)))
    );

    let bad_json = parse_runtime_manifest("{", None);
    assert!(matches!(bad_json, Err(ManifestError::Json { .. })));

    let invalid_cases = [
        RuntimePluginDescriptor::new("", "空 id", "1.0.0", "host"),
        RuntimePluginDescriptor::new("Bad/Id", "坏 id", "1.0.0", "host"),
        RuntimePluginDescriptor::new("ok.id", "", "1.0.0", "host"),
        RuntimePluginDescriptor::new("ok.id", "坏版本", "1.x", "host"),
        RuntimePluginDescriptor::new("ok.id", "空命令", "1.0.0", "  "),
        RuntimePluginDescriptor::new("ok.id", "重复依赖", "1.0.0", "host")
            .with_dependency(RuntimeDependency::required("dep"))
            .with_dependency(RuntimeDependency::required("dep")),
        RuntimePluginDescriptor::new("ok.id", "倒置区间", "1.0.0", "host").with_dependency(
            RuntimeDependency::required("dep")
                .with_min_version("2.0.0")
                .with_max_version("1.0.0"),
        ),
    ];
    for descriptor in invalid_cases {
        assert!(
            validate_runtime_descriptor(&descriptor).is_err(),
            "应拒绝非法描述符: {descriptor:?}"
        );
    }
}

#[test]
fn manifest_directory_scan_skips_non_json_and_reports_bad_files() {
    let root = temp_root("manifest-dir");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("good.json"),
        serde_json::to_string(&RuntimePluginDescriptor::new(
            "good.one",
            "Good",
            "1.0.0",
            "good-host",
        ))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(root.join("bad.json"), "{not-json").unwrap();
    std::fs::write(root.join("notes.txt"), "ignored").unwrap();
    let installed = root.join("installed.pack");
    std::fs::create_dir(&installed).unwrap();
    std::fs::write(
        installed.join("plugin.json"),
        serde_json::to_string(&RuntimePluginDescriptor::new(
            "installed.pack",
            "Installed",
            "1.0.0",
            "installed-host",
        ))
        .unwrap(),
    )
    .unwrap();
    let language_pack = root.join("translations").join("META-INF");
    std::fs::create_dir_all(&language_pack).unwrap();
    std::fs::write(language_pack.join("plugin.xml"), "<idea-plugin/>").unwrap();
    let report = load_manifest_dir(&root);
    assert_eq!(
        report
            .descriptors
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect::<Vec<_>>(),
        ["good.one", "installed.pack"]
    );
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures[0].path.ends_with("bad.json"));
    let missing = load_manifest_dir(&root.join("missing"));
    assert!(missing.descriptors.is_empty() && missing.failures.is_empty());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn resolver_orders_dependencies_and_checks_version_ranges() {
    let base = RuntimePluginDescriptor::new("base", "Base", "1.5.0", "base-host");
    let feature = RuntimePluginDescriptor::new("feature", "Feature", "1.0.0", "feature-host")
        .with_dependency(
            RuntimeDependency::required("base")
                .with_min_version("1.2.0")
                .with_max_version("2.0.0"),
        );
    let optional_missing =
        RuntimePluginDescriptor::new("optional", "Optional", "1.0.0", "optional-host")
            .with_dependency(RuntimeDependency::optional("missing"));
    let resolution = resolve_runtime_plugins(
        &[feature.clone(), optional_missing.clone(), base.clone()],
        &BTreeSet::new(),
        EXTENSION_HOST_API_VERSION,
    );
    assert!(resolution.failures.is_empty(), "{:?}", resolution.failures);
    assert_eq!(resolution.loaded_ids(), vec!["base", "feature", "optional"]);
    assert!(resolution.disabled.is_empty());

    let too_new = RuntimePluginDescriptor::new("too-new", "Too New", "1.0.0", "host")
        .with_dependency(RuntimeDependency::required("base").with_min_version("2.0.0"));
    let too_old = RuntimePluginDescriptor::new("too-old", "Too Old", "1.0.0", "host")
        .with_dependency(RuntimeDependency::required("base").with_max_version("1.4.0"));
    let optional_mismatch =
        RuntimePluginDescriptor::new("optional-mismatch", "Optional Mismatch", "1.0.0", "host")
            .with_dependency(RuntimeDependency::optional("base").with_min_version("9.0.0"));
    let resolution = resolve_runtime_plugins(
        &[
            base.clone(),
            too_new,
            too_old,
            optional_mismatch,
            feature.clone(),
        ],
        &BTreeSet::new(),
        EXTENSION_HOST_API_VERSION,
    );
    assert!(resolution.is_loaded("base"));
    assert!(resolution.is_loaded("feature"));
    assert!(
        resolution.is_loaded("optional-mismatch"),
        "可选依赖版本不符时跳过依赖但仍装载插件"
    );
    assert!(!resolution.is_loaded("too-new"));
    assert!(!resolution.is_loaded("too-old"));
    assert_eq!(resolution.failures.len(), 2);
    assert!(
        resolution
            .failures
            .iter()
            .any(|failure| failure.plugin == "too-new" && failure.message.contains("2.0.0"))
    );
}

#[test]
fn resolver_reports_disabled_missing_api_duplicates_and_cycles() {
    let disabled =
        RuntimePluginDescriptor::new("disabled.by.descriptor", "Disabled", "1.0.0", "h").disabled();
    let user_disabled =
        RuntimePluginDescriptor::new("disabled.by.user", "User Disabled", "1.0.0", "h");
    let needs_disabled = RuntimePluginDescriptor::new("needs.disabled", "Needs", "1.0.0", "h")
        .with_dependency(RuntimeDependency::required("disabled.by.descriptor"));
    let optional_disabled = RuntimePluginDescriptor::new("optional.disabled", "Opt", "1.0.0", "h")
        .with_dependency(RuntimeDependency::optional("disabled.by.user"));
    let missing_required =
        RuntimePluginDescriptor::new("missing.required", "Missing", "1.0.0", "h")
            .with_dependency(RuntimeDependency::required("nope"));
    let bad_api = RuntimePluginDescriptor::new("bad.api", "Bad API", "1.0.0", "h")
        .with_api_version(EXTENSION_HOST_API_VERSION + 1);
    let depends_bad_api =
        RuntimePluginDescriptor::new("depends.bad.api", "Dep Bad API", "1.0.0", "h")
            .with_dependency(RuntimeDependency::required("bad.api"));
    let duplicate_first = RuntimePluginDescriptor::new("dup", "Dup First", "1.0.0", "h");
    let duplicate_second = RuntimePluginDescriptor::new("dup", "Dup Second", "2.0.0", "h");
    let cycle_a = RuntimePluginDescriptor::new("cycle.a", "Cycle A", "1.0.0", "h")
        .with_dependency(RuntimeDependency::required("cycle.b"));
    let cycle_b = RuntimePluginDescriptor::new("cycle.b", "Cycle B", "1.0.0", "h")
        .with_dependency(RuntimeDependency::required("cycle.a"));
    let self_cycle = RuntimePluginDescriptor::new("self.cycle", "Self", "1.0.0", "h")
        .with_dependency(RuntimeDependency::required("self.cycle"));
    let independent = RuntimePluginDescriptor::new("independent", "Independent", "1.0.0", "h");

    let descriptors = vec![
        disabled,
        user_disabled,
        needs_disabled,
        optional_disabled,
        missing_required,
        bad_api,
        depends_bad_api,
        duplicate_first,
        duplicate_second,
        cycle_a,
        cycle_b,
        self_cycle,
        independent,
    ];
    let disabled_by_user = BTreeSet::from(["disabled.by.user".to_string()]);
    let resolution =
        resolve_runtime_plugins(&descriptors, &disabled_by_user, EXTENSION_HOST_API_VERSION);
    assert_eq!(
        resolution.loaded_ids(),
        vec!["optional.disabled", "dup", "independent"]
    );
    assert_eq!(
        resolution.disabled,
        vec![
            super::manifest::DisabledRuntimePlugin {
                id: "disabled.by.descriptor".into(),
                reason: RuntimeDisabledReason::Descriptor,
            },
            super::manifest::DisabledRuntimePlugin {
                id: "disabled.by.user".into(),
                reason: RuntimeDisabledReason::User,
            },
        ]
    );
    let failed_ids: BTreeSet<&str> = resolution
        .failures
        .iter()
        .map(|failure| failure.plugin.as_str())
        .collect();
    for expected in [
        "needs.disabled",
        "missing.required",
        "bad.api",
        "depends.bad.api",
        "cycle.a",
        "cycle.b",
        "self.cycle",
    ] {
        assert!(
            failed_ids.contains(expected),
            "缺失败项 {expected}: {:?}",
            resolution.failures
        );
        assert!(!resolution.is_loaded(expected), "{expected} 不应装载");
    }
    assert!(
        resolution
            .failures
            .iter()
            .any(|failure| failure.message.contains("循环"))
    );
    assert!(
        resolution
            .failures
            .iter()
            .any(|failure| failure.message.contains("API 版本"))
    );
    assert!(
        resolution
            .failures
            .iter()
            .any(|failure| failure.plugin == "dup" && failure.message.contains("重复"))
    );
    assert_eq!(
        resolution
            .loaded
            .iter()
            .find(|d| d.id == "dup")
            .unwrap()
            .name,
        "Dup First",
        "重复 id 首个生效"
    );
}

#[test]
fn protocol_parses_requests_notifications_responses_and_errors() {
    let request =
        json!({"jsonrpc":"2.0","id":7,"method":"extensionHost/initialize","params":{"a":1}});
    assert_eq!(
        JsonRpcMessage::parse(&request).unwrap(),
        JsonRpcMessage::Request {
            id: RpcId::Number(7),
            method: "extensionHost/initialize".into(),
            params: json!({"a":1}),
        }
    );
    let string_id = json!({"jsonrpc":"2.0","id":"req-1","method":"m"});
    assert_eq!(
        JsonRpcMessage::parse(&string_id).unwrap(),
        JsonRpcMessage::Request {
            id: RpcId::String("req-1".into()),
            method: "m".into(),
            params: Value::Null,
        }
    );
    let notification =
        json!({"jsonrpc":"2.0","method":"extensionHost/log","params":{"message":"hi"}});
    assert!(matches!(
        JsonRpcMessage::parse(&notification).unwrap(),
        JsonRpcMessage::Notification { .. }
    ));
    let null_id_notification = json!({"jsonrpc":"2.0","id":null,"method":"m"});
    assert!(matches!(
        JsonRpcMessage::parse(&null_id_notification).unwrap(),
        JsonRpcMessage::Notification { .. }
    ));
    let success = json!({"jsonrpc":"2.0","id":1,"result":{"ok":true}});
    assert_eq!(
        JsonRpcMessage::parse(&success).unwrap(),
        JsonRpcMessage::Success {
            id: RpcId::Number(1),
            result: json!({"ok":true}),
        }
    );
    let failure =
        json!({"jsonrpc":"2.0","id":2,"error":{"code":-32001,"message":"boom","data":{"x":1}}});
    assert_eq!(
        JsonRpcMessage::parse(&failure).unwrap(),
        JsonRpcMessage::Failure {
            id: Some(RpcId::Number(2)),
            error: super::protocol::RpcError {
                code: -32001,
                message: "boom".into(),
                data: Some(json!({"x":1})),
            },
        }
    );
    let null_id_failure =
        json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse"}});
    assert!(matches!(
        JsonRpcMessage::parse(&null_id_failure).unwrap(),
        JsonRpcMessage::Failure { id: None, .. }
    ));

    for invalid in [
        json!({"jsonrpc":"1.0","id":1,"method":"m"}),
        json!({"jsonrpc":"2.0","id":true,"method":"m"}),
        json!({"jsonrpc":"2.0","id":1.5,"method":"m"}),
        json!({"jsonrpc":"2.0","method":""}),
        json!({"jsonrpc":"2.0","method":3}),
        json!({"jsonrpc":"2.0","id":1}),
        json!({"jsonrpc":"2.0","id":1,"error":{"code":"x","message":"bad"}}),
        json!(["not", "object"]),
    ] {
        assert!(
            JsonRpcMessage::parse(&invalid).is_err(),
            "应拒绝: {invalid}"
        );
    }

    let encoded = super::protocol::request_value(RpcId::String("s".into()), "m", json!([1, 2]));
    assert_eq!(encoded["jsonrpc"], "2.0");
    assert_eq!(encoded["id"], "s");
    assert_eq!(encoded["params"], json!([1, 2]));
    let error_value =
        error_response_value(None, &super::protocol::RpcError::parse_error("bad json"));
    assert_eq!(error_value["id"], Value::Null);
    assert_eq!(error_value["error"]["code"], -32700);
    let success_value = success_response_value(RpcId::Number(9), json!({"ok":1}));
    assert!(matches!(
        JsonRpcMessage::parse(&success_value).unwrap(),
        JsonRpcMessage::Success {
            id: RpcId::Number(9),
            ..
        }
    ));
}

#[test]
fn protocol_contribution_types_validate_defaults_and_round_trip() {
    let kind_string = HostSettingKind::String;
    let kind_bool = HostSettingKind::Boolean;
    let kind_int = HostSettingKind::Integer;
    let kind_choice = HostSettingKind::Choice {
        values: vec!["fast".into(), "safe".into()],
    };
    assert!(kind_string.validate(&json!("text")).is_ok());
    assert!(kind_string.validate(&json!(1)).is_err());
    assert!(kind_bool.validate(&json!(true)).is_ok());
    assert!(kind_bool.validate(&json!("true")).is_err());
    assert!(kind_int.validate(&json!(42)).is_ok());
    assert!(kind_int.validate(&json!(4.2)).is_err());
    assert!(kind_choice.validate(&json!("fast")).is_ok());
    assert!(kind_choice.validate(&json!("other")).is_err());
    assert_eq!(kind_choice.default_value(), json!("fast"));

    let contributions: HostContributions = serde_json::from_value(json!({
        "commands": [{
            "id": "fixture.hello",
            "text": "Fixture Hello",
            "icon": "hello",
            "places": ["actionSearch", "mainMenu"],
            "toggle": "checkbox"
        }],
        "settings": [
            {"key": "fixture.greeting", "title": "问候语", "kind": {"type": "string"}, "default": "hello"},
            {"key": "fixture.project.enabled", "title": "工程开关", "kind": {"type": "boolean"}, "scope": "project"}
        ],
        "languages": [{
            "id": "fixture-lang",
            "name": "Fixture",
            "file_types": ["text"],
            "server": {"command": "fixture-lsp", "args": ["--stdio"]}
        }],
        "debug_adapters": [{
            "id": "fixture-debug",
            "display_name": "Fixture Debug",
            "command": "fixture-dap"
        }]
    }))
    .expect("贡献载荷");
    assert_eq!(contributions.commands.len(), 1);
    assert_eq!(
        contributions.commands[0].places,
        vec![HostCommandPlace::ActionSearch, HostCommandPlace::MainMenu]
    );
    assert_eq!(
        contributions.commands[0].toggle,
        HostCommandToggle::Checkbox
    );
    assert_eq!(contributions.settings.len(), 2);
    assert_eq!(
        contributions.settings[0].effective_default(),
        json!("hello")
    );
    assert_eq!(contributions.settings[1].scope, HostSettingScope::Project);
    assert_eq!(contributions.settings[1].effective_default(), json!(false));
    assert!(contributions.languages[0].server.as_ref().unwrap().enabled);
    assert_eq!(contributions.debug_adapters[0].command, "fixture-dap");

    let command = HostCommandContribution {
        id: "a".into(),
        text: "A".into(),
        icon: None,
        places: vec![],
        toggle: HostCommandToggle::Radio,
    };
    assert_eq!(
        command.toggle.to_platform(),
        crate::commands::CommandToggle::Radio
    );
    let adapter = HostDebugAdapterContribution {
        id: "d".into(),
        display_name: "D".into(),
        command: "dap".into(),
        args: vec![],
        env: BTreeMap::new(),
    };
    let language = HostLanguageContribution {
        id: "l".into(),
        name: "L".into(),
        file_types: vec![],
        file_type_ids: vec![],
        syntax_language: None,
        server: Some(HostLanguageServer {
            id: "l".into(),
            command: "lsp".into(),
            args: vec![],
            env: BTreeMap::new(),
            enabled: true,
        }),
    };
    assert!(serde_json::to_value([adapter]).is_ok());
    assert!(serde_json::to_value([language]).is_ok());
    let setting = HostSettingContribution {
        key: "x.y".into(),
        title: "Y".into(),
        description: String::new(),
        kind: HostSettingKind::String,
        default: None,
        scope: HostSettingScope::Application,
    };
    assert_eq!(setting.effective_default(), json!(""));
}

#[test]
fn client_request_response_error_and_notifications_round_trip() {
    let TransportFixture {
        client,
        mut events,
        outgoing,
    } = fake_transport();
    assert!(!client.is_closed());

    let future = client.request("fixture/echo", json!({"x":1}));
    let sent = recv_value(&outgoing);
    assert_eq!(sent["jsonrpc"], "2.0");
    assert_eq!(sent["method"], "fixture/echo");
    assert_eq!(sent["params"], json!({"x":1}));
    let id = RpcId::Number(sent["id"].as_i64().unwrap());
    client.handle_incoming(success_response_value(id, json!({"ok":true})));
    assert_eq!(block_on(future), Ok(json!({"ok":true})));

    let future = client.request("fixture/fail", Value::Null);
    let sent = recv_value(&outgoing);
    let id = RpcId::Number(sent["id"].as_i64().unwrap());
    client.handle_incoming(json!({
        "jsonrpc":"2.0",
        "id": id.to_value(),
        "error": {"code": -32001, "message": "boom", "data": {"detail": "bad"}}
    }));
    assert_eq!(
        block_on(future),
        Err(HostError::Rpc {
            code: -32001,
            message: "boom".into(),
            data: Some(json!({"detail":"bad"})),
        })
    );

    let future = client.request_with_id(RpcId::String("abc".into()), "fixture/string", Value::Null);
    let sent = recv_value(&outgoing);
    assert_eq!(sent["id"], "abc");
    client.handle_incoming(success_response_value(
        RpcId::String("abc".into()),
        json!(7),
    ));
    assert_eq!(block_on(future), Ok(json!(7)));

    client.handle_incoming(json!({
        "jsonrpc":"2.0",
        "method":"extensionHost/log",
        "params":{"level":"warn","message":"中文日志"}
    }));
    client.handle_incoming(json!({
        "jsonrpc":"2.0",
        "method":"fixture/customNotification",
        "params":{"n":1}
    }));
    assert_eq!(
        block_on(events.next()),
        Some(HostEvent::Log {
            level: HostLogLevel::Warn,
            message: "中文日志".into(),
        })
    );
    assert_eq!(
        block_on(events.next()),
        Some(HostEvent::Notification {
            method: "fixture/customNotification".into(),
            params: json!({"n":1}),
        })
    );
    assert!(
        client
            .logs()
            .iter()
            .any(|line| line.contains("[warn] 中文日志"))
    );

    // 宿主→客户端反向请求：客户端按 JSON-RPC 规范回 method not found。
    client.handle_incoming(json!({
        "jsonrpc":"2.0",
        "id":"srv-1",
        "method":"workspace/getConfiguration",
        "params":{}
    }));
    let response = recv_value(&outgoing);
    assert_eq!(response["id"], "srv-1");
    assert_eq!(response["error"]["code"], -32601);
    assert!(response.get("result").is_none());

    // 无效消息只记日志，不关闭连接。
    client.handle_incoming(json!({"jsonrpc":"1.0","id":1,"method":"bad"}));
    assert!(!client.is_closed());
    assert!(
        client
            .logs()
            .iter()
            .any(|line| line.contains("忽略无效 JSON-RPC"))
    );
}

#[test]
fn client_cancel_close_and_log_ring_are_bounded_and_isolated() {
    let TransportFixture {
        client,
        mut events,
        outgoing,
    } = fake_transport();

    let future = client.request_with_id(RpcId::Number(7), "fixture/slow", Value::Null);
    let _ = recv_value(&outgoing);
    assert!(client.cancel_request(RpcId::Number(7)));
    let cancel = recv_value(&outgoing);
    assert_eq!(cancel["method"], "$/cancelRequest");
    assert_eq!(cancel["params"], json!({"id": 7}));
    assert!(!client.cancel_request(RpcId::Number(7)));
    assert!(matches!(block_on(future), Err(HostError::Closed(_))));

    let future = client.request("fixture/pending", Value::Null);
    let _ = recv_value(&outgoing);
    client.mark_closed("宿主进程意外退出");
    assert!(client.is_closed());
    assert_eq!(client.closed_reason().as_deref(), Some("宿主进程意外退出"));
    assert_eq!(
        block_on(future),
        Err(HostError::Closed("宿主进程意外退出".into()))
    );
    assert_eq!(
        block_on(events.next()),
        Some(HostEvent::Closed {
            reason: "宿主进程意外退出".into()
        })
    );
    // 二次关闭幂等，不重复广播 Closed。
    client.mark_closed("再次关闭");
    assert_eq!(block_on(events.next()), None);
    assert!(matches!(
        client.notify(METHOD_LOG, Value::Null),
        Err(HostError::Closed(_))
    ));
    assert!(matches!(
        block_on(client.request("late", Value::Null)),
        Err(HostError::Closed(_))
    ));
    assert!(outgoing.try_recv().is_err());

    let TransportFixture {
        client: ring_client,
        ..
    } = fake_transport();
    for index in 0..205 {
        ring_client.push_log(HostLogLevel::Info, format!("line-{index}"));
    }
    let logs = ring_client.logs();
    assert_eq!(logs.len(), 200);
    assert!(logs[0].contains("line-5"), "{:?}", logs[0]);
    assert!(logs[199].contains("line-204"), "{:?}", logs[199]);
}

struct TestCommandContext<'a> {
    application: &'a crate::application::Application,
    project: Option<&'a crate::application::Project>,
    place: Option<crate::commands::CommandPlace>,
    data: BTreeMap<String, String>,
}

impl crate::commands::CommandContext for TestCommandContext<'_> {
    fn application(&self) -> &crate::application::Application {
        self.application
    }

    fn project(&self) -> Option<&crate::application::Project> {
        self.project
    }

    fn place(&self) -> Option<crate::commands::CommandPlace> {
        self.place
    }

    fn data(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }
}

fn declare_extension_points(application: &crate::application::Application) {
    crate::commands::declare_extensions(application).expect("命令 EP");
    crate::ui::settings::declare_extensions(application).expect("统一设置 EP");
    application
        .extensions()
        .declare(&crate::language::LANGUAGE_EP)
        .expect("语言 EP");
    crate::debugger::declare_extensions(application).expect("调试适配器 EP");
}

fn fixture_result() -> InitializeResult {
    serde_json::from_value(json!({
        "host_name": "fixture-host",
        "host_version": "0.1.0",
        "api_version": EXTENSION_HOST_API_VERSION,
        "contributions": {
            "commands": [{
                "id": "fixture.hello",
                "text": "Fixture Hello",
                "icon": "hello",
                "places": ["actionSearch", "mainMenu"],
                "toggle": "checkbox"
            }],
            "settings": [
                {
                    "key": "fixture.greeting",
                    "title": "问候语",
                    "description": "夹具问候语",
                    "kind": {"type": "string"},
                    "default": "hello"
                },
                {
                    "key": "fixture.mode",
                    "title": "模式",
                    "kind": {"type": "choice", "values": ["fast", "safe"]},
                    "default": "safe"
                },
                {
                    "key": "fixture.project.enabled",
                    "title": "工程开关",
                    "kind": {"type": "boolean"},
                    "default": true,
                    "scope": "project"
                }
            ],
            "languages": [{
                "id": "fixture-lang",
                "name": "Fixture Lang",
                "file_types": ["text"],
                "file_type_ids": ["fixture.file"],
                "syntax_language": "fixture",
                "server": {
                    "id": "fixture-server",
                    "command": "fixture-lsp",
                    "args": ["--stdio"],
                    "env": {"FIXTURE": "1"}
                }
            }],
            "debug_adapters": [{
                "id": "fixture-debug",
                "display_name": "Fixture Debug",
                "command": "fixture-dap",
                "args": ["--dap"],
                "env": {"DAP": "1"}
            }]
        }
    }))
    .expect("初始化结果夹具")
}

#[test]
fn service_applies_contributions_to_commands_settings_language_and_debug_adapter() {
    let application = crate::application::Application::new(temp_root("service-apply"));
    declare_extension_points(&application);
    let service = application.extension_hosts();
    let descriptor = RuntimePluginDescriptor::new(
        "fixture.host",
        "Fixture Plugin",
        "0.1.0",
        "fixture-host-bin",
    )
    .with_description("外部夹具宿主")
    .with_permission(RuntimePermission::Command)
    .with_permission(RuntimePermission::Settings)
    .with_permission(RuntimePermission::Language)
    .with_permission(RuntimePermission::DebugAdapter);
    service
        .register_descriptor(descriptor.clone())
        .expect("登记清单");
    assert!(matches!(
        service.register_descriptor(descriptor.clone()),
        Err(HostError::DuplicatePlugin(_))
    ));

    let TransportFixture {
        client, outgoing, ..
    } = fake_transport();
    let params = service.initialize_params(&descriptor);
    assert_eq!(params.api_version, EXTENSION_HOST_API_VERSION);
    assert_eq!(params.plugin_id, "fixture.host");
    assert_eq!(params.permissions.len(), 4);
    let future = client.request(METHOD_INITIALIZE, serde_json::to_value(&params).unwrap());
    let sent = recv_value(&outgoing);
    assert_eq!(sent["method"], METHOD_INITIALIZE);
    let request_id = RpcId::Number(sent["id"].as_i64().unwrap());
    let result_value = serde_json::to_value(fixture_result()).unwrap();
    client.handle_incoming(success_response_value(request_id, result_value));
    let result: InitializeResult = serde_json::from_value(block_on(future).unwrap()).unwrap();

    let applied = service
        .apply_contributions(&application, &descriptor, &client, &result)
        .expect("应用贡献");
    assert_eq!(applied.plugin_id, "fixture.host");
    assert_eq!(applied.command_ids, vec!["fixture.hello"]);
    assert_eq!(
        applied.setting_keys,
        vec![
            "fixture.greeting",
            "fixture.mode",
            "fixture.project.enabled"
        ]
    );
    assert_eq!(applied.language_ids, vec!["fixture-lang"]);
    assert_eq!(applied.debug_adapter_ids, vec!["fixture-debug"]);

    // 初始配置同步通知：带默认值（应用 + 工程字段）。
    let initial_config = recv_value(&outgoing);
    assert_eq!(initial_config["method"], METHOD_DID_CHANGE_CONFIGURATION);
    assert_eq!(
        initial_config["params"]["settings"]["fixture.greeting"],
        "hello"
    );
    assert_eq!(initial_config["params"]["settings"]["fixture.mode"], "safe");
    assert_eq!(
        initial_config["params"]["settings"]["fixture.project.enabled"],
        true
    );

    // 命令贡献进入 COMMAND_EP，handler 把 command/execute 通知转发给宿主。
    let commands = application.extensions().items(&crate::commands::COMMAND_EP);
    let command = commands
        .iter()
        .find(|entry| entry.value.id == "fixture.hello")
        .expect("命令贡献");
    assert_eq!(command.plugin.as_str(), "fixture.host");
    assert_eq!(command.value.text, "Fixture Hello");
    assert_eq!(command.value.icon.as_deref(), Some("hello"));
    assert_eq!(
        command.value.places,
        &[
            crate::commands::CommandPlace::ActionSearch,
            crate::commands::CommandPlace::MainMenu,
        ]
    );
    assert_eq!(
        command.value.toggle,
        crate::commands::CommandToggle::Checkbox
    );
    let project = application.open_project("demo");
    let mut context = TestCommandContext {
        application: &application,
        project: Some(&project),
        place: Some(crate::commands::CommandPlace::ActionSearch),
        data: BTreeMap::from([(
            crate::commands::DATA_SELECTED_PATH.to_string(),
            "/tmp/demo.rs".to_string(),
        )]),
    };
    command.value.execute(&mut context);
    let execute = recv_value(&outgoing);
    assert_eq!(execute["method"], METHOD_COMMAND_EXECUTE);
    assert_eq!(execute["params"]["command"], "fixture.hello");
    assert_eq!(execute["params"]["plugin"], "fixture.host");
    assert_eq!(execute["params"]["project"], project.id().to_string());
    assert_eq!(execute["params"]["place"], "ActionSearch");
    assert_eq!(
        execute["params"]["data"][crate::commands::DATA_SELECTED_PATH],
        "/tmp/demo.rs"
    );

    // 设置 raw schema 注册 + 类型校验 + 变更同步。
    let settings = application.settings_service();
    assert_eq!(
        settings.get_raw("fixture.greeting").unwrap(),
        json!("hello")
    );
    assert_eq!(settings.get_raw("fixture.mode").unwrap(), json!("safe"));
    assert_eq!(
        settings.get_raw("fixture.project.enabled").unwrap(),
        json!(true)
    );
    assert!(matches!(
        settings.set_raw(
            "fixture.greeting",
            crate::settings::SettingScope::Application,
            json!(7)
        ),
        Err(crate::settings::SettingsError::Validation { .. })
    ));
    // raw 设置不走 typed get。
    let typed = crate::settings::SettingKey::new(
        "fixture.greeting",
        "test",
        crate::settings::SettingScope::Application,
        String::new(),
    );
    assert!(matches!(
        settings.get(&typed),
        Err(crate::settings::SettingsError::TypeMismatch { .. })
    ));
    settings
        .set_raw(
            "fixture.greeting",
            crate::settings::SettingScope::Application,
            json!("updated"),
        )
        .expect("写设置");
    let sync = recv_value(&outgoing);
    assert_eq!(sync["method"], METHOD_DID_CHANGE_CONFIGURATION);
    assert_eq!(sync["params"]["settings"]["fixture.greeting"], "updated");
    assert_eq!(sync["params"]["settings"]["fixture.mode"], "safe");

    // 设置页贡献（应用页与工程页）：统一 ConfigurableEP（SchemaForm）+ owner + placement/keywords。
    let pages = unified_pages(&application);
    let app_page = pages
        .iter()
        .find(|entry| entry.value.id == "runtime.fixture.host.settings")
        .expect("应用设置页");
    assert_eq!(app_page.plugin.as_str(), "fixture.host");
    assert_eq!(
        app_page.value.scope,
        crate::settings::SettingScope::Application
    );
    assert_eq!(
        app_page.value.kind,
        crate::ui::settings::ConfigurablePageKind::Custom {
            factory_key: crate::ui::settings::SCHEMA_FORM_FACTORY_KEY.to_string()
        }
    );
    assert_eq!(
        app_page.value.group_id.as_deref(),
        Some(crate::ui::settings::OTHER_SETTINGS_GROUP_ID)
    );
    assert!(
        app_page
            .value
            .keywords
            .iter()
            .any(|keyword| keyword == "fixture.host")
    );
    assert_eq!(app_page.value.fields.len(), 2);
    assert_eq!(
        app_page.value.fields[0].kind,
        crate::settings_pages::SettingsFieldKind::Text
    );
    assert_eq!(
        app_page.value.fields[1].kind,
        crate::settings_pages::SettingsFieldKind::Choice(&["fast", "safe"])
    );
    let project_page = pages
        .iter()
        .find(|entry| entry.value.id == "runtime.fixture.host.project.settings")
        .expect("工程设置页");
    assert_eq!(
        project_page.value.scope,
        crate::settings::SettingScope::Project
    );
    assert_eq!(project_page.value.fields.len(), 1);
    assert_eq!(
        project_page.value.fields[0].kind,
        crate::settings_pages::SettingsFieldKind::Boolean
    );

    // 语言贡献进入 LanguageRegistry 与 LANGUAGE_EP。
    let language_registry = application
        .services()
        .get::<crate::language::LanguageRegistry>()
        .expect("LanguageRegistry");
    let language = language_registry.descriptor("fixture-lang").expect("语言");
    assert_eq!(language.name, "Fixture Lang");
    assert!(
        language
            .file_type_ids
            .iter()
            .any(|id| id.as_str() == "fixture.file")
    );
    assert_eq!(language.syntax_language.as_deref(), Some("fixture"));
    let server = language.server.as_ref().expect("语言服务器配置");
    assert_eq!(server.id, "fixture-server");
    assert_eq!(server.command, "fixture-lsp");
    assert_eq!(server.args, vec!["--stdio".to_string()]);
    assert_eq!(server.env, vec![("FIXTURE".to_string(), "1".to_string())]);
    assert!(
        application
            .extensions()
            .items(&crate::language::LANGUAGE_EP)
            .iter()
            .any(|entry| entry.value.id == "fixture-lang")
    );

    // 调试适配器贡献进入 DEBUG_ADAPTER_EP。
    let adapters = crate::debugger::adapters(&application);
    let adapter = adapters
        .iter()
        .find(|adapter| adapter.id == "fixture-debug")
        .expect("调试适配器");
    assert_eq!(adapter.display_name, "Fixture Debug");
    assert_eq!(adapter.config.command, "fixture-dap");
    assert_eq!(adapter.config.args, vec!["--dap".to_string()]);
    assert_eq!(
        adapter.config.env,
        vec![("DAP".to_string(), "1".to_string())]
    );

    let snapshot = service.host("fixture.host").expect("宿主快照");
    assert_eq!(snapshot.status, HostStatus::Running);
    assert_eq!(snapshot.host_name.as_deref(), Some("fixture-host"));
    assert_eq!(snapshot.command_count, 1);
    assert_eq!(snapshot.setting_count, 3);
    assert_eq!(snapshot.language_count, 1);
    assert_eq!(snapshot.debug_adapter_count, 1);
    assert!(snapshot.last_error.is_none());
    let diagnostic = service.diagnostic_snapshot(&BTreeSet::new());
    assert_eq!(diagnostic["descriptors"][0]["id"], "fixture.host");
    assert_eq!(diagnostic["loaded"], json!(["fixture.host"]));
    assert_eq!(diagnostic["hosts"][0]["status"], "Running");

    // 保持 applied（设置订阅）存活到设置变更测试结束。
    drop(applied);
    drop(client);
}

#[test]
fn service_rejects_permission_invalid_contribution_and_api_version_without_partial_writes() {
    let application = crate::application::Application::new(temp_root("service-reject"));
    declare_extension_points(&application);
    let service = application.extension_hosts();
    let descriptor =
        RuntimePluginDescriptor::new("fixture.denied", "Denied", "0.1.0", "fixture-host");
    service.register_descriptor(descriptor.clone()).unwrap();
    let TransportFixture { client, .. } = fake_transport();

    let mut result = fixture_result();
    // 未声明权限：任何贡献都拒绝，且不留下设置/命令/语言/调试注册。
    let error = match service.apply_contributions(&application, &descriptor, &client, &result) {
        Ok(_) => panic!("缺权限应拒绝"),
        Err(error) => error,
    };
    assert!(matches!(error, HostError::PermissionDenied(_)), "{error:?}");
    assert_eq!(
        service.host("fixture.denied").unwrap().status,
        HostStatus::Failed
    );
    assert!(
        !application
            .settings_service()
            .is_registered("fixture.greeting")
    );
    assert!(unified_pages(&application).is_empty());
    assert!(
        application
            .extensions()
            .items(&crate::commands::COMMAND_EP)
            .is_empty()
    );

    let permitted = RuntimePluginDescriptor::new("fixture.permitted", "Permitted", "0.1.0", "h")
        .with_permission(RuntimePermission::Command)
        .with_permission(RuntimePermission::Settings)
        .with_permission(RuntimePermission::Language)
        .with_permission(RuntimePermission::DebugAdapter);
    service.register_descriptor(permitted.clone()).unwrap();

    result.api_version = EXTENSION_HOST_API_VERSION + 1;
    let error = service
        .apply_contributions(&application, &permitted, &client, &result)
        .err()
        .expect("API 版本不符应失败");
    assert!(
        matches!(
            error,
            HostError::UnsupportedApiVersion {
                expected: EXTENSION_HOST_API_VERSION,
                actual
            } if actual == EXTENSION_HOST_API_VERSION + 1
        ),
        "{error:?}"
    );

    // 重复命令 id：拒绝且不注册任何命令。
    let mut duplicate = fixture_result();
    duplicate
        .contributions
        .commands
        .push(duplicate.contributions.commands[0].clone());
    let error = service
        .apply_contributions(&application, &permitted, &client, &duplicate)
        .err()
        .expect("重复命令应失败");
    assert!(
        matches!(error, HostError::InvalidContribution(_)),
        "{error:?}"
    );
    assert!(
        application
            .extensions()
            .items(&crate::commands::COMMAND_EP)
            .is_empty()
    );

    // 默认值不符合设置 kind：拒绝且不注册设置。
    let mut invalid_setting = fixture_result();
    invalid_setting.contributions.settings[0].default = Some(json!(123));
    let error = service
        .apply_contributions(&application, &permitted, &client, &invalid_setting)
        .err()
        .expect("默认值无效应失败");
    assert!(
        matches!(error, HostError::InvalidContribution(_)),
        "{error:?}"
    );
    assert!(
        !application
            .settings_service()
            .is_registered("fixture.greeting")
    );

    // 未知插件：拒绝。
    let unknown =
        RuntimePluginDescriptor::new("fixture.unknown", "Unknown", "0.1.0", "unknown-host");
    let error = service
        .apply_contributions(&application, &unknown, &client, &fixture_result())
        .err()
        .expect("未登记插件应失败");
    assert!(matches!(error, HostError::UnknownPlugin(_)), "{error:?}");
}

#[test]
fn service_manifest_dir_resolution_and_failures_are_observable() {
    let root = temp_root("service-manifests");
    let dir = root.join("extensions");
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, descriptor: &RuntimePluginDescriptor| {
        std::fs::write(
            dir.join(name),
            serde_json::to_string_pretty(descriptor).unwrap(),
        )
        .unwrap();
    };
    let base = RuntimePluginDescriptor::new("dep.base", "Base", "1.2.0", "base-host");
    let dependent = RuntimePluginDescriptor::new("app.feature", "Feature", "1.0.0", "feature-host")
        .with_dependency(RuntimeDependency::required("dep.base").with_min_version("1.0.0"));
    write("base.json", &base);
    write("feature.json", &dependent);
    write(
        "disabled.json",
        &RuntimePluginDescriptor::new("disabled", "Disabled", "1.0.0", "host").disabled(),
    );
    std::fs::write(dir.join("broken.json"), "{").unwrap();

    let application = crate::application::Application::new(root.join("config"));
    let service = application.extension_hosts();
    let report = service.load_manifests_from_dir(&dir);
    assert_eq!(report.descriptors.len(), 3);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(service.descriptors().len(), 3);
    assert_eq!(service.manifest_failures().len(), 1);
    let resolution = service.resolve_default(&BTreeSet::new());
    assert_eq!(resolution.loaded_ids(), vec!["dep.base", "app.feature"]);
    assert_eq!(resolution.disabled.len(), 1);
    assert_eq!(resolution.disabled[0].id, "disabled");

    let disabled_by_user = BTreeSet::from(["dep.base".to_string()]);
    let resolution = service.resolve_default(&disabled_by_user);
    assert!(!resolution.is_loaded("app.feature"));
    assert!(
        resolution
            .failures
            .iter()
            .any(|failure| failure.plugin == "app.feature")
    );

    // 重复加载同一目录：已登记 id 不覆盖，记入失败。
    let second = service.load_manifests_from_dir(&dir);
    assert!(second.descriptors.is_empty());
    assert!(second.failures.len() >= 4);
    assert_eq!(service.descriptors().len(), 3);

    let diagnostic = service.diagnostic_snapshot(&disabled_by_user);
    assert_eq!(diagnostic["descriptors"].as_array().unwrap().len(), 3);
    assert!(diagnostic["manifest_failures"].as_array().unwrap().len() >= 2);
    assert!(diagnostic["disabled"].as_array().unwrap().len() >= 2);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn runtime_plugin_descriptor_helpers_and_plugin_id_intern_are_stable() {
    let entry = RuntimeHostEntry::new("host")
        .with_args(["--a"])
        .with_env("K", "V")
        .with_working_directory("C:/work");
    let descriptor = RuntimePluginDescriptor::new("dev.a", "A", "2.0.0", "host")
        .with_entry(entry)
        .with_dependency(RuntimeDependency::optional("dep").with_max_version("3.0.0"))
        .with_permission(RuntimePermission::Network)
        .with_permission(RuntimePermission::Network);
    assert_eq!(descriptor.permissions.len(), 1);
    assert_eq!(descriptor.entry.args, vec!["--a".to_string()]);
    assert_eq!(
        descriptor.entry.working_directory,
        Some(PathBuf::from("C:/work"))
    );
    assert!(validate_runtime_descriptor(&descriptor).is_ok());
    let interned = crate::plugin::PluginId::interned("runtime.plugin");
    let again = crate::plugin::PluginId::interned("runtime.plugin");
    assert_eq!(interned, again);
    assert_eq!(interned.as_str(), "runtime.plugin");
    assert!(crate::plugin::PluginId::interned("").as_str().is_empty());
}

#[test]
fn runtime_resolution_uses_unified_plugin_catalog_with_builtin_plugins() {
    struct BasePlugin;
    impl crate::plugin::Plugin for BasePlugin {
        fn descriptor(&self) -> crate::plugin::PluginDescriptor {
            crate::plugin::PluginDescriptor::new("base.builtin", "Base Builtin", "1.2.0")
        }
        fn contribute(&self, _context: &mut crate::plugin::PluginContext<'_>) {}
    }
    let application = crate::application::Application::new(temp_root("mixed-catalog"));
    let report = application.load_plugins(&[&BasePlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let service = application.extension_hosts();
    service
        .register_descriptor(
            RuntimePluginDescriptor::new("runtime.ext", "Runtime Ext", "0.1.0", "host")
                .with_dependency(
                    RuntimeDependency::required("base.builtin").with_min_version("1.0.0"),
                ),
        )
        .expect("登记依赖内置的运行时插件");
    service
        .register_descriptor(
            RuntimePluginDescriptor::new("runtime.too.new", "Too New", "0.1.0", "host")
                .with_dependency(
                    RuntimeDependency::required("base.builtin").with_min_version("2.0.0"),
                ),
        )
        .expect("登记版本不满足的运行时插件");
    let resolution = service.resolve_default_with_application(&application, &BTreeSet::new());
    assert_eq!(resolution.loaded_ids(), vec!["runtime.ext"]);
    assert!(resolution.failures.iter().any(|failure| {
        failure.plugin == "runtime.too.new" && failure.message.contains("2.0.0")
    }));
    let unified = service.unified_catalog(&application);
    assert!(
        unified
            .descriptors()
            .iter()
            .any(|descriptor| descriptor.id.0 == "base.builtin"
                && descriptor.origin == crate::plugin::PluginOrigin::Builtin),
        "统一目录应包含内置插件描述符"
    );
    assert!(
        unified
            .descriptors()
            .iter()
            .any(|descriptor| descriptor.id.0 == "runtime.ext"
                && descriptor.origin == crate::plugin::PluginOrigin::Runtime),
        "统一目录应包含运行时插件描述符"
    );
}

#[test]
fn service_withdraws_contributions_restores_language_and_allows_reapply() {
    let application = crate::application::Application::new(temp_root("service-withdraw"));
    declare_extension_points(&application);
    let service = application.extension_hosts();
    let descriptor = RuntimePluginDescriptor::new("fixture.host", "Fixture", "0.1.0", "host")
        .with_permission(RuntimePermission::Command)
        .with_permission(RuntimePermission::Settings)
        .with_permission(RuntimePermission::Language)
        .with_permission(RuntimePermission::DebugAdapter);
    service.register_descriptor(descriptor.clone()).unwrap();
    let TransportFixture {
        client, outgoing, ..
    } = fake_transport();
    let result = fixture_result();
    let languages = application
        .services()
        .get::<crate::language::registry::LanguageRegistry>()
        .expect("LanguageRegistry");
    // 平台默认注册表为空；模拟产品语言包先注册 text 基础映射，验证贡献覆盖与撤回恢复。
    languages
        .register(crate::language::LanguageDescriptor::new(
            "text",
            "Plain Text",
            [crate::vfs::FileType::new("text")],
        ))
        .expect("注册基础 text 语言");
    let language_for_txt = |registry: &crate::language::registry::LanguageRegistry| {
        registry
            .descriptor_for_file_type_id("text")
            .map(|descriptor| descriptor.id)
    };
    assert_eq!(language_for_txt(&languages).as_deref(), Some("text"));

    let applied = service
        .apply_contributions(&application, &descriptor, &client, &result)
        .expect("应用贡献");
    assert_eq!(
        language_for_txt(&languages).as_deref(),
        Some("fixture-lang")
    );
    application
        .settings_service()
        .set_raw(
            "fixture.greeting",
            crate::settings::SettingScope::Application,
            json!("custom"),
        )
        .expect("写入外部设置");
    // 清掉初始与变更通知，便于重新装配后检查配置同步。
    while outgoing.try_recv().is_ok() {}

    assert!(service.withdraw_contributions(&application, "fixture.host"));
    assert!(!service.withdraw_contributions(&application, "fixture.host"));
    assert!(
        application
            .extensions()
            .items(&crate::commands::COMMAND_EP)
            .is_empty()
    );
    assert!(unified_pages(&application).is_empty());
    assert!(
        crate::debugger::adapters(&application)
            .iter()
            .all(|adapter| adapter.id != "fixture-debug")
    );
    assert!(
        !application
            .settings_service()
            .is_registered("fixture.greeting")
    );
    assert_eq!(language_for_txt(&languages).as_deref(), Some("text"));
    drop(applied);

    // 撤回后重新握手装配不会撞重复 key，并恢复覆盖前语言与磁盘上的既有设置值。
    let applied_again = service
        .apply_contributions(&application, &descriptor, &client, &result)
        .expect("撤回后可重新装配");
    assert_eq!(
        language_for_txt(&languages).as_deref(),
        Some("fixture-lang")
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("fixture.greeting")
            .unwrap(),
        json!("custom")
    );
    let sync = recv_value(&outgoing);
    assert_eq!(sync["method"], METHOD_DID_CHANGE_CONFIGURATION);
    assert_eq!(sync["params"]["settings"]["fixture.greeting"], "custom");
    drop(applied_again);
}

#[test]
fn sandbox_policy_grants_declared_capabilities_and_rejects_undeclared_reverse_requests() {
    use super::protocol::{
        INVALID_PARAMS, METHOD_HOST_REQUEST_PERMISSION, METHOD_NOT_FOUND, PERMISSION_DENIED,
    };
    use super::sandbox::{HostCapability, HostSandboxPolicy};

    let policy = HostSandboxPolicy::new("fixture.host", [RuntimePermission::FileSystem]);
    assert!(policy.allows_capability(HostCapability::FileSystem));
    assert!(!policy.allows_capability(HostCapability::Network));
    assert!(!policy.allows_capability(HostCapability::ProcessSpawn));
    let granted = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "fileSystem", "operation": "write", "resource": "notes.txt"}),
        )
        .expect("已声明能力应放行");
    assert_eq!(granted["granted"], true);
    assert_eq!(granted["permission"], "fileSystem");
    assert_eq!(granted["plugin"], "fixture.host");
    let denied = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "network", "operation": "connect"}),
        )
        .expect_err("未声明 network 应拒绝");
    assert_eq!(denied.code, PERMISSION_DENIED);
    assert!(denied.message.contains("network"), "{}", denied.message);
    assert!(denied.message.contains("未声明"), "{}", denied.message);
    let process_denied = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "processSpawn", "operation": "spawn"}),
        )
        .expect_err("未声明 processSpawn 应拒绝");
    assert_eq!(process_denied.code, PERMISSION_DENIED);
    let unknown_permission = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "bogus"}),
        )
        .expect_err("未知能力应参数错误");
    assert_eq!(unknown_permission.code, INVALID_PARAMS);
    let unknown_method = policy
        .handle_request("host/other", &json!({}))
        .expect_err("未知方法应拒绝");
    assert_eq!(unknown_method.code, METHOD_NOT_FOUND);

    let TransportFixture {
        client, outgoing, ..
    } = fake_transport();
    policy.install_on(&client);
    client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": "cap-1",
        "method": METHOD_HOST_REQUEST_PERMISSION,
        "params": {"permission": "network", "operation": "connect"}
    }));
    let response = recv_value(&outgoing);
    assert_eq!(response["id"], "cap-1");
    assert_eq!(response["error"]["code"], PERMISSION_DENIED);
    client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": METHOD_HOST_REQUEST_PERMISSION,
        "params": {"permission": "fileSystem", "operation": "write"}
    }));
    let response = recv_value(&outgoing);
    assert_eq!(response["id"], 7);
    assert_eq!(response["result"]["granted"], true);

    // 未安装处理器时保持 P2.2a 契约：反向请求统一 method not found。
    let TransportFixture {
        client: bare,
        outgoing: bare_outgoing,
        ..
    } = fake_transport();
    bare.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": "cap-2",
        "method": METHOD_HOST_REQUEST_PERMISSION,
        "params": {"permission": "fileSystem"}
    }));
    let response = recv_value(&bare_outgoing);
    assert_eq!(response["error"]["code"], METHOD_NOT_FOUND);
}

#[test]
fn persisted_update_state_tracks_upgrade_downgrade_and_recovers_corrupt_state() {
    use super::manifest::RuntimePluginUpdateKind;
    use super::service::{EXTENSIONS_STATE_FILE, ExtensionHostService};

    let root = temp_root("updates");
    let dir = root.join("extensions");
    std::fs::create_dir_all(&dir).unwrap();
    let state_path = root.join(EXTENSIONS_STATE_FILE);
    let write_manifest = |version: &str| {
        let descriptor = RuntimePluginDescriptor::new("update.host", "Update Host", version, "h");
        std::fs::write(
            dir.join("update.json"),
            serde_json::to_string_pretty(&descriptor).unwrap(),
        )
        .unwrap();
    };

    write_manifest("1.0.0");
    let first = ExtensionHostService::with_state_path(&state_path);
    let report = first.load_manifests_from_dir(&dir);
    assert!(report.updates.is_empty(), "首次登记不算更新");
    assert_eq!(
        first.installed_version("update.host").unwrap().last_version,
        "1.0.0"
    );
    let state: Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
    assert_eq!(state["schema_version"], 1);
    assert_eq!(state["installed"]["update.host"]["last_version"], "1.0.0");
    assert!(
        state["installed"]["update.host"]
            .get("previous_version")
            .is_none()
    );

    write_manifest("2.0.0");
    let second = ExtensionHostService::with_state_path(&state_path);
    let report = second.load_manifests_from_dir(&dir);
    assert_eq!(report.updates.len(), 1);
    let update = &report.updates[0];
    assert_eq!(update.plugin_id, "update.host");
    assert_eq!(update.from_version, "1.0.0");
    assert_eq!(update.to_version, "2.0.0");
    assert_eq!(update.kind, RuntimePluginUpdateKind::Upgrade);
    let recorded = second.plugin_update("update.host").expect("更新记录");
    assert_eq!(recorded.from_version, "1.0.0");
    assert_eq!(
        second
            .installed_version("update.host")
            .unwrap()
            .previous_version
            .as_deref(),
        Some("1.0.0")
    );
    let diagnostic = second.diagnostic_snapshot(&BTreeSet::new());
    assert_eq!(diagnostic["updates"][0]["to_version"], "2.0.0");

    write_manifest("1.5.0");
    let third = ExtensionHostService::with_state_path(&state_path);
    let report = third.load_manifests_from_dir(&dir);
    assert_eq!(report.updates[0].kind, RuntimePluginUpdateKind::Downgrade);
    assert_eq!(report.updates[0].from_version, "2.0.0");
    assert_eq!(report.updates[0].to_version, "1.5.0");

    // 损坏的状态文件退回空状态并保留错误可见，登记后可自动写回健康文件。
    std::fs::write(&state_path, "{").unwrap();
    let fourth = ExtensionHostService::with_state_path(&state_path);
    assert!(fourth.state_error().is_some());
    let report = fourth.load_manifests_from_dir(&dir);
    assert!(report.updates.is_empty(), "损坏状态退回空记录后无更新对比");
    let repaired: Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
    assert_eq!(
        repaired["installed"]["update.host"]["last_version"],
        "1.5.0"
    );
    let fifth = ExtensionHostService::with_state_path(&state_path);
    assert!(fifth.state_error().is_none());
    let report = fifth.load_manifests_from_dir(&dir);
    assert!(report.updates.is_empty());
    std::fs::remove_dir_all(&root).ok();
}

fn declare_all_extension_points(application: &crate::application::Application) {
    declare_extension_points(application);
    crate::file_types::declare_extensions(application).expect("文件类型 EP");
}

fn unified_pages(
    application: &crate::application::Application,
) -> Vec<crate::extensions::ExtensionEntry<crate::ui::settings::ConfigurableEP>> {
    let mut pages = application
        .extensions()
        .items(&crate::ui::settings::APPLICATION_CONFIGURABLE_EP);
    pages.extend(
        application
            .extensions()
            .items(&crate::ui::settings::PROJECT_CONFIGURABLE_EP),
    );
    pages
}

fn sample_v2_descriptor() -> RuntimePluginDescriptor {
    let contributes: HostContributions = serde_json::from_value(json!({
        "commands": [{
            "id": "v2.static.cmd",
            "text": "V2 Static Command",
            "icon": "v2",
            "places": ["actionSearch", "mainMenu"],
            "toggle": "checkbox"
        }],
        "settings": [{
            "key": "v2.static.setting",
            "title": "V2 静态设置",
            "description": "清单静态设置",
            "kind": {"type": "string"},
            "default": "static-default"
        }],
        "languages": [{
            "id": "v2-static-lang",
            "name": "V2 Static Lang",
            "file_types": ["text"],
            "file_type_ids": ["v2.static.file"],
            "server": {"command": "v2-lsp", "args": ["--stdio"]}
        }],
        "file_types": [{
            "id": "v2.static.file",
            "name": "V2 Static File",
            "extensions": ["v2f"],
            "fileNames": ["V2FILE"],
            "patterns": ["*.v2f"],
            "priority": 5,
            "icon": "v2-file"
        }],
        "debug_adapters": [{
            "id": "v2.static.dap",
            "display_name": "V2 Static DAP",
            "command": "v2-dap",
            "args": ["--dap"]
        }]
    }))
    .expect("v2 静态贡献夹具");
    RuntimePluginDescriptor::new("v2.reconciled", "V2 Reconciled", "1.0.0", "v2-host")
        .with_v2()
        .with_description("v2 对账夹具")
        .with_permission_grant(super::manifest::RuntimePermissionGrant::constrained(
            RuntimePermission::Command,
            super::manifest::PermissionConstraints {
                ids: Some(vec![
                    "v2.static.cmd".to_string(),
                    "v2.dynamic.cmd".to_string(),
                ]),
                ..Default::default()
            },
        ))
        .with_permission(RuntimePermission::Settings)
        .with_permission(RuntimePermission::Language)
        .with_permission(RuntimePermission::DebugAdapter)
        .with_contributes(contributes)
        .with_activation(super::manifest::ActivationRule::Command(
            "v2.static.cmd".to_string(),
        ))
}

#[test]
fn v2_manifest_parses_static_contributions_constraints_activation_and_rejects_bad_shapes() {
    use super::manifest::{
        ActivationRule, EXTENSION_HOST_API_VERSION_V2, EXTENSION_HOST_SCHEMA_VERSION_V2,
        PermissionConstraints, RuntimePermissionGrant, is_supported_host_api_version,
    };

    let text = r#"{
        "id": "dev.v2",
        "name": "V2 Fixture",
        "version": "1.0.0",
        "schema_version": 2,
        "api_version": 2,
        "description": "v2 manifest",
        "entry": {"program": "v2-host", "args": ["--v2"]},
        "permissions": [
            "settings",
            {"permission": "command", "constraints": {"ids": ["v2.cmd"]}},
            {"permission": "language", "constraints": {"ids": ["v2-lang"]}},
            {"permission": "debugAdapter"},
            {"permission": "process.exec", "constraints": {"program": "git", "args": ["status"]}},
            {"permission": "fs", "constraints": {"roots": ["/workspace"], "read": true, "write": false}},
            {"permission": "network.http", "constraints": {"hosts": ["api.example.com", "*.internal"]}}
        ],
        "contributes": {
            "commands": [{"id": "v2.cmd", "text": "V2 Cmd", "places": ["actionSearch"]}],
            "settings": [{"key": "v2.setting", "title": "V2 Setting", "kind": {"type": "string"}, "default": "x"}],
            "languages": [{"id": "v2-lang", "name": "V2 Lang", "file_types": ["text"]}],
            "fileTypes": [{"id": "v2.file", "name": "V2 File", "extensions": ["v2"], "fileNames": ["V2File"], "priority": 7}],
            "debugAdapters": [{"id": "v2.dap", "display_name": "V2 DAP", "command": "v2-dap"}]
        },
        "activation": ["onStartup", "onCommand:v2.cmd", "onLanguage:v2-lang", "onWorkspaceContains:**/*.v2"]
    }"#;
    let descriptor = parse_runtime_manifest(text, None).expect("合法 v2 清单");
    assert!(descriptor.is_v2());
    assert_eq!(descriptor.schema_version, EXTENSION_HOST_SCHEMA_VERSION_V2);
    assert_eq!(descriptor.api_version, EXTENSION_HOST_API_VERSION_V2);
    assert!(is_supported_host_api_version(descriptor.api_version));
    assert_eq!(
        descriptor.activation,
        vec![
            ActivationRule::Startup,
            ActivationRule::Command("v2.cmd".to_string()),
            ActivationRule::Language("v2-lang".to_string()),
            ActivationRule::WorkspaceContains("**/*.v2".to_string()),
        ]
    );
    let counts = descriptor.static_contribution_counts();
    assert_eq!(
        (
            counts.commands,
            counts.settings,
            counts.languages,
            counts.file_types,
            counts.debug_adapters
        ),
        (1, 1, 1, 1, 1)
    );
    assert_eq!(descriptor.contributes.file_types[0].priority, 7);
    assert_eq!(
        descriptor.contributes.file_types[0].file_names,
        vec!["V2File".to_string()]
    );
    let process = descriptor
        .permissions
        .iter()
        .find(|grant| grant.permission == RuntimePermission::ProcessSpawn)
        .expect("结构化 process.exec 权限");
    assert_eq!(
        process.constraints,
        Some(PermissionConstraints {
            program: Some("git".to_string()),
            args: Some(vec!["status".to_string()]),
            ..Default::default()
        })
    );
    assert_eq!(process.capability_name(), "process.exec");
    let fs = descriptor
        .permissions
        .iter()
        .find(|grant| grant.permission == RuntimePermission::FileSystem)
        .unwrap();
    assert!(
        fs.constraints
            .as_ref()
            .is_some_and(|c| c.read == Some(true) && c.write == Some(false))
    );
    let serialized_grant =
        serde_json::to_value(RuntimePermissionGrant::simple(RuntimePermission::Settings)).unwrap();
    assert_eq!(serialized_grant, json!("settings"));
    let serialized_fs = serde_json::to_value(fs).unwrap();
    assert_eq!(serialized_fs["permission"], json!("fs"));
    assert_eq!(
        serialized_fs["constraints"]["roots"][0],
        json!("/workspace")
    );

    // 往返序列化保持一致（v1 简单权限保持字符串）。
    let round_trip: RuntimePluginDescriptor =
        serde_json::from_str(&serde_json::to_string(&descriptor).unwrap()).unwrap();
    assert_eq!(round_trip, descriptor);

    // v1 缺省行为保持：无 schema_version、无 activation 时默认 onStartup。
    let v1 = parse_runtime_manifest(
        r#"{"id":"dev.v1","name":"V1","version":"1.0.0","entry":{"program":"v1-host"}}"#,
        None,
    )
    .expect("v1 清单");
    assert!(!v1.is_v2());
    assert_eq!(v1.effective_activation(), vec![ActivationRule::Startup]);
    assert!(validate_runtime_descriptor(&v1).is_ok());

    // v2 未知字段严格拒绝并形成清单错误诊断。
    let unknown = parse_runtime_manifest(
        r#"{"id":"dev.bad","name":"Bad","version":"1.0.0","schema_version":2,"api_version":2,
            "entry":{"program":"host"},"unknown_field":true}"#,
        None,
    )
    .expect_err("v2 未知字段应报错");
    assert!(matches!(unknown, ManifestError::Json { .. }));
    assert!(unknown.to_string().contains("未知字段"), "{unknown}");

    // v1 清单不允许夹带 v2 字段。
    let v1_with_v2_field = parse_runtime_manifest(
        r#"{"id":"dev.bad","name":"Bad","version":"1.0.0","entry":{"program":"host"},
            "activation":["onStartup"]}"#,
        None,
    )
    .expect_err("v1 清单不应接受 activation");
    assert!(matches!(v1_with_v2_field, ManifestError::Invalid { .. }));

    // 重复静态贡献 id。
    let duplicate = parse_runtime_manifest(
        r#"{"id":"dev.dup","name":"Dup","version":"1.0.0","schema_version":2,"api_version":2,
            "entry":{"program":"host"},"permissions":["command"],
            "contributes":{"commands":[
                {"id":"dup.cmd","text":"A"},{"id":"dup.cmd","text":"B"}
            ]}}"#,
        None,
    )
    .expect_err("重复静态命令应拒绝");
    assert!(duplicate.to_string().contains("重复"), "{duplicate}");

    // 静态贡献缺权限。
    let missing_permission = parse_runtime_manifest(
        r#"{"id":"dev.perm","name":"Perm","version":"1.0.0","schema_version":2,"api_version":2,
            "entry":{"program":"host"},
            "contributes":{"commands":[{"id":"perm.cmd","text":"Perm"}]}}"#,
        None,
    )
    .expect_err("静态命令缺 command 权限应拒绝");
    assert!(
        missing_permission.to_string().contains("权限"),
        "{missing_permission}"
    );

    // 结构化 command 权限 ids 约束与静态贡献不匹配。
    let constrained = parse_runtime_manifest(
        r#"{"id":"dev.ids","name":"Ids","version":"1.0.0","schema_version":2,"api_version":2,
            "entry":{"program":"host"},
            "permissions":[{"permission":"command","constraints":{"ids":["allowed.cmd"]}}],
            "contributes":{"commands":[{"id":"other.cmd","text":"Other"}]}}"#,
        None,
    )
    .expect_err("静态命令超出权限 ids 约束应拒绝");
    assert!(constrained.to_string().contains("约束"), "{constrained}");

    // 无效权限约束与激活规则。
    let bad_constraints = parse_runtime_manifest(
        r#"{"id":"dev.fs","name":"Fs","version":"1.0.0","schema_version":2,"api_version":2,
            "entry":{"program":"host"},
            "permissions":[{"permission":"fs","constraints":{"roots":[],"read":false,"write":false}}]}"#,
        None,
    )
    .expect_err("非法 fs 约束应拒绝");
    assert!(
        bad_constraints.to_string().contains("roots"),
        "{bad_constraints}"
    );
    let bad_activation = parse_runtime_manifest(
        r#"{"id":"dev.act","name":"Act","version":"1.0.0","schema_version":2,"api_version":2,
            "entry":{"program":"host"},"activation":["onCommand:"]}"#,
        None,
    )
    .expect_err("空 onCommand 应拒绝");
    assert!(matches!(bad_activation, ManifestError::Json { .. }));
    let unsupported_api = parse_runtime_manifest(
        r#"{"id":"dev.api","name":"Api","version":"1.0.0","schema_version":2,"api_version":3,
            "entry":{"program":"host"}}"#,
        None,
    )
    .expect_err("不支持的 API 版本应拒绝");
    assert!(
        unsupported_api.to_string().contains("API 版本"),
        "{unsupported_api}"
    );
}

#[test]
fn service_default_resolution_supports_v1_and_v2_while_explicit_v1_stays_exact() {
    let application = crate::application::Application::new(temp_root("v2-resolve"));
    let service = application.extension_hosts();
    let v1 = RuntimePluginDescriptor::new("resolve.v1", "V1", "1.0.0", "h1");
    let v2 = RuntimePluginDescriptor::new("resolve.v2", "V2", "1.0.0", "h2")
        .with_v2()
        .with_activation(super::manifest::ActivationRule::Command(
            "v2.cmd".to_string(),
        ));
    service.register_descriptor(v1).unwrap();
    service.register_descriptor(v2).unwrap();
    let default = service.resolve_default(&BTreeSet::new());
    assert!(default.failures.is_empty(), "{:?}", default.failures);
    assert_eq!(default.loaded_ids(), vec!["resolve.v1", "resolve.v2"]);
    assert_eq!(default.loaded[0].effective_activation().len(), 1);
    assert_eq!(default.loaded[1].effective_activation().len(), 1);

    let exact_v1 = service.resolve(&BTreeSet::new(), EXTENSION_HOST_API_VERSION);
    assert_eq!(exact_v1.loaded_ids(), vec!["resolve.v1"]);
    assert!(
        exact_v1
            .failures
            .iter()
            .any(|failure| failure.plugin == "resolve.v2" && failure.message.contains("API 版本")),
        "{:?}",
        exact_v1.failures
    );
}

#[test]
fn v2_static_contributions_materialize_reconcile_with_handshake_and_survive_dynamic_withdrawal() {
    use super::manifest::ActivationTrigger;
    use crate::commands::{COMMAND_EP, CommandPlace};
    use crate::settings::SettingScope;

    let root = temp_root("v2-reconcile");
    let application = crate::application::Application::new(&root);
    declare_all_extension_points(&application);
    let service = application.extension_hosts();
    let descriptor = sample_v2_descriptor();
    service.register_descriptor(descriptor.clone()).unwrap();

    let failures = service.materialize_static_contributions(&application);
    assert!(failures.is_empty(), "{failures:?}");
    let snapshot = service.host(&descriptor.id).expect("静态物化后宿主快照");
    assert_eq!(snapshot.status, HostStatus::Inactive);
    assert_eq!(snapshot.static_counts.commands, 1);
    assert_eq!(snapshot.static_counts.settings, 1);
    assert_eq!(snapshot.static_counts.languages, 1);
    assert_eq!(snapshot.static_counts.file_types, 1);
    assert_eq!(snapshot.static_counts.debug_adapters, 1);
    assert_eq!(
        snapshot.activation_rules,
        vec![super::manifest::ActivationRule::Command(
            "v2.static.cmd".to_string()
        )]
    );
    assert!(
        service
            .materialize_static_contributions(&application)
            .is_empty()
    );
    assert!(
        application
            .settings_service()
            .is_registered("v2.static.setting")
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("v2.static.setting")
            .unwrap(),
        json!("static-default")
    );
    assert!(
        application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .any(|entry| entry.value.id == "v2.static.cmd"
                && entry.plugin == crate::plugin::PluginId::interned("v2.reconciled"))
    );
    let languages = application
        .services()
        .get::<crate::language::LanguageRegistry>()
        .expect("LanguageRegistry")
        .clone();
    let file_types = application
        .services()
        .get::<crate::file_types::FileTypeRegistry>()
        .expect("FileTypeRegistry")
        .clone();
    assert!(
        languages
            .descriptor_for_path_with_file_types(std::path::Path::new("demo.v2f"), &file_types)
            .is_some(),
        "静态文件类型/语言应进入注册表"
    );
    assert!(
        crate::debugger::adapters(&application)
            .iter()
            .any(|adapter| adapter.id == "v2.static.dap")
    );

    // 静态命令 handler 触发激活回调并排队命令参数（真实产品运行时负责启动并冲刷）。
    let triggers = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let captured = triggers.clone();
    service.set_activation_hook(std::rc::Rc::new(
        move |_app, _project, plugin_id, trigger, _native| {
            assert_eq!(plugin_id, "v2.reconciled");
            captured.borrow_mut().push(trigger);
            Ok(())
        },
    ));
    let command = application
        .extensions()
        .items(&COMMAND_EP)
        .into_iter()
        .find(|entry| entry.value.id == "v2.static.cmd")
        .expect("静态命令")
        .value
        .clone();
    let mut context = TestCommandContext {
        application: &application,
        project: None,
        place: Some(CommandPlace::ActionSearch),
        data: BTreeMap::from([(
            crate::commands::DATA_SELECTED_PATH.to_string(),
            "C:/demo/a.v2f".to_string(),
        )]),
    };
    command.execute(&mut context);
    assert_eq!(
        triggers.borrow().as_slice(),
        &[ActivationTrigger::Command("v2.static.cmd".to_string())]
    );
    assert_eq!(service.pending_command_count("v2.reconciled"), 1);
    let pending = service.take_pending_commands(&application, "v2.reconciled");
    assert_eq!(pending[0].command, "v2.static.cmd");
    assert_eq!(pending[0].plugin, "v2.reconciled");
    assert_eq!(
        pending[0]
            .data
            .get(crate::commands::DATA_SELECTED_PATH)
            .map(String::as_str),
        Some("C:/demo/a.v2f")
    );

    let checkout = tempfile::tempdir().unwrap();
    let project = application.open_folder(checkout.path()).unwrap();
    context.project = Some(&project);
    command.execute(&mut context);
    assert_eq!(service.pending_command_count("v2.reconciled"), 0);
    project.set_trusted(true).unwrap();
    command.execute(&mut context);
    assert_eq!(service.pending_command_count("v2.reconciled"), 1);
    project.set_trusted(false).unwrap();
    assert!(
        service
            .take_pending_commands(&application, "v2.reconciled")
            .is_empty()
    );

    // 握手结果 = 静态声明精确重复 + 动态新增贡献；对账后只应用动态增量。
    let mut runtime_contributions = descriptor.contributes.clone();
    runtime_contributions.commands.push(
        serde_json::from_value(json!({
            "id": "v2.dynamic.cmd",
            "text": "V2 Dynamic Command",
            "places": ["actionSearch"]
        }))
        .unwrap(),
    );
    runtime_contributions.settings.push(
        serde_json::from_value(json!({
            "key": "v2.dynamic.setting",
            "title": "V2 动态设置",
            "kind": {"type": "string"},
            "default": "dynamic-default"
        }))
        .unwrap(),
    );
    runtime_contributions.languages.push(
        serde_json::from_value(json!({
            "id": "v2-dynamic-lang",
            "name": "V2 Dynamic Lang",
            "file_types": ["text"]
        }))
        .unwrap(),
    );
    runtime_contributions.file_types.push(
        serde_json::from_value(json!({
            "id": "v2.dynamic.file",
            "name": "V2 Dynamic File",
            "extensions": ["v2d"]
        }))
        .unwrap(),
    );
    let result = InitializeResult {
        host_name: "v2-host".to_string(),
        host_version: "1.0.0".to_string(),
        api_version: super::manifest::EXTENSION_HOST_API_VERSION_V2,
        contributions: runtime_contributions,
    };
    let TransportFixture {
        client, outgoing, ..
    } = fake_transport();
    application
        .settings_service()
        .set_raw(
            "v2.static.setting",
            SettingScope::Application,
            json!("custom"),
        )
        .unwrap();
    let applied = service
        .apply_contributions(&application, &descriptor, &client, &result)
        .expect("对账并应用动态贡献");
    assert_eq!(applied.command_ids.len(), 2);
    assert!(applied.command_ids.contains(&"v2.static.cmd".to_string()));
    assert!(applied.command_ids.contains(&"v2.dynamic.cmd".to_string()));
    assert_eq!(
        applied.setting_keys,
        vec![
            "v2.dynamic.setting".to_string(),
            "v2.static.setting".to_string()
        ]
    );
    assert_eq!(applied.language_ids.len(), 2);
    assert_eq!(applied.file_type_ids.len(), 2);
    assert_eq!(applied.debug_adapter_ids, vec!["v2.static.dap".to_string()]);
    let config_sync = recv_value(&outgoing);
    assert_eq!(config_sync["method"], METHOD_DID_CHANGE_CONFIGURATION);
    assert_eq!(
        config_sync["params"]["settings"]["v2.static.setting"],
        json!("custom")
    );
    assert_eq!(
        config_sync["params"]["settings"]["v2.dynamic.setting"],
        json!("dynamic-default")
    );

    // 静态命令只有一条、动态命令进入；设置页同一 owner 合并成一张页、两个字段。
    let commands = application.extensions().items(&COMMAND_EP);
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry.value.id == "v2.static.cmd")
            .count(),
        1
    );
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry.value.id == "v2.dynamic.cmd")
            .count(),
        1
    );
    let plugin_pages: Vec<_> = unified_pages(&application)
        .into_iter()
        .filter(|entry| entry.value.id == "runtime.v2.reconciled.settings")
        .collect();
    assert_eq!(plugin_pages.len(), 1, "静态+动态设置应合并为单页");
    assert_eq!(plugin_pages[0].value.fields.len(), 2);
    assert!(
        application
            .settings_service()
            .is_registered("v2.dynamic.setting")
    );

    let snapshot = service.host("v2.reconciled").unwrap();
    assert_eq!(snapshot.status, HostStatus::Running);
    assert_eq!(snapshot.host_name.as_deref(), Some("v2-host"));
    assert_eq!(snapshot.api_version, Some(2));
    assert_eq!(snapshot.command_count, 2);
    assert_eq!(snapshot.setting_count, 2);
    assert_eq!(snapshot.language_count, 2);
    assert_eq!(snapshot.file_type_count, 2);
    assert_eq!(snapshot.debug_adapter_count, 1);

    // 撤回动态贡献：静态命令/设置/语言/文件类型/调试适配器保留，且覆盖恢复语义不回退。
    assert!(service.withdraw_contributions(&application, "v2.reconciled"));
    assert!(!service.withdraw_contributions(&application, "v2.reconciled"));
    let commands = application.extensions().items(&COMMAND_EP);
    assert!(
        commands
            .iter()
            .any(|entry| entry.value.id == "v2.static.cmd")
    );
    assert!(
        commands
            .iter()
            .all(|entry| entry.value.id != "v2.dynamic.cmd")
    );
    assert!(
        application
            .settings_service()
            .is_registered("v2.static.setting")
    );
    assert!(
        !application
            .settings_service()
            .is_registered("v2.dynamic.setting")
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("v2.static.setting")
            .unwrap(),
        json!("custom"),
        "静态设置磁盘值在动态回滚/重新物化后保留"
    );
    let plugin_pages: Vec<_> = unified_pages(&application)
        .into_iter()
        .filter(|entry| entry.value.id == "runtime.v2.reconciled.settings")
        .collect();
    assert_eq!(plugin_pages.len(), 1);
    assert_eq!(plugin_pages[0].value.fields.len(), 1);
    assert!(languages.descriptor("v2-static-lang").is_some());
    assert!(languages.descriptor("v2-dynamic-lang").is_none());
    assert!(
        crate::debugger::adapters(&application)
            .iter()
            .any(|adapter| adapter.id == "v2.static.dap")
    );

    // 握手指纹冲突：同 id 不同内容整批拒绝，静态声明不被覆盖。
    let mut conflicting = descriptor.contributes.clone();
    conflicting.commands[0].text = "被篡改的命令".to_string();
    let conflicting_result = InitializeResult {
        host_name: "v2-host".to_string(),
        host_version: "1.0.0".to_string(),
        api_version: super::manifest::EXTENSION_HOST_API_VERSION_V2,
        contributions: conflicting,
    };
    let error = service
        .apply_contributions(&application, &descriptor, &client, &conflicting_result)
        .err()
        .expect("冲突握手应被拒绝");
    assert!(
        matches!(error, HostError::InvalidContribution(_)),
        "{error:?}"
    );
    let static_command = application
        .extensions()
        .items(&COMMAND_EP)
        .into_iter()
        .find(|entry| entry.value.id == "v2.static.cmd")
        .expect("静态命令仍在");
    assert_eq!(static_command.value.text, "V2 Static Command");

    // 动态新增命令超出 command 权限 ids 约束：拒绝且不污染注册表。
    let mut denied = HostContributions::default();
    denied.commands.push(HostCommandContribution {
        id: "evil.cmd".to_string(),
        text: "Evil".to_string(),
        icon: None,
        places: vec![HostCommandPlace::ActionSearch],
        toggle: HostCommandToggle::None,
    });
    let denied_result = InitializeResult {
        host_name: "v2-host".to_string(),
        host_version: "1.0.0".to_string(),
        api_version: super::manifest::EXTENSION_HOST_API_VERSION_V2,
        contributions: denied,
    };
    let error = service
        .apply_contributions(&application, &descriptor, &client, &denied_result)
        .err()
        .expect("越权命令应被拒绝");
    assert!(matches!(error, HostError::PermissionDenied(_)), "{error:?}");
    assert!(
        application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .all(|entry| entry.value.id != "evil.cmd")
    );

    // 撤回静态贡献（禁用路径）后全部清空。
    assert!(service.withdraw_static_contributions(&application, "v2.reconciled"));
    assert!(
        application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .all(|entry| entry.value.id != "v2.static.cmd")
    );
    assert!(
        !application
            .settings_service()
            .is_registered("v2.static.setting")
    );
    assert!(application.extensions().items(&COMMAND_EP).is_empty());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn sandbox_policy_enforces_structured_constraints_for_process_fs_and_network() {
    use super::manifest::{PermissionConstraints, RuntimePermissionGrant};
    use super::protocol::{INVALID_PARAMS, METHOD_HOST_REQUEST_PERMISSION, PERMISSION_DENIED};
    use super::sandbox::{HostCapability, HostSandboxPolicy};

    let policy = HostSandboxPolicy::new(
        "constrained.host",
        [
            RuntimePermissionGrant::constrained(
                RuntimePermission::ProcessSpawn,
                PermissionConstraints {
                    program: Some("git".to_string()),
                    args: Some(vec!["status".to_string()]),
                    ..Default::default()
                },
            ),
            RuntimePermissionGrant::constrained(
                RuntimePermission::FileSystem,
                PermissionConstraints {
                    roots: Some(vec!["/workspace".to_string()]),
                    read: Some(true),
                    write: Some(false),
                    ..Default::default()
                },
            ),
            RuntimePermissionGrant::constrained(
                RuntimePermission::Network,
                PermissionConstraints {
                    hosts: Some(vec![
                        "api.example.com".to_string(),
                        "*.internal".to_string(),
                    ]),
                    ..Default::default()
                },
            ),
        ],
    );
    assert!(policy.allows_capability(HostCapability::ProcessSpawn));
    assert!(policy.allows_capability(HostCapability::FileSystem));
    assert!(policy.allows_capability(HostCapability::Network));

    let granted = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "fileSystem", "operation": "read", "resource": "/workspace/src/main.rs"}),
        )
        .expect("约束内读取应放行");
    assert_eq!(granted["granted"], true);
    assert_eq!(granted["constrained"], true);
    let denied = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "fileSystem", "operation": "read", "resource": "/etc/passwd"}),
        )
        .expect_err("根目录外读取应拒绝");
    assert_eq!(denied.code, PERMISSION_DENIED);
    assert!(denied.message.contains("约束"), "{}", denied.message);
    let write_denied = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "fileSystem", "operation": "write", "resource": "/workspace/src/main.rs"}),
        )
        .expect_err("只读约束下写入应拒绝");
    assert_eq!(write_denied.code, PERMISSION_DENIED);

    let process_ok = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "process.exec", "program": "git", "args": ["status"]}),
        )
        .expect("命中 program/args 约束应放行");
    assert_eq!(process_ok["permission"], "processSpawn");
    let process_bad_program = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "processSpawn", "program": "rm", "args": ["-rf", "/"]}),
        )
        .expect_err("不同程序应拒绝");
    assert_eq!(process_bad_program.code, PERMISSION_DENIED);
    let process_bad_args = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "processSpawn", "program": "git", "args": ["push"]}),
        )
        .expect_err("不同参数应拒绝");
    assert_eq!(process_bad_args.code, PERMISSION_DENIED);

    let network_ok = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "network.http", "operation": "connect", "resource": "https://api.example.com/v1"}),
        )
        .expect("允许主机应放行");
    assert_eq!(network_ok["permission"], "network");
    let wildcard_ok = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "network", "operation": "connect", "host": "svc.internal"}),
        )
        .expect("通配子域应放行");
    assert_eq!(wildcard_ok["granted"], true);
    let network_denied = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "network", "operation": "connect", "resource": "https://evil.example.net"}),
        )
        .expect_err("未允许主机应拒绝");
    assert_eq!(network_denied.code, PERMISSION_DENIED);
    let unknown = policy
        .handle_request(
            METHOD_HOST_REQUEST_PERMISSION,
            &json!({"permission": "bogus"}),
        )
        .expect_err("未知权限应参数错误");
    assert_eq!(unknown.code, INVALID_PARAMS);

    // 未约束的旧式简单权限仍保持旧行为（任意请求放行）。
    let legacy = HostSandboxPolicy::new("legacy.host", [RuntimePermission::FileSystem]);
    assert_eq!(
        legacy
            .handle_request(
                METHOD_HOST_REQUEST_PERMISSION,
                &json!({"permission": "fileSystem", "operation": "write", "resource": "anything.txt"}),
            )
            .unwrap()["constrained"],
        false
    );
}
