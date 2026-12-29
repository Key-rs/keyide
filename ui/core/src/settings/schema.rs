//! 产品设置 schema（INF-P0.2b）：把现有产品键收口为 typed `SettingKey`。
//!
//! 读写统一走 `SettingsService`（带 `$version` 信封、校验与变更事件）；旧的裸 JSON
//! 文件由 v2 服务按 v0 兼容读取，无需手工迁移文件。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use keyide_platform::debugger::{BreakpointService as DebugBreakpoints, DebugAdapterConfig};
use keyide_platform::execution::{
    RUN_CONFIGURATIONS_KEY, RunConfiguration, RunConfigurationList,
    run_configurations_key as platform_run_configurations_key,
};
use keyide_platform::external_system::ImportOptions;
use keyide_platform::language::{LanguageServerOverride, LanguageServerSettings};
use keyide_platform::serde::{Deserialize, Serialize};
use keyide_platform::settings::{SettingKey, SettingScope, SettingsError};
use keyide_platform::updater::UpdateSettings;
use keyide_platform::{Application, Project};

pub const DEBUG_ADAPTER_KEY: &str = "debug.adapter";
pub const DEBUG_BREAKPOINTS_KEY: &str = "debug.breakpoints";
pub const IMPORT_OPTIONS_KEY: &str = "external.import.options";
pub(crate) const BUILD_SCRIPT_SYNC_KEY: &str =
    keyide_platform::product_settings_key_prefix!("build.tools.auto_reload");
pub const TEST_COMMAND_KEY: &str = "test.command";

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "keyide_platform::serde", rename_all = "snake_case")]
pub(crate) enum BuildScriptSyncMode {
    All,
    #[default]
    Selective,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "keyide_platform::serde")]
pub(crate) struct BuildScriptSync {
    pub(crate) enabled: bool,
    pub(crate) mode: BuildScriptSyncMode,
}

impl Default for BuildScriptSync {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: BuildScriptSyncMode::Selective,
        }
    }
}

use std::sync::{OnceLock, RwLock};

static DEBUG_ADAPTER_DEFAULT: OnceLock<RwLock<DebugAdapterConfig>> = OnceLock::new();

/// 安装产品默认调试适配器配置（宿主注入；通用 schema 不内置具体适配器）。
pub fn install_default_debug_adapter(config: DebugAdapterConfig) {
    let lock =
        DEBUG_ADAPTER_DEFAULT.get_or_init(|| RwLock::new(DebugAdapterConfig::new("debug-adapter")));
    if let Ok(mut guard) = lock.write() {
        *guard = config;
    }
}

fn default_debug_adapter() -> DebugAdapterConfig {
    DEBUG_ADAPTER_DEFAULT
        .get_or_init(|| RwLock::new(DebugAdapterConfig::new("debug-adapter")))
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| DebugAdapterConfig::new("debug-adapter"))
}

pub const SETTINGS_OWNER: &str = "core";
pub const LANGUAGE_SERVERS_KEY: &str = "language.servers";
pub const LAST_FOLDER_KEY: &str = "workspace.last-folder";
pub const SESSION_TABS_KEY: &str = "session.tabs";
pub const SESSION_RECENT_KEY: &str = "session.recent";
pub const SESSION_SELECTED_KEY: &str = "session.selected";
pub const KEYMAP_SETTINGS_KEY: &str = "keymap.settings";
pub const APPEARANCE_SETTINGS_KEY: &str = "appearance.settings";
pub const SECURITY_SETTINGS_KEY: &str = "security.settings";
pub const TELEMETRY_SETTINGS_KEY: &str = "telemetry.settings";
pub const UPDATER_SETTINGS_KEY: &str = "updater.settings";
pub(crate) const ADVANCED_RECENT_FILES_KEY: &str = "advanced-settings.ide.max.recent.files";
pub(crate) const ADVANCED_TOOL_WINDOW_DRAG_KEY: &str =
    "advanced-settings.ide.tool.window.header.dnd";
pub(crate) const DEFAULT_RECENT_FILES_LIMIT: i32 = 50;
pub(crate) const DEFAULT_TOOL_WINDOW_HEADER_DRAG: bool = true;
const COMPLETION_AUTO_KEY: &str = keyide_platform::product_settings_key_prefix!(
    "editor.code.completion.popup.show_suggestions_as_you_type"
);
const COMPLETION_SORT_KEY: &str = keyide_platform::product_settings_key_prefix!(
    "editor.code.completion.popup.sort_suggestions_alphabetically"
);
pub(crate) const COMPLETION_AUTO_DEFAULT: bool = true;
pub(crate) const COMPLETION_SORT_DEFAULT: bool = false;

