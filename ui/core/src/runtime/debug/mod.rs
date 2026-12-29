//! 产品调试运行时（P5）：断点持久化、DAP 适配器会话驱动与调试状态镜像。
//!
//! 会话流程：initialize → launch →（initialize 响应与 initialized 事件都到达后）
//! setBreakpoints/configurationDone → 等待 stopped/exited/terminated 事件；停止时刷新
//! 线程/栈帧/作用域/变量供 Debug 面板显示。

use std::path::{Path, PathBuf};

use gpui_kit::{App, Context, EventEmitter, Task};
use keyide_platform::application::Project;
use keyide_platform::debugger::{
    DapClient, DapServer, DebugAdapterConfig, DebugAdapterDescriptor, DebugAttachConfig,
    DebugLaunchConfig, Scope, StackFrame, ThreadInfo, Variable,
};
use keyide_platform::execution::{ConsoleBuffer, OutputStream};

mod breakpoints;
pub(crate) mod preferences;
mod session;

#[allow(unused_imports)]
pub use crate::settings::schema::DEBUG_ADAPTER_KEY;
pub use breakpoints::DebugBreakpoints;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DebugStatus {
    #[default]
    Idle,
    Starting {
        config_name: String,
    },
    Running {
        config_name: String,
    },
    Stopped {
        config_name: String,
        reason: String,
        thread_id: Option<i64>,
    },
    Terminated {
        config_name: String,
    },
    Failed {
        message: String,
    },
}

pub(crate) enum DebugPresentation {
    Breakpoint,
    ExecutionPoint {
        path: PathBuf,
        line: u32,
        column: u32,
    },
    ClearExecutionPoint,
    ProcessTerminated,
}

impl EventEmitter<DebugPresentation> for DebugRuntime {}

pub(crate) struct BreakpointMarksChanged;

impl EventEmitter<BreakpointMarksChanged> for DebugRuntime {}

pub struct DebugRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    adapter: DebugAdapterConfig,
    default_adapter: DebugAdapterConfig,
    adapter_command_env: Option<&'static str>,
    adapters: Vec<DebugAdapterDescriptor>,
    breakpoints: DebugBreakpoints,
    status: DebugStatus,
    client: Option<DapClient>,
    server: Option<DapServer>,
    tasks: Vec<Task<()>>,
    config_name: Option<String>,
    pending_launch: Option<DebugLaunchConfig>,
    pending_attach: Option<DebugAttachConfig>,
    initialized_received: bool,
    launch_sent: bool,
    configuration_started: bool,
    current_thread_id: Option<i64>,
    stop_sequence: u64,
    temporary_breakpoint: Option<(PathBuf, u32)>,
    process_exited: bool,
    threads: Vec<ThreadInfo>,
    frames: Vec<StackFrame>,
    scopes: Vec<Scope>,
    variables: Vec<Variable>,
    output: ConsoleBuffer,
}

