//! 运行时插件服务与贡献装配（INF-P2.2a）。
//!
//! [`ExtensionHostService`] 注册为 [`Application`] 服务：登记外部插件清单、解析依赖/版本、
//! 记录宿主运行状态，并把握手得到的贡献落实到平台扩展点/注册表：
//! 命令 → `COMMAND_EP`（handler 转发 `command/execute` 给宿主进程）、
//! 设置 → `SettingsService::register_raw` + `SETTINGS_PAGE_EP` 设置页（变更推送
//! `workspace/didChangeConfiguration`）、语言 → `LanguageRegistry` + `LANGUAGE_EP`、
//! 调试适配器 → `DEBUG_ADAPTER_EP`。所有注册在写入前先校验，失败不会留下半套贡献。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::application::Application;
use crate::commands::{self, CommandContext, CommandContribution, CommandPlace};
use crate::debugger::{self, DebugAdapterConfig, DebugAdapterDescriptor};
use crate::extension_host::client::{ExtensionHostClient, HostError};
use crate::extension_host::manifest::{
    self, EXTENSION_HOST_API_VERSION, ManifestLoadFailure, ManifestLoadReport, RuntimePermission,
    RuntimePluginDescriptor, RuntimePluginResolution,
};
use crate::extension_host::protocol::{
    CommandExecuteParams, DidChangeConfigurationParams, HostContributions, HostSettingKind,
    InitializeParams, InitializeResult, METHOD_COMMAND_EXECUTE, METHOD_DID_CHANGE_CONFIGURATION,
};
use crate::file_types::FileTypeId;
use crate::language::registry::LanguageRegistry;
use crate::language::{LANGUAGE_EP, LanguageDescriptor, LanguageServerConfig};
use crate::plugin::PluginId;
use crate::settings::{SettingScope, SettingsSubscription};
use crate::settings_pages::{self, Configurable, SettingsField, SettingsFieldKind};
use crate::vfs::FileType;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HostStatus {
    Starting,
    Running,
    Failed,
    Stopped,
}

/// 一个运行时插件宿主的可观测快照（诊断包/设置/测试消费）。
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
            last_error: None,
        }
    }
}

/// 一次成功握手后实际注册的贡献摘要；持有的设置订阅在 Drop 时解除。
pub struct AppliedContributions {
    pub plugin_id: String,
    pub command_ids: Vec<String>,
    pub setting_keys: Vec<String>,
    pub language_ids: Vec<String>,
    pub debug_adapter_ids: Vec<String>,
    _subscriptions: Vec<SettingsSubscription>,
}

/// 已装配贡献的撤回记录：记录本宿主注册过的设置 key 与其覆盖前的语言描述符，
/// 宿主失败/停止/重启时据此完整撤回且不留半套贡献。
struct AppliedHostRecord {
    setting_keys: Vec<String>,
    languages: Vec<(String, Option<LanguageDescriptor>)>,
}

