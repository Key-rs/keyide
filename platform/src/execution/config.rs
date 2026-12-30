//! 持久化运行配置：类型、程序、参数、工作目录与环境变量（JSON 往返，无 IO）。
//!
//! `RUN_CONFIGURATIONS_SETTING_KEY` 的 typed schema 也由平台提供，`RunManager` 与产品设置页
//! 共用同一校验规则；`type_id` 标记配置由哪个 `ConfigurationType` 处理（缺省 `program`）。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::settings::{SettingKey, SettingScope};

pub const RUN_CONFIGURATIONS_KEY: &str = "run.configurations";
pub const DEFAULT_RUN_CONFIGURATION_TYPE: &str = "program";

fn default_configuration_type() -> String {
    DEFAULT_RUN_CONFIGURATION_TYPE.to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunConfiguration {
    pub id: String,
    pub name: String,
    #[serde(default = "default_configuration_type")]
    pub type_id: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub working_directory: Option<PathBuf>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, String>,
}

impl Default for RunConfiguration {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            type_id: default_configuration_type(),
            program: String::new(),
            args: Vec::new(),
            working_directory: None,
            env: Vec::new(),
            options: BTreeMap::new(),
        }
    }
}

impl RunConfiguration {
    pub fn new(id: impl Into<String>, name: impl Into<String>, program: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            type_id: default_configuration_type(),
            program: program.into(),
            args: Vec::new(),
            working_directory: None,
            env: Vec::new(),
            options: BTreeMap::new(),
        }
    }

    pub fn with_type_id(mut self, type_id: impl Into<String>) -> Self {
        self.type_id = type_id.into();
        self
    }

    pub fn configuration_type(&self) -> &str {
        if self.type_id.trim().is_empty() {
            DEFAULT_RUN_CONFIGURATION_TYPE
        } else {
            &self.type_id
        }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_working_directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(dir.into());
        self
    }

    pub fn with_option(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.options.insert(key.into(), value.into());
        self
    }

    pub fn option(&self, key: &str) -> Option<&str> {
        self.options.get(key).map(String::as_str)
    }

    pub fn with_env(
        mut self,
        env: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        self.env = env
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect();
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunConfigurationList {
    #[serde(default)]
    pub configurations: Vec<RunConfiguration>,
    #[serde(default)]
    pub active: Option<String>,
}

impl RunConfigurationList {
    pub fn active_configuration(&self) -> Option<&RunConfiguration> {
        if let Some(active) = &self.active
            && let Some(found) = self
                .configurations
                .iter()
                .find(|configuration| &configuration.id == active)
        {
            return Some(found);
        }
        self.configurations.first()
    }

    pub fn find(&self, id: &str) -> Option<&RunConfiguration> {
        self.configurations
            .iter()
            .find(|configuration| configuration.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut RunConfiguration> {
        self.configurations
            .iter_mut()
            .find(|configuration| configuration.id == id)
    }

    pub fn set_active(&mut self, id: impl Into<String>) {
        self.active = Some(id.into());
    }
}

/// 运行配置列表的 typed setting（工程作用域，旧裸 JSON 按 v0 兼容读取）。
pub fn run_configurations_key() -> SettingKey<RunConfigurationList> {
    SettingKey::new(
        RUN_CONFIGURATIONS_KEY,
        "core",
        SettingScope::Project,
        RunConfigurationList::default(),
    )
    .with_validator(|list| {
        let mut seen = std::collections::HashSet::new();
        for config in &list.configurations {
            if config.id.trim().is_empty() {
                return Err("运行配置 id 不能为空".to_owned());
            }
            if !seen.insert(config.id.as_str()) {
                return Err(format!("运行配置 id 重复: {}", config.id));
            }
            if config.name.trim().is_empty() {
                return Err(format!("运行配置 {} 名称不能为空", config.id));
            }
            if config.configuration_type() == DEFAULT_RUN_CONFIGURATION_TYPE
                && config.program.trim().is_empty()
            {
                return Err(format!("运行配置 {} 程序不能为空", config.id));
            }
        }
        Ok(())
    })
}
