//! 运行执行框架（INF-P1.1）：ConfigurationType/Factory、ProgramRunner、BeforeRunTask 与 RunExecutor。
//!
//! 配置类型/执行器/前置任务均通过应用级扩展点贡献；执行器先校验并按宏/环境解析配置，
//! 再按顺序执行 BeforeRunTask，最后选择首个 `can_run` 的 ProgramRunner（缺省 LocalProgramRunner）
//! 产出统一的 `ProcessConfig`，产品再交给 `ProcessService` 启动。

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::tasks::CancelToken;

use super::config::{DEFAULT_RUN_CONFIGURATION_TYPE, RunConfiguration};
use super::console::ConsoleLine;
use super::macros::{MacroContext, expand_configuration};
use super::process::ProcessConfig;

pub const RUN_CONFIGURATION_TYPE_EP: ExtensionPoint<ConfigurationType> =
    ExtensionPoint::new("keyide.runConfigurationType", ExtensionArea::Application);
pub const PROGRAM_RUNNER_EP: ExtensionPoint<ProgramRunnerContribution> =
    ExtensionPoint::new("keyide.programRunner", ExtensionArea::Application);
pub const BEFORE_RUN_TASK_EP: ExtensionPoint<BeforeRunTaskContribution> =
    ExtensionPoint::new("keyide.beforeRunTask", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application
        .extensions()
        .declare(&RUN_CONFIGURATION_TYPE_EP)?;
    application.extensions().declare(&PROGRAM_RUNNER_EP)?;
    application.extensions().declare(&BEFORE_RUN_TASK_EP)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationFactoryContext {
    pub project_root: PathBuf,
    pub project_name: String,
}

impl ConfigurationFactoryContext {
    pub fn new(project_root: impl Into<PathBuf>, project_name: impl Into<String>) -> Self {
        Self {
            project_root: project_root.into(),
            project_name: project_name.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationTemplate {
    pub id: String,
    pub type_id: String,
    pub name: String,
    pub description: String,
    pub configuration: RunConfiguration,
}

impl ConfigurationTemplate {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        configuration: RunConfiguration,
    ) -> Self {
        Self {
            id: id.into(),
            type_id: String::new(),
            name: name.into(),
            description: String::new(),
            configuration,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}

pub trait ConfigurationFactory: Send + Sync {
    fn templates(&self, context: &ConfigurationFactoryContext) -> Vec<ConfigurationTemplate>;
    fn validate(
        &self,
        configuration: &RunConfiguration,
        context: &ConfigurationFactoryContext,
    ) -> Result<(), String>;
}

#[derive(Clone)]
pub struct ConfigurationType {
    pub id: String,
    pub display_name: String,
    factory: Arc<dyn ConfigurationFactory>,
}

impl fmt::Debug for ConfigurationType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigurationType")
            .field("id", &self.id)
            .field("display_name", &self.display_name)
            .finish()
    }
}

impl ConfigurationType {
    pub fn new(
        id: impl Into<String>,
        display_name: impl Into<String>,
        factory: Arc<dyn ConfigurationFactory>,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            factory,
        }
    }

    pub fn program() -> Self {
        Self::new(
            DEFAULT_RUN_CONFIGURATION_TYPE,
            "程序",
            Arc::new(ProgramConfigurationFactory),
        )
    }

    pub fn factory(&self) -> Arc<dyn ConfigurationFactory> {
        self.factory.clone()
    }

    pub fn templates(&self, context: &ConfigurationFactoryContext) -> Vec<ConfigurationTemplate> {
        self.factory
            .templates(context)
            .into_iter()
            .map(|mut template| {
                template.type_id.clone_from(&self.id);
                template.configuration.type_id.clone_from(&self.id);
                template
            })
            .collect()
    }

    pub fn validate(
        &self,
        configuration: &RunConfiguration,
        context: &ConfigurationFactoryContext,
    ) -> Result<(), String> {
        if configuration.configuration_type() != self.id {
            return Err(format!(
                "运行配置 {} 属于类型 {}，不能由类型 {} 校验",
                configuration.id,
                configuration.configuration_type(),
                self.id
            ));
        }
        self.factory.validate(configuration, context)
    }
}

/// 内置 `program` 类型工厂：提供默认程序模板并校验名称/程序字段。
pub struct ProgramConfigurationFactory;

impl ConfigurationFactory for ProgramConfigurationFactory {
    fn templates(&self, _context: &ConfigurationFactoryContext) -> Vec<ConfigurationTemplate> {
        vec![
            ConfigurationTemplate::new(
                "program",
                "运行程序",
                RunConfiguration::new("run", "运行程序", "program"),
            )
            .with_description("运行本地可执行程序或解释器"),
        ]
    }

    fn validate(
        &self,
        configuration: &RunConfiguration,
        _context: &ConfigurationFactoryContext,
    ) -> Result<(), String> {
        if configuration.name.trim().is_empty() {
            return Err(format!("运行配置 {} 名称不能为空", configuration.id));
        }
        if configuration.program.trim().is_empty() {
            return Err(format!("运行配置 {} 程序不能为空", configuration.id));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunContext {
    pub project_root: PathBuf,
    pub project_name: String,
    pub configuration: RunConfiguration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedProgram {
    pub runner_id: String,
    pub process: ProcessConfig,
}

/// 程序执行器：决定如何把已解析的运行配置变成可启动进程。
pub trait ProgramRunner: Send + Sync {
    fn id(&self) -> &'static str;
    fn can_run(&self, configuration: &RunConfiguration) -> bool;
    fn prepare(
        &self,
        context: &RunContext,
        configuration: &RunConfiguration,
    ) -> Result<PreparedProgram, RunError>;
}

/// 内置本地程序执行器：直接使用配置程序/参数/工作目录/环境变量启动子进程。
#[derive(Clone, Debug, Default)]
pub struct LocalProgramRunner;

impl ProgramRunner for LocalProgramRunner {
    fn id(&self) -> &'static str {
        "local-program"
    }

    fn can_run(&self, configuration: &RunConfiguration) -> bool {
        !configuration.program.trim().is_empty()
    }

    fn prepare(
        &self,
        context: &RunContext,
        configuration: &RunConfiguration,
    ) -> Result<PreparedProgram, RunError> {
        if configuration.program.trim().is_empty() {
            return Err(RunError::Invalid(format!(
                "运行配置 {} 程序不能为空",
                configuration.id
            )));
        }
        let mut process = ProcessConfig::from(configuration);
        if process.working_directory.is_none() {
            process.working_directory = Some(context.project_root.clone());
        }
        Ok(PreparedProgram {
            runner_id: self.id().to_string(),
            process,
        })
    }
}

/// 运行前任务：构建、准备环境等；可向控制台追加输出，失败/取消会阻止启动程序。
pub trait BeforeRunTask: Send + Sync {
    fn id(&self) -> &'static str;

    fn applies_to(&self, _configuration: &RunConfiguration) -> bool {
        true
    }

    fn run(
        &self,
        context: &RunContext,
        cancel: &CancelToken,
        output: &mut Vec<ConsoleLine>,
    ) -> Result<(), RunError>;
}

#[derive(Clone)]
pub struct ProgramRunnerContribution {
    runner: Arc<dyn ProgramRunner>,
}

impl ProgramRunnerContribution {
    pub fn new(runner: Arc<dyn ProgramRunner>) -> Self {
        Self { runner }
    }

    pub fn runner(&self) -> Arc<dyn ProgramRunner> {
        self.runner.clone()
    }
}

#[derive(Clone)]
pub struct BeforeRunTaskContribution {
    task: Arc<dyn BeforeRunTask>,
}

impl BeforeRunTaskContribution {
    pub fn new(task: Arc<dyn BeforeRunTask>) -> Self {
        Self { task }
    }

    pub fn task(&self) -> Arc<dyn BeforeRunTask> {
        self.task.clone()
    }
}

pub fn contribute_configuration_type(
    host: &mut PluginHost<'_>,
    order: i32,
    configuration_type: ConfigurationType,
) {
    host.register_extension(&RUN_CONFIGURATION_TYPE_EP, order, configuration_type);
}

pub fn contribute_program_runner(
    host: &mut PluginHost<'_>,
    order: i32,
    runner: Arc<dyn ProgramRunner>,
) {
    host.register_extension(
        &PROGRAM_RUNNER_EP,
        order,
        ProgramRunnerContribution::new(runner),
    );
}

pub fn contribute_before_run_task(
    host: &mut PluginHost<'_>,
    order: i32,
    task: Arc<dyn BeforeRunTask>,
) {
    host.register_extension(
        &BEFORE_RUN_TASK_EP,
        order,
        BeforeRunTaskContribution::new(task),
    );
}

pub fn configuration_types(application: &Application) -> Vec<ConfigurationType> {
    let mut types: Vec<ConfigurationType> = application
        .extensions()
        .items(&RUN_CONFIGURATION_TYPE_EP)
        .into_iter()
        .map(|entry| (*entry.value).clone())
        .collect();
    if !types
        .iter()
        .any(|configuration_type| configuration_type.id == DEFAULT_RUN_CONFIGURATION_TYPE)
    {
        types.push(ConfigurationType::program());
    }
    types
}

pub fn program_runners(application: &Application) -> Vec<ProgramRunnerContribution> {
    application
        .extensions()
        .items(&PROGRAM_RUNNER_EP)
        .into_iter()
        .map(|entry| (*entry.value).clone())
        .collect()
}

pub fn before_run_tasks(application: &Application) -> Vec<BeforeRunTaskContribution> {
    application
        .extensions()
        .items(&BEFORE_RUN_TASK_EP)
        .into_iter()
        .map(|entry| (*entry.value).clone())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    Invalid(String),
    UnknownType(String),
    BeforeRun { task: String, message: String },
    Cancelled,
    Runner { runner: String, message: String },
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "运行配置无效: {message}"),
            Self::UnknownType(type_id) => write!(f, "未知运行配置类型 `{type_id}`"),
            Self::BeforeRun { task, message } => {
                write!(f, "运行前任务 `{task}` 失败: {message}")
            }
            Self::Cancelled => f.write_str("运行已取消"),
            Self::Runner { runner, message } => {
                write!(f, "程序执行器 `{runner}` 失败: {message}")
            }
        }
    }
}

impl std::error::Error for RunError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunPlan {
    pub configuration: RunConfiguration,
    pub runner_id: String,
    pub process: ProcessConfig,
    pub before_run_output: Vec<ConsoleLine>,
}

/// 运行执行器：校验/解析配置、执行前置任务、选择执行器并产出进程配置。
#[derive(Clone)]
pub struct RunExecutor {
    types: Vec<ConfigurationType>,
    runners: Vec<Arc<dyn ProgramRunner>>,
    before_run_tasks: Vec<Arc<dyn BeforeRunTask>>,
}

impl fmt::Debug for RunExecutor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunExecutor")
            .field(
                "types",
                &self
                    .types
                    .iter()
                    .map(|configuration_type| configuration_type.id.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("runners", &self.runners.len())
            .field("before_run_tasks", &self.before_run_tasks.len())
            .finish()
    }
}

impl Default for RunExecutor {
    fn default() -> Self {
        Self {
            types: vec![ConfigurationType::program()],
            runners: Vec::new(),
            before_run_tasks: Vec::new(),
        }
    }
}

impl RunExecutor {
    pub fn from_application(application: &Application) -> Self {
        Self {
            types: configuration_types(application),
            runners: program_runners(application)
                .into_iter()
                .map(|contribution| contribution.runner())
                .collect(),
            before_run_tasks: before_run_tasks(application)
                .into_iter()
                .map(|contribution| contribution.task())
                .collect(),
        }
    }

    pub fn with_type(mut self, configuration_type: ConfigurationType) -> Self {
        self.types.push(configuration_type);
        self
    }

    pub fn with_runner(mut self, runner: Arc<dyn ProgramRunner>) -> Self {
        self.runners.push(runner);
        self
    }

    pub fn with_before_run_task(mut self, task: Arc<dyn BeforeRunTask>) -> Self {
        self.before_run_tasks.push(task);
        self
    }

    pub fn types(&self) -> &[ConfigurationType] {
        &self.types
    }

    pub fn configuration_type(&self, id: &str) -> Option<&ConfigurationType> {
        self.types
            .iter()
            .find(|configuration_type| configuration_type.id == id)
    }

    pub fn templates(&self, context: &ConfigurationFactoryContext) -> Vec<ConfigurationTemplate> {
        self.types
            .iter()
            .flat_map(|configuration_type| configuration_type.templates(context))
            .collect()
    }

    pub fn validate(
        &self,
        configuration: &RunConfiguration,
        context: &ConfigurationFactoryContext,
    ) -> Result<(), RunError> {
        let type_id = configuration.configuration_type();
        let Some(configuration_type) = self.configuration_type(type_id) else {
            return Err(RunError::UnknownType(type_id.to_string()));
        };
        configuration_type
            .validate(configuration, context)
            .map_err(RunError::Invalid)
    }

    pub(super) fn can_run(
        &self,
        project_root: &Path,
        project_name: &str,
        configuration: &RunConfiguration,
    ) -> bool {
        let context = ConfigurationFactoryContext::new(project_root, project_name);
        if self.validate(configuration, &context).is_err() {
            return false;
        }
        let macros = MacroContext::for_project(project_root, project_name).with_system_env();
        let resolved = expand_configuration(configuration, &macros);
        self.runners.iter().any(|runner| runner.can_run(&resolved))
            || LocalProgramRunner.can_run(&resolved)
    }

    pub fn prepare(
        &self,
        project_root: &Path,
        project_name: &str,
        configuration: &RunConfiguration,
        cancel: &CancelToken,
    ) -> Result<RunPlan, RunError> {
        if cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        let factory_context = ConfigurationFactoryContext::new(project_root, project_name);
        self.validate(configuration, &factory_context)?;
        let macros = MacroContext::for_project(project_root, project_name).with_system_env();
        let resolved = expand_configuration(configuration, &macros);
        let context = RunContext {
            project_root: project_root.to_path_buf(),
            project_name: project_name.to_string(),
            configuration: resolved.clone(),
        };
        let mut before_run_output = Vec::new();
        for task in &self.before_run_tasks {
            if cancel.is_cancelled() {
                return Err(RunError::Cancelled);
            }
            if !task.applies_to(&resolved) {
                continue;
            }
            task.run(&context, cancel, &mut before_run_output)
                .map_err(|error| match error {
                    RunError::BeforeRun { .. } | RunError::Cancelled => error,
                    other => RunError::BeforeRun {
                        task: task.id().to_string(),
                        message: other.to_string(),
                    },
                })?;
        }
        if cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        let runner = self
            .runners
            .iter()
            .find(|runner| runner.can_run(&resolved))
            .cloned()
            .unwrap_or_else(|| Arc::new(LocalProgramRunner));
        let prepared = runner
            .prepare(&context, &resolved)
            .map_err(|error| match error {
                RunError::Runner { .. } | RunError::Cancelled => error,
                other => RunError::Runner {
                    runner: runner.id().to_string(),
                    message: other.to_string(),
                },
            })?;
        Ok(RunPlan {
            configuration: resolved,
            runner_id: prepared.runner_id,
            process: prepared.process,
            before_run_output,
        })
    }
}
