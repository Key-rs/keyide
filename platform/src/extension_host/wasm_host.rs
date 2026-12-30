//! Wasm component 插件宿主：fuel/内存限额、能力权限代理、真实文件读取与网络访问。
//!
//! 组件接口见 `platform/wit/plugin.wit`。组件只能通过宿主 import 访问外部世界；
//! 所有请求在这里按规范清单权限逐项裁决，未声明或超出约束直接返回 `permission denied`。

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Component as PathComponent, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

use keyide_plugin_api::{
    PermissionConstraints, PermissionName, PluginManifest, PluginPermission, PluginRuntime,
};
use wasmtime::component::{Component as WasmComponent, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

#[cfg(test)]
use crate::application::Application;
use crate::credentials::CredentialStore;

wasmtime::component::bindgen!({
    path: "wit",
    world: "plugin",
});

const MAX_FUEL: u64 = 1_500_000;
const MEMORY_LIMIT_BYTES: usize = 64 * 1024 * 1024;
const MAX_READ_BYTES: u64 = 1024 * 1024;
const MAX_HTTP_BYTES: u64 = 512 * 1024;
const MAX_LOG_MESSAGE: usize = 4096;
const MAX_EXECUTION_LOGS: usize = 512;

/// 一条插件运行日志。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WasmLogEntry {
    pub level: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct WasmExecution {
    pub result: Result<String, String>,
    pub logs: Vec<WasmLogEntry>,
    pub fuel_consumed: Option<u64>,
}

/// 宿主能力桥：直接执行时由 `DirectHostBridge` 做权限检查，工作进程里由代理桥接回父进程。
pub(crate) trait WasmHostBridge: Send {
    fn log(&mut self, level: &str, message: &str);
    fn read_file(&mut self, path: &str) -> Result<String, String>;
    fn http_get(&mut self, url: &str) -> Result<String, String>;
    fn get_secret(&mut self, key: &str) -> Result<Option<String>, String>;
    fn set_secret(&mut self, key: &str, value: &str) -> Result<bool, String>;
    fn delete_secret(&mut self, key: &str) -> Result<bool, String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostBridgeSurface {
    Wasm,
    SandboxedProcess,
}

impl HostBridgeSurface {
    fn audit_prefix(self) -> &'static str {
        match self {
            Self::Wasm => "wasm",
            Self::SandboxedProcess => "sandbox",
        }
    }
}

#[derive(Clone)]
pub(crate) struct DirectHostBridge {
    manifest: PluginManifest,
    project_root: Option<PathBuf>,
    plugin_id: Option<String>,
    audit_path: Option<PathBuf>,
    credential_store: Option<Arc<dyn CredentialStore>>,
    surface: HostBridgeSurface,
}

impl DirectHostBridge {
    pub(crate) fn new(manifest: PluginManifest, project_root: Option<PathBuf>) -> Self {
        Self {
            manifest,
            project_root,
            plugin_id: None,
            audit_path: None,
            credential_store: None,
            surface: HostBridgeSurface::Wasm,
        }
    }

    pub(crate) fn for_sandboxed_process(mut self) -> Self {
        self.surface = HostBridgeSurface::SandboxedProcess;
        self
    }

    pub(crate) fn with_credentials(mut self, store: Option<Arc<dyn CredentialStore>>) -> Self {
        self.credential_store = store;
        self
    }

    pub(crate) fn with_audit(mut self, plugin_id: String, audit_path: Option<PathBuf>) -> Self {
        self.plugin_id = Some(plugin_id);
        self.audit_path = audit_path;
        self
    }

    fn allows_secret(&self, key: &str) -> bool {
        self.permissions(PermissionName::Secrets)
            .filter_map(|permission| permission.constraints.as_ref())
            .filter_map(|constraints| constraints.keys.as_deref())
            .flatten()
            .any(|allowed| allowed == key)
    }

    fn check_secret(&self, key: &str) -> Result<(), String> {
        if !self.allows_secret(key) {
            return Err(
                self.permission_denied(format!("permission denied: secret `{key}` is not granted"))
            );
        }
        Ok(())
    }

    fn secret_service(&self) -> String {
        format!(
            "keyide.plugin.secret.{}",
            self.plugin_id
                .as_deref()
                .unwrap_or(self.manifest.id.as_str())
        )
    }

    fn credential_store(&self) -> Result<&Arc<dyn CredentialStore>, String> {
        self.credential_store
            .as_ref()
            .ok_or_else(|| "credential store unavailable".to_string())
    }

    fn audit_secret(&self, action: &str, key: &str) {
        if let (Some(path), Some(plugin_id)) = (&self.audit_path, &self.plugin_id) {
            let event = format!("{}_secret_{action}", self.surface.audit_prefix());
            crate::extension_host::plugin_audit::append_audit(
                path,
                &event,
                Some(plugin_id),
                &format!("key={key}"),
            );
        }
    }

    pub(crate) fn get_secret(&self, key: &str) -> Result<Option<String>, String> {
        self.check_secret(key)?;
        let store = self.credential_store()?;
        let value = store
            .get(&self.secret_service(), key)
            .map_err(|error| format!("读取 secret 失败: {error}"))?;
        self.audit_secret("read", key);
        Ok(value)
    }

    pub(crate) fn set_secret(&self, key: &str, value: &str) -> Result<bool, String> {
        self.check_secret(key)?;
        if value.len() > 16 * 1024 {
            return Err("secret value exceeds 16 KiB".to_string());
        }
        let store = self.credential_store()?;
        store
            .set(&self.secret_service(), key, value)
            .map_err(|error| format!("写入 secret 失败: {error}"))?;
        self.audit_secret("set", key);
        Ok(true)
    }

    pub(crate) fn delete_secret(&self, key: &str) -> Result<bool, String> {
        self.check_secret(key)?;
        let store = self.credential_store()?;
        let removed = store
            .delete(&self.secret_service(), key)
            .map_err(|error| format!("删除 secret 失败: {error}"))?;
        self.audit_secret("deleted", key);
        Ok(removed)
    }

    fn permission_denied(&self, message: impl Into<String>) -> String {
        let message = message.into();
        if let (Some(path), Some(plugin_id)) = (&self.audit_path, &self.plugin_id) {
            let event = format!("{}_permission_denied", self.surface.audit_prefix());
            crate::extension_host::plugin_audit::append_audit(
                path,
                &event,
                Some(plugin_id),
                &message,
            );
        }
        message
    }

    fn permissions(&self, name: PermissionName) -> impl Iterator<Item = &PluginPermission> {
        self.manifest
            .permissions
            .iter()
            .filter(move |permission| permission.name == name)
    }

    fn fs_grants(&self) -> Vec<&PermissionConstraints> {
        self.permissions(PermissionName::Filesystem)
            .filter_map(|permission| permission.constraints.as_ref())
            .collect()
    }

    pub(crate) fn read_workspace_file(&self, requested: &str) -> Result<String, String> {
        if self
            .permissions(PermissionName::Filesystem)
            .next()
            .is_none()
        {
            return Err(self.permission_denied("permission denied: filesystem"));
        }
        let Some(project_root) = &self.project_root else {
            return Err("no project is open".to_string());
        };
        let relative = safe_relative_path(requested)?;
        let candidate = project_root.join(&relative);
        let candidate_meta = std::fs::metadata(&candidate)
            .map_err(|error| format!("cannot read `{requested}`: {error}"))?;
        if !candidate_meta.is_file() {
            return Err(format!("`{requested}` is not a regular file"));
        }
        if candidate_meta.len() > MAX_READ_BYTES {
            return Err(format!(
                "`{requested}` is {} bytes (limit {MAX_READ_BYTES})",
                candidate_meta.len()
            ));
        }
        let canonical_candidate = candidate
            .canonicalize()
            .map_err(|error| format!("cannot resolve `{requested}`: {error}"))?;
        let canonical_meta = std::fs::metadata(&canonical_candidate)
            .map_err(|error| format!("cannot read `{requested}`: {error}"))?;
        if !canonical_meta.is_file() || canonical_meta.len() > MAX_READ_BYTES {
            return Err(format!(
                "`{requested}` is too large (limit {MAX_READ_BYTES})"
            ));
        }
        let mut allowed = false;
        for constraints in self.fs_grants() {
            if constraints.read != Some(true) {
                continue;
            }
            for root in constraints.roots.as_deref().unwrap_or(&[]) {
                let base = resolve_workspace_root(project_root, root)?;
                let Ok(canonical_base) = base.canonicalize() else {
                    continue;
                };
                if canonical_candidate.starts_with(&canonical_base) {
                    allowed = true;
                    break;
                }
            }
            if allowed {
                break;
            }
        }
        if !allowed {
            return Err(self.permission_denied(format!(
                "permission denied: filesystem path `{requested}` is outside granted roots"
            )));
        }
        let bytes = std::fs::read(&canonical_candidate)
            .map_err(|error| format!("cannot read `{requested}`: {error}"))?;
        String::from_utf8(bytes).map_err(|_| format!("`{requested}` is not UTF-8"))
    }

    pub(crate) fn fetch_url(&self, raw_url: &str) -> Result<String, String> {
        if self.permissions(PermissionName::Network).next().is_none() {
            return Err(self.permission_denied("permission denied: network"));
        }
        let url = url::Url::parse(raw_url).map_err(|error| format!("invalid URL: {error}"))?;
        if self.surface == HostBridgeSurface::SandboxedProcess && url.scheme() != "https" {
            return Err(self
                .permission_denied("permission denied: sandboxed_process only allows https GET"));
        }
        if !matches!(url.scheme(), "http" | "https") {
            return Err("only http and https URLs are allowed".to_string());
        }
        let Some(host) = url.host_str() else {
            return Err("URL has no host".to_string());
        };
        let allowed = self
            .permissions(PermissionName::Network)
            .filter_map(|permission| permission.constraints.as_ref())
            .filter_map(|constraints| constraints.hosts.as_deref())
            .flatten()
            .any(|pattern| host_matches(pattern, host));
        if !allowed {
            return Err(self.permission_denied(format!(
                "permission denied: network host `{host}` is not granted"
            )));
        }
        let response = http_agent()
            .get(url.as_str())
            .call()
            .map_err(|error| format!("HTTP request failed: {error}"))?;
        let mut response = response;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_HTTP_BYTES)
            .read_to_vec()
            .map_err(|error| format!("failed to read response: {error}"))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

impl WasmHostBridge for DirectHostBridge {
    fn log(&mut self, _level: &str, _message: &str) {}

    fn read_file(&mut self, path: &str) -> Result<String, String> {
        self.read_workspace_file(path)
    }

    fn http_get(&mut self, url: &str) -> Result<String, String> {
        self.fetch_url(url)
    }

    fn get_secret(&mut self, key: &str) -> Result<Option<String>, String> {
        DirectHostBridge::get_secret(self, key)
    }

    fn set_secret(&mut self, key: &str, value: &str) -> Result<bool, String> {
        DirectHostBridge::set_secret(self, key, value)
    }

    fn delete_secret(&mut self, key: &str) -> Result<bool, String> {
        DirectHostBridge::delete_secret(self, key)
    }
}

struct HostState {
    bridge: Box<dyn WasmHostBridge>,
    logs: Vec<WasmLogEntry>,
    limits: StoreLimits,
    wasi: WasiCtx,
    table: ResourceTable,
}

impl WasiView for HostState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

fn http_agent() -> &'static ureq::Agent {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .max_redirects(0)
            .user_agent("KeyIDE-plugin-host/1.0")
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .build();
        ureq::Agent::new_with_config(config)
    });
    &AGENT
}

