//! PLG-2 产品集成测试（真实夹具宿主进程）：v2 清单静态贡献、延迟激活（命令/语言/工作区/启动）、
//! 握手对账、结构化权限约束、最小环境、崩溃后静态贡献保留与重试/停止/禁用/启用、设置插件页展示。

use std::any::Any;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, ReadGlobal as _, TestAppContext, px, size};
use keyide_platform::application::Application;
use keyide_platform::commands::{COMMAND_EP, CommandContext, CommandPlace};
use keyide_platform::extension_host::protocol::PERMISSION_DENIED;
use keyide_platform::extension_host::{EXTENSION_HOST_API_VERSION_V2, HostError, HostStatus};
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
    let base = std::env::temp_dir().join(format!("keyide-p2-2d-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let project = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&project).expect("建工程目录");
    std::fs::create_dir_all(config.join("plugins")).expect("建扩展目录");
    std::fs::write(project.join("notes.txt"), "hello\n").expect("写测试文件");
    (base, project, config)
}

fn write_manifest_json(config: &Path, file: &str, manifest: Value) {
    std::fs::write(
        config.join("plugins").join(file),
        serde_json::to_string_pretty(&manifest).expect("序列化清单"),
    )
    .expect("写清单");
}

fn pump_until(
    cx: &mut TestAppContext,
    description: &str,
    mut predicate: impl FnMut(&mut TestAppContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(12);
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

fn host_logs(cx: &mut TestAppContext, plugin_id: &str) -> Vec<String> {
    cx.update(|cx| {
        crate::extension_host_runtime::ExtensionHostRuntime::client_in(cx, plugin_id)
            .map(|client| client.logs())
            .unwrap_or_default()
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

struct AppCommandContext<'a> {
    application: &'a Application,
    app: &'a mut gpui_kit::App,
}

impl CommandContext for AppCommandContext<'_> {
    fn application(&self) -> &Application {
        self.application
    }

    fn project(&self) -> Option<&keyide_platform::Project> {
        None
    }

    fn place(&self) -> Option<CommandPlace> {
        Some(CommandPlace::ActionSearch)
    }

    fn native_app_mut(&mut self) -> Option<&mut dyn Any> {
        Some(self.app)
    }
}

fn execute_plugin_command(cx: &mut TestAppContext, command_id: &str) {
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone();
        let command = application
            .extensions()
            .items(&COMMAND_EP)
            .into_iter()
            .find(|entry| entry.value.id == command_id)
            .unwrap_or_else(|| panic!("未找到命令 {command_id}"))
            .value
            .clone();
        let mut context = AppCommandContext {
            application: &application,
            app: cx,
        };
        command.execute(&mut context);
    });
}

fn v2_fixture_manifest(project: &Path, fixture: &str) -> Value {
    json!({
        "id": "fixture.v2.host",
        "name": "Fixture V2 Host",
        "version": "0.2.0",
        "schema_version": 2,
        "api_version": 2,
        "description": "产品 v2 延迟激活夹具",
        "entry": {
            "program": fixture,
            "args": ["--v2", "--emit-dynamic"],
            "env": {"FIXTURE_MARKER": "present"}
        },
        "permissions": [
            "settings",
            "language",
            "debugAdapter",
            {"permission": "command", "constraints": {"ids": ["fixture.v2.hello", "fixture.v2.dynamic"]}},
            {"permission": "fileSystem", "constraints": {
                "roots": [project.to_string_lossy()],
                "read": true,
                "write": false
            }},
            {"permission": "network.http", "constraints": {"hosts": ["api.example.com", "*.internal"]}},
            {"permission": "process.exec", "constraints": {"program": "git", "args": ["status"]}}
        ],
        "contributes": {
            "commands": [{
                "id": "fixture.v2.hello",
                "text": "Fixture V2 Hello",
                "places": ["actionSearch", "mainMenu"]
            }],
            "settings": [{
                "key": "fixture.v2.greeting",
                "title": "V2 问候语",
                "description": "清单静态设置",
                "kind": {"type": "string"},
                "default": "v2-hello"
            }],
            "languages": [{
                "id": "fixture-v2-lang",
                "name": "Fixture V2 Lang",
                "file_types": ["text"],
                "file_type_ids": ["fixture.v2.file"]
            }],
            "fileTypes": [{
                "id": "fixture.v2.file",
                "name": "V2 File",
                "extensions": ["v2f"],
                "priority": 5
            }],
            "debugAdapters": [{
                "id": "fixture-v2-dap",
                "display_name": "Fixture V2 Debug",
                "command": "fixture-v2-dap"
            }]
        },
        "activation": ["onCommand:fixture.v2.hello"]
    })
}

#[gpui_kit::test]
fn v2_lazy_host_static_contributions_command_activation_crash_retry_and_settings_page(
    cx: &mut TestAppContext,
) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("lazy");
    let fixture = fixture_program().to_string_lossy().into_owned();
    write_manifest_json(
        &config,
        "fixture.v2.json",
        v2_fixture_manifest(&project, &fixture),
    );
    let leak_key = format!("KEYIDE_HOST_LEAK_TEST_{}", std::process::id());
    // SAFETY: 单线程测试进程内只读写本用例唯一键，结束时清理。
    unsafe {
        std::env::set_var(&leak_key, "secret");
    }

    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("装配产品工程");
    });
    cx.run_until_parked();

    // 未匹配 onStartup：进程不得启动，静态命令/设置/语言/文件类型/调试适配器立即可见。
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        let service = application.extension_hosts();
        let snapshot = service.host("fixture.v2.host").expect("未激活快照");
        assert_eq!(snapshot.status, HostStatus::Inactive);
        assert_eq!(snapshot.activation_rules.len(), 1);
        assert!(
            !crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(
                cx,
                "fixture.v2.host"
            )
        );
        assert!(fixture_has_command(cx, "fixture.v2.hello"));
        assert!(!fixture_has_command(cx, "fixture.v2.dynamic"));
        let command_id = crate::action::ActionId::new("fixture.v2.hello");
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(command_id.clone())
                .is_some(),
            "静态命令应在启动时进入动作表"
        );
        let presentation =
            crate::action::present(command_id, crate::action::Place::ActionSearch, cx);
        assert!(presentation.visible && presentation.enabled);
        assert_eq!(
            application
                .settings_service()
                .get_raw("fixture.v2.greeting")
                .expect("静态设置默认值"),
            json!("v2-hello")
        );
        assert!(
            !application
                .settings_service()
                .is_registered("fixture.v2.dynamicSetting")
        );
        let language =
            crate::language::descriptor_for_path(cx, Path::new("notes.txt")).expect("静态语言映射");
        assert_eq!(language.id, "fixture-v2-lang");
        assert_eq!(
            crate::language::file_types(cx)
                .classify(Path::new("demo.v2f"))
                .as_str(),
            "fixture.v2.file"
        );
        assert!(
            keyide_platform::debugger::adapters(&application)
                .iter()
                .any(|adapter| adapter.id == "fixture-v2-dap")
        );
    });

    let (_main, settings) = open_plugins_settings(cx);
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-row-fixture.v2.host", cx);
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-status-fixture.v2.host")
                .label(),
            Some("状态: 未激活")
        );
        assert_eq!(
            window
                .find("settings-plugin-activation-fixture.v2.host")
                .label(),
            Some("激活方式: 命令 fixture.v2.hello")
        );
        assert_eq!(
            window
                .find("settings-plugin-static-fixture.v2.host")
                .label(),
            Some("静态贡献: 命令 1 · 设置 1 · 语言 1 · 文件类型 1 · 调试适配器 1")
        );
        let permissions = window
            .find("settings-plugin-permissions-fixture.v2.host")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(permissions.contains("process.exec"), "{permissions}");
        assert!(permissions.contains("fs"), "{permissions}");
        assert!(permissions.contains("network.http"), "{permissions}");
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.v2.host")
                .is_none()
        );
        assert_eq!(
            window
                .find("settings-plugin-restart-fixture.v2.host")
                .label(),
            Some("启动")
        );
    })
    .expect("未激活插件页检查");

    // 首次执行静态命令：排队参数 → 触发激活 → 握手后冲刷 command/execute。
    execute_plugin_command(cx, "fixture.v2.hello");
    pump_until(
        cx,
        "命令触发 v2 宿主就绪并执行静态命令",
        |cx| {
            host_status(cx, "fixture.v2.host") == Some(HostStatus::Running)
                && host_logs(cx, "fixture.v2.host")
                    .iter()
                    .any(|line| line.contains("executed fixture.v2.hello"))
        },
    );
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        let service = application.extension_hosts();
        let snapshot = service.host("fixture.v2.host").expect("运行快照");
        assert_eq!(snapshot.status, HostStatus::Running);
        assert_eq!(
            snapshot.host_name.as_deref(),
            Some("keyide-fixture-host-v2")
        );
        assert_eq!(snapshot.host_version.as_deref(), Some("0.2.0"));
        assert_eq!(snapshot.api_version, Some(EXTENSION_HOST_API_VERSION_V2));
        assert_eq!(snapshot.static_counts.commands, 1);
        assert_eq!(snapshot.static_counts.settings, 1);
        assert_eq!(snapshot.static_counts.languages, 1);
        assert_eq!(snapshot.static_counts.file_types, 1);
        assert_eq!(snapshot.static_counts.debug_adapters, 1);
        assert_eq!(snapshot.command_count, 2);
        assert_eq!(snapshot.setting_count, 2);
        assert_eq!(snapshot.language_count, 1);
        assert_eq!(snapshot.file_type_count, 1);
        assert_eq!(snapshot.debug_adapter_count, 1);
        assert_eq!(
            snapshot.last_activation.as_deref(),
            Some("command:fixture.v2.hello")
        );
        assert!(fixture_has_command(cx, "fixture.v2.hello"));
        assert!(fixture_has_command(cx, "fixture.v2.dynamic"));
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(crate::action::ActionId::new("fixture.v2.dynamic"))
                .is_some()
        );
        assert_eq!(
            application
                .settings_service()
                .get_raw("fixture.v2.greeting")
                .unwrap(),
            json!("v2-hello")
        );
        assert_eq!(
            application
                .settings_service()
                .get_raw("fixture.v2.dynamicSetting")
                .unwrap(),
            json!("dynamic")
        );
        let pages: Vec<_> = application
            .extensions()
            .items(&keyide_platform::ui::settings::APPLICATION_CONFIGURABLE_EP)
            .into_iter()
            .chain(
                application
                    .extensions()
                    .items(&keyide_platform::ui::settings::PROJECT_CONFIGURABLE_EP),
            )
            .filter(|entry| entry.value.id == "runtime.fixture.v2.host.settings")
            .collect();
        assert_eq!(pages.len(), 1, "静态+动态设置应合并为单页");
        assert_eq!(pages[0].value.fields.len(), 2);
        let logs =
            crate::extension_host_runtime::ExtensionHostRuntime::client_in(cx, "fixture.v2.host")
                .expect("v2 宿主客户端")
                .logs();
        assert!(
            logs.iter()
                .any(|line| line.contains("v2 activation count=1")),
            "应上报启动激活计数: {logs:?}"
        );
    });

    // 真实宿主权限探针：结构化约束、最小环境/显式 cwd；拒绝不影响宿主健康。
    let client = cx
        .update(|cx| {
            crate::extension_host_runtime::ExtensionHostRuntime::client_in(cx, "fixture.v2.host")
        })
        .expect("v2 宿主客户端");
    let info =
        gpui_kit::block_on(client.request("fixture/info", Value::Null)).expect("fixture/info");
    assert_eq!(info["v2"], true);
    assert_eq!(info["api_version"], 2);
    let cwd = info["cwd"].as_str().unwrap_or_default();
    assert!(!cwd.is_empty(), "宿主应有显式工作目录: {info}");
    let leaked = gpui_kit::block_on(client.request("fixture/env", json!({"key": leak_key})))
        .expect("fixture/env 泄漏键");
    assert_eq!(
        leaked["present"], false,
        "最小环境不应透传父进程秘密: {leaked}"
    );
    let marker =
        gpui_kit::block_on(client.request("fixture/env", json!({"key": "FIXTURE_MARKER"})))
            .expect("fixture/env 清单 env");
    assert_eq!(marker["present"], true);
    assert_eq!(marker["value"], "present");

    let inside = project.join("notes.txt").to_string_lossy().into_owned();
    let outside = base.join("outside.txt").to_string_lossy().into_owned();
    let allowed_fs = gpui_kit::block_on(client.request(
        "fixture/checkPermission",
        json!({"permission": "fileSystem", "operation": "read", "resource": inside}),
    ))
    .expect("根目录内读取应放行");
    assert_eq!(allowed_fs["granted"], true);
    assert_eq!(allowed_fs["constrained"], true);
    for params in [
        json!({"permission": "fileSystem", "operation": "write", "resource": inside}),
        json!({"permission": "fileSystem", "operation": "read", "resource": outside}),
        json!({"permission": "network", "operation": "connect", "resource": "https://evil.example.net/x"}),
        json!({"permission": "processSpawn", "program": "rm", "args": ["-rf", "/"]}),
    ] {
        let denied = gpui_kit::block_on(client.request("fixture/checkPermission", params.clone()))
            .expect_err("超出权限约束应拒绝");
        match denied {
            HostError::Rpc { code, .. } => assert_eq!(code, PERMISSION_DENIED, "params={params}"),
            other => panic!("应收到 RPC 权限拒绝，实际: {other:?}"),
        }
    }
    let allowed_network = gpui_kit::block_on(client.request(
        "fixture/checkPermission",
        json!({"permission": "network", "operation": "connect", "host": "svc.internal"}),
    ))
    .expect("允许的 wildcard 主机应放行");
    assert_eq!(allowed_network["granted"], true);
    let allowed_process = gpui_kit::block_on(client.request(
        "fixture/checkPermission",
        json!({"permission": "processSpawn", "program": "git", "args": ["status"]}),
    ))
    .expect("允许的 program/args 应放行");
    assert_eq!(allowed_process["granted"], true);
    cx.update(|cx| {
        assert_eq!(
            host_status_unchecked(cx, "fixture.v2.host"),
            Some(HostStatus::Running)
        );
        assert!(fixture_has_command(cx, "fixture.v2.hello"));
        assert!(fixture_has_command(cx, "fixture.v2.dynamic"));
    });

    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-status-fixture.v2.host")
                .label(),
            Some("状态: 运行中")
        );
        assert!(
            window
                .find("settings-plugin-contributions-fixture.v2.host")
                .label()
                .is_some()
        );
        let contributions = window
            .find("settings-plugin-contributions-fixture.v2.host")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            contributions.contains("宿主 keyide-fixture-host-v2 0.2.0")
                && contributions.contains("命令 2")
                && contributions.contains("设置 2")
                && contributions.contains("文件类型 1"),
            "contributions={contributions}"
        );
    })
    .expect("运行态插件页检查");

    // 自定义静态设置值，再模拟宿主崩溃：动态贡献撤回，静态贡献与磁盘值保留。
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone()
    });
    application
        .settings_service()
        .set_raw(
            "fixture.v2.greeting",
            keyide_platform::settings::SettingScope::Application,
            json!("custom-v2"),
        )
        .expect("写静态设置");
    let crash = gpui_kit::block_on(client.request("fixture/crash", Value::Null));
    assert!(
        matches!(crash, Err(HostError::Closed(_))),
        "崩溃应让请求返回 Closed: {crash:?}"
    );
    pump_until(cx, "v2 宿主崩溃进入 Failed", |cx| {
        host_status(cx, "fixture.v2.host") == Some(HostStatus::Failed)
    });
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        let service = application.extension_hosts();
        let snapshot = service.host("fixture.v2.host").expect("失败快照");
        assert!(
            snapshot
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("宿主进程已关闭")),
            "last_error={:?}",
            snapshot.last_error
        );
        assert!(fixture_has_command(cx, "fixture.v2.hello"));
        assert!(!fixture_has_command(cx, "fixture.v2.dynamic"));
        let plugin_id = PluginId::interned("fixture.v2.host");
        let entries = application.extensions().items(&COMMAND_EP);
        assert!(
            entries
                .iter()
                .any(|entry| entry.plugin == plugin_id && entry.value.id == "fixture.v2.hello")
        );
        assert!(
            entries
                .iter()
                .all(|entry| entry.value.id != "fixture.v2.dynamic")
        );
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(crate::action::ActionId::new("fixture.v2.hello"))
                .is_some(),
            "崩溃后静态命令仍应在动作表"
        );
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(crate::action::ActionId::new("fixture.v2.dynamic"))
                .is_none()
        );
        assert!(
            application
                .settings_service()
                .is_registered("fixture.v2.greeting")
        );
        assert_eq!(
            application
                .settings_service()
                .get_raw("fixture.v2.greeting")
                .unwrap(),
            json!("custom-v2")
        );
        assert!(
            !application
                .settings_service()
                .is_registered("fixture.v2.dynamicSetting")
        );
        let pages: Vec<_> = application
            .extensions()
            .items(&keyide_platform::ui::settings::APPLICATION_CONFIGURABLE_EP)
            .into_iter()
            .chain(
                application
                    .extensions()
                    .items(&keyide_platform::ui::settings::PROJECT_CONFIGURABLE_EP),
            )
            .filter(|entry| entry.value.id == "runtime.fixture.v2.host.settings")
            .collect();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].value.fields.len(), 1);
        let language =
            crate::language::descriptor_for_path(cx, Path::new("notes.txt")).expect("静态语言保留");
        assert_eq!(language.id, "fixture-v2-lang");
        assert!(
            keyide_platform::debugger::adapters(&application)
                .iter()
                .any(|adapter| adapter.id == "fixture-v2-dap")
        );
        assert!(
            !crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(
                cx,
                "fixture.v2.host"
            )
        );
    });

    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-status-fixture.v2.host")
                .label(),
            Some("状态: 失败")
        );
        let error = window
            .find("settings-plugin-error-fixture.v2.host")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(error.contains("宿主进程已关闭"), "error={error}");
        assert_eq!(
            window
                .find("settings-plugin-restart-fixture.v2.host")
                .label(),
            Some("重试")
        );
    })
    .expect("失败态插件页检查");
    cx.update(|cx| {
        assert!(crate::extension_host_runtime::restart_host(
            cx,
            "fixture.v2.host"
        ));
    });
    pump_until(cx, "重试后 v2 宿主恢复 Running", |cx| {
        host_status(cx, "fixture.v2.host") == Some(HostStatus::Running)
    });
    cx.update(|cx| {
        assert!(fixture_has_command(cx, "fixture.v2.hello"));
        assert!(fixture_has_command(cx, "fixture.v2.dynamic"));
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert_eq!(
            application
                .settings_service()
                .get_raw("fixture.v2.greeting")
                .unwrap(),
            json!("custom-v2")
        );
        assert!(
            application
                .settings_service()
                .is_registered("fixture.v2.dynamicSetting")
        );
    });

    // 停止宿主：动态贡献撤回，静态贡献保留。
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.v2.host")
                .is_some()
        );
        assert_eq!(
            window
                .find("settings-plugin-restart-fixture.v2.host")
                .label(),
            Some("重启")
        );
    })
    .expect("运行态生命周期按钮");
    cx.update(|cx| {
        assert!(crate::extension_host_runtime::stop_host(
            cx,
            "fixture.v2.host"
        ));
    });
    cx.run_until_parked();
    assert_eq!(
        host_status(cx, "fixture.v2.host"),
        Some(HostStatus::Stopped)
    );
    cx.update(|cx| {
        assert!(fixture_has_command(cx, "fixture.v2.hello"));
        assert!(!fixture_has_command(cx, "fixture.v2.dynamic"));
    });

    // 禁用：撤回静态贡献；启用：恢复静态贡献但保持未激活（无 onStartup）。
    cx.update(|cx| {
        assert!(crate::extension_host_runtime::set_enabled(
            cx,
            "fixture.v2.host",
            false
        ));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert!(!application.is_plugin_enabled("fixture.v2.host").unwrap());
        assert!(!fixture_has_command(cx, "fixture.v2.hello"));
        assert!(
            !application
                .settings_service()
                .is_registered("fixture.v2.greeting")
        );
    });
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-status-fixture.v2.host")
                .label(),
            Some("状态: 已禁用")
        );
        assert_eq!(
            window
                .find("settings-plugin-toggle-fixture.v2.host")
                .label(),
            Some("启用")
        );
    })
    .expect("禁用态插件页检查");
    cx.update(|cx| {
        assert!(crate::extension_host_runtime::set_enabled(
            cx,
            "fixture.v2.host",
            true
        ));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert!(application.is_plugin_enabled("fixture.v2.host").unwrap());
        assert_eq!(
            host_status_unchecked(cx, "fixture.v2.host"),
            Some(HostStatus::Inactive)
        );
        assert!(
            !crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(
                cx,
                "fixture.v2.host"
            )
        );
        assert!(fixture_has_command(cx, "fixture.v2.hello"));
        assert!(!fixture_has_command(cx, "fixture.v2.dynamic"));
        assert!(
            application
                .settings_service()
                .is_registered("fixture.v2.greeting")
        );
    });
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-status-fixture.v2.host")
                .label(),
            Some("状态: 未激活")
        );
    })
    .expect("重新启用后插件页状态");

    cx.update(crate::extension_host_runtime::shutdown_all);
    unsafe {
        std::env::remove_var(&leak_key);
    }
    std::fs::remove_dir_all(&base).ok();
}

