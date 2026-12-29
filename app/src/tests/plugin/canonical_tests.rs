use std::path::Path;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, Window, div, px, size,
};
use keyide_ui::api::settings::pages::{SettingsPagesHost, SettingsPagesHostController};
use keyide_ui::api::settings::ui::{SettingsPagesController as _, SettingsView};

struct Harness {
    view: Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn temp_root(tag: &str) -> std::path::PathBuf {
    let root =
        std::env::temp_dir().join(format!("keyide-canonical-ui-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn init_app(cx: &mut TestAppContext, root: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let project = root.join("project");
    let config = root.join("config");
    std::fs::create_dir_all(&project).unwrap();
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &project, config.clone(), &[]).expect("bootstrap app");
    });
    cx.run_until_parked();
    (project, config)
}

fn open_plugins_window(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<SettingsPagesHost>) {
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1280.), px(900.)), |window, cx| {
            let view = cx.new(|cx| SettingsView::new(window, cx));
            slot = Some(view.clone());
            Harness { view }
        })
        .into();
    let view = slot.expect("settings view");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| {
            view.select_page("plugins", true, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    let pages = {
        let controller = controller.borrow();
        controller
            .as_any()
            .downcast_ref::<SettingsPagesHostController>()
            .expect("SettingsPagesHostController")
            .pages_entity()
    };
    (handle, pages)
}

fn example_manifest() -> String {
    include_str!("../../../../docs/plugins/examples/declarative-todo.json").to_string()
}

fn set_install_path(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    pages: &Entity<SettingsPagesHost>,
    path: &Path,
) {
    let input = pages.read_with(cx, |pages, cx| pages.plugins_install_input(cx));
    cx.update_window(handle, |_, window, cx| {
        input.update(cx, |input, cx| {
            input.set_value(path.to_string_lossy(), window, cx)
        });
        window.render_frame(cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn plugin_ui_installs_confirms_permissions_disables_and_uninstalls(cx: &mut TestAppContext) {
    let root = temp_root("declarative");
    let (_, config) = init_app(cx, &root);
    let source = root.join("source-todo");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("keyide-plugin.json"), example_manifest()).unwrap();
    let (handle, pages) = open_plugins_window(cx);

    // Denying the consent dialog writes nothing.
    set_install_path(cx, handle, &pages, &source);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-consent").is_some());
        assert!(
            window
                .try_find("settings-plugins-consent-permissions")
                .is_some()
        );
        window.click("settings-plugins-install-cancel", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-consent").is_none());
    })
    .unwrap();
    let application = cx.update(|cx| keyide_ui::api::host::current_application(cx).unwrap());
    assert!(!application.canonical_plugins().contains("com.example.todo"));

    // Confirm installation; contributions and plugin card become visible.
    set_install_path(cx, handle, &pages, &source);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        window.click("settings-plugins-install-confirm", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-consent").is_none());
        assert!(
            window
                .try_find("settings-plugin-row-com.example.todo")
                .is_some()
        );
        window.click("settings-plugin-row-com.example.todo", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-uninstall-com.example.todo")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-plugin-permissions-com.example.todo")
                .is_some()
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(application.canonical_plugins().contains("com.example.todo"));
        assert!(
            application
                .extensions()
                .items(&keyide_platform::commands::COMMAND_EP)
                .iter()
                .any(|entry| entry.value.id == "todo.scan")
        );
        assert!(application.settings_service().is_registered("todo.markers"));
        assert!(
            crate::action::search::candidates(cx)
                .iter()
                .any(|candidate| candidate.id.as_str() == "todo.scan")
        );
        let language = crate::language::descriptor_for_path(cx, Path::new("notes.todo"))
            .expect("todo language");
        assert_eq!(language.id, "todo-notes");
    });

    // Upgrading with a new filesystem permission must re-confirm; cancelling keeps 0.1.0 intact.
    let upgraded = root.join("source-todo-v2");
    std::fs::create_dir_all(&upgraded).unwrap();
    let mut upgraded_manifest: serde_json::Value =
        serde_json::from_str(&example_manifest()).unwrap();
    upgraded_manifest["version"] = serde_json::Value::String("0.2.0".to_string());
    upgraded_manifest["permissions"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "filesystem",
            "constraints": {"roots": ["workspace"], "read": true}
        }));
    std::fs::write(
        upgraded.join("keyide-plugin.json"),
        serde_json::to_vec_pretty(&upgraded_manifest).unwrap(),
    )
    .unwrap();
    set_install_path(cx, handle, &pages, &upgraded);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-consent-added").is_some());
        window.click("settings-plugins-install-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert_eq!(
            application
                .canonical_plugins()
                .summary(&application, "com.example.todo")
                .unwrap()
                .manifest
                .version
                .to_string(),
            "0.1.0"
        );
    });

    // Confirming the upgrade replaces the package and keeps contributions usable.
    set_install_path(cx, handle, &pages, &upgraded);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        window.click("settings-plugins-install-confirm", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert_eq!(
            application
                .canonical_plugins()
                .summary(&application, "com.example.todo")
                .unwrap()
                .manifest
                .version
                .to_string(),
            "0.2.0"
        );
        assert!(
            crate::action::search::candidates(cx)
                .iter()
                .any(|candidate| candidate.id.as_str() == "todo.scan")
        );
    });

    // Disable through the page and Apply; command contribution must disappear.
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugin-toggle-com.example.todo", cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(!application.is_plugin_enabled("com.example.todo").unwrap());
        assert!(
            !application
                .extensions()
                .items(&keyide_platform::commands::COMMAND_EP)
                .iter()
                .any(|entry| entry.value.id == "todo.scan")
        );
    });

    // Re-enable and uninstall through the page.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-row-com.example.todo", cx);
        window.render_frame(cx);
        window.click("settings-plugin-toggle-com.example.todo", cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-row-com.example.todo", cx);
        window.render_frame(cx);
        window.click("settings-plugin-uninstall-com.example.todo", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-row-com.example.todo")
                .is_none()
        );
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(!application.canonical_plugins().contains("com.example.todo"));
        assert!(
            !application
                .extensions()
                .items(&keyide_platform::commands::COMMAND_EP)
                .iter()
                .any(|entry| entry.value.id == "todo.scan")
        );
    });
    assert!(config.join("plugin-manager").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui_kit::test]
