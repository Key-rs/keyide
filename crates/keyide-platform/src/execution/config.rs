//! 持久化运行配置：程序、参数、工作目录与环境变量（JSON 往返，无 IO）。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunConfiguration {
    pub id: String,
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub working_directory: Option<PathBuf>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

impl RunConfiguration {
    pub fn new(id: impl Into<String>, name: impl Into<String>, program: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            program: program.into(),
            args: Vec::new(),
            working_directory: None,
            env: Vec::new(),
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

    pub fn set_active(&mut self, id: impl Into<String>) {
        self.active = Some(id.into());
    }
}