pub(crate) const INLAY_HINTS_PREFIX: &str =
    keyide_platform::product_settings_key_prefix!("editor.inlay-hints");
pub const LSP_PARAMETER_HINTS_KEY: &str =
    keyide_platform::product_settings_key_prefix!("editor.inlay-hints.lsp.parameters");
pub const LSP_TYPE_HINTS_KEY: &str =
    keyide_platform::product_settings_key_prefix!("editor.inlay-hints.lsp.types");
pub const LSP_OTHER_HINTS_KEY: &str =
    keyide_platform::product_settings_key_prefix!("editor.inlay-hints.lsp.other");
pub const CODE_VISION_USAGES_KEY: &str =
    keyide_platform::product_settings_key_prefix!("editor.inlay-hints.code_vision.usages");
pub const CODE_VISION_AUTHORS_KEY: &str =
    keyide_platform::product_settings_key_prefix!("editor.inlay-hints.code_vision.authors");

/// Application-wide visibility of the three kinds delivered by the LSP adapter.
#[derive(Clone, Copy)]
pub struct LspInlayHintVisibility {
    pub parameters: bool,
    pub types: bool,
    pub other: bool,
}

pub fn lsp_inlay_hint_visibility(
    settings: Option<&keyide_platform::settings::SettingsService>,
) -> LspInlayHintVisibility {
    let enabled = |key| {
        settings
            .and_then(|settings| {
                settings
                    .get_raw_in(key, SettingScope::Application)
                    .ok()
                    .flatten()
            })
            .and_then(|value| value.as_bool())
            .unwrap_or(true)
    };
    LspInlayHintVisibility {
        parameters: enabled(LSP_PARAMETER_HINTS_KEY),
        types: enabled(LSP_TYPE_HINTS_KEY),
        other: enabled(LSP_OTHER_HINTS_KEY),
    }
}

fn completion_flag(
    settings: &keyide_platform::settings::SettingsService,
    key: &str,
    default: bool,
) -> bool {
    settings
        .get_raw(key)
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

/// Whether typed characters may open code completion automatically.
pub fn completion_popup_on_typing(settings: &keyide_platform::settings::SettingsService) -> bool {
    completion_flag(settings, COMPLETION_AUTO_KEY, COMPLETION_AUTO_DEFAULT)
}

/// Whether the editor should prefer label order over language server result order.
pub fn completion_popup_alphabetical(
    settings: &keyide_platform::settings::SettingsService,
) -> bool {
    completion_flag(settings, COMPLETION_SORT_KEY, COMPLETION_SORT_DEFAULT)
}

pub(crate) fn recent_files_limit_key() -> SettingKey<i32> {
    SettingKey::new(
        ADVANCED_RECENT_FILES_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        DEFAULT_RECENT_FILES_LIMIT,
    )
    .with_validator(|limit| {
        if *limit >= 0 {
            Ok(())
        } else {
            Err("Recent files limit must be non-negative".to_string())
        }
    })
}

pub(crate) fn tool_window_header_drag_key() -> SettingKey<bool> {
    SettingKey::new(
        ADVANCED_TOOL_WINDOW_DRAG_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        DEFAULT_TOOL_WINDOW_HEADER_DRAG,
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", rename_all = "camelCase")]
pub enum CredentialBackendKind {
    #[default]
    System,
    EncryptedFile,
}

impl CredentialBackendKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "系统密钥库",
            Self::EncryptedFile => "加密文件保险库",
        }
    }
}

/// 安全设置（INF-P2.3）：凭据后端选择；秘密本身仍只经 `CredentialStore` 存取。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct SecuritySettings {
    #[serde(default)]
    pub credential_backend: CredentialBackendKind,
}

/// 遥测设置（INF-P2.3）：默认关闭，用户显式开启后才会记录事件名。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct TelemetrySettings {
    #[serde(default)]
    pub enabled: bool,
}

pub fn security_settings_key() -> SettingKey<SecuritySettings> {
    SettingKey::new(
        SECURITY_SETTINGS_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        SecuritySettings::default(),
    )
}

