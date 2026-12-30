//! 目标与构建动作（INF-P1.2c）：外部系统产出中性 `BuildCommand`，平台 `BuildService`
//! 统一执行进程、进度、取消、Readiness 与输出事件，产品 Build 面板/动作消费。
//!
//! 状态机：`Idle -> Running -> Cancelling -> Cancelled | Succeeded | Failed`；一次只允许一个
//! 构建，重跑（Build/Rebuild/Clean）在前一次结束后以新 generation 启动。

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

use futures::StreamExt as _;
use futures::channel::mpsc;
use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::bus::{MessageBus, Subscription, Topic};
use crate::execution::{
    OutputStream, ProcessConfig, ProcessEncoding, ProcessError, ProcessService, ProcessStdio,
};
use crate::logging::LogLevel;
use crate::project_model::ProjectModel;
use crate::project_trust::ProjectTrust;
use crate::readiness::{ReadinessKind, ReadinessTracker};
use crate::runtime::Runtime;
use crate::settings::SettingsSubscription;
use crate::tasks::{
    ProgressReporter, ProgressSnapshot, TaskError, TaskHandle, TaskOutcome, TaskService,
};

use super::{ExternalProjectSystem, ImportOptions, detect};

/// 外部系统动作：构建、重新构建、清理或测试。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildAction {
    Build,
    Rebuild,
    Clean,
    Test,
}

impl BuildAction {
    pub fn id(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Rebuild => "rebuild",
            Self::Clean => "clean",
            Self::Test => "test",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Build => "构建",
            Self::Rebuild => "重新构建",
            Self::Clean => "清理",
            Self::Test => "测试",
        }
    }

    fn operation(self) -> &'static str {
        if self == Self::Test {
            "测试"
        } else {
            "构建"
        }
    }
}

/// 一次构建请求：工程根、导入选项（构建目录/环境）、动作与可选目标。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildRequest {
    pub project_root: PathBuf,
    pub options: ImportOptions,
    pub action: BuildAction,
    pub target: Option<String>,
}

impl BuildRequest {
    pub fn new(
        project_root: impl Into<PathBuf>,
        options: ImportOptions,
        action: BuildAction,
        target: Option<String>,
    ) -> Self {
        Self {
            project_root: project_root.into(),
            options,
            action,
            target,
        }
    }

    pub fn build_dir(&self) -> PathBuf {
        self.options.build_dir_for(&self.project_root)
    }
}

/// 外部系统产出的中性构建命令；平台统一用 `ProcessService` 执行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildCommand {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub working_directory: Option<PathBuf>,
    /// 在主动作之前顺序执行的前置命令（如重新构建前清理产物）；任一失败即停止。
    pub pre_commands: Vec<BuildCommand>,
}

impl BuildCommand {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            working_directory: None,
            pre_commands: Vec::new(),
        }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_env(mut self, env: impl IntoIterator<Item = (String, String)>) -> Self {
        self.env = env.into_iter().collect();
        self
    }

    pub fn with_working_directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(dir.into());
        self
    }

    pub fn with_pre_command(mut self, command: BuildCommand) -> Self {
        self.pre_commands.push(command);
        self
    }

    fn display_single(&self) -> String {
        let mut parts = vec![self.program.clone()];
        for arg in &self.args {
            if arg.is_empty() || arg.chars().any(char::is_whitespace) {
                parts.push(format!("\"{arg}\""));
            } else {
                parts.push(arg.clone());
            }
        }
        parts.join(" ")
    }

    pub fn display_line(&self) -> String {
        let mut lines: Vec<String> = self
            .pre_commands
            .iter()
            .map(BuildCommand::display_line)
            .collect();
        lines.push(self.display_single());
        lines.join(" && ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildError {
    NotSupported,
    NotApplicable,
    ToolMissing(String),
    Failed(String),
    Cancelled,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported => f.write_str("该外部构建系统不支持构建动作"),
            Self::NotApplicable => f.write_str("当前工程不适用于该构建系统"),
            Self::ToolMissing(tool) => write!(f, "构建工具不可用: {tool}"),
            Self::Failed(message) => write!(f, "构建失败: {message}"),
            Self::Cancelled => f.write_str("构建已取消"),
        }
    }
}

