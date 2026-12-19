//! INF-P2.2a 产品集成测试：扩展目录清单由产品 bootstrap 载入、诊断包暴露运行时插件状态，
//! 外部宿主贡献（命令/设置页/语言/调试适配器）落到产品消费者（设置搜索/语言解析/命令派发）。

use std::collections::BTreeMap;
use std::sync::mpsc;

use gpui_kit::TestAppContext;
use keyide_platform::application::Application;
use keyide_platform::commands::{CommandContext, CommandPlace, DATA_SELECTED_PATH};
use keyide_platform::extension_host::protocol::{
    METHOD_COMMAND_EXECUTE, METHOD_DID_CHANGE_CONFIGURATION,
};
use keyide_platform::extension_host::{
    ExtensionHostClient, InitializeResult, RuntimePermission, RuntimePluginDescriptor,
};
use keyide_platform::settings::SettingScope;
use serde_json::json;

fn prepare_config_with_manifest(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-p2-2-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let project = base.join("project");
    let config = base.join("config");
    let extensions = config.join("extensions");
    std::fs::create_dir_all(&project).expect("建工程目录");
    std::fs::create_dir_all(&extensions).expect("建扩展目录");
    std::fs::write(project.join("README.md"), "# demo\n").expect("写工程文件");
    let manifest = json!({
        "id": "product.fixture.host",
        "name": "Product Fixture",
        "version": "0.2.0",
        "api_version": 1,
        "description": "产品夹具外部插件",
        "entry": {"program": "keyide-missing-product-fixture-host"},
        "permissions": ["command", "settings", "language", "debugAdapter"],
        "dependencies": [{"id": "core", "min_version": "0.1.0"}]
    });
    std::fs::write(
        extensions.join("product-fixture.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .expect("写清单");
    std::fs::write(extensions.join("broken.json"), "{").expect("写坏清单");
    (base, config)
}

struct ProductCommandContext<'a> {
    application: &'a Application,
    project: Option<&'a keyide_platform::Project>,
    place: Option<CommandPlace>,
    data: BTreeMap<String, String>,
}

impl CommandContext for ProductCommandContext<'_> {
    fn application(&self) -> &Application {
        self.application
    }

    fn project(&self) -> Option<&keyide_platform::Project> {
        self.project
    }

    fn place(&self) -> Option<CommandPlace> {
        self.place
    }

    fn data(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }
}

fn fixture_result() -> InitializeResult {
    serde_json::from_value(json!({
        "host_name": "product-fixture-host",
        "host_version": "0.2.0",
        "api_version": 1,
        "contributions": {
            "commands": [{
                "id": "product.fixture.hello",
                "text": "Product Fixture Hello",
                "places": ["actionSearch", "mainMenu"],
                "toggle": "checkbox"
            }],
            "settings": [
                {
                    "key": "product.fixture.greeting",
                    "title": "Product Fixture 问候语",
                    "kind": {"type": "string"},
                    "default": "hello"
                },
                {
                    "key": "product.fixture.mode",
                    "title": "Product Fixture 模式",
                    "kind": {"type": "choice", "values": ["fast", "safe"]},
                    "default": "safe"
                }
            ],
            "languages": [{
                "id": "product-fixture-lang",
                "name": "Product Fixture Lang",
                "file_types": ["markdown"],
                "server": {"command": "product-fixture-lsp", "args": ["--stdio"]}
            }],
            "debug_adapters": [{
                "id": "product-fixture-debug",
                "display_name": "Product Fixture Debug",
                "command": "product-fixture-dap",
                "args": ["--dap"]
            }]
        }
    }))
    .expect("产品夹具初始化结果")
}