fn host_matches(pattern: &str, host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let pattern = pattern.to_ascii_lowercase();
    if let Some(suffix) = pattern.strip_prefix("*.") {
        host == suffix || host.ends_with(&format!(".{suffix}"))
    } else {
        host == pattern
    }
}

fn safe_relative_path(raw: &str) -> Result<PathBuf, String> {
    if raw.trim().is_empty() {
        return Err("path is empty".to_string());
    }
    let path = Path::new(raw);
    if path.is_absolute() || raw.contains(':') || raw.contains('\0') {
        return Err("only workspace-relative paths are allowed".to_string());
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            PathComponent::Normal(part) => clean.push(part),
            PathComponent::CurDir => {}
            PathComponent::ParentDir | PathComponent::RootDir | PathComponent::Prefix(_) => {
                return Err("path cannot contain `..` or absolute components".to_string());
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("path is empty".to_string());
    }
    Ok(clean)
}

fn resolve_workspace_root(project_root: &Path, root: &str) -> Result<PathBuf, String> {
    if root == "workspace" {
        return Ok(project_root.to_path_buf());
    }
    let Some(relative) = root.strip_prefix("workspace:") else {
        return Err(format!("invalid workspace root `{root}`"));
    };
    let relative = safe_relative_path(relative)?;
    Ok(project_root.join(relative))
}

fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut config = Config::new();
        config.consume_fuel(true);
        config.epoch_interruption(true);
        Engine::new(&config).expect("Wasmtime engine configuration must be valid")
    })
}

