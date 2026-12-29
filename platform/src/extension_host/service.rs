//! 运行时插件服务与贡献装配（INF-P2.2a / PLG-2）。
//!
//! [`ExtensionHostService`] 注册为 [`Application`] 服务：登记外部插件清单、解析依赖/版本、
//! 维护宿主生命周期状态（未激活/启动中/运行中/失败/已停止）、物化 v2 清单静态贡献、对账
//! 握手动态贡献并驱动统一 [`ContributionPipeline`]。所有贡献先整批校验，经 owner 回执应用与
//! 撤回；静态贡献在宿主崩溃/停止后仍保留（可重试激活），禁用插件或卸载时才撤回。

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use keyide_base::atomic_file::atomic_write;
use serde_json::{Value, json};

use crate::application::{Application, Project, ProjectId};
use crate::commands::{self, CommandContext, CommandContribution, CommandPlace};
use crate::contribution::{
    ContributionBatch, ContributionOwner, ContributionReceipt, SettingContribution,
    SettingValueKind,
};
use crate::debugger::{DebugAdapterConfig, DebugAdapterDescriptor};
use crate::extension_host::client::{ExtensionHostClient, HostError};
use crate::extension_host::manifest::{
    self, ActivationRule, ActivationTrigger, EXTENSION_HOST_API_VERSION_V2, ManifestLoadFailure,
    ManifestLoadReport, RuntimeContributionCounts, RuntimePermission, RuntimePluginDescriptor,
    RuntimePluginResolution, RuntimePluginUpdate, RuntimePluginUpdateKind,
    SUPPORTED_EXTENSION_HOST_API_VERSIONS, Version,
};
use crate::extension_host::protocol::{
    CommandExecuteParams, DidChangeConfigurationParams, HostContributions,
    HostFileTypeContribution, HostSettingKind, InitializeParams, InitializeResult,
    METHOD_COMMAND_EXECUTE, METHOD_DID_CHANGE_CONFIGURATION,
};
use crate::extension_host::sandbox::HostSandboxPolicy;
use crate::file_types::{FileTypeDescriptor, FileTypeId};
use crate::language::{LanguageDescriptor, LanguageServerConfig};
use crate::plugin::{CatalogDescriptor, PluginId};
use crate::settings::SettingsSubscription;
use crate::vfs::FileType;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HostStatus {
    /// v2 延迟激活插件已物化静态清单但尚未启动宿主进程。
    Inactive,
    Starting,
    Running,
    Failed,
    Stopped,
}

/// 一个运行时插件宿主的可观测快照（诊断包/设置/测试消费）。
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HostSnapshot {
    pub plugin_id: String,
    pub status: HostStatus,
    pub host_name: Option<String>,
    pub host_version: Option<String>,
    pub api_version: Option<u32>,
    pub command_count: usize,
    pub setting_count: usize,
    pub language_count: usize,
    pub debug_adapter_count: usize,
    #[serde(default)]
    pub file_type_count: usize,
    #[serde(default)]
    pub activation_rules: Vec<ActivationRule>,
    #[serde(default)]
    pub static_counts: RuntimeContributionCounts,
    #[serde(default)]
    pub last_activation: Option<String>,
    pub last_error: Option<String>,
}

impl HostSnapshot {
    fn empty(plugin_id: &str, status: HostStatus) -> Self {
        Self {
            plugin_id: plugin_id.to_string(),
            status,
            host_name: None,
            host_version: None,
            api_version: None,
            command_count: 0,
            setting_count: 0,
            language_count: 0,
            debug_adapter_count: 0,
            file_type_count: 0,
            activation_rules: Vec::new(),
            static_counts: RuntimeContributionCounts::default(),
            last_activation: None,
            last_error: None,
        }
    }

    fn for_descriptor(descriptor: &RuntimePluginDescriptor, status: HostStatus) -> Self {
        let mut snapshot = Self::empty(&descriptor.id, status);
        snapshot.activation_rules = descriptor.effective_activation();
        snapshot.static_counts = descriptor.static_contribution_counts();
        snapshot
    }
}

/// 一次成功握手后实际生效的贡献摘要；持有的设置订阅在 Drop 时解除。
pub struct AppliedContributions {
    pub plugin_id: String,
    pub command_ids: Vec<String>,
    pub setting_keys: Vec<String>,
    pub language_ids: Vec<String>,
    pub file_type_ids: Vec<String>,
    pub debug_adapter_ids: Vec<String>,
    _subscriptions: Vec<SettingsSubscription>,
}

/// 宿主激活回调（由产品 Extension Host Runtime 安装；平台自身不依赖 GPUI）。
/// The project is the command's project, not whichever window happens to be active.
pub type ActivationHook = Rc<
    dyn Fn(
        &Application,
        Option<&Project>,
        &str,
        ActivationTrigger,
        Option<&mut dyn Any>,
    ) -> Result<(), String>,
>;

pub const EXTENSIONS_STATE_FILE: &str = "extensions-state.json";
pub const EXTENSIONS_STATE_VERSION: u32 = 1;

/// 单个运行时插件已登记版本（更新管理持久化记录）。
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InstalledRuntimeVersion {
    pub last_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct RuntimePluginsStateFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    installed: BTreeMap<String, InstalledRuntimeVersion>,
}

/// 已装配动态贡献的撤回记录：保留贡献流水线回执，宿主失败/停止/重启时按回执逆序撤回
/// 动态 sink 贡献；静态清单贡献随后重新物化，避免同 owner 回滚误删静态贡献。
struct AppliedHostRecord {
    receipt: ContributionReceipt,
    dynamic: bool,
}

#[derive(Default)]
struct ServiceState {
    descriptors: Vec<RuntimePluginDescriptor>,
    manifest_failures: Vec<ManifestLoadFailure>,
    hosts: BTreeMap<String, HostSnapshot>,
    applied: BTreeMap<String, AppliedHostRecord>,
    static_receipts: BTreeMap<String, ContributionReceipt>,
    pending_commands: BTreeMap<String, Vec<(Option<ProjectId>, CommandExecuteParams)>>,
    activation_hook: Option<ActivationHook>,
    installed: BTreeMap<String, InstalledRuntimeVersion>,
    updates: Vec<manifest::RuntimePluginUpdate>,
    state_path: Option<PathBuf>,
    state_error: Option<String>,
}

struct ServiceInner {
    state: RefCell<ServiceState>,
}

/// 应用级运行时插件/Extension Host 服务。
#[derive(Clone)]
pub struct ExtensionHostService {
    inner: Rc<ServiceInner>,
}

impl Default for ExtensionHostService {
    fn default() -> Self {
        Self::new()
    }
}

impl ExtensionHostService {
    pub fn new() -> Self {
        Self::with_optional_state_path(None)
    }

    /// 带持久化状态文件的运行时插件服务（应用中为 `data/options/extensions-state.json`）。
    /// 文件损坏/版本不符/读取失败时退回空状态并保留 `state_error` 可观测。
    pub fn with_state_path(path: impl Into<PathBuf>) -> Self {
        Self::with_optional_state_path(Some(path.into()))
    }

