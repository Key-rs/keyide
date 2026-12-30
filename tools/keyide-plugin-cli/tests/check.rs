use std::path::{Path, PathBuf};
use std::process::Command;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "keyide-plugin-cli-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&path).expect("create temporary directory");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn run(args: &[&std::ffi::OsStr]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_keyide-plugin"))
        .args(args)
        .output()
        .expect("run keyide-plugin")
}

fn run_str(args: &[&str]) -> std::process::Output {
    let args: Vec<&std::ffi::OsStr> = args.iter().map(|arg| arg.as_ref()).collect();
    run(&args)
}

#[test]
fn examples_validate_and_print_summary() {
    let examples = root().join("docs/plugins/examples");
    let paths = [
        examples.join("declarative-todo.json"),
        examples.join("wasm-analyzer.json"),
        examples.join("trusted-process.json"),
        examples.join("sandboxed-process.json"),
        examples.join("sandboxed-process-capabilities.json"),
    ];
    let args: Vec<&std::ffi::OsStr> = std::iter::once(std::ffi::OsStr::new("validate"))
        .chain(paths.iter().map(|path| path.as_os_str()))
        .collect();
    let output = run(&args);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("OK "))
            .count(),
        5,
        "{stdout}"
    );
    assert!(
        stdout.contains("OK com.example.todo 0.1.0 [declarative] api=1 manifest=1"),
        "{stdout}"
    );
    assert!(stdout.contains("OK com.example.analyzer 1.2.0-beta.1 [wasm]"));
    assert!(stdout.contains("OK com.example.gitstatus 0.3.0 [trusted_process]"));
    assert!(stdout.contains("OK com.example.sandboxed 1.0.0 [sandboxed_process]"));
    assert!(stdout.contains("OK com.example.sandboxbroker 1.0.0 [sandboxed_process]"));

    let legacy = run(&[examples.join("declarative-todo.json").as_os_str()]);
    assert!(legacy.status.success());
}

#[test]
fn directory_resolves_manifest_file_name() {
    let dir = TempDir::new("directory");
    let example = root().join("docs/plugins/examples/declarative-todo.json");
    std::fs::copy(example, dir.path().join("keyide-plugin.json")).unwrap();
    let output = run_str(&["validate", dir.path().to_str().unwrap()]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("OK com.example.todo"));
}

#[test]
fn invalid_manifest_reports_field_and_fails() {
    let dir = TempDir::new("invalid");
    let manifest = dir.path().join("bad.json");
    std::fs::write(
        &manifest,
        r#"{
          "manifestVersion": 1,
          "id": "com.example.bad",
          "name": "Bad",
          "version": "1.0.0",
          "publisher": "Example",
          "apiVersion": 1,
          "runtime": {"type": "declarative"},
          "contributes": {"commands": [{"id": "bad.run", "title": "Run"}]}
        }"#,
    )
    .unwrap();
    let output = run_str(&["validate", manifest.to_str().unwrap()]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("contributes.commands[0]"), "{stderr}");
    assert!(stderr.contains("commands"), "{stderr}");
}

