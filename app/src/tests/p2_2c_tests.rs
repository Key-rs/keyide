//! INF-P2.2c 产品集成测试：运行时插件持久化禁用/启用、清单更新检测与设置页更新状态、
//! 宿主权限沙箱反向能力裁决（真实夹具宿主进程）。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, ReadGlobal as _, TestAppContext, px, size};
use keyide_platform::commands::COMMAND_EP;
use keyide_platform::extension_host::protocol::PERMISSION_DENIED;
use keyide_platform::extension_host::{
    EXTENSIONS_STATE_FILE, ExtensionHostClient, ExtensionHostService, HostError, HostStatus,
    RuntimePluginUpdateKind,
};
use keyide_platform::plugin::PluginId;
use serde_json::{Value, json};

struct IoExecutorGuard;

impl IoExecutorGuard {
    fn install() -> Self {
        let platform = gpui_kit::platform::current_platform(true);
        let executor = platform.background_executor();
        Box::leak(Box::new(platform));
        crate::extension_host_runtime::set_test_io_executor(Some(executor));
        Self
    }
}

impl Drop for IoExecutorGuard {
    fn drop(&mut self) {
        crate::extension_host_runtime::set_test_io_executor(None);
    }
}

fn fixture_program() -> PathBuf {
    let name = if cfg!(windows) {
        "keyide-extension-host-fixture.exe"
    } else {
        "keyide-extension-host-fixture"
    };
    let mut dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    while let Some(current) = dir {
        let candidate = current.join(name);
        if candidate.is_file() {
            return candidate;
        }
        dir = current.parent().map(Path::to_path_buf);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("target")
        .join("debug")
        .join(name)
}

fn temp_base(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-p2-2c-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let project = base.join("project");
    let config = base.join("config");
    let extensions = config.join("plugins");
    std::fs::create_dir_all(&project).expect("建工程目录");
    std::fs::create_dir_all(&extensions).expect("建扩展目录");
    std::fs::write(project.join("notes.txt"), "hello\n").expect("写测试文件");
    (base, project, config)
}

fn write_manifest(
    config: &Path,
    file: &str,
    id: &str,
    name: &str,
    version: &str,
    program: &str,
    permissions: &[&str],
) {
    let manifest = json!({
        "id": id,
        "name": name,
        "version": version,
        "api_version": 1,
        "description": "产品 Extension Host 夹具",
        "entry": {"program": program, "args": []},
        "permissions": permissions
    });
    let dir = config.join("plugins");
    std::fs::create_dir_all(&dir).expect("建扩展目录");
    std::fs::write(
        dir.join(file),
        serde_json::to_string_pretty(&manifest).expect("序列化清单"),
    )
    .expect("写清单");
}

fn pump_until(
    cx: &mut TestAppContext,
    description: &str,
    mut predicate: impl FnMut(&mut TestAppContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        cx.run_until_parked();
        if predicate(cx) {
            return;
        }
        if Instant::now() >= deadline {
            panic!("等待条件超时: {description}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn host_status(cx: &mut TestAppContext, plugin_id: &str) -> Option<HostStatus> {
    cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .and_then(|application| application.extension_hosts().host(plugin_id))
            .map(|snapshot| snapshot.status)
    })
}

fn open_plugins_settings(cx: &mut TestAppContext) -> (AnyWindowHandle, AnyWindowHandle) {
    let main: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(main, |_, window, cx| {
        window.render_frame(cx);
        crate::settings::open_at(window, cx, Some("plugins"), None);
    })
    .expect("打开设置窗口");
    cx.run_until_parked();
    let settings = cx
        .windows()
        .into_iter()
        .find(|handle| *handle != main)
        .expect("设置窗口句柄");
    (main, settings)
}

fn fixture_has_command(cx: &gpui_kit::App, id: &str) -> bool {
    let Some(application) = keyide_ui::api::host::current_application(cx) else {
        return false;
    };
    application
        .extensions()
        .items(&COMMAND_EP)
        .iter()
        .any(|entry| entry.value.id == id)
}

#[gpui_kit::test]
fn persisted_disabled_runtime_plugin_is_skipped_on_boot_and_toggle_starts_and_stops_it(
    cx: &mut TestAppContext,
) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("toggle");
    let fixture = fixture_program().to_string_lossy().into_owned();
    write_manifest(
        &config,
        "fixture.json",
        "fixture.host",
        "Fixture Host",
        "0.1.0",
        &fixture,
        &[
            "command",
            "settings",
            "language",
            "debugAdapter",
            "fileSystem",
        ],
    );
    // 先持久化用户禁用状态（与 P0.1b `plugins.disabled` 同一设置 key）。
    let seed = keyide_platform::Application::new(&config);
    seed.set_plugin_enabled("fixture.host", false)
        .expect("持久化禁用");
    drop(seed);

    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("装配产品工程");
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert!(!application.is_plugin_enabled("fixture.host").unwrap());
        assert!(
            application
                .disabled_plugin_ids()
                .unwrap()
                .iter()
                .any(|id| id == "fixture.host"),
            "禁用列表应包含夹具宿主"
        );
        assert!(
            application.extension_hosts().host("fixture.host").is_none(),
            "持久化禁用的插件启动时不应拉起宿主"
        );
        assert!(
            !crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(cx, "fixture.host")
        );
        assert!(!fixture_has_command(cx, "fixture.hello"));
    });

    let (_main, settings) = open_plugins_settings(cx);
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-row-fixture.host", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 已禁用")
        );
        assert_eq!(
            window.find("settings-plugin-toggle-fixture.host").label(),
            Some("启用")
        );
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.host")
                .is_none()
        );
        assert!(
            window
                .try_find("settings-plugin-restart-fixture.host")
                .is_none()
        );
        window.click("settings-plugin-toggle-fixture.host", cx);
        window.render_frame(cx);
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(!application.is_plugin_enabled("fixture.host").unwrap());
        assert_eq!(
            window.find("settings-plugin-toggle-fixture.host").label(),
            Some("禁用")
        );
        window.click("settings-apply", cx);
    })
    .expect("启用草稿在 Apply 后生效");
    pump_until(cx, "启用后宿主恢复 Running", |cx| {
        host_status(cx, "fixture.host") == Some(HostStatus::Running)
    });
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        assert!(application.is_plugin_enabled("fixture.host").unwrap());
        assert!(
            application
                .disabled_plugin_ids()
                .unwrap()
                .iter()
                .all(|id| id != "fixture.host")
        );
        assert!(fixture_has_command(cx, "fixture.hello"));
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(crate::action::ActionId::new("fixture.hello"))
                .is_some()
        );
    });
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 运行中")
        );
        assert_eq!(
            window.find("settings-plugin-toggle-fixture.host").label(),
            Some("禁用")
        );
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.host")
                .is_some()
        );
        window.click("settings-plugin-toggle-fixture.host", cx);
        window.render_frame(cx);
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(application.is_plugin_enabled("fixture.host").unwrap());
        assert!(fixture_has_command(cx, "fixture.hello"));
        window.click("settings-apply", cx);
    })
    .expect("禁用草稿在 Apply 后生效");
    cx.run_until_parked();
    assert_eq!(host_status(cx, "fixture.host"), Some(HostStatus::Stopped));
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert!(!application.is_plugin_enabled("fixture.host").unwrap());
        assert!(
            application
                .disabled_plugin_ids()
                .unwrap()
                .iter()
                .any(|id| id == "fixture.host")
        );
        assert!(!fixture_has_command(cx, "fixture.hello"));
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(crate::action::ActionId::new("fixture.hello"))
                .is_none()
        );
    });
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 已禁用")
        );
        assert_eq!(
            window.find("settings-plugin-toggle-fixture.host").label(),
            Some("启用")
        );
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.host")
                .is_none()
        );
    })
    .expect("禁用后插件页状态");

    // 持久化验证：设置文件落盘，新 Application 读取同一禁用状态。
    assert!(
        config
            .join("options")
            .join("plugins.disabled.json")
            .exists()
    );
    let fresh = keyide_platform::Application::new(&config);
    assert!(!fresh.is_plugin_enabled("fixture.host").unwrap());
    assert!(
        fresh
            .disabled_plugin_ids()
            .unwrap()
            .iter()
            .any(|id| id == "fixture.host")
    );
    drop(fresh);

    cx.update(crate::extension_host_runtime::shutdown_all);
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn manifest_update_is_recorded_persisted_and_displayed_in_plugins_page(cx: &mut TestAppContext) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("update");
    let fixture = fixture_program().to_string_lossy().into_owned();
    write_manifest(
        &config,
        "fixture.json",
        "fixture.host",
        "Fixture Host",
        "0.1.0",
        &fixture,
        &["command", "settings", "language", "debugAdapter"],
    );
    let state_path = config.join("options").join(EXTENSIONS_STATE_FILE);
    let seed = ExtensionHostService::with_state_path(&state_path);
    let report = seed.load_manifests_from_dir(&config.join("plugins"));
    assert!(report.updates.is_empty());
    assert_eq!(
        seed.installed_version("fixture.host").unwrap().last_version,
        "0.1.0"
    );
    drop(seed);

    // 升级清单版本，重启产品后应检测到并持久化更新记录。
    write_manifest(
        &config,
        "fixture.json",
        "fixture.host",
        "Fixture Host",
        "0.2.0",
        &fixture,
        &["command", "settings", "language", "debugAdapter"],
    );
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("装配产品工程");
    });
    pump_until(cx, "夹具宿主自动启动并完成握手", |cx| {
        host_status(cx, "fixture.host") == Some(HostStatus::Running)
    });
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        let service = application.extension_hosts();
        let update = service
            .plugin_update("fixture.host")
            .expect("检测到清单更新");
        assert_eq!(update.from_version, "0.1.0");
        assert_eq!(update.to_version, "0.2.0");
        assert_eq!(update.kind, RuntimePluginUpdateKind::Upgrade);
        assert_eq!(service.descriptor("fixture.host").unwrap().version, "0.2.0");
        let installed = service.installed_version("fixture.host").unwrap();
        assert_eq!(installed.last_version, "0.2.0");
        assert_eq!(installed.previous_version.as_deref(), Some("0.1.0"));
        let bundle = crate::app::diagnostic_bundle(cx).expect("诊断包");
        assert_eq!(
            bundle.state["runtime_plugins"]["updates"][0]["plugin_id"],
            "fixture.host"
        );
        assert_eq!(
            bundle.state["runtime_plugins"]["updates"][0]["from_version"],
            "0.1.0"
        );
        assert_eq!(
            bundle.state["runtime_plugins"]["updates"][0]["to_version"],
            "0.2.0"
        );
    });
    let state: Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).expect("状态文件"))
            .expect("解析状态文件");
    assert_eq!(state["installed"]["fixture.host"]["last_version"], "0.2.0");
    assert_eq!(
        state["installed"]["fixture.host"]["previous_version"],
        "0.1.0"
    );

    let (_main, settings) = open_plugins_settings(cx);
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-row-fixture.host", cx);
        window.render_frame(cx);
        let meta = window
            .find("settings-plugin-meta-fixture.host")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(meta.contains("0.2.0"), "meta={meta}");
        assert_eq!(
            window.find("settings-plugin-update-fixture.host").label(),
            Some("更新: 0.1.0 → 0.2.0")
        );
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 运行中")
        );
    })
    .expect("设置页展示更新记录");

    cx.update(crate::extension_host_runtime::shutdown_all);
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn permission_broker_grants_declared_and_denies_undeclared_capabilities_on_real_host(
    cx: &mut TestAppContext,
) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("sandbox");
    let fixture = fixture_program().to_string_lossy().into_owned();
    write_manifest(
        &config,
        "fixture.json",
        "fixture.host",
        "Fixture Host",
        "0.1.0",
        &fixture,
        &[
            "command",
            "settings",
            "language",
            "debugAdapter",
            "fileSystem",
        ],
    );
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("装配产品工程");
    });
    pump_until(cx, "夹具宿主自动启动并完成握手", |cx| {
        host_status(cx, "fixture.host") == Some(HostStatus::Running)
    });
    let client: ExtensionHostClient = cx
        .update(|cx| {
            crate::extension_host_runtime::ExtensionHostRuntime::client_in(cx, "fixture.host")
        })
        .expect("运行中宿主客户端");

    let granted = gpui_kit::block_on(client.request(
        "fixture/checkPermission",
        json!({"permission": "fileSystem", "operation": "write", "resource": "notes.txt"}),
    ))
    .expect("清单声明的 fileSystem 能力应放行");
    assert_eq!(granted["granted"], true);
    assert_eq!(granted["plugin"], "fixture.host");
    assert_eq!(granted["permission"], "fileSystem");
    assert_eq!(granted["operation"], "write");
    assert_eq!(granted["resource"], "notes.txt");

    for (permission, operation) in [("network", "connect"), ("processSpawn", "spawn")] {
        let denied = gpui_kit::block_on(client.request(
            "fixture/checkPermission",
            json!({"permission": permission, "operation": operation}),
        ))
        .expect_err("未声明能力必须拒绝");
        match denied {
            HostError::Rpc { code, message, .. } => {
                assert_eq!(code, PERMISSION_DENIED, "permission={permission}");
                assert!(message.contains(permission), "{message}");
                assert!(message.contains("未声明"), "{message}");
            }
            other => panic!("应收到 RPC 权限拒绝，实际: {other:?}"),
        }
    }

    // 权限拒绝只影响对应能力请求，宿主仍健康且贡献仍在。
    cx.update(|cx| {
        assert!(fixture_has_command(cx, "fixture.hello"));
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert_eq!(
            application
                .extension_hosts()
                .host("fixture.host")
                .expect("宿主快照")
                .status,
            HostStatus::Running
        );
        assert!(
            crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(cx, "fixture.host")
        );
    });
    let plugin_id = PluginId::interned("fixture.host");
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert!(
            application
                .extensions()
                .items(&COMMAND_EP)
                .iter()
                .any(|entry| entry.plugin == plugin_id && entry.value.id == "fixture.hello")
        );
    });

    cx.update(crate::extension_host_runtime::shutdown_all);
    std::fs::remove_dir_all(&base).ok();
}
