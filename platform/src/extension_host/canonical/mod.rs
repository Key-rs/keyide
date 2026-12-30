//! 第三方规范插件管理器（Phase 1）：本地安装/卸载/升级、权限确认计划、贡献装配、
//! Wasm 组件与受信任进程生命周期、依赖诊断和日志。
//!
//! 与旧的 `ExtensionHostService`（JSON-RPC 进程兼容链路）并行存在；本模块只消费
//! `keyide-plugin-api` 的规范清单与 `.keyplugin` 包，使用统一的 `ContributionPipeline`
//! 装配贡献。

pub mod contributions;
mod integrity;
pub mod repository;
mod sandbox_broker;
mod sandboxed;
pub mod source;
#[cfg(test)]
mod tests;
pub mod trusted;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use keyide_base::atomic_file::atomic_write;
use keyide_plugin_api::{
    HOST_CONTRACT, MANIFEST_FILE_NAME, PermissionName, PluginManifest, PluginPermission,
    PluginRuntime, PluginVersion, check_compatibility, validate_manifest,
};
use keyide_plugin_signing::PackageSignature;
use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extension_host::canonical::contributions::build_contribution_batch;
use crate::extension_host::canonical::sandbox_broker::SandboxBroker;
use crate::extension_host::canonical::sandboxed::SandboxedProcessHandle;
use crate::extension_host::canonical::source::{extract_source, inspect_source};
use crate::extension_host::canonical::trusted::TrustedProcessHandle;
use crate::extension_host::contribution::ContributionReceipt;
use crate::extension_host::legacy::{
    LegacyExtensionMigration, LegacyMigrationStatus, legacy_manifest_dirs, scan_legacy_manifests,
};
use crate::extension_host::{plugin_audit, wasm_host, wasm_worker};
use crate::plugin::{CatalogDependency, CatalogDescriptor, PluginId, PluginOrigin};

const MANAGER_DIR: &str = "plugin-manager";
const PACKAGES_DIR: &str = "packages";
const DATA_DIR: &str = "data";
const CACHE_DIR: &str = "cache";
const STATE_FILE: &str = "state.json";
const TRUSTED_PUBLISHERS_FILE: &str = "trusted-publishers.json";
const REPOSITORIES_FILE: &str = "repositories.json";
const UPDATES_CACHE_FILE: &str = "updates.json";
const LOGS_DIR: &str = "logs";
const MIGRATIONS_DIR: &str = "migrations";
const EXPORTS_DIR: &str = "exports";
const STATE_VERSION: u32 = 2;
const MAX_LOG_ENTRIES: usize = 120;
const MAX_SUMMARY_LOGS: usize = 30;
const MAX_GLOBAL_WASM_EXECUTIONS: usize = 4;
const MAX_IDLE_WASM_WORKERS: usize = 8;
/// 官方插件市场发布者名称。
pub const OFFICIAL_MARKETPLACE_PUBLISHER: &str = "KeyIDE Marketplace";
/// 官方插件市场固定信任根公钥（对应私钥离线保存，不随仓库分发）。
pub const OFFICIAL_MARKETPLACE_PUBLIC_KEY: &str = "ydavnZuVlmsqiW1P28GKWQ1Y05Ynta4lh9CgtIkB/GI=";
/// 官方插件市场索引 URL（GitHub 仓库原始地址）。
pub const OFFICIAL_MARKETPLACE_REPOSITORY_URL: &str =
    "https://raw.githubusercontent.com/Key-rs/keyide-plugin-marketplace/main/index.json";
const DEFAULT_REPOSITORY_REFRESH_SECS: u64 = 900;
const MIN_REPOSITORY_REFRESH_SECS: u64 = 5;
const MAX_REPOSITORY_REFRESH_SECS: u64 = 86_400;

