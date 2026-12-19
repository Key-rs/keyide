//! 产品设置 schema（INF-P0.2b）：把现有产品键收口为 typed `SettingKey`。
//!
//! 读写统一走 `SettingsService`（带 `$version` 信封、校验与变更事件）；旧的裸 JSON
//! 文件由 v2 服务按 v0 兼容读取，无需手工迁移文件。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use keyide_platform::debugger::DebugAdapterConfig;
use keyide_platform::execution::{
    RunConfiguration, RunConfigurationList,
    run_configurations_key as platform_run_configurations_key,
};
use keyide_platform::external_system::ImportOptions;
use keyide_platform::language::{LanguageServerOverride, LanguageServerSettings};
use keyide_platform::settings::{SettingKey, SettingScope, SettingsError};
use keyide_platform::updater::UpdateSettings;
use keyide_platform::{Application, Project};
use serde::{Deserialize, Serialize};

use crate::debug::{DEBUG_ADAPTER_KEY, DEBUG_BREAKPOINTS_KEY, DebugBreakpoints};
use crate::project_import::IMPORT_OPTIONS_KEY;
use crate::run::RUN_CONFIGURATIONS_KEY;
use crate::test_runtime::TEST_COMMAND_KEY;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
pub struct SecuritySettings {
    #[serde(default)]
    pub credential_backend: CredentialBackendKind,
}

/// 遥测设置（INF-P2.3）：默认关闭，用户显式开启后才会记录事件名。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
pub struct AppearanceSettings {
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub syntax_theme: Option<String>,
    #[serde(default)]
    pub icon_theme: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

/// 用户键位设置（应用级）：当前方案 + `动作 id -> 改绑键串 / null 表示解绑`。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapSettings {
    #[serde(default)]
    pub scheme: Option<String>,
    #[serde(default)]
    pub overrides: BTreeMap<String, Option<String>>,
}

/// 工程会话的打开标签快照：按标签顺序保存路径，`active` 记录活动标签。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
        crate::debug::default_debug_adapter_config(),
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
        for (action, shortcut) in &settings.overrides {
            if action.trim().is_empty() {
                return Err("键位覆盖的动作 id 不能为空".to_owned());
            }
            if let Some(shortcut) = shortcut {
                keyide_platform::keymap::normalize_keystrokes(shortcut)
                    .map_err(|error| format!("动作 {action} 的快捷键无效: {error}"))?;
            }
        }
        Ok(())
    })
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
            ("界面语言", &settings.language),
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
pub fn register(application: &Application) -> Result<(), SettingsError> {
    let service = application.settings_service();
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
    Ok(())
}

