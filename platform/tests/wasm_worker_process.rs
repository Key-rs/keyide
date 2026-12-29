//! Wasm 工作进程隔离集成测试：通过真实 `keyide-plugin-worker` 子进程执行组件，
//! 验证宿主代理权限、fuel 限额、取消后的进程回收与重新拉起。

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use keyide_platform::Application;
use keyide_platform::extension_host::CanonicalPluginStatus;
use serde_json::json;

fn temp_root(tag: &str) -> std::path::PathBuf {
    let root =
        std::env::temp_dir().join(format!("keyide-worker-test-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn write_plugin(root: &Path) -> std::path::PathBuf {
    let source = root.join("source");
    fs::create_dir_all(&source).unwrap();
    let manifest = json!({
        "manifestVersion": 1,
        "id": "com.example.worker",
        "name": "Worker",
        "version": "1.0.0",
        "publisher": "Example",
        "apiVersion": 1,
        "runtime": {"type": "wasm", "component": "plugin.wasm"},
        "permissions": [
            "commands",
            {"name": "filesystem", "constraints": {"roots": ["workspace:src"], "read": true}}
        ],
        "activation": ["onCommand:analyzer.run"],
        "contributes": {
            "commands": [
                {"id": "analyzer.run", "title": "Run"},
                {"id": "analyzer.spin", "title": "Spin"},
                {"id": "analyzer.wait", "title": "Wait"}
            ]
        }
    })
    .to_string();
    fs::write(source.join("keyide-plugin.json"), manifest).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugin.wasm");
    fs::copy(fixture, source.join("plugin.wasm")).unwrap();
    source
}

#[test]
fn wasm_worker_process_executes_proxies_cancels_and_recovers() {
    // SAFETY: 集成测试文件仅包含此测试，进程内没有并发读取该环境变量。
    unsafe {
        std::env::set_var(
            "KEYIDE_PLUGIN_WORKER",
            env!("CARGO_BIN_EXE_keyide-plugin-worker"),
        );
        std::env::set_var("KEYIDE_WASM_WORKER_IDLE_MS", "400");
    }
    let root = temp_root("worker");
    let application = Application::new(root.join("config"));
    keyide_platform::commands::declare_extensions(&application).unwrap();
    let manager = application.canonical_plugins();
    manager.load_installed(&application);
    let source = write_plugin(&root);
    let plan = manager.prepare_install(&application, &source).unwrap();
    manager.install_confirmed(&application, &plan).unwrap();

    let project = root.join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src/allowed.txt"), "hello-worker").unwrap();
    fs::write(project.join("outside.txt"), "secret").unwrap();

    let output = manager
        .execute_command(
            &application,
            "com.example.worker",
            "analyzer.run",
            Some(&project),
        )
        .unwrap();
    assert!(output.contains("allowed=ok:hello-worker"), "{output}");
    assert!(output.contains("outside=err:permission denied"), "{output}");
    let summary = manager.summary(&application, "com.example.worker").unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Active);
    assert!(
        summary
            .logs
            .iter()
            .any(|log| log.message.contains("wasm worker process started")),
        "expected worker process marker in {:?}",
        summary.logs
    );
    let first_pid = manager
        .wasm_worker_pid("com.example.worker")
        .expect("worker pid should be visible");
    assert!(manager.plugin_log_path("com.example.worker").is_file());
    let exported_logs = manager.export_plugin_logs("com.example.worker").unwrap();
    assert!(exported_logs.is_file());
    let audit = std::fs::read_to_string(manager.audit_log_path()).unwrap();
    assert!(audit.contains("plugin_installed"), "{audit}");
    assert!(audit.contains("wasm_worker_started"), "{audit}");
    assert!(audit.contains("wasm_permission_denied"), "{audit}");

    #[cfg(windows)]
    {
        let status = std::process::Command::new("taskkill")
            .args(["/PID", &first_pid.to_string(), "/F"])
            .status()
            .unwrap();
        assert!(status.success(), "failed to terminate worker {first_pid}");
        let deadline = Instant::now() + Duration::from_secs(3);
        while manager.wasm_worker_pid("com.example.worker").is_some() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(manager.wasm_worker_pid("com.example.worker").is_none());
        let output = manager
            .execute_command(
                &application,
                "com.example.worker",
                "analyzer.run",
                Some(&project),
            )
            .unwrap();
        assert!(output.contains("allowed=ok:hello-worker"), "{output}");
        let second_pid = manager
            .wasm_worker_pid("com.example.worker")
            .expect("respawned worker pid");
        assert_ne!(first_pid, second_pid);
    }
    let _ = first_pid;

    let error = manager
        .execute_command(
            &application,
            "com.example.worker",
            "analyzer.spin",
            Some(&project),
        )
        .unwrap_err();
    assert!(error.contains("instruction budget"), "{error}");
    let summary = manager.summary(&application, "com.example.worker").unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Failed);

    let output = manager
        .execute_command(
            &application,
            "com.example.worker",
            "analyzer.run",
            Some(&project),
        )
        .unwrap();
    assert!(output.contains("allowed=ok:hello-worker"), "{output}");

    manager
        .spawn_command(
            &application,
            "com.example.worker",
            "analyzer.wait",
            Some(project.clone()),
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(60));
    assert!(manager.cancel_command("com.example.worker"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while manager.is_busy("com.example.worker") && Instant::now() < deadline {
        manager.poll_background(&application);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!manager.is_busy("com.example.worker"));
    let summary = manager.summary(&application, "com.example.worker").unwrap();
    assert_eq!(summary.status, CanonicalPluginStatus::Failed);
    assert!(
        summary
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains("cancelled")),
        "unexpected cancellation error: {:?}",
        summary.last_error
    );

    let output = manager
        .execute_command(
            &application,
            "com.example.worker",
            "analyzer.run",
            Some(&project),
        )
        .unwrap();
    assert!(output.contains("allowed=ok:hello-worker"), "{output}");
    let audit = std::fs::read_to_string(manager.audit_log_path()).unwrap();
    assert!(audit.contains("wasm_cancelled"), "{audit}");

    // 空闲超时回收：400ms 无任务后工作进程应退出，下一条命令重新拉起。
    std::thread::sleep(Duration::from_millis(650));
    assert!(
        manager.wasm_worker_pid("com.example.worker").is_none(),
        "idle worker should be reaped"
    );
    let output = manager
        .execute_command(
            &application,
            "com.example.worker",
            "analyzer.run",
            Some(&project),
        )
        .unwrap();
    assert!(output.contains("allowed=ok:hello-worker"), "{output}");

    let cleared = application
        .canonical_plugins()
        .clear_plugin_data("com.example.worker");
    assert!(cleared.is_ok());
    let _ = fs::remove_dir_all(&root);
}