    fn with_optional_state_path(state_path: Option<PathBuf>) -> Self {
        let (installed, state_error) = match &state_path {
            Some(path) => load_installed_state(path),
            None => (BTreeMap::new(), None),
        };
        Self {
            inner: Rc::new(ServiceInner {
                state: RefCell::new(ServiceState {
                    installed,
                    state_path,
                    state_error,
                    ..ServiceState::default()
                }),
            }),
        }
    }

    /// 扫描并登记清单目录（`*.json`）；目录不存在视为无运行时插件。
    /// 同时按持久化版本记录升级/降级并写回状态文件，返回本次检测到的 `updates`。
    pub fn load_manifests_from_dir(&self, dir: &Path) -> ManifestLoadReport {
        let mut report = manifest::load_manifest_dir(dir);
        let mut accepted = Vec::new();
        let mut duplicate_failures = Vec::new();
        let mut updates = Vec::new();
        let mut installed_changed = false;
        {
            let mut state = self.inner.state.borrow_mut();
            for descriptor in report.descriptors.drain(..) {
                if state
                    .descriptors
                    .iter()
                    .any(|existing| existing.id == descriptor.id)
                {
                    duplicate_failures.push(ManifestLoadFailure {
                        path: dir.to_path_buf(),
                        message: format!("运行时插件 id 重复: {}", descriptor.id),
                    });
                } else {
                    let (changed, update) = record_loaded_version(&mut state, &descriptor);
                    installed_changed |= changed;
                    if let Some(update) = update {
                        updates.push(update);
                    }
                    state.descriptors.push(descriptor.clone());
                    accepted.push(descriptor);
                }
            }
            state
                .manifest_failures
                .extend(report.failures.iter().cloned());
            state
                .manifest_failures
                .extend(duplicate_failures.iter().cloned());
        }
        if installed_changed {
            self.persist_state();
        }
        report.descriptors = accepted;
        report.failures.extend(duplicate_failures);
        report.updates = updates;
        report
    }

    /// 本次进程内观测到的运行时插件版本变更（升级/降级）列表。
    pub fn updates(&self) -> Vec<RuntimePluginUpdate> {
        self.inner.state.borrow().updates.clone()
    }

    /// 某个运行时插件本次登记的版本变化记录。
    pub fn plugin_update(&self, plugin_id: &str) -> Option<RuntimePluginUpdate> {
        self.inner
            .state
            .borrow()
            .updates
            .iter()
            .rev()
            .find(|update| update.plugin_id == plugin_id)
            .cloned()
    }

    pub fn installed_version(&self, plugin_id: &str) -> Option<InstalledRuntimeVersion> {
        self.inner.state.borrow().installed.get(plugin_id).cloned()
    }

    /// 状态文件读写/解析错误（损坏退化为空状态时可见）。
    pub fn state_error(&self) -> Option<String> {
        self.inner.state.borrow().state_error.clone()
    }

    /// 构建某宿主的能力权限策略（未登记描述符返回 None）。
    pub fn sandbox_policy(&self, plugin_id: &str) -> Option<HostSandboxPolicy> {
        let descriptor = self.descriptor(plugin_id)?;
        Some(HostSandboxPolicy::new(
            descriptor.id,
            descriptor.permissions,
        ))
    }