fn ensure(application: &Application) -> Result<(), SettingsError> {
    register(application)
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

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::settings::{SETTINGS_CHANGED, SettingScope, SettingsError, SettingsStore};
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(tag: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "keyide-settings-schema-{}-{tag}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn legacy_raw_settings_load_through_schema_and_save_as_versioned_envelopes() {
        let dir = TestDir::new("legacy");
        let root = dir.path.join("project");
        std::fs::create_dir_all(&root).expect("建工程");
        let config = dir.path.join("config");
        let app = Application::new(&config);
        let project = app.open_folder(&root).expect("打开工程");

        // 旧版裸 JSON 文件：run.configurations / debug.adapter / test.command / import options。
        let list = RunConfigurationList {
            configurations: vec![RunConfiguration::new("run", "运行", "python").with_args(["-V"])],
            active: Some("run".into()),
        };
        let adapter = DebugAdapterConfig::new("lldb-dap").with_args(["--stdio"]);
        let command =
            RunConfiguration::new("tests", "测试", "python").with_args(["-m", "unittest"]);
        let options = ImportOptions {
            build_dir: Some(PathBuf::from("out")),
            extra_args: vec!["-G".into()],
            env: Vec::new(),
        };
        project
            .settings()
            .save_json(RUN_CONFIGURATIONS_KEY, &list)
            .expect("写旧 run");
        project
            .settings()
            .save_json(DEBUG_ADAPTER_KEY, &adapter)
            .expect("写旧 debug");
        project
            .settings()
            .save_json(TEST_COMMAND_KEY, &command)
            .expect("写旧 test");
        project
            .settings()
            .save_json(IMPORT_OPTIONS_KEY, &options)
            .expect("写旧 import");

        assert_eq!(load_run_configurations(&project).expect("读 run"), list);
        assert_eq!(load_debug_adapter(&project).expect("读 debug"), adapter);
        assert_eq!(load_test_command(&project).expect("读 test"), Some(command));
        assert_eq!(load_import_options(&project).expect("读 import"), options);

        // 新写入带 $version 信封；新 Application 仍能读回。
        save_run_configurations(&project, &list).expect("保存 run");
        let saved = project
            .settings()
            .load_json::<serde_json::Value>(RUN_CONFIGURATIONS_KEY)
            .expect("读裸文件")
            .expect("已写入");
        assert_eq!(saved["$version"], 1);
        assert!(saved.get("value").is_some());
        let reopened = Application::new(&config)
            .open_folder(&root)
            .expect("重开工程");
        assert_eq!(load_run_configurations(&reopened).expect("重开读"), list);
    }

    #[test]
    fn schema_saves_publish_settings_changed_and_validate_values() {
        let dir = TestDir::new("events");
        let root = dir.path.join("project");
        std::fs::create_dir_all(&root).expect("建工程");
        let config = dir.path.join("config");
        let app = Application::new(&config);
        let project = app.open_folder(&root).expect("打开工程");
        // 应用服务与工程服务共享变更总线：从工程层写入也应被应用侧订阅者看到。
        register(&app).expect("注册 schema");
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let _subscription =
            app.settings_service()
                .message_bus()
                .subscribe(&SETTINGS_CHANGED, move |event| {
                    log.borrow_mut().push(event.clone());
                });

        let command =
            RunConfiguration::new("tests", "测试", "python").with_args(["-m", "unittest"]);
        save_test_command(&project, &command).expect("保存测试命令");
        assert_eq!(events.borrow().len(), 1);
        assert_eq!(events.borrow()[0].key, TEST_COMMAND_KEY);
        assert_eq!(events.borrow()[0].scope, SettingScope::Project);
        assert_eq!(
            events.borrow()[0].new_value.as_ref().unwrap()["name"],
            "测试"
        );

        let bad = RunConfiguration::new("tests", "空程序", "   ");
        let error = save_test_command(&project, &bad).expect_err("校验失败");
        assert!(matches!(
            error,
            SettingsError::Validation { ref key, .. } if key == TEST_COMMAND_KEY
        ));
        assert_eq!(
            project
                .settings_service()
                .get(&test_command_key())
                .expect("未覆盖"),
            Some(command)
        );

        let adapter = DebugAdapterConfig::new("  ");
        assert!(matches!(
            save_debug_adapter(&project, &adapter),
            Err(SettingsError::Validation { .. })
        ));
        assert_eq!(
            project
                .settings_service()
                .get(&debug_adapter_key())
                .expect("默认"),
            crate::debug::default_debug_adapter_config()
        );
    }

    #[test]
    fn language_server_settings_merge_scopes_and_validate_commands_and_env() {
        let dir = TestDir::new("language-servers");
        let root = dir.path.join("project");
        std::fs::create_dir_all(&root).expect("建工程");
        let app = Application::new(dir.path.join("config"));
        let project = app.open_folder(&root).expect("打开工程");
        register(&app).expect("注册 schema");

        let application = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_owned(),
                LanguageServerOverride {
                    command: Some("app-rust-analyzer".into()),
                    args: Some(vec!["--app".into()]),
                    env: BTreeMap::from([
                        ("RUST_LOG".into(), "info".into()),
                        ("APP_ONLY".into(), "1".into()),
                    ]),
                    enabled: Some(true),
                },
            )]),
        };
        save_application_language_server_settings(&app, &application).expect("保存应用层");
        let project_layer = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_owned(),
                LanguageServerOverride {
                    command: None,
                    args: Some(vec!["--project".into()]),
                    env: BTreeMap::from([("RUST_LOG".into(), "debug".into())]),
                    enabled: Some(false),
                },
            )]),
        };
        save_language_server_settings_in(&project, SettingScope::Project, &project_layer)
            .expect("保存工程层");

        assert_eq!(
            load_language_server_settings_in(&project, SettingScope::Application)
                .expect("读应用层"),
            application
        );
        assert_eq!(
            load_language_server_settings_in(&project, SettingScope::Project).expect("读工程层"),
            project_layer
        );
        let effective = load_effective_language_server_settings(&project).expect("有效合并");
        let rust = effective.servers.get("rust").expect("rust 覆盖");
        assert_eq!(rust.command.as_deref(), Some("app-rust-analyzer"));
        assert_eq!(rust.args, Some(vec!["--project".to_string()]));
        assert_eq!(rust.enabled, Some(false));
        assert_eq!(rust.env.get("RUST_LOG").map(String::as_str), Some("debug"));
        assert_eq!(rust.env.get("APP_ONLY").map(String::as_str), Some("1"));

        let bad = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_owned(),
                LanguageServerOverride {
                    command: Some("   ".into()),
                    ..Default::default()
                },
            )]),
        };
        assert!(matches!(
            save_language_server_settings_in(&project, SettingScope::Project, &bad),
            Err(SettingsError::Validation { ref key, .. }) if key == LANGUAGE_SERVERS_KEY
        ));
        let bad_env = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_owned(),
                LanguageServerOverride {
                    env: BTreeMap::from([("A=B".into(), "1".into())]),
                    ..Default::default()
                },
            )]),
        };
        assert!(matches!(
            save_language_server_settings_in(&project, SettingScope::Project, &bad_env),
            Err(SettingsError::Validation { .. })
        ));
        assert_eq!(
            load_language_server_settings_in(&project, SettingScope::Project).expect("未覆盖"),
            project_layer
        );
    }

    #[test]
    fn last_folder_round_trips_and_reads_legacy_raw_path() {
        let dir = TestDir::new("last-folder");
        let app = Application::new(&dir.path);
        let legacy = dir.path.join("legacy-project");
        let store = SettingsStore::new(dir.path.join("settings"));
        store
            .save_json(LAST_FOLDER_KEY, &legacy)
            .expect("写旧裸路径");
        assert_eq!(
            load_last_folder(&app).expect("旧版读取"),
            Some(legacy.clone())
        );
        let saved = dir.path.join("saved-project");
        save_last_folder(&app, &saved).expect("保存");
        let reopened = Application::new(&dir.path);
        assert_eq!(load_last_folder(&reopened).expect("重开读取"), Some(saved));
    }
}
