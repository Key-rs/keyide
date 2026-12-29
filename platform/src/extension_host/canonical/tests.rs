use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use keyide_plugin_api::parse_manifest;
use serde_json::json;

use super::*;
use crate::commands::COMMAND_EP;
use crate::file_types::FILE_TYPE_EP;
use crate::language::LANGUAGE_EP;
use crate::ui::settings::{APPLICATION_CONFIGURABLE_EP, PROJECT_CONFIGURABLE_EP};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "keyide-canonical-{}-{}-{tag}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn declare_extensions(application: &Application) {
    crate::commands::declare_extensions(application).unwrap();
    crate::ui::settings::declare_extensions(application).unwrap();
    application.extensions().declare(&LANGUAGE_EP).unwrap();
    crate::file_types::declare_extensions(application).unwrap();
    crate::debugger::declare_extensions(application).unwrap();
}

fn write_plugin_dir(root: &Path, manifest: &str, files: &[(&str, &[u8])]) -> PathBuf {
    fs::create_dir_all(root).unwrap();
    fs::write(root.join(MANIFEST_FILE_NAME), manifest).unwrap();
    for (path, bytes) in files {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }
    root.to_path_buf()
}

fn declarative_manifest(version: &str) -> String {
    json!({
        "manifestVersion": 1,
        "id": "com.example.todo",
        "name": "Todo",
        "version": version,
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "declarative"},
        "permissions": ["commands", "settings", "language"],
        "contributes": {
            "commands": [{"id": "todo.scan", "title": "Scan", "places": ["actionSearch"]}],
            "settings": [{"key": "todo.markers", "title": "Markers", "kind": {"type": "string"}, "default": "TODO"}],
            "languages": [{"id": "todo-notes", "name": "Todo Notes", "extensions": ["todo"], "fileTypeIds": ["todo.notes"]}],
            "fileTypes": [{"id": "todo.notes", "name": "Todo Notes", "extensions": ["todo"]}]
        }
    })
    .to_string()
}

fn wasm_manifest(with_spin: bool) -> String {
    let mut commands = vec![json!({"id": "analyzer.run", "title": "Run"})];
    if with_spin {
        commands.push(json!({"id": "analyzer.spin", "title": "Spin"}));
        commands.push(json!({"id": "analyzer.wait", "title": "Wait"}));
    }
    json!({
        "manifestVersion": 1,
        "id": "com.example.analyzer",
        "name": "Analyzer",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "wasm", "component": "plugin.wasm"},
        "permissions": [
            "commands", "settings", "language",
            {"name": "filesystem", "constraints": {"roots": ["workspace:src"], "read": true}},
            {"name": "network", "constraints": {"hosts": ["api.example.com"]}}
        ],
        "activation": ["onCommand:analyzer.run"],
        "contributes": {
            "commands": commands,
            "settings": [{"key": "analyzer.enabled", "title": "Enabled", "kind": {"type": "boolean"}, "default": true}],
            "languages": [{"id": "example-analyzer", "name": "Example", "extensions": ["exl"], "fileTypeIds": ["example.file"]}],
            "fileTypes": [{"id": "example.file", "name": "Example File", "extensions": ["exl"]}]
        }
    })
    .to_string()
}

fn fixture_wasm() -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugin.wasm")).unwrap()
}