/// 默认周期刷新间隔（秒）；可由 `KEYIDE_PLUGIN_REFRESH_INTERVAL_SECS` 覆盖。
pub fn default_repository_refresh_interval() -> Duration {
    let seconds = std::env::var("KEYIDE_PLUGIN_REFRESH_INTERVAL_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|value| value.clamp(MIN_REPOSITORY_REFRESH_SECS, MAX_REPOSITORY_REFRESH_SECS))
        .unwrap_or(DEFAULT_REPOSITORY_REFRESH_SECS);
    Duration::from_secs(seconds)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanonicalPluginStatus {
    Inactive,
    Active,
    Stopped,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginLogEntry {
    pub level: String,
    pub message: String,
}

pub(crate) fn push_log_shared(logs: &Arc<Mutex<Vec<PluginLogEntry>>>, entry: PluginLogEntry) {
    if let Ok(mut logs) = logs.lock() {
        logs.push(entry);
        if logs.len() > MAX_LOG_ENTRIES {
            let overflow = logs.len() - MAX_LOG_ENTRIES;
            logs.drain(..overflow);
        }
    }
}

/// 安装前展示给用户的计划；确认前不写包和状态。
#[derive(Clone, Debug)]
pub struct InstallPlan {
    pub manifest: PluginManifest,
    pub source: PathBuf,
    pub is_upgrade: bool,
    pub previous_version: Option<String>,
    pub added_permissions: Vec<PluginPermission>,
    pub executables: Vec<String>,
    /// 已验证的包签名（目录源或未签名本地安装为 None）。
    pub signature: Option<PackageSignature>,
    /// 确认安装时必须匹配的包字节摘要（.keyplugin 源）。
    pub expected_package_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryUpdate {
    pub plugin_id: String,
    pub installed_version: String,
    pub available_version: String,
    #[serde(default)]
    pub source: String,
}

impl InstallPlan {
    pub fn is_trusted_process(&self) -> bool {
        matches!(self.manifest.runtime, PluginRuntime::TrustedProcess { .. })
    }

    pub fn is_sandboxed_process(&self) -> bool {
        matches!(
            self.manifest.runtime,
            PluginRuntime::SandboxedProcess { .. }
        )
    }

    pub fn requires_reconfirmation(&self) -> bool {
        self.is_upgrade && (!self.added_permissions.is_empty() || self.is_trusted_process())
    }
}

#[derive(Clone, Debug)]
pub struct CanonicalPluginSummary {
    pub manifest: PluginManifest,
    pub enabled: bool,
    pub status: CanonicalPluginStatus,
    pub last_error: Option<String>,
    pub logs: Vec<PluginLogEntry>,
    pub package_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub pid: Option<u32>,
    pub busy: bool,
}

impl CanonicalPluginSummary {
    pub fn runtime_kind(&self) -> &'static str {
        match &self.manifest.runtime {
            PluginRuntime::Declarative => "declarative",
            PluginRuntime::Wasm { .. } => "wasm",
            PluginRuntime::TrustedProcess { .. } => "trusted_process",
            PluginRuntime::SandboxedProcess { .. } => "sandboxed_process",
        }
    }
}

pub struct DependencyDiagnostic {
    pub plugin: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredPlugin {
    manifest: PluginManifest,
    granted_permissions: Vec<PluginPermission>,
    #[serde(default)]
    integrity: integrity::PackageIntegrity,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct StateFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    plugins: Vec<StoredPlugin>,
}

type WasmExecutionReceiver = Arc<Mutex<mpsc::Receiver<Result<wasm_host::WasmExecution, String>>>>;

struct PendingExecution {
    cancel: Arc<AtomicBool>,
    receiver: WasmExecutionReceiver,
}

enum ProcessHandle {
    Trusted(TrustedProcessHandle),
    Sandboxed(SandboxedProcessHandle),
}

impl ProcessHandle {
    fn pid(&self) -> u32 {
        match self {
            Self::Trusted(process) => process.pid,
            Self::Sandboxed(process) => process.pid,
        }
    }

    fn is_sandboxed(&self) -> bool {
        matches!(self, Self::Sandboxed(_))
    }

    fn try_wait(&mut self) -> Option<String> {
        match self {
            Self::Trusted(process) => process.try_wait(),
            Self::Sandboxed(process) => process.try_wait(),
        }
    }

    fn stop(&mut self) -> String {
        match self {
            Self::Trusted(process) => process.stop(),
            Self::Sandboxed(process) => process.stop(),
        }
    }

    fn sandboxed_project_root(&self) -> Option<&Path> {
        match self {
            Self::Trusted(_) => None,
            Self::Sandboxed(process) => process.project_root(),
        }
    }
}

struct RuntimeEntry {
    status: CanonicalPluginStatus,
    last_error: Option<String>,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
    process: Option<ProcessHandle>,
    worker: Option<wasm_worker::WasmWorkerHandle>,
    receipt: Option<ContributionReceipt>,
    pending: Option<PendingExecution>,
}

impl RuntimeEntry {
    fn new() -> Self {
        Self {
            status: CanonicalPluginStatus::Inactive,
            last_error: None,
            logs: Arc::new(Mutex::new(Vec::new())),
            process: None,
            worker: None,
            receipt: None,
            pending: None,
        }
    }
}

struct Inner {
    packages_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    state_path: PathBuf,
    trusted_publishers_path: PathBuf,
    trusted_publishers: BTreeMap<String, Vec<String>>,
    revoked_publishers: BTreeMap<String, Vec<String>>,
    repositories_path: PathBuf,
    repositories: Vec<String>,
    refresh_interval_seconds: u64,
    updates_cache_path: PathBuf,
    repository_revision: Arc<AtomicU64>,
    refresh_lock: Arc<Mutex<()>>,
    installed_versions_shared: Arc<Mutex<BTreeMap<String, String>>>,
    scheduler_shutdown: Option<Arc<AtomicBool>>,
    audit_path: PathBuf,
    logs_dir: PathBuf,
    migrations_dir: PathBuf,
    exports_dir: PathBuf,
    records: BTreeMap<String, StoredPlugin>,
    runtime: BTreeMap<String, RuntimeEntry>,
    load_failures: Vec<String>,
    blocked: BTreeMap<String, String>,
    state_error: Option<String>,
    needs_state_migration: bool,
    initialized: bool,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(shutdown) = self.scheduler_shutdown.take() {
            shutdown.store(true, Ordering::SeqCst);
        }
    }
}

#[derive(Clone)]
pub struct CanonicalPluginManager {
    inner: Rc<RefCell<Inner>>,
}

impl CanonicalPluginManager {
    pub fn new(config_dir: &Path) -> Self {
        let root = config_dir.join(MANAGER_DIR);
        let packages_dir = root.join(PACKAGES_DIR);
        let data_dir = root.join(DATA_DIR);
        let cache_dir = root.join(CACHE_DIR);
        let state_path = root.join(STATE_FILE);
        let trusted_publishers_path = root.join(TRUSTED_PUBLISHERS_FILE);
        let repositories_path = root.join(REPOSITORIES_FILE);
        let updates_cache_path = root.join(UPDATES_CACHE_FILE);
        let audit_path = root.join(plugin_audit::AUDIT_LOG_FILE);
        let logs_dir = root.join(LOGS_DIR);
        let migrations_dir = root.join(MIGRATIONS_DIR);
        let exports_dir = root.join(EXPORTS_DIR);
        let (trusted_publishers, revoked_publishers) =
            load_trusted_publishers(&trusted_publishers_path);
        let (repositories, configured_refresh) = load_repositories(&repositories_path);
        let refresh_interval_seconds =
            configured_refresh.unwrap_or_else(|| default_repository_refresh_interval().as_secs());
        let installed_versions_shared = Arc::new(Mutex::new(BTreeMap::new()));
        let mut inner = Inner {
            packages_dir,
            data_dir,
            cache_dir,
            state_path,
            trusted_publishers_path: trusted_publishers_path.clone(),
            trusted_publishers,
            revoked_publishers,
            repositories,
            refresh_interval_seconds,
            repositories_path,
            updates_cache_path,
            repository_revision: Arc::new(AtomicU64::new(0)),
            refresh_lock: Arc::new(Mutex::new(())),
            installed_versions_shared: installed_versions_shared.clone(),
            scheduler_shutdown: None,
            audit_path,
            logs_dir,
            migrations_dir,
            exports_dir,
            records: BTreeMap::new(),
            runtime: BTreeMap::new(),
            load_failures: Vec::new(),
            blocked: BTreeMap::new(),
            state_error: None,
            needs_state_migration: false,
            initialized: false,
        };
        load_state(&mut inner);
        if let Ok(mut snapshot) = installed_versions_shared.lock() {
            *snapshot = inner
                .records
                .iter()
                .map(|(id, record)| (id.clone(), record.manifest.version.to_string()))
                .collect();
        }
        Self {
            inner: Rc::new(RefCell::new(inner)),
        }
    }

    fn package_dir(&self, id: &str) -> PathBuf {
        self.inner.borrow().packages_dir.join(id)
    }

    fn plugin_data_dir(&self, id: &str) -> PathBuf {
        self.inner.borrow().data_dir.join(id)
    }

    fn plugin_cache_dir(&self, id: &str) -> PathBuf {
        self.inner.borrow().cache_dir.join(id)
    }

    fn ensure_storage_dirs(&self, id: &str) -> Result<(), String> {
        for dir in [self.plugin_data_dir(id), self.plugin_cache_dir(id)] {
            fs::create_dir_all(&dir)
                .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
        }
        Ok(())
    }

    pub fn contains(&self, id: &str) -> bool {
        self.inner.borrow().records.contains_key(id)
    }

    pub fn load_failures(&self) -> Vec<String> {
        let inner = self.inner.borrow();
        inner
            .load_failures
            .iter()
            .cloned()
            .chain(inner.state_error.iter().cloned())
            .collect()
    }

    /// 启动时调用：加载已安装插件、装配静态贡献并激活声明了 onStartup 的插件。
    pub fn load_installed(&self, application: &Application) {
        let first = {
            let mut inner = self.inner.borrow_mut();
            if inner.initialized {
                false
            } else {
                inner.initialized = true;
                true
            }
        };
        if first {
            self.reconcile(application);
            let migrate = self.inner.borrow().needs_state_migration;
            if migrate {
                if let Err(error) = self.persist_state() {
                    self.inner.borrow_mut().state_error = Some(error);
                } else {
                    self.inner.borrow_mut().needs_state_migration = false;
                }
            }
        }
    }

    fn ensure_initialized(&self, application: &Application) {
        let initialized = self.inner.borrow().initialized;
        if !initialized {
            self.load_installed(application);
        }
    }

    pub fn prepare_install(
        &self,
        application: &Application,
        source: &Path,
    ) -> Result<InstallPlan, String> {
        self.ensure_initialized(application);
        let inspected = inspect_source(source)?;
        let manifest = inspected.manifest;
        let signature = self.verify_optional_signature(source, &manifest)?;
        let expected_package_sha256 = if source.is_file() {
            let bytes = fs::read(source)
                .map_err(|error| format!("{}: cannot read package: {error}", source.display()))?;
            Some(keyide_plugin_signing::sha256_hex(&bytes))
        } else {
            None
        };
        Ok(self.build_install_plan(manifest, source, signature, expected_package_sha256))
    }

    fn build_install_plan(
        &self,
        manifest: PluginManifest,
        source: &Path,
        signature: Option<PackageSignature>,
        expected_package_sha256: Option<String>,
    ) -> InstallPlan {
        let existing = self
            .inner
            .borrow()
            .records
            .get(&manifest.id)
            .map(|record| record.manifest.clone());
        let previous_version = existing.as_ref().map(|old| old.version.to_string());
        let added_permissions = existing.as_ref().map_or_else(
            || manifest.permissions.clone(),
            |old| {
                manifest
                    .permissions
                    .iter()
                    .filter(|permission| !old.permissions.contains(permission))
                    .cloned()
                    .collect()
            },
        );
        let is_upgrade = existing
            .as_ref()
            .is_some_and(|old| old.version != manifest.version);
        InstallPlan {
            executables: executable_summary(&manifest),
            manifest,
            source: source.to_path_buf(),
            is_upgrade,
            previous_version,
            added_permissions,
            signature,
            expected_package_sha256,
        }
    }

    fn verify_optional_signature(
        &self,
        source: &Path,
        manifest: &PluginManifest,
    ) -> Result<Option<PackageSignature>, String> {
        if !source.is_file() {
            return Ok(None);
        }
        let signature_path = PathBuf::from(format!("{}.sig", source.display()));
        if !signature_path.is_file() {
            return Ok(None);
        }
        let text = fs::read_to_string(&signature_path).map_err(|error| {
            format!(
                "{}: cannot read package signature: {error}",
                signature_path.display()
            )
        })?;
        let signature: PackageSignature = serde_json::from_str(&text).map_err(|error| {
            format!(
                "{}: invalid package signature: {error}",
                signature_path.display()
            )
        })?;
        if signature.plugin_id != manifest.id
            || signature.version != manifest.version.to_string()
            || signature.publisher != manifest.publisher
        {
            return Err(format!(
                "{}: 签名元数据与清单不一致",
                signature_path.display()
            ));
        }
        let public_key = self
            .inner
            .borrow()
            .trusted_publishers
            .get(&signature.publisher)
            .cloned()
            .ok_or_else(|| format!("未信任的发布者 `{}`，请先添加其公钥", signature.publisher))?;
        let bytes = fs::read(source)
            .map_err(|error| format!("{}: cannot read package: {error}", source.display()))?;
        let mut last_error = None;
        let mut verified = false;
        for key in &public_key {
            match keyide_plugin_signing::verify_package_signature(key, &bytes, &signature) {
                Ok(()) => {
                    verified = true;
                    break;
                }
                Err(error) => last_error = Some(error),
            }
        }
        if !verified {
            return Err(format!(
                "{}: {}",
                source.display(),
                last_error.unwrap_or_else(|| "无匹配公钥".to_string())
            ));
        }
        Ok(Some(signature))
    }

    /// 用户确认后执行安装/升级。源清单在确认后发生变化会被拒绝。
    pub fn install_confirmed(
        &self,
        application: &Application,
        plan: &InstallPlan,
    ) -> Result<CanonicalPluginSummary, String> {
        self.ensure_initialized(application);
        let inspected = inspect_source(&plan.source)?;
        if inspected.manifest != plan.manifest {
            return Err("插件源在确认后发生变化，请重新检查并确认安装".to_string());
        }
        if let Some(expected) = &plan.expected_package_sha256
            && plan.source.is_file()
        {
            let bytes = fs::read(&plan.source).map_err(|error| {
                format!("{}: cannot read package: {error}", plan.source.display())
            })?;
            if keyide_plugin_signing::sha256_hex(&bytes) != *expected {
                return Err("插件包在确认后发生变化，请重新检查并确认安装".to_string());
            }
        }
        let manifest = inspected.manifest.clone();
        let id = manifest.id.clone();
        let package_dir = self.package_dir(&id);
        let staging = self
            .inner
            .borrow()
            .packages_dir
            .join(format!(".staging-{id}-{}", std::process::id()));
        let backup = self
            .inner
            .borrow()
            .packages_dir
            .join(format!(".backup-{id}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_dir_all(&backup);
        if let Err(error) = extract_source(&inspected, &staging) {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
        let installed_integrity = match integrity::compute_integrity(&staging) {
            Ok(value) => value,
            Err(error) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(error);
            }
        };

        // 先停止旧实例并撤回旧贡献；这些操作只影响内存与进程，包目录在切换前保持完整。
        let old_record = self.inner.borrow().records.get(&id).cloned();
        self.stop_and_withdraw(application, &id);
        if package_dir.exists()
            && let Err(error) = fs::rename(&package_dir, &backup)
        {
            let _ = fs::remove_dir_all(&staging);
            if let Some(old) = &old_record {
                self.restore_after_failed_upgrade(application, &id, old);
            }
            return Err(format!(
                "{}: cannot replace existing package: {error}",
                package_dir.display()
            ));
        }
        if let Err(error) = fs::rename(&staging, &package_dir) {
            if backup.exists() {
                let _ = fs::rename(&backup, &package_dir);
            }
            let _ = fs::remove_dir_all(&staging);
            if let Some(old) = &old_record {
                self.restore_after_failed_upgrade(application, &id, old);
            }
            return Err(format!(
                "{}: cannot install package: {error}",
                package_dir.display()
            ));
        }
        {
            let mut inner = self.inner.borrow_mut();
            inner.records.insert(
                id.clone(),
                StoredPlugin {
                    manifest: manifest.clone(),
                    granted_permissions: manifest.permissions.clone(),
                    integrity: installed_integrity.clone(),
                },
            );
            inner.runtime.insert(id.clone(), RuntimeEntry::new());
        }
        let _ = fs::remove_dir_all(self.plugin_cache_dir(&id));

        if old_record.is_none() {
            let _ = application.set_plugin_enabled(&id, true);
        }
        if let Err(error) = self.ensure_storage_dirs(&id) {
            let _ = fs::remove_dir_all(&package_dir);
            if backup.exists() {
                let _ = fs::rename(&backup, &package_dir);
            }
            {
                let mut inner = self.inner.borrow_mut();
                match old_record.clone() {
                    Some(old) => {
                        inner.records.insert(id.clone(), old);
                    }
                    None => {
                        inner.records.remove(&id);
                    }
                }
                inner.runtime.remove(&id);
            }
            if let Some(old) = &old_record {
                self.restore_after_failed_upgrade(application, &id, old);
            }
            return Err(error);
        }
        if let Err(error) = self.ensure_contributions(application, &id) {
            // 贡献冲突/校验失败：恢复上一个包与记录，并尝试恢复旧贡献。
            let _ = fs::remove_dir_all(&package_dir);
            if backup.exists() {
                let _ = fs::rename(&backup, &package_dir);
            }
            {
                let mut inner = self.inner.borrow_mut();
                match old_record.clone() {
                    Some(old) => {
                        inner.records.insert(id.clone(), old);
                    }
                    None => {
                        inner.records.remove(&id);
                    }
                }
                inner.runtime.remove(&id);
            }
            if let Some(old) = &old_record {
                self.restore_after_failed_upgrade(application, &id, old);
            }
            return Err(error);
        }
        self.activate_if_needed(application, &id, false);
        self.reconcile_dependencies(application);
        if let Err(error) = self.persist_state() {
            let mut inner = self.inner.borrow_mut();
            inner.state_error = Some(error);
        } else {
            self.inner.borrow_mut().needs_state_migration = false;
        }
        let _ = fs::remove_dir_all(&backup);
        self.prune_repository_cache_for(&id);
        self.prune_repository_cache(None);
        self.sync_installed_versions();
        self.audit(
            if old_record.is_some() {
                "plugin_upgraded"
            } else {
                "plugin_installed"
            },
            Some(&id),
            format!(
                "version={} publisher={} permissions=[{}]",
                manifest.version,
                manifest.publisher,
                manifest
                    .permissions
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        self.summary(application, &id)
            .ok_or_else(|| format!("插件 {id} 安装后不可见"))
    }

    fn restore_after_failed_upgrade(
        &self,
        application: &Application,
        id: &str,
        old: &StoredPlugin,
    ) {
        let mut inner = self.inner.borrow_mut();
        inner.records.insert(id.to_string(), old.clone());
        inner.runtime.insert(id.to_string(), RuntimeEntry::new());
        drop(inner);
        self.sync_installed_versions();
        let _ = self.ensure_contributions(application, id);
        self.activate_if_needed(application, id, false);
    }

    pub fn trusted_publishers(&self) -> BTreeMap<String, Vec<String>> {
        self.inner.borrow().trusted_publishers.clone()
    }

    pub fn revoked_publishers(&self) -> BTreeMap<String, Vec<String>> {
        self.inner.borrow().revoked_publishers.clone()
    }

    pub fn add_trusted_publisher(&self, publisher: &str, public_key: &str) -> Result<(), String> {
        let publisher = publisher.trim();
        let public_key = public_key.trim();
        if publisher.is_empty() {
            return Err("发布者名称不能为空".to_string());
        }
        keyide_plugin_signing::validate_public_key(public_key)?;
        {
            let mut inner = self.inner.borrow_mut();
            let keys = inner
                .trusted_publishers
                .entry(publisher.to_string())
                .or_default();
            if !keys.iter().any(|key| key == public_key) {
                keys.push(public_key.to_string());
            }
            if let Some(revoked) = inner.revoked_publishers.get_mut(publisher) {
                revoked.retain(|key| key != public_key);
                if revoked.is_empty() {
                    inner.revoked_publishers.remove(publisher);
                }
            }
        }
        self.persist_trusted_publishers()?;
        self.audit(
            "publisher_added",
            None,
            format!("{publisher}: {public_key}"),
        );
        Ok(())
    }

    pub fn remove_trusted_publisher(&self, publisher: &str) -> Result<(), String> {
        let publisher = publisher.trim();
        self.inner.borrow_mut().trusted_publishers.remove(publisher);
        self.persist_trusted_publishers()?;
        self.audit("publisher_removed", None, publisher);
        Ok(())
    }

    /// 轮换发布者公钥：先追加新公钥（可与旧公钥重叠），随后可显式吊销旧公钥。
    pub fn rotate_publisher_key(&self, publisher: &str, new_key: &str) -> Result<(), String> {
        let publisher = publisher.trim();
        let new_key = new_key.trim();
        if publisher.is_empty() {
            return Err("发布者名称不能为空".to_string());
        }
        keyide_plugin_signing::validate_public_key(new_key)?;
        {
            let mut inner = self.inner.borrow_mut();
            let Some(keys) = inner.trusted_publishers.get_mut(publisher) else {
                return Err(format!("发布者 {publisher} 尚未受信任，请先添加公钥"));
            };
            if !keys.iter().any(|key| key == new_key) {
                keys.push(new_key.to_string());
            }
            if let Some(revoked) = inner.revoked_publishers.get_mut(publisher) {
                revoked.retain(|key| key != new_key);
                if revoked.is_empty() {
                    inner.revoked_publishers.remove(publisher);
                }
            }
        }
        self.persist_trusted_publishers()?;
        self.audit(
            "publisher_key_rotated",
            None,
            format!("{publisher}: {new_key}"),
        );
        Ok(())
    }

    /// 吊销发布者公钥：从受信任公钥中移除并记录到吊销列表。
    pub fn revoke_publisher_key(&self, publisher: &str, public_key: &str) -> Result<(), String> {
        let publisher = publisher.trim();
        let public_key = public_key.trim();
        let mut inner = self.inner.borrow_mut();
        let Some(keys) = inner.trusted_publishers.get_mut(publisher) else {
            return Err(format!("发布者 {publisher} 尚未受信任"));
        };
        let Some(index) = keys.iter().position(|key| key == public_key) else {
            return Err(format!("发布者 {publisher} 没有该公钥"));
        };
        keys.remove(index);
        if keys.is_empty() {
            inner.trusted_publishers.remove(publisher);
        }
        let revoked = inner
            .revoked_publishers
            .entry(publisher.to_string())
            .or_default();
        if !revoked.iter().any(|key| key == public_key) {
            revoked.push(public_key.to_string());
        }
        drop(inner);
        self.persist_trusted_publishers()?;
        self.audit(
            "publisher_key_revoked",
            None,
            format!("{publisher}: {public_key}"),
        );
        Ok(())
    }

    fn persist_trusted_publishers(&self) -> Result<(), String> {
        let (path, publishers, revoked) = {
            let inner = self.inner.borrow();
            (
                inner.trusted_publishers_path.clone(),
                inner.trusted_publishers.clone(),
                inner.revoked_publishers.clone(),
            )
        };
        let document = serde_json::json!({
            "schemaVersion": 2,
            "publishers": publishers,
            "revoked": revoked,
        });
        let json = serde_json::to_string_pretty(&document)
            .map_err(|error| format!("序列化信任发布者失败: {error}"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("无法创建目录 {}: {error}", parent.display()))?;
        }
        atomic_write(&path, |output| {
            std::io::Write::write_all(output, json.as_bytes())
        })
        .map_err(|error| format!("写入 {} 失败: {error}", path.display()))
    }

    fn audit(&self, event: &str, plugin_id: Option<&str>, detail: impl AsRef<str>) {
        let path = self.inner.borrow().audit_path.clone();
        plugin_audit::append_audit(&path, event, plugin_id, detail.as_ref());
    }

    fn sync_installed_versions(&self) {
        let (snapshot, shared) = {
            let inner = self.inner.borrow();
            (
                inner
                    .records
                    .iter()
                    .map(|(id, record)| (id.clone(), record.manifest.version.to_string()))
                    .collect::<BTreeMap<_, _>>(),
                inner.installed_versions_shared.clone(),
            )
        };
        if let Ok(mut guard) = shared.lock() {
            *guard = snapshot;
        }
    }

    pub fn audit_log_path(&self) -> PathBuf {
        self.inner.borrow().audit_path.clone()
    }

    pub fn plugin_log_path(&self, id: &str) -> PathBuf {
        self.inner.borrow().logs_dir.join(log_file_name(id))
    }

    pub fn clear_plugin_data(&self, id: &str) -> Result<(), String> {
        if !self.contains(id) {
            return Err(format!("插件 {id} 未安装"));
        }
        for dir in [self.plugin_data_dir(id), self.plugin_cache_dir(id)] {
            if dir.exists() {
                fs::remove_dir_all(&dir)
                    .map_err(|error| format!("清理 {} 失败: {error}", dir.display()))?;
            }
        }
        self.ensure_storage_dirs(id)?;
        self.audit(
            "plugin_data_cleared",
            Some(id),
            "data and cache directories removed",
        );
        Ok(())
    }

    pub fn clear_plugin_logs(&self, id: &str) -> Result<(), String> {
        let path = self.plugin_log_path(id);
        if let Some(entry) = self.inner.borrow_mut().runtime.get_mut(id)
            && let Ok(mut logs) = entry.logs.lock()
        {
            logs.clear();
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(PathBuf::from(format!("{}.1", path.display())));
        Ok(())
    }

    pub fn export_plugin_logs(&self, id: &str) -> Result<PathBuf, String> {
        if !self.contains(id) {
            return Err(format!("插件 {id} 未安装"));
        }
        let exports_dir = self.inner.borrow().exports_dir.clone();
        fs::create_dir_all(&exports_dir).map_err(|error| format!("创建导出目录失败: {error}"))?;
        let output = exports_dir.join(format!("{}-logs.log", log_file_name(id)));
        let source = self.plugin_log_path(id);
        if source.is_file() {
            fs::copy(&source, &output).map_err(|error| format!("导出插件日志失败: {error}"))?;
        } else {
            let ring = self
                .inner
                .borrow()
                .runtime
                .get(id)
                .and_then(|entry| entry.logs.lock().ok().map(|logs| logs.clone()))
                .unwrap_or_default();
            let text = ring
                .iter()
                .map(|entry| format!("[{}] {}", entry.level, entry.message))
                .collect::<Vec<_>>()
                .join("\n");
            fs::write(&output, text).map_err(|error| format!("导出插件日志失败: {error}"))?;
        }
        Ok(output)
    }

    pub fn export_audit_log(&self) -> Result<PathBuf, String> {
        let (audit_path, exports_dir) = {
            let inner = self.inner.borrow();
            (inner.audit_path.clone(), inner.exports_dir.clone())
        };
        fs::create_dir_all(&exports_dir).map_err(|error| format!("创建导出目录失败: {error}"))?;
        let output = exports_dir.join("audit-export.log");
        if audit_path.is_file() {
            fs::copy(&audit_path, &output).map_err(|error| format!("导出审计日志失败: {error}"))?;
        } else {
            fs::write(&output, "").map_err(|error| format!("导出审计日志失败: {error}"))?;
        }
        Ok(output)
    }

    fn secret_service(id: &str) -> String {
        format!("keyide.plugin.secret.{id}")
    }

    fn plugin_secret_allowed(manifest: &PluginManifest, key: &str) -> bool {
        manifest
            .permissions
            .iter()
            .filter(|permission| permission.name == PermissionName::Secrets)
            .filter_map(|permission| permission.constraints.as_ref())
            .filter_map(|constraints| constraints.keys.as_deref())
            .flatten()
            .any(|allowed| allowed == key)
    }

    pub fn plugin_secret_keys(
        &self,
        application: &Application,
        id: &str,
    ) -> Result<Vec<(String, bool)>, String> {
        self.ensure_initialized(application);
        let manifest = self
            .inner
            .borrow()
            .records
            .get(id)
            .map(|record| record.manifest.clone())
            .ok_or_else(|| format!("插件 {id} 未安装"))?;
        let store = application.credential_store();
        let service = Self::secret_service(id);
        let mut keys = BTreeSet::new();
        for permission in manifest
            .permissions
            .iter()
            .filter(|permission| permission.name == PermissionName::Secrets)
        {
            if let Some(constraints) = &permission.constraints
                && let Some(names) = &constraints.keys
            {
                keys.extend(names.iter().cloned());
            }
        }
        let mut result = Vec::new();
        for key in keys {
            let present = store
                .get(&service, &key)
                .map_err(|error| format!("读取 secret 失败: {error}"))?
                .is_some();
            result.push((key, present));
        }
        Ok(result)
    }

    pub fn set_plugin_secret(
        &self,
        application: &Application,
        id: &str,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        self.ensure_initialized(application);
        let manifest = self
            .inner
            .borrow()
            .records
            .get(id)
            .map(|record| record.manifest.clone())
            .ok_or_else(|| format!("插件 {id} 未安装"))?;
        if !Self::plugin_secret_allowed(&manifest, key) {
            return Err(format!("插件 {id} 未声明 secret `{key}` 权限"));
        }
        if value.len() > 16 * 1024 {
            return Err("secret value exceeds 16 KiB".to_string());
        }
        application
            .credential_store()
            .set(&Self::secret_service(id), key, value)
            .map_err(|error| format!("写入 secret 失败: {error}"))?;
        self.audit("plugin_secret_set", Some(id), format!("key={key}"));
        Ok(())
    }

    pub fn delete_plugin_secret(
        &self,
        application: &Application,
        id: &str,
        key: &str,
    ) -> Result<bool, String> {
        self.ensure_initialized(application);
        if !self.contains(id) {
            return Err(format!("插件 {id} 未安装"));
        }
        let removed = application
            .credential_store()
            .delete(&Self::secret_service(id), key)
            .map_err(|error| format!("删除 secret 失败: {error}"))?;
        self.audit("plugin_secret_deleted", Some(id), format!("key={key}"));
        Ok(removed)
    }

    pub fn read_plugin_logs(&self, id: &str, limit: usize) -> Vec<String> {
        let path = self.plugin_log_path(id);
        let lines = read_tail_lines(&path, limit);
        if !lines.is_empty() {
            return lines;
        }
        self.inner
            .borrow()
            .runtime
            .get(id)
            .and_then(|entry| entry.logs.lock().ok().map(|logs| logs.clone()))
            .unwrap_or_default()
            .into_iter()
            .rev()
            .take(limit)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|entry| format!("[{}] {}", entry.level, entry.message))
            .collect()
    }

    pub fn read_audit_log(&self, filter: &str, limit: usize) -> Vec<String> {
        let path = self.audit_log_path();
        let Ok(text) = fs::read_to_string(&path) else {
            return Vec::new();
        };
        let needle = filter.trim().to_lowercase();
        let mut lines: Vec<String> = text
            .lines()
            .filter(|line| needle.is_empty() || line.to_lowercase().contains(&needle))
            .map(str::to_string)
            .collect();
        if lines.len() > limit {
            lines.drain(..lines.len() - limit);
        }
        lines
    }

    pub fn diagnostic_snapshot(&self) -> serde_json::Value {
        let inner = self.inner.borrow();
        let plugins: Vec<serde_json::Value> = inner
            .records
            .keys()
            .map(|id| {
                let log_path = inner.logs_dir.join(log_file_name(id));
                let log_size = fs::metadata(&log_path).map(|meta| meta.len()).unwrap_or(0);
                let ring_count = inner
                    .runtime
                    .get(id)
                    .and_then(|entry| entry.logs.lock().ok().map(|logs| logs.len()))
                    .unwrap_or(0);
                serde_json::json!({
                    "id": id,
                    "logBytes": log_size,
                    "recentLogEntries": ring_count,
                })
            })
            .collect();
        let audit_bytes = fs::metadata(&inner.audit_path)
            .map(|meta| meta.len())
            .unwrap_or(0);
        serde_json::json!({
            "schedulerIntervalSeconds": inner.refresh_interval_seconds,
            "schedulerRunning": inner.scheduler_shutdown.is_some(),
            "repositories": inner.repositories,
            "auditLogBytes": audit_bytes,
            "auditTail": self.read_audit_log("", 30),
            "plugins": plugins,
        })
    }

    /// 清理临时目录、孤儿缓存、仓库缓存超限部分，并返回释放的大致字节数。
    pub fn cleanup_storage(&self) -> Result<u64, String> {
        let root = self
            .inner
            .borrow()
            .state_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let before = directory_size(&root);
        self.prune_repository_cache(None);
        let (packages_dir, cache_dir, installed) = {
            let inner = self.inner.borrow();
            (
                inner.packages_dir.clone(),
                inner.cache_dir.clone(),
                inner.records.keys().cloned().collect::<BTreeSet<_>>(),
            )
        };
        if let Ok(entries) = fs::read_dir(&packages_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(".staging-") || name.starts_with(".backup-") {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&cache_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !installed.contains(&name) {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
        let retention_days = std::env::var("KEYIDE_PLUGIN_RETENTION_DAYS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(30)
            .max(1);
        let retention = Duration::from_secs(retention_days * 24 * 60 * 60);
        let exports_dir = self.inner.borrow().exports_dir.clone();
        if let Ok(entries) = fs::read_dir(&exports_dir) {
            for entry in entries.flatten() {
                let stale = entry
                    .metadata()
                    .ok()
                    .and_then(|meta| meta.modified().ok())
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age > retention);
                if stale {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let logs_dir = self.inner.borrow().logs_dir.clone();
        if let Ok(entries) = fs::read_dir(&logs_dir) {
            for entry in entries.flatten() {
                if !entry.file_name().to_string_lossy().ends_with(".log.1") {
                    continue;
                }
                let stale = entry
                    .metadata()
                    .ok()
                    .and_then(|meta| meta.modified().ok())
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age > retention);
                if stale {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let after = directory_size(&root);
        let freed = before.saturating_sub(after);
        self.audit("storage_cleaned", None, format!("freed {freed} bytes"));
        Ok(freed)
    }

    fn repository_cache_dir(&self) -> PathBuf {
        self.inner
            .borrow()
            .state_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("repository")
    }

    pub fn legacy_extension_migrations(
        &self,
        application: &Application,
    ) -> Vec<LegacyExtensionMigration> {
        self.ensure_initialized(application);
        let dirs = legacy_manifest_dirs(application.config_dir());
        let migrations_dir = self.inner.borrow().migrations_dir.clone();
        let mut entries = scan_legacy_manifests(&dirs, &migrations_dir);
        let inner = self.inner.borrow();
        for entry in &mut entries {
            if entry.detail.is_some() {
                continue;
            }
            if inner.records.contains_key(&entry.id) {
                entry.status = LegacyMigrationStatus::Installed;
            } else if entry.output_dir.join(MANIFEST_FILE_NAME).is_file() {
                entry.status = LegacyMigrationStatus::Migrated;
            }
        }
        entries
    }

    pub fn migrate_legacy_extension(
        &self,
        application: &Application,
        id: &str,
    ) -> Result<PathBuf, String> {
        self.ensure_initialized(application);
        let entries = self.legacy_extension_migrations(application);
        let entry = entries
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| format!("找不到旧 Extension Host 插件 {id}"))?;
        if let Some(detail) = &entry.detail {
            return Err(format!("旧清单解析失败: {detail}"));
        }
        let output_dir = entry.output_dir;
        if output_dir.exists() {
            fs::remove_dir_all(&output_dir).map_err(|error| {
                format!("清理旧迁移目录 {} 失败: {error}", output_dir.display())
            })?;
        }
        fs::create_dir_all(&output_dir)
            .map_err(|error| format!("创建迁移目录 {} 失败: {error}", output_dir.display()))?;
        let summary = keyide_plugin_migrate::migrate_manifest(&entry.source_path, &output_dir)?;
        self.audit(
            "legacy_plugin_migrated",
            Some(&summary.id),
            format!(
                "source={} output={} warnings={}",
                entry.source_path.display(),
                output_dir.display(),
                summary.warnings
            ),
        );
        Ok(output_dir)
    }

    pub fn repository_client(&self) -> repository::RepositoryClient {
        repository::RepositoryClient::new(self.trusted_publishers(), self.repository_cache_dir())
    }

    fn installed_versions(&self) -> Vec<(String, String)> {
        self.inner
            .borrow()
            .records
            .iter()
            .map(|(id, record)| (id.clone(), record.manifest.version.to_string()))
            .collect()
    }

    pub fn check_repository_updates(
        &self,
        application: &Application,
        index_path: &Path,
        public_key_b64: &str,
    ) -> Result<Vec<RepositoryUpdate>, String> {
        self.ensure_initialized(application);
        let client = repository::RepositoryClient::with_verify_key(
            public_key_b64,
            self.repository_cache_dir(),
        );
        client.check_updates(&index_path.to_string_lossy(), &self.installed_versions())
    }

    /// 使用已保存的受信任发布者公钥校验仓库索引，检查已安装插件是否有升级。
    pub fn check_repository_updates_from(
        &self,
        application: &Application,
        source: &str,
    ) -> Result<Vec<RepositoryUpdate>, String> {
        self.ensure_initialized(application);
        self.repository_client()
            .check_updates(source, &self.installed_versions())
    }

    pub fn prepare_repository_install(
        &self,
        application: &Application,
        index_path: &Path,
        public_key_b64: &str,
        plugin_id: &str,
    ) -> Result<InstallPlan, String> {
        self.ensure_initialized(application);
        let client = repository::RepositoryClient::with_verify_key(
            public_key_b64,
            self.repository_cache_dir(),
        );
        let fetched = client.fetch_package(&index_path.to_string_lossy(), plugin_id)?;
        Ok(self.build_install_plan(
            fetched.manifest,
            &fetched.source,
            Some(fetched.signature),
            Some(fetched.expected_sha256),
        ))
    }

    /// 使用受信任发布者列表校验仓库索引与包签名，生成待确认的安装/升级计划。
    pub fn prepare_repository_install_from(
        &self,
        application: &Application,
        source: &str,
        plugin_id: &str,
    ) -> Result<InstallPlan, String> {
        self.ensure_initialized(application);
        let fetched = self.repository_client().fetch_package(source, plugin_id)?;
        self.prune_repository_cache(Some(&fetched.source));
        Ok(self.plan_fetched_package(fetched))
    }

    /// 将后台线程已经下载并校验的仓库包转换为安装计划（在 UI 线程快速完成）。
    pub fn plan_fetched_package(
        &self,
        fetched: repository::FetchedRepositoryPackage,
    ) -> InstallPlan {
        self.build_install_plan(
            fetched.manifest,
            &fetched.source,
            Some(fetched.signature),
            Some(fetched.expected_sha256),
        )
    }

    pub fn repositories(&self) -> Vec<String> {
        self.inner.borrow().repositories.clone()
    }

    /// 添加官方插件市场（固定信任根公钥 + 仓库索引 URL）。
    /// 列出指定仓库索引中的插件条目（不下载包）。
    pub fn list_repository_packages(
        &self,
        source: &str,
    ) -> Result<Vec<repository::RepositoryPackageSummary>, String> {
        let source = source.trim();
        if source.is_empty() {
            return Err("仓库索引路径或 URL 不能为空".to_string());
        }
        self.repository_client().list_packages(source)
    }

    pub fn add_official_marketplace(&self) -> Result<(), String> {
        self.add_trusted_publisher(
            OFFICIAL_MARKETPLACE_PUBLISHER,
            OFFICIAL_MARKETPLACE_PUBLIC_KEY,
        )?;
        self.add_repository(OFFICIAL_MARKETPLACE_REPOSITORY_URL)?;
        self.audit(
            "official_marketplace_added",
            None,
            OFFICIAL_MARKETPLACE_REPOSITORY_URL,
        );
        Ok(())
    }

    pub fn add_repository(&self, source: &str) -> Result<(), String> {
        let source = source.trim();
        if source.is_empty() {
            return Err("仓库索引路径或 URL 不能为空".to_string());
        }
        {
            let mut inner = self.inner.borrow_mut();
            if !inner.repositories.iter().any(|existing| existing == source) {
                inner.repositories.push(source.to_string());
            }
        }
        self.persist_repositories()?;
        self.audit("repository_added", None, source);
        Ok(())
    }

    pub fn remove_repository(&self, source: &str) -> Result<(), String> {
        let source = source.trim();
        self.inner
            .borrow_mut()
            .repositories
            .retain(|existing| existing != source);
        self.persist_repositories()?;
        let cache_path = self.inner.borrow().updates_cache_path.clone();
        let (mut updates, errors) = load_update_cache(&cache_path);
        updates.retain(|update| update.source != source);
        let errors: Vec<String> = errors
            .into_iter()
            .filter(|error| !error.starts_with(&format!("{source}: ")))
            .collect();
        write_update_cache(&cache_path, &updates, &errors);
        self.inner
            .borrow()
            .repository_revision
            .fetch_add(1, Ordering::SeqCst);
        self.audit("repository_removed", None, source);
        Ok(())
    }

    fn persist_repositories(&self) -> Result<(), String> {
        let (path, sources, refresh_interval_seconds) = {
            let inner = self.inner.borrow();
            (
                inner.repositories_path.clone(),
                inner.repositories.clone(),
                inner.refresh_interval_seconds,
            )
        };
        let document = serde_json::json!({
            "schemaVersion": 1,
            "sources": sources,
            "refreshIntervalSeconds": refresh_interval_seconds,
        });
        let json = serde_json::to_string_pretty(&document)
            .map_err(|error| format!("序列化插件仓库列表失败: {error}"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("无法创建目录 {}: {error}", parent.display()))?;
        }
        atomic_write(&path, |output| {
            std::io::Write::write_all(output, json.as_bytes())
        })
        .map_err(|error| format!("写入 {} 失败: {error}", path.display()))
    }

    pub fn cached_repository_updates(&self) -> Vec<RepositoryUpdate> {
        let path = self.inner.borrow().updates_cache_path.clone();
        load_update_cache(&path).0
    }

    pub fn cached_repository_update_errors(&self) -> Vec<String> {
        let path = self.inner.borrow().updates_cache_path.clone();
        load_update_cache(&path).1
    }

    pub fn repository_updates_revision(&self) -> u64 {
        self.inner
            .borrow()
            .repository_revision
            .load(Ordering::SeqCst)
    }

    pub fn repository_refresh_interval_seconds(&self) -> u64 {
        self.inner.borrow().refresh_interval_seconds
    }

    /// 设置周期刷新间隔（秒）；0 表示关闭周期刷新，正值限制在 5..=86400。
    pub fn set_repository_refresh_interval_seconds(&self, seconds: u64) -> Result<(), String> {
        let normalized = if seconds == 0 {
            0
        } else {
            seconds.clamp(MIN_REPOSITORY_REFRESH_SECS, MAX_REPOSITORY_REFRESH_SECS)
        };
        self.inner.borrow_mut().refresh_interval_seconds = normalized;
        self.persist_repositories()?;
        self.audit(
            "repository_scheduler_configured",
            None,
            format!("interval_seconds={normalized}"),
        );
        if normalized == 0 {
            self.stop_repository_scheduler();
        } else {
            self.start_repository_scheduler(Duration::from_secs(normalized));
        }
        Ok(())
    }

    /// 同步刷新已配置仓库（便于测试和手动诊断）；结果写入 `updates.json`。
    pub fn refresh_configured_repositories(&self) -> Vec<RepositoryUpdate> {
        let sources = self.repositories();
        let installed = self.installed_versions();
        let client = self.repository_client();
        let (path, revision, lock) = {
            let inner = self.inner.borrow();
            (
                inner.updates_cache_path.clone(),
                inner.repository_revision.clone(),
                inner.refresh_lock.clone(),
            )
        };
        let _guard = lock.lock();
        refresh_repositories(&client, &sources, &installed, &path, &revision)
    }

    /// 启动后台更新检查线程（一次性；结果缓存到 `updates.json`）。
    pub fn start_background_update_check(&self) {
        let sources = self.repositories();
        if sources.is_empty() {
            return;
        }
        let installed = self.installed_versions();
        let client = self.repository_client();
        let (path, revision, lock) = {
            let inner = self.inner.borrow();
            (
                inner.updates_cache_path.clone(),
                inner.repository_revision.clone(),
                inner.refresh_lock.clone(),
            )
        };
        let _ = std::thread::Builder::new()
            .name("keyide-plugin-repository-check".to_string())
            .spawn(move || {
                let _guard = lock.lock();
                let _ = refresh_repositories(&client, &sources, &installed, &path, &revision);
            });
    }

    /// 启动周期刷新调度线程：启动后立即检查一次，按间隔刷新；全部仓库失败时指数退避。
    pub fn start_repository_scheduler(&self, interval: Duration) {
        let interval = interval.max(Duration::from_millis(50));
        self.stop_repository_scheduler();
        let shutdown = Arc::new(AtomicBool::new(false));
        let (
            repositories_path,
            updates_cache_path,
            revision,
            refresh_lock,
            installed,
            trusted_path,
            cache_dir,
        ) = {
            let mut inner = self.inner.borrow_mut();
            if let Some(old) = inner.scheduler_shutdown.replace(shutdown.clone()) {
                old.store(true, Ordering::SeqCst);
            }
            (
                inner.repositories_path.clone(),
                inner.updates_cache_path.clone(),
                inner.repository_revision.clone(),
                inner.refresh_lock.clone(),
                inner.installed_versions_shared.clone(),
                inner.trusted_publishers_path.clone(),
                inner
                    .state_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join("repository"),
            )
        };
        let thread_shutdown = shutdown.clone();
        let _ = std::thread::Builder::new()
            .name("keyide-plugin-repository-scheduler".to_string())
            .spawn(move || {
                let mut delay = interval;
                loop {
                    if thread_shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    let sources = load_repositories(&repositories_path).0;
                    if !sources.is_empty() {
                        let installed_snapshot: Vec<(String, String)> = installed
                            .lock()
                            .map(|map| {
                                map.iter()
                                    .map(|(id, version)| (id.clone(), version.clone()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let (publishers, _) = load_trusted_publishers(&trusted_path);
                        let client =
                            repository::RepositoryClient::new(publishers, cache_dir.clone());
                        let updates = {
                            let _guard = refresh_lock.lock();
                            let updates = refresh_repositories(
                                &client,
                                &sources,
                                &installed_snapshot,
                                &updates_cache_path,
                                &revision,
                            );
                            let errors = load_update_cache(&updates_cache_path).1;
                            let all_failed = errors.len() >= sources.len() && updates.is_empty();
                            if all_failed {
                                delay = (delay * 2).min(interval.saturating_mul(4)).max(interval);
                            } else {
                                delay = interval;
                            }
                            updates
                        };
                        let _ = updates;
                    }
                    let mut slept = Duration::ZERO;
                    while slept < delay {
                        if thread_shutdown.load(Ordering::SeqCst) {
                            break;
                        }
                        let step = (delay - slept).min(Duration::from_millis(100));
                        std::thread::sleep(step);
                        slept += step;
                    }
                }
            });
    }

    pub fn stop_repository_scheduler(&self) {
        if let Some(shutdown) = self.inner.borrow_mut().scheduler_shutdown.take() {
            shutdown.store(true, Ordering::SeqCst);
        }
    }

    fn repository_cache_root(&self) -> PathBuf {
        self.inner
            .borrow()
            .state_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("repository")
    }

    fn prune_repository_cache_for(&self, id: &str) {
        let root = self.repository_cache_root();
        let Ok(entries) = fs::read_dir(&root) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if repository_cache_entry_matches(&name, id) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn prune_repository_cache(&self, keep: Option<&Path>) {
        const MAX_REPOSITORY_CACHE_BYTES: u64 = 128 * 1024 * 1024;
        let root = self.repository_cache_root();
        let Ok(read_dir) = fs::read_dir(&root) else {
            return;
        };
        let keep_sig = keep.map(|path| PathBuf::from(format!("{}.sig", path.display())));
        let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = read_dir
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if Some(path.as_path()) == keep || Some(&path) == keep_sig.as_ref() {
                    return None;
                }
                let metadata = entry.metadata().ok()?;
                if !metadata.is_file() {
                    return None;
                }
                Some((
                    path,
                    metadata.len(),
                    metadata.modified().unwrap_or(std::time::UNIX_EPOCH),
                ))
            })
            .collect();
        let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
        if total <= MAX_REPOSITORY_CACHE_BYTES {
            return;
        }
        files.sort_by_key(|(_, _, modified)| *modified);
        for (path, size, _) in files {
            if total <= MAX_REPOSITORY_CACHE_BYTES {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    }

    pub fn uninstall(&self, application: &Application, id: &str) -> Result<(), String> {
        self.ensure_initialized(application);
        if !self.contains(id) {
            return Err(format!("插件 {id} 未安装"));
        }
        self.stop_and_withdraw(application, id);
        let package_dir = self.package_dir(id);
        let cache_dir = self.plugin_cache_dir(id);
        let mut errors = Vec::new();
        if package_dir.exists()
            && let Err(error) = fs::remove_dir_all(&package_dir)
        {
            errors.push(format!("{}: {error}", package_dir.display()));
        }
        if cache_dir.exists()
            && let Err(error) = fs::remove_dir_all(&cache_dir)
        {
            errors.push(format!("{}: {error}", cache_dir.display()));
        }
        {
            let mut inner = self.inner.borrow_mut();
            inner.records.remove(id);
            inner.runtime.remove(id);
            inner.blocked.remove(id);
        }
        if let Err(error) = self.persist_state() {
            let mut inner = self.inner.borrow_mut();
            inner.state_error = Some(error);
        }
        self.prune_repository_cache_for(id);
        self.sync_installed_versions();
        self.audit(
            "plugin_uninstalled",
            Some(id),
            "package removed; data preserved",
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!("卸载 {id} 时清理文件失败: {}", errors.join("; ")))
        }
    }

    pub fn set_enabled(
        &self,
        application: &Application,
        id: &str,
        enabled: bool,
    ) -> Result<(), String> {
        self.ensure_initialized(application);
        if !self.contains(id) {
            return Err(format!("插件 {id} 未安装"));
        }
        application
            .set_plugin_enabled(id, enabled)
            .map_err(|error| format!("保存插件启用状态失败: {error}"))?;
        self.audit(
            if enabled {
                "plugin_enabled"
            } else {
                "plugin_disabled"
            },
            Some(id),
            format!("enabled={enabled}"),
        );
        if !enabled {
            self.stop_and_withdraw(application, id);
            if let Some(entry) = self.inner.borrow_mut().runtime.get_mut(id) {
                entry.status = CanonicalPluginStatus::Stopped;
                entry.last_error = None;
            }
            return Ok(());
        }
        self.ensure_contributions(application, id)?;
        self.activate_if_needed(application, id, false);
        self.reconcile_dependencies(application);
        Ok(())
    }

    pub fn stop_plugin(&self, application: &Application, id: &str) -> bool {
        self.ensure_initialized(application);
        let (process, worker) = {
            let mut inner = self.inner.borrow_mut();
            let Some(entry) = inner.runtime.get_mut(id) else {
                return false;
            };
            entry.status = CanonicalPluginStatus::Stopped;
            entry.last_error = None;
            if let Some(pending) = entry.pending.take() {
                pending.cancel.store(true, Ordering::SeqCst);
            }
            (entry.process.take(), entry.worker.take())
        };
        drop(worker);
        if let Some(mut process) = process {
            let sandboxed = process.is_sandboxed();
            let reason = process.stop();
            let kind = if sandboxed {
                "sandboxed process"
            } else {
                "trusted process"
            };
            self.log(id, "info", format!("{kind} stopped: {reason}"));
            self.audit(
                if sandboxed {
                    "sandboxed_process_stopped"
                } else {
                    "trusted_process_stopped"
                },
                Some(id),
                &reason,
            );
        }
        true
    }

    /// 项目信任被撤销时停止绑定到该工程根的原生沙箱进程，回收其能力代理。
    pub fn stop_sandboxed_processes_for_root(
        &self,
        application: &Application,
        project_root: &Path,
    ) -> usize {
        self.ensure_initialized(application);
        let ids: Vec<String> = {
            let inner = self.inner.borrow();
            inner
                .runtime
                .iter()
                .filter_map(|(id, entry)| {
                    let process = entry.process.as_ref()?;
                    (process.is_sandboxed()
                        && process
                            .sandboxed_project_root()
                            .is_some_and(|root| root == project_root))
                    .then(|| id.clone())
                })
                .collect()
        };
        let mut stopped = 0;
        for id in ids {
            if self.stop_plugin(application, &id) {
                stopped += 1;
            }
        }
        stopped
    }

    pub fn restart_plugin(&self, application: &Application, id: &str) -> Result<(), String> {
        self.ensure_initialized(application);
        if !self.contains(id) {
            return Err(format!("插件 {id} 未安装"));
        }
        if !self.enabled(application, id) {
            return Err(format!("插件 {id} 已被禁用"));
        }
        self.stop_plugin(application, id);
        self.ensure_contributions(application, id)?;
        self.activate_if_needed(application, id, true);
        Ok(())
    }

    pub fn enabled(&self, application: &Application, id: &str) -> bool {
        application.is_plugin_enabled(id).unwrap_or(true)
    }

    pub fn execute_command(
        &self,
        application: &Application,
        id: &str,
        command_id: &str,
        project_root: Option<&Path>,
    ) -> Result<String, String> {
        let (manifest, package_dir) = self.validate_command(application, id, command_id)?;
        if self.is_busy(id) {
            return Err(format!("插件 {id} 正在执行命令"));
        }
        match &manifest.runtime {
            PluginRuntime::Declarative => Err(format!(
                "声明式插件 {id} 的命令 {command_id} 没有可执行处理器"
            )),
            PluginRuntime::Wasm { .. } => {
                self.log(id, "info", format!("execute command {command_id}"));
                let receiver = self.begin_wasm_execution(
                    application,
                    id,
                    &manifest,
                    &package_dir,
                    command_id,
                    project_root.map(Path::to_path_buf),
                )?;
                let execution = receiver
                    .lock()
                    .map_err(|_| "Wasm 执行结果通道损坏".to_string())?
                    .recv()
                    .map_err(|_| "Wasm 工作进程意外退出".to_string())?;
                self.finish_wasm_execution(id);
                match execution {
                    Ok(execution) => self.apply_wasm_execution(application, id, execution),
                    Err(error) => {
                        self.mark_failed(id, error.clone());
                        Err(error)
                    }
                }
            }
            PluginRuntime::TrustedProcess { .. } | PluginRuntime::SandboxedProcess { .. } => {
                self.start_process(application, id, project_root.map(Path::to_path_buf))?;
                Ok(format!("process for {id} started"))
            }
        }
    }

    /// 非阻塞命令入口：Wasm 命令在后台线程执行，调用方立即可返回。
    pub fn spawn_command(
        &self,
        application: &Application,
        id: &str,
        command_id: &str,
        project_root: Option<PathBuf>,
    ) -> Result<(), String> {
        let (manifest, package_dir) = self.validate_command(application, id, command_id)?;
        match &manifest.runtime {
            PluginRuntime::Declarative => Err(format!(
                "声明式插件 {id} 的命令 {command_id} 没有可执行处理器"
            )),
            PluginRuntime::TrustedProcess { .. } | PluginRuntime::SandboxedProcess { .. } => {
                self.start_process(application, id, project_root)
            }
            PluginRuntime::Wasm { .. } => {
                self.begin_wasm_execution(
                    application,
                    id,
                    &manifest,
                    &package_dir,
                    command_id,
                    project_root,
                )?;
                self.log(
                    id,
                    "info",
                    format!("spawn command {command_id} (background)"),
                );
                Ok(())
            }
        }
    }

    fn begin_wasm_execution(
        &self,
        application: &Application,
        id: &str,
        manifest: &PluginManifest,
        package_dir: &Path,
        command_id: &str,
        project_root: Option<PathBuf>,
    ) -> Result<WasmExecutionReceiver, String> {
        if self.is_busy(id) {
            return Err(format!("插件 {id} 正在执行命令"));
        }
        let active = self
            .inner
            .borrow()
            .runtime
            .values()
            .filter(|entry| entry.pending.is_some())
            .count();
        if active >= MAX_GLOBAL_WASM_EXECUTIONS {
            return Err(format!(
                "同时执行的 Wasm 插件命令已达上限 {MAX_GLOBAL_WASM_EXECUTIONS}，请稍后重试"
            ));
        }
        let component_path = wasm_host::component_path(manifest, package_dir)?;
        let (audit_path, plugin_id) = {
            let inner = self.inner.borrow();
            (inner.audit_path.clone(), id.to_string())
        };
        let mut worker_created = false;
        let worker_error = {
            let mut inner = self.inner.borrow_mut();
            let idle_ids: Vec<String> = inner
                .runtime
                .iter()
                .filter(|(other_id, entry)| {
                    other_id.as_str() != id
                        && entry.pending.is_none()
                        && entry
                            .worker
                            .as_ref()
                            .is_some_and(|worker| worker.is_alive())
                })
                .map(|(other_id, _)| other_id.clone())
                .collect();
            let excess = idle_ids.len().saturating_sub(MAX_IDLE_WASM_WORKERS - 1);
            for evict_id in idle_ids.into_iter().take(excess) {
                if let Some(entry) = inner.runtime.get_mut(&evict_id) {
                    entry.worker = None;
                }
            }
            let entry = inner
                .runtime
                .entry(id.to_string())
                .or_insert_with(RuntimeEntry::new);
            if entry
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_alive())
            {
                entry.worker = None;
            }
            if entry.worker.is_some() {
                None
            } else {
                match wasm_worker::resolve_worker_binary()
                    .and_then(wasm_worker::WasmWorkerHandle::spawn)
                {
                    Ok(worker) => {
                        entry.worker = Some(worker);
                        worker_created = true;
                        None
                    }
                    Err(error) => Some(error),
                }
            }
        };
        if worker_created {
            self.log(id, "info", "wasm worker process started");
            self.audit("wasm_worker_started", Some(id), "worker process created");
        }
        if let Some(error) = worker_error {
            if cfg!(debug_assertions) {
                self.log(
                    id,
                    "warn",
                    format!("Wasm worker unavailable, using in-process fallback: {error}"),
                );
                return self.begin_in_process_wasm(
                    application,
                    id,
                    manifest,
                    package_dir,
                    command_id,
                    project_root,
                );
            }
            return Err(error);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        let receiver = Arc::new(Mutex::new(receiver));
        let job = wasm_worker::WorkerJob {
            command: command_id.to_string(),
            component_path,
            manifest: manifest.clone(),
            project_root,
            plugin_id,
            audit_path: Some(audit_path),
            credential_store: Some(application.credential_store()),
            cancel: cancel.clone(),
            reply: sender,
        };
        let sent = {
            let mut inner = self.inner.borrow_mut();
            let entry = inner
                .runtime
                .entry(id.to_string())
                .or_insert_with(RuntimeEntry::new);
            match entry.worker.as_ref().map(|worker| worker.send(job)) {
                Some(Ok(())) => Ok(()),
                Some(Err(error)) => {
                    entry.worker = None;
                    Err(error)
                }
                None => Err("Wasm 工作进程不可用".to_string()),
            }
        };
        sent?;
        {
            let mut inner = self.inner.borrow_mut();
            let entry = inner
                .runtime
                .entry(id.to_string())
                .or_insert_with(RuntimeEntry::new);
            entry.pending = Some(PendingExecution {
                cancel,
                receiver: receiver.clone(),
            });
            entry.status = CanonicalPluginStatus::Active;
            entry.last_error = None;
        }
        Ok(receiver)
    }

    fn begin_in_process_wasm(
        &self,
        application: &Application,
        id: &str,
        manifest: &PluginManifest,
        package_dir: &Path,
        command_id: &str,
        project_root: Option<PathBuf>,
    ) -> Result<WasmExecutionReceiver, String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        let receiver = Arc::new(Mutex::new(receiver));
        let thread_cancel = cancel.clone();
        let thread_manifest = manifest.clone();
        let thread_package = package_dir.to_path_buf();
        let thread_command = command_id.to_string();
        let credential_store = application.credential_store();
        std::thread::Builder::new()
            .name(format!("keyide-wasm-{id}"))
            .spawn(move || {
                let result = wasm_host::execute_component_cancellable_with_store(
                    &thread_manifest,
                    &thread_package,
                    project_root.as_deref(),
                    &thread_command,
                    thread_cancel,
                    Some(credential_store),
                );
                let _ = sender.send(result);
            })
            .map_err(|error| format!("无法启动 Wasm 工作线程: {error}"))?;
        {
            let mut inner = self.inner.borrow_mut();
            let entry = inner
                .runtime
                .entry(id.to_string())
                .or_insert_with(RuntimeEntry::new);
            entry.pending = Some(PendingExecution {
                cancel,
                receiver: receiver.clone(),
            });
            entry.status = CanonicalPluginStatus::Active;
            entry.last_error = None;
        }
        Ok(receiver)
    }

    fn finish_wasm_execution(&self, id: &str) {
        let mut inner = self.inner.borrow_mut();
        if let Some(entry) = inner.runtime.get_mut(id) {
            entry.pending = None;
            if entry
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_alive())
            {
                entry.worker = None;
            }
        }
    }

    pub fn wasm_worker_pid(&self, id: &str) -> Option<u32> {
        let inner = self.inner.borrow();
        inner
            .runtime
            .get(id)
            .and_then(|entry| entry.worker.as_ref())
            .filter(|worker| worker.is_alive())
            .and_then(|worker| worker.pid())
    }

    pub fn is_busy(&self, id: &str) -> bool {
        self.inner
            .borrow()
            .runtime
            .get(id)
            .is_some_and(|entry| entry.pending.is_some())
    }

    pub fn cancel_command(&self, id: &str) -> bool {
        let cancelled = {
            let inner = self.inner.borrow();
            let Some(entry) = inner.runtime.get(id) else {
                return false;
            };
            let Some(pending) = entry.pending.as_ref() else {
                return false;
            };
            pending.cancel.store(true, Ordering::SeqCst);
            if let Some(worker) = entry.worker.as_ref() {
                worker.kill();
            }
            true
        };
        if cancelled {
            self.log(id, "info", "command cancellation requested");
            self.audit("wasm_cancelled", Some(id), "cancellation requested");
        }
        cancelled
    }

    /// 回收后台 Wasm 执行结果；由 `summary`/`summaries`/命令入口调用。
    pub fn poll_background(&self, application: &Application) {
        let mut finished = Vec::new();
        {
            let mut inner = self.inner.borrow_mut();
            let ids: Vec<String> = inner.runtime.keys().cloned().collect();
            for id in ids {
                let outcome = match inner
                    .runtime
                    .get_mut(&id)
                    .and_then(|entry| entry.pending.as_ref())
                {
                    Some(pending) => match pending.receiver.lock() {
                        Ok(receiver) => match receiver.try_recv() {
                            Ok(result) => Some((id.clone(), result)),
                            Err(mpsc::TryRecvError::Disconnected) => {
                                Some((id.clone(), Err("Wasm 工作线程意外断开".to_string())))
                            }
                            Err(mpsc::TryRecvError::Empty) => None,
                        },
                        Err(_) => Some((id.clone(), Err("Wasm 结果通道损坏".to_string()))),
                    },
                    None => None,
                };
                if let Some(outcome) = outcome {
                    if let Some(entry) = inner.runtime.get_mut(&id) {
                        entry.pending = None;
                        if entry
                            .worker
                            .as_ref()
                            .is_some_and(|worker| !worker.is_alive())
                        {
                            entry.worker = None;
                        }
                    }
                    finished.push(outcome);
                }
            }
        }
        for (id, result) in finished {
            match result {
                Ok(execution) => {
                    let _ = self.apply_wasm_execution(application, &id, execution);
                }
                Err(error) => self.mark_failed(&id, error),
            }
        }
    }

    fn validate_command(
        &self,
        application: &Application,
        id: &str,
        command_id: &str,
    ) -> Result<(PluginManifest, PathBuf), String> {
        self.ensure_initialized(application);
        let (manifest, package_dir) = {
            let inner = self.inner.borrow();
            let record = inner
                .records
                .get(id)
                .ok_or_else(|| format!("插件 {id} 未安装"))?;
            (record.manifest.clone(), inner.packages_dir.join(id))
        };
        if !self.enabled(application, id) {
            return Err(format!("插件 {id} 已被禁用"));
        }
        self.verify_package_integrity(id)?;
        if let Some(error) = self.blocked_error(id) {
            self.mark_failed(id, error.clone());
            return Err(error);
        }
        if !manifest
            .contributes
            .commands
            .iter()
            .any(|command| command.id == command_id)
        {
            return Err(format!("插件 {id} 未声明命令 {command_id}"));
        }
        if let Some(failure) = self.dependency_failure(application, id) {
            self.mark_failed(id, failure.clone());
            return Err(failure);
        }
        self.ensure_contributions(application, id)?;
        Ok((manifest, package_dir))
    }

    fn apply_wasm_execution(
        &self,
        application: &Application,
        id: &str,
        execution: wasm_host::WasmExecution,
    ) -> Result<String, String> {
        for entry in &execution.logs {
            self.log(id, &entry.level, entry.message.clone());
            let message = format!("[{id}] {}", entry.message);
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
        if let Some(fuel) = execution.fuel_consumed {
            self.log(id, "debug", format!("fuel consumed: {fuel}"));
        }
        let failed = execution.result.as_ref().is_err_and(|error| {
            error.contains("instruction budget")
                || error.contains("cancelled")
                || error.starts_with("wasm trap")
        });
        {
            let mut inner = self.inner.borrow_mut();
            if let Some(entry) = inner.runtime.get_mut(id) {
                entry.pending = None;
                entry.status = if failed {
                    CanonicalPluginStatus::Failed
                } else {
                    CanonicalPluginStatus::Active
                };
                entry.last_error = execution.result.as_ref().err().cloned();
            }
        }
        execution.result
    }

    fn start_process(
        &self,
        application: &Application,
        id: &str,
        project_root: Option<PathBuf>,
    ) -> Result<(), String> {
        self.verify_package_integrity(id)?;
        if let Some(error) = self.blocked_error(id) {
            self.mark_failed(id, error.clone());
            return Err(error);
        }
        let current_sandbox_root = {
            let inner = self.inner.borrow();
            inner
                .runtime
                .get(id)
                .and_then(|entry| entry.process.as_ref())
                .and_then(|process| {
                    process
                        .is_sandboxed()
                        .then(|| process.sandboxed_project_root().map(Path::to_path_buf))
                })
        };
        if let (Some(current), Some(requested)) = (current_sandbox_root, project_root.as_deref())
            && current.as_deref() != Some(requested)
        {
            self.stop_plugin(application, id);
        }
        let (manifest, package_dir) = {
            let inner = self.inner.borrow();
            let record = inner
                .records
                .get(id)
                .ok_or_else(|| format!("插件 {id} 未安装"))?;
            (record.manifest.clone(), inner.packages_dir.join(id))
        };
        if let Some(failure) = self.dependency_failure(application, id) {
            self.mark_failed(id, failure.clone());
            return Err(failure);
        }
        let logs = {
            let mut inner = self.inner.borrow_mut();
            let entry = inner
                .runtime
                .entry(id.to_string())
                .or_insert_with(RuntimeEntry::new);
            if entry.process.is_some() {
                entry.status = CanonicalPluginStatus::Active;
                return Ok(());
            }
            entry.logs.clone()
        };
        let (sandboxed, spawned) = match &manifest.runtime {
            PluginRuntime::TrustedProcess { .. } => (
                false,
                TrustedProcessHandle::spawn(&manifest, &package_dir, logs)
                    .map(ProcessHandle::Trusted),
            ),
            PluginRuntime::SandboxedProcess { .. } => {
                let broker = SandboxBroker::new(
                    manifest.clone(),
                    project_root.clone(),
                    id.to_string(),
                    Some(self.audit_log_path()),
                    Some(application.credential_store()),
                );
                (
                    true,
                    SandboxedProcessHandle::spawn(
                        &manifest,
                        &package_dir,
                        logs,
                        project_root,
                        broker,
                    )
                    .map(ProcessHandle::Sandboxed),
                )
            }
            _ => (false, Err("插件运行类型不包含可启动进程".to_string())),
        };
        match spawned {
            Ok(process) => {
                let pid = process.pid();
                {
                    let mut inner = self.inner.borrow_mut();
                    if let Some(entry) = inner.runtime.get_mut(id) {
                        entry.process = Some(process);
                        entry.status = CanonicalPluginStatus::Active;
                        entry.last_error = None;
                    }
                }
                let kind = if sandboxed {
                    "sandboxed process"
                } else {
                    "trusted process"
                };
                self.log(id, "info", format!("{kind} running pid={pid}"));
                self.audit(
                    if sandboxed {
                        "sandboxed_process_started"
                    } else {
                        "trusted_process_started"
                    },
                    Some(id),
                    format!("pid={pid}"),
                );
                Ok(())
            }
            Err(error) => {
                if sandboxed {
                    self.audit("sandboxed_process_failed", Some(id), error.clone());
                }
                self.mark_failed(id, error.clone());
                Err(error)
            }
        }
    }

    pub fn summary(&self, application: &Application, id: &str) -> Option<CanonicalPluginSummary> {
        self.poll_background(application);
        let manifest = self
            .inner
            .borrow()
            .records
            .get(id)
            .map(|record| record.manifest.clone())?;
        self.refresh_process(id);
        let enabled = self.enabled(application, id);
        let (status, last_error, logs, pid, busy) = {
            let inner = self.inner.borrow();
            let entry = inner.runtime.get(id);
            (
                entry.map_or(CanonicalPluginStatus::Inactive, |entry| entry.status),
                entry.and_then(|entry| entry.last_error.clone()),
                entry
                    .map(|entry| {
                        let logs = entry
                            .logs
                            .lock()
                            .map(|logs| logs.clone())
                            .unwrap_or_default();
                        let start = logs.len().saturating_sub(MAX_SUMMARY_LOGS);
                        logs[start..].to_vec()
                    })
                    .unwrap_or_default(),
                entry.and_then(|entry| entry.process.as_ref().map(|process| process.pid())),
                entry.is_some_and(|entry| entry.pending.is_some()),
            )
        };
        Some(CanonicalPluginSummary {
            package_dir: self.package_dir(id),
            data_dir: self.plugin_data_dir(id),
            cache_dir: self.plugin_cache_dir(id),
            manifest,
            enabled,
            status,
            last_error,
            logs,
            pid,
            busy,
        })
    }

    pub fn summaries(&self, application: &Application) -> Vec<CanonicalPluginSummary> {
        self.poll_background(application);
        let ids: Vec<String> = self.inner.borrow().records.keys().cloned().collect();
        ids.iter()
            .filter_map(|id| self.summary(application, id))
            .collect()
    }

    /// 插件页使用的目录条目（与运行时插件共用 `PluginOrigin::Runtime` 分区）。
    pub fn catalog_descriptors(&self) -> Vec<CatalogDescriptor> {
        self.inner
            .borrow()
            .records
            .values()
            .map(|record| self.summary_catalog_descriptor(record))
            .collect()
    }

    pub fn dependency_diagnostics(&self, application: &Application) -> Vec<DependencyDiagnostic> {
        let resolution = self.resolution(application);
        let canonical_ids: BTreeSet<String> = self.inner.borrow().records.keys().cloned().collect();
        resolution
            .failures
            .into_iter()
            .filter(|failure| canonical_ids.contains(failure.plugin.0))
            .map(|failure| DependencyDiagnostic {
                plugin: failure.plugin.0.to_string(),
                message: failure.message,
            })
            .collect()
    }

    fn summary_catalog_descriptor(&self, record: &StoredPlugin) -> CatalogDescriptor {
        CatalogDescriptor {
            id: PluginId::interned(&record.manifest.id),
            name: record.manifest.name.clone(),
            version: record.manifest.version.to_string(),
            origin: PluginOrigin::Runtime,
            enabled: true,
            dependencies: record
                .manifest
                .dependencies
                .iter()
                .map(|dependency| CatalogDependency {
                    id: PluginId::interned(&dependency.id),
                    optional: dependency.optional,
                    min_version: dependency.min_version.as_ref().map(ToString::to_string),
                    max_version: dependency.max_version.as_ref().map(ToString::to_string),
                })
                .collect(),
            api_version: Some(record.manifest.api_version),
            validation_error: None,
        }
    }

    fn resolution(&self, application: &Application) -> crate::plugin::CatalogResolution {
        let mut catalog = application.plugin_catalog();
        catalog.add_runtime(
            self.inner
                .borrow()
                .records
                .values()
                .map(|record| self.summary_catalog_descriptor(record))
                .collect::<Vec<_>>(),
        );
        let disabled: BTreeSet<String> = application
            .disabled_plugin_ids()
            .unwrap_or_default()
            .into_iter()
            .collect();
        catalog.resolve_supported(&disabled, &[keyide_plugin_api::PLUGIN_API_VERSION])
    }

    fn dependency_failure(&self, application: &Application, id: &str) -> Option<String> {
        self.resolution(application)
            .failures
            .into_iter()
            .find(|failure| failure.plugin.0 == id)
            .map(|failure| format!("依赖不满足: {}", failure.message))
    }

    fn blocked_error(&self, id: &str) -> Option<String> {
        self.inner.borrow().blocked.get(id).cloned()
    }

    fn verify_package_integrity(&self, id: &str) -> Result<(), String> {
        let (package_dir, expected) = {
            let inner = self.inner.borrow();
            let Some(record) = inner.records.get(id) else {
                return Err(format!("插件 {id} 未安装"));
            };
            (inner.packages_dir.join(id), record.integrity.clone())
        };
        match integrity::verify_integrity(&package_dir, &expected) {
            Ok(()) => Ok(()),
            Err(error) => {
                let message = format!("{id}: {error}");
                {
                    let mut inner = self.inner.borrow_mut();
                    inner.blocked.insert(id.to_string(), message.clone());
                }
                self.mark_failed(id, message.clone());
                Err(message)
            }
        }
    }

    fn ensure_contributions(&self, application: &Application, id: &str) -> Result<(), String> {
        self.verify_package_integrity(id)?;
        if let Some(error) = self.blocked_error(id) {
            self.mark_failed(id, error.clone());
            return Err(error);
        }
        let (manifest, package_dir, already) = {
            let inner = self.inner.borrow();
            let record = inner
                .records
                .get(id)
                .ok_or_else(|| format!("插件 {id} 未安装"))?;
            (
                record.manifest.clone(),
                inner.packages_dir.join(id),
                inner
                    .runtime
                    .get(id)
                    .and_then(|entry| entry.receipt.as_ref())
                    .is_some(),
            )
        };
        if already {
            return Ok(());
        }
        let owner = crate::contribution::ContributionOwner::new(
            PluginId::interned(&manifest.id),
            manifest.name.clone(),
        )
        .with_description(manifest.description.clone());
        let batch = build_contribution_batch(&manifest, &package_dir);
        match application
            .contribution_pipeline()
            .apply(application, &owner, &batch)
        {
            Ok(receipt) => {
                let mut inner = self.inner.borrow_mut();
                let entry = inner
                    .runtime
                    .entry(id.to_string())
                    .or_insert_with(RuntimeEntry::new);
                entry.receipt = Some(receipt);
                Ok(())
            }
            Err(error) => {
                self.mark_failed(id, error.to_string());
                Err(error.to_string())
            }
        }
    }

    fn activate_if_needed(&self, application: &Application, id: &str, force: bool) {
        let manifest = {
            let inner = self.inner.borrow();
            let Some(record) = inner.records.get(id) else {
                return;
            };
            record.manifest.clone()
        };
        if !self.enabled(application, id) {
            return;
        }
        if self.verify_package_integrity(id).is_err() {
            return;
        }
        if let Some(error) = self.blocked_error(id) {
            self.mark_failed(id, error);
            return;
        }
        if let Some(failure) = self.dependency_failure(application, id) {
            self.mark_failed(id, failure);
            return;
        }
        let startup = manifest
            .activation
            .iter()
            .any(|rule| matches!(rule, keyide_plugin_api::PluginActivation::Startup));
        match &manifest.runtime {
            PluginRuntime::Declarative => {
                self.set_status(id, CanonicalPluginStatus::Active, None);
            }
            PluginRuntime::Wasm { .. } => {
                if !startup && !force {
                    return;
                }
                let package_dir = self.package_dir(id);
                match wasm_host::validate_component(&manifest, &package_dir) {
                    Ok(()) => self.set_status(id, CanonicalPluginStatus::Active, None),
                    Err(error) => self.mark_failed(id, error),
                }
            }
            PluginRuntime::TrustedProcess { .. } | PluginRuntime::SandboxedProcess { .. } => {
                if !startup && !force {
                    return;
                }
                {
                    let inner = self.inner.borrow();
                    if inner
                        .runtime
                        .get(id)
                        .and_then(|entry| entry.process.as_ref())
                        .is_some()
                    {
                        return;
                    }
                }
                let _ = self.start_process(application, id, default_project_root(application));
            }
        }
    }

    fn reconcile(&self, application: &Application) {
        let ids: Vec<String> = self.inner.borrow().records.keys().cloned().collect();
        for id in &ids {
            if self.enabled(application, id)
                && let Err(error) = self.ensure_contributions(application, id)
            {
                self.mark_failed(id, error);
            }
        }
        for id in &ids {
            if self.enabled(application, id) {
                self.activate_if_needed(application, id, false);
            }
        }
    }

    fn reconcile_dependencies(&self, application: &Application) {
        let resolution = self.resolution(application);
        let failures: BTreeMap<String, String> = resolution
            .failures
            .iter()
            .filter(|failure| {
                let id = failure.plugin.0;
                self.inner.borrow().records.contains_key(id)
            })
            .map(|failure| {
                (
                    failure.plugin.0.to_string(),
                    format!("依赖不满足: {}", failure.message),
                )
            })
            .collect();
        for (id, message) in &failures {
            if self.enabled(application, id) {
                self.mark_failed(id, message.clone());
            }
        }
        let failed_with_dependency: Vec<String> = {
            let inner = self.inner.borrow();
            inner
                .runtime
                .iter()
                .filter(|(id, entry)| {
                    !failures.contains_key(*id)
                        && entry
                            .last_error
                            .as_deref()
                            .is_some_and(|error| error.contains("依赖"))
                })
                .map(|(id, _)| id.clone())
                .collect()
        };
        for id in failed_with_dependency {
            if resolution.is_loaded(PluginId::interned(&id)) {
                self.set_status(&id, CanonicalPluginStatus::Inactive, None);
                self.activate_if_needed(application, &id, false);
            }
        }
    }

    fn stop_and_withdraw(&self, application: &Application, id: &str) {
        let (process, worker, receipt) = {
            let mut inner = self.inner.borrow_mut();
            let Some(entry) = inner.runtime.get_mut(id) else {
                return;
            };
            entry.status = CanonicalPluginStatus::Stopped;
            if let Some(pending) = entry.pending.take() {
                pending.cancel.store(true, Ordering::SeqCst);
            }
            (
                entry.process.take(),
                entry.worker.take(),
                entry.receipt.take(),
            )
        };
        drop(worker);
        if let Some(mut process) = process {
            let kind = if process.is_sandboxed() {
                "sandboxed process"
            } else {
                "trusted process"
            };
            let reason = process.stop();
            self.log(id, "info", format!("{kind} stopped: {reason}"));
        }
        if let Some(receipt) = receipt {
            application
                .contribution_pipeline()
                .rollback(application, &receipt);
        }
    }

    fn refresh_process(&self, id: &str) {
        let (reason, sandboxed) = {
            let mut inner = self.inner.borrow_mut();
            let Some(entry) = inner.runtime.get_mut(id) else {
                return;
            };
            let Some(process) = entry.process.as_mut() else {
                return;
            };
            let Some(reason) = process.try_wait() else {
                return;
            };
            let sandboxed = process.is_sandboxed();
            entry.process = None;
            let success = reason.contains("exit code 0");
            entry.status = if success {
                CanonicalPluginStatus::Stopped
            } else {
                CanonicalPluginStatus::Failed
            };
            entry.last_error = if success {
                None
            } else {
                Some(format!("进程退出: {reason}"))
            };
            (reason, sandboxed)
        };
        let kind = if sandboxed {
            "sandboxed process"
        } else {
            "trusted process"
        };
        self.log(id, "info", format!("{kind} exited: {reason}"));
        self.audit(
            if sandboxed {
                "sandboxed_process_exited"
            } else {
                "trusted_process_exited"
            },
            Some(id),
            &reason,
        );
    }

    fn mark_failed(&self, id: &str, error: String) {
        self.set_status(id, CanonicalPluginStatus::Failed, Some(error));
    }

    fn set_status(&self, id: &str, status: CanonicalPluginStatus, error: Option<String>) {
        let mut inner = self.inner.borrow_mut();
        let entry = inner
            .runtime
            .entry(id.to_string())
            .or_insert_with(RuntimeEntry::new);
        entry.status = status;
        entry.last_error = error;
    }

    fn log(&self, id: &str, level: &str, message: impl Into<String>) {
        let (logs, logs_dir) = {
            let mut inner = self.inner.borrow_mut();
            let entry = inner
                .runtime
                .entry(id.to_string())
                .or_insert_with(RuntimeEntry::new);
            (entry.logs.clone(), inner.logs_dir.clone())
        };
        let message = message.into();
        plugin_audit::append_plugin_log(&logs_dir.join(log_file_name(id)), level, &message);
        push_log_shared(
            &logs,
            PluginLogEntry {
                level: level.to_string(),
                message,
            },
        );
    }

    fn persist_state(&self) -> Result<(), String> {
        let (path, file) = {
            let inner = self.inner.borrow();
            (
                inner.state_path.clone(),
                StateFile {
                    schema_version: STATE_VERSION,
                    plugins: inner.records.values().cloned().collect(),
                },
            )
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("无法创建插件状态目录 {}: {error}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(&file)
            .map_err(|error| format!("序列化插件状态失败: {error}"))?;
        atomic_write(&path, |output| {
            std::io::Write::write_all(output, json.as_bytes())
        })
        .map_err(|error| format!("写入插件状态 {} 失败: {error}", path.display()))
    }
}

fn log_file_name(id: &str) -> String {
    let sanitized: String = id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    format!("{sanitized}.log")
}

fn directory_size(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.is_file() {
        return metadata.len();
    }
    if !metadata.is_dir() {
        return 0;
    }
    fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| directory_size(&entry.path()))
                .sum()
        })
        .unwrap_or(0)
}

fn load_repositories(path: &Path) -> (Vec<String>, Option<u64>) {
    let Ok(text) = fs::read_to_string(path) else {
        return (Vec::new(), None);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return (Vec::new(), None);
    };
    let sources = value
        .get("sources")
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::trim))
                .filter(|source| !source.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let interval = value
        .get("refreshIntervalSeconds")
        .and_then(|value| value.as_u64());
    (sources, interval)
}

fn read_tail_lines(path: &Path, limit: usize) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.len() > limit {
        lines.drain(..lines.len() - limit);
    }
    lines
}

fn load_update_cache(path: &Path) -> (Vec<RepositoryUpdate>, Vec<String>) {
    let Ok(text) = fs::read_to_string(path) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return (Vec::new(), Vec::new());
    };
    let updates = value
        .get("updates")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    let errors = value
        .get("errors")
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    (updates, errors)
}

fn repository_cache_entry_matches(name: &str, id: &str) -> bool {
    let base = name
        .strip_suffix(".keyplugin.sig")
        .or_else(|| name.strip_suffix(".keyplugin"));
    let Some(base) = base else {
        return false;
    };
    let Some(version) = base.strip_prefix(&format!("{id}-")) else {
        return false;
    };
    PluginVersion::parse(version).is_ok()
}

fn write_update_cache(cache_path: &Path, updates: &[RepositoryUpdate], errors: &[String]) {
    let document = serde_json::json!({
        "schemaVersion": 1,
        "updates": updates,
        "errors": errors,
    });
    if let Ok(json) = serde_json::to_string_pretty(&document) {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = atomic_write(cache_path, |output| {
            std::io::Write::write_all(output, json.as_bytes())
        });
    }
}

fn refresh_repositories(
    client: &repository::RepositoryClient,
    sources: &[String],
    installed: &[(String, String)],
    cache_path: &Path,
    revision: &AtomicU64,
) -> Vec<RepositoryUpdate> {
    let mut best: BTreeMap<String, RepositoryUpdate> = BTreeMap::new();
    let mut errors = Vec::new();
    for source in sources {
        match client.check_updates(source, installed) {
            Ok(updates) => {
                for update in updates {
                    let replace = match best.get(&update.plugin_id) {
                        Some(existing) => match (
                            PluginVersion::parse(&update.available_version),
                            PluginVersion::parse(&existing.available_version),
                        ) {
                            (Ok(new), Ok(old)) => new > old,
                            _ => true,
                        },
                        None => true,
                    };
                    if replace {
                        best.insert(update.plugin_id.clone(), update);
                    }
                }
            }
            Err(error) => {
                let message = format!("{source}: {error}");
                if let Some(parent) = cache_path.parent() {
                    plugin_audit::append_audit(
                        &parent.join(plugin_audit::AUDIT_LOG_FILE),
                        "repository_check_failed",
                        None,
                        &message,
                    );
                }
                errors.push(message);
            }
        }
    }
    let updates: Vec<RepositoryUpdate> = best.into_values().collect();
    write_update_cache(cache_path, &updates, &errors);
    revision.fetch_add(1, Ordering::SeqCst);
    updates
}

fn load_trusted_publishers(
    path: &Path,
) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, Vec<String>>) {
    let mut active = BTreeMap::new();
    let mut revoked = BTreeMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return (active, revoked);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return (active, revoked);
    };
    if let Some(map) = value.get("publishers").and_then(|value| value.as_object()) {
        for (publisher, entry) in map {
            let mut keys = Vec::new();
            match entry {
                serde_json::Value::String(key) => {
                    if keyide_plugin_signing::validate_public_key(key.trim()).is_ok() {
                        keys.push(key.trim().to_string());
                    }
                }
                serde_json::Value::Array(items) => {
                    for item in items {
                        if let Some(key) = item.as_str()
                            && keyide_plugin_signing::validate_public_key(key.trim()).is_ok()
                            && !keys.iter().any(|existing| existing == key.trim())
                        {
                            keys.push(key.trim().to_string());
                        }
                    }
                }
                _ => {}
            }
            if !keys.is_empty() {
                active.insert(publisher.clone(), keys);
            }
        }
    }
    if let Some(map) = value.get("revoked").and_then(|value| value.as_object()) {
        for (publisher, entry) in map {
            let keys = match entry {
                serde_json::Value::String(key) => vec![key.trim().to_string()],
                serde_json::Value::Array(items) => items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::trim))
                    .filter(|key| keyide_plugin_signing::validate_public_key(key).is_ok())
                    .map(str::to_string)
                    .collect(),
                _ => Vec::new(),
            };
            if !keys.is_empty() {
                revoked.insert(publisher.clone(), keys);
            }
        }
    }
    (active, revoked)
}

fn load_state(inner: &mut Inner) {
    let text = match fs::read_to_string(&inner.state_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            inner.state_error = Some(format!(
                "读取插件状态 {} 失败: {error}",
                inner.state_path.display()
            ));
            return;
        }
    };
    let file: StateFile = match serde_json::from_str(&text) {
        Ok(file) => file,
        Err(error) => {
            inner.state_error = Some(format!(
                "解析插件状态 {} 失败: {error}",
                inner.state_path.display()
            ));
            return;
        }
    };
    if file.schema_version != 1 && file.schema_version != STATE_VERSION {
        inner.state_error = Some(format!(
            "不支持的插件状态版本 {}（需要 {STATE_VERSION}）",
            file.schema_version
        ));
        return;
    }
    if file.schema_version < STATE_VERSION {
        inner.needs_state_migration = true;
    }
    for mut record in file.plugins {
        let id = record.manifest.id.clone();
        let mut problems = Vec::new();
        if let Err(error) = check_compatibility(&record.manifest, HOST_CONTRACT) {
            problems.push(error.to_string());
        }
        problems.extend(
            validate_manifest(&record.manifest)
                .iter()
                .map(ToString::to_string),
        );
        if record.granted_permissions != record.manifest.permissions {
            problems.push("已授予权限与清单不一致，请重新安装并授权".to_string());
        }
        let package_dir = inner.packages_dir.join(&id);
        if !package_dir.join(MANIFEST_FILE_NAME).is_file() {
            problems.push(format!("插件包目录缺少 {MANIFEST_FILE_NAME}"));
        } else if record.integrity.is_locked() {
            if let Err(error) = integrity::verify_integrity(&package_dir, &record.integrity) {
                problems.push(error);
            }
        } else {
            // v1 状态没有完整性基线：以当前已安装目录建立基线并迁移到 v2。
            match integrity::compute_integrity(&package_dir) {
                Ok(value) => {
                    record.integrity = value;
                    inner.needs_state_migration = true;
                }
                Err(error) => problems.push(format!("无法建立完整性基线: {error}")),
            }
        }
        if !problems.is_empty() {
            let message = format!("{id}: {}", problems.join("; "));
            inner.load_failures.push(message.clone());
            inner.blocked.insert(id.clone(), message.clone());
        }
        inner.records.insert(id.clone(), record);
        inner.runtime.insert(id.clone(), RuntimeEntry::new());
        if let Some(message) = inner.blocked.get(&id).cloned()
            && let Some(entry) = inner.runtime.get_mut(&id)
        {
            entry.status = CanonicalPluginStatus::Failed;
            entry.last_error = Some(message);
        }
    }
}
fn default_project_root(application: &Application) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = application
        .projects()
        .into_iter()
        .filter(|project| project.is_trusted())
        .filter_map(|project| project.root().map(Path::to_path_buf))
        .collect();
    if roots.len() == 1 { roots.pop() } else { None }
}

fn executable_summary(manifest: &PluginManifest) -> Vec<String> {
    let mut executables = Vec::new();
    if let PluginRuntime::TrustedProcess { program, args, .. }
    | PluginRuntime::SandboxedProcess { program, args, .. } = &manifest.runtime
    {
        executables.push(
            format!("runtime: {program} {}", args.join(" "))
                .trim()
                .to_string(),
        );
    }
    for language in &manifest.contributes.languages {
        if let Some(server) = &language.server {
            executables.push(
                format!(
                    "language server: {} {}",
                    server.command,
                    server.args.join(" ")
                )
                .trim()
                .to_string(),
            );
        }
    }
    for adapter in &manifest.contributes.debug_adapters {
        executables.push(
            format!(
                "debug adapter: {} {}",
                adapter.command,
                adapter.args.join(" ")
            )
            .trim()
            .to_string(),
        );
    }
    executables
}

impl Application {
    /// 应用级规范第三方插件管理器。
    pub fn canonical_plugins(&self) -> Rc<CanonicalPluginManager> {
        self.services()
            .get::<CanonicalPluginManager>()
            .expect("CanonicalPluginManager 在 Application::new 中注册")
    }
}

pub(crate) fn install_application_services(application: &Application) {
    application
        .services()
        .register(CanonicalPluginManager::new(application.config_dir()));
}