#[gpui_kit::test]
fn language_pack_contributions_withdraw_and_reinstall_clean_syntax_and_registries(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| crate::app::init_with_plugins(cx, &[]));
    cx.update(|cx| {
        let application = keyide_ui::host::current_application(cx)
            .expect("应用")
            .clone();
        let pipeline = application.contribution_pipeline();
        let receipt =
            crate::language_pack::install_contributions(&application).expect("取得语言包回执");
        assert!(application.syntax_registry().supports("rust"));
        pipeline.rollback(&application, &receipt);
        assert!(!application.syntax_registry().supports("rust"));
        assert!(
            application.syntax_registry().language_ids().is_empty(),
            "撤回语言包后不应遗留任何语法提供者"
        );
        assert_eq!(
            crate::language::descriptor_for_path(cx, std::path::Path::new("src/main.rs")),
            None
        );
        assert_eq!(
            crate::language::file_types(cx)
                .classify(std::path::Path::new("src/main.rs"))
                .as_str(),
            "unknown"
        );
        let reinstall =
            crate::language_pack::install_contributions(&application).expect("重装语言包");
        assert!(application.syntax_registry().supports("rust"));
        let descriptor =
            crate::language::descriptor_for_path(cx, std::path::Path::new("src/main.rs"))
                .expect("重装后可解析 Rust");
        assert_eq!(descriptor.id, "rust");
        assert_eq!(
            crate::language::file_types(cx)
                .classify(std::path::Path::new("src/main.rs"))
                .as_str(),
            "rust"
        );
        pipeline.rollback(&application, &reinstall);
    });
}