#[test]
fn declarative_plugin_installs_applies_contributions_disables_and_uninstalls() {
    let root = temp_root("declarative");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);

    let source = write_plugin_dir(&root.join("source"), &declarative_manifest("0.1.0"), &[]);
    let plan = manager.prepare_install(&application, &source).unwrap();
    assert_eq!(plan.manifest.id, "com.example.todo");
    assert!(!plan.is_upgrade);
    assert!(manager.summary(&application, "com.example.todo").is_none());
    assert!(
        !root
            .join("config/plugin-manager/packages/com.example.todo")
            .exists()
    );

    let summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Active);
    assert!(summary.enabled);
    assert!(summary.package_dir.join(MANIFEST_FILE_NAME).is_file());
    assert_eq!(
        summary.data_dir,
        config.join("plugin-manager/data/com.example.todo")
    );
    assert_eq!(
        summary.cache_dir,
        config.join("plugin-manager/cache/com.example.todo")
    );
    assert!(
        application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .any(|entry| entry.value.id == "todo.scan")
    );
    assert!(
        application
            .extensions()
            .items(&LANGUAGE_EP)
            .iter()
            .any(|entry| entry.value.id == "todo-notes")
    );
    assert!(
        application
            .extensions()
            .items(&FILE_TYPE_EP)
            .iter()
            .any(|entry| entry.value.id == "todo.notes")
    );
    assert!(application.settings_service().is_registered("todo.markers"));
    assert!(
        application
            .extensions()
            .items(&APPLICATION_CONFIGURABLE_EP)
            .iter()
            .any(|entry| entry.value.id.contains("com.example.todo"))
    );

    manager
        .set_enabled(&application, "com.example.todo", false)
        .unwrap();
    assert!(
        !application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .any(|entry| entry.value.id == "todo.scan")
    );
    assert!(
        !application
            .extensions()
            .items(&LANGUAGE_EP)
            .iter()
            .any(|entry| entry.value.id == "todo-notes")
    );
    assert_eq!(
        manager
            .summary(&application, "com.example.todo")
            .unwrap()
            .status,
        CanonicalPluginStatus::Stopped
    );

    manager
        .set_enabled(&application, "com.example.todo", true)
        .unwrap();
    assert!(
        application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .any(|entry| entry.value.id == "todo.scan")
    );
    assert_eq!(
        manager
            .summary(&application, "com.example.todo")
            .unwrap()
            .status,
        CanonicalPluginStatus::Active
    );

    fs::create_dir_all(summary.data_dir.join("keep")).unwrap();
    fs::create_dir_all(summary.cache_dir.join("drop")).unwrap();
    manager.uninstall(&application, "com.example.todo").unwrap();
    assert!(manager.summary(&application, "com.example.todo").is_none());
    assert!(!summary.package_dir.exists());
    assert!(!summary.cache_dir.exists());
    assert!(
        summary.data_dir.exists(),
        "uninstall keeps plugin data directory"
    );
    assert!(
        !application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .any(|entry| entry.value.id == "todo.scan")
    );
    assert!(
        !application
            .extensions()
            .items(&PROJECT_CONFIGURABLE_EP)
            .iter()
            .any(|entry| entry.value.id.contains("com.example.todo"))
    );
    let persisted: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(config.join("plugin-manager/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(persisted["plugins"].as_array().unwrap().len(), 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn denial_before_confirmation_writes_nothing_and_upgrade_reports_added_permissions() {
    let root = temp_root("upgrade");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);

    let source = write_plugin_dir(&root.join("source"), &declarative_manifest("0.1.0"), &[]);
    let plan = manager.prepare_install(&application, &source).unwrap();
    drop(plan); // user denied
    assert!(manager.summaries(&application).is_empty());
    assert!(!config.join("plugin-manager/state.json").exists());

    let plan = manager.prepare_install(&application, &source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();

    let upgraded = json!({
        "manifestVersion": 1,
        "id": "com.example.todo",
        "name": "Todo",
        "version": "0.2.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "declarative"},
        "permissions": [
            "commands", "settings", "language",
            {"name": "filesystem", "constraints": {"roots": ["workspace:src"], "read": true}}
        ],
        "contributes": {
            "commands": [{"id": "todo.scan", "title": "Scan", "places": ["actionSearch"]}],
            "settings": [{"key": "todo.markers", "title": "Markers", "kind": {"type": "string"}, "default": "TODO"}],
            "languages": [{"id": "todo-notes", "name": "Todo Notes", "extensions": ["todo"], "fileTypeIds": ["todo.notes"]}],
            "fileTypes": [{"id": "todo.notes", "name": "Todo Notes", "extensions": ["todo"]}]
        }
    })
    .to_string();
    fs::write(source.join(MANIFEST_FILE_NAME), &upgraded).unwrap();
    let plan = manager.prepare_install(&application, &source).unwrap();
    assert!(plan.is_upgrade);
    assert_eq!(plan.previous_version.as_deref(), Some("0.1.0"));
    assert!(
        plan.added_permissions
            .iter()
            .any(|permission| permission.name == keyide_plugin_api::PermissionName::Filesystem)
    );
    assert!(plan.requires_reconfirmation());

    // Deny the upgrade: old version stays installed and active.
    drop(plan);
    let old = manager.summary(&application, "com.example.todo").unwrap();
    assert_eq!(old.manifest.version.to_string(), "0.1.0");
    assert_eq!(old.status, CanonicalPluginStatus::Active);
    assert!(
        application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .any(|entry| entry.value.id == "todo.scan")
    );

    let plan = manager.prepare_install(&application, &source).unwrap();
    let upgraded_summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(upgraded_summary.manifest.version.to_string(), "0.2.0");
    assert_eq!(upgraded_summary.status, CanonicalPluginStatus::Active);
    assert!(
        application
            .extensions()
            .items(&COMMAND_EP)
            .iter()
            .any(|entry| entry.value.id == "todo.scan")
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn archive_package_installs_without_traversal_entries() {
    let root = temp_root("archive");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);

    let package = root.join("todo.keyplugin");
    let file = fs::File::create(&package).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file(MANIFEST_FILE_NAME, options).unwrap();
    std::io::Write::write_all(&mut zip, declarative_manifest("0.1.0").as_bytes()).unwrap();
    zip.start_file("assets/readme.txt", options).unwrap();
    std::io::Write::write_all(&mut zip, b"hello").unwrap();
    zip.finish().unwrap();

    let plan = manager.prepare_install(&application, &package).unwrap();
    let summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Active);
    assert_eq!(
        fs::read_to_string(summary.package_dir.join("assets/readme.txt")).unwrap(),
        "hello"
    );

    // Malicious archive: rejected before any extraction/state change.
    let bad = root.join("bad.keyplugin");
    let file = fs::File::create(&bad).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file(MANIFEST_FILE_NAME, options).unwrap();
    std::io::Write::write_all(&mut zip, declarative_manifest("0.3.0").as_bytes()).unwrap();
    zip.start_file("../escape.txt", options).unwrap();
    std::io::Write::write_all(&mut zip, b"escape").unwrap();
    zip.finish().unwrap();
    let error = manager.prepare_install(&application, &bad).unwrap_err();
    assert!(error.contains(".."), "{error}");
    assert_eq!(
        manager
            .summary(&application, "com.example.todo")
            .unwrap()
            .manifest
            .version
            .to_string(),
        "0.1.0"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn dependencies_missing_and_version_mismatch_are_diagnosed_and_heal() {
    let root = temp_root("deps");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);

    let dependent = json!({
        "manifestVersion": 1,
        "id": "com.example.dependent",
        "name": "Dependent",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "declarative"},
        "permissions": ["commands"],
        "dependencies": [{"id": "com.example.base", "minVersion": "2.0.0"}],
        "contributes": {"commands": [{"id": "dependent.run", "title": "Run"}]}
    })
    .to_string();
    let base = |version: &str| {
        json!({
            "manifestVersion": 1,
            "id": "com.example.base",
            "name": "Base",
            "version": version,
            "publisher": "Example",
            "apiVersion": 1,
            "runtime": {"type": "declarative"},
            "permissions": ["commands"],
            "contributes": {"commands": [{"id": "base.run", "title": "Run"}]}
        })
        .to_string()
    };
    let dep_source = write_plugin_dir(&root.join("dependent"), &dependent, &[]);
    let plan = manager.prepare_install(&application, &dep_source).unwrap();
    let dep_summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(dep_summary.status, CanonicalPluginStatus::Failed);
    assert!(dep_summary.last_error.unwrap().contains("依赖"));
    assert!(
        manager
            .dependency_diagnostics(&application)
            .iter()
            .any(|d| d.plugin == "com.example.dependent" && d.message.contains("缺失"))
    );

    let wrong_source = write_plugin_dir(&root.join("base-wrong"), &base("1.0.0"), &[]);
    let plan = manager
        .prepare_install(&application, &wrong_source)
        .unwrap();
    manager.install_confirmed(&application, &plan).unwrap();
    assert!(
        manager
            .dependency_diagnostics(&application)
            .iter()
            .any(|d| d.plugin == "com.example.dependent" && d.message.contains("低于"))
    );

    let good_source = write_plugin_dir(&root.join("base-good"), &base("2.0.0"), &[]);
    let plan = manager.prepare_install(&application, &good_source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();
    assert!(manager.dependency_diagnostics(&application).is_empty());
    let healed = manager
        .summary(&application, "com.example.dependent")
        .unwrap();
    assert_eq!(healed.status, CanonicalPluginStatus::Active);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn wasm_plugin_runs_with_permission_proxy_and_fuel_limit() {
    let root = temp_root("wasm");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let source = write_plugin_dir(
        &root.join("source"),
        &wasm_manifest(true),
        &[("plugin.wasm", &fixture_wasm())],
    );
    let plan = manager.prepare_install(&application, &source).unwrap();
    let summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Inactive);

    let project = root.join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src/allowed.txt"), "allowed-content").unwrap();
    fs::write(project.join("outside.txt"), "secret").unwrap();

    let output = manager
        .execute_command(
            &application,
            "com.example.analyzer",
            "analyzer.run",
            Some(&project),
        )
        .unwrap();
    assert!(output.contains("allowed=ok:allowed-content"), "{output}");
    assert!(output.contains("outside=err:permission denied"), "{output}");
    assert!(output.contains("net=err:permission denied"), "{output}");
    let summary = manager
        .summary(&application, "com.example.analyzer")
        .unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Active);
    assert!(
        summary
            .logs
            .iter()
            .any(|log| log.message.contains("allowed=ok:allowed-content"))
    );

    let started = Instant::now();
    let error = manager
        .execute_command(
            &application,
            "com.example.analyzer",
            "analyzer.spin",
            Some(&project),
        )
        .unwrap_err();
    assert!(error.contains("instruction budget"), "{error}");
    assert!(started.elapsed() < Duration::from_millis(500));
    let summary = manager
        .summary(&application, "com.example.analyzer")
        .unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Failed);
    assert!(summary.last_error.unwrap().contains("instruction budget"));
    let _ = fs::remove_dir_all(&root);
}

