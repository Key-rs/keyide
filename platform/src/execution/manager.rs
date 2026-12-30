//! 工程级 RunManager（INF-P1.1）：配置列表持久化、模板创建、活动选择与执行计划入口。
//!
//! 与产品 `run.configurations` 设置键共用 schema：首次访问确保 key 注册，写入走
//! `SettingsService`（带 `$version` 信封与校验），模板来自当前注册的 `ConfigurationType`。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::application::Application;
use crate::logging::LogService;
use crate::project_trust::ProjectTrust;
use crate::settings::{SettingScope, SettingsService};
use crate::tasks::CancelToken;

use super::config::{
    RUN_CONFIGURATIONS_KEY, RunConfiguration, RunConfigurationList, run_configurations_key,
};
use super::runner::{
    ConfigurationFactoryContext, ConfigurationTemplate, RunError, RunExecutor, RunPlan,
};

struct RunManagerInner {
    application: Application,
    project_root: Option<PathBuf>,
    trust: ProjectTrust,
    project_name: String,
    settings: SettingsService,
    state: RefCell<RunConfigurationList>,
}

/// 工程级运行配置管理器；克隆共享同一状态。
#[derive(Clone)]
pub struct RunManager {
    inner: Rc<RunManagerInner>,
}

impl RunManager {
    pub fn new(
        application: Application,
        project_root: Option<PathBuf>,
        project_name: impl Into<String>,
        settings: SettingsService,
    ) -> Self {
        let trust = ProjectTrust::new(&application, project_root.as_deref());
        let manager = Self {
            inner: Rc::new(RunManagerInner {
                application,
                project_root,
                trust,
                project_name: project_name.into(),
                settings,
                state: RefCell::new(RunConfigurationList::default()),
            }),
        };
        if let Err(error) = manager.reload() {
            if let Some(logs) = manager.inner.application.services().get::<LogService>() {
                let _ = logs.warn_with_fields(
                    "run.manager",
                    "加载运行配置失败，使用空列表",
                    [("error", error.to_string())],
                );
            }
            manager.inner.state.replace(RunConfigurationList::default());
        }
        manager
    }

    fn ensure_settings(&self) -> Result<(), RunError> {
        if !self.inner.settings.is_registered(RUN_CONFIGURATIONS_KEY) {
            self.inner
                .settings
                .register(&run_configurations_key())
                .map_err(|error| RunError::Invalid(error.to_string()))?;
        }
        super::startup_tasks::register(&self.inner.settings)
            .map_err(|error| RunError::Invalid(error.to_string()))
    }

    fn factory_context(&self) -> ConfigurationFactoryContext {
        ConfigurationFactoryContext::new(
            self.inner.project_root.clone().unwrap_or_default(),
            self.inner.project_name.clone(),
        )
    }

    pub fn application(&self) -> &Application {
        &self.inner.application
    }

    pub fn project_root(&self) -> Option<&Path> {
        self.inner.project_root.as_deref()
    }

    pub fn project_name(&self) -> &str {
        &self.inner.project_name
    }

    pub fn configurations(&self) -> RunConfigurationList {
        self.inner.state.borrow().clone()
    }

    /// Inspect the current run profile without copying its command data.
    pub fn with_configurations<T>(&self, read: impl FnOnce(&RunConfigurationList) -> T) -> T {
        read(&self.inner.state.borrow())
    }

    pub fn active_configuration(&self) -> Option<RunConfiguration> {
        self.inner.state.borrow().active_configuration().cloned()
    }

    pub fn find(&self, id: &str) -> Option<RunConfiguration> {
        self.inner.state.borrow().find(id).cloned()
    }

    pub fn executor(&self) -> RunExecutor {
        RunExecutor::from_application(&self.inner.application)
    }

    pub fn templates(&self) -> Vec<ConfigurationTemplate> {
        self.executor().templates(&self.factory_context())
    }

    /// 重新从工程设置读取配置列表（外部设置修改后调用）。
    pub fn reload(&self) -> Result<RunConfigurationList, RunError> {
        self.ensure_settings()?;
        let list = self
            .inner
            .settings
            .get_in(&run_configurations_key(), SettingScope::Project)
            .map_err(|error| RunError::Invalid(error.to_string()))?
            .unwrap_or_default();
        *self.inner.state.borrow_mut() = list.clone();
        Ok(list)
    }

    /// 校验并持久化完整配置列表。
    ///
    /// 未知类型的既有配置（例如提供它的插件当前被禁用）原样保留，不阻塞其它配置保存；
    /// 遇到已知类型时仍执行对应工厂校验。
    pub fn save(&self, list: RunConfigurationList) -> Result<(), RunError> {
        let executor = self.executor();
        let context = self.factory_context();
        for configuration in &list.configurations {
            if executor
                .configuration_type(configuration.configuration_type())
                .is_some()
            {
                executor.validate(configuration, &context)?;
            }
        }
        self.ensure_settings()?;
        let settings = &self.inner.settings;
        let startup_update =
            super::startup_tasks::updated_references(settings, &self.inner.state.borrow(), &list);
        settings
            .transaction(|transaction| {
                transaction.set(&run_configurations_key(), list.clone())?;
                if let Some(tasks) = startup_update {
                    transaction.set(&super::startup_tasks::key(), tasks)?;
                }
                Ok(())
            })
            .map_err(|error| RunError::Invalid(error.to_string()))?;
        *self.inner.state.borrow_mut() = list;
        Ok(())
    }