fn ensure_epoch_ticker() {
    static TICKER: OnceLock<()> = OnceLock::new();
    TICKER.get_or_init(|| {
        let engine = engine();
        let _ = std::thread::Builder::new()
            .name("keyide-wasm-epoch".to_string())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(5));
                    engine.increment_epoch();
                }
            });
    });
}

#[cfg(test)]
fn forward_logs(application: &Application, manifest: &PluginManifest, logs: &[WasmLogEntry]) {
    for entry in logs {
        let message = format!("[{}] {}", manifest.id, entry.message);
        match entry.level.as_str() {
            "error" => {
                let _ = application.logs().error("plugin", message);
            }
            "warn" | "warning" => {
                let _ = application.logs().warn("plugin", message);
            }
            "debug" | "trace" => {
                let _ = application.logs().debug("plugin", message);
            }
            _ => {
                let _ = application.logs().info("plugin", message);
            }
        }
    }
}

impl keyide::plugin::host::Host for HostState {
    fn log(&mut self, level: String, message: String) {
        let message: String = message.chars().take(MAX_LOG_MESSAGE).collect();
        let level = level.trim().to_ascii_lowercase();
        self.bridge.log(&level, &message);
        if self.logs.len() < MAX_EXECUTION_LOGS {
            self.logs.push(WasmLogEntry { level, message });
        }
    }