    fn persist_state(&self) {
        let (path, installed) = {
            let state = self.inner.state.borrow();
            let Some(path) = state.state_path.clone() else {
                return;
            };
            (path, state.installed.clone())
        };
        let file = RuntimePluginsStateFile {
            schema_version: EXTENSIONS_STATE_VERSION,
            installed,
        };
        let json = match serde_json::to_string_pretty(&file) {
            Ok(json) => json,
            Err(error) => {
                self.inner.state.borrow_mut().state_error =
                    Some(format!("序列化运行时插件状态失败: {error}"));
                return;
            }
        };
        let result = (|| -> std::io::Result<()> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            atomic_write(&path, |file| {
                std::io::Write::write_all(file, json.as_bytes())
            })
        })();
        if let Err(error) = result {
            self.inner.state.borrow_mut().state_error = Some(format!(
                "写入运行时插件状态 {} 失败: {error}",
                path.display()
            ));
        }
    }

    /// 直接登记一份已解析清单（校验并拒绝重复 id）。
    pub fn register_descriptor(
        &self,
        descriptor: RuntimePluginDescriptor,
    ) -> Result<(), HostError> {
        manifest::validate_runtime_descriptor(&descriptor)
            .map_err(HostError::InvalidContribution)?;
        let mut state = self.inner.state.borrow_mut();
        if state
            .descriptors
            .iter()
            .any(|existing| existing.id == descriptor.id)
        {
            return Err(HostError::DuplicatePlugin(descriptor.id));
        }
        state.descriptors.push(descriptor);
        Ok(())
    }

    pub fn descriptors(&self) -> Vec<RuntimePluginDescriptor> {
        self.inner.state.borrow().descriptors.clone()
    }

    pub fn descriptor(&self, id: &str) -> Option<RuntimePluginDescriptor> {
        self.inner
            .state
            .borrow()
            .descriptors
            .iter()
            .find(|descriptor| descriptor.id == id)
            .cloned()
    }

    /// 统一插件目录：Application 已装载的内置描述符 + 本服务登记的运行时描述符。
    /// 插件管理/必需插件等所有消费方共用这一份投影，不再各自拼接两份目录。
    pub fn unified_catalog(&self, application: &Application) -> crate::plugin::PluginCatalog {
        let canonical = application.canonical_plugins().catalog_descriptors();
        let canonical_ids: BTreeSet<crate::plugin::PluginId> =
            canonical.iter().map(|descriptor| descriptor.id).collect();
        let runtime_descriptors: Vec<RuntimePluginDescriptor> = self
            .descriptors()
            .into_iter()
            .filter(|descriptor| {
                !canonical_ids.contains(&crate::plugin::PluginId::interned(&descriptor.id))
            })
            .collect();
        let mut catalog = Self::catalog_with_runtime(application, &runtime_descriptors);
        catalog.add_runtime(canonical);
        catalog
    }

    fn catalog_with_runtime(
        application: &Application,
        runtime_descriptors: &[RuntimePluginDescriptor],
    ) -> crate::plugin::PluginCatalog {
        let mut catalog = application.plugin_catalog();
        catalog.add_language_packs(
            application
                .i18n()
                .language_packs()
                .iter()
                .map(CatalogDescriptor::from_language_pack)
                .collect::<Vec<_>>(),
        );
        catalog.add_runtime(
            runtime_descriptors
                .iter()
                .map(CatalogDescriptor::from)
                .collect::<Vec<_>>(),
        );
        catalog
    }

    pub fn manifest_failures(&self) -> Vec<ManifestLoadFailure> {
        self.inner.state.borrow().manifest_failures.clone()
    }

    /// 精确 API 版本解析（旧调用方兼容）。
    pub fn resolve(
        &self,
        disabled_by_user: &BTreeSet<String>,
        host_api_version: u32,
    ) -> RuntimePluginResolution {
        let descriptors = self.descriptors();
        manifest::resolve_runtime_plugins(&descriptors, disabled_by_user, host_api_version)
    }

    /// 默认解析：宿主支持 v1 兼容 + v2。
    pub fn resolve_default(&self, disabled_by_user: &BTreeSet<String>) -> RuntimePluginResolution {
        let descriptors = self.descriptors();
        manifest::resolve_runtime_plugins_supported(
            &descriptors,
            disabled_by_user,
            SUPPORTED_EXTENSION_HOST_API_VERSIONS,
        )
    }

    /// 精确 API 版本的混合解析（Application 内置目录 + 运行时描述符）。
    pub fn resolve_with_application(
        &self,
        application: &Application,
        disabled_by_user: &BTreeSet<String>,
        host_api_version: u32,
    ) -> RuntimePluginResolution {
        let runtime_descriptors = self.descriptors();
        let catalog = Self::catalog_with_runtime(application, &runtime_descriptors);
        manifest::resolve_runtime_with_catalog(
            &catalog,
            &runtime_descriptors,
            disabled_by_user,
            &[host_api_version],
        )
    }

    /// 混合解析（默认支持 v1 + v2）：把 Application 已装载的内置插件描述符与运行时插件放进
    /// 统一 `PluginCatalog`，运行时插件可声明依赖内置插件 id/版本区间，诊断仍只返回运行时视角。
    pub fn resolve_default_with_application(
        &self,
        application: &Application,
        disabled_by_user: &BTreeSet<String>,
    ) -> RuntimePluginResolution {
        let runtime_descriptors = self.descriptors();
        let catalog = Self::catalog_with_runtime(application, &runtime_descriptors);
        manifest::resolve_runtime_with_catalog(
            &catalog,
            &runtime_descriptors,
            disabled_by_user,
            SUPPORTED_EXTENSION_HOST_API_VERSIONS,
        )
    }

    pub fn initialize_params(&self, descriptor: &RuntimePluginDescriptor) -> InitializeParams {
        InitializeParams::for_plugin(
            descriptor.id.clone(),
            descriptor.permissions.clone(),
            BTreeMap::new(),
        )
        .with_api_version(descriptor.api_version)
    }

    /// 安装宿主激活回调（由产品 Extension Host Runtime 调用）。
    pub fn set_activation_hook(&self, hook: ActivationHook) {
        self.inner.state.borrow_mut().activation_hook = Some(hook);
    }

    pub fn has_activation_hook(&self) -> bool {
        self.inner.state.borrow().activation_hook.is_some()
    }

    /// 请求激活某个插件（命令/语言/工作区/手动触发由产品运行时经回调拉起进程）。
    pub fn request_activation(
        &self,
        application: &Application,
        project: Option<&Project>,
        plugin_id: &str,
        trigger: ActivationTrigger,
        native_context: Option<&mut dyn Any>,
    ) -> Result<(), String> {
        let hook = self.inner.state.borrow().activation_hook.clone();
        let Some(hook) = hook else {
            return Err("Extension Host 激活器未安装".to_string());
        };
        hook(application, project, plugin_id, trigger, native_context)
    }

    /// 静态命令 handler 入口：先排队命令参数，再触发插件激活/重试；宿主就绪后由运行时冲刷。
    pub fn dispatch_plugin_command(
        &self,
        application: &Application,
        project: Option<&Project>,
        plugin_id: &str,
        params: CommandExecuteParams,
        native_context: Option<&mut dyn Any>,
    ) -> Result<(), String> {
        if project.is_some_and(|project| !project.is_trusted()) {
            return Err("工作区处于受限模式，已阻止项目插件命令".to_owned());
        }
        let command = params.command.clone();
        self.inner
            .state
            .borrow_mut()
            .pending_commands
            .entry(plugin_id.to_string())
            .or_default()
            .push((project.map(Project::id), params));
        let result = self.request_activation(
            application,
            project,
            plugin_id,
            ActivationTrigger::Command(command),
            native_context,
        );
        if result.is_err() {
            let mut state = self.inner.state.borrow_mut();
            if let Some(queue) = state.pending_commands.get_mut(plugin_id) {
                queue.pop();
                if queue.is_empty() {
                    state.pending_commands.remove(plugin_id);
                }
            }
        }
        result
    }

    pub fn take_pending_commands(
        &self,
        application: &Application,
        plugin_id: &str,
    ) -> Vec<CommandExecuteParams> {
        let mut pending = self
            .inner
            .state
            .borrow_mut()
            .pending_commands
            .remove(plugin_id)
            .unwrap_or_default();
        pending.retain(|(project, _)| {
            project.is_none_or(|id| {
                application
                    .project(id)
                    .is_some_and(|project| !project.is_disposed() && project.is_trusted())
            })
        });
        pending.into_iter().map(|(_, params)| params).collect()
    }

    pub fn discard_pending_project_commands(&self, project: ProjectId) {
        self.inner
            .state
            .borrow_mut()
            .pending_commands
            .retain(|_, pending| {
                pending.retain(|(id, _)| *id != Some(project));
                !pending.is_empty()
            });
    }

    pub fn pending_command_count(&self, plugin_id: &str) -> usize {
        self.inner
            .state
            .borrow()
            .pending_commands
            .get(plugin_id)
            .map_or(0, Vec::len)
    }

    pub fn clear_pending_commands(&self, plugin_id: &str) {
        self.inner
            .state
            .borrow_mut()
            .pending_commands
            .remove(plugin_id);
    }

    /// 物化所有启用 v2 插件的清单静态贡献并建立“未激活”宿主快照；返回失败诊断文本。
    pub fn materialize_static_contributions(&self, application: &Application) -> Vec<String> {
        let disabled: BTreeSet<String> = application
            .disabled_plugin_ids()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let descriptors = self.descriptors();
        let mut failures = Vec::new();
        for descriptor in descriptors {
            if !descriptor.is_v2() || !descriptor.enabled || disabled.contains(&descriptor.id) {
                continue;
            }
            if let Err(error) = self.materialize_static_for(application, &descriptor) {
                let message = format!("插件 {} 静态贡献装配失败: {error}", descriptor.id);
                self.mark_host_failed(&descriptor.id, message.clone());
                failures.push(message);
            }
        }
        failures
    }

    /// 单独物化/恢复某个 v2 插件的静态贡献（重新启用/崩溃恢复使用）。
    pub fn materialize_static_contributions_for(
        &self,
        application: &Application,
        plugin_id: &str,
    ) -> Result<bool, HostError> {
        let Some(descriptor) = self.descriptor(plugin_id) else {
            return Err(HostError::UnknownPlugin(plugin_id.to_string()));
        };
        if !descriptor.is_v2() {
            return Ok(false);
        }
        let disabled: BTreeSet<String> = application
            .disabled_plugin_ids()
            .unwrap_or_default()
            .into_iter()
            .collect();
        if !descriptor.enabled || disabled.contains(plugin_id) {
            return Ok(false);
        }
        if self
            .inner
            .state
            .borrow()
            .static_receipts
            .contains_key(plugin_id)
        {
            return Ok(false);
        }
        self.materialize_static_for(application, &descriptor)?;
        Ok(true)
    }

    fn materialize_static_for(
        &self,
        application: &Application,
        descriptor: &RuntimePluginDescriptor,
    ) -> Result<(), HostError> {
        let already = {
            let mut state = self.inner.state.borrow_mut();
            if state.static_receipts.contains_key(&descriptor.id) {
                true
            } else {
                state.hosts.entry(descriptor.id.clone()).or_insert_with(|| {
                    HostSnapshot::for_descriptor(descriptor, HostStatus::Inactive)
                });
                false
            }
        };
        if already {
            return Ok(());
        }
        let owner =
            ContributionOwner::new(PluginId::interned(&descriptor.id), descriptor.name.clone())
                .with_description(descriptor.description.clone());
        let batch = build_static_batch(&descriptor.id, &descriptor.contributes);
        let receipt = application
            .contribution_pipeline()
            .apply(application, &owner, &batch)
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
        self.inner
            .state
            .borrow_mut()
            .static_receipts
            .insert(descriptor.id.clone(), receipt);
        Ok(())
    }

    fn reapply_static_after_rollback(
        &self,
        application: &Application,
        plugin_id: &str,
    ) -> Result<(), HostError> {
        let Some(descriptor) = self.descriptor(plugin_id) else {
            return Ok(());
        };
        if !descriptor.is_v2() {
            return Ok(());
        }
        let disabled: BTreeSet<String> = application
            .disabled_plugin_ids()
            .unwrap_or_default()
            .into_iter()
            .collect();
        if !descriptor.enabled || disabled.contains(plugin_id) {
            return Ok(());
        }
        let had_static = self
            .inner
            .state
            .borrow()
            .static_receipts
            .contains_key(plugin_id);
        if !had_static {
            return Ok(());
        }
        let owner =
            ContributionOwner::new(PluginId::interned(&descriptor.id), descriptor.name.clone())
                .with_description(descriptor.description.clone());
        let batch = build_static_batch(&descriptor.id, &descriptor.contributes);
        let receipt = application
            .contribution_pipeline()
            .apply(application, &owner, &batch)
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
        self.inner
            .state
            .borrow_mut()
            .static_receipts
            .insert(plugin_id.to_string(), receipt);
        Ok(())
    }

    /// 撤回某插件全部静态清单贡献（禁用/卸载时由产品运行时调用）。
    pub fn withdraw_static_contributions(
        &self,
        application: &Application,
        plugin_id: &str,
    ) -> bool {
        let receipt = self
            .inner
            .state
            .borrow_mut()
            .static_receipts
            .remove(plugin_id);
        let Some(receipt) = receipt else {
            return false;
        };
        application
            .contribution_pipeline()
            .rollback(application, &receipt);
        true
    }

    /// 校验并落实握手贡献；先对账清单静态声明，再完成权限/重复/schema 校验并只把新增贡献经
    /// 统一流水线应用到 sinks。任何校验或应用失败都整批拒绝/回滚，不留半套贡献。
    pub fn apply_contributions(
        &self,
        application: &Application,
        descriptor: &RuntimePluginDescriptor,
        client: &ExtensionHostClient,
        result: &InitializeResult,
    ) -> Result<AppliedContributions, HostError> {
        match self.apply_inner(application, descriptor, client, result) {
            Ok((applied, record)) => {
                self.record_running(descriptor, result, &applied, record);
                Ok(applied)
            }
            Err(error) => {
                self.clear_pending_commands(&descriptor.id);
                self.mark_host_failed(&descriptor.id, error.to_string());
                Err(error)
            }
        }
    }

    /// 撤回某个运行时插件已装配的动态贡献（按回执逆序撤回），并重新物化仍应保留的静态清单贡献。
    /// 宿主失败、停止或被重启前调用；撤回后可重新 `apply_contributions` 而不撞重复 key。
    pub fn withdraw_contributions(&self, application: &Application, plugin_id: &str) -> bool {
        let record = self.inner.state.borrow_mut().applied.remove(plugin_id);
        let Some(record) = record else {
            return false;
        };
        if record.dynamic {
            application
                .contribution_pipeline()
                .rollback(application, &record.receipt);
            if let Err(error) = self.reapply_static_after_rollback(application, plugin_id) {
                self.mark_host_failed(plugin_id, format!("静态贡献恢复失败: {}", error));
            }
        }
        self.clear_pending_commands(plugin_id);
        true
    }

    fn apply_inner(
        &self,
        application: &Application,
        descriptor: &RuntimePluginDescriptor,
        client: &ExtensionHostClient,
        result: &InitializeResult,
    ) -> Result<(AppliedContributions, AppliedHostRecord), HostError> {
        let registered = self
            .descriptor(&descriptor.id)
            .ok_or_else(|| HostError::UnknownPlugin(descriptor.id.clone()))?;
        if registered.api_version != result.api_version {
            return Err(HostError::UnsupportedApiVersion {
                expected: registered.api_version,
                actual: result.api_version,
            });
        }
        if !manifest::is_supported_host_api_version(registered.api_version) {
            return Err(HostError::UnsupportedApiVersion {
                expected: EXTENSION_HOST_API_VERSION_V2,
                actual: registered.api_version,
            });
        }
        if result.host_name.trim().is_empty() {
            return Err(HostError::Protocol("初始化响应缺少 host_name".to_string()));
        }
        if result.host_version.trim().is_empty() {
            return Err(HostError::Protocol(
                "初始化响应缺少 host_version".to_string(),
            ));
        }
        if registered.is_v2() {
            let has_static = self
                .inner
                .state
                .borrow()
                .static_receipts
                .contains_key(&registered.id);
            if !has_static {
                self.materialize_static_for(application, &registered)?;
            }
        }

        let empty_contributions = HostContributions::default();
        let static_contributions = if registered.is_v2() {
            &registered.contributes
        } else {
            &empty_contributions
        };
        let delta =
            reconcile_contributions(&registered, static_contributions, &result.contributions)?;
        check_permissions(&registered, &delta)?;
        let delta_command_ids = validate_commands(&delta)?;
        let delta_setting_keys = validate_settings(application, &delta)?;
        let delta_language_ids = validate_languages(&delta)?;
        let delta_file_type_ids = validate_file_types(&delta)?;
        let delta_debug_ids = validate_debug_adapters(&delta)?;

        let plugin = PluginId::interned(&registered.id);
        let owner = ContributionOwner::new(plugin, registered.name.clone())
            .with_description(registered.description.clone());

        let batch = ContributionBatch {
            commands: build_command_contributions(&registered.id, client, &delta),
            actions: Vec::new(),
            action_groups: Vec::new(),
            settings: build_setting_contributions(&delta),
            languages: build_language_contributions(&delta),
            file_types: build_file_type_contributions(&delta),
            syntax: Vec::new(),
            psi: Vec::new(),
            debug_adapters: build_debug_adapter_contributions(&delta),
        };
        let receipt = application
            .contribution_pipeline()
            .apply(application, &owner, &batch)
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
        let dynamic = !batch.is_empty();

        // 合并语义：静态声明 + 握手新增（静态精确重复已在对账阶段去重）。
        let command_ids: Vec<String> = union_ids(
            static_contributions
                .commands
                .iter()
                .map(|command| command.id.as_str()),
            delta.commands.iter().map(|command| command.id.as_str()),
        );
        let setting_keys_sorted: Vec<String> = union_ids(
            static_contributions
                .settings
                .iter()
                .map(|setting| setting.key.as_str()),
            delta.settings.iter().map(|setting| setting.key.as_str()),
        );
        let language_ids: Vec<String> = union_ids(
            static_contributions
                .languages
                .iter()
                .map(|language| language.id.as_str()),
            delta.languages.iter().map(|language| language.id.as_str()),
        );
        let file_type_ids: Vec<String> = union_ids(
            static_contributions
                .file_types
                .iter()
                .map(|file_type| file_type.id.as_str()),
            delta
                .file_types
                .iter()
                .map(|file_type| file_type.id.as_str()),
        );
        let debug_ids: Vec<String> = union_ids(
            static_contributions
                .debug_adapters
                .iter()
                .map(|adapter| adapter.id.as_str()),
            delta
                .debug_adapters
                .iter()
                .map(|adapter| adapter.id.as_str()),
        );
        let _ = (
            delta_command_ids,
            delta_setting_keys,
            delta_language_ids,
            delta_file_type_ids,
            delta_debug_ids,
        );

        match apply_settings_sync(application, client, &setting_keys_sorted) {
            Ok(subscriptions) => {
                let applied = AppliedContributions {
                    plugin_id: registered.id.clone(),
                    command_ids,
                    setting_keys: setting_keys_sorted,
                    language_ids,
                    file_type_ids,
                    debug_adapter_ids: debug_ids,
                    _subscriptions: subscriptions,
                };
                let record = AppliedHostRecord { receipt, dynamic };
                Ok((applied, record))
            }
            Err(error) => {
                application
                    .contribution_pipeline()
                    .rollback(application, &receipt);
                if dynamic {
                    let _ = self.reapply_static_after_rollback(application, &registered.id);
                }
                Err(error)
            }
        }
    }

    fn record_running(
        &self,
        descriptor: &RuntimePluginDescriptor,
        result: &InitializeResult,
        applied: &AppliedContributions,
        record: AppliedHostRecord,
    ) {
        let previous_activation = self
            .inner
            .state
            .borrow()
            .hosts
            .get(&descriptor.id)
            .and_then(|snapshot| snapshot.last_activation.clone());
        let mut snapshot = HostSnapshot::for_descriptor(descriptor, HostStatus::Running);
        snapshot.host_name = Some(result.host_name.clone());
        snapshot.host_version = Some(result.host_version.clone());
        snapshot.api_version = Some(result.api_version);
        snapshot.command_count = applied.command_ids.len();
        snapshot.setting_count = applied.setting_keys.len();
        snapshot.language_count = applied.language_ids.len();
        snapshot.file_type_count = applied.file_type_ids.len();
        snapshot.debug_adapter_count = applied.debug_adapter_ids.len();
        snapshot.last_activation = previous_activation;
        snapshot.last_error = None;
        let mut state = self.inner.state.borrow_mut();
        state.applied.insert(descriptor.id.clone(), record);
        state.hosts.insert(descriptor.id.clone(), snapshot);
    }

    pub fn hosts(&self) -> Vec<HostSnapshot> {
        self.inner.state.borrow().hosts.values().cloned().collect()
    }

    pub fn host(&self, plugin_id: &str) -> Option<HostSnapshot> {
        self.inner.state.borrow().hosts.get(plugin_id).cloned()
    }

    pub fn mark_host_starting(&self, plugin_id: &str) {
        self.mark_host_starting_for(plugin_id, None);
    }

    pub fn mark_host_starting_for(&self, plugin_id: &str, trigger: Option<&ActivationTrigger>) {
        let descriptor = self.descriptor(plugin_id);
        let mut snapshot = descriptor
            .as_ref()
            .map(|descriptor| HostSnapshot::for_descriptor(descriptor, HostStatus::Starting))
            .unwrap_or_else(|| HostSnapshot::empty(plugin_id, HostStatus::Starting));
        if let Some(trigger) = trigger {
            snapshot.last_activation = Some(trigger.label());
        }
        let mut state = self.inner.state.borrow_mut();
        state.hosts.insert(plugin_id.to_string(), snapshot);
    }

    pub fn mark_host_inactive(&self, plugin_id: &str) {
        let Some(descriptor) = self.descriptor(plugin_id) else {
            return;
        };
        let mut state = self.inner.state.borrow_mut();
        let entry = state
            .hosts
            .entry(plugin_id.to_string())
            .or_insert_with(|| HostSnapshot::for_descriptor(&descriptor, HostStatus::Inactive));
        entry.status = HostStatus::Inactive;
        entry.activation_rules = descriptor.effective_activation();
        entry.static_counts = descriptor.static_contribution_counts();
        entry.last_error = None;
    }

    pub fn mark_host_failed(&self, plugin_id: &str, reason: impl Into<String>) {
        let mut state = self.inner.state.borrow_mut();
        let descriptor = state
            .descriptors
            .iter()
            .find(|descriptor| descriptor.id == plugin_id)
            .cloned();
        let snapshot = state
            .hosts
            .entry(plugin_id.to_string())
            .or_insert_with(|| HostSnapshot::empty(plugin_id, HostStatus::Failed));
        if snapshot.activation_rules.is_empty()
            && let Some(descriptor) = descriptor
        {
            snapshot.activation_rules = descriptor.effective_activation();
            snapshot.static_counts = descriptor.static_contribution_counts();
        }
        snapshot.status = HostStatus::Failed;
        snapshot.last_error = Some(reason.into());
    }

    pub fn mark_host_stopped(&self, plugin_id: &str) {
        if let Some(snapshot) = self.inner.state.borrow_mut().hosts.get_mut(plugin_id) {
            snapshot.status = HostStatus::Stopped;
        }
    }

    /// 诊断包附加的运行时插件摘要（清单、解析结果、宿主状态）。
    pub fn diagnostic_snapshot(&self, disabled_by_user: &BTreeSet<String>) -> Value {
        let resolution = self.resolve_default(disabled_by_user);
        self.diagnostic_snapshot_for(resolution)
    }

    /// 含内置插件目录的混合解析诊断（产品组合根使用，使依赖内置插件的运行时插件在诊断中
    /// 与真实启动/设置页解析结果一致）。
    pub fn diagnostic_snapshot_with_application(
        &self,
        application: &Application,
        disabled_by_user: &BTreeSet<String>,
    ) -> Value {
        let resolution = self.resolve_default_with_application(application, disabled_by_user);
        self.diagnostic_snapshot_for(resolution)
    }

    fn diagnostic_snapshot_for(&self, resolution: RuntimePluginResolution) -> Value {
        let descriptors = self.descriptors();
        let installed: BTreeMap<String, InstalledRuntimeVersion> = {
            let state = self.inner.state.borrow();
            state.installed.clone()
        };
        let static_applied = self.inner.state.borrow().static_receipts.len();
        json!({
            "descriptors": descriptors,
            "manifest_failures": self.manifest_failures(),
            "loaded": resolution.loaded_ids(),
            "disabled": resolution.disabled,
            "failures": resolution.failures,
            "hosts": self.hosts(),
            "updates": self.updates(),
            "installed": installed,
            "static_applied": static_applied,
            "isolation": {
                "kind": "process",
                "strong_sandbox": false,
                "note": "进程隔离是稳定性边界；权限策略为能力裁决，不等同于 OS/Wasm 强安全沙箱"
            },
            "state_error": self.state_error(),
        })
    }
}

