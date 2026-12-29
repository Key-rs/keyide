//! 产品终端运行时（P6.4）：行模式命令会话。
//!
//! 不是完整交互式 PTY：每行命令经系统 shell 启动一个真实子进程，stdout/stderr/退出码复用平台
//! `execution::ProcessService` 与 `ConsoleBuffer`；`cd`/`clear`/`cls` 在会话内处理。

use std::path::{Component, Path, PathBuf};

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::execution::{
    ConsoleBuffer, OutputStream, ProcessConfig, ProcessEvent, ProcessEventStream,
    ProcessExitReason, ProcessHandle, ProcessService, RunConfiguration,
};
use keyide_platform::vfs::LocalFileSystem;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TerminalStatus {
    #[default]
    Idle,
    Running {
        command: String,
        pid: u32,
    },
    Exited {
        command: String,
        code: Option<i32>,
    },
    Stopped {
        command: String,
    },
    Failed {
        message: String,
    },
}

pub struct TerminalRuntime {
    project: Option<Project>,
    root: Option<PathBuf>,
    cwd: Option<PathBuf>,
    status: TerminalStatus,
    console: ConsoleBuffer,
    handle: Option<ProcessHandle>,
    stop_requested: bool,
    _events_task: Option<Task<()>>,
}

impl TerminalRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            project: None,
            root: None,
            cwd: None,
            status: TerminalStatus::Idle,
            console: ConsoleBuffer::new(2000),
            handle: None,
            stop_requested: false,
            _events_task: None,
        }
    }

    #[allow(dead_code)]
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn cwd(&self) -> Option<&Path> {
        self.cwd.as_deref()
    }

    pub fn status(&self) -> &TerminalStatus {
        &self.status
    }

    pub fn console(&self) -> &ConsoleBuffer {
        &self.console
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status, TerminalStatus::Running { .. })
    }

    /// Open the Home terminal at its starting directory, without rebinding a project terminal.
    pub(crate) fn open_global(&mut self, directory: PathBuf, cx: &mut Context<Self>) {
        if self.project.as_ref().and_then(Project::root).is_none() {
            self.reset_directory(Some(directory), cx);
        }
    }

    /// 打开/切换目录：结束旧命令、清空控制台并重置工作目录。
    fn reset_directory(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        self.handle = None;
        self._events_task = None;
        self.stop_requested = false;
        self.root = root.clone();
        self.cwd = root;
        self.status = TerminalStatus::Idle;
        self.console.clear();
        self.console.push_line(
            OutputStream::System,
            "行模式终端：输入命令回车执行；cd 切换目录，clear 清屏",
        );
        cx.notify();
    }

    /// 提交一行命令：内建 `cd`/`clear` 在会话内处理，其余经系统 shell 真实执行。
    pub fn submit(&mut self, input: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let line = input.trim();
        if line.is_empty() {
            return Ok(());
        }
        if let Some(message) = self
            .project
            .as_ref()
            .and_then(crate::runtime::run::restricted_execution)
        {
            self.console.push_line(OutputStream::System, message);
            cx.notify();
            return Err(message.to_string());
        }
        if self.is_running() {
            let message = "终端命令仍在运行，请等待结束或先停止".to_string();
            self.console
                .push_line(OutputStream::System, format!("{message}：{line}"));
            cx.notify();
            return Err(message);
        }
        let (command, argument) = split_command(line);
        if command.eq_ignore_ascii_case("clear") || command.eq_ignore_ascii_case("cls") {
            self.console.clear();
            cx.notify();
            return Ok(());
        }
        self.console
            .push_line(OutputStream::System, format!("> {line}"));
        if command.eq_ignore_ascii_case("cd") {
            return self.change_directory(argument, cx);
        }
        let Some(cwd) = self.cwd.clone() else {
            let message = "没有可用的工作目录（请先打开工程文件夹）".to_string();
            self.status = TerminalStatus::Failed {
                message: message.clone(),
            };
            self.console
                .push_line(OutputStream::System, message.clone());
            cx.notify();
            return Err(message);
        };
        let config = shell_command(line, &cwd);
        let process_config = ProcessConfig::from(&config);
        match ProcessService::new().spawn(
            &crate::runtime::dedicated_runtime(cx.background_executor()),
            &process_config,
        ) {
            Ok(launch) => {
                let pid = launch.handle.pid();
                self.status = TerminalStatus::Running {
                    command: line.to_string(),
                    pid,
                };
                self.stop_requested = false;
                self.handle = Some(launch.handle);
                self._events_task = Some(spawn_event_task(launch.events, cx));
                cx.notify();
                Ok(())
            }
            Err(error) => {
                let message = error.to_string();
                self.status = TerminalStatus::Failed {
                    message: message.clone(),
                };
                self.console
                    .push_line(OutputStream::System, message.clone());
                cx.notify();
                Err(message)
            }
        }
    }

    /// 结束当前命令（等待任务收到退出事件后把状态置为 Stopped）。
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if !self.is_running() {
            return;
        }
        self.stop_requested = true;
        if let Some(handle) = &self.handle {
            handle.kill();
        }
        self.console
            .push_line(OutputStream::System, "正在停止命令…");
        cx.notify();
    }

    fn change_directory(&mut self, argument: &str, cx: &mut Context<Self>) -> Result<(), String> {
        match self.resolve_directory(argument) {
            Ok(directory) => {
                self.cwd = Some(directory.clone());
                self.status = TerminalStatus::Idle;
                self.console.push_line(
                    OutputStream::System,
                    format!("当前目录：{}", directory.display()),
                );
                cx.notify();
                Ok(())
            }
            Err(message) => {
                self.console
                    .push_line(OutputStream::System, format!("cd：{message}"));
                cx.notify();
                Err(message)
            }
        }
    }

    fn resolve_directory(&self, argument: &str) -> Result<PathBuf, String> {
        let base = self
            .cwd
            .clone()
            .or_else(|| self.root.clone())
            .ok_or_else(|| "没有可用的工作目录".to_string())?;
        let argument = argument.trim();
        let target = if argument.is_empty() {
            self.root.clone().unwrap_or(base)
        } else {
            let unquoted = strip_quotes(argument);
            let path = Path::new(unquoted);
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                base.join(path)
            }
        };
        let target = normalize_path(&target);
        if !LocalFileSystem.is_dir(&target) {
            return Err(format!("目录不存在：{}", target.display()));
        }
        Ok(target)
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
                let command = match &self.status {
                    TerminalStatus::Running { command, .. } => command.clone(),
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
                    self.status = TerminalStatus::Stopped { command };
                    self.console.push_line(OutputStream::System, "命令已停止");
                } else {
                    self.status = TerminalStatus::Exited { command, code };
                    let suffix = match (code, reason) {
                        (_, ProcessExitReason::Timeout) => "命令结束 · 执行超时".to_string(),
                        (Some(code), _) => format!("命令结束 · 退出码 {code}"),
                        (None, _) => "命令结束 · 无退出码".to_string(),
                    };
                    self.console.push_line(OutputStream::System, suffix);
                }
                self.stop_requested = false;
            }
        }
        cx.notify();
    }

    pub fn test_begin_command(&mut self, command: &str, pid: u32, cx: &mut Context<Self>) {
        self.console
            .push_line(OutputStream::System, format!("> {command}"));
        self.status = TerminalStatus::Running {
            command: command.to_string(),
            pid,
        };
        self.stop_requested = false;
        cx.notify();
    }

    pub fn test_process_event(&mut self, event: ProcessEvent, cx: &mut Context<Self>) {
        self.on_process_event(event, cx);
    }
}

fn spawn_event_task(mut events: ProcessEventStream, cx: &mut Context<TerminalRuntime>) -> Task<()> {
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

fn split_command(line: &str) -> (&str, &str) {
    match line.find(char::is_whitespace) {
        Some(index) => (&line[..index], line[index..].trim()),
        None => (line, ""),
    }
}

fn strip_quotes(text: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = text
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    text
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn shell_command(command: &str, cwd: &Path) -> RunConfiguration {
    #[cfg(windows)]
    {
        let program = std::env::var("COMSPEC")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "cmd.exe".to_string());
        RunConfiguration::new("terminal", "终端", program)
            .with_args(["/C", command])
            .with_working_directory(cwd)
    }
    #[cfg(not(windows))]
    {
        let program = std::env::var("SHELL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "sh".to_string());
        RunConfiguration::new("terminal", "终端", program)
            .with_args(["-c", command])
            .with_working_directory(cwd)
    }
}

impl crate::runtime::window_services::WindowService for TerminalRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.project = Some(project.clone());
        self.reset_directory(root.and_then(|_| project.root().map(Path::to_path_buf)), cx);
    }
}

#[cfg(test)]
mod tests;
