//! 产品运行运行时（P5）：加载工程级 `RunConfigurationList`，启动/停止真实进程并维护控制台。
//!
//! 控制台日志与状态都在 `RunRuntime` Entity 上；Run 面板 observe 它渲染。进程 IO 由平台
//! `execution::ProcessService` 跑在 GPUI dedicated 任务；事件经 `ProcessEventStream` 回到前台。

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::execution::{
    ConsoleBuffer, OutputStream, ProcessConfig, ProcessEvent, ProcessEventStream,
    ProcessExitReason, ProcessHandle, ProcessService, RunConfiguration, RunConfigurationList,
};
use keyide_platform::settings::SettingsSubscription;
use keyide_platform::tasks::{CancelToken, TaskGroup, TaskService};
use keyide_platform::test_runner::TestRunSummary;

pub(crate) mod editor;
pub(crate) mod widget;
pub use editor::RunConfigurationsView;

pub fn active_configuration_editor(
    cx: &gpui_kit::App,
) -> Option<gpui_kit::Entity<RunConfigurationsView>> {
    editor::active_view(cx)
}

pub fn active_configuration_editor_window(cx: &gpui_kit::App) -> Option<gpui_kit::AnyWindowHandle> {
    editor::active_window(cx)
}

/// Adapter-owned configuration type/option names shared by the Cargo editor.
pub const CARGO_CONFIGURATION_TYPE: &str = "cargo";
pub const CARGO_OPTION_PACKAGE: &str = "cargo.package";
pub const CARGO_OPTION_BIN: &str = "cargo.bin";
pub const CARGO_OPTION_MANIFEST: &str = "cargo.manifest";
pub const CARGO_OPTION_TOOLCHAIN: &str = "cargo.toolchain";

/// Open the singleton run-configuration editor for the active project.
pub fn open_configuration_editor(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) -> bool {
    editor::open(window, cx)
}

use widget::{RunWidget, RunWidgetProcess, RunWidgetProcessKind};

#[allow(unused_imports)]
pub use keyide_platform::execution::RUN_CONFIGURATIONS_KEY;

pub(crate) fn restricted_execution(project: &Project) -> Option<&'static str> {
    (!project.is_trusted()).then(|| {
        if project.application().i18n().active_locale().language() == "zh" {
            "受限模式下无法执行此操作。请先信任此工作区。"
        } else {
            "This action is unavailable in Restricted Mode. Trust this workspace first."
        }
    })
}

/// Background execution has its own task group so revocation stops just that work
/// synchronously, without cancelling indexing or waiting for the GPUI lifecycle update.
pub(crate) struct ProjectExecutionTasks {
    group: TaskGroup,
    _trust_subscription: SettingsSubscription,
}

impl ProjectExecutionTasks {
    pub(crate) fn new(project: &Project, label: &str) -> Self {
        let group = project.task_group().child(label, Default::default());
        let group_for_trust = group.clone();
        let subscription = project.subscribe_trust_changes(move |project| {
            if !project.is_trusted() {
                group_for_trust.cancel_all();
            }
        });
        Self {
            group,
            _trust_subscription: subscription,
        }
    }

    pub(crate) fn service(&self) -> TaskService {
        self.group.service()
    }
}