impl Application {
    /// 应用级运行时插件/Extension Host 服务。
    pub fn extension_hosts(&self) -> Rc<ExtensionHostService> {
        self.services()
            .get::<ExtensionHostService>()
            .expect("ExtensionHostService 在 Application::new 中注册")
    }
}

fn load_installed_state(
    path: &Path,
) -> (BTreeMap<String, InstalledRuntimeVersion>, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<RuntimePluginsStateFile>(&text) {
            Ok(file) if file.schema_version == EXTENSIONS_STATE_VERSION => (file.installed, None),
            Ok(file) => (
                BTreeMap::new(),
                Some(format!(
                    "运行时插件状态 schema 版本不符（文件 v{}，支持 v{}），已忽略状态",
                    file.schema_version, EXTENSIONS_STATE_VERSION
                )),
            ),
            Err(error) => (
                BTreeMap::new(),
                Some(format!("运行时插件状态文件损坏，已忽略状态: {error}")),
            ),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (BTreeMap::new(), None),
        Err(error) => (
            BTreeMap::new(),
            Some(format!("读取运行时插件状态失败，已忽略状态: {error}")),
        ),
    }
}

/// 记录一次清单登记：首次登记或版本变化时返回更新事件并标记状态需要写盘。
fn record_loaded_version(
    state: &mut ServiceState,
    descriptor: &RuntimePluginDescriptor,
) -> (bool, Option<RuntimePluginUpdate>) {
    let new_version = descriptor.version.clone();
    match state.installed.get(&descriptor.id) {
        Some(existing) if existing.last_version == new_version => (false, None),
        Some(existing) => {
            let previous = existing.last_version.clone();
            let kind = match (Version::parse(&previous), Version::parse(&new_version)) {
                (Ok(old), Ok(new)) if new < old => RuntimePluginUpdateKind::Downgrade,
                _ => RuntimePluginUpdateKind::Upgrade,
            };
            state.installed.insert(
                descriptor.id.clone(),
                InstalledRuntimeVersion {
                    last_version: new_version.clone(),
                    previous_version: Some(previous.clone()),
                },
            );
            let update = RuntimePluginUpdate {
                plugin_id: descriptor.id.clone(),
                from_version: previous,
                to_version: new_version,
                kind,
            };
            state.updates.push(update.clone());
            (true, Some(update))
        }
        None => {
            state.installed.insert(
                descriptor.id.clone(),
                InstalledRuntimeVersion {
                    last_version: new_version,
                    previous_version: None,
                },
            );
            (true, None)
        }
    }
}