pub fn telemetry_settings_key() -> SettingKey<TelemetrySettings> {
    SettingKey::new(
        TELEMETRY_SETTINGS_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        TelemetrySettings::default(),
    )
}

pub fn updater_settings_key() -> SettingKey<UpdateSettings> {
    SettingKey::new(
        UPDATER_SETTINGS_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        UpdateSettings::default(),
    )
}

/// 用户外观设置（应用级）：界面主题/语法配色方案/图标主题/界面语言。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct AppearanceSettings {
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub syntax_theme: Option<String>,
    #[serde(default)]
    pub icon_theme: Option<String>,
    /// 旧配置的语言字段；只读迁移，保存时不再写出（真源在 `ide.general.xml`）。
    #[serde(default, skip_serializing)]
    pub language: Option<String>,
}

/// 用户（可变）键位方案：名称唯一、继承父方案，并保存该方案自己的动作覆盖。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct UserKeymapScheme {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// `动作 id -> 改绑键串 / null 表示解绑`（仅本方案自己的差异）。
    #[serde(default)]
    pub overrides: BTreeMap<String, Option<String>>,
}

/// 用户键位设置（应用级）：当前方案 + 当前方案覆盖（旧字段）+ 用户可变方案列表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct KeymapSettings {
    #[serde(default)]
    pub scheme: Option<String>,
    #[serde(default)]
    pub overrides: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub user_schemes: Vec<UserKeymapScheme>,
}

/// 工程会话的打开标签快照：按标签顺序保存路径，`active` 记录活动标签。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct SessionTabs {
    #[serde(default)]
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    pub active: Option<PathBuf>,
}

pub fn run_configurations_key() -> SettingKey<RunConfigurationList> {
    platform_run_configurations_key()
}

pub fn debug_adapter_key() -> SettingKey<DebugAdapterConfig> {
    SettingKey::new(
        DEBUG_ADAPTER_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        default_debug_adapter(),
    )
    .with_validator(|config| {
        if config.command.trim().is_empty() {
            Err("调试适配器命令不能为空".to_owned())
        } else {
            Ok(())
        }
    })
}

pub fn debug_breakpoints_key() -> SettingKey<DebugBreakpoints> {
    SettingKey::new(
        DEBUG_BREAKPOINTS_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        DebugBreakpoints::default(),
    )
}

pub fn test_command_key() -> SettingKey<Option<RunConfiguration>> {
    SettingKey::new(
        TEST_COMMAND_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        None,
    )
    .with_validator(|config: &Option<RunConfiguration>| {
        if let Some(config) = config {
            if config.name.trim().is_empty() {
                return Err("测试命令名称不能为空".to_owned());
            }
            if config.program.trim().is_empty() {
                return Err("测试命令程序不能为空".to_owned());
            }
        }
        Ok(())
    })
}

pub fn language_servers_key() -> SettingKey<LanguageServerSettings> {
    SettingKey::new(
        LANGUAGE_SERVERS_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        LanguageServerSettings::default(),
    )
    .with_validator(|settings: &LanguageServerSettings| {
        for (id, server) in &settings.servers {
            if id.trim().is_empty() {
                return Err("语言服务器 id 不能为空".to_owned());
            }
            if let Some(command) = &server.command
                && command.trim().is_empty()
            {
                return Err(format!("语言服务器 {id} 的命令不能为空"));
            }
            if let Some(args) = &server.args
                && args.iter().any(|arg| arg.contains('\0'))
            {
                return Err(format!("语言服务器 {id} 的参数包含非法字符"));
            }
            for key in server.env.keys() {
                if key.trim().is_empty() || key.contains('=') {
                    return Err(format!(
                        "语言服务器 {id} 的环境变量名非法：{key:?}（应为非空且不含 '='）"
                    ));
                }
            }
        }
        Ok(())
    })
}

pub fn import_options_key() -> SettingKey<ImportOptions> {
    SettingKey::new(
        IMPORT_OPTIONS_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        ImportOptions::default(),
    )
}

fn build_script_sync_key() -> SettingKey<BuildScriptSync> {
    SettingKey::new(
        BUILD_SCRIPT_SYNC_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        BuildScriptSync::default(),
    )
}

pub fn last_folder_key() -> SettingKey<Option<PathBuf>> {
    SettingKey::new(
        LAST_FOLDER_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        None,
    )
}