fn host_status_unchecked(cx: &gpui_kit::App, plugin_id: &str) -> Option<HostStatus> {
    keyide_ui::api::host::current_application(cx)
        .and_then(|application| application.extension_hosts().host(plugin_id))
        .map(|snapshot| snapshot.status)
}

#[gpui_kit::test]
fn v2_startup_workspace_and_language_triggers_activate_real_hosts_with_backoff_retry(
    cx: &mut TestAppContext,
) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("triggers");
    std::fs::create_dir_all(project.join("docs")).expect("建 docs");
    std::fs::write(project.join("docs/flag.v2marker"), "marker\n").expect("写 marker");
    std::fs::write(project.join("second.txt"), "second\n").expect("写 second.txt");
    let fixture = fixture_program().to_string_lossy().into_owned();

    let base_manifest = |id: &str, activation: &[&str]| {
        json!({
            "id": id,
            "name": id,
            "version": "0.2.0",
            "schema_version": 2,
            "api_version": 2,
            "entry": {"program": fixture, "args": ["--v2"]},
            "permissions": [],
            "activation": activation
        })
    };
    write_manifest_json(
        &config,
        "workspace.json",
        base_manifest(
            "fixture.v2.workspace",
            &["onWorkspaceContains:**/*.v2marker"],
        ),
    );
    write_manifest_json(
        &config,
        "language.json",
        base_manifest("fixture.v2.language", &["onLanguage:text"]),
    );
    write_manifest_json(
        &config,
        "startup.json",
        base_manifest("fixture.v2.startup", &["onStartup"]),
    );

    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: Some(project.clone()),
                env_folder: None,
            },
            config,
            &[],
        );
    });
    pump_until(cx, "应用级 Startup 宿主运行", |cx| {
        host_status(cx, "fixture.v2.startup") == Some(HostStatus::Running)
    });
    let opened = cx.update(|cx| {
        let opened = crate::workspace_runtime::active_project(cx).expect("当前工程");
        crate::extension_host_runtime::activate_for_language(cx, Some(&opened), "text");
        opened
    });
    cx.run_until_parked();
    assert_eq!(
        host_status(cx, "fixture.v2.workspace"),
        Some(HostStatus::Inactive)
    );
    assert_eq!(
        host_status(cx, "fixture.v2.language"),
        Some(HostStatus::Inactive)
    );
    cx.update(|_| opened.set_trusted(true).unwrap());
    pump_until(
        cx,
        "授权后工作区 glob 触发的 v2 宿主运行",
        |cx| {
            host_status(cx, "fixture.v2.startup") == Some(HostStatus::Running)
                && host_status(cx, "fixture.v2.workspace") == Some(HostStatus::Running)
        },
    );
    cx.update(|cx| {
        assert_eq!(
            host_status_unchecked(cx, "fixture.v2.startup").as_ref(),
            Some(&HostStatus::Running)
        );
        assert_eq!(
            host_status_unchecked(cx, "fixture.v2.workspace").as_ref(),
            Some(&HostStatus::Running)
        );
        assert_eq!(
            host_status_unchecked(cx, "fixture.v2.language").as_ref(),
            Some(&HostStatus::Inactive)
        );
        assert!(
            !crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(
                cx,
                "fixture.v2.language"
            )
        );
    });

    // 真实消费者：EditorSession 打开文本文件解析到 text 语言，触发 onLanguage:text 激活。
    let main_window: AnyWindowHandle = cx
        .open_window(size(px(1000.), px(700.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    let notes = project.join("notes.txt");
    cx.update_window(main_window, |_, window, cx| {
        let session = cx.new(crate::editor_session::EditorSession::new);
        let project = crate::workspace_runtime::active_project(cx)
            .expect("当前工程")
            .clone();
        let vfs = project.vfs().clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&notes, &vfs, window, cx)
                .expect("打开 notes.txt");
        });
    })
    .expect("编辑器打开文本文件");
    pump_until(cx, "打开语言文件触发 v2 宿主运行", |cx| {
        host_status(cx, "fixture.v2.language") == Some(HostStatus::Running)
    });
    cx.update(|cx| {
        assert!(
            crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(
                cx,
                "fixture.v2.language"
            )
        );
        assert!(!fixture_has_command(cx, "fixture.v2.hello"));
    });

    // 崩溃后自动语言触发遵守退避：再次语言触发不应立即重启。
    let client = cx
        .update(|cx| {
            crate::extension_host_runtime::ExtensionHostRuntime::client_in(
                cx,
                "fixture.v2.language",
            )
        })
        .expect("语言宿主客户端");
    let crash = gpui_kit::block_on(client.request("fixture/crash", Value::Null));
    assert!(matches!(crash, Err(HostError::Closed(_))));
    pump_until(cx, "语言宿主崩溃进入 Failed", |cx| {
        host_status(cx, "fixture.v2.language") == Some(HostStatus::Failed)
    });
    cx.update(|cx| {
        crate::extension_host_runtime::activate_for_language(cx, Some(&opened), "text");
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            host_status_unchecked(cx, "fixture.v2.language"),
            Some(HostStatus::Failed),
            "语言自动触发应受失败退避限制"
        );
        assert!(
            !crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(
                cx,
                "fixture.v2.language"
            )
        );
        assert!(crate::extension_host_runtime::restart_host(
            cx,
            "fixture.v2.language"
        ));
    });
    pump_until(cx, "手动重试绕过退避恢复 Running", |cx| {
        host_status(cx, "fixture.v2.language") == Some(HostStatus::Running)
    });
    cx.update(|_| opened.set_trusted(false).unwrap());
    cx.run_until_parked();
    assert_eq!(
        host_status(cx, "fixture.v2.workspace"),
        Some(HostStatus::Stopped)
    );
    assert_eq!(
        host_status(cx, "fixture.v2.language"),
        Some(HostStatus::Stopped)
    );
    assert_eq!(
        host_status(cx, "fixture.v2.startup"),
        Some(HostStatus::Running)
    );

    cx.update(crate::extension_host_runtime::shutdown_all);
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn v2_settings_view_reflects_extension_host_activation_crash_restart_disable_and_reenable(
    cx: &mut TestAppContext,
) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project_dir, config) = temp_base("settings-live");
    let fixture = fixture_program().to_string_lossy().into_owned();
    write_manifest_json(
        &config,
        "fixture.v2.json",
        v2_fixture_manifest(&project_dir, &fixture),
    );

    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project_dir, config.clone(), &[])
            .expect("装配产品工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone()
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("Project")
            .clone()
    });
    let page_id = "runtime.fixture.v2.host.settings";
    let (view, cx) = cx.add_window_view(keyide_ui::api::settings::ui::SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let tree = view.read(cx).tree().to_vec();
        let node = keyide_ui::api::settings::ui::tree::find(&tree, page_id)
            .expect("v2 静态设置页应在目录中");
        assert_eq!(node.title, "Fixture V2 Host 设置");
        let path: Vec<&str> = keyide_ui::api::settings::ui::tree::path_ids(&tree, page_id)
            .expect("页面路径")
            .iter()
            .filter_map(|id| keyide_ui::api::settings::ui::tree::find(&tree, id))
            .map(|node| node.title.as_str())
            .collect();
        assert_eq!(path, vec!["其他设置", "Fixture V2 Host 设置"]);
        view.update(cx, |view, cx| view.select_page(page_id, true, cx));
        window.render_frame(cx);
        let greeting = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.greeting")
            .expect("静态问候语输入框");
        assert_eq!(greeting.read(cx).value().as_ref(), "v2-hello");
        assert!(
            view.read(cx)
                .schema_form_input(page_id, "fixture.v2.dynamicSetting")
                .is_none(),
            "未激活时不应出现动态字段"
        );
        greeting.update(cx, |input, cx| input.set_value("live-v2", window, cx));
        window.render_frame(cx);
    });

    // 触发真实 v2 宿主握手（静态 + 动态设置合并）：设置树/表单实时重组装且保留草稿。
    execute_plugin_command(cx, "fixture.v2.hello");
    pump_until(cx, "v2 宿主激活运行", |cx| {
        host_status(cx, "fixture.v2.host") == Some(HostStatus::Running)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(keyide_ui::api::settings::ui::tree::find(view.read(cx).tree(), page_id).is_some());
        let greeting = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.greeting")
            .expect("问候语输入框");
        assert_eq!(
            greeting.read(cx).value().as_ref(),
            "live-v2",
            "目录刷新重组装 SchemaForm 时应保留未保存草稿"
        );
        let dynamic = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.dynamicSetting")
            .expect("握手动态设置字段应实时出现");
        assert_eq!(dynamic.read(cx).value().as_ref(), "dynamic");
        dynamic.update(cx, |input, cx| input.set_value("dyn-value", window, cx));
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
        assert!(!view.read(cx).is_dirty(cx));
    });
    assert_eq!(
        project
            .settings_service()
            .get_raw("fixture.v2.greeting")
            .unwrap(),
        json!("live-v2")
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw("fixture.v2.dynamicSetting")
            .unwrap(),
        json!("dyn-value")
    );

    // 宿主崩溃：动态设置撤回并实时从设置页移除，静态字段与已保存值保留。
    let client = cx
        .update(|_, cx| {
            crate::extension_host_runtime::ExtensionHostRuntime::client_in(cx, "fixture.v2.host")
        })
        .expect("v2 宿主客户端");
    let crash = gpui_kit::block_on(client.request("fixture/crash", Value::Null));
    assert!(matches!(crash, Err(HostError::Closed(_))));
    pump_until(cx, "v2 宿主崩溃进入 Failed", |cx| {
        host_status(cx, "fixture.v2.host") == Some(HostStatus::Failed)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(keyide_ui::api::settings::ui::tree::find(view.read(cx).tree(), page_id).is_some());
        assert!(
            view.read(cx)
                .schema_form_input(page_id, "fixture.v2.dynamicSetting")
                .is_none(),
            "崩溃后动态字段应从 SchemaForm 撤回"
        );
        let greeting = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.greeting")
            .expect("静态问候语输入框");
        assert_eq!(greeting.read(cx).value().as_ref(), "live-v2");
    });
    assert!(
        application
            .settings_service()
            .is_registered("fixture.v2.greeting")
    );
    assert!(
        !application
            .settings_service()
            .is_registered("fixture.v2.dynamicSetting")
    );

    // 重启宿主：动态字段重新装配并读回磁盘保留值。
    cx.update(|_, cx| {
        assert!(crate::extension_host_runtime::restart_host(
            cx,
            "fixture.v2.host"
        ));
    });
    pump_until(cx, "重启后 v2 宿主恢复 Running", |cx| {
        host_status(cx, "fixture.v2.host") == Some(HostStatus::Running)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let greeting = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.greeting")
            .expect("静态问候语输入框");
        assert_eq!(greeting.read(cx).value().as_ref(), "live-v2");
        let dynamic = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.dynamicSetting")
            .expect("重启后动态字段重新出现");
        assert_eq!(dynamic.read(cx).value().as_ref(), "dyn-value");
    });

    // 停止宿主：动态字段撤回，静态字段仍保留。
    cx.update(|_, cx| {
        assert!(crate::extension_host_runtime::stop_host(
            cx,
            "fixture.v2.host"
        ));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .schema_form_input(page_id, "fixture.v2.dynamicSetting")
                .is_none()
        );
        let greeting = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.greeting")
            .expect("停止后静态问候语仍可编辑");
        assert_eq!(greeting.read(cx).value().as_ref(), "live-v2");
    });

    // 禁用插件：静态贡献撤回、页面实时消失并回退父分组；磁盘值保留。
    cx.update(|_, cx| {
        assert!(crate::extension_host_runtime::set_enabled(
            cx,
            "fixture.v2.host",
            false
        ));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(keyide_ui::api::settings::ui::tree::find(view.read(cx).tree(), page_id).is_none());
        assert_eq!(
            view.read(cx).selected_page(),
            keyide_platform::ui::settings::OTHER_SETTINGS_GROUP_ID
        );
        assert!(
            view.read(cx)
                .schema_form_input(page_id, "fixture.v2.greeting")
                .is_none()
        );
    });
    assert!(
        !application
            .settings_service()
            .is_registered("fixture.v2.greeting")
    );

    // 重新启用：静态贡献恢复（未激活），页面回来且值保留；再重启宿主动态字段重新装配。
    cx.update(|_, cx| {
        assert!(crate::extension_host_runtime::set_enabled(
            cx,
            "fixture.v2.host",
            true
        ));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(keyide_ui::api::settings::ui::tree::find(view.read(cx).tree(), page_id).is_some());
        view.update(cx, |view, cx| view.select_page(page_id, true, cx));
        window.render_frame(cx);
        let greeting = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.greeting")
            .expect("重新启用后静态问候语输入框");
        assert_eq!(greeting.read(cx).value().as_ref(), "live-v2");
        assert!(
            view.read(cx)
                .schema_form_input(page_id, "fixture.v2.dynamicSetting")
                .is_none()
        );
    });
    cx.update(|_, cx| {
        assert!(crate::extension_host_runtime::restart_host(
            cx,
            "fixture.v2.host"
        ));
    });
    pump_until(cx, "重新启用后重启宿主 Running", |cx| {
        host_status(cx, "fixture.v2.host") == Some(HostStatus::Running)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let dynamic = view
            .read(cx)
            .schema_form_input(page_id, "fixture.v2.dynamicSetting")
            .expect("重新启用并重启后动态字段恢复");
        assert_eq!(dynamic.read(cx).value().as_ref(), "dyn-value");
    });

    cx.update(|_, cx| crate::extension_host_runtime::shutdown_all(cx));
    std::fs::remove_dir_all(&base).ok();
}