fn union_ids<'a>(
    static_ids: impl Iterator<Item = &'a str>,
    delta_ids: impl Iterator<Item = &'a str>,
) -> Vec<String> {
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for id in static_ids.chain(delta_ids) {
        ids.insert(id.to_string());
    }
    ids.into_iter().collect()
}

fn reconcile_contributions(
    descriptor: &RuntimePluginDescriptor,
    static_contributions: &HostContributions,
    runtime: &HostContributions,
) -> Result<HostContributions, HostError> {
    let mut delta = HostContributions::default();
    for command in &runtime.commands {
        if let Some(static_command) = static_contributions
            .commands
            .iter()
            .find(|candidate| candidate.id == command.id)
        {
            if static_command != command {
                return Err(HostError::InvalidContribution(format!(
                    "插件 {} 握手命令 {} 与清单静态声明冲突",
                    descriptor.id, command.id
                )));
            }
            continue;
        }
        delta.commands.push(command.clone());
    }
    for setting in &runtime.settings {
        if let Some(static_setting) = static_contributions
            .settings
            .iter()
            .find(|candidate| candidate.key == setting.key)
        {
            if static_setting != setting {
                return Err(HostError::InvalidContribution(format!(
                    "插件 {} 握手设置 {} 与清单静态声明冲突",
                    descriptor.id, setting.key
                )));
            }
            continue;
        }
        delta.settings.push(setting.clone());
    }
    for language in &runtime.languages {
        if let Some(static_language) = static_contributions
            .languages
            .iter()
            .find(|candidate| candidate.id == language.id)
        {
            if static_language != language {
                return Err(HostError::InvalidContribution(format!(
                    "插件 {} 握手语言 {} 与清单静态声明冲突",
                    descriptor.id, language.id
                )));
            }
            continue;
        }
        delta.languages.push(language.clone());
    }
    for file_type in &runtime.file_types {
        if let Some(static_file_type) = static_contributions
            .file_types
            .iter()
            .find(|candidate| candidate.id == file_type.id)
        {
            if static_file_type != file_type {
                return Err(HostError::InvalidContribution(format!(
                    "插件 {} 握手文件类型 {} 与清单静态声明冲突",
                    descriptor.id, file_type.id
                )));
            }
            continue;
        }
        delta.file_types.push(file_type.clone());
    }
    for adapter in &runtime.debug_adapters {
        if let Some(static_adapter) = static_contributions
            .debug_adapters
            .iter()
            .find(|candidate| candidate.id == adapter.id)
        {
            if static_adapter != adapter {
                return Err(HostError::InvalidContribution(format!(
                    "插件 {} 握手调试适配器 {} 与清单静态声明冲突",
                    descriptor.id, adapter.id
                )));
            }
            continue;
        }
        delta.debug_adapters.push(adapter.clone());
    }
    Ok(delta)
}

