//! Phase 5 沙箱进程集成测试：真实 Windows AppContainer 子进程验证输出捕获、
//! 包目录只读执行、环境变量最小化与包外文件/子进程默认拒绝。

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use keyide_platform::Application;
use serde_json::json;

fn temp_root(tag: &str) -> std::path::PathBuf {
    let root =
        std::env::temp_dir().join(format!("keyide-sandbox-test-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn sandboxed_process_runs_in_appcontainer_with_denied_files_and_children() {
    let root = temp_root("run");
    let config = root.join("config");
    let application = Application::new(&config);
    keyide_platform::commands::declare_extensions(&application).unwrap();
    let manager = application.canonical_plugins();
    manager.load_installed(&application);

    let outside = root.join("workspace");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "secret-value").unwrap();
    let outside_write = outside.join("written.txt");
    let package_write = config.join("plugin-manager/packages/com.example.sandboxed/written.txt");

    let previous_secret = std::env::var_os("KEYIDE_PARENT_SECRET");
    // SAFETY: 测试进程内无并发读取该唯一测试变量；测试结束恢复原值。
    unsafe {
        std::env::set_var("KEYIDE_PARENT_SECRET", "parent-secret-value");
    }

    let source = root.join("source");
    fs::create_dir_all(&source).unwrap();
    let manifest = json!({
        "manifestVersion": 1,
        "id": "com.example.sandboxed",
        "name": "Sandboxed Demo",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {
            "type": "sandboxed_process",
            "program": "./host.exe",
            "args": [
                "--read", outside.join("secret.txt").to_string_lossy(),
                "--write", outside_write.to_string_lossy(),
                "--write", package_write.to_string_lossy(),
                "--child"
            ],
            "env": {"KEYIDE_SANDBOX_TEST": "visible"}
        },
        "permissions": [
            "commands",
            {"name": "process", "constraints": {"program": "./host.exe"}}
        ],
        "activation": ["onStartup"],
        "contributes": {"commands": [{"id": "sandbox.run", "title": "Run"}]}
    })
    .to_string();
    fs::write(source.join("keyide-plugin.json"), manifest).unwrap();
    let fixture = Path::new(env!("CARGO_BIN_EXE_keyide-sandbox-fixture"));
    fs::copy(fixture, source.join("host.exe")).unwrap();
    copy_msvc_runtime(&source);

    let plan = manager.prepare_install(&application, &source).unwrap();
    assert!(plan.is_sandboxed_process());
    let summary = manager.install_confirmed(&application, &plan).unwrap();
    assert_eq!(summary.runtime_kind(), "sandboxed_process");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut logs = Vec::new();
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        let summary = manager
            .summary(&application, "com.example.sandboxed")
            .unwrap();
        logs = summary
            .logs
            .iter()
            .map(|entry| entry.message.clone())
            .collect();
        if logs.iter().any(|line| line.contains("sandbox-ok"))
            && logs.iter().any(|line| line.contains("exited"))
        {
            break;
        }
    }
    let joined = logs.join("\n");
    assert!(joined.contains("sandbox-ok"), "{joined}");
    assert!(joined.contains("fixture-env=visible"), "{joined}");
    assert!(
        joined.contains("fixture-leak=\n")
            || joined.ends_with("fixture-leak=")
            || joined.contains("fixture-leak=\""),
        "{joined}"
    );
    assert!(!joined.contains("parent-secret-value"), "{joined}");
    assert!(
        joined.contains("read=err:"),
        "sandbox should deny outside read: {joined}"
    );
    assert_eq!(
        joined.matches("write=err:").count(),
        2,
        "sandbox should deny outside and package writes: {joined}"
    );
    assert!(
        !outside_write.exists(),
        "outside file should not be written"
    );
    assert!(
        !package_write.exists(),
        "package directory should be read-only"
    );
    assert!(
        joined.contains("child=err:"),
        "sandbox should deny child process: {joined}"
    );
    assert!(
        summary_has_audit(&manager, "sandboxed_process_started"),
        "audit log should record sandbox start"
    );
    let _ = fs::remove_dir_all(&root);
    // SAFETY: 恢复测试前环境变量值。
    unsafe {
        match previous_secret {
            Some(value) => std::env::set_var("KEYIDE_PARENT_SECRET", value),
            None => std::env::remove_var("KEYIDE_PARENT_SECRET"),
        }
    }
}