#[derive(Default)]
struct ServiceState {
    descriptors: Vec<RuntimePluginDescriptor>,
    manifest_failures: Vec<ManifestLoadFailure>,
    hosts: BTreeMap<String, HostSnapshot>,
    applied: BTreeMap<String, AppliedHostRecord>,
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
        Self {
            inner: Rc::new(ServiceInner {
                state: RefCell::new(ServiceState::default()),
            }),
        }
    }

    /// 扫描并登记清单目录（`*.json`）；目录不存在视为无运行时插件。
    pub fn load_manifests_from_dir(&self, dir: &Path) -> ManifestLoadReport {
        let mut report = manifest::load_manifest_dir(dir);
        let mut accepted = Vec::new();
        let mut duplicate_failures = Vec::new();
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
        report.descriptors = accepted;
        report.failures.extend(duplicate_failures);
        report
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

    pub fn manifest_failures(&self) -> Vec<ManifestLoadFailure> {
        self.inner.state.borrow().manifest_failures.clone()
    }

    pub fn resolve(
        &self,
        disabled_by_user: &BTreeSet<String>,
        host_api_version: u32,
    ) -> RuntimePluginResolution {
        let descriptors = self.descriptors();
        manifest::resolve_runtime_plugins(&descriptors, disabled_by_user, host_api_version)
    }

    pub fn resolve_default(&self, disabled_by_user: &BTreeSet<String>) -> RuntimePluginResolution {
        self.resolve(disabled_by_user, EXTENSION_HOST_API_VERSION)
    }

    pub fn initialize_params(&self, descriptor: &RuntimePluginDescriptor) -> InitializeParams {
        InitializeParams::for_plugin(
            descriptor.id.clone(),
            descriptor.permissions.clone(),
            BTreeMap::new(),
        )
    }

    /// 校验并落实握手贡献；任何校验失败都返回错误且不注册半套贡献。
    pub fn apply_contributions(
        &self,
        application: &Application,
        descriptor: &RuntimePluginDescriptor,
        client: &ExtensionHostClient,
        result: &InitializeResult,
    ) -> Result<AppliedContributions, HostError> {
        match self.apply_inner(application, descriptor, client, result) {
            Ok((applied, record)) => {
                self.record_running(descriptor, result, &result.contributions, record);
                Ok(applied)
            }
            Err(error) => {
                self.mark_host_failed(&descriptor.id, error.to_string());
                Err(error)
            }
        }
    }

    /// 撤回某个运行时插件已装配的全部贡献：扩展点注册（命令/设置页/语言/调试适配器）、
    /// 动态设置 schema（磁盘已存值保留）与语言注册表覆盖。返回是否确有已装配记录。
    ///
    /// 宿主失败、停止或被重启前调用；撤回后可重新 `apply_contributions` 而不撞重复 key，
    /// 语言覆盖也会恢复为贡献前的描述符。
    pub fn withdraw_contributions(&self, application: &Application, plugin_id: &str) -> bool {
        let record = self.inner.state.borrow_mut().applied.remove(plugin_id);
        let Some(record) = record else {
            return false;
        };
        application
            .extensions()
            .remove_plugin(PluginId::interned(plugin_id));
        let settings = application.settings_service();
        for key in &record.setting_keys {
            settings.unregister(key);
        }
        if let Some(registry) = application.services().get::<LanguageRegistry>() {
            for (id, previous) in record.languages {
                match previous {
                    Some(descriptor) => {
                        let _ = registry.register(descriptor);
                    }
                    None => {
                        registry.unregister(&id);
                    }
                }
            }
        }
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
        if registered.api_version != EXTENSION_HOST_API_VERSION {
            return Err(HostError::UnsupportedApiVersion {
                expected: EXTENSION_HOST_API_VERSION,
                actual: registered.api_version,
            });
        }
        if result.api_version != EXTENSION_HOST_API_VERSION {
            return Err(HostError::UnsupportedApiVersion {
                expected: EXTENSION_HOST_API_VERSION,
                actual: result.api_version,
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
        let contributions = &result.contributions;
        check_permissions(&registered, contributions)?;
        let command_ids = validate_commands(contributions)?;
        let setting_keys = validate_settings(application, contributions)?;
        let language_ids = validate_languages(contributions)?;
        let debug_ids = validate_debug_adapters(contributions)?;

        let plugin = PluginId::interned(&registered.id);
        apply_commands(application, plugin, &registered.id, client, contributions)?;
        let (subscriptions, setting_keys_sorted) = apply_settings(
            application,
            plugin,
            &registered,
            client,
            contributions,
            setting_keys,
        )?;
        let languages_before = apply_languages(application, plugin, contributions)?;
        apply_debug_adapters(application, plugin, contributions)?;

        let record = AppliedHostRecord {
            setting_keys: setting_keys_sorted.clone(),
            languages: languages_before,
        };
        Ok((
            AppliedContributions {
                plugin_id: registered.id,
                command_ids: command_ids.into_iter().collect(),
                setting_keys: setting_keys_sorted,
                language_ids: language_ids.into_iter().collect(),
                debug_adapter_ids: debug_ids.into_iter().collect(),
                _subscriptions: subscriptions,
            },
            record,
        ))
    }

    fn record_running(
        &self,
        descriptor: &RuntimePluginDescriptor,
        result: &InitializeResult,
        contributions: &HostContributions,
        record: AppliedHostRecord,
    ) {
        let snapshot = HostSnapshot {
            plugin_id: descriptor.id.clone(),
            status: HostStatus::Running,
            host_name: Some(result.host_name.clone()),
            host_version: Some(result.host_version.clone()),
            api_version: Some(result.api_version),
            command_count: contributions.commands.len(),
            setting_count: contributions.settings.len(),
            language_count: contributions.languages.len(),
            debug_adapter_count: contributions.debug_adapters.len(),
            last_error: None,
        };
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
        self.inner.state.borrow_mut().hosts.insert(
            plugin_id.to_string(),
            HostSnapshot::empty(plugin_id, HostStatus::Starting),
        );
    }

    pub fn mark_host_failed(&self, plugin_id: &str, reason: impl Into<String>) {
        let mut state = self.inner.state.borrow_mut();
        let snapshot = state
            .hosts
            .entry(plugin_id.to_string())
            .or_insert_with(|| HostSnapshot::empty(plugin_id, HostStatus::Failed));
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
        let descriptors = self.descriptors();
        let resolution = self.resolve(disabled_by_user, EXTENSION_HOST_API_VERSION);
        json!({
            "descriptors": descriptors,
            "manifest_failures": self.manifest_failures(),
            "loaded": resolution.loaded_ids(),
            "disabled": resolution.disabled,
            "failures": resolution.failures,
            "hosts": self.hosts(),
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
        !contributions.languages.is_empty(),
        RuntimePermission::Language,
    )?;
    require(
        !contributions.debug_adapters.is_empty(),
        RuntimePermission::DebugAdapter,
    )?;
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

fn apply_commands(
    application: &Application,
    plugin: PluginId,
    plugin_id: &str,
    client: &ExtensionHostClient,
    contributions: &HostContributions,
) -> Result<(), HostError> {
    for command in &contributions.commands {
        let places: Vec<CommandPlace> = if command.places.is_empty() {
            vec![CommandPlace::ActionSearch]
        } else {
            command
                .places
                .iter()
                .map(|place| place.to_platform())
                .collect()
        };
        let places: &'static [CommandPlace] = Box::leak(places.into_boxed_slice());
        let client = client.clone();
        let command_id = command.id.clone();
        let plugin_name = plugin_id.to_string();
        let mut contribution = CommandContribution::new(
            command.id.clone(),
            command.text.clone(),
            places,
            move |context: &mut dyn CommandContext| {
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
                let params = CommandExecuteParams {
                    command: command_id.clone(),
                    plugin: plugin_name.clone(),
                    project: context.project().map(|project| project.id().to_string()),
                    place: context.place().map(|place| format!("{place:?}")),
                    data,
                };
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
        application
            .extensions()
            .register(&commands::COMMAND_EP, plugin, 100, contribution)
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
    }
    Ok(())
}

fn intern_static(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

fn apply_settings(
    application: &Application,
    plugin: PluginId,
    descriptor: &RuntimePluginDescriptor,
    client: &ExtensionHostClient,
    contributions: &HostContributions,
    keys: BTreeSet<String>,
) -> Result<(Vec<SettingsSubscription>, Vec<String>), HostError> {
    let settings_service = application.settings_service();
    let mut fields_by_scope: BTreeMap<SettingScope, Vec<SettingsField>> = BTreeMap::new();
    for setting in &contributions.settings {
        let scope = setting.scope.to_platform();
        let default = setting.effective_default();
        let kind = setting.kind.clone();
        settings_service
            .register_raw(
                setting.key.clone(),
                descriptor.id.clone(),
                scope,
                default,
                move |value| kind.validate(value),
            )
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
        let field_kind = match &setting.kind {
            HostSettingKind::String => SettingsFieldKind::Text,
            HostSettingKind::Boolean => SettingsFieldKind::Boolean,
            HostSettingKind::Integer => SettingsFieldKind::Integer,
            HostSettingKind::Choice { values } => {
                let interned: Vec<&'static str> = values
                    .iter()
                    .map(|value| intern_static(value.as_str()))
                    .collect();
                SettingsFieldKind::Choice(Box::leak(interned.into_boxed_slice()))
            }
        };
        let mut field = SettingsField::new(setting.key.clone(), setting.title.clone(), field_kind);
        if !setting.description.is_empty() {
            field = field.with_description(setting.description.clone());
        }
        fields_by_scope.entry(scope).or_default().push(field);
    }
    for (scope, fields) in fields_by_scope {
        let (page_id, title) = match scope {
            SettingScope::Project => (
                format!("runtime.{}.project.settings", descriptor.id),
                format!("{} 工程设置", descriptor.name),
            ),
            SettingScope::Application | SettingScope::Workspace => (
                format!("runtime.{}.settings", descriptor.id),
                format!("{} 设置", descriptor.name),
            ),
        };
        let description = if descriptor.description.trim().is_empty() {
            format!("由外部扩展宿主 {} 贡献的设置", descriptor.id)
        } else {
            descriptor.description.clone()
        };
        let page = Configurable::new(page_id, title)
            .with_description(description)
            .in_scope(scope)
            .with_fields(fields);
        application
            .extensions()
            .register(&settings_pages::SETTINGS_PAGE_EP, plugin, 100, page)
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
    }

    let keys_sorted: Vec<String> = keys.into_iter().collect();
    let mut current_settings = BTreeMap::new();
    for key in &keys_sorted {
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
    Ok((subscriptions, keys_sorted))
}

fn apply_languages(
    application: &Application,
    plugin: PluginId,
    contributions: &HostContributions,
) -> Result<Vec<(String, Option<LanguageDescriptor>)>, HostError> {
    let registry = application
        .services()
        .get::<LanguageRegistry>()
        .ok_or_else(|| HostError::InvalidContribution("语言注册表服务未装配".into()))?;
    let mut previous = Vec::new();
    for language in &contributions.languages {
        let prior = registry.descriptor(&language.id);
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
        registry
            .register(descriptor.clone())
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
        application
            .extensions()
            .register(&LANGUAGE_EP, plugin, 100, descriptor)
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
        previous.push((language.id.clone(), prior));
    }
    Ok(previous)
}

fn apply_debug_adapters(
    application: &Application,
    plugin: PluginId,
    contributions: &HostContributions,
) -> Result<(), HostError> {
    for adapter in &contributions.debug_adapters {
        let config = DebugAdapterConfig::new(adapter.command.trim())
            .with_args(adapter.args.clone())
            .with_env(
                adapter
                    .env
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
        let descriptor =
            DebugAdapterDescriptor::new(adapter.id.clone(), adapter.display_name.clone(), config);
        application
            .extensions()
            .register(&debugger::DEBUG_ADAPTER_EP, plugin, 100, descriptor)
            .map_err(|error| HostError::InvalidContribution(error.to_string()))?;
    }
    Ok(())
}