fn wasm_plugin_installs_through_ui_and_executes_with_permission_proxy(cx: &mut TestAppContext) {
    let root = temp_root("wasm-ui");
    let (project, _) = init_app(cx, &root);
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/allowed.txt"), "allowed-content").unwrap();
    std::fs::write(project.join("outside.txt"), "secret").unwrap();
    let source = root.join("source-wasm");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("keyide-plugin.json"),
        r#"{
          "manifestVersion": 1,
          "id": "com.example.analyzer",
          "name": "Example Analyzer",
          "version": "1.0.0",
          "publisher": "Example",
          "apiVersion": 1,
          "runtime": {"type": "wasm", "component": "plugin.wasm"},
          "permissions": [
            "commands",
            {"name": "filesystem", "constraints": {"roots": ["workspace:src"], "read": true}}
          ],
          "activation": ["onCommand:analyzer.run"],
          "contributes": {"commands": [
            {"id": "analyzer.run", "title": "Run Analyzer"},
            {"id": "analyzer.wait", "title": "Wait Analyzer"}
          ]}
        }"#,
    )
    .unwrap();
    std::fs::write(
        source.join("plugin.wasm"),
        include_bytes!("../../../../platform/tests/fixtures/plugin.wasm"),
    )
    .unwrap();
    let (handle, pages) = open_plugins_window(cx);
    set_install_path(cx, handle, &pages, &source);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-consent").is_some());
        window.click("settings-plugins-install-confirm", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-row-com.example.analyzer")
                .is_some()
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        let output = application
            .canonical_plugins()
            .execute_command(
                &application,
                "com.example.analyzer",
                "analyzer.run",
                Some(&project),
            )
            .unwrap();
        assert!(output.contains("allowed=ok:allowed-content"), "{output}");
        assert!(output.contains("outside=err:permission denied"), "{output}");
        let summary = application
            .canonical_plugins()
            .summary(&application, "com.example.analyzer")
            .unwrap();
        assert_eq!(
            summary.status,
            keyide_platform::extension_host::CanonicalPluginStatus::Active
        );
        assert!(
            summary
                .logs
                .iter()
                .any(|log| log.message.contains("allowed=ok:allowed-content"))
        );
        application
            .canonical_plugins()
            .spawn_command(
                &application,
                "com.example.analyzer",
                "analyzer.wait",
                Some(project.clone()),
            )
            .expect("背景命令应启动");
        assert!(
            application
                .canonical_plugins()
                .is_busy("com.example.analyzer")
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-cancel-com.example.analyzer")
                .is_some(),
            "运行中的插件应显示取消按钮"
        );
        window.click("settings-plugin-cancel-com.example.analyzer", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let done = cx.update(|cx| {
            let application = keyide_ui::api::host::current_application(cx).unwrap();
            let manager = application.canonical_plugins();
            manager.poll_background(&application);
            !manager.is_busy("com.example.analyzer")
        });
        if done {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "取消后台命令超时");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        let summary = application
            .canonical_plugins()
            .summary(&application, "com.example.analyzer")
            .unwrap();
        assert!(
            summary
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("cancelled")),
            "{:?}",
            summary.last_error
        );
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui_kit::test]
fn trusted_process_consent_shows_explicit_warning_before_install(cx: &mut TestAppContext) {
    let root = temp_root("trusted-consent");
    init_app(cx, &root);
    let source = root.join("source-trusted");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("keyide-plugin.json"),
        r#"{
          "manifestVersion": 1,
          "id": "com.example.trusted",
          "name": "Trusted",
          "version": "0.1.0",
          "publisher": "Example",
          "apiVersion": 1,
          "runtime": {"type": "trusted_process", "program": "cmd", "args": ["/C", "echo hi"]},
          "permissions": [
            "commands",
            {"name": "process", "constraints": {"program": "cmd", "args": ["/C", "echo hi"]}}
          ],
          "activation": ["onStartup"],
          "contributes": {"commands": [{"id": "trusted.run", "title": "Run"}]}
        }"#,
    )
    .unwrap();
    let (handle, pages) = open_plugins_window(cx);
    set_install_path(cx, handle, &pages, &source);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugins-consent-trusted-warning")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-plugins-consent-executables")
                .is_some()
        );
        window.click("settings-plugins-install-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let application = cx.update(|cx| keyide_ui::api::host::current_application(cx).unwrap());
    assert!(
        !application
            .canonical_plugins()
            .contains("com.example.trusted")
    );

    // After confirming, the installed plugin card keeps showing the non-sandbox warning.
    set_install_path(cx, handle, &pages, &source);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        window.click("settings-plugins-install-confirm", cx);
        window.render_frame(cx);
        window.click("settings-plugin-row-com.example.trusted", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-trusted-warning-com.example.trusted")
                .is_some()
        );
        window.click("settings-plugin-uninstall-com.example.trusted", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-row-com.example.trusted")
                .is_none()
        );
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(
            !application
                .canonical_plugins()
                .contains("com.example.trusted")
        );
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui_kit::test]
fn sandboxed_process_consent_shows_sandbox_info_before_install(cx: &mut TestAppContext) {
    let root = temp_root("sandboxed-consent");
    init_app(cx, &root);
    let source = root.join("source-sandboxed");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("keyide-plugin.json"),
        r#"{
          "manifestVersion": 1,
          "id": "com.example.sandboxed",
          "name": "Sandboxed",
          "version": "0.1.0",
          "publisher": "Example",
          "apiVersion": 1,
          "runtime": {"type": "sandboxed_process", "program": "./host.exe", "args": ["--stdio"]},
          "permissions": [
            "commands",
            {"name": "process", "constraints": {"program": "./host.exe", "args": ["--stdio"]}}
          ],
          "activation": ["onCommand:sandbox.run"],
          "contributes": {"commands": [{"id": "sandbox.run", "title": "Run"}]}
        }"#,
    )
    .unwrap();
    std::fs::write(source.join("host.exe"), b"MZ").unwrap();
    let (handle, pages) = open_plugins_window(cx);
    set_install_path(cx, handle, &pages, &source);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugins-consent-sandboxed-info")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-plugins-consent-trusted-warning")
                .is_none()
        );
        window.click("settings-plugins-install-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(
            !application
                .canonical_plugins()
                .contains("com.example.sandboxed")
        );
    });

    set_install_path(cx, handle, &pages, &source);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-install-button", cx);
        window.render_frame(cx);
        window.click("settings-plugins-install-confirm", cx);
        window.render_frame(cx);
        window.click("settings-plugin-row-com.example.sandboxed", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-sandboxed-info-com.example.sandboxed")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-plugin-trusted-warning-com.example.sandboxed")
                .is_none()
        );
        window.click("settings-plugin-uninstall-com.example.sandboxed", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-plugin-row-com.example.sandboxed")
                .is_none()
        );
    })
    .unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui_kit::test]
