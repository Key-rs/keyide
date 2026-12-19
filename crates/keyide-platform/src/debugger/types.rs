//! 中性调试模型：适配器配置、启动配置、断点/栈帧/变量/事件与错误。

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type DebugFuture<T> = Pin<Box<dyn Future<Output = Result<T, DebugError>> + Send + 'static>>;

/// 调试适配器反向请求处理器：`command`/`arguments` 原样来自适配器，返回 DAP 响应 body 或错误消息。
pub type DebugReverseRequestHandler =
    Arc<dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync>;

/// DAP `initialize` 请求里的客户端身份（由产品/调用方注入，平台只给中性默认值）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugClientInfo {
    pub id: String,
    pub name: String,
    pub adapter_id: String,
    pub locale: String,
}

impl DebugClientInfo {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            adapter_id: "debug-adapter".to_string(),
            locale: "en-US".to_string(),
        }
    }

    pub fn with_adapter_id(mut self, adapter_id: impl Into<String>) -> Self {
        self.adapter_id = adapter_id.into();
        self
    }

    pub fn with_locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = locale.into();
        self
    }
}

impl Default for DebugClientInfo {
    fn default() -> Self {
        Self::new("debug-client", "Debug Client")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugAdapterConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

impl DebugAdapterConfig {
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceBreakpoint {
    pub line: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_condition: Option<String>,
}

impl SourceBreakpoint {
    pub fn line(line: u32) -> Self {
        Self {
            line,
            condition: None,
            log_message: None,
            hit_condition: None,
        }
    }

    pub fn with_condition(mut self, condition: impl Into<String>) -> Self {
        let condition = condition.into();
        self.condition = (!condition.trim().is_empty()).then_some(condition);
        self
    }

    pub fn with_log_message(mut self, log_message: impl Into<String>) -> Self {
        let log_message = log_message.into();
        self.log_message = (!log_message.trim().is_empty()).then_some(log_message);
        self
    }

    pub fn with_hit_condition(mut self, hit_condition: impl Into<String>) -> Self {
        let hit_condition = hit_condition.into();
        self.hit_condition = (!hit_condition.trim().is_empty()).then_some(hit_condition);
        self
    }
}

/// 附加到已运行进程的调试配置；`process_id` 与 `program` 至少提供一个。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugAttachConfig {
    pub process_id: Option<i64>,
    pub program: Option<String>,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub stop_on_entry: bool,
}

impl DebugAttachConfig {
    pub fn process(process_id: i64) -> Self {
        Self {
            process_id: Some(process_id),
            ..Self::default()
        }
    }

    pub fn program(program: impl Into<String>) -> Self {
        Self {
            program: Some(program.into()),
            ..Self::default()
        }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_working_directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(dir.into());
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

    pub fn with_stop_on_entry(mut self, stop: bool) -> Self {
        self.stop_on_entry = stop;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EvaluateResult {
    pub result: String,
    pub type_name: Option<String>,
    pub variables_reference: i64,
    pub named_variables: Option<i64>,
    pub indexed_variables: Option<i64>,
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