impl DebugRuntime {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::with_default_adapter(DebugAdapterConfig::new(""), None, cx)
    }

    pub fn with_default_adapter(
        default_adapter: DebugAdapterConfig,
        adapter_command_env: Option<&'static str>,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            root: None,
            project: None,
            adapter: default_adapter.clone(),
            default_adapter,
            adapter_command_env,
            adapters: Vec::new(),
            breakpoints: DebugBreakpoints::default(),
            status: DebugStatus::Idle,
            client: None,
            server: None,
            tasks: Vec::new(),
            config_name: None,
            pending_launch: None,
            pending_attach: None,
            initialized_received: false,
            launch_sent: false,
            configuration_started: false,
            current_thread_id: None,
            stop_sequence: 0,
            temporary_breakpoint: None,
            process_exited: false,
            threads: Vec::new(),
            frames: Vec::new(),
            scopes: Vec::new(),
            variables: Vec::new(),
            output: ConsoleBuffer::new(1000),
        }
    }

    #[allow(dead_code)]
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    #[allow(dead_code)]
    pub fn adapter(&self) -> &DebugAdapterConfig {
        &self.adapter
    }

    #[allow(dead_code)] // 调试适配器插件列表查询入口
    pub fn adapters(&self) -> &[DebugAdapterDescriptor] {
        &self.adapters
    }

    pub fn breakpoints(&self) -> &DebugBreakpoints {
        &self.breakpoints
    }

    pub fn status(&self) -> &DebugStatus {
        &self.status
    }

    #[allow(dead_code)]
    pub fn threads(&self) -> &[ThreadInfo] {
        &self.threads
    }

    pub fn frames(&self) -> &[StackFrame] {
        &self.frames
    }

    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }

    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    pub fn output(&self) -> &ConsoleBuffer {
        &self.output
    }

    pub(crate) fn restricted_error(&self) -> Option<&'static str> {
        self.project
            .as_ref()
            .and_then(crate::runtime::run::restricted_execution)
    }

    pub fn active(&self) -> bool {
        self.client.is_some()
            && !self.process_exited
            && !matches!(
                self.status,
                DebugStatus::Idle | DebugStatus::Terminated { .. } | DebugStatus::Failed { .. }
            )
    }

    /// 工程打开/切换：停止旧会话并读取工程级断点与适配器配置。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.reset_session();
        cx.emit(DebugPresentation::ClearExecutionPoint);
        self.root = root.and_then(|_| project.root().map(Path::to_path_buf));
        self.project = Some(project.clone());
        if let Err(error) = preferences::register(project.application().settings_service()) {
            crate::host::log_warn(cx, format!("无法注册调试器设置：{error}"));
        }
        self.adapters = keyide_platform::debugger::adapters(project.application());
        self.breakpoints = match crate::settings::schema::load_debug_breakpoints(project) {
            Ok(breakpoints) => breakpoints,
            Err(error) => {
                crate::host::log_warn(cx, format!("读取断点设置失败，使用空断点: {error}"));
                DebugBreakpoints::default()
            }
        };
        let mut adapter = match crate::settings::schema::load_debug_adapter(project) {
            Ok(adapter) => adapter,
            Err(error) => {
                crate::host::log_warn(
                    cx,
                    format!("读取调试适配器配置失败，使用默认适配器: {error}"),
                );
                self.default_adapter.clone()
            }
        };
        if let Some(env_name) = self.adapter_command_env
            && let Ok(command) = std::env::var(env_name)
            && !command.trim().is_empty()
        {
            adapter.command = command;
        }
        self.adapter = adapter;
        cx.emit(BreakpointMarksChanged);
        cx.notify();
    }

    /// 重新读取工程级调试设置（`debug.adapter`/`debug.breakpoints`）并重置会话；设置页保存后调用。
    pub fn reload_settings(&mut self, cx: &mut Context<Self>) {
        if let (Some(root), Some(project)) = (self.root.clone(), self.project.clone()) {
            self.open_project(Some(root), &project, cx);
        }
    }

    fn persist_breakpoints(&self, cx: &App) {
        if let Some(project) = &self.project
            && let Err(error) =
                crate::settings::schema::save_debug_breakpoints(project, &self.breakpoints)
        {
            crate::host::log_warn(cx, format!("保存断点设置失败: {error}"));
        }
    }

    pub(crate) fn preferences(&self) -> preferences::DebuggerPreferences {
        self.project
            .as_ref()
            .map(|project| preferences::load(project.application().settings_service()))
            .unwrap_or_default()
    }

    pub(crate) fn confirm_removal(&self, path: &Path, line: u32) -> bool {
        self.preferences().confirm_breakpoint_removal && self.breakpoints.has_options(path, line)
    }

    /// 切换 1 基行号断点并持久化到工程设置。
    pub fn toggle_breakpoint(&mut self, path: &Path, line: u32, cx: &mut Context<Self>) {
        if line == 0 {
            return;
        }
        let enabled = self.breakpoints.toggle(path, line);
        self.persist_breakpoints(cx);
        self.sync_breakpoints(path, cx);
        cx.emit(BreakpointMarksChanged);
        self.output.push_line(
            OutputStream::System,
            format!(
                "{}断点 {}:{}",
                if enabled { "添加" } else { "移除" },
                path.display(),
                line
            ),
        );
        cx.notify();
    }

    /// 移除指定文件的 1 基行号断点并持久化（Debug 面板行内移除按钮用）。
    pub fn remove_breakpoint(&mut self, path: &Path, line: u32, cx: &mut Context<Self>) {
        if line == 0 || !self.breakpoints.is_set(path, line) {
            return;
        }
        self.toggle_breakpoint(path, line, cx);
    }

    /// 设置断点条件/日志消息/命中次数条件并持久化；空字符串按清除该条件处理。
    #[allow(dead_code)] // 断点高级选项/测试入口
    pub fn set_breakpoint_options(
        &mut self,
        path: &Path,
        line: u32,
        condition: Option<&str>,
        log_message: Option<&str>,
        hit_condition: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        if line == 0 {
            return false;
        }
        let changed =
            self.breakpoints
                .set_options(path, line, condition, log_message, hit_condition);
        if changed {
            self.persist_breakpoints(cx);
            self.sync_breakpoints(path, cx);
            cx.emit(BreakpointMarksChanged);
            self.output.push_line(
                OutputStream::System,
                format!(
                    "断点 {}:{} 已更新（条件={} 日志={} 命中={}）",
                    path.display(),
                    line,
                    condition.unwrap_or("-"),
                    log_message.unwrap_or("-"),
                    hit_condition.unwrap_or("-")
                ),
            );
            cx.notify();
        }
        changed
    }

    /// 设置异常断点过滤器（如 `raised`/`uncaught`）并持久化；下一次调试会话生效。
    #[allow(dead_code)] // 异常断点/测试入口
    pub fn set_exception_filters(&mut self, filters: Vec<String>, cx: &mut Context<Self>) -> bool {
        let changed = self.breakpoints.set_exception_filters(filters);
        if changed {
            self.persist_breakpoints(cx);
            let active = self.breakpoints.exception_filters();
            self.output.push_line(
                OutputStream::System,
                format!(
                    "异常断点过滤器：{}",
                    if active.is_empty() {
                        "无".to_string()
                    } else {
                        active.join(", ")
                    }
                ),
            );
            cx.notify();
        }
        changed
    }

    #[doc(hidden)]
    pub fn test_set_stopped(&mut self, cx: &mut Context<Self>) {
        self.config_name = Some("调试 demo".into());
        self.status = DebugStatus::Stopped {
            config_name: "调试 demo".into(),
            reason: "breakpoint".into(),
            thread_id: Some(1),
        };
        self.frames = vec![StackFrame {
            id: 11,
            name: "add".into(),
            path: Some(std::path::PathBuf::from("demo.py")),
            line: 3,
            column: 1,
        }];
        self.scopes = vec![Scope {
            name: "Locals".into(),
            variables_reference: 100,
            expensive: false,
        }];
        self.variables = vec![Variable {
            name: "total".into(),
            value: "5".into(),
            type_name: Some("int".into()),
            variables_reference: 0,
        }];
        self.output.push_line(OutputStream::Stdout, "hello debug\n");
        cx.notify();
    }
}

impl crate::runtime::window_services::WindowService for DebugRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        DebugRuntime::open_project(self, root, project, cx);
    }
}
