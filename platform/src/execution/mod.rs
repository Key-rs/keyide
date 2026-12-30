//! 运行/调试/测试共用的执行框架（P5）：运行配置、控制台缓冲与统一子进程管理。
//!
//! `ProcessService::spawn` 的 stdout/stderr 读取与退出等待跑在 GPUI dedicated 任务上（D-P3），
//! 事件经无界通道暴露给前台实体消费；同步 `run_capture` 为阻塞 trait 调用方使用一次性 IO 线程，
//! 超时/退出统一由 Condvar 通知，不做 sleep 轮询。

pub mod debugger;
pub mod external_system;
pub mod startup_tasks;
pub mod test_runner;

mod config;
mod console;
mod macros;
mod manager;
mod process;
mod runner;

#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod target_sync_tests;
#[cfg(test)]
mod tests;

pub use config::{
    DEFAULT_RUN_CONFIGURATION_TYPE, RUN_CONFIGURATIONS_KEY, RunConfiguration, RunConfigurationList,
    run_configurations_key,
};
pub use console::{ConsoleBuffer, ConsoleLine, OutputStream};
pub use macros::{MacroContext, expand_configuration, expand_macros};
pub use manager::RunManager;
pub use process::{
    ProcessConfig, ProcessEncoding, ProcessError, ProcessEvent, ProcessEventStream, ProcessExit,
    ProcessExitReason, ProcessHandle, ProcessIo, ProcessLaunch, ProcessOutput, ProcessService,
    ProcessStdio, spawn_process,
};
pub use runner::{
    BEFORE_RUN_TASK_EP, BeforeRunTask, BeforeRunTaskContribution, ConfigurationFactory,
    ConfigurationFactoryContext, ConfigurationTemplate, ConfigurationType, LocalProgramRunner,
    PROGRAM_RUNNER_EP, PreparedProgram, ProgramConfigurationFactory, ProgramRunner,
    ProgramRunnerContribution, RUN_CONFIGURATION_TYPE_EP, RunContext, RunError, RunExecutor,
    RunPlan, before_run_tasks, configuration_types, contribute_before_run_task,
    contribute_configuration_type, contribute_program_runner, declare_extensions, program_runners,
};

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let manager = RunManager::new(
        context.application.clone(),
        context.root.map(|root| root.to_path_buf()),
        context.name,
        context.settings_service.clone(),
    );
    context.services.register(manager);
}