pub fn session_tabs_key() -> SettingKey<SessionTabs> {
    SettingKey::new(
        SESSION_TABS_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        SessionTabs::default(),
    )
}

pub fn session_recent_key() -> SettingKey<Vec<PathBuf>> {
    SettingKey::new(
        SESSION_RECENT_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        Vec::new(),
    )
}

pub fn session_selected_key() -> SettingKey<Option<PathBuf>> {
    SettingKey::new(
        SESSION_SELECTED_KEY,
        SETTINGS_OWNER,
        SettingScope::Project,
        None,
    )
}

pub fn keymap_settings_key() -> SettingKey<KeymapSettings> {
    SettingKey::new(
        KEYMAP_SETTINGS_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        KeymapSettings::default(),
    )
    .with_validator(|settings: &KeymapSettings| {
        if let Some(scheme) = &settings.scheme
            && scheme.trim().is_empty()
        {
            return Err("键位方案 id 不能为空".to_owned());
        }
        validate_keymap_overrides(&settings.overrides)?;
        let mut names = BTreeSet::new();
        for scheme in &settings.user_schemes {
            let name = scheme.name.trim();
            if name.is_empty() {
                return Err("所有按键映射都应具有非空名称".to_owned());
            }
            if !names.insert(name.to_owned()) {
                return Err("所有按键映射都应使用唯一名称".to_owned());
            }
            if let Some(parent) = &scheme.parent
                && parent.trim().is_empty()
            {
                return Err("用户键位方案的父方案 id 不能为空".to_owned());
            }
            validate_keymap_overrides(&scheme.overrides)?;
        }
        Ok(())
    })
}

fn validate_keymap_overrides(overrides: &BTreeMap<String, Option<String>>) -> Result<(), String> {
    for (action, shortcut) in overrides {
        if action.trim().is_empty() {
            return Err("键位覆盖的动作 id 不能为空".to_owned());
        }
        if let Some(shortcut) = shortcut {
            keyide_platform::keymap::normalize_keystrokes(shortcut)
                .map_err(|error| format!("动作 {action} 的快捷键无效: {error}"))?;
        }
    }
    Ok(())
}

pub fn appearance_settings_key() -> SettingKey<AppearanceSettings> {
    SettingKey::new(
        APPEARANCE_SETTINGS_KEY,
        SETTINGS_OWNER,
        SettingScope::Application,
        AppearanceSettings::default(),
    )
    .with_validator(|settings: &AppearanceSettings| {
        for (label, value) in [
            ("主题", &settings.theme),
            ("语法配色方案", &settings.syntax_theme),
            ("图标主题", &settings.icon_theme),
        ] {
            if let Some(value) = value
                && value.trim().is_empty()
            {
                return Err(format!("{label}不能为空"));
            }
        }
        Ok(())
    })
}

