//! 规范插件清单（v1）的数据结构。所有字段使用 camelCase JSON。

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::permission::PluginPermission;
use crate::version::PluginVersion;

/// 插件清单：第三方插件唯一公开的静态入口描述。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginManifest {
    /// 清单格式版本，必须等于宿主支持的 [`crate::PLUGIN_MANIFEST_VERSION`]。
    pub manifest_version: u32,
    /// 全局唯一反向域名 id，例如 `com.example.todo`。
    pub id: String,
    pub name: String,
    pub version: PluginVersion,
    #[serde(default)]
    pub description: String,
    pub publisher: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// 插件 API 主版本。
    pub api_version: u32,
    pub runtime: PluginRuntime,
    #[serde(default)]
    pub permissions: Vec<PluginPermission>,
    #[serde(default)]
    pub dependencies: Vec<PluginDependency>,
    #[serde(default)]
    pub contributes: PluginContributions,
    #[serde(default)]
    pub activation: Vec<PluginActivation>,
}

/// 运行模型：声明式、Wasm 沙箱组件或显式信任的原生进程。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PluginRuntime {
    /// 无代码插件，仅通过 `contributes` 提供静态贡献。
    Declarative,
    /// WebAssembly component；路径相对插件包根目录。
    Wasm { component: String },
    /// 受信任原生进程；不受沙箱保护，安装时必须显式告知用户。
    TrustedProcess {
        program: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
        #[serde(
            default,
            rename = "workingDirectory",
            skip_serializing_if = "Option::is_none"
        )]
        working_directory: Option<String>,
    },
    /// 沙箱原生进程（Phase 5–6）：Windows AppContainer 零能力启动；直接文件/网络/子进程被拒绝，
    /// 已授权的只读工作区文件、HTTPS GET 与 secrets 经宿主 native broker 代理。
    SandboxedProcess {
        program: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
        #[serde(
            default,
            rename = "workingDirectory",
            skip_serializing_if = "Option::is_none"
        )]
        working_directory: Option<String>,
    },
}

/// 插件之间的依赖。版本范围为闭区间；空区间端表示不限。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginDependency {
    pub id: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<PluginVersion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_version: Option<PluginVersion>,
}

/// 延迟激活规则，字符串形式与宿主运行期一致，便于 Phase 1 适配。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PluginActivation {
    Startup,
    Command(String),
    Language(String),
    WorkspaceContains(String),
}

impl PluginActivation {
    pub fn spec(&self) -> String {
        match self {
            Self::Startup => "onStartup".to_string(),
            Self::Command(id) => format!("onCommand:{id}"),
            Self::Language(id) => format!("onLanguage:{id}"),
            Self::WorkspaceContains(glob) => format!("onWorkspaceContains:{glob}"),
        }
    }
}

impl fmt::Display for PluginActivation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.spec())
    }
}

impl FromStr for PluginActivation {
    type Err = String;

    fn from_str(spec: &str) -> Result<Self, Self::Err> {
        let text = spec.trim();
        if text == "onStartup" || text == "startup" {
            return Ok(Self::Startup);
        }
        if let Some(id) = text.strip_prefix("onCommand:") {
            if id.trim().is_empty() {
                return Err("onCommand 缺少命令 id".to_string());
            }
            return Ok(Self::Command(id.to_string()));
        }
        if let Some(id) = text.strip_prefix("onLanguage:") {
            if id.trim().is_empty() {
                return Err("onLanguage 缺少语言 id".to_string());
            }
            return Ok(Self::Language(id.to_string()));
        }
        if let Some(glob) = text.strip_prefix("onWorkspaceContains:") {
            if glob.trim().is_empty() {
                return Err("onWorkspaceContains 缺少 glob".to_string());
            }
            return Ok(Self::WorkspaceContains(glob.to_string()));
        }
        Err(format!(
            "未知激活规则 `{spec}`（支持 onStartup/onCommand:<id>/onLanguage:<id>/onWorkspaceContains:<glob>）"
        ))
    }
}

impl Serialize for PluginActivation {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.spec())
    }
}

impl<'de> Deserialize<'de> for PluginActivation {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let spec = String::deserialize(deserializer)?;
        spec.parse::<Self>().map_err(serde::de::Error::custom)
    }
}

/// 声明式或代码插件可提供的静态贡献；Phase 1 会把这些贡献投影到现有扩展点。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginContributions {
    #[serde(default)]
    pub commands: Vec<PluginCommandContribution>,
    #[serde(default)]
    pub settings: Vec<PluginSettingContribution>,
    #[serde(default)]
    pub languages: Vec<PluginLanguageContribution>,
    #[serde(default)]
    pub file_types: Vec<PluginFileTypeContribution>,
    #[serde(default)]
    pub debug_adapters: Vec<PluginDebugAdapterContribution>,
}

impl PluginContributions {
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
            && self.settings.is_empty()
            && self.languages.is_empty()
            && self.file_types.is_empty()
            && self.debug_adapters.is_empty()
    }
}

/// 命令出现的位置，与现有动作系统保持语义一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandPlace {
    MainMenu,
    MainToolbar,
    ActionSearch,
    EditorPopup,
    ToolwindowPopup,
}

/// 命令切换控件类型。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandToggle {
    #[default]
    None,
    Checkbox,
    Radio,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginCommandContribution {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub places: Vec<CommandPlace>,
    #[serde(default)]
    pub toggle: CommandToggle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingScope {
    #[default]
    Application,
    Project,
}

/// 声明式设置类型。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum SettingKind {
    String,
    Boolean,
    Integer,
    Choice { values: Vec<String> },
}

impl SettingKind {
    pub fn validates(&self, value: &Value) -> Result<(), String> {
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginSettingContribution {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub kind: SettingKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default)]
    pub scope: SettingScope,
}

impl PluginSettingContribution {
    pub fn effective_default(&self) -> Value {
        self.default
            .clone()
            .unwrap_or_else(|| self.kind.default_value())
    }
}

/// 声明式语言服务器：由宿主运行器启动，仍会在安装授权页明确列出。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginLanguageServer {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginLanguageContribution {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub file_type_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syntax_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<PluginLanguageServer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginFileTypeContribution {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub file_names: Vec<String>,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginDebugAdapterContribution {
    pub id: String,
    pub display_name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}