impl std::error::Error for BuildError {}

/// 启动构建的入口错误（状态机/参数拒绝）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildStartError {
    Restricted,
    NoProjectRoot,
    NoSystem,
    Unsupported,
    UnknownTarget(String),
    AlreadyRunning,
    Command(BuildError),
}

impl fmt::Display for BuildStartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Restricted => {
                f.write_str("Build is unavailable in Restricted Mode. Trust this workspace first.")
            }
            Self::NoProjectRoot => f.write_str("当前工程没有根目录，无法构建"),
            Self::NoSystem => f.write_str("当前工程没有可用的外部构建系统"),
            Self::Unsupported => f.write_str("当前构建系统不支持构建动作"),
            Self::UnknownTarget(target) => write!(f, "未知构建目标 `{target}`"),
            Self::AlreadyRunning => f.write_str("已有构建正在进行，请先停止"),
            Self::Command(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BuildStartError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuildStatus {
    #[default]
    Idle,
    Running,
    Cancelling,
    Succeeded,
    Failed,
    Cancelled,
}

impl BuildStatus {
    pub fn is_running(self) -> bool {
        matches!(self, Self::Running | Self::Cancelling)
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildSnapshot {
    pub generation: u64,
    pub status: BuildStatus,
    pub action: Option<BuildAction>,
    pub target: Option<String>,
    pub system_id: Option<String>,
    pub system_name: Option<String>,
    pub command: Option<String>,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub progress: ProgressSnapshot,
}

/// 构建事件：状态快照 + stdout/stderr 行（按 generation 归属）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildEvent {
    State(BuildSnapshot),
    Output {
        generation: u64,
        stream: OutputStream,
        text: String,
    },
}

pub const BUILD_EVENTS: Topic<BuildEvent> = Topic::new("keyide.build.events");

pub struct BuildEventStream {
    receiver: mpsc::UnboundedReceiver<BuildEvent>,
}

impl BuildEventStream {
    pub async fn next(&mut self) -> Option<BuildEvent> {
        self.receiver.next().await
    }
}

struct ActiveBuild {
    generation: u64,
    task: TaskHandle<crate::execution::ProcessOutput>,
}

struct BuildInner {
    application: Application,
    project_root: Option<PathBuf>,
    trust: Rc<ProjectTrust>,
    _trust_subscription: SettingsSubscription,
    tasks: TaskService,
    readiness: ReadinessTracker,
    model: Rc<ProjectModel>,
    bus: MessageBus,
    state: RefCell<BuildSnapshot>,
    progress: RefCell<ProgressReporter>,
    active: RefCell<Option<ActiveBuild>>,
    generation: Cell<u64>,
    streams: RefCell<Vec<mpsc::UnboundedSender<BuildEvent>>>,
}

/// Project 级构建服务；克隆共享同一状态机。
#[derive(Clone)]
pub struct BuildService {
    inner: Rc<BuildInner>,
}

impl BuildService {
    pub(crate) fn new(
        application: Application,
        project_root: Option<PathBuf>,
        tasks: TaskService,
        readiness: ReadinessTracker,
        model: Rc<ProjectModel>,
        bus: MessageBus,
        trust: Rc<ProjectTrust>,
    ) -> Self {
        let inner = Rc::new_cyclic(|inner: &std::rc::Weak<BuildInner>| {
            let weak = inner.clone();
            let trust_subscription = trust.subscribe(move || {
                if let Some(inner) = weak.upgrade()
                    && !inner.trust.is_trusted()
                {
                    Self { inner }.cancel();
                }
            });
            BuildInner {
                application,
                project_root,
                trust,
                _trust_subscription: trust_subscription,
                tasks,
                readiness,
                model,
                bus,
                state: RefCell::new(BuildSnapshot::default()),
                progress: RefCell::new(ProgressReporter::new()),
                active: RefCell::new(None),
                generation: Cell::new(0),
                streams: RefCell::new(Vec::new()),
            }
        });
        Self { inner }
    }

    pub fn project_root(&self) -> Option<&std::path::Path> {
        self.inner.project_root.as_deref()
    }

    pub fn state(&self) -> BuildSnapshot {
        let mut snapshot = self.inner.state.borrow().clone();
        snapshot.progress = self.inner.progress.borrow().snapshot();
        snapshot
    }

    pub fn status(&self) -> BuildStatus {
        self.inner.state.borrow().status
    }

    pub fn is_running(&self) -> bool {
        self.status().is_running()
    }

    /// 当前工程是否具备可执行构建动作的外部系统。
    pub fn can_build(&self) -> bool {
        if !self.inner.trust.is_trusted() {
            return false;
        }
        let Some(root) = self.inner.project_root.as_deref() else {
            return false;
        };
        detect(&self.inner.application, root).is_some_and(|system| system.supports_build())
    }

    pub fn selected_test_system(&self) -> Option<std::sync::Arc<dyn ExternalProjectSystem>> {
        if !self.inner.trust.is_trusted() || self.inner.model.selected_target().is_none() {
            return None;
        }
        detect(&self.inner.application, self.inner.project_root.as_deref()?)
            .filter(|system| system.supports_test() || system.supports_test_cases())
    }

    pub fn event_stream(&self) -> BuildEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.streams.borrow_mut().push(sender);
        BuildEventStream { receiver }
    }

    pub fn subscribe(&self, handler: impl Fn(&BuildEvent) + 'static) -> Subscription {
        self.inner.bus.subscribe(&BUILD_EVENTS, handler)
    }

    /// 启动一次构建动作。已有构建进行中时返回 `AlreadyRunning`。
    pub fn start(
        &self,
        runtime: &Runtime,
        options: ImportOptions,
        action: BuildAction,
        target: Option<String>,
    ) -> Result<u64, BuildStartError> {
        if !self.inner.trust.is_trusted() {
            return Err(BuildStartError::Restricted);
        }
        if self.is_running() {
            return Err(BuildStartError::AlreadyRunning);
        }
        let root = self
            .inner
            .project_root
            .clone()
            .ok_or(BuildStartError::NoProjectRoot)?;
        let system = detect(&self.inner.application, &root).ok_or(BuildStartError::NoSystem)?;
        if action == BuildAction::Test && !system.supports_test() {
            return Err(BuildStartError::Unsupported);
        }
        if let Some(id) = &target
            && self.inner.model.snapshot().module(id).is_none()
        {
            return Err(BuildStartError::UnknownTarget(id.clone()));
        }
        let request = BuildRequest::new(root, options, action, target.clone());
        let command = match system.build_command(&request) {
            Ok(command) => command,
            Err(BuildError::NotSupported) => return Err(BuildStartError::Unsupported),
            Err(BuildError::NotApplicable) => return Err(BuildStartError::NoSystem),
            Err(error) => return Err(BuildStartError::Command(error)),
        };
        if !self.inner.trust.is_trusted() {
            return Err(BuildStartError::Restricted);
        }
        let command_line = command.display_line();
        let mut process_configs: Vec<ProcessConfig> = command
            .pre_commands
            .iter()
            .map(process_config_for)
            .collect();
        process_configs.push(process_config_for(&command));
        let system_id = system.id().to_string();
        let system_name = system.display_name().to_string();

        let previous = self.inner.active.borrow_mut().take();
        if let Some(previous) = previous {
            previous.task.cancel();
        }
        let generation = self.inner.generation.get().wrapping_add(1);
        self.inner.generation.set(generation);

        let progress = ProgressReporter::new();
        progress.set_cancellable(true);
        progress.set_stage(action.label());
        progress.set_message(command_line.clone());
        *self.inner.progress.borrow_mut() = progress.clone();
        {
            let mut state = self.inner.state.borrow_mut();
            *state = BuildSnapshot {
                generation,
                status: BuildStatus::Running,
                action: Some(action),
                target: target.clone(),
                system_id: Some(system_id.clone()),
                system_name: Some(system_name.clone()),
                command: Some(command_line.clone()),
                exit_code: None,
                error: None,
                progress: ProgressSnapshot::default(),
            };
        }

        let guard = self.inner.readiness.begin(ReadinessKind::Building);
        let tasks = self.inner.tasks.clone();
        let service_for_completion = self.clone();
        let progress_work = progress.clone();
        let task_label = format!("{}项目", action.label());
        let handle = tasks.spawn_with_completion(
            runtime,
            task_label,
            move |cancel, task_progress| {
                progress_work.mirror_to(task_progress);
                let configs = process_configs.clone();
                async move {
                    if cancel.is_cancelled() {
                        return Err(TaskError::Cancelled);
                    }
                    let mut stdout = String::new();
                    let mut stderr = String::new();
                    let mut last = None;
                    for config in &configs {
                        if cancel.is_cancelled() {
                            return Err(TaskError::Cancelled);
                        }
                        let output = match ProcessService::new().run_capture(config, &cancel) {
                            Ok(output) => output,
                            Err(ProcessError::Cancelled) => return Err(TaskError::Cancelled),
                            Err(error) => return Err(TaskError::Failed(error.to_string())),
                        };
                        append_captured_output(&mut stdout, &output.stdout);
                        append_captured_output(&mut stderr, &output.stderr);
                        let success = output.success();
                        last = Some(output);
                        if !success {
                            break;
                        }
                    }
                    let Some(last) = last else {
                        return Err(TaskError::Failed("构建命令为空".to_string()));
                    };
                    Ok(crate::execution::ProcessOutput {
                        code: last.code,
                        reason: last.reason,
                        stdout,
                        stderr,
                    })
                }
            },
            move |_app, result, outcome| {
                drop(guard);
                if service_for_completion.inner.generation.get() != generation {
                    return;
                }
                service_for_completion.finish_build(
                    generation,
                    action,
                    target,
                    system_id,
                    system_name,
                    command_line,
                    result.cloned(),
                    outcome,
                );
            },
        );
        if self.status() == BuildStatus::Cancelling {
            handle.cancel();
        }
        *self.inner.active.borrow_mut() = Some(ActiveBuild {
            generation,
            task: handle,
        });
        self.publish_state();
        Ok(generation)
    }

    /// 请求取消进行中的构建：`Running -> Cancelling`，进程树清理后进入 `Cancelled`。
    pub fn cancel(&self) -> bool {
        let mut transitioned = false;
        {
            let mut state = self.inner.state.borrow_mut();
            match state.status {
                BuildStatus::Running => {
                    state.status = BuildStatus::Cancelling;
                    transitioned = true;
                }
                BuildStatus::Cancelling => {}
                _ => return false,
            }
        }
        if !transitioned {
            return false;
        }
        if let Some(active) = self.inner.active.borrow().as_ref() {
            active.task.cancel();
        }
        self.publish_state();
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_build(
        &self,
        generation: u64,
        action: BuildAction,
        target: Option<String>,
        system_id: String,
        system_name: String,
        command: String,
        result: Option<crate::execution::ProcessOutput>,
        outcome: &TaskOutcome,
    ) {
        let active = {
            let mut active = self.inner.active.borrow_mut();
            match active.as_ref() {
                Some(current) if current.generation == generation => active.take(),
                _ => None,
            }
        };
        if active.is_none() {
            return;
        }
        let progress = self.inner.progress.borrow().clone();
        let logs = self.inner.application.logs();
        let operation = action.operation();
        let cancelled = self.inner.state.borrow().status == BuildStatus::Cancelling
            || matches!(outcome, TaskOutcome::Cancelled);

        let mut status = BuildStatus::Cancelled;
        let mut exit_code = None;
        let mut error = None;

        if cancelled {
            progress.set_stage("已取消");
            let _ = logs.log_with_fields(
                LogLevel::Info,
                "build.service",
                format!("{operation}已取消"),
                [
                    ("system", system_id.clone()),
                    ("action", action.id().to_string()),
                ],
            );
        } else if let Some(output) = result {
            for line in output.stdout.lines() {
                self.emit_event(BuildEvent::Output {
                    generation,
                    stream: OutputStream::Stdout,
                    text: line.to_string(),
                });
            }
            for line in output.stderr.lines() {
                self.emit_event(BuildEvent::Output {
                    generation,
                    stream: OutputStream::Stderr,
                    text: line.to_string(),
                });
            }
            exit_code = output.code;
            if output.success() {
                status = BuildStatus::Succeeded;
                let message = format!("{operation}完成");
                progress.set_stage(message.as_str());
                progress.set_progress(1, Some(1));
                let _ = logs.log_with_fields(
                    LogLevel::Info,
                    "build.service",
                    message,
                    [
                        ("system", system_id.clone()),
                        ("action", action.id().to_string()),
                    ],
                );
            } else {
                let message = match output.reason {
                    crate::execution::ProcessExitReason::Timeout => format!("{operation}超时"),
                    _ => match output.code {
                        Some(code) => format!("{}失败（退出码 {code}）", action.label()),
                        None => format!("{}失败", action.label()),
                    },
                };
                status = BuildStatus::Failed;
                progress.set_stage(format!("{operation}失败"));
                log_build_failure(&logs, &system_id, action, &message);
                error = Some(message);
            }
        } else {
            let message = match outcome {
                TaskOutcome::Failed(message) => message.clone(),
                TaskOutcome::Cancelled => format!("{operation}已取消"),
                TaskOutcome::Done => format!("{operation}失败"),
            };
            status = BuildStatus::Failed;
            progress.set_stage(format!("{operation}失败"));
            log_build_failure(&logs, &system_id, action, &message);
            error = Some(message);
        }

        self.finish_snapshot(
            generation,
            status,
            Some(action),
            target,
            Some(system_id),
            Some(system_name),
            Some(command),
            exit_code,
            error,
        );
        drop(active);
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_snapshot(
        &self,
        generation: u64,
        status: BuildStatus,
        action: Option<BuildAction>,
        target: Option<String>,
        system_id: Option<String>,
        system_name: Option<String>,
        command: Option<String>,
        exit_code: Option<i32>,
        error: Option<String>,
    ) {
        {
            let mut state = self.inner.state.borrow_mut();
            state.generation = generation;
            state.status = status;
            state.action = action;
            state.target = target;
            state.system_id = system_id;
            state.system_name = system_name;
            state.command = command;
            state.exit_code = exit_code;
            state.error = error;
        }
        self.publish_state();
    }

    fn publish_state(&self) {
        self.emit_event(BuildEvent::State(self.state()));
    }

    fn emit_event(&self, event: BuildEvent) {
        self.inner.bus.publish(&BUILD_EVENTS, &event);
        let mut streams = self.inner.streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(event.clone()).is_ok());
    }
}

fn append_captured_output(target: &mut String, addition: &str) {
    if addition.is_empty() {
        return;
    }
    if !target.is_empty() && !target.ends_with('\n') {
        target.push('\n');
    }
    target.push_str(addition);
}

fn process_config_for(command: &BuildCommand) -> ProcessConfig {
    let mut config = ProcessConfig::new(&command.program)
        .with_args(command.args.clone())
        .with_env(
            command
                .env
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        )
        .with_stdin(ProcessStdio::Null)
        .with_encoding(ProcessEncoding::Utf8);
    if let Some(dir) = &command.working_directory {
        config = config.with_working_directory(dir);
    }
    config
}

fn log_build_failure(
    logs: &crate::logging::LogService,
    system_id: &str,
    action: BuildAction,
    message: &str,
) {
    let _ = logs.log_with_fields(
        LogLevel::Error,
        "build.service",
        format!("{}失败", action.operation()),
        [
            ("system", system_id.to_string()),
            ("action", action.id().to_string()),
            ("error", message.to_string()),
        ],
    );
}
