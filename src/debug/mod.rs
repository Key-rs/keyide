//! 产品调试运行时（P5）：断点持久化、DAP 适配器会话驱动与调试状态镜像。
//!
//! 会话流程：initialize → launch →（initialize 响应与 initialized 事件都到达后）
//! setBreakpoints/configurationDone → 等待 stopped/exited/terminated 事件；停止时刷新
//! 线程/栈帧/作用域/变量供 Debug 面板显示。

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::debugger::{
    DapClient, DapServer, DebugAdapterConfig, DebugLaunchConfig, Scope, StackFrame, ThreadInfo,
    Variable,
};
use keyide_platform::execution::{ConsoleBuffer, OutputStream};

mod breakpoints;
mod session;

#[cfg(test)]
mod tests;

pub use breakpoints::DebugBreakpoints;

pub const DEBUG_ADAPTER_KEY: &str = "debug.adapter";
pub const DEBUG_BREAKPOINTS_KEY: &str = "debug.breakpoints";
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

pub struct DebugRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    adapter: DebugAdapterConfig,
    breakpoints: DebugBreakpoints,
    status: DebugStatus,
    client: Option<DapClient>,
    server: Option<DapServer>,
    tasks: Vec<Task<()>>,
    config_name: Option<String>,
    pending_launch: Option<DebugLaunchConfig>,
    initialized_received: bool,
    launch_sent: bool,
    configuration_started: bool,
    current_thread_id: Option<i64>,
    threads: Vec<ThreadInfo>,
    frames: Vec<StackFrame>,
    scopes: Vec<Scope>,
    variables: Vec<Variable>,
    output: ConsoleBuffer,
}

impl DebugRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            project: None,
            adapter: DebugAdapterConfig::default(),
            breakpoints: DebugBreakpoints::default(),
            status: DebugStatus::Idle,
            client: None,
            server: None,
            tasks: Vec::new(),
            config_name: None,
            pending_launch: None,
            initialized_received: false,
            launch_sent: false,
            configuration_started: false,
            current_thread_id: None,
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

    pub fn active(&self) -> bool {
        self.client.is_some()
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
        self.root = root;
        self.project = Some(project.clone());
        self.breakpoints = match project
            .settings()
            .load_json::<DebugBreakpoints>(DEBUG_BREAKPOINTS_KEY)
        {
            Ok(Some(breakpoints)) => breakpoints,
            Ok(None) => DebugBreakpoints::default(),
            Err(error) => {
                eprintln!("keyide: 读取断点设置失败，使用空断点: {error}");
                DebugBreakpoints::default()
            }
        };
        let mut adapter = match project
            .settings()
            .load_json::<DebugAdapterConfig>(DEBUG_ADAPTER_KEY)
        {
            Ok(Some(adapter)) => adapter,
            Ok(None) => DebugAdapterConfig::default(),
            Err(error) => {
                eprintln!("keyide: 读取调试适配器配置失败，使用默认 gdb: {error}");
                DebugAdapterConfig::default()
            }
        };
        if let Ok(command) = std::env::var("KEYIDE_DAP_SERVER")
            && !command.trim().is_empty()
        {
            adapter.command = command;
        }
        self.adapter = adapter;
        cx.notify();
    }

    /// 重新读取工程级调试设置（`debug.adapter`/`debug.breakpoints`）并重置会话；设置页保存后调用。
    pub fn reload_settings(&mut self, cx: &mut Context<Self>) {
        if let (Some(root), Some(project)) = (self.root.clone(), self.project.clone()) {
            self.open_project(Some(root), &project, cx);
        }
    }

    /// 切换 1 基行号断点并持久化到工程设置。
    pub fn toggle_breakpoint(&mut self, path: &Path, line: u32, cx: &mut Context<Self>) {
        if line == 0 {
            return;
        }
        let enabled = self.breakpoints.toggle(path, line);
        if let Some(project) = &self.project
            && let Err(error) = project
                .settings()
                .save_json(DEBUG_BREAKPOINTS_KEY, &self.breakpoints)
        {
            eprintln!("keyide: 保存断点设置失败: {error}");
        }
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
}