// AppContainer 进程在部分 Windows 上无法读取 System32 中缺少
// `ALL APPLICATION PACKAGES` ACE 的 MSVC 运行库 DLL；测试夹具连同这些 DLL 打包，
// 验证包内运行库可加载。真实插件应静态链接 CRT 或在包内携带运行库。
#[test]
fn sandboxed_process_brokers_granted_capabilities_and_denies_others() {
    use std::sync::Arc;

    use keyide_platform::MemoryCredentialStore;

    let root = temp_root("broker");
    let config = root.join("config");
    let application = Application::new(&config);
    let credentials = Arc::new(MemoryCredentialStore::new());
    application.set_credential_store(credentials.clone());
    keyide_platform::commands::declare_extensions(&application).unwrap();
    let manager = application.canonical_plugins();
    manager.load_installed(&application);

    let workspace = root.join("workspace");
    fs::create_dir_all(workspace.join("allowed")).unwrap();
    fs::write(workspace.join("allowed/inside.txt"), "inside-value").unwrap();
    fs::write(workspace.join("outside.txt"), "outside-value").unwrap();

    let source = root.join("source");
    fs::create_dir_all(&source).unwrap();
    let manifest = json!({
        "manifestVersion": 1,
        "id": "com.example.sandboxbroker",
        "name": "Sandbox Broker Demo",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {
            "type": "sandboxed_process",
            "program": "./host.exe",
            "args": [
                "--broker-read", "allowed/inside.txt",
                "--broker-read", "outside.txt",
                "--broker-http", "http://127.0.0.1:1/",
                "--broker-http", "https://denied.example/",
                "--broker-http", "https://127.0.0.1:1/",
                "--broker-secret-set", "token", "broker-secret-value",
                "--broker-secret-get", "token",
                "--broker-secret-get", "forbidden",
                "--broker-secret-delete", "token",
                "--broker-secret-get", "token"
            ]
        },
        "permissions": [
            "commands",
            {"name": "process", "constraints": {"program": "./host.exe"}},
            {"name": "filesystem", "constraints": {"roots": ["workspace:allowed"], "read": true}},
            {"name": "network", "constraints": {"hosts": ["127.0.0.1"]}},
            {"name": "secrets", "constraints": {"keys": ["token"]}}
        ],
        "activation": ["onCommand:sandbox.run"],
        "contributes": {"commands": [{"id": "sandbox.run", "title": "Run"}]}
    })
    .to_string();
    fs::write(source.join("keyide-plugin.json"), manifest).unwrap();
    fs::copy(
        Path::new(env!("CARGO_BIN_EXE_keyide-sandbox-fixture")),
        source.join("host.exe"),
    )
    .unwrap();
    copy_msvc_runtime(&source);

    let plan = manager.prepare_install(&application, &source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();
    assert!(
        manager
            .summary(&application, "com.example.sandboxbroker")
            .unwrap()
            .pid
            .is_none()
    );
    manager
        .execute_command(
            &application,
            "com.example.sandboxbroker",
            "sandbox.run",
            Some(&workspace),
        )
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut logs = Vec::new();
    let mut last_error = None;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        let summary = manager
            .summary(&application, "com.example.sandboxbroker")
            .unwrap();
        logs = summary
            .logs
            .iter()
            .map(|entry| entry.message.clone())
            .collect();
        last_error = summary.last_error.clone();
        let joined = logs.join("\n");
        if joined.contains("sandbox-ok") && joined.contains("sandboxed process exited") {
            break;
        }
    }
    let joined = logs.join("\n");
    assert!(
        joined.contains("sandbox-ok"),
        "{joined}\nlast_error={last_error:?}"
    );
    assert!(
        joined.contains("broker-read=ok:inside-value"),
        "allowed workspace read should return file contents: {joined}"
    );
    assert!(
        joined.contains("broker-read=err:permission-denied"),
        "outside workspace read should be denied: {joined}"
    );
    assert_eq!(
        joined.matches("broker-http=err:permission-denied").count(),
        2,
        "http scheme and unlisted host should be denied: {joined}"
    );
    assert!(
        joined.contains("broker-http=err:io"),
        "allowed host should reach network I/O and fail locally: {joined}"
    );
    assert!(
        joined.contains("broker-secret-set=ok:true"),
        "granted secret write should succeed: {joined}"
    );
    assert!(
        joined.contains("broker-secret-get=ok:broker-secret-value"),
        "granted secret read should return value: {joined}"
    );
    assert!(
        joined.contains("broker-secret-get=err:permission-denied"),
        "ungranted secret key should be denied: {joined}"
    );
    assert!(
        joined.contains("broker-secret-delete=ok:true"),
        "granted secret delete should succeed: {joined}"
    );
    assert!(
        joined.contains("broker-secret-get=ok:null"),
        "deleted secret should be absent: {joined}"
    );
    assert_eq!(
        fs::read_to_string(workspace.join("outside.txt")).unwrap(),
        "outside-value"
    );
    assert!(
        credentials.is_empty(),
        "fixture should delete the test secret"
    );

    let audit = fs::read_to_string(manager.audit_log_path()).unwrap();
    for event in [
        "sandbox_file_read",
        "sandbox_permission_denied",
        "sandbox_secret_set",
        "sandbox_secret_read",
        "sandbox_secret_deleted",
    ] {
        assert!(
            audit.contains(event),
            "missing audit event {event}: {audit}"
        );
    }
    assert!(
        !audit.contains("broker-secret-value"),
        "audit log must not contain secret values: {audit}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn stopping_sandboxed_processes_for_revoked_root_reclaims_broker() {
    let root = temp_root("revoke");
    let config = root.join("config");
    let application = Application::new(&config);
    keyide_platform::commands::declare_extensions(&application).unwrap();
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let workspace = root.join("workspace");
    fs::create_dir_all(&workspace).unwrap();

    let source = root.join("source");
    fs::create_dir_all(&source).unwrap();
    let manifest = json!({
        "manifestVersion": 1,
        "id": "com.example.sandboxrevoke",
        "name": "Sandbox Revoke Demo",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {
            "type": "sandboxed_process",
            "program": "./host.exe",
            "args": ["--sleep-ms", "10000"]
        },
        "permissions": [
            "commands",
            {"name": "process", "constraints": {"program": "./host.exe"}}
        ],
        "activation": ["onCommand:sandbox.revoke"],
        "contributes": {"commands": [{"id": "sandbox.revoke", "title": "Run"}]}
    })
    .to_string();
    fs::write(source.join("keyide-plugin.json"), manifest).unwrap();
    fs::copy(
        Path::new(env!("CARGO_BIN_EXE_keyide-sandbox-fixture")),
        source.join("host.exe"),
    )
    .unwrap();
    copy_msvc_runtime(&source);

    let plan = manager.prepare_install(&application, &source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();
    manager
        .execute_command(
            &application,
            "com.example.sandboxrevoke",
            "sandbox.revoke",
            Some(&workspace),
        )
        .unwrap();
    let summary = manager
        .summary(&application, "com.example.sandboxrevoke")
        .unwrap();
    assert!(summary.pid.is_some(), "sandbox process should be running");
    assert_eq!(
        manager.stop_sandboxed_processes_for_root(&application, &workspace),
        1
    );
    let summary = manager
        .summary(&application, "com.example.sandboxrevoke")
        .unwrap();
    assert!(
        summary.pid.is_none(),
        "revoked sandbox process should be stopped"
    );
    assert!(
        summary
            .logs
            .iter()
            .any(|entry| entry.message.contains("sandboxed process stopped")),
        "{:?}",
        summary.logs
    );
    let _ = fs::remove_dir_all(&root);
}

fn copy_msvc_runtime(destination: &Path) {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let system32 = Path::new(&system_root).join("System32");
    let Ok(entries) = fs::read_dir(system32) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_ascii_lowercase();
        let is_runtime = (lower.starts_with("vcruntime140") && lower.ends_with(".dll"))
            || (lower.starts_with("api-ms-win-crt-") && lower.ends_with(".dll"));
        if is_runtime {
            let _ = fs::copy(entry.path(), destination.join(name));
        }
    }
}

fn summary_has_audit(
    manager: &keyide_platform::extension_host::CanonicalPluginManager,
    fragment: &str,
) -> bool {
    std::fs::read_to_string(manager.audit_log_path())
        .map(|text| text.contains(fragment))
        .unwrap_or(false)
}
