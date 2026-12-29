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
        Some(&vec![public_key.clone()])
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

#[test]
fn remote_repository_fetches_verify_signatures_and_upgrade() {
    use keyide_plugin_signing as signing;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    let root = temp_root("remote-repo");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let (seed, public_key) = signing::generate_keypair().unwrap();
    manager
        .add_trusted_publisher("Example", &public_key)
        .unwrap();

    let old_package = root.join("todo-0.1.0.keyplugin");
    let old_bytes = write_plugin_archive(&old_package, &declarative_manifest("0.1.0"), &[]);
    let old_sig =
        signing::sign_package(&seed, &old_bytes, "com.example.todo", "0.1.0", "Example").unwrap();
    fs::write(
        format!("{}.sig", old_package.display()),
        serde_json::to_vec_pretty(&old_sig).unwrap(),
    )
    .unwrap();
    let plan = manager.prepare_install(&application, &old_package).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();

    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let new_manifest = declarative_manifest("0.2.0");
    let new_package = repo.join("todo-0.2.0.keyplugin");
    let new_bytes = write_plugin_archive(&new_package, &new_manifest, &[]);
    let new_sig =
        signing::sign_package(&seed, &new_bytes, "com.example.todo", "0.2.0", "Example").unwrap();
    let entry = signing::RepositoryEntry {
        id: "com.example.todo".to_string(),
        name: "Todo".to_string(),
        version: "0.2.0".to_string(),
        publisher: "Example".to_string(),
        package: "todo-0.2.0.keyplugin".to_string(),
        sha256: signing::sha256_hex(&new_bytes),
        size: new_bytes.len() as u64,
        signature: new_sig,
    };
    let index_bytes = format!(
        "{}\n",
        serde_json::to_string_pretty(&signing::RepositoryIndex::new(vec![entry])).unwrap()
    )
    .into_bytes();
    let index_sig = signing::sign_bytes(&seed, &index_bytes).unwrap();
    let files: Arc<std::collections::HashMap<String, Vec<u8>>> = Arc::new(
        [
            ("/index.json".to_string(), index_bytes),
            ("/index.json.sig".to_string(), index_sig.into_bytes()),
            ("/todo-0.2.0.keyplugin".to_string(), new_bytes),
        ]
        .into_iter()
        .collect(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server_files = files.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(16) {
            let Ok(mut stream) = stream else { break };
            let mut request = [0u8; 2048];
            let Ok(read) = stream.read(&mut request) else {
                continue;
            };
            let text = String::from_utf8_lossy(&request[..read]);
            let path = text
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let (status, body): (&str, &[u8]) = match server_files.get(path) {
                Some(body) => ("200 OK", body),
                None => ("404 Not Found", b"not found"),
            };
            let header = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    let index_url = format!("http://{address}/index.json");
    let updates = manager
        .check_repository_updates_from(&application, &index_url)
        .unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].available_version, "0.2.0");
    assert_eq!(updates[0].source, index_url);
    manager.add_repository(&index_url).unwrap();
    assert_eq!(manager.repositories(), vec![index_url.clone()]);
    let revision_before_refresh = manager.repository_updates_revision();
    let refreshed = manager.refresh_configured_repositories();
    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0].source, index_url);
    assert_eq!(manager.cached_repository_updates().len(), 1);
    assert!(manager.repository_updates_revision() > revision_before_refresh);
    assert_eq!(manager.repositories(), vec![index_url.clone()]);
    let plan = manager
        .prepare_repository_install_from(&application, &index_url, "com.example.todo")
        .unwrap();
    assert!(plan.is_upgrade);
    let summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(summary.manifest.version.to_string(), "0.2.0");
    let repository_cache = config.join("plugin-manager/repository");
    assert!(
        fs::read_dir(&repository_cache)
            .map(|entries| entries
                .flatten()
                .all(|entry| !entry.file_name().to_string_lossy().ends_with(".keyplugin")))
            .unwrap_or(true),
        "repository package cache should be pruned after install"
    );
    let revision_before_scheduler = manager.repository_updates_revision();
    manager.start_repository_scheduler(Duration::from_millis(80));
    let deadline = Instant::now() + Duration::from_secs(3);
    while manager.repository_updates_revision() == revision_before_scheduler
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        manager.repository_updates_revision() > revision_before_scheduler,
        "periodic scheduler should refresh configured repositories"
    );
    manager.stop_repository_scheduler();
    std::thread::sleep(Duration::from_millis(120));
    let stopped_revision = manager.repository_updates_revision();
    std::thread::sleep(Duration::from_millis(220));
    assert_eq!(
        manager.repository_updates_revision(),
        stopped_revision,
        "scheduler should stop refreshing after stop_repository_scheduler"
    );
    let revision_before_remove = manager.repository_updates_revision();
    manager.remove_repository(&index_url).unwrap();
    assert!(manager.repositories().is_empty());
    assert!(manager.cached_repository_updates().is_empty());
    assert!(manager.cached_repository_update_errors().is_empty());
    assert!(manager.repository_updates_revision() > revision_before_remove);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn wasm_global_concurrency_limit_rejects_excess_commands() {
    let root = temp_root("wasm-quota");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let mut ids = Vec::new();
    for index in 0..5 {
        let id = format!("com.example.worker{index}");
        let command = format!("worker{index}.wait");
        let manifest = json!({
            "manifestVersion": 1,
            "id": id,
            "name": format!("Worker {index}"),
            "version": "1.0.0",
            "publisher": "Example",
            "apiVersion": 1,
            "runtime": {"type": "wasm", "component": "plugin.wasm"},
            "permissions": ["commands"],
            "activation": [format!("onCommand:{command}")],
            "contributes": {"commands": [{"id": command, "title": "Wait"}]}
        })
        .to_string();
        let source = write_plugin_dir(
            &root.join(format!("source-{index}")),
            &manifest,
            &[("plugin.wasm", &fixture_wasm())],
        );
        let plan = manager.prepare_install(&application, &source).unwrap();
        manager.install_confirmed(&application, &plan).unwrap();
        ids.push((id, command));
    }
    for (id, command) in ids.iter().take(4) {
        manager
            .spawn_command(&application, id, command, Some(project.clone()))
            .unwrap();
    }
    let error = manager
        .spawn_command(&application, &ids[4].0, &ids[4].1, Some(project.clone()))
        .unwrap_err();
    assert!(error.contains("上限"), "{error}");
    for (id, _) in ids.iter().take(4) {
        manager.cancel_command(id);
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        manager.poll_background(&application);
        let busy = ids.iter().take(4).any(|(id, _)| manager.is_busy(id));
        if !busy {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "background commands did not finish"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn publisher_key_rotation_revocation_and_official_marketplace_work() {
    use keyide_plugin_signing as signing;

    let root = temp_root("publisher-rotation");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let (seed_one, key_one) = signing::generate_keypair().unwrap();
    let (seed_two, key_two) = signing::generate_keypair().unwrap();
    manager.add_trusted_publisher("Example", &key_one).unwrap();

    let package_one = root.join("todo-one.keyplugin");
    let bytes = write_plugin_archive(&package_one, &declarative_manifest("0.1.0"), &[]);
    let signature_one =
        signing::sign_package(&seed_one, &bytes, "com.example.todo", "0.1.0", "Example").unwrap();
    fs::write(
        format!("{}.sig", package_one.display()),
        serde_json::to_vec_pretty(&signature_one).unwrap(),
    )
    .unwrap();
    assert!(manager.prepare_install(&application, &package_one).is_ok());

    manager.rotate_publisher_key("Example", &key_two).unwrap();
    assert_eq!(
        manager.trusted_publishers().get("Example"),
        Some(&vec![key_one.clone(), key_two.clone()])
    );
    let package_two = root.join("todo-two.keyplugin");
    let bytes_two = write_plugin_archive(&package_two, &declarative_manifest("0.1.1"), &[]);
    let signature_two = signing::sign_package(
        &seed_two,
        &bytes_two,
        "com.example.todo",
        "0.1.1",
        "Example",
    )
    .unwrap();
    fs::write(
        format!("{}.sig", package_two.display()),
        serde_json::to_vec_pretty(&signature_two).unwrap(),
    )
    .unwrap();
    assert!(manager.prepare_install(&application, &package_two).is_ok());

    manager.revoke_publisher_key("Example", &key_one).unwrap();
    assert_eq!(
        manager.trusted_publishers().get("Example"),
        Some(&vec![key_two.clone()])
    );
    assert!(
        manager
            .revoked_publishers()
            .get("Example")
            .is_some_and(|keys| keys.contains(&key_one))
    );
    let error = manager
        .prepare_install(&application, &package_one)
        .unwrap_err();
    assert!(!error.is_empty());
    assert!(manager.prepare_install(&application, &package_two).is_ok());

    manager.add_official_marketplace().unwrap();
    assert!(
        manager
            .repositories()
            .contains(&OFFICIAL_MARKETPLACE_REPOSITORY_URL.to_string())
    );
    assert!(
        manager
            .trusted_publishers()
            .get(OFFICIAL_MARKETPLACE_PUBLISHER)
            .is_some_and(|keys| keys.contains(&OFFICIAL_MARKETPLACE_PUBLIC_KEY.to_string()))
    );
    let audit = fs::read_to_string(manager.audit_log_path()).unwrap();
    assert!(audit.contains("publisher_key_rotated"), "{audit}");
    assert!(audit.contains("publisher_key_revoked"), "{audit}");
    assert!(audit.contains("official_marketplace_added"), "{audit}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn legacy_extension_migration_wizard_reports_and_generates_package() {
    let root = temp_root("legacy-wizard");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let legacy_dir = config.join("plugins");
    fs::create_dir_all(&legacy_dir).unwrap();
    fs::write(
        legacy_dir.join("legacy.json"),
        r#"{
          "id": "dev.legacy.wizard",
          "name": "Legacy Wizard",
          "version": "1.0.0",
          "schema_version": 2,
          "api_version": 2,
          "entry": {"program": "./bin/host.exe", "args": ["--stdio"]},
          "permissions": ["command"],
          "contributes": {"commands": [{"id": "legacy.run", "text": "Run"}]}
        }"#,
    )
    .unwrap();
    fs::create_dir_all(legacy_dir.join("bin")).unwrap();
    fs::write(legacy_dir.join("bin/host.exe"), b"host").unwrap();
    fs::write(legacy_dir.join("broken.json"), "{ not-json").unwrap();

    let statuses = manager.legacy_extension_migrations(&application);
    let valid = statuses
        .iter()
        .find(|entry| entry.id == "dev.legacy.wizard")
        .expect("legacy descriptor listed");
    assert_eq!(valid.status, LegacyMigrationStatus::Pending);
    assert!(statuses.iter().any(|entry| {
        entry
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("invalid") || detail.contains("JSON"))
            || entry.id.contains("broken")
    }));
    let output = manager
        .migrate_legacy_extension(&application, "dev.legacy.wizard")
        .unwrap();
    assert!(output.join("keyide-plugin.json").is_file());
    assert!(output.join("MIGRATION_NOTES.md").is_file());
    let manifest = serde_json::from_str::<serde_json::Value>(
        &fs::read_to_string(output.join("keyide-plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["runtime"]["type"], "trusted_process");
    let statuses = manager.legacy_extension_migrations(&application);
    let migrated = statuses
        .iter()
        .find(|entry| entry.id == "dev.legacy.wizard")
        .unwrap();
    assert_eq!(migrated.status, LegacyMigrationStatus::Migrated);
    let audit = fs::read_to_string(manager.audit_log_path()).unwrap();
    assert!(audit.contains("legacy_plugin_migrated"), "{audit}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn storage_cleanup_and_audit_export_remove_stale_files() {
    let root = temp_root("storage-cleanup");
    let config = root.join("config");
    let application = Application::new(&config);
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let source = write_plugin_dir(&root.join("source"), &declarative_manifest("0.1.0"), &[]);
    let plan = manager.prepare_install(&application, &source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();

    let manager_root = config.join("plugin-manager");
    let staging = manager_root.join("packages/.staging-orphan");
    let orphan_cache = manager_root.join("cache/dev.orphan");
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join("file"), vec![0u8; 4096]).unwrap();
    fs::create_dir_all(&orphan_cache).unwrap();
    fs::write(orphan_cache.join("file"), vec![0u8; 4096]).unwrap();

    let data_file = manager_root.join("data/com.example.todo/state.bin");
    fs::create_dir_all(data_file.parent().unwrap()).unwrap();
    fs::write(&data_file, b"state").unwrap();
    manager.clear_plugin_data("com.example.todo").unwrap();
    assert!(!data_file.exists());

    let freed = manager.cleanup_storage().unwrap();
    assert!(freed > 0);
    assert!(!staging.exists());
    assert!(!orphan_cache.exists());
    let exported = manager.export_audit_log().unwrap();
    assert!(exported.is_file());
    let audit = fs::read_to_string(exported).unwrap();
    assert!(audit.contains("plugin_installed"), "{audit}");
    assert!(audit.contains("plugin_data_cleared"), "{audit}");
    assert!(audit.contains("storage_cleaned"), "{audit}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn wasm_secrets_permission_round_trips_through_worker_and_store() {
    use crate::credentials::CredentialStore;

    let root = temp_root("wasm-secrets");
    let config = root.join("config");
    let application = Application::new(&config);
    let store = std::sync::Arc::new(crate::credentials::MemoryCredentialStore::new());
    application.set_credential_store(store.clone());
    declare_extensions(&application);
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let manifest = json!({
        "manifestVersion": 1,
        "id": "com.example.secrets",
        "name": "Secrets Demo",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "wasm", "component": "plugin.wasm"},
        "permissions": [
            "commands",
            {"name": "secrets", "constraints": {"keys": ["api.token", "api.delete"]}}
        ],
        "activation": ["onCommand:analyzer.secrets"],
        "contributes": {
            "commands": [
                {"id": "analyzer.run", "title": "Run"},
                {"id": "analyzer.secrets", "title": "Secrets"}
            ]
        }
    })
    .to_string();
    let source = write_plugin_dir(
        &root.join("source"),
        &manifest,
        &[("plugin.wasm", &fixture_wasm())],
    );
    let plan = manager.prepare_install(&application, &source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();

    manager
        .set_plugin_secret(
            &application,
            "com.example.secrets",
            "api.token",
            "initial-token",
        )
        .unwrap();
    manager
        .set_plugin_secret(
            &application,
            "com.example.secrets",
            "api.delete",
            "to-delete",
        )
        .unwrap();
    assert!(
        manager
            .set_plugin_secret(
                &application,
                "com.example.secrets",
                "undeclared.key",
                "denied",
            )
            .is_err()
    );
    let keys = manager
        .plugin_secret_keys(&application, "com.example.secrets")
        .unwrap();
    assert!(keys.contains(&("api.token".to_string(), true)));
    assert!(keys.contains(&("api.delete".to_string(), true)));

    let output = manager
        .execute_command(
            &application,
            "com.example.secrets",
            "analyzer.secrets",
            None,
        )
        .unwrap();
    assert!(
        output.contains("read=ok:initial-token; write=ok:true; delete=ok:true"),
        "{output}"
    );
    assert_eq!(
        store
            .get("keyide.plugin.secret.com.example.secrets", "api.token")
            .unwrap()
            .as_deref(),
        Some("guest-written")
    );
    assert_eq!(
        store
            .get("keyide.plugin.secret.com.example.secrets", "api.delete")
            .unwrap(),
        None
    );
    assert!(
        manager
            .delete_plugin_secret(&application, "com.example.secrets", "api.token")
            .unwrap()
    );
    let keys = manager
        .plugin_secret_keys(&application, "com.example.secrets")
        .unwrap();
    assert!(keys.contains(&("api.token".to_string(), false)));
    let audit = fs::read_to_string(manager.audit_log_path()).unwrap();
    assert!(audit.contains("wasm_secret_read"), "{audit}");
    assert!(audit.contains("wasm_secret_set"), "{audit}");
    assert!(audit.contains("wasm_secret_deleted"), "{audit}");
    assert!(audit.contains("plugin_secret_set"), "{audit}");
    let _ = fs::remove_dir_all(&root);
}
