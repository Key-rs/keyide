//! 产品调试运行时（P5）：断点持久化、DAP 适配器会话驱动与调试状态镜像。
//!
//! 会话流程：initialize → launch →（initialize 响应与 initialized 事件都到达后）
//! setBreakpoints/configurationDone → 等待 stopped/exited/terminated 事件；停止时刷新
//! 线程/栈帧/作用域/变量供 Debug 面板显示。

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::debugger::{
    DapClient, DapServer, DebugAdapterConfig, DebugAdapterDescriptor, DebugAttachConfig,
    DebugLaunchConfig, Scope, StackFrame, ThreadInfo, Variable,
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

/// 产品默认调试适配器配置（GDB DAP；属于 CLion 参考产品，不放在平台默认里）。
pub(crate) fn default_debug_adapter_config() -> DebugAdapterConfig {
    DebugAdapterConfig::new("gdb").with_args(["--interpreter=dap"])
}

pub struct DebugRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    adapter: DebugAdapterConfig,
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
            adapter: default_debug_adapter_config(),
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
        self.adapters = keyide_platform::debugger::adapters(project.application());
        self.breakpoints = match crate::settings_schema::load_debug_breakpoints(project) {
            Ok(breakpoints) => breakpoints,
            Err(error) => {
                crate::debug_log::warn(format!("读取断点设置失败，使用空断点: {error}"));
                DebugBreakpoints::default()
            }
        };
        let mut adapter = match crate::settings_schema::load_debug_adapter(project) {
            Ok(adapter) => adapter,
            Err(error) => {
                crate::debug_log::warn(format!("读取调试适配器配置失败，使用默认 gdb: {error}"));
                default_debug_adapter_config()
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

    fn persist_breakpoints(&self) {
        if let Some(project) = &self.project
            && let Err(error) =
                crate::settings_schema::save_debug_breakpoints(project, &self.breakpoints)
        {
            crate::debug_log::warn(format!("保存断点设置失败: {error}"));
        }
    }

    /// 切换 1 基行号断点并持久化到工程设置。
    pub fn toggle_breakpoint(&mut self, path: &Path, line: u32, cx: &mut Context<Self>) {
        if line == 0 {
            return;
        }
        let enabled = self.breakpoints.toggle(path, line);
        self.persist_breakpoints();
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
            self.persist_breakpoints();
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
            self.persist_breakpoints();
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
}