/// 幂等注册全部产品设置 schema；应用启动与各加载入口都可安全调用。
pub fn register_schema(application: &Application) -> Result<(), SettingsError> {
    let service = application.settings_service();
    crate::editor::preferences::register(service)?;
    if !service.is_registered(RUN_CONFIGURATIONS_KEY) {
        service.register(&run_configurations_key())?;
    }
    if !service.is_registered(DEBUG_ADAPTER_KEY) {
        service.register(&debug_adapter_key())?;
    }
    if !service.is_registered(DEBUG_BREAKPOINTS_KEY) {
        service.register(&debug_breakpoints_key())?;
    }
    if !service.is_registered(TEST_COMMAND_KEY) {
        service.register(&test_command_key())?;
    }
    if !service.is_registered(LANGUAGE_SERVERS_KEY) {
        service.register(&language_servers_key())?;
    }
    if !service.is_registered(IMPORT_OPTIONS_KEY) {
        service.register(&import_options_key())?;
    }
    if !service.is_registered(BUILD_SCRIPT_SYNC_KEY) {
        service.register(&build_script_sync_key())?;
    }
    if !service.is_registered(LAST_FOLDER_KEY) {
        service.register(&last_folder_key())?;
    }
    if !service.is_registered(SESSION_TABS_KEY) {
        service.register(&session_tabs_key())?;
    }
    if !service.is_registered(SESSION_RECENT_KEY) {
        service.register(&session_recent_key())?;
    }
    if !service.is_registered(SESSION_SELECTED_KEY) {
        service.register(&session_selected_key())?;
    }
    if !service.is_registered(KEYMAP_SETTINGS_KEY) {
        service.register(&keymap_settings_key())?;
    }
    if !service.is_registered(APPEARANCE_SETTINGS_KEY) {
        service.register(&appearance_settings_key())?;
    }
    if !service.is_registered(SECURITY_SETTINGS_KEY) {
        service.register(&security_settings_key())?;
    }
    if !service.is_registered(TELEMETRY_SETTINGS_KEY) {
        service.register(&telemetry_settings_key())?;
    }
    if !service.is_registered(UPDATER_SETTINGS_KEY) {
        service.register(&updater_settings_key())?;
    }
    crate::settings::pages::language_json_schema_page::register_settings(service)?;
    crate::settings::pages::language_json_schema_remote_page::register_settings(service)?;
    crate::settings::pages::editor_grazi_page::register_settings(service)?;
    crate::settings::pages::editor_spelling_page::register_settings(service)?;
    if !service.is_registered(ADVANCED_RECENT_FILES_KEY) {
        service.register(&recent_files_limit_key())?;
    }
    if !service.is_registered(ADVANCED_TOOL_WINDOW_DRAG_KEY) {
        service.register(&tool_window_header_drag_key())?;
    }
    for (key, default) in [
        (COMPLETION_AUTO_KEY, COMPLETION_AUTO_DEFAULT),
        (COMPLETION_SORT_KEY, COMPLETION_SORT_DEFAULT),
        (LSP_PARAMETER_HINTS_KEY, true),
        (LSP_TYPE_HINTS_KEY, true),
        (LSP_OTHER_HINTS_KEY, true),
    ] {
        if !service.is_registered(key) {
            service.register(&SettingKey::new(
                key,
                SETTINGS_OWNER,
                SettingScope::Application,
                default,
            ))?;
        }
    }
    Ok(())
}

fn ensure(application: &Application) -> Result<(), SettingsError> {
    register_schema(application)
}

pub fn load_run_configurations(project: &Project) -> Result<RunConfigurationList, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&run_configurations_key())
}

#[allow(dead_code)] // schema 公共读写入口（测试/设置页之外的调用方）
pub fn save_run_configurations(
    project: &Project,
    list: &RunConfigurationList,
) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project
        .settings_service()
        .set(&run_configurations_key(), list.clone())
}

pub fn load_debug_adapter(project: &Project) -> Result<DebugAdapterConfig, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&debug_adapter_key())
}

#[allow(dead_code)] // 产品 schema 公共读写入口（设置页事务之外的调用方/测试使用）。
pub fn save_debug_adapter(
    project: &Project,
    config: &DebugAdapterConfig,
) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project
        .settings_service()
        .set(&debug_adapter_key(), config.clone())
}

pub fn load_debug_breakpoints(project: &Project) -> Result<DebugBreakpoints, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&debug_breakpoints_key())
}

pub fn save_debug_breakpoints(
    project: &Project,
    breakpoints: &DebugBreakpoints,
) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project
        .settings_service()
        .set(&debug_breakpoints_key(), breakpoints.clone())
}

pub fn load_test_command(project: &Project) -> Result<Option<RunConfiguration>, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&test_command_key())
}

#[allow(dead_code)] // 产品 schema 公共读写入口（设置页事务之外的调用方/测试使用）。
pub fn save_test_command(
    project: &Project,
    config: &RunConfiguration,
) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project
        .settings_service()
        .set(&test_command_key(), Some(config.clone()))
}

/// 读取语言服务器的单层设置（应用级或工程级）；未写入时返回空表。
pub fn load_language_server_settings_in(
    project: &Project,
    scope: SettingScope,
) -> Result<LanguageServerSettings, SettingsError> {
    ensure(project.application())?;
    Ok(project
        .settings_service()
        .get_in(&language_servers_key(), scope)?
        .unwrap_or_default())
}

/// 读取应用级语言服务器设置（无工程时的设置页/工具入口）。
pub fn load_application_language_server_settings(
    application: &Application,
) -> Result<LanguageServerSettings, SettingsError> {
    ensure(application)?;
    Ok(application
        .settings_service()
        .get_in(&language_servers_key(), SettingScope::Application)?
        .unwrap_or_default())
}