    fn read_file(&mut self, path: String) -> Result<String, String> {
        self.bridge.read_file(&path)
    }

    fn http_get(&mut self, url: String) -> Result<String, String> {
        self.bridge.http_get(&url)
    }

    fn get_secret(&mut self, key: String) -> Result<Option<String>, String> {
        self.bridge.get_secret(&key)
    }

    fn set_secret(&mut self, key: String, value: String) -> Result<bool, String> {
        self.bridge.set_secret(&key, &value)
    }

    fn delete_secret(&mut self, key: String) -> Result<bool, String> {
        self.bridge.delete_secret(&key)
    }
}

static COMPILED_COMPONENTS: LazyLock<Mutex<HashMap<(usize, u64), WasmComponent>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn compiled_component(path: &Path) -> Result<WasmComponent, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("cannot read component {}: {error}", path.display()))?;
    if metadata.len() > keyide_plugin_api::MAX_PACKAGE_FILE_BYTES {
        return Err(format!(
            "component is {} bytes (limit {})",
            metadata.len(),
            keyide_plugin_api::MAX_PACKAGE_FILE_BYTES
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|error| format!("cannot read component {}: {error}", path.display()))?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    let key = (bytes.len(), hasher.finish());
    if let Some(component) = COMPILED_COMPONENTS
        .lock()
        .ok()
        .and_then(|cache| cache.get(&key).cloned())
    {
        return Ok(component);
    }
    let component = WasmComponent::new(engine(), &bytes)
        .map_err(|error| format!("invalid Wasm component: {error}"))?;
    if let Ok(mut cache) = COMPILED_COMPONENTS.lock() {
        if cache.len() >= 32 {
            cache.clear();
        }
        cache.insert(key, component.clone());
    }
    Ok(component)
}

/// 启动激活时校验组件可加载（不执行导出函数）。
pub fn validate_component(manifest: &PluginManifest, package_root: &Path) -> Result<(), String> {
    let path = component_path(manifest, package_root)?;
    compiled_component(&path).map(|_| ())
}

/// 执行一次组件导出的 `run(command)`，并把插件日志转发到应用日志（测试与直接 API 使用）。
#[cfg(test)]
pub(crate) fn execute_component(
    application: &Application,
    manifest: &PluginManifest,
    package_root: &Path,
    project_root: Option<&Path>,
    command: &str,
) -> Result<WasmExecution, String> {
    let execution = execute_component_cancellable(
        manifest,
        package_root,
        project_root,
        command,
        Arc::new(AtomicBool::new(false)),
    )?;
    forward_logs(application, manifest, &execution.logs);
    Ok(execution)
}

pub(crate) fn component_path(
    manifest: &PluginManifest,
    package_root: &Path,
) -> Result<PathBuf, String> {
    let PluginRuntime::Wasm { component } = &manifest.runtime else {
        return Err("manifest runtime is not wasm".to_string());
    };
    Ok(package_root.join(component.trim_start_matches("./").replace('\\', "/")))
}

/// 在独立工作线程中执行的纯组件调用：不持有 `Application`，支持取消标志。
/// 取消标志由 epoch 回调在指令边界检查，循环调用宿主或纯计算均可中断。
#[cfg(test)]
pub(crate) fn execute_component_cancellable(
    manifest: &PluginManifest,
    package_root: &Path,
    project_root: Option<&Path>,
    command: &str,
    cancel: Arc<AtomicBool>,
) -> Result<WasmExecution, String> {
    execute_component_cancellable_with_store(
        manifest,
        package_root,
        project_root,
        command,
        cancel,
        None,
    )
}

pub(crate) fn execute_component_cancellable_with_store(
    manifest: &PluginManifest,
    package_root: &Path,
    project_root: Option<&Path>,
    command: &str,
    cancel: Arc<AtomicBool>,
    credential_store: Option<Arc<dyn CredentialStore>>,
) -> Result<WasmExecution, String> {
    let component_path = component_path(manifest, package_root)?;
    let bridge = Box::new(
        DirectHostBridge::new(manifest.clone(), project_root.map(Path::to_path_buf))
            .with_credentials(credential_store),
    );
    execute_component_with_bridge(&component_path, command, bridge, cancel)
}

/// 用给定的宿主桥执行组件；工作进程传入代理桥，把宿主调用交回父进程裁决。
pub(crate) fn execute_component_with_bridge(
    component_path: &Path,
    command: &str,
    bridge: Box<dyn WasmHostBridge>,
    cancel: Arc<AtomicBool>,
) -> Result<WasmExecution, String> {
    if cancel.load(Ordering::SeqCst) {
        return Ok(WasmExecution {
            result: Err("wasm execution cancelled".to_string()),
            logs: Vec::new(),
            fuel_consumed: None,
        });
    }
    ensure_epoch_ticker();
    let engine = engine();
    let component = compiled_component(component_path)?;
    let mut linker: Linker<HostState> = Linker::new(engine);
    Plugin::add_to_linker::<_, wasmtime::component::HasSelf<_>>(&mut linker, |state| state)
        .map_err(|error| format!("failed to configure host imports: {error}"))?;
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker)
        .map_err(|error| format!("failed to configure minimal WASI imports: {error}"))?;
    let mut store = Store::new(
        engine,
        HostState {
            bridge,
            logs: Vec::new(),
            limits: StoreLimitsBuilder::new()
                .memory_size(MEMORY_LIMIT_BYTES)
                .instances(8)
                .build(),
            wasi: WasiCtxBuilder::new().build(),
            table: ResourceTable::new(),
        },
    );
    store.limiter(|state| &mut state.limits);
    store
        .set_fuel(MAX_FUEL)
        .map_err(|error| format!("failed to configure fuel: {error}"))?;
    let callback_cancel = cancel.clone();
    store.epoch_deadline_callback(move |_| {
        if callback_cancel.load(Ordering::SeqCst) {
            Err(wasmtime::Error::msg("wasm execution cancelled"))
        } else {
            Ok(UpdateDeadline::Continue(1))
        }
    });
    store.set_epoch_deadline(1);
    let bindings = Plugin::instantiate(&mut store, &component, &linker)
        .map_err(|error| format!("failed to instantiate Wasm plugin: {error}"))?;
    let result = match bindings.call_run(&mut store, command) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(format!("plugin error: {error}")),
        Err(error) => {
            let message = if cancel.load(Ordering::SeqCst)
                || error.to_string().contains("wasm execution cancelled")
            {
                "wasm execution cancelled".to_string()
            } else if error.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
                "wasm execution exceeded the instruction budget".to_string()
            } else {
                format!("wasm trap: {error}")
            };
            Err(message)
        }
    };
    let fuel_consumed = store
        .get_fuel()
        .ok()
        .map(|remaining| MAX_FUEL.saturating_sub(remaining));
    Ok(WasmExecution {
        result,
        logs: store.data().logs.clone(),
        fuel_consumed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(test)]
    use crate::application::Application;
    use keyide_plugin_api::parse_manifest;

    const MANIFEST: &str = r#"{
      "manifestVersion": 1,
      "id": "com.example.analyzer",
      "name": "Example Analyzer",
      "version": "0.1.0",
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
        "commands": [{"id": "analyzer.run", "title": "Run"}],
        "settings": [{"key": "analyzer.enabled", "title": "Enabled", "kind": {"type": "boolean"}, "default": true}],
        "languages": [{"id": "example-analyzer", "name": "Example", "extensions": ["exl"], "fileTypeIds": ["example.file"]}],
        "fileTypes": [{"id": "example.file", "name": "Example File", "extensions": ["exl"]}]
      }
    }"#;

    #[test]
    fn component_reads_allowed_file_denies_outside_and_network_and_stops_spin() {
        let base = tempfile::tempdir().unwrap();
        let config = base.path().join("config");
        let application = Application::new(&config);
        let package = base.path().join("package");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("keyide-plugin.json"), MANIFEST).unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugin.wasm"),
            package.join("plugin.wasm"),
        )
        .unwrap();
        let project = base.path().join("project");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("src/allowed.txt"), "hello").unwrap();
        std::fs::write(project.join("outside.txt"), "secret").unwrap();
        let manifest = parse_manifest(MANIFEST).unwrap();

        let execution = execute_component(
            &application,
            &manifest,
            &package,
            Some(&project),
            "analyzer.run",
        )
        .unwrap();
        let output = execution.result.unwrap();
        assert!(output.contains("allowed=ok:hello"), "{output}");
        assert!(output.contains("outside=err:permission denied"), "{output}");
        assert!(output.contains("net=err:permission denied"), "{output}");
        assert!(
            execution
                .logs
                .iter()
                .any(|log| log.message.contains("allowed=ok:hello"))
        );

        let started = std::time::Instant::now();
        let failure =
            execute_component(&application, &manifest, &package, Some(&project), "x.spin").unwrap();
        assert!(failure.result.is_err());
        assert!(
            failure.result.unwrap_err().contains("instruction budget"),
            "unexpected trap"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
