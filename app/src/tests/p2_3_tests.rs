//! 高级设置真实持久化与运维、扩展宿主的产品集成测试。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, px, size};
use keyide_platform::Application;
use keyide_platform::crash::CrashReporter;
use keyide_platform::extension_host::HostStatus;
use keyide_platform::plugin::PluginId;
use keyide_platform::remote::{
    REMOTE_DEVELOPMENT_EP, RemoteConnection, RemoteDevelopmentContribution,
    RemoteDevelopmentProvider, RemoteError, RemoteKind, RemoteTarget, connect, disconnect,
};
use keyide_platform::updater::UpdateChannel;
use serde_json::json;

use crate::settings_schema::{CredentialBackendKind, telemetry_settings_key, updater_settings_key};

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
    let base = std::env::temp_dir().join(format!("keyide-p2-3-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let project = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&project).expect("建工程目录");
    std::fs::write(project.join("notes.txt"), "hello\n").expect("写测试文件");
    (base, project, config)
}

fn write_fixture_manifest(config: &Path) {
    let dir = config.join("plugins");
    std::fs::create_dir_all(&dir).expect("建扩展目录");
    let manifest = json!({
        "id": "fixture.host",
        "name": "Fixture Host",
        "version": "0.1.0",
        "api_version": 1,
        "description": "运维遥测夹具",
        "entry": {"program": fixture_program().to_string_lossy(), "args": []},
        "permissions": ["command", "settings", "language", "debugAdapter"]
    });
    std::fs::write(
        dir.join("fixture.json"),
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

fn host_status(cx: &mut TestAppContext) -> Option<HostStatus> {
    cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .and_then(|application| application.extension_hosts().host("fixture.host"))
            .map(|snapshot| snapshot.status)
    })
}

fn open_settings_page(cx: &mut TestAppContext, page: &str) -> (AnyWindowHandle, AnyWindowHandle) {
    let main: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(main, |_, window, cx| {
        window.render_frame(cx);
        crate::settings::open_at(window, cx, Some(page), None);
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

struct FakeRemoteProvider {
    connected: Mutex<Vec<String>>,
}

impl RemoteDevelopmentProvider for FakeRemoteProvider {
    fn provider_id(&self) -> &str {
        "test.remote"
    }

    fn display_name(&self) -> &str {
        "Test Remote"
    }

    fn targets(&self) -> Vec<RemoteTarget> {
        vec![
            RemoteTarget::new("ssh.demo", "演示 SSH", "ssh", "demo.example")
                .with_workspace_root("/srv/demo")
                .with_description("运维页测试目标"),
        ]
    }

    fn connect(&self, target_id: &str) -> Result<RemoteConnection, RemoteError> {
        if target_id != "ssh.demo" {
            return Err(RemoteError::UnknownTarget(target_id.to_string()));
        }
        let connection_id = format!("conn-{target_id}");
        self.connected
            .lock()
            .expect("连接锁")
            .push(connection_id.clone());
        Ok(RemoteConnection {
            connection_id,
            target_id: "ssh.demo".to_string(),
            kind: RemoteKind::new("ssh"),
            host: "demo.example".to_string(),
            workspace_root: "/srv/demo".to_string(),
            capabilities: vec!["filesystem".to_string()],
        })
    }

    fn disconnect(&self, connection_id: &str) -> Result<(), RemoteError> {
        let mut connected = self.connected.lock().expect("连接锁");
        if let Some(index) = connected.iter().position(|id| id == connection_id) {
            connected.remove(index);
            Ok(())
        } else {
            Err(RemoteError::UnknownConnection(connection_id.to_string()))
        }
    }
}

#[gpui_kit::test]
fn operations_services_manage_credentials_telemetry_updater_crash_and_remote_boundary(
    cx: &mut TestAppContext,
) {
    let (base, project, config) = temp_base("operations");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("装配产品工程");
    });
    cx.run_until_parked();

    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        assert_eq!(
            crate::operations::credential_backend(&application),
            CredentialBackendKind::System
        );
        assert!(!application.telemetry().is_enabled());
        crate::operations::set_credential_backend(
            &application,
            CredentialBackendKind::EncryptedFile,
        )
        .expect("切换凭据后端");
        assert_eq!(
            crate::operations::credential_backend(&application),
            CredentialBackendKind::EncryptedFile
        );
        #[cfg(windows)]
        {
            let store = application.credential_store();
            store
                .set("keyide.test", "alice", "p2-3-top-secret-token")
                .expect("写入加密凭据");
            assert_eq!(
                store.get("keyide.test", "alice").expect("读取加密凭据"),
                Some("p2-3-top-secret-token".to_string())
            );
            let raw =
                std::fs::read_to_string(config.join(crate::operations::CREDENTIAL_VAULT_FILE))
                    .expect("读凭据保险库文件");
            assert!(!raw.contains("p2-3-top-secret-token"), "秘密不得明文落盘");
        }
    });

    // 遥测开启 + 频道/静默更新切换 + 本地更新源检查（静默暂存不通知，关闭静默后通知）。
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        crate::operations::set_telemetry_enabled(&application, true).expect("开启遥测");
        crate::operations::set_update_channel(&application, UpdateChannel::Beta).expect("切换频道");
        crate::operations::set_silent_updates(&application, true).expect("开启静默更新");
        assert!(application.telemetry().is_enabled());
        let settings = application.updater().settings();
        assert_eq!(settings.channel, UpdateChannel::Beta);
        assert!(settings.silent_updates);
        let stored_telemetry = application
            .settings_service()
            .get(&telemetry_settings_key())
            .expect("遥测设置");
        assert!(stored_telemetry.enabled);
        let stored_updater = application
            .settings_service()
            .get(&updater_settings_key())
            .expect("更新器设置");
        assert_eq!(stored_updater.channel, UpdateChannel::Beta);
        assert!(stored_updater.silent_updates);
    });
    let updates_dir = config.join("updates");
    std::fs::create_dir_all(&updates_dir).expect("建更新源目录");
    let installer_999 = updates_dir.join("KeyIDE-9.9.9-Setup.exe");
    std::fs::write(&installer_999, b"test").expect("写 9.9.9 安装包");
    let installer_9910 = updates_dir.join("KeyIDE-9.9.10-Setup.exe");
    std::fs::write(&installer_9910, b"next").expect("写 9.9.10 安装包");
    let file_url =
        |path: &std::path::Path| format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
    let write_feed = |version: &str, installer: &std::path::Path, size: u64, sha256: &str| {
        std::fs::write(
            updates_dir.join("feed.json"),
            serde_json::to_string_pretty(&json!({
                "schemaVersion": 1,
                "platform": "windows-x64",
                "release": {
                    "version": version,
                    "channel": "beta",
                    "publishedAt": "2026-12-29T00:00:00Z",
                    "notes": "运维测试更新",
                    "installer": {
                        "urls": [file_url(installer)],
                        "size": size,
                        "sha256": sha256
                    }
                }
            }))
            .unwrap(),
        )
        .expect("写更新源");
    };
    write_feed(
        "9.9.9",
        &installer_999,
        4,
        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
    );
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        application
            .updater()
            .set_feed_path(updates_dir.join("feed.json"));
        let state = crate::operations::check_for_updates(&application);
        assert!(
            matches!(
                state,
                keyide_platform::updater::UpdateState::ReadyToInstall { .. }
            ),
            "{state:?}"
        );
        assert!(
            application
                .notifications()
                .active()
                .iter()
                .all(|notice| notice.title != "发现更新"),
            "静默更新不应弹“发现更新”提示"
        );
        let telemetry = application.telemetry().snapshot();
        assert_eq!(telemetry.by_name.get("updater.update_ready"), Some(&1));
        assert_eq!(
            telemetry.by_name.get("updater.update_staged_silent"),
            Some(&1)
        );
    });
    write_feed(
        "9.9.10",
        &installer_9910,
        4,
        "c6c1c9a9c8543f1e4cd980064cf1625eeb61a90703b2464fff039f21682508b3",
    );
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        application
            .updater()
            .set_feed_path(updates_dir.join("feed.json"));
        crate::operations::set_silent_updates(&application, false).expect("关闭静默更新");
        let state = crate::operations::check_for_updates(&application);
        assert!(
            matches!(
                state,
                keyide_platform::updater::UpdateState::Available { .. }
            ),
            "{state:?}"
        );
        assert!(
            application
                .notifications()
                .active()
                .iter()
                .any(|notice| notice.title == "发现更新"),
            "非静默更新应通知用户"
        );
        let telemetry = application.telemetry().snapshot();
        assert_eq!(telemetry.by_name.get("updater.update_available"), Some(&1));
        assert_eq!(
            telemetry.by_name.get("updater.update_staged_silent"),
            Some(&1)
        );
    });

    // 崩溃上报：偏远保留 + 遥测事件 + 诊断包与设置页摘要。
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        let reporter = CrashReporter::new(
            application.crash_reports_dir(),
            &application.logs(),
            &application.notifications(),
            "keyide",
        )
        .with_max_files(2)
        .with_telemetry((*application.telemetry()).clone());
        reporter
            .report("第一次运维崩溃", Some("ops.rs:1:1".to_string()))
            .expect("写崩溃 1");
        reporter
            .report("第二次运维崩溃", Some("ops.rs:2:1".to_string()))
            .expect("写崩溃 2");
        reporter
            .report("第三次运维崩溃", Some("ops.rs:3:1".to_string()))
            .expect("写崩溃 3");
        let telemetry = application.telemetry().snapshot();
        assert_eq!(telemetry.by_name.get("crash.reported"), Some(&3));
        let bundle = crate::app::diagnostic_bundle(cx).expect("诊断包");
        assert_eq!(bundle.crashes.len(), 2, "崩溃文件保留上限裁剪到 2");
        assert_eq!(bundle.crashes[0].message, "第三次运维崩溃");
    });

    // 远程开发边界：注册提供者、连接/断开委托，设置页显示提供者与目标。
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        application
            .extensions()
            .register(
                &REMOTE_DEVELOPMENT_EP,
                PluginId("test.remote"),
                0,
                RemoteDevelopmentContribution::new(Arc::new(FakeRemoteProvider {
                    connected: Mutex::new(Vec::new()),
                })),
            )
            .expect("注册远程提供者");
        let connection = connect(&application, "ssh.demo").expect("连接远程目标");
        assert_eq!(connection.connection_id, "conn-ssh.demo");
        assert_eq!(connection.workspace_root, "/srv/demo");
        disconnect(&application, "conn-ssh.demo").expect("断开远程目标");
        assert_eq!(
            connect(&application, "missing"),
            Err(RemoteError::UnknownTarget("missing".into()))
        );
    });

    // 持久化验证：新 Application 读取安全/遥测/更新器设置。
    let fresh = Application::new(&config);
    crate::settings_schema::register(&fresh).expect("新应用注册 schema");
    assert_eq!(
        fresh
            .settings_service()
            .get(&crate::settings_schema::security_settings_key())
            .unwrap()
            .credential_backend,
        CredentialBackendKind::EncryptedFile
    );
    assert!(
        fresh
            .settings_service()
            .get(&telemetry_settings_key())
            .unwrap()
            .enabled
    );
    let updater = fresh
        .settings_service()
        .get(&updater_settings_key())
        .unwrap();
    assert_eq!(updater.channel, UpdateChannel::Beta);
    assert!(!updater.silent_updates);
    drop(fresh);

    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn advanced_settings_filters_resets_and_persists_real_values(cx: &mut TestAppContext) {
    let (base, project, config) = temp_base("advanced-settings");
    cx.update(|cx| crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).unwrap());
    cx.run_until_parked();
    let (main, settings) = open_settings_page(cx, "advanced-settings");
    let open_fresh_files = |cx: &mut TestAppContext, files: &[&str], expected: &[&str]| {
        let paths: Vec<_> = files
            .iter()
            .map(|name| {
                let path = project.join(name);
                std::fs::write(&path, "recent file test").unwrap();
                path
            })
            .collect();
        let expected: Vec<_> = expected.iter().map(|name| project.join(name)).collect();
        cx.update_window(main, |_, window, cx| {
            let project = crate::workspace_runtime::active_project(cx).unwrap();
            let vfs = project.vfs();
            let editor = crate::workspace_session::editor(cx).unwrap();
            editor.update(cx, |editor, cx| {
                for path in paths {
                    editor.open_file(&path, &vfs, window, cx).unwrap();
                }
                assert_eq!(editor.recent_files(), expected);
            });
        })
        .unwrap();
    };
    const RECENT: &str = "advanced-settings.ide.max.recent.files";
    const DRAG: &str = "advanced-settings.ide.tool.window.header.dnd";
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-advanced-recent-files").is_some());
        assert!(
            window
                .try_find("settings-advanced-tool-window-drag")
                .is_some()
        );
        window.click("settings-advanced-modified-only", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-advanced-nothing-found").is_some());
        window.click("settings-advanced-modified-only", cx);
        window.render_frame(cx);
        window.click("settings-advanced-number-input", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(settings, "ctrl-a backspace x");
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let app = keyide_ui::api::host::current_application(cx).unwrap();
        assert_eq!(app.settings_service().get_raw(RECENT).unwrap(), json!(50));
        assert!(window.try_find("settings-message").is_some());
        window.click("settings-advanced-number-input", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(settings, "ctrl-a backspace 2");
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-advanced-reset-recent-files")
                .is_some()
        );
        window.click("settings-advanced-tool-window-drag", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-advanced-reset-tool-window-drag")
                .is_some()
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let app = keyide_ui::api::host::current_application(cx).unwrap();
        assert_eq!(app.settings_service().get_raw(RECENT).unwrap(), json!(2));
        assert_eq!(app.settings_service().get_raw(DRAG).unwrap(), json!(false));
    })
    .unwrap();
    open_fresh_files(
        cx,
        &["one.txt", "two.txt", "three.txt"],
        &["three.txt", "two.txt"],
    );
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-advanced-number-input", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(settings, "ctrl-a backspace 0");
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-apply", cx);
        let app = keyide_ui::api::host::current_application(cx).unwrap();
        assert_eq!(app.settings_service().get_raw(RECENT).unwrap(), json!(0));
    })
    .unwrap();
    open_fresh_files(cx, &["four.txt"], &[]);
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        let app = keyide_ui::api::host::current_application(cx).unwrap();
        window.click("settings-advanced-reset-recent-files", cx);
        window.click("settings-advanced-reset-tool-window-drag", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-advanced-reset-recent-files")
                .is_none()
        );
        assert!(
            window
                .try_find("settings-advanced-reset-tool-window-drag")
                .is_none()
        );
        assert_eq!(app.settings_service().get_raw(RECENT).unwrap(), json!(0));
        assert_eq!(app.settings_service().get_raw(DRAG).unwrap(), json!(false));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(app.settings_service().get_raw(RECENT).unwrap(), json!(50));
        assert_eq!(app.settings_service().get_raw(DRAG).unwrap(), json!(true));
    })
    .unwrap();
    std::fs::remove_dir_all(base).ok();
}