#[test]
fn missing_manifest_and_bad_usage_fail() {
    let dir = TempDir::new("missing");
    let output = run_str(&["validate", dir.path().to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("keyide-plugin.json"));

    let output = run(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Usage:"));
}

#[test]
fn pack_and_validate_declarative_package() {
    let dir = TempDir::new("pack");
    let plugin = dir.path().join("plugin");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::copy(
        root().join("docs/plugins/examples/declarative-todo.json"),
        plugin.join("keyide-plugin.json"),
    )
    .unwrap();
    std::fs::write(plugin.join("README.md"), "# Todo\n").unwrap();
    let package = dir.path().join("todo.keyplugin");

    let output = run_str(&[
        "pack",
        plugin.to_str().unwrap(),
        "-o",
        package.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Packed com.example.todo 0.1.0"));
    assert!(package.is_file());

    let archive = std::fs::File::open(&package).unwrap();
    let mut archive = zip::ZipArchive::new(archive).unwrap();
    assert_eq!(archive.len(), 2);
    archive
        .by_name("keyide-plugin.json")
        .expect("manifest in package");

    let output = run_str(&["validate", package.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("OK com.example.todo"));
}

#[test]
fn pack_rejects_missing_wasm_component() {
    let dir = TempDir::new("wasm");
    let plugin = dir.path().join("plugin");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::copy(
        root().join("docs/plugins/examples/wasm-analyzer.json"),
        plugin.join("keyide-plugin.json"),
    )
    .unwrap();
    let output = run_str(&[
        "pack",
        plugin.to_str().unwrap(),
        "-o",
        dir.path().join("bad.keyplugin").to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("plugin.wasm"), "{stderr}");
    assert!(!dir.path().join("bad.keyplugin").exists());
}

#[test]
fn scaffold_then_validate_and_pack() {
    let dir = TempDir::new("scaffold");
    let plugin = dir.path().join("demo");
    let output = run_str(&[
        "scaffold",
        plugin.to_str().unwrap(),
        "--id",
        "com.example.demo",
        "--name",
        "Demo",
        "--publisher",
        "Example",
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(plugin.join("keyide-plugin.json").is_file());
    assert!(plugin.join("README.md").is_file());

    let output = run_str(&["validate", plugin.to_str().unwrap()]);
    assert!(output.status.success());

    let package = dir.path().join("demo.keyplugin");
    let output = run_str(&[
        "pack",
        plugin.to_str().unwrap(),
        "-o",
        package.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = run_str(&["validate", package.to_str().unwrap()]);
    assert!(output.status.success());
}

#[test]
fn package_with_traversal_entry_is_rejected() {
    let dir = TempDir::new("unsafe");
    let package = dir.path().join("unsafe.keyplugin");
    let manifest =
        std::fs::read_to_string(root().join("docs/plugins/examples/declarative-todo.json"))
            .unwrap();
    let file = std::fs::File::create(&package).unwrap();
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    zip.start_file("keyide-plugin.json", options).unwrap();
    std::io::Write::write_all(&mut zip, manifest.as_bytes()).unwrap();
    zip.start_file("../escape.txt", options).unwrap();
    std::io::Write::write_all(&mut zip, b"escape").unwrap();
    zip.finish().unwrap();

    let output = run_str(&["validate", package.to_str().unwrap()]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(".."), "{stderr}");
}

#[test]
fn scaffold_wasm_writes_buildable_sdk_guest_sources() {
    let dir = TempDir::new("scaffold-wasm");
    let plugin = dir.path().join("demo-wasm");
    let output = run_str(&[
        "scaffold",
        plugin.to_str().unwrap(),
        "--id",
        "com.example.wasm-demo",
        "--name",
        "Wasm Demo",
        "--wasm",
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(plugin.join("keyide-plugin.json").is_file());
    let cargo = std::fs::read_to_string(plugin.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("keyide-plugin-sdk = { path = \"sdk\" }"),
        "{cargo}"
    );
    let guest = std::fs::read_to_string(plugin.join("src/lib.rs")).unwrap();
    assert!(guest.contains("impl sdk::Plugin for Component"), "{guest}");
    assert!(guest.contains("sdk::export_plugin!(Component);"), "{guest}");
    assert!(guest.contains("com.example.wasm-demo"), "{guest}");
    assert!(plugin.join("sdk/Cargo.toml").is_file());
    assert!(plugin.join("sdk/src/lib.rs").is_file());
    assert!(plugin.join("sdk/wit/plugin.wit").is_file());

    let output = run_str(&["validate", plugin.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Packing still requires the compiled component even though the guest project is present.
    let package = dir.path().join("demo-wasm.keyplugin");
    let output = run_str(&[
        "pack",
        plugin.to_str().unwrap(),
        "-o",
        package.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
}

#[test]
fn keygen_sign_verify_and_repo_commands_work() {
    let dir = TempDir::new("signing");
    let plugin = dir.path().join("plugin");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::copy(
        root().join("docs/plugins/examples/declarative-todo.json"),
        plugin.join("keyide-plugin.json"),
    )
    .unwrap();
    let package = dir.path().join("todo.keyplugin");
    let output = run_str(&[
        "pack",
        plugin.to_str().unwrap(),
        "-o",
        package.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let private = dir.path().join("private.key");
    let public = dir.path().join("public.key");
    let output = run_str(&[
        "keygen",
        "--private-out",
        private.to_str().unwrap(),
        "--public-out",
        public.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(private.is_file());
    assert!(public.is_file());

    let output = run_str(&[
        "sign",
        package.to_str().unwrap(),
        "--key-file",
        private.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let signature_path = dir.path().join("todo.keyplugin.sig");
    assert!(signature_path.is_file());
    let signature: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&signature_path).unwrap()).unwrap();
    assert_eq!(signature["pluginId"], "com.example.todo");
    assert_eq!(signature["version"], "0.1.0");
    assert_eq!(signature["publisher"], "Example");

    let output = run_str(&[
        "verify",
        package.to_str().unwrap(),
        "--public-key",
        public.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("OK com.example.todo 0.1.0"));

    // Tampering invalidates the signature.
    let mut bytes = std::fs::read(&package).unwrap();
    bytes.push(0);
    std::fs::write(&package, &bytes).unwrap();
    let output = run_str(&[
        "verify",
        package.to_str().unwrap(),
        "--public-key",
        public.to_str().unwrap(),
    ]);
    assert!(!output.status.success());

    // Recreate a valid package in a repository directory and build a signed index.
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let repo_package = repo.join("todo.keyplugin");
    let output = run_str(&[
        "pack",
        plugin.to_str().unwrap(),
        "-o",
        repo_package.to_str().unwrap(),
    ]);
    assert!(output.status.success());
    let index = repo.join("index.json");
    let output = run_str(&[
        "repo",
        repo.to_str().unwrap(),
        "-o",
        index.to_str().unwrap(),
        "--key-file",
        private.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(repo_package.with_file_name("todo.keyplugin.sig").is_file());
    let index_value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&index).unwrap()).unwrap();
    assert_eq!(index_value["schemaVersion"], 1);
    assert_eq!(index_value["entries"][0]["id"], "com.example.todo");
    assert_eq!(index_value["entries"][0]["package"], "todo.keyplugin");
    assert!(repo.join("index.json.sig").is_file());
}

#[test]
fn migrate_legacy_manifest_creates_valid_trusted_process_package() {
    let dir = TempDir::new("migrate");
    let legacy_dir = dir.path().join("legacy-plugin");
    std::fs::create_dir_all(legacy_dir.join("bin")).unwrap();
    std::fs::write(legacy_dir.join("bin/host.exe"), b"host").unwrap();
    std::fs::write(legacy_dir.join("bin/lsp.exe"), b"lsp").unwrap();
    std::fs::write(legacy_dir.join("bin/dap.exe"), b"dap").unwrap();
    let legacy = legacy_dir.join("plugin.json");
    std::fs::write(
        &legacy,
        r#"{
          "id": "dev.legacy.fixture",
          "name": "Legacy Fixture",
          "version": "1.2.3",
          "schema_version": 2,
          "api_version": 2,
          "description": "legacy test",
          "entry": {"program": "./bin/host.exe", "args": ["--stdio"], "env": {"MODE": "legacy"}},
          "permissions": [
            "command",
            {"permission": "language", "constraints": {"ids": ["legacy-lang"]}},
            {"permission": "debugAdapter"},
            {"permission": "fs", "constraints": {"roots": ["/workspace"], "read": true}},
            {"permission": "network.http", "constraints": {"hosts": ["api.example.com"]}}
          ],
          "contributes": {
            "commands": [{"id": "legacy.run", "text": "Run Legacy", "places": ["actionSearch"]}],
            "settings": [{"key": "legacy.enabled", "title": "Enabled", "kind": {"type": "boolean"}, "default": true}],
            "languages": [{
              "id": "legacy-lang",
              "name": "Legacy Lang",
              "file_types": ["leg"],
              "server": {"command": "./bin/lsp.exe", "args": ["--stdio"]}
            }],
            "fileTypes": [{"id": "legacy.file", "name": "Legacy File", "extensions": ["leg"]}],
            "debugAdapters": [{"id": "legacy-dap", "display_name": "Legacy DAP", "command": "./bin/dap.exe", "args": ["--dap"]}]
          },
          "activation": ["onStartup", "onCommand:legacy.run"]
        }"#,
    )
    .unwrap();
    let output_dir = dir.path().join("migrated");
    let output = run_str(&[
        "migrate",
        legacy.to_str().unwrap(),
        "-o",
        output_dir.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(output_dir.join("keyide-plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["manifestVersion"], 1);
    assert_eq!(manifest["id"], "dev.legacy.fixture");
    assert_eq!(manifest["runtime"]["type"], "trusted_process");
    assert_eq!(manifest["runtime"]["program"], "./bin/host.exe");
    assert_eq!(manifest["runtime"]["args"][0], "--stdio");
    assert_eq!(manifest["runtime"]["env"]["MODE"], "legacy");
    assert!(
        manifest["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|permission| permission["name"] == "process"
                && permission["constraints"]["program"] == "./bin/lsp.exe")
    );
    assert!(output_dir.join("bin/host.exe").is_file());
    assert!(output_dir.join("bin/lsp.exe").is_file());
    assert!(output_dir.join("bin/dap.exe").is_file());
    assert!(output_dir.join("MIGRATION_NOTES.md").is_file());
    let validated = run_str(&["validate", output_dir.to_str().unwrap()]);
    assert!(
        validated.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&validated.stderr)
    );
    // A second migrate into a non-empty directory is rejected.
    let repeated = run_str(&[
        "migrate",
        legacy.to_str().unwrap(),
        "-o",
        output_dir.to_str().unwrap(),
    ]);
    assert!(!repeated.status.success());
}

#[test]
fn migrate_rejects_network_permission_without_hosts() {
    let dir = TempDir::new("migrate-bad");
    let legacy = dir.path().join("plugin.json");
    std::fs::write(
        &legacy,
        r#"{
          "id": "dev.legacy.bad",
          "name": "Bad Legacy",
          "version": "1.0.0",
          "entry": {"program": "host-command"},
          "permissions": ["network.http"]
        }"#,
    )
    .unwrap();
    let output_dir = dir.path().join("migrated");
    let output = run_str(&[
        "migrate",
        legacy.to_str().unwrap(),
        "-o",
        output_dir.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("hosts"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn publish_packs_signs_and_updates_repository_index() {
    let dir = TempDir::new("publish");
    let plugin = dir.path().join("plugin");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::copy(
        root().join("docs/plugins/examples/declarative-todo.json"),
        plugin.join("keyide-plugin.json"),
    )
    .unwrap();
    let private = dir.path().join("private.key");
    let public = dir.path().join("public.key");
    let keygen = run_str(&[
        "keygen",
        "--private-out",
        private.to_str().unwrap(),
        "--public-out",
        public.to_str().unwrap(),
    ]);
    assert!(keygen.status.success());
    let repo = dir.path().join("repo");
    let publish = run_str(&[
        "publish",
        plugin.to_str().unwrap(),
        "--key-file",
        private.to_str().unwrap(),
        "--repository",
        repo.to_str().unwrap(),
    ]);
    assert!(
        publish.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&publish.stderr)
    );
    assert!(repo.join("com.example.todo-0.1.0.keyplugin").is_file());
    assert!(repo.join("index.json").is_file());
    assert!(repo.join("index.json.sig").is_file());
    let index: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(repo.join("index.json")).unwrap()).unwrap();
    assert_eq!(index["entries"][0]["id"], "com.example.todo");
    assert_eq!(index["entries"][0]["version"], "0.1.0");
    let verify = run_str(&[
        "verify",
        repo.join("com.example.todo-0.1.0.keyplugin")
            .to_str()
            .unwrap(),
        "--public-key",
        public.to_str().unwrap(),
    ]);
    assert!(
        verify.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&verify.stderr)
    );
}
