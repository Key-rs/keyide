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