fn check_permissions(
    descriptor: &RuntimePluginDescriptor,
    contributions: &HostContributions,
) -> Result<(), HostError> {
    let require = |needed: bool, permission: RuntimePermission| -> Result<(), HostError> {
        if needed && !descriptor.has_permission(permission) {
            Err(HostError::PermissionDenied(format!(
                "插件 {} 未在清单声明 `{permission}` 权限",
                descriptor.id
            )))
        } else {
            Ok(())
        }
    };
    require(
        !contributions.commands.is_empty(),
        RuntimePermission::Command,
    )?;
    require(
        !contributions.settings.is_empty(),
        RuntimePermission::Settings,
    )?;
    require(
        !contributions.languages.is_empty() || !contributions.file_types.is_empty(),
        RuntimePermission::Language,
    )?;
    require(
        !contributions.debug_adapters.is_empty(),
        RuntimePermission::DebugAdapter,
    )?;
    for command in &contributions.commands {
        if descriptor.has_permission(RuntimePermission::Command)
            && !descriptor.allows_command_id(&command.id)
        {
            return Err(HostError::PermissionDenied(format!(
                "命令 {} 超出插件 {} 的 command 权限 ids 约束",
                command.id, descriptor.id
            )));
        }
    }
    for language in &contributions.languages {
        if descriptor.has_permission(RuntimePermission::Language)
            && !descriptor.allows_language_id(&language.id)
        {
            return Err(HostError::PermissionDenied(format!(
                "语言 {} 超出插件 {} 的 language 权限 ids 约束",
                language.id, descriptor.id
            )));
        }
    }
    Ok(())
}