#[gpui_kit::test]
fn extension_manifest_directory_is_consumed_by_product_bootstrap_and_diagnostics(
    cx: &mut TestAppContext,
) {
    let (base, config) = prepare_config_with_manifest("manifest");
    let project_root = base.join("project");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &project_root, config.clone(), &[])
            .expect("装配产品工程");
    });
    cx.run_until_parked();

    let application = cx.update(|cx| {
        keyide_ui::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let descriptors = application.extension_hosts().descriptors();
    assert_eq!(descriptors.len(), 1);
    assert_eq!(descriptors[0].id, "product.fixture.host");
    assert_eq!(descriptors[0].version, "0.2.0");
    assert!(descriptors[0].has_permission(RuntimePermission::Command));
    let manifest_failures = application.extension_hosts().manifest_failures();
    assert_eq!(manifest_failures.len(), 1);
    assert!(manifest_failures[0].path.ends_with("broken.json"));
    let resolution = application
        .extension_hosts()
        .resolve_default_with_application(&application, &std::collections::BTreeSet::new());
    assert_eq!(resolution.loaded_ids(), vec!["product.fixture.host"]);
    assert!(
        application.syntax_registry().supports("rust"),
        "静态语言包应与运行时插件共存于独立 SyntaxRegistry"
    );
    assert_eq!(
        application.syntax_registry().owner_of("rust"),
        Some(crate::language_pack::LANGUAGE_PACK_PLUGIN)
    );

    let bundle = cx
        .update(|cx| crate::app::diagnostic_bundle(cx))
        .expect("产品诊断包");
    assert_eq!(
        bundle.state["runtime_plugins"]["descriptors"][0]["id"],
        "product.fixture.host"
    );
    assert_eq!(
        bundle.state["runtime_plugins"]["loaded"],
        json!(["product.fixture.host"])
    );
    assert_eq!(
        bundle.state["runtime_plugins"]["manifest_failures"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let files = cx
        .update(|cx| crate::app::export_diagnostics(cx, &base.join("diag")))
        .expect("导出诊断包")
        .expect("写诊断包");
    let report = std::fs::read_to_string(&files.report).expect("读诊断报告");
    assert!(report.contains("product.fixture.host"));
    assert!(report.contains("runtime_plugins"));
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn external_host_contributions_reach_product_settings_language_commands_and_diagnostics(
    cx: &mut TestAppContext,
) {
    let (base, config) = prepare_config_with_manifest("contributions");
    let project_root = base.join("project");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &project_root, config.clone(), &[])
            .expect("装配产品工程");
    });
    cx.run_until_parked();

    let (sender, outgoing) = mpsc::channel();
    let (client, _events) = ExtensionHostClient::new(sender);
    let client_for_apply = client.clone();
    let (applied, application) = cx.update(|cx| {
        let application = keyide_ui::host::current_application(cx)
            .expect("应用")
            .clone();
        let service = application.extension_hosts();
        let descriptor = service
            .descriptor("product.fixture.host")
            .expect("清单已由 bootstrap 载入");
        let result = fixture_result();
        let applied = service
            .apply_contributions(&application, &descriptor, &client_for_apply, &result)
            .expect("应用外部宿主贡献");
        (applied, application)
    });

    // 产品设置搜索（设置窗口目录树的数据源）看见外部插件设置页；字段走 SETTINGS_PAGE_EP。
    let hits = crate::settings::search(Some(&application), "Product Fixture", 10);
    assert!(
        hits.iter()
            .any(|hit| hit.page_id == "plugin:runtime.product.fixture.host.settings"),
        "设置搜索应命中外部插件设置页: {hits:?}"
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("product.fixture.greeting")
            .unwrap(),
        json!("hello")
    );

    // 外部语言贡献覆盖对应文件类型解析（产品 language::descriptor_for_path 消费者）。
    let descriptor =
        cx.update(|cx| crate::language::descriptor_for_path(cx, std::path::Path::new("README.md")));
    let descriptor = descriptor.expect("markdown 语言");
    assert_eq!(descriptor.id, "product-fixture-lang");
    assert_eq!(
        descriptor
            .server
            .as_ref()
            .map(|server| server.command.as_str()),
        Some("product-fixture-lsp")
    );

    // 外部调试适配器出现在平台调试适配器列表。
    assert!(
        keyide_platform::debugger::adapters(&application)
            .iter()
            .any(|adapter| adapter.id == "product-fixture-debug")
    );

    // 产品命令表读取 COMMAND_EP：插件命令 handler 将 command/execute 转发到外部宿主。
    let commands = application
        .extensions()
        .items(&keyide_platform::commands::COMMAND_EP);
    let command = commands
        .iter()
        .find(|entry| entry.value.id == "product.fixture.hello")
        .expect("外部插件命令");
    let project = application.open_project("product-demo");
    let mut context = ProductCommandContext {
        application: &application,
        project: Some(&project),
        place: Some(CommandPlace::ActionSearch),
        data: BTreeMap::from([(
            DATA_SELECTED_PATH.to_string(),
            "C:/demo/main.rs".to_string(),
        )]),
    };
    command.value.execute(&mut context);
    // 消费初始配置同步通知，再验证命令通知。
    let mut command_message = None;
    for _ in 0..4 {
        let Ok(message) = outgoing.recv_timeout(std::time::Duration::from_secs(1)) else {
            break;
        };
        if message["method"] == METHOD_COMMAND_EXECUTE {
            command_message = Some(message);
            break;
        }
    }
    let command_message = command_message.expect("收到 command/execute 通知");
    assert_eq!(
        command_message["params"]["command"],
        "product.fixture.hello"
    );
    assert_eq!(command_message["params"]["plugin"], "product.fixture.host");

    // 设置修改同步到宿主（AppliedContributions 持有订阅）。
    application
        .settings_service()
        .set_raw(
            "product.fixture.greeting",
            SettingScope::Application,
            json!("changed"),
        )
        .expect("修改外部设置");
    let sync = outgoing
        .recv_timeout(std::time::Duration::from_secs(1))
        .expect("收到设置变更通知");
    assert_eq!(sync["method"], METHOD_DID_CHANGE_CONFIGURATION);
    assert_eq!(
        sync["params"]["settings"]["product.fixture.greeting"],
        "changed"
    );

    let bundle = cx
        .update(|cx| crate::app::diagnostic_bundle(cx))
        .expect("产品诊断包");
    assert_eq!(
        bundle.state["runtime_plugins"]["hosts"][0]["plugin_id"],
        "product.fixture.host"
    );
    assert_eq!(
        bundle.state["runtime_plugins"]["hosts"][0]["status"],
        "Running"
    );

    // 未声明权限的宿主要贡献设置必须被拒绝且不污染产品设置注册表。
    let denied =
        RuntimePluginDescriptor::new("product.denied.host", "Denied", "0.1.0", "denied-host");
    application
        .extension_hosts()
        .register_descriptor(denied.clone())
        .unwrap();
    let error = application
        .extension_hosts()
        .apply_contributions(&application, &denied, &client, &fixture_result())
        .err()
        .expect("无权限应失败");
    assert!(matches!(
        error,
        keyide_platform::extension_host::HostError::PermissionDenied(_)
    ));

    drop(applied);
    std::fs::remove_dir_all(&base).ok();
}