#[gpui_kit::test]
fn telemetry_switch_controls_real_extension_host_events(cx: &mut TestAppContext) {
    let _guard = IoExecutorGuard::install();
    cx.executor().allow_parking();
    let (base, project, config) = temp_base("telemetry");
    write_fixture_manifest(&config);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("装配产品工程");
    });
    pump_until(cx, "夹具宿主自动启动", |cx| {
        host_status(cx) == Some(HostStatus::Running)
    });
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        let telemetry = application.telemetry().snapshot();
        assert!(!telemetry.enabled);
        assert_eq!(telemetry.recorded, 0, "默认关闭时不得采集事件");
        assert!(
            telemetry.suppressed >= 2,
            "启动与宿主启动事件应计入抑制: {telemetry:?}"
        );
        assert!(telemetry.by_name.is_empty());
    });

    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        crate::operations::set_telemetry_enabled(&application, true).expect("开启遥测");
        assert!(application.telemetry().is_enabled());
        assert!(crate::extension_host_runtime::restart_host(
            cx,
            "fixture.host"
        ));
    });
    pump_until(cx, "宿主重启并重新握手", |cx| {
        host_status(cx) == Some(HostStatus::Running)
    });
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .clone();
        let telemetry = application.telemetry().snapshot();
        assert!(telemetry.enabled);
        assert!(
            telemetry
                .by_name
                .get("extension_host.started")
                .copied()
                .unwrap_or(0)
                >= 1,
            "重启宿主应记录 extension_host.started: {telemetry:?}"
        );
        assert!(
            telemetry
                .by_name
                .get("extension_host.stopped")
                .copied()
                .unwrap_or(0)
                >= 1,
            "停止旧宿主应记录 extension_host.stopped: {telemetry:?}"
        );
        let reporter = CrashReporter::new(
            application.crash_reports_dir(),
            &application.logs(),
            &application.notifications(),
            "keyide",
        )
        .with_telemetry((*application.telemetry()).clone());
        reporter.report("遥测联动崩溃", None).expect("崩溃上报");
        assert_eq!(
            application
                .telemetry()
                .snapshot()
                .by_name
                .get("crash.reported"),
            Some(&1)
        );
    });
    // 关闭遥测后真实宿主停止事件只计入抑制，不新增采集。
    let before = cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("Application");
        crate::operations::set_telemetry_enabled(&application, false).expect("关闭遥测");
        application.telemetry().snapshot()
    });
    cx.update(|cx| {
        assert!(crate::extension_host_runtime::stop_host(cx, "fixture.host"));
    });
    let after = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("Application")
            .telemetry()
            .snapshot()
    });
    assert_eq!(after.recorded, before.recorded, "关闭后不再新增采集");
    assert!(after.suppressed > before.suppressed, "关闭后事件计入抑制");
    assert!(!after.enabled);

    cx.update(crate::extension_host_runtime::shutdown_all);
    std::fs::remove_dir_all(&base).ok();
}