fn validate_commands(contributions: &HostContributions) -> Result<BTreeSet<String>, HostError> {
    let mut ids = BTreeSet::new();
    for command in &contributions.commands {
        if command.id.trim().is_empty() {
            return Err(HostError::InvalidContribution("命令 id 不能为空".into()));
        }
        if command.text.trim().is_empty() {
            return Err(HostError::InvalidContribution(format!(
                "命令 {} 的文本不能为空",
                command.id
            )));
        }
        if !ids.insert(command.id.clone()) {
            return Err(HostError::InvalidContribution(format!(
                "命令 id 重复: {}",
                command.id
            )));
        }
    }
    Ok(ids)
}

fn validate_settings(
    application: &Application,
    contributions: &HostContributions,
) -> Result<BTreeSet<String>, HostError> {
    let mut keys = BTreeSet::new();
    let settings = application.settings_service();
    for setting in &contributions.settings {
        if setting.key.trim().is_empty() {
            return Err(HostError::InvalidContribution("设置 key 不能为空".into()));
        }
        if setting.title.trim().is_empty() {
            return Err(HostError::InvalidContribution(format!(
                "设置 {} 的标题不能为空",
                setting.key
            )));
        }
        if let HostSettingKind::Choice { values } = &setting.kind
            && values.is_empty()
        {
            return Err(HostError::InvalidContribution(format!(
                "设置 {} 的选项列表不能为空",
                setting.key
            )));
        }
        let default = setting.effective_default();
        if let Err(message) = setting.kind.validate(&default) {
            return Err(HostError::InvalidContribution(format!(
                "设置 {} 的默认值无效: {message}",
                setting.key
            )));
        }
        if !keys.insert(setting.key.clone()) {
            return Err(HostError::InvalidContribution(format!(
                "设置 key 重复: {}",
                setting.key
            )));
        }
        if settings.is_registered(&setting.key) {
            return Err(HostError::InvalidContribution(format!(
                "设置 key 已被占用: {}",
                setting.key
            )));
        }
    }
    Ok(keys)
}

fn validate_languages(contributions: &HostContributions) -> Result<BTreeSet<String>, HostError> {
    let mut ids = BTreeSet::new();
    for language in &contributions.languages {
        if language.id.trim().is_empty() {
            return Err(HostError::InvalidContribution("语言 id 不能为空".into()));
        }
        if language.name.trim().is_empty() {
            return Err(HostError::InvalidContribution(format!(
                "语言 {} 的名称不能为空",
                language.id
            )));
        }
        if let Some(server) = &language.server
            && server.command.trim().is_empty()
        {
            return Err(HostError::InvalidContribution(format!(
                "语言 {} 的 server.command 不能为空",
                language.id
            )));
        }
        if !ids.insert(language.id.clone()) {
            return Err(HostError::InvalidContribution(format!(
                "语言 id 重复: {}",
                language.id
            )));
        }
    }
    Ok(ids)
}

fn validate_file_types(contributions: &HostContributions) -> Result<BTreeSet<String>, HostError> {
    let mut ids = BTreeSet::new();
    for file_type in &contributions.file_types {
        if file_type.id.trim().is_empty() {
            return Err(HostError::InvalidContribution(
                "文件类型 id 不能为空".into(),
            ));
        }
        if file_type.name.trim().is_empty() {
            return Err(HostError::InvalidContribution(format!(
                "文件类型 {} 的名称不能为空",
                file_type.id
            )));
        }
        if !ids.insert(file_type.id.clone()) {
            return Err(HostError::InvalidContribution(format!(
                "文件类型 id 重复: {}",
                file_type.id
            )));
        }
    }
    Ok(ids)
}

fn validate_debug_adapters(
    contributions: &HostContributions,
) -> Result<BTreeSet<String>, HostError> {
    let mut ids = BTreeSet::new();
    for adapter in &contributions.debug_adapters {
        if adapter.id.trim().is_empty() {
            return Err(HostError::InvalidContribution(
                "调试适配器 id 不能为空".into(),
            ));
        }
        if adapter.display_name.trim().is_empty() {
            return Err(HostError::InvalidContribution(format!(
                "调试适配器 {} 的 display_name 不能为空",
                adapter.id
            )));
        }
        if adapter.command.trim().is_empty() {
            return Err(HostError::InvalidContribution(format!(
                "调试适配器 {} 的 command 不能为空",
                adapter.id
            )));
        }
        if !ids.insert(adapter.id.clone()) {
            return Err(HostError::InvalidContribution(format!(
                "调试适配器 id 重复: {}",
                adapter.id
            )));
        }
    }
    Ok(ids)
}

fn command_places(
    command: &crate::extension_host::protocol::HostCommandContribution,
) -> Vec<CommandPlace> {
    if command.places.is_empty() {
        vec![CommandPlace::ActionSearch]
    } else {
        command
            .places
            .iter()
            .map(|place| place.to_platform())
            .collect()
    }
}

fn collect_command_params(
    command_id: &str,
    plugin_id: &str,
    context: &mut dyn CommandContext,
) -> CommandExecuteParams {
    let mut data = BTreeMap::new();
    for key in [
        commands::DATA_SELECTED_PATH,
        commands::DATA_EDITOR_SELECTION,
        commands::DATA_SELECTED_TEXT,
        commands::DATA_TOOL_WINDOW,
    ] {
        if let Some(value) = context.data(key) {
            data.insert(key.to_string(), value);
        }
    }
    CommandExecuteParams {
        command: command_id.to_string(),
        plugin: plugin_id.to_string(),
        project: context.project().map(|project| project.id().to_string()),
        place: context.place().map(|place| format!("{place:?}")),
        data,
    }
}

fn build_static_command_contributions(
    plugin_id: &str,
    contributions: &HostContributions,
) -> Vec<CommandContribution> {
    contributions
        .commands
        .iter()
        .map(|command| {
            let places: Vec<CommandPlace> = command_places(command);
            let places: &'static [CommandPlace] = Box::leak(places.into_boxed_slice());
            let command_id = command.id.clone();
            let plugin_name = plugin_id.to_string();
            let mut contribution = CommandContribution::new(
                command.id.clone(),
                command.text.clone(),
                places,
                move |context: &mut dyn CommandContext| {
                    let params = collect_command_params(&command_id, &plugin_name, context);
                    let application = context.application().clone();
                    let project = context.project().cloned();
                    let native = context.native_app_mut();
                    if let Err(error) = application.extension_hosts().dispatch_plugin_command(
                        &application,
                        project.as_ref(),
                        &plugin_name,
                        params,
                        native,
                    ) {
                        let _ = application.logs().error_with_fields(
                            "extension-host",
                            "激活/转发插件静态命令失败",
                            [
                                ("plugin", plugin_name.clone()),
                                ("command", command_id.clone()),
                                ("error", error),
                            ],
                        );
                    }
                },
            );
            if let Some(icon) = &command.icon {
                contribution = contribution.with_icon(icon.clone());
            }
            contribution = contribution.with_toggle(command.toggle.to_platform());
            contribution
        })
        .collect()
}

