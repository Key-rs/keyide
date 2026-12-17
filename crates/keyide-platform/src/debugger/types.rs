//! 中性调试模型：适配器配置、启动配置、断点/栈帧/变量/事件与错误。

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

pub type DebugFuture<T> = Pin<Box<dyn Future<Output = Result<T, DebugError>> + Send + 'static>>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugAdapterConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

impl Default for DebugAdapterConfig {
    fn default() -> Self {
        Self::gdb()
    }
}

impl DebugAdapterConfig {
    pub fn gdb() -> Self {
        Self {
            command: "gdb".into(),
            args: vec!["--interpreter=dap".into()],
            env: Vec::new(),
        }
    }

    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            args: Vec::new(),
            env: Vec::new(),
        }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugLaunchConfig {
    pub program: String,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub stop_on_entry: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceBreakpoint {
    pub line: u32,
    pub condition: Option<String>,
}

impl SourceBreakpoint {
    pub fn line(line: u32) -> Self {
        Self {
            line,
            condition: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breakpoint {
    pub id: Option<i64>,
    pub verified: bool,
    pub path: Option<PathBuf>,
    pub line: u32,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadInfo {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackFrame {
    pub id: i64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub name: String,
    pub variables_reference: i64,
    pub expensive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: String,
    pub type_name: Option<String>,
    pub variables_reference: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoppedEvent {
    pub reason: String,
    pub thread_id: Option<i64>,
    pub all_threads_stopped: bool,
    pub description: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugEvent {
    Initialized,
    Stopped(StoppedEvent),
    Continued {
        thread_id: Option<i64>,
        all_threads_continued: bool,
    },
    Thread {
        reason: String,
        thread_id: i64,
    },
    Output {
        category: String,
        text: String,
    },
    Terminated,
    Exited {
        exit_code: Option<i64>,
    },
    BreakpointChanged {
        reason: String,
        breakpoint: Breakpoint,
    },
    ConnectionClosed {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugError {
    Spawn { command: String, message: String },
    Protocol(String),
    Unavailable(String),
    Disconnected,
}

impl fmt::Display for DebugError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn { command, message } => {
                write!(f, "无法启动调试适配器 `{command}`: {message}")
            }
            Self::Protocol(message) => write!(f, "调试协议错误: {message}"),
            Self::Unavailable(message) => write!(f, "调试器不可用: {message}"),
            Self::Disconnected => f.write_str("调试适配器连接已断开"),
        }
    }
}

impl std::error::Error for DebugError {}
