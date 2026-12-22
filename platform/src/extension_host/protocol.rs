//! Extension Host JSON-RPC 2.0 编解码与协议载荷（INF-P2.2a）。
//!
//! 传输复用 [`crate::json_transport`] 的 `Content-Length` framing；本模块只负责 JSON-RPC 信封、
//! 初始化握手与贡献/设置/命令载荷。所有载荷是中性 serde 数据，不依赖 GPUI。

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandPlace, CommandToggle};
use crate::extension_host::manifest::{EXTENSION_HOST_API_VERSION, RuntimePermissionGrant};
use crate::settings::SettingScope;

pub const JSONRPC_VERSION: &str = "2.0";
pub const METHOD_INITIALIZE: &str = "extensionHost/initialize";
pub const METHOD_SHUTDOWN: &str = "extensionHost/shutdown";
pub const METHOD_LOG: &str = "extensionHost/log";
pub const METHOD_COMMAND_EXECUTE: &str = "command/execute";
pub const METHOD_DID_CHANGE_CONFIGURATION: &str = "workspace/didChangeConfiguration";
pub const METHOD_CANCEL_REQUEST: &str = "$/cancelRequest";
pub const METHOD_HOST_REQUEST_PERMISSION: &str = "host/requestPermission";

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;
pub const SERVER_ERROR: i64 = -32000;
pub const PERMISSION_DENIED: i64 = -32003;

/// JSON-RPC 请求/响应 id：数字或字符串（与规范一致）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RpcId {
    Number(i64),
    String(String),
}

impl RpcId {
    pub fn parse(value: &Value) -> Option<Self> {
        match value {
            Value::Number(number) => number.as_i64().map(Self::Number),
            Value::String(text) => Some(Self::String(text.clone())),
            _ => None,
        }
    }

    pub fn to_value(&self) -> Value {
        match self {
            Self::Number(number) => Value::from(*number),
            Self::String(text) => Value::String(text.clone()),
        }
    }
}

impl fmt::Display for RpcId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(f, "{number}"),
            Self::String(text) => write!(f, "{text:?}"),
        }
    }
}

/// JSON-RPC 错误对象。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    pub fn parse_error(message: impl Into<String>) -> Self {
        Self::new(PARSE_ERROR, message)
    }

    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self::new(INVALID_REQUEST, message)
    }

    pub fn method_not_found(method: &str) -> Self {
        Self::new(METHOD_NOT_FOUND, format!("未知方法: {method}"))
    }

    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(INVALID_PARAMS, message)
    }

    pub fn internal_error(message: impl Into<String>) -> Self {
        Self::new(INTERNAL_ERROR, message)
    }

    pub fn server_error(code: i64, message: impl Into<String>) -> Self {
        Self::new(code, message)
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON-RPC 错误 {}: {}", self.code, self.message)
    }
}

impl std::error::Error for RpcError {}

/// 一条已校验的 JSON-RPC 消息。
#[derive(Clone, Debug, PartialEq)]
pub enum JsonRpcMessage {
    Request {
        id: RpcId,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
        params: Value,
    },
    Success {
        id: RpcId,
        result: Value,
    },
    Failure {
        id: Option<RpcId>,
        error: RpcError,
    },
}

impl JsonRpcMessage {
    /// 严格解析一条 JSON-RPC 2.0 消息；违反信封字段时返回协议错误。
    pub fn parse(value: &Value) -> Result<Self, RpcError> {
        let Some(object) = value.as_object() else {
            return Err(RpcError::invalid_request("JSON-RPC 消息必须是对象"));
        };
        if object.get("jsonrpc").and_then(Value::as_str) != Some(JSONRPC_VERSION) {
            return Err(RpcError::invalid_request("jsonrpc 字段必须为 \"2.0\""));
        }
        let id_value = object.get("id");
        let id = match id_value {
            Some(Value::Null) | None => None,
            Some(value) => Some(
                RpcId::parse(value)
                    .ok_or_else(|| RpcError::invalid_request("id 必须是数字或字符串"))?,
            ),
        };
        if let Some(method_value) = object.get("method") {
            let Some(method) = method_value.as_str() else {
                return Err(RpcError::invalid_request("method 必须是字符串"));
            };
            if method.is_empty() {
                return Err(RpcError::invalid_request("method 不能为空"));
            }
            let params = object.get("params").cloned().unwrap_or(Value::Null);
            return Ok(match id {
                Some(id) => Self::Request {
                    id,
                    method: method.to_string(),
                    params,
                },
                None => Self::Notification {
                    method: method.to_string(),
                    params,
                },
            });
        }
        if let Some(error_value) = object.get("error") {
            let error: RpcError = serde_json::from_value(error_value.clone())
                .map_err(|err| RpcError::invalid_request(format!("error 对象无效: {err}")))?;
            return Ok(Self::Failure { id, error });
        }
        if let Some(id) = id {
            if let Some(result) = object.get("result") {
                return Ok(Self::Success {
                    id,
                    result: result.clone(),
                });
            }
            return Err(RpcError::invalid_request("响应消息缺少 result 或 error"));
        }
        Err(RpcError::invalid_request(
            "消息必须包含 method、result 或 error 之一",
        ))
    }
}

pub fn request_value(id: RpcId, method: &str, params: Value) -> Value {
    json!({
        "jsonrpc": JSONRPC_VERSION,
        "id": id.to_value(),
        "method": method,
        "params": params,
    })
}

pub fn notification_value(method: &str, params: Value) -> Value {
    json!({
        "jsonrpc": JSONRPC_VERSION,
        "method": method,
        "params": params,
    })
}

pub fn success_response_value(id: RpcId, result: Value) -> Value {
    json!({
        "jsonrpc": JSONRPC_VERSION,
        "id": id.to_value(),
        "result": result,
    })
}