#[cfg(windows)]
#[test]
fn trusted_process_lifecycle_logs_and_exit_reason_are_visible() {
    let root = temp_root("trusted");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let manifest = json!({
        "manifestVersion": 1,
        "id": "com.example.trusted",
        "name": "Trusted",
        "version": "0.1.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "trusted_process", "program": "cmd", "args": ["/C", "echo trusted-ok & ping -n 4 127.0.0.1 >nul"]},
        "permissions": [
            "commands",
            {"name": "process", "constraints": {"program": "cmd", "args": ["/C", "echo trusted-ok & ping -n 4 127.0.0.1 >nul"]}}
        ],
        "activation": ["onStartup"],
        "contributes": {"commands": [{"id": "trusted.run", "title": "Run"}]}
    })
    .to_string();
    let source = write_plugin_dir(&root.join("source"), &manifest, &[]);
    let plan = manager.prepare_install(&application, &source).unwrap();
    assert!(plan.is_trusted_process());
    let summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Active);
    assert!(summary.pid.is_some());
    std::thread::sleep(Duration::from_millis(350));
    assert!(manager.stop_plugin(&application, "com.example.trusted"));
    let summary = manager
        .summary(&application, "com.example.trusted")
        .unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Stopped);
    assert!(
        summary
            .logs
            .iter()
            .any(|log| log.message.contains("trusted-ok"))
    );
    assert!(summary.logs.iter().any(|log| log.message.contains("pid=")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn manifest_without_process_grant_for_trusted_process_is_rejected() {
    let root = temp_root("trusted-perm");
    let source = write_plugin_dir(
        &root.join("source"),
        &json!({
            "manifestVersion": 1,
            "id": "com.example.bad",
            "name": "Bad",
            "version": "0.1.0",
            "publisher": "Example",
            "apiVersion": 1,
            "runtime": {"type": "trusted_process", "program": "cmd", "args": ["/C", "echo hi"]},
            "activation": ["onStartup"]
        })
        .to_string(),
        &[],
    );
    let error = parse_manifest(&fs::read_to_string(source.join(MANIFEST_FILE_NAME)).unwrap())
        .unwrap_err()
        .to_string();
    assert!(error.contains("process 权限"), "{error}");
}

fn write_plugin_archive(path: &Path, manifest: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file(MANIFEST_FILE_NAME, options).unwrap();
        std::io::Write::write_all(&mut writer, manifest.as_bytes()).unwrap();
        for (name, bytes) in files {
            writer.start_file(*name, options).unwrap();
            std::io::Write::write_all(&mut writer, bytes).unwrap();
        }
        writer.finish().unwrap();
    }
    let bytes = cursor.into_inner();
    fs::write(path, &bytes).unwrap();
    bytes
}

#[test]
fn tampered_installed_package_is_blocked_and_v1_state_migrates() {
    let root = temp_root("integrity");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let source = write_plugin_dir(&root.join("source"), &declarative_manifest("0.1.0"), &[]);
    let plan = manager.prepare_install(&application, &source).unwrap();
    let summary = manager.install_confirmed(&application, &plan).unwrap();

    let state_text = fs::read_to_string(config.join("plugin-manager/state.json")).unwrap();
    let state: serde_json::Value = serde_json::from_str(&state_text).unwrap();
    assert_eq!(state["schema_version"], 2);
    assert!(
        state["plugins"][0]["integrity"]["digest"]
            .as_str()
            .is_some_and(|digest| digest.len() == 64)
    );

    // Tampering with an installed file is detected on reload and on command execution.
    fs::write(summary.package_dir.join("tampered.txt"), b"not in manifest").unwrap();
    let reopened = Application::new(&config);
    declare_extensions(&reopened);
    let manager = reopened.canonical_plugins();
    manager.load_installed(&reopened);
    let blocked = manager.summary(&reopened, "com.example.todo").unwrap();
    assert_eq!(blocked.status, CanonicalPluginStatus::Failed);
    assert!(
        blocked
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains("完整性"))
    );
    let error = manager
        .execute_command(&reopened, "com.example.todo", "todo.scan", None)
        .unwrap_err();
    assert!(error.contains("完整性"), "{error}");

    // A v1 state file without integrity data is migrated to v2 after verification.
    fs::remove_file(summary.package_dir.join("tampered.txt")).unwrap();
    let mut legacy = state;
    legacy["schema_version"] = serde_json::Value::from(1);
    legacy["plugins"][0]
        .as_object_mut()
        .unwrap()
        .remove("integrity");
    fs::write(
        config.join("plugin-manager/state.json"),
        serde_json::to_string_pretty(&legacy).unwrap(),
    )
    .unwrap();
    let migrated_app = Application::new(&config);
    declare_extensions(&migrated_app);
    let manager = migrated_app.canonical_plugins();
    manager.load_installed(&migrated_app);
    let summary = manager.summary(&migrated_app, "com.example.todo").unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Active);
    let migrated: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(config.join("plugin-manager/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(migrated["schema_version"], 2);
    assert!(
        migrated["plugins"][0]["integrity"]["digest"]
            .as_str()
            .is_some()
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn wasm_background_execution_returns_immediately_and_can_be_cancelled() {
    let root = temp_root("async-wasm");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let source = write_plugin_dir(
        &root.join("source"),
        &wasm_manifest(true),
        &[("plugin.wasm", &fixture_wasm())],
    );
    let plan = manager.prepare_install(&application, &source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();

    let project = root.join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src/allowed.txt"), "allowed-content").unwrap();

    // Background spawn must return before the component finishes.
    let started = Instant::now();
    manager
        .spawn_command(
            &application,
            "com.example.analyzer",
            "analyzer.spin",
            Some(project.clone()),
        )
        .unwrap();
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "spawn took {:?}",
        started.elapsed()
    );
    assert!(manager.is_busy("com.example.analyzer"));
    let deadline = Instant::now() + Duration::from_secs(3);
    while manager.is_busy("com.example.analyzer") {
        manager.poll_background(&application);
        assert!(Instant::now() < deadline, "spin did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    let summary = manager
        .summary(&application, "com.example.analyzer")
        .unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Failed);
    assert!(
        summary
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains("instruction budget"))
    );

    // A host-call loop can be cancelled cooperatively.
    manager
        .spawn_command(
            &application,
            "com.example.analyzer",
            "analyzer.wait",
            Some(project.clone()),
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert!(manager.is_busy("com.example.analyzer"));
    let cancelled_at = Instant::now();
    assert!(manager.cancel_command("com.example.analyzer"));
    let deadline = cancelled_at + Duration::from_secs(2);
    while manager.is_busy("com.example.analyzer") {
        manager.poll_background(&application);
        assert!(Instant::now() < deadline, "cancel did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(cancelled_at.elapsed() < Duration::from_secs(1));
    let summary = manager
        .summary(&application, "com.example.analyzer")
        .unwrap();
    assert!(
        summary
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains("cancelled"))
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn signed_package_repository_updates_and_tamper_checks_work() {
    use keyide_plugin_signing as signing;

    let root = temp_root("signed-repo");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let (seed, public_key) = signing::generate_keypair().unwrap();
    manager
        .add_trusted_publisher("Example", &public_key)
        .unwrap();
    assert_eq!(
        manager.trusted_publishers().get("Example"),
        Some(&public_key)
    );

    // Signed local package install verifies the sidecar signature and records the expected digest.
    let package_path = root.join("todo-0.1.0.keyplugin");
    let bytes = write_plugin_archive(&package_path, &declarative_manifest("0.1.0"), &[]);
    let signature =
        signing::sign_package(&seed, &bytes, "com.example.todo", "0.1.0", "Example").unwrap();
    fs::write(
        format!("{}.sig", package_path.display()),
        serde_json::to_vec_pretty(&signature).unwrap(),
    )
    .unwrap();
    let plan = manager
        .prepare_install(&application, &package_path)
        .unwrap();
    assert!(plan.signature.is_some());
    assert_eq!(
        plan.expected_package_sha256.as_deref(),
        Some(signature.package_sha256.as_str())
    );
    manager.install_confirmed(&application, &plan).unwrap();

    // Untrusted publisher sidecar is rejected before writing anything.
    let untrusted_path = root.join("untrusted.keyplugin");
    let untrusted_bytes =
        write_plugin_archive(&untrusted_path, &declarative_manifest("0.1.0"), &[]);
    let untrusted_sig = signing::sign_package(
        &seed,
        &untrusted_bytes,
        "com.example.todo",
        "0.1.0",
        "Example",
    )
    .unwrap();
    fs::write(
        format!("{}.sig", untrusted_path.display()),
        serde_json::to_vec_pretty(&untrusted_sig).unwrap(),
    )
    .unwrap();
    manager.remove_trusted_publisher("Example").unwrap();
    let error = manager
        .prepare_install(&application, &untrusted_path)
        .unwrap_err();
    assert!(error.contains("未信任"), "{error}");
    manager
        .add_trusted_publisher("Example", &public_key)
        .unwrap();

    // Build a signed repository with a newer version.
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let manifest = declarative_manifest("0.2.0");
    let repo_package = repo.join("todo-0.2.0.keyplugin");
    let repo_bytes = write_plugin_archive(&repo_package, &manifest, &[]);
    let repo_sig =
        signing::sign_package(&seed, &repo_bytes, "com.example.todo", "0.2.0", "Example").unwrap();
    let entry = signing::RepositoryEntry {
        id: "com.example.todo".to_string(),
        name: "Todo".to_string(),
        version: "0.2.0".to_string(),
        publisher: "Example".to_string(),
        package: "todo-0.2.0.keyplugin".to_string(),
        sha256: signing::sha256_hex(&repo_bytes),
        size: repo_bytes.len() as u64,
        signature: repo_sig,
    };
    let index = signing::RepositoryIndex::new(vec![entry]);
    let index_path = repo.join("index.json");
    let index_bytes = format!("{}\n", serde_json::to_string_pretty(&index).unwrap()).into_bytes();
    fs::write(&index_path, &index_bytes).unwrap();
    let index_sig = signing::sign_bytes(&seed, &index_bytes).unwrap();
    fs::write(format!("{}.sig", index_path.display()), index_sig).unwrap();

    let updates = manager
        .check_repository_updates(&application, &index_path, &public_key)
        .unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].installed_version, "0.1.0");
    assert_eq!(updates[0].available_version, "0.2.0");

    // Tampered package is rejected; valid package yields an upgrade plan and confirmation upgrades.
    let mut tampered = repo_bytes.clone();
    tampered.push(0);
    fs::write(&repo_package, &tampered).unwrap();
    assert!(
        manager
            .prepare_repository_install(&application, &index_path, &public_key, "com.example.todo")
            .is_err()
    );
    fs::write(&repo_package, &repo_bytes).unwrap();
    let plan = manager
        .prepare_repository_install(&application, &index_path, &public_key, "com.example.todo")
        .unwrap();
    assert!(plan.is_upgrade);
    assert_eq!(plan.previous_version.as_deref(), Some("0.1.0"));
    let before = manager.summary(&application, "com.example.todo").unwrap();
    assert_eq!(before.manifest.version.to_string(), "0.1.0");
    let after = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(after.manifest.version.to_string(), "0.2.0");
    let updates = manager
        .check_repository_updates(&application, &index_path, &public_key)
        .unwrap();
    assert!(updates.is_empty());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn canonical_language_server_and_debug_adapter_paths_resolve_in_package() {
    let root = temp_root("process-paths");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let manifest = json!({
        "manifestVersion": 1,
        "id": "com.example.tools",
        "name": "Tools",
        "version": "0.1.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "declarative"},
        "permissions": [
            "commands",
            "language",
            "debug_adapter",
            {"name": "process", "constraints": {"program": "./bin/server", "args": ["--stdio"]}},
            {"name": "process", "constraints": {"program": "./bin/adapter", "args": ["--dap"]}}
        ],
        "contributes": {
            "commands": [{"id": "tools.run", "title": "Run"}],
            "languages": [{
                "id": "tools-lang",
                "name": "Tools Lang",
                "extensions": ["tools"],
                "server": {"command": "./bin/server", "args": ["--stdio"]}
            }],
            "debugAdapters": [{
                "id": "tools-dap",
                "displayName": "Tools DAP",
                "command": "./bin/adapter",
                "args": ["--dap"]
            }]
        }
    })
    .to_string();
    let source = write_plugin_dir(
        &root.join("source"),
        &manifest,
        &[
            ("bin/server", b"not-a-real-server"),
            ("bin/adapter", b"not-a-real-adapter"),
        ],
    );
    let plan = manager.prepare_install(&application, &source).unwrap();
    let summary = manager.install_confirmed(&application, &plan).unwrap();
    let language = application
        .extensions()
        .items(&LANGUAGE_EP)
        .into_iter()
        .find(|entry| entry.value.id == "tools-lang")
        .expect("language descriptor");
    let server = language
        .value
        .server
        .as_ref()
        .expect("language server config");
    assert_eq!(
        PathBuf::from(&server.command),
        summary.package_dir.join("bin/server")
    );
    let adapter = application
        .extensions()
        .items(&crate::debugger::DEBUG_ADAPTER_EP)
        .into_iter()
        .find(|entry| entry.value.id == "tools-dap")
        .expect("debug adapter descriptor");
    let expected_adapter = fs::canonicalize(summary.package_dir.join("bin/adapter")).unwrap();
    assert_eq!(
        fs::canonicalize(&adapter.value.config.command).unwrap(),
        expected_adapter
    );
    let catalog = application.extension_hosts().unified_catalog(&application);
    assert!(
        catalog
            .descriptors()
            .iter()
            .any(|descriptor| descriptor.id.0 == "com.example.tools"
                && descriptor.origin == crate::plugin::PluginOrigin::Runtime)
    );
    let _ = fs::remove_dir_all(&root);
}