fn build_command_contributions(
    plugin_id: &str,
    client: &ExtensionHostClient,
    contributions: &HostContributions,
) -> Vec<CommandContribution> {
    contributions
        .commands
        .iter()
        .map(|command| {
            let places: Vec<CommandPlace> = command_places(command);
            let places: &'static [CommandPlace] = Box::leak(places.into_boxed_slice());
            let client = client.clone();
            let command_id = command.id.clone();
            let plugin_name = plugin_id.to_string();
            let mut contribution = CommandContribution::new(
                command.id.clone(),
                command.text.clone(),
                places,
                move |context: &mut dyn CommandContext| {
                    if context
                        .project()
                        .is_some_and(|project| !project.is_trusted())
                    {
                        let _ = context
                            .application()
                            .logs()
                            .warn("extension-host", "工作区处于受限模式，已阻止项目插件命令");
                        return;
                    }
                    let params = collect_command_params(&command_id, &plugin_name, context);
                    let params = match serde_json::to_value(params) {
                        Ok(params) => params,
                        Err(error) => {
                            let _ = context.application().logs().error_with_fields(
                                "extension-host",
                                "序列化插件命令参数失败",
                                [
                                    ("plugin", plugin_name.clone()),
                                    ("command", command_id.clone()),
                                    ("error", error.to_string()),
                                ],
                            );
                            return;
                        }
                    };
                    if let Err(error) = client.notify(METHOD_COMMAND_EXECUTE, params) {
                        let _ = context.application().logs().error_with_fields(
                            "extension-host",
                            "转发插件命令到扩展宿主失败",
                            [
                                ("plugin", plugin_name.clone()),
                                ("command", command_id.clone()),
                                ("error", error.to_string()),
                            ],
                        );
                    }
                },
            );
            if let Some(icon) = &command.icon {
                contribution = contribution.with_icon(icon.clone());
            }
            contribution = contribution.with_toggle(command.toggle.to_platform());
            contribution
        })
        .collect()
}

fn build_setting_contributions(contributions: &HostContributions) -> Vec<SettingContribution> {
    contributions
        .settings
        .iter()
        .map(|setting| {
            let kind = match &setting.kind {
                HostSettingKind::String => SettingValueKind::String,
                HostSettingKind::Boolean => SettingValueKind::Boolean,
                HostSettingKind::Integer => SettingValueKind::Integer,
                HostSettingKind::Choice { values } => SettingValueKind::Choice(values.clone()),
            };
            SettingContribution::new(
                setting.key.clone(),
                setting.title.clone(),
                setting.scope.to_platform(),
                kind,
                setting.effective_default(),
            )
            .with_description(setting.description.clone())
        })
        .collect()
}

fn build_language_contributions(contributions: &HostContributions) -> Vec<LanguageDescriptor> {
    contributions
        .languages
        .iter()
        .map(|language| {
            let mut descriptor = LanguageDescriptor::new(
                language.id.clone(),
                language.name.clone(),
                language.file_types.iter().map(|id| FileType::from_id(id)),
            );
            descriptor.file_type_ids = language
                .file_type_ids
                .iter()
                .map(|id| FileTypeId::new(id.clone()))
                .collect();
            descriptor.syntax_language = language.syntax_language.clone();
            if let Some(server) = &language.server {
                let mut config =
                    LanguageServerConfig::new(server.command.trim()).with_enabled(server.enabled);
                if !server.id.trim().is_empty() {
                    config = config.with_id(server.id.clone());
                }
                config.args = server.args.clone();
                config.env = server
                    .env
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                descriptor.server = Some(config);
            }
            descriptor
        })
        .collect()
}

fn build_file_type_contributions(contributions: &HostContributions) -> Vec<FileTypeDescriptor> {
    contributions
        .file_types
        .iter()
        .map(file_type_descriptor_from_host)
        .collect()
}

fn file_type_descriptor_from_host(file_type: &HostFileTypeContribution) -> FileTypeDescriptor {
    let mut descriptor = FileTypeDescriptor::new(file_type.id.clone(), file_type.name.clone())
        .with_priority(file_type.priority);
    for extension in &file_type.extensions {
        descriptor = descriptor.with_extension(extension);
    }
    for file_name in &file_type.file_names {
        descriptor = descriptor.with_file_name(file_name);
    }
    for pattern in &file_type.patterns {
        descriptor = descriptor.with_pattern(pattern);
    }
    if let Some(icon) = &file_type.icon {
        descriptor = descriptor.with_icon(icon);
    }
    descriptor
}

fn build_debug_adapter_contributions(
    contributions: &HostContributions,
) -> Vec<DebugAdapterDescriptor> {
    contributions
        .debug_adapters
        .iter()
        .map(|adapter| {
            let config = DebugAdapterConfig::new(adapter.command.trim())
                .with_args(adapter.args.clone())
                .with_env(
                    adapter
                        .env
                        .iter()
                        .map(|(key, value)| (key.clone(), value.clone())),
                );
            DebugAdapterDescriptor::new(adapter.id.clone(), adapter.display_name.clone(), config)
        })
        .collect()
}

fn build_static_batch(plugin_id: &str, contributions: &HostContributions) -> ContributionBatch {
    ContributionBatch {
        commands: build_static_command_contributions(plugin_id, contributions),
        actions: Vec::new(),
        action_groups: Vec::new(),
        settings: build_setting_contributions(contributions),
        languages: build_language_contributions(contributions),
        file_types: build_file_type_contributions(contributions),
        syntax: Vec::new(),
        psi: Vec::new(),
        debug_adapters: build_debug_adapter_contributions(contributions),
    }
}

fn apply_settings_sync(
    application: &Application,
    client: &ExtensionHostClient,
    keys_sorted: &[String],
) -> Result<Vec<SettingsSubscription>, HostError> {
    let settings_service = application.settings_service();
    let mut current_settings = BTreeMap::new();
    for key in keys_sorted {
        if let Ok(value) = settings_service.get_raw(key) {
            current_settings.insert(key.clone(), value);
        }
    }
    let params = serde_json::to_value(DidChangeConfigurationParams {
        settings: current_settings,
    })
    .map_err(|error| HostError::Protocol(error.to_string()))?;
    client.notify(METHOD_DID_CHANGE_CONFIGURATION, params)?;

    let mut subscriptions = Vec::new();
    if !keys_sorted.is_empty() {
        let keys_for_subscription: BTreeSet<String> = keys_sorted.iter().cloned().collect();
        let settings_for_subscription = settings_service.clone();
        let client_for_subscription = client.clone();
        let subscription = settings_service.subscribe(move |changed| {
            if !keys_for_subscription.contains(&changed.key) {
                return;
            }
            let mut settings = BTreeMap::new();
            for key in &keys_for_subscription {
                if let Ok(value) = settings_for_subscription.get_raw(key) {
                    settings.insert(key.clone(), value);
                }
            }
            if let Ok(params) = serde_json::to_value(DidChangeConfigurationParams { settings }) {
                let _ = client_for_subscription.notify(METHOD_DID_CHANGE_CONFIGURATION, params);
            }
        });
        subscriptions.push(subscription);
    }
    Ok(subscriptions)
}