impl Drop for ProjectExecutionTasks {
    fn drop(&mut self) {
        self.group.dispose();
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RunStatus {
    #[default]
    Idle,
    Running {
        config_name: String,
        pid: u32,
    },
    Exited {
        config_name: String,
        code: Option<i32>,
    },
    Stopped {
        config_name: String,
    },
    Failed {
        config_name: Option<String>,
        message: String,
    },
}

pub struct RunRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    configurations: RunConfigurationList,
    status: RunStatus,
    widget: RunWidget,
    console: ConsoleBuffer,
    handle: Option<ProcessHandle>,
    stop_requested: bool,
    _events_task: Option<Task<()>>,
}

impl RunRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            project: None,
            configurations: RunConfigurationList::default(),
            status: RunStatus::Idle,
            widget: RunWidget::default(),
            console: ConsoleBuffer::default(),
            handle: None,
            stop_requested: false,
            _events_task: None,
        }
    }

    #[allow(dead_code)]
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    #[allow(dead_code)]
    pub fn configurations(&self) -> &RunConfigurationList {
        &self.configurations
    }

    #[allow(dead_code)]
    pub fn active_configuration(&self) -> Option<&RunConfiguration> {
        self.configurations.active_configuration()
    }

    pub fn status(&self) -> &RunStatus {
        &self.status
    }

    pub fn console(&self) -> &ConsoleBuffer {
        &self.console
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status, RunStatus::Running { .. })
    }

    /// 打开/切换工程：停止旧进程、清空控制台并读取工程级运行配置。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.handle = None;
        self._events_task = None;
        self.stop_requested = false;
        self.root = root;
        self.project = Some(project.clone());
        self.status = RunStatus::Idle;
        self.console.clear();
        let manager = project.run_manager();
        self.configurations = match manager.reload() {
            Ok(list) => list,
            Err(error) => {
                if let Some(host) = crate::host::host_services(cx) {
                    host.log_warn(&format!("读取运行配置失败，使用空列表: {error}"));
                }
                manager.configurations()
            }
        };
        self.widget = RunWidget::bind(project, &self.configurations, cx);
        cx.notify();
    }

    /// 保存运行配置列表到工程级设置（RunManager 统一校验与持久化）。
    #[allow(dead_code)] // 配置管理/测试入口；设置页事务通过 reload_settings 同步
    pub fn save_configurations(
        &mut self,
        project: &Project,
        list: RunConfigurationList,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let manager = project.run_manager();
        manager
            .save(list.clone())
            .map_err(|error| error.to_string())?;
        self.project = Some(project.clone());
        self.install_configurations(list);
        cx.notify();
        Ok(())
    }

    /// 设置页事务保存后重新读取配置，不重写文件。
    pub fn reload_settings(
        &mut self,
        project: &Project,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let manager = project.run_manager();
        let list = manager.reload().map_err(|error| error.to_string())?;
        self.project = Some(project.clone());
        self.install_configurations(list);
        cx.notify();
        Ok(())
    }

    /// 切换活动运行配置并持久化。
    #[allow(dead_code)] // 配置切换 UI 入口（后续设置/下拉）
    pub fn activate_configuration(
        &mut self,
        project: &Project,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let manager = project.run_manager();
        manager
            .select_manually(id)
            .map_err(|error| error.to_string())?;
        self.configurations = manager.configurations();
        self.project = Some(project.clone());
        self.widget.selection_changed(&self.configurations, true);
        cx.notify();
        Ok(())
    }

    fn install_configurations(&mut self, list: RunConfigurationList) {
        let selected_changed = self.active_configuration().map(|config| &config.id)
            != list.active_configuration().map(|config| &config.id);
        self.widget.selection_changed(&list, selected_changed);
        self.configurations = list;
    }

    pub(crate) fn widget_configuration(&self) -> Option<&RunConfiguration> {
        self.widget.main(&self.configurations)
    }

    pub(crate) fn widget_primary_process(&self) -> Option<&RunWidgetProcess> {
        self.widget.primary_process()
    }

    pub(crate) fn widget_processes(&self) -> &[RunWidgetProcess] {
        self.widget.processes()
    }

    pub(crate) fn widget_run_is_primary(&self) -> bool {
        match self.status {
            // Tests use the Run console but never create a run-widget process slot.
            RunStatus::Running { pid: 0, .. } => true,
            RunStatus::Running { .. } => self
                .widget_primary_process()
                .is_some_and(|process| process.kind == RunWidgetProcessKind::Run),
            _ => false,
        }
    }

    pub(crate) fn widget_debug_started(
        &mut self,
        config: &RunConfiguration,
        cx: &mut Context<Self>,
    ) {
        self.widget.started(RunWidgetProcessKind::Debug, config);
        cx.notify();
    }

    pub(crate) fn widget_debug_ended(&mut self, cx: &mut Context<Self>) {
        if self.widget.ended(RunWidgetProcessKind::Debug) {
            cx.notify();
        }
    }

    pub(crate) fn forget_widget_debug(&mut self, cx: &mut Context<Self>) {
        self.widget.clear_process(RunWidgetProcessKind::Debug);
        cx.notify();
    }

    pub(crate) fn promote_widget_process(
        &mut self,
        kind: RunWidgetProcessKind,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.widget.promote(kind) {
            return false;
        }
        cx.notify();
        true
    }

    pub(crate) fn start_widget_configuration(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.start_configuration(true, cx)
    }

    /// 启动当前活动配置的进程并消费其输出事件。
    pub fn start_active(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.start_configuration(false, cx)
    }

    fn start_configuration(
        &mut self,
        from_widget: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(message) = self.project.as_ref().and_then(restricted_execution) {
            return Err(message.to_string());
        }
        if self.is_running() {
            return Err("已有运行中的配置，请先停止".to_string());
        }
        let config = if from_widget {
            self.widget_configuration()
        } else {
            self.active_configuration()
        };
        let (Some(config), Some(project)) = (config.cloned(), self.project.as_ref()) else {
            self.widget.clear_process(RunWidgetProcessKind::Run);
            let message = "当前工程没有运行配置".to_string();
            self.status = RunStatus::Failed {
                config_name: None,
                message: message.clone(),
            };
            self.console
                .push_line(OutputStream::System, message.clone());
            cx.notify();
            return Err(message);
        };
        self.console.clear();
        let plan = match project
            .run_manager()
            .prepare(Some(&config.id), &CancelToken::new())
        {
            Ok(plan) => plan,
            Err(error) => {
                self.widget.clear_process(RunWidgetProcessKind::Run);
                let message = error.to_string();
                self.status = RunStatus::Failed {
                    config_name: Some(config.name.clone()),
                    message: message.clone(),
                };
                self.console
                    .push_line(OutputStream::System, message.clone());
                cx.notify();
                return Err(message);
            }
        };
        if let Some(message) = restricted_execution(project) {
            return Err(message.to_string());
        }
        for line in &plan.before_run_output {
            self.console.push_line(line.stream, line.text.clone());
        }
        self.launch_configuration(&config.name, &plan.process, Some(&config), cx)
    }

    /// A discovered test is not a persistent RunManager configuration.
    pub(crate) fn start_test_case(
        &mut self,
        config: &RunConfiguration,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let project = self.project.as_ref().ok_or("没有打开的工程")?;
        if let Some(message) = restricted_execution(project) {
            return Err(message.to_string());
        }
        if self.is_running() {
            return Err("已有运行中的配置，请先停止".to_string());
        }
        self.console.clear();
        let process = ProcessConfig::from_run_configuration(config);
        self.launch_configuration(&config.name, &process, None, cx)
    }

    fn launch_configuration(
        &mut self,
        name: &str,
        process: &ProcessConfig,
        widget: Option<&RunConfiguration>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let command = if process.args.is_empty() {
            process.program.clone()
        } else {
            format!("{} {}", process.program, process.args.join(" "))
        };
        self.console
            .push_line(OutputStream::System, format!("运行 {name}：{command}"));
        match ProcessService::new().spawn(
            &crate::runtime::dedicated_runtime(cx.background_executor()),
            process,
        ) {
            Ok(launch) => {
                if let Some(config) = widget {
                    self.widget.started(RunWidgetProcessKind::Run, config);
                }
                self.status = RunStatus::Running {
                    config_name: name.to_owned(),
                    pid: launch.handle.pid(),
                };
                self.stop_requested = false;
                self.handle = Some(launch.handle);
                self._events_task = Some(spawn_event_task(launch.events, cx));
                cx.notify();
                Ok(())
            }
            Err(error) => {
                self.widget.clear_process(RunWidgetProcessKind::Run);
                let message = error.to_string();
                self.status = RunStatus::Failed {
                    config_name: Some(name.to_owned()),
                    message: message.clone(),
                };
                self.console
                    .push_line(OutputStream::System, message.clone());
                cx.notify();
                Err(message)
            }
        }
    }

    pub(crate) fn can_stop(&self) -> bool {
        self.handle.is_some() && !self.stop_requested
    }

    /// 结束当前运行的进程（等待任务收到退出事件后把状态置为 Stopped）。
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = &self.handle else {
            return;
        };
        self.stop_requested = true;
        handle.kill();
        self.console
            .push_line(OutputStream::System, "正在停止进程…");
        cx.notify();
    }

    fn on_process_event(&mut self, event: ProcessEvent, cx: &mut Context<Self>) {
        match event {
            ProcessEvent::Stdout(line) => {
                self.console.push_line(OutputStream::Stdout, line);
            }
            ProcessEvent::Stderr(line) => {
                self.console.push_line(OutputStream::Stderr, line);
            }
            ProcessEvent::Exited { code, reason } => {
                self.widget.ended(RunWidgetProcessKind::Run);
                let config_name = match &self.status {
                    RunStatus::Running { config_name, .. } => config_name.clone(),
                    _ => String::new(),
                };
                self.handle = None;
                if self.stop_requested
                    || matches!(
                        reason,
                        ProcessExitReason::Stopped
                            | ProcessExitReason::Killed
                            | ProcessExitReason::Cancelled
                    )
                {
                    self.status = RunStatus::Stopped { config_name };
                    self.console.push_line(OutputStream::System, "进程已停止");
                } else {
                    self.status = RunStatus::Exited { config_name, code };
                    let suffix = match (code, reason) {
                        (_, ProcessExitReason::Timeout) => "进程结束 · 执行超时".to_string(),
                        (Some(code), _) => format!("进程结束 · 退出码 {code}"),
                        (None, _) => "进程结束".to_string(),
                    };
                    self.console.push_line(OutputStream::System, suffix);
                }
                self.stop_requested = false;
            }
        }
        cx.notify();
    }

    /// 测试运行等外部任务复用 Run 控制台：清空控制台并进入运行中状态（`pid = 0` 表示非真实进程）。
    pub fn begin_external_task(
        &mut self,
        name: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(message) = self.project.as_ref().and_then(restricted_execution) {
            return Err(message.to_string());
        }
        if self.is_running() {
            return Err("已有运行中的配置，请先停止".to_string());
        }
        let title = format!("{label} {name}");
        self.widget.clear_process(RunWidgetProcessKind::Run);
        self.console.clear();
        self.console.push_line(OutputStream::System, title.clone());
        self.status = RunStatus::Running {
            config_name: title,
            pid: 0,
        };
        self.stop_requested = false;
        cx.notify();
        Ok(())
    }

    /// 向当前控制台追加外部任务输出（按行写入）。
    pub fn append_console(&mut self, stream: OutputStream, text: &str, cx: &mut Context<Self>) {
        for line in text.lines() {
            self.console.push_line(stream, line.to_string());
        }
        cx.notify();
    }

    /// 外部测试任务结束：追加汇总行并把状态置为已结束（成功退出码 0，否则 1）。
    pub fn finish_external_task(
        &mut self,
        name: &str,
        summary: &TestRunSummary,
        cx: &mut Context<Self>,
    ) {
        let title = format!("测试 {name}");
        self.console.push_line(
            OutputStream::System,
            format!(
                "测试结束：通过 {} · 失败 {} · 跳过 {} · 取消 {}",
                summary.passed, summary.failed, summary.skipped, summary.cancelled
            ),
        );
        self.status = RunStatus::Exited {
            config_name: title,
            code: Some(if summary.succeeded() { 0 } else { 1 }),
        };
        self.stop_requested = false;
        cx.notify();
    }

    /// 外部任务失败/取消：写一行原因并置为失败状态。
    pub fn fail_external_task(&mut self, label: &str, message: &str, cx: &mut Context<Self>) {
        self.console
            .push_line(OutputStream::System, message.to_string());
        self.status = RunStatus::Failed {
            config_name: Some(label.to_string()),
            message: message.to_string(),
        };
        self.stop_requested = false;
        cx.notify();
    }

    /// 诊断/测试：当前是否已请求停止（仅暴露只读状态）。
    pub fn stop_requested(&self) -> bool {
        self.stop_requested
    }

    #[doc(hidden)]
    pub fn set_stop_requested_for_test(&mut self, value: bool) {
        self.stop_requested = value;
    }

    #[doc(hidden)]
    pub fn test_begin_run(&mut self, config_name: &str, pid: u32, cx: &mut Context<Self>) {
        self.console.clear();
        self.console
            .push_line(OutputStream::System, format!("运行 {config_name}"));
        self.status = RunStatus::Running {
            config_name: config_name.to_string(),
            pid,
        };
        self.stop_requested = false;
        cx.notify();
    }

    #[doc(hidden)]
    pub fn test_process_event(&mut self, event: ProcessEvent, cx: &mut Context<Self>) {
        self.on_process_event(event, cx);
    }
}

fn spawn_event_task(mut events: ProcessEventStream, cx: &mut Context<RunRuntime>) -> Task<()> {
    cx.spawn(async move |weak, cx| {
        while let Some(event) = events.next().await {
            if weak
                .update(cx, |runtime, cx| runtime.on_process_event(event, cx))
                .is_err()
            {
                break;
            }
        }
    })
}

impl crate::runtime::window_services::WindowService for RunRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        RunRuntime::open_project(self, root, project, cx);
    }
}