    pub fn set_active(&self, id: &str) -> Result<(), RunError> {
        let mut list = self.configurations();
        if list.find(id).is_none() {
            return Err(RunError::Invalid(format!("未知运行配置 `{id}`")));
        }
        list.set_active(id.to_string());
        self.save(list)
    }

    /// 用户明确选择配置：清除自动候选标记，后续构建目标切换不再覆盖该选择。
    pub fn select_manually(&self, id: &str) -> Result<(), RunError> {
        let mut list = self.configurations();
        let Some(configuration) = list.find_mut(id) else {
            return Err(RunError::Invalid(format!("未知运行配置 `{id}`")));
        };
        configuration.options.remove("keyide.auto");
        list.set_active(id.to_string());
        self.save(list)
    }

    /// 目标面板切换构建目标时，只跟随仍带自动标记的候选配置；
    /// 用户创建、编辑或明确选择的配置保持不变。
    pub fn follow_selected_target(&self, target: Option<&str>) -> Result<bool, RunError> {
        let Some(target) = target else {
            return Ok(false);
        };
        let mut list = self.configurations();
        if let Some(active) = list.active_configuration() {
            if active.option("keyide.auto") != Some("true") {
                return Ok(false);
            }
            if active.option("keyide.target") == Some(target) {
                return Ok(false);
            }
        }
        let Some(next) = list
            .configurations
            .iter()
            .find(|configuration| {
                configuration.option("keyide.auto") == Some("true")
                    && configuration.option("keyide.target") == Some(target)
            })
            .map(|configuration| configuration.id.clone())
        else {
            return Ok(false);
        };
        list.set_active(next);
        self.save(list)?;
        Ok(true)
    }

    /// 按模板创建并持久化一个新配置；id 冲突时自动追加 `-2`、`-3`。
    pub fn create_from_template(&self, template_id: &str) -> Result<RunConfiguration, RunError> {
        let template = self
            .templates()
            .into_iter()
            .find(|template| template.id == template_id)
            .ok_or_else(|| RunError::Invalid(format!("未知配置模板 `{template_id}`")))?;
        let mut configuration = template.configuration;
        if configuration.name.trim().is_empty() {
            configuration.name = template.name;
        }
        let base_id = if configuration.id.trim().is_empty() {
            "run".to_string()
        } else {
            configuration.id.clone()
        };
        let mut list = self.configurations();
        let mut id = base_id.clone();
        let mut suffix = 2u64;
        while list.find(&id).is_some() {
            id = format!("{base_id}-{suffix}");
            suffix += 1;
        }
        configuration.id = id;
        list.configurations.push(configuration.clone());
        if list.active.is_none() {
            list.set_active(configuration.id.clone());
        }
        self.save(list)?;
        Ok(configuration)
    }

    pub fn add(&self, mut configuration: RunConfiguration) -> Result<RunConfiguration, RunError> {
        let mut list = self.configurations();
        self.executor()
            .validate(&configuration, &self.factory_context())?;
        if configuration.id.trim().is_empty() {
            let base = "run".to_string();
            let mut id = base.clone();
            let mut suffix = 2u64;
            while list.find(&id).is_some() {
                id = format!("{base}-{suffix}");
                suffix += 1;
            }
            configuration.id = id;
        } else if list.find(&configuration.id).is_some() {
            return Err(RunError::Invalid(format!(
                "运行配置 id 重复: {}",
                configuration.id
            )));
        }
        list.configurations.push(configuration.clone());
        if list.active.is_none() {
            list.set_active(configuration.id.clone());
        }
        self.save(list)?;
        Ok(configuration)
    }

    pub fn remove(&self, id: &str) -> Result<bool, RunError> {
        let mut list = self.configurations();
        let had_active = list.active.as_deref() == Some(id);
        let before = list.configurations.len();
        list.configurations
            .retain(|configuration| configuration.id != id);
        if list.configurations.len() == before {
            return Ok(false);
        }
        if had_active {
            list.active = list
                .configurations
                .first()
                .map(|configuration| configuration.id.clone());
        }
        self.save(list)?;
        Ok(true)
    }

    /// 为指定配置（缺省活动配置）执行校验、宏展开、前置任务与执行器选择，产出启动计划。
    pub fn prepare(
        &self,
        configuration_id: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<RunPlan, RunError> {
        if !self.inner.trust.is_trusted() {
            return Err(RunError::Invalid(
                "工作区处于受限模式，不能运行项目配置".to_owned(),
            ));
        }
        let configuration = match configuration_id {
            Some(id) => self
                .find(id)
                .ok_or_else(|| RunError::Invalid(format!("未知运行配置 `{id}`")))?,
            None => self
                .active_configuration()
                .ok_or_else(|| RunError::Invalid("当前工程没有运行配置".to_string()))?,
        };
        let executor = self.executor();
        let root = self.inner.project_root.clone().unwrap_or_default();
        executor.prepare(&root, &self.inner.project_name, &configuration, cancel)
    }
}
