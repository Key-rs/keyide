//! 产品设置 schema（UIF-7 阶段 3v 起实现迁入 `keyide_ui::api::settings::schema`；根包保留薄出口与测试）。

#[cfg(test)]
pub use keyide_platform::execution::RUN_CONFIGURATIONS_KEY;
#[cfg(test)]
pub use keyide_ui::api::settings::schema::IMPORT_OPTIONS_KEY;
pub use keyide_ui::api::settings::schema::*;

use keyide_platform::Application;
use keyide_platform::settings::SettingsError;

#[cfg(test)]
use keyide_platform::debugger::DebugAdapterConfig;
#[cfg(test)]
use keyide_platform::execution::{RunConfiguration, RunConfigurationList};
#[cfg(test)]
use keyide_platform::external_system::ImportOptions;
#[cfg(test)]
use keyide_platform::language::{LanguageServerOverride, LanguageServerSettings};
#[cfg(test)]
use std::path::PathBuf;

/// 幂等注册全部产品设置 schema（同时安装产品默认调试适配器）。
pub fn register(application: &Application) -> Result<(), SettingsError> {
    keyide_ui::api::settings::schema::install_default_debug_adapter(
        crate::debug::default_debug_adapter_config(),
    );
    keyide_ui::api::settings::schema::register_schema(application)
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