pub fn error_response_value(id: Option<RpcId>, error: &RpcError) -> Value {
    json!({
        "jsonrpc": JSONRPC_VERSION,
        "id": id.map(|id| id.to_value()).unwrap_or(Value::Null),
        "error": error,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostClientInfo {
    pub name: String,
    pub version: String,
}

/// 初始化握手参数。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InitializeParams {
    pub api_version: u32,
    pub client: HostClientInfo,
    pub plugin_id: String,
    #[serde(default)]
    pub permissions: Vec<RuntimePermissionGrant>,
    #[serde(default)]
    pub settings: BTreeMap<String, Value>,
}

impl InitializeParams {
    pub fn for_plugin(
        plugin_id: impl Into<String>,
        permissions: impl IntoIterator<Item = impl Into<RuntimePermissionGrant>>,
        settings: BTreeMap<String, Value>,
    ) -> Self {
        Self {
            api_version: EXTENSION_HOST_API_VERSION,
            client: HostClientInfo {
                name: "keyide".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            plugin_id: plugin_id.into(),
            permissions: permissions.into_iter().map(Into::into).collect(),
            settings,
        }
    }

    pub fn with_api_version(mut self, api_version: u32) -> Self {
        self.api_version = api_version;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InitializeResult {
    pub host_name: String,
    pub host_version: String,
    pub api_version: u32,
    #[serde(default)]
    pub contributions: HostContributions,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HostContributions {
    #[serde(default)]
    pub commands: Vec<HostCommandContribution>,
    #[serde(default)]
    pub settings: Vec<HostSettingContribution>,
    #[serde(default)]
    pub languages: Vec<HostLanguageContribution>,
    #[serde(default, alias = "fileTypes")]
    pub file_types: Vec<HostFileTypeContribution>,
    #[serde(default, alias = "debugAdapters")]
    pub debug_adapters: Vec<HostDebugAdapterContribution>,
}

/// 运行时插件声明的文件类型（清单静态贡献与握手动态贡献共用）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostFileTypeContribution {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default, alias = "fileNames", alias = "fileName", alias = "filenames")]
    pub file_names: Vec<String>,
    #[serde(default, alias = "globPatterns")]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostCommandPlace {
    MainMenu,
    MainToolbar,
    ActionSearch,
    EditorPopup,
    ToolwindowPopup,
}

impl HostCommandPlace {
    pub fn to_platform(self) -> CommandPlace {
        match self {
            Self::MainMenu => CommandPlace::MainMenu,
            Self::MainToolbar => CommandPlace::MainToolbar,
            Self::ActionSearch => CommandPlace::ActionSearch,
            Self::EditorPopup => CommandPlace::EditorPopup,
            Self::ToolwindowPopup => CommandPlace::ToolwindowPopup,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostCommandToggle {
    #[default]
    None,
    Checkbox,
    Radio,
}

impl HostCommandToggle {
    pub fn to_platform(self) -> CommandToggle {
        match self {
            Self::None => CommandToggle::None,
            Self::Checkbox => CommandToggle::Checkbox,
            Self::Radio => CommandToggle::Radio,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostCommandContribution {
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub places: Vec<HostCommandPlace>,
    #[serde(default)]
    pub toggle: HostCommandToggle,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HostSettingKind {
    String,
    Boolean,
    Integer,
    Choice { values: Vec<String> },
}

impl HostSettingKind {
    pub fn validate(&self, value: &Value) -> Result<(), String> {
        match self {
            Self::String => value
                .is_string()
                .then_some(())
                .ok_or_else(|| "需要字符串".to_string()),
            Self::Boolean => value
                .is_boolean()
                .then_some(())
                .ok_or_else(|| "需要布尔值".to_string()),
            Self::Integer => value
                .as_i64()
                .map(|_| ())
                .ok_or_else(|| "需要整数".to_string()),
            Self::Choice { values } => {
                let Some(text) = value.as_str() else {
                    return Err("需要字符串选项".to_string());
                };
                if values.iter().any(|choice| choice == text) {
                    Ok(())
                } else {
                    Err(format!("选项 `{text}` 不在允许值 {values:?} 中"))
                }
            }
        }
    }

    pub fn default_value(&self) -> Value {
        match self {
            Self::String => Value::String(String::new()),
            Self::Boolean => Value::Bool(false),
            Self::Integer => Value::from(0i64),
            Self::Choice { values } => values
                .first()
                .map(|value| Value::String(value.clone()))
                .unwrap_or(Value::Null),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostSettingScope {
    #[default]
    Application,
    Project,
}

impl HostSettingScope {
    pub fn to_platform(self) -> SettingScope {
        match self {
            Self::Application => SettingScope::Application,
            Self::Project => SettingScope::Project,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostSettingContribution {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub kind: HostSettingKind,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub scope: HostSettingScope,
}

impl HostSettingContribution {
    pub fn effective_default(&self) -> Value {
        self.default
            .clone()
            .unwrap_or_else(|| self.kind.default_value())
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostLanguageServer {
    #[serde(default)]
    pub id: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostLanguageContribution {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub file_types: Vec<String>,
    #[serde(default)]
    pub file_type_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syntax_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<HostLanguageServer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostDebugAdapterContribution {
    pub id: String,
    pub display_name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostLogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
    #[serde(other)]
    Unknown,
}

impl HostLogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostLogParams {
    #[serde(default)]
    pub level: HostLogLevel,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandExecuteParams {
    pub command: String,
    pub plugin: String,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub place: Option<String>,
    #[serde(default)]
    pub data: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DidChangeConfigurationParams {
    pub settings: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelRequestParams {
    pub id: RpcId,
}
