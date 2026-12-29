//! 第三方规范插件管理器（Phase 1）：本地安装/卸载/升级、权限确认计划、贡献装配、
//! Wasm 组件与受信任进程生命周期、依赖诊断和日志。
//!
//! 与旧的 `ExtensionHostService`（JSON-RPC 进程兼容链路）并行存在；本模块只消费
//! `keyide-plugin-api` 的规范清单与 `.keyplugin` 包，使用统一的 `ContributionPipeline`
//! 装配贡献。

pub mod contributions;
pub mod source;
#[cfg(test)]
mod tests;
pub mod trusted;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use keyide_base::atomic_file::atomic_write;
use keyide_plugin_api::{
    HOST_CONTRACT, MANIFEST_FILE_NAME, PluginManifest, PluginPermission, PluginRuntime,
    check_compatibility, validate_manifest,
};
use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extension_host::canonical::contributions::build_contribution_batch;
use crate::extension_host::canonical::source::{extract_source, inspect_source};
use crate::extension_host::canonical::trusted::TrustedProcessHandle;
use crate::extension_host::contribution::ContributionReceipt;
use crate::extension_host::wasm_host;
use crate::plugin::{CatalogDependency, CatalogDescriptor, PluginId, PluginOrigin};

const MANAGER_DIR: &str = "plugin-manager";
const PACKAGES_DIR: &str = "packages";
const DATA_DIR: &str = "data";
const CACHE_DIR: &str = "cache";
const STATE_FILE: &str = "state.json";
const STATE_VERSION: u32 = 1;
const MAX_LOG_ENTRIES: usize = 120;
const MAX_SUMMARY_LOGS: usize = 30;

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
}

impl InstallPlan {
    pub fn is_trusted_process(&self) -> bool {
        matches!(self.manifest.runtime, PluginRuntime::TrustedProcess { .. })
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
}

impl CanonicalPluginSummary {
    pub fn runtime_kind(&self) -> &'static str {
        match &self.manifest.runtime {
            PluginRuntime::Declarative => "declarative",
            PluginRuntime::Wasm { .. } => "wasm",
            PluginRuntime::TrustedProcess { .. } => "trusted_process",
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
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct StateFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    plugins: Vec<StoredPlugin>,
}

struct RuntimeEntry {
    status: CanonicalPluginStatus,
    last_error: Option<String>,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
    process: Option<TrustedProcessHandle>,
    receipt: Option<ContributionReceipt>,
}

impl RuntimeEntry {
    fn new() -> Self {
        Self {
            status: CanonicalPluginStatus::Inactive,
            last_error: None,
            logs: Arc::new(Mutex::new(Vec::new())),
            process: None,
            receipt: None,
        }
    }
}

struct Inner {
    packages_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    state_path: PathBuf,
    records: BTreeMap<String, StoredPlugin>,
    runtime: BTreeMap<String, RuntimeEntry>,
    load_failures: Vec<String>,
    blocked: BTreeMap<String, String>,
    state_error: Option<String>,
    initialized: bool,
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
        let mut inner = Inner {
            packages_dir,
            data_dir,
            cache_dir,
            state_path,
            records: BTreeMap::new(),
            runtime: BTreeMap::new(),
            load_failures: Vec::new(),
            blocked: BTreeMap::new(),
            state_error: None,
            initialized: false,
        };
        load_state(&mut inner);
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
        Ok(InstallPlan {
            executables: executable_summary(&manifest),
            manifest,
            source: source.to_path_buf(),
            is_upgrade,
            previous_version,
            added_permissions,
        })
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
        }
        let _ = fs::remove_dir_all(&backup);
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
        let _ = self.ensure_contributions(application, id);
        self.activate_if_needed(application, id, false);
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
        let process = {
            let mut inner = self.inner.borrow_mut();
            let Some(entry) = inner.runtime.get_mut(id) else {
                return false;
            };
            entry.status = CanonicalPluginStatus::Stopped;
            entry.last_error = None;
            entry.process.take()
        };
        if let Some(mut process) = process {
            let reason = process.stop();
            self.log(id, "info", format!("trusted process stopped: {reason}"));
        }
        true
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
        match &manifest.runtime {
            PluginRuntime::Declarative => Err(format!(
                "声明式插件 {id} 的命令 {command_id} 没有可执行处理器"
            )),
            PluginRuntime::Wasm { .. } => {
                self.log(id, "info", format!("execute command {command_id}"));
                let execution = wasm_host::execute_component(
                    application,
                    &manifest,
                    &package_dir,
                    project_root,
                    command_id,
                );
                match execution {
                    Ok(execution) => {
                        for entry in &execution.logs {
                            self.log(id, &entry.level, entry.message.clone());
                        }
                        if let Some(fuel) = execution.fuel_consumed {
                            self.log(id, "debug", format!("fuel consumed: {fuel}"));
                        }
                        let trapped = execution.result.as_ref().is_err_and(|error| {
                            error.contains("instruction budget") || error.starts_with("wasm trap")
                        });
                        {
                            let mut inner = self.inner.borrow_mut();
                            if let Some(entry) = inner.runtime.get_mut(id) {
                                entry.status = if trapped {
                                    CanonicalPluginStatus::Failed
                                } else {
                                    CanonicalPluginStatus::Active
                                };
                                entry.last_error = execution.result.as_ref().err().cloned();
                            }
                        }
                        execution.result
                    }
                    Err(error) => {
                        self.mark_failed(id, error.clone());
                        Err(error)
                    }
                }
            }
            PluginRuntime::TrustedProcess { .. } => {
                self.start_trusted_process(application, id)?;
                Ok(format!("trusted process for {id} started"))
            }
        }
    }

