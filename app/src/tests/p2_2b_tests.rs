//! INF-P2.2b 产品集成测试：Extension Host 自动启动/贡献装配、崩溃隔离与贡献撤回、
//! 动态命令刷新、设置「插件」页状态展示与停止/重启生命周期（真实夹具宿主进程）。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, ReadGlobal as _, TestAppContext, px, size};
use keyide_platform::commands::COMMAND_EP;
use keyide_platform::extension_host::{ExtensionHostClient, HostError, HostStatus};
use keyide_platform::plugin::PluginId;
use serde_json::{Value, json};

struct IoExecutorGuard;

impl IoExecutorGuard {
    fn install() -> Self {
        let platform = gpui_kit::platform::current_platform(true);
        let executor = platform.background_executor();
        // 与平台真实进程集成测试同理：WindowsPlatform 持有创建线程的前台任务，
        // 测试进程内保留平台避免 dedicated 线程最后 drop 触发线程亲和断言。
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
    let base = std::env::temp_dir().join(format!("keyide-p2-2b-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let project = base.join("project");
    let config = base.join("config");
    let extensions = config.join("extensions");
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
    program: &str,
    permissions: &[&str],
) {
    let manifest = json!({
        "id": id,
        "name": name,
        "version": "0.1.0",
        "api_version": 1,
        "description": "产品 Extension Host 夹具",
        "entry": {"program": program, "args": []},
        "permissions": permissions
    });
    let dir = config.join("extensions");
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
fn enabled_runtime_hosts_auto_start_apply_contributions_and_show_in_settings(
    cx: &mut TestAppContext,
) {
    let _guard = IoExecutorGuard::install();
    // 真实子进程 IO 由 OS dedicated 线程驱动；允许测试调度器接收跨线程唤醒。
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("autostart");
    let fixture = fixture_program().to_string_lossy().into_owned();
    write_manifest(
        &config,
        "fixture.json",
        "fixture.host",
        "Fixture Host",
        &fixture,
        &["command", "settings", "language", "debugAdapter"],
    );
    write_manifest(
        &config,
        "missing.json",
        "missing.host",
        "Missing Host",
        "keyide-missing-p2-2b-host",
        &["command"],
    );
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("装配产品工程");
    });
    pump_until(cx, "夹具宿主自动启动并完成握手", |cx| {
        host_status(cx, "fixture.host") == Some(HostStatus::Running)
    });

    // 缺失程序宿主启动失败被隔离，夹具宿主贡献已装配并到达动态命令/设置/语言/调试消费者。
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        let service = application.extension_hosts();
        let missing = service.host("missing.host").expect("缺失宿主失败快照");
        assert_eq!(missing.status, HostStatus::Failed);
        assert!(
            missing
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("keyide-missing-p2-2b-host")),
            "缺失宿主应报告程序名: {:?}",
            missing.last_error
        );
        assert!(fixture_has_command(cx, "fixture.hello"));
        let command_id = crate::action::ActionId::new("fixture.hello");
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(command_id.clone())
                .is_some()
        );
        let presentation =
            crate::action::present(command_id.clone(), crate::action::Place::ActionSearch, cx);
        assert!(presentation.visible && presentation.enabled);
        assert!(
            crate::action::search::candidates(cx)
                .iter()
                .any(|candidate| candidate.id == command_id),
            "动态命令应进入命令面板候选"
        );
        assert_eq!(
            application
                .settings_service()
                .get_raw("fixture.greeting")
                .expect("外部设置默认值"),
            json!("hello")
        );
        let language =
            crate::language::descriptor_for_path(cx, Path::new("notes.txt")).expect("外部语言映射");
        assert_eq!(language.id, "fixture-lang");
        assert!(
            keyide_platform::debugger::adapters(&application)
                .iter()
                .any(|adapter| adapter.id == "fixture-debug")
        );
        let hits = crate::settings::search(Some(&application), "Fixture Host", 10);
        assert!(
            hits.iter()
                .any(|hit| hit.page_id == "runtime.fixture.host.settings"),
            "外部设置页应进入产品设置搜索: {hits:?}"
        );
        let bundle = crate::app::diagnostic_bundle(cx).expect("诊断包");
        let hosts = bundle.state["runtime_plugins"]["hosts"]
            .as_array()
            .expect("宿主诊断数组");
        assert!(
            hosts
                .iter()
                .any(|host| { host["plugin_id"] == "fixture.host" && host["status"] == "Running" })
        );
        assert!(
            hosts
                .iter()
                .any(|host| { host["plugin_id"] == "missing.host" && host["status"] == "Failed" })
        );
    });

    // 设置「插件」页展示真实运行时插件状态与生命周期入口。
    let (_main, settings) = open_plugins_settings(cx);
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("插件"));
        window.click("settings-plugins-show-bundled", cx);
        window.render_frame(cx);
        window.click("settings-plugin-row-platform", cx);
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-builtin-status-platform")
                .label(),
            Some("状态: 已启用")
        );
        window.click("settings-plugin-row-core", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-builtin-status-core").label(),
            Some("状态: 已启用")
        );
        window.click("settings-plugin-row-missing.host", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-missing.host").label(),
            Some("状态: 失败")
        );
        assert!(
            window
                .try_find("settings-plugin-stop-missing.host")
                .is_none()
        );
        window.click("settings-plugin-row-fixture.host", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 运行中")
        );
        assert!(
            window
                .try_find("settings-plugin-restart-fixture.host")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.host")
                .is_some()
        );
        assert_eq!(
            window
                .find("settings-plugin-contributions-fixture.host")
                .label(),
            Some("贡献: 宿主 keyide-fixture-host 0.1.0 · 命令 1 · 设置 2 · 语言 1 · 调试适配器 1")
        );
    })
    .expect("检查插件设置页");

    cx.update(crate::extension_host_runtime::shutdown_all);
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert_eq!(
            application
                .extension_hosts()
                .host("fixture.host")
                .unwrap()
                .status,
            HostStatus::Stopped
        );
        assert!(!fixture_has_command(cx, "fixture.hello"));
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn crashing_host_withdraws_contributions_and_settings_restarts_and_stops_it(
    cx: &mut TestAppContext,
) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("lifecycle");
    let fixture = fixture_program().to_string_lossy().into_owned();
    write_manifest(
        &config,
        "fixture.json",
        "fixture.host",
        "Fixture Host",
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
    let (_main, settings) = open_plugins_settings(cx);
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-row-fixture.host", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 运行中")
        );
    })
    .expect("运行态插件页");

    let client: ExtensionHostClient = cx
        .update(|cx| {
            crate::extension_host_runtime::ExtensionHostRuntime::client_in(cx, "fixture.host")
        })
        .expect("运行中宿主客户端");
    let crash = gpui_kit::block_on(client.request("fixture/crash", Value::Null));
    assert!(
        matches!(crash, Err(HostError::Closed(_))),
        "崩溃应让请求返回 Closed: {crash:?}"
    );
    pump_until(cx, "宿主崩溃进入 Failed", |cx| {
        host_status(cx, "fixture.host") == Some(HostStatus::Failed)
    });

    // 崩溃隔离：贡献全部撤回、动态命令消失、语言覆盖还原；主进程与其它设置仍可用。
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        let service = application.extension_hosts();
        let snapshot = service.host("fixture.host").expect("失败快照");
        assert_eq!(snapshot.status, HostStatus::Failed);
        assert!(
            snapshot
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("宿主进程已关闭")),
            "last_error={:?}",
            snapshot.last_error
        );
        assert!(!fixture_has_command(cx, "fixture.hello"));
        let command_id = crate::action::ActionId::new("fixture.hello");
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(command_id.clone())
                .is_none()
        );
        assert!(
            !crate::action::present(command_id.clone(), crate::action::Place::ActionSearch, cx)
                .visible
        );
        assert!(
            crate::action::search::candidates(cx)
                .iter()
                .all(|candidate| candidate.id != command_id)
        );
        let settings_service = application.settings_service();
        assert!(!settings_service.is_registered("fixture.greeting"));
        assert!(settings_service.is_registered("workspace.last-folder"));
        let unified_pages_empty = application
            .extensions()
            .items(&keyide_platform::ui::settings::APPLICATION_CONFIGURABLE_EP)
            .iter()
            .all(|entry| entry.value.id != "runtime.fixture.host.settings")
            && application
                .extensions()
                .items(&keyide_platform::ui::settings::PROJECT_CONFIGURABLE_EP)
                .iter()
                .all(|entry| entry.value.id != "runtime.fixture.host.settings");
        assert!(unified_pages_empty);
        let hits = crate::settings::search(Some(&application), "Fixture Host", 10);
        assert!(
            hits.iter()
                .all(|hit| hit.page_id != "runtime.fixture.host.settings"),
            "撤回后设置搜索不应再命中外部设置页: {hits:?}"
        );
        let language = crate::language::descriptor_for_path(cx, Path::new("notes.txt"))
            .expect("回退到内置语言");
        assert_eq!(language.id, "text");
        assert!(
            keyide_platform::debugger::adapters(&application)
                .iter()
                .all(|adapter| adapter.id != "fixture-debug")
        );
        let plugin_id = PluginId::interned("fixture.host");
        assert!(
            application
                .extensions()
                .items(&COMMAND_EP)
                .iter()
                .all(|entry| entry.plugin != plugin_id)
        );
    });

    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 失败")
        );
        let error = window
            .find("settings-plugin-error-fixture.host")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            error.contains("最近错误") && error.contains("宿主进程已关闭"),
            "error={error}"
        );
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.host")
                .is_none()
        );
        window.click("settings-plugin-restart-fixture.host", cx);
    })
    .expect("失败态插件页并点击重启");
    pump_until(cx, "重启后宿主恢复 Running", |cx| {
        host_status(cx, "fixture.host") == Some(HostStatus::Running)
    });
    cx.update(|cx| {
        assert!(fixture_has_command(cx, "fixture.hello"));
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(crate::action::ActionId::new("fixture.hello"))
                .is_some()
        );
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert_eq!(
            application
                .settings_service()
                .get_raw("fixture.greeting")
                .unwrap(),
            json!("hello")
        );
        let language =
            crate::language::descriptor_for_path(cx, Path::new("notes.txt")).expect("语言重新覆盖");
        assert_eq!(language.id, "fixture-lang");
    });
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 运行中")
        );
        assert!(
            window
                .try_find("settings-plugin-error-fixture.host")
                .is_none()
        );
        window.click("settings-plugin-stop-fixture.host", cx);
    })
    .expect("点击停止宿主");
    cx.run_until_parked();
    assert_eq!(host_status(cx, "fixture.host"), Some(HostStatus::Stopped));
    cx.update(|cx| {
        assert!(!fixture_has_command(cx, "fixture.hello"));
        assert!(
            crate::action::ActionRegistry::global(cx)
                .entry(crate::action::ActionId::new("fixture.hello"))
                .is_none()
        );
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        assert!(
            !application
                .settings_service()
                .is_registered("fixture.greeting")
        );
    });
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-plugin-status-fixture.host").label(),
            Some("状态: 已停止")
        );
        assert!(
            window
                .try_find("settings-plugin-stop-fixture.host")
                .is_none()
        );
        window.click("settings-plugin-restart-fixture.host", cx);
    })
    .expect("停止态点击重启");
    pump_until(cx, "停止后重启恢复 Running", |cx| {
        host_status(cx, "fixture.host") == Some(HostStatus::Running)
    });
    assert!(cx.update(|cx| fixture_has_command(cx, "fixture.hello")));

    // 退出路径：统一停止全部宿主并撤回贡献。
    cx.update(crate::extension_host_runtime::shutdown_all);
    assert_eq!(host_status(cx, "fixture.host"), Some(HostStatus::Stopped));
    assert!(!cx.update(|cx| fixture_has_command(cx, "fixture.hello")));
    std::fs::remove_dir_all(&base).ok();
}