/// 应用级 ← 工程级逐字段合并后的有效语言服务器覆盖表。
pub fn load_effective_language_server_settings(
    project: &Project,
) -> Result<LanguageServerSettings, SettingsError> {
    ensure(project.application())?;
    let service = project.settings_service();
    let application = service
        .get_in(&language_servers_key(), SettingScope::Application)?
        .unwrap_or_default();
    let project_layer = service
        .get_in(&language_servers_key(), SettingScope::Project)?
        .unwrap_or_default();
    Ok(LanguageServerSettings::merged(&application, &project_layer))
}

/// 读取当前工程可见范围内的单个服务器有效覆盖（应用级 ← 工程级）。
pub fn load_effective_language_server_override(
    project: &Project,
    server_id: &str,
) -> Result<Option<LanguageServerOverride>, SettingsError> {
    Ok(load_effective_language_server_settings(project)?
        .servers
        .get(server_id)
        .cloned())
}

#[allow(dead_code)] // 产品 schema 公共读写入口（设置页事务之外的运行时/测试调用方）
pub fn save_language_server_settings_in(
    project: &Project,
    scope: SettingScope,
    settings: &LanguageServerSettings,
) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project
        .settings_service()
        .set_in(&language_servers_key(), scope, settings.clone())
}

#[allow(dead_code)] // 应用级 schema 公共读写入口（工具/测试调用方）
pub fn save_application_language_server_settings(
    application: &Application,
    settings: &LanguageServerSettings,
) -> Result<(), SettingsError> {
    ensure(application)?;
    application.settings_service().set_in(
        &language_servers_key(),
        SettingScope::Application,
        settings.clone(),
    )
}

pub fn load_import_options(project: &Project) -> Result<ImportOptions, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&import_options_key())
}

pub fn save_import_options(
    project: &Project,
    options: &ImportOptions,
) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project
        .settings_service()
        .set(&import_options_key(), options.clone())
}

pub(crate) fn load_build_script_sync(project: &Project) -> BuildScriptSync {
    project
        .settings_service()
        .get(&build_script_sync_key())
        .unwrap_or_default()
}

pub fn load_last_folder(application: &Application) -> Result<Option<PathBuf>, SettingsError> {
    ensure(application)?;
    application.settings_service().get(&last_folder_key())
}

pub fn save_last_folder(application: &Application, root: &Path) -> Result<(), SettingsError> {
    ensure(application)?;
    application
        .settings_service()
        .set(&last_folder_key(), Some(root.to_path_buf()))
}

pub fn load_session_tabs(project: &Project) -> Result<SessionTabs, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&session_tabs_key())
}

pub fn load_recent_files(project: &Project) -> Result<Vec<PathBuf>, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&session_recent_key())
}

pub fn save_editor_session(
    project: &Project,
    tabs: &SessionTabs,
    recent: &[PathBuf],
) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project.settings_service().transaction(|transaction| {
        transaction.set(&session_tabs_key(), tabs.clone())?;
        transaction.set(&session_recent_key(), recent.to_vec())?;
        Ok(())
    })
}

pub fn load_keymap_settings(application: &Application) -> Result<KeymapSettings, SettingsError> {
    ensure(application)?;
    application.settings_service().get(&keymap_settings_key())
}

pub fn save_keymap_settings(
    application: &Application,
    settings: &KeymapSettings,
) -> Result<(), SettingsError> {
    ensure(application)?;
    application
        .settings_service()
        .set(&keymap_settings_key(), settings.clone())
}

pub fn load_appearance_settings(
    application: &Application,
) -> Result<AppearanceSettings, SettingsError> {
    ensure(application)?;
    application
        .settings_service()
        .get(&appearance_settings_key())
}

pub fn save_appearance_settings(
    application: &Application,
    settings: &AppearanceSettings,
) -> Result<(), SettingsError> {
    ensure(application)?;
    application
        .settings_service()
        .set(&appearance_settings_key(), settings.clone())
}

pub fn load_selected_path(project: &Project) -> Result<Option<PathBuf>, SettingsError> {
    ensure(project.application())?;
    project.settings_service().get(&session_selected_key())
}

pub fn save_selected_path(project: &Project, path: Option<&Path>) -> Result<(), SettingsError> {
    ensure(project.application())?;
    project
        .settings_service()
        .set(&session_selected_key(), path.map(Path::to_path_buf))
}