    fn start_trusted_process(&self, application: &Application, id: &str) -> Result<(), String> {
        if let Some(error) = self.blocked_error(id) {
            self.mark_failed(id, error.clone());
            return Err(error);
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
        match TrustedProcessHandle::spawn(&manifest, &package_dir, logs) {
            Ok(process) => {
                let pid = process.pid;
                {
                    let mut inner = self.inner.borrow_mut();
                    if let Some(entry) = inner.runtime.get_mut(id) {
                        entry.process = Some(process);
                        entry.status = CanonicalPluginStatus::Active;
                        entry.last_error = None;
                    }
                }
                self.log(id, "info", format!("trusted process running pid={pid}"));
                Ok(())
            }
            Err(error) => {
                self.mark_failed(id, error.clone());
                Err(error)
            }
        }
    }

    pub fn summary(&self, application: &Application, id: &str) -> Option<CanonicalPluginSummary> {
        let manifest = self
            .inner
            .borrow()
            .records
            .get(id)
            .map(|record| record.manifest.clone())?;
        self.refresh_process(id);
        let enabled = self.enabled(application, id);
        let (status, last_error, logs, pid) = {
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
                entry.and_then(|entry| entry.process.as_ref().map(|process| process.pid)),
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
        })
    }

    pub fn summaries(&self, application: &Application) -> Vec<CanonicalPluginSummary> {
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

    fn ensure_contributions(&self, application: &Application, id: &str) -> Result<(), String> {
        if let Some(error) = self.blocked_error(id) {
            self.mark_failed(id, error.clone());
            return Err(error);
        }
        let (manifest, already) = {
            let inner = self.inner.borrow();
            let record = inner
                .records
                .get(id)
                .ok_or_else(|| format!("插件 {id} 未安装"))?;
            (
                record.manifest.clone(),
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
        let batch = build_contribution_batch(&manifest);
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
            PluginRuntime::TrustedProcess { .. } => {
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
                let _ = self.start_trusted_process(application, id);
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
        let (process, receipt) = {
            let mut inner = self.inner.borrow_mut();
            let Some(entry) = inner.runtime.get_mut(id) else {
                return;
            };
            entry.status = CanonicalPluginStatus::Stopped;
            (entry.process.take(), entry.receipt.take())
        };
        if let Some(mut process) = process {
            let reason = process.stop();
            self.log(id, "info", format!("trusted process stopped: {reason}"));
        }
        if let Some(receipt) = receipt {
            application
                .contribution_pipeline()
                .rollback(application, &receipt);
        }
    }

    fn refresh_process(&self, id: &str) {
        let reason = {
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
            reason
        };
        self.log(id, "info", format!("trusted process exited: {reason}"));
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
        let logs = {
            let mut inner = self.inner.borrow_mut();
            let entry = inner
                .runtime
                .entry(id.to_string())
                .or_insert_with(RuntimeEntry::new);
            entry.logs.clone()
        };
        let message = message.into();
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
    if file.schema_version != STATE_VERSION {
        inner.state_error = Some(format!(
            "不支持的插件状态版本 {}（需要 {STATE_VERSION}）",
            file.schema_version
        ));
        return;
    }
    for record in file.plugins {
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

fn executable_summary(manifest: &PluginManifest) -> Vec<String> {
    let mut executables = Vec::new();
    if let PluginRuntime::TrustedProcess { program, args, .. } = &manifest.runtime {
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