fn plugin_ui_manages_trusted_publishers_and_repository_message(cx: &mut TestAppContext) {
    let root = temp_root("manage-panel");
    init_app(cx, &root);
    let (handle, pages) = open_plugins_window(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-plugins-manage-toggle", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-manage-panel").is_some());
    })
    .unwrap();
    let name_input = pages.read_with(cx, |pages, cx| pages.plugins_publisher_name_input(cx));
    let key_input = pages.read_with(cx, |pages, cx| pages.plugins_publisher_key_input(cx));
    let (_, public_key) = keyide_platform::plugin_signing::generate_keypair().unwrap();
    cx.update_window(handle, |_, window, cx| {
        name_input.update(cx, |input, cx| input.set_value("Example", window, cx));
        key_input.update(cx, |input, cx| input.set_value(&public_key, window, cx));
        window.render_frame(cx);
        window.click("settings-plugins-add-publisher", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-publisher-0").is_some());
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert_eq!(
            application
                .canonical_plugins()
                .trusted_publishers()
                .get("Example"),
            Some(&vec![public_key.clone()])
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-remove-publisher-0", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-publisher-0").is_none());
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        assert!(
            application
                .canonical_plugins()
                .trusted_publishers()
                .is_empty()
        );
    });
    let repo_input = pages.read_with(cx, |pages, cx| pages.plugins_repository_input(cx));
    let missing = root.join("missing-index.json");
    cx.update_window(handle, |_, window, cx| {
        repo_input.update(cx, |input, cx| {
            input.set_value(missing.to_string_lossy(), window, cx)
        });
        window.render_frame(cx);
        window.click("settings-plugins-check-updates", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("settings-plugins-manage-busy").is_some()
                || window.try_find("settings-plugins-manage-message").is_some()
        );
    })
    .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        let done = cx
            .update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window.try_find("settings-plugins-manage-busy").is_none()
                    && window.try_find("settings-plugins-manage-message").is_some()
            })
            .unwrap();
        if done {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "仓库检查未完成");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-plugins-add-official-marketplace", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-plugins-manage-message").is_some());
    })
    .unwrap();
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx).unwrap();
        let manager = application.canonical_plugins();
        assert!(manager.repositories().contains(
            &keyide_platform::extension_host::OFFICIAL_MARKETPLACE_REPOSITORY_URL.to_string()
        ));
        assert!(
            manager
                .trusted_publishers()
                .get(keyide_platform::extension_host::OFFICIAL_MARKETPLACE_PUBLISHER)
                .is_some_and(|keys| keys.contains(
                    &keyide_platform::extension_host::OFFICIAL_MARKETPLACE_PUBLIC_KEY.to_string()
                ))
        );
    });
    let _ = std::fs::remove_dir_all(&root);
}
