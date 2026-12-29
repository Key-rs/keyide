//! 运行时插件描述符/清单与依赖版本解析（INF-P2.2a / PLG-2）。
//!
//! 进程外插件以 `config/extensions/*.json` 清单描述：稳定 id、显示名、语义版本、schema/API 版本、
//! 启动命令/环境/工作目录、权限（可带结构化约束）、依赖区间，以及 v2 的静态贡献 `contributes`
//! 与延迟激活规则 `activation`。解析只产出纯数据，不启动进程；统一 `PluginCatalog` 负责重复 id、
//! 启用/禁用、API 版本、版本区间、依赖拓扑与循环诊断。v1 清单保持旧行为（兼容默认 `api_version=1`）。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::ser::SerializeStruct as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::extension_host::protocol::{HostContributions, HostSettingKind};
use crate::plugin::{CatalogDependency, CatalogDescriptor, PluginCatalog, PluginId, PluginOrigin};

/// 当前旧版扩展宿主协议版本；v1 清单与既有插件继续按它握手/启动。
pub const EXTENSION_HOST_API_VERSION: u32 = 1;
/// 协议 v2：清单静态贡献 + 延迟激活 + 结构化权限约束。
pub const EXTENSION_HOST_API_VERSION_V2: u32 = 2;
/// 宿主当前支持的最新 API 版本。
pub const LATEST_EXTENSION_HOST_API_VERSION: u32 = EXTENSION_HOST_API_VERSION_V2;
/// 宿主支持的运行时 API 版本集合（v1 兼容、v2 增强）。
pub const SUPPORTED_EXTENSION_HOST_API_VERSIONS: &[u32] =
    &[EXTENSION_HOST_API_VERSION, EXTENSION_HOST_API_VERSION_V2];
pub const EXTENSION_HOST_SCHEMA_VERSION: u32 = 1;
pub const EXTENSION_HOST_SCHEMA_VERSION_V2: u32 = 2;
pub const SUPPORTED_EXTENSION_HOST_SCHEMA_VERSIONS: &[u32] = &[
    EXTENSION_HOST_SCHEMA_VERSION,
    EXTENSION_HOST_SCHEMA_VERSION_V2,
];
/// 配置目录下存放运行时插件清单的子目录。
pub const EXTENSIONS_DIR: &str = "plugins";
const MAX_ID_LEN: usize = 128;
const V2_MANIFEST_FIELDS: &[&str] = &[
    "id",
    "name",
    "version",
    "schema_version",
    "api_version",
    "description",
    "enabled",
    "entry",
    "permissions",
    "dependencies",
    "contributes",
    "activation",
];

pub use crate::version::{Version, VersionRange};

pub fn is_supported_host_api_version(version: u32) -> bool {
    SUPPORTED_EXTENSION_HOST_API_VERSIONS.contains(&version)
}

pub fn is_supported_schema_version(version: u32) -> bool {
    SUPPORTED_EXTENSION_HOST_SCHEMA_VERSIONS.contains(&version)
}

/// 宿主进程启动描述。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHostEntry {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_directory: Option<PathBuf>,
}

impl RuntimeHostEntry {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: BTreeMap::new(),
            working_directory: None,
        }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    pub fn with_working_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(directory.into());
        self
    }
}

/// 外部插件在清单里声明的权限种类。向后兼容的字符串写法（`"command"` 等）与
/// 带 `constraints` 的对象写法（`{"permission": "process.exec", "constraints": {...}}`）都解析到
/// [`RuntimePermissionGrant`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimePermission {
    Command,
    Settings,
    Language,
    DebugAdapter,
    ProcessSpawn,
    Network,
    FileSystem,
}

impl RuntimePermission {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Settings => "settings",
            Self::Language => "language",
            Self::DebugAdapter => "debugAdapter",
            Self::ProcessSpawn => "processSpawn",
            Self::Network => "network",
            Self::FileSystem => "fileSystem",
        }
    }

    /// 解析清单权限字符串（兼容旧名称与 v2 能力别名）。
    pub fn parse_capability(text: &str) -> Result<Self, String> {
        let normalized = text.trim().to_ascii_lowercase().replace(['_', '-'], "");
        match normalized.as_str() {
            "command" | "commands" => Ok(Self::Command),
            "settings" | "setting" => Ok(Self::Settings),
            "language" | "languages" => Ok(Self::Language),
            "debugadapter" | "debugadapters" => Ok(Self::DebugAdapter),
            "processspawn" | "process" | "process.exec" | "processexecute" => {
                Ok(Self::ProcessSpawn)
            }
            "network" | "network.http" | "http" => Ok(Self::Network),
            "filesystem" | "fs" => Ok(Self::FileSystem),
            _ => Err(format!("未知权限 `{text}`")),
        }
    }
}

impl fmt::Display for RuntimePermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 结构化权限约束（缺省 `None` 表示该权限种类不受约束；对象权限可收窄范围）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PermissionConstraints {
    /// 允许执行的程序（`processSpawn`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// 允许的参数序列（`processSpawn`，可选；缺省表示任意参数）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// 允许访问的根目录（`fileSystem`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roots: Option<Vec<String>>,
    /// 是否允许读取（`fileSystem`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<bool>,
    /// 是否允许写入（`fileSystem`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<bool>,
    /// 允许访问的主机名（`network`，支持 `*.example.com` 通配子域）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    /// 允许的命令/语言 id 列表（`command` / `language`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
}

impl PermissionConstraints {
    pub fn allows_id(&self, id: &str) -> bool {
        self.ids
            .as_ref()
            .is_none_or(|ids| ids.iter().any(|allowed| allowed == id))
    }

    pub fn validate_for(&self, permission: RuntimePermission) -> Result<(), String> {
        let empty_or = |values: &Option<Vec<String>>| {
            values.as_ref().is_some_and(|items| {
                items.iter().all(|item| item.trim().is_empty()) || items.is_empty()
            })
        };
        let has_process = self.program.is_some() || self.args.is_some();
        let has_fs = self.roots.is_some() || self.read.is_some() || self.write.is_some();
        let has_network = self.hosts.is_some();
        let has_ids = self.ids.is_some();
        let only = |process: bool, fs: bool, network: bool, ids: bool| {
            has_process == process && has_fs == fs && has_network == network && has_ids == ids
        };
        match permission {
            RuntimePermission::ProcessSpawn => {
                if !only(true, false, false, false) {
                    return Err("process.exec/processSpawn 约束只能包含 program/args".to_string());
                }
                if self
                    .program
                    .as_deref()
                    .is_none_or(|program| program.trim().is_empty())
                {
                    return Err("processSpawn 约束需要非空 program".to_string());
                }
                if let Some(args) = &self.args
                    && args.iter().any(|arg| arg.trim().is_empty())
                {
                    return Err("processSpawn 约束的 args 不能含空参数".to_string());
                }
                Ok(())
            }
            RuntimePermission::FileSystem => {
                if !only(false, true, false, false) {
                    return Err("fs/fileSystem 约束只能包含 roots/read/write".to_string());
                }
                if empty_or(&self.roots) || self.roots.is_none() {
                    return Err("fileSystem 约束需要非空 roots".to_string());
                }
                if self.read != Some(true) && self.write != Some(true) {
                    return Err("fileSystem 约束至少允许 read 或 write 之一".to_string());
                }
                Ok(())
            }
            RuntimePermission::Network => {
                if !only(false, false, true, false) {
                    return Err("network.http/network 约束只能包含 hosts".to_string());
                }
                if empty_or(&self.hosts) || self.hosts.is_none() {
                    return Err("network 约束需要非空 hosts".to_string());
                }
                if self
                    .hosts
                    .as_ref()
                    .is_some_and(|hosts| hosts.iter().any(|host| host.trim().is_empty()))
                {
                    return Err("network 约束的 hosts 不能含空主机".to_string());
                }
                Ok(())
            }
            RuntimePermission::Command | RuntimePermission::Language => {
                if !only(false, false, false, true) {
                    return Err(format!("{permission} 约束只能包含 ids"));
                }
                if empty_or(&self.ids) || self.ids.is_none() {
                    return Err(format!("{permission} 约束需要非空 ids"));
                }
                Ok(())
            }
            RuntimePermission::Settings | RuntimePermission::DebugAdapter => {
                if has_process || has_fs || has_network || has_ids {
                    return Err(format!("{permission} 暂不支持结构化约束"));
                }
                Ok(())
            }
        }
    }
}

/// 运行时权限授予：种类 + 可选结构化约束。无约束时向后兼容序列化为字符串
/// （`"command"`/`"fileSystem"` 等），带约束时序列化为对象。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimePermissionGrant {
    pub permission: RuntimePermission,
    pub constraints: Option<PermissionConstraints>,
}

impl RuntimePermissionGrant {
    pub fn simple(permission: RuntimePermission) -> Self {
        Self {
            permission,
            constraints: None,
        }
    }

    pub fn constrained(permission: RuntimePermission, constraints: PermissionConstraints) -> Self {
        Self {
            permission,
            constraints: Some(constraints),
        }
    }

    pub fn permission(&self) -> RuntimePermission {
        self.permission
    }

    pub fn unconstrained(&self) -> bool {
        self.constraints.is_none()
    }

    pub fn capability_name(&self) -> &'static str {
        match (self.permission, &self.constraints) {
            (RuntimePermission::ProcessSpawn, Some(_)) => "process.exec",
            (RuntimePermission::FileSystem, Some(_)) => "fs",
            (RuntimePermission::Network, Some(_)) => "network.http",
            (permission, _) => permission.as_str(),
        }
    }

    pub fn allows_id(&self, id: &str) -> bool {
        self.constraints
            .as_ref()
            .is_none_or(|constraints| constraints.allows_id(id))
    }

    pub fn validate(&self, plugin_id: &str) -> Result<(), String> {
        if let Some(constraints) = &self.constraints {
            constraints
                .validate_for(self.permission)
                .map_err(|message| {
                    format!(
                        "插件 {plugin_id} 的权限 {} 无效: {message}",
                        self.capability_name()
                    )
                })?;
        }
        Ok(())
    }
}

impl From<RuntimePermission> for RuntimePermissionGrant {
    fn from(permission: RuntimePermission) -> Self {
        Self::simple(permission)
    }
}

impl fmt::Display for RuntimePermissionGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.constraints {
            None => write!(f, "{}", self.permission),
            Some(constraints) => write!(
                f,
                "{} {}",
                self.capability_name(),
                serde_json::to_string(constraints).unwrap_or_else(|_| "{}".to_string())
            ),
        }
    }
}

impl Serialize for RuntimePermissionGrant {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match &self.constraints {
            None => serializer.serialize_str(self.permission.as_str()),
            Some(constraints) => {
                let mut state = serializer.serialize_struct("RuntimePermissionGrant", 2)?;
                state.serialize_field("permission", self.capability_name())?;
                state.serialize_field("constraints", constraints)?;
                state.end()
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PermissionGrantRepr {
    Simple(String),
    Detailed {
        #[serde(alias = "name", alias = "kind")]
        permission: String,
        #[serde(default)]
        constraints: Option<PermissionConstraints>,
    },
}

impl<'de> Deserialize<'de> for RuntimePermissionGrant {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let repr = PermissionGrantRepr::deserialize(deserializer)?;
        let (permission_name, constraints) = match repr {
            PermissionGrantRepr::Simple(name) => (name, None),
            PermissionGrantRepr::Detailed {
                permission,
                constraints,
            } => (permission, constraints),
        };
        let permission = RuntimePermission::parse_capability(&permission_name)
            .map_err(serde::de::Error::custom)?;
        Ok(Self {
            permission,
            constraints,
        })
    }
}

/// 运行时插件延迟激活规则（v2）；v1 清单缺省等价于 `onStartup`。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ActivationRule {
    Startup,
    Command(String),
    Language(String),
    WorkspaceContains(String),
}

impl ActivationRule {
    pub fn spec(&self) -> String {
        match self {
            Self::Startup => "onStartup".to_string(),
            Self::Command(id) => format!("onCommand:{id}"),
            Self::Language(id) => format!("onLanguage:{id}"),
            Self::WorkspaceContains(glob) => format!("onWorkspaceContains:{glob}"),
        }
    }

    pub fn display_label(&self) -> String {
        match self {
            Self::Startup => "启动时".to_string(),
            Self::Command(id) => format!("命令 {id}"),
            Self::Language(id) => format!("打开语言 {id}"),
            Self::WorkspaceContains(glob) => format!("工作区匹配 {glob}"),
        }
    }

    fn validate(&self) -> Result<(), String> {
        match self {
            Self::Startup => Ok(()),
            Self::Command(id) | Self::Language(id) => {
                if id.trim().is_empty() {
                    Err("激活规则缺少 id".to_string())
                } else {
                    Ok(())
                }
            }
            Self::WorkspaceContains(glob) => {
                if glob.trim().is_empty() {
                    Err("onWorkspaceContains 规则缺少 glob".to_string())
                } else {
                    Ok(())
                }
            }
        }
    }
}

impl fmt::Display for ActivationRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.spec())
    }
}

impl FromStr for ActivationRule {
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

impl Serialize for ActivationRule {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.spec())
    }
}

impl<'de> Deserialize<'de> for ActivationRule {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let spec = String::deserialize(deserializer)?;
        spec.parse::<Self>().map_err(serde::de::Error::custom)
    }
}

/// 激活触发器（生命周期运行时/Tests 与诊断共用）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ActivationTrigger {
    Startup,
    Command(String),
    Language(String),
    WorkspaceContains(String),
    Manual,
}

impl ActivationTrigger {
    pub fn label(&self) -> String {
        match self {
            Self::Startup => "startup".to_string(),
            Self::Command(id) => format!("command:{id}"),
            Self::Language(id) => format!("language:{id}"),
            Self::WorkspaceContains(glob) => format!("workspaceContains:{glob}"),
            Self::Manual => "manual".to_string(),
        }
    }

    pub fn matches_rule(&self, rule: &ActivationRule) -> bool {
        match (self, rule) {
            (Self::Startup, ActivationRule::Startup) => true,
            (Self::Command(command), ActivationRule::Command(expected)) => command == expected,
            (Self::Language(language), ActivationRule::Language(expected)) => language == expected,
            (Self::WorkspaceContains(path), ActivationRule::WorkspaceContains(glob)) => {
                workspace_glob_matches(glob, path)
            }
            _ => false,
        }
    }

    /// 对 `onCommand:id` 规则，也允许仅凭命令 id 触发（用于响应已派发命令，没有完整触发器时）。
    pub fn matches_command_id(&self, command_id: &str) -> bool {
        matches!(self, Self::Command(id) if id == command_id)
    }
}

/// 文件类型/工作区 glob 匹配的简单通配实现（`*` 任意字符、`?` 单字符，支持 `**/` 前缀）。
pub fn workspace_glob_matches(glob: &str, path: &str) -> bool {
    let path = path.replace('\\', "/");
    let glob = glob.trim().replace('\\', "/");
    let normalized_path = path.trim_start_matches("./");
    wildcard_match(&glob, normalized_path)
        || glob
            .strip_prefix("**/")
            .is_some_and(|suffix| wildcard_match(suffix, normalized_path))
        || normalized_path
            .rsplit('/')
            .any(|segment| wildcard_match(&glob, segment))
        || normalized_path
            .split('/')
            .any(|segment| wildcard_match(&glob, segment))
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_t = 0usize;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            star_t = t;
        } else if let Some(star_index) = star {
            p = star_index + 1;
            star_t += 1;
            t = star_t;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// 运行时插件依赖（可带闭区间版本要求；可选依赖缺失/禁用/失败时跳过）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeDependency {
    pub id: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_version: Option<String>,
}

impl RuntimeDependency {
    pub fn required(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            optional: false,
            min_version: None,
            max_version: None,
        }
    }

    pub fn optional(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            optional: true,
            min_version: None,
            max_version: None,
        }
    }

    pub fn with_min_version(mut self, minimum: impl Into<String>) -> Self {
        self.min_version = Some(minimum.into());
        self
    }

    pub fn with_max_version(mut self, maximum: impl Into<String>) -> Self {
        self.max_version = Some(maximum.into());
        self
    }

    pub fn version_range(&self) -> Result<VersionRange, String> {
        let min = self
            .min_version
            .as_deref()
            .map(Version::parse)
            .transpose()
            .map_err(|error| format!("依赖 {} 的 min_version 无效: {error}", self.id))?;
        let max = self
            .max_version
            .as_deref()
            .map(Version::parse)
            .transpose()
            .map_err(|error| format!("依赖 {} 的 max_version 无效: {error}", self.id))?;
        Ok(VersionRange::new(min, max))
    }
}

fn default_api_version() -> u32 {
    EXTENSION_HOST_API_VERSION
}

fn default_schema_version() -> u32 {
    EXTENSION_HOST_SCHEMA_VERSION
}

fn default_enabled() -> bool {
    true
}

fn is_default_schema_version(version: &u32) -> bool {
    *version == EXTENSION_HOST_SCHEMA_VERSION
}

fn host_contributions_is_empty(contributions: &HostContributions) -> bool {
    contributions.commands.is_empty()
        && contributions.settings.is_empty()
        && contributions.languages.is_empty()
        && contributions.file_types.is_empty()
        && contributions.debug_adapters.is_empty()
}

/// 运行时插件清单（对应 `config/extensions/<name>.json`）。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RuntimePluginDescriptor {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(
        default = "default_schema_version",
        skip_serializing_if = "is_default_schema_version"
    )]
    pub schema_version: u32,
    #[serde(default = "default_api_version")]
    pub api_version: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    pub entry: RuntimeHostEntry,
    #[serde(default)]
    pub permissions: Vec<RuntimePermissionGrant>,
    #[serde(default)]
    pub dependencies: Vec<RuntimeDependency>,
    #[serde(default, skip_serializing_if = "host_contributions_is_empty")]
    pub contributes: HostContributions,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activation: Vec<ActivationRule>,
}

#[derive(Deserialize)]
struct RuntimePluginDescriptorRaw {
    id: String,
    name: String,
    version: String,
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default = "default_api_version")]
    api_version: u32,
    #[serde(default)]
    description: String,
    #[serde(default = "default_enabled")]
    enabled: bool,
    entry: RuntimeHostEntry,
    #[serde(default)]
    permissions: Vec<RuntimePermissionGrant>,
    #[serde(default)]
    dependencies: Vec<RuntimeDependency>,
    #[serde(default)]
    contributes: HostContributions,
    #[serde(default)]
    activation: Vec<ActivationRule>,
}

impl<'de> Deserialize<'de> for RuntimePluginDescriptor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        let mut has_schema = true;
        let mut has_api = true;
        if let Some(object) = value.as_object() {
            has_schema = object.contains_key("schema_version");
            has_api = object.contains_key("api_version");
            let schema = object
                .get("schema_version")
                .and_then(Value::as_u64)
                .unwrap_or(u64::from(EXTENSION_HOST_SCHEMA_VERSION));
            let api = object
                .get("api_version")
                .and_then(Value::as_u64)
                .unwrap_or(u64::from(EXTENSION_HOST_API_VERSION));
            if schema >= u64::from(EXTENSION_HOST_SCHEMA_VERSION_V2)
                || api >= u64::from(EXTENSION_HOST_API_VERSION_V2)
            {
                for key in object.keys() {
                    if !V2_MANIFEST_FIELDS.contains(&key.as_str()) {
                        return Err(serde::de::Error::custom(format!(
                            "v2 清单包含未知字段 `{key}`"
                        )));
                    }
                }
            }
        }
        let mut raw: RuntimePluginDescriptorRaw =
            serde_json::from_value(value).map_err(serde::de::Error::custom)?;
        // v2 清单允许只显式写其中一个版本字段：缺省的一侧跟随 v2，保证握手 API 版本一致。
        if !has_api && raw.schema_version >= EXTENSION_HOST_SCHEMA_VERSION_V2 {
            raw.api_version = raw.schema_version;
        }
        if !has_schema && raw.api_version >= EXTENSION_HOST_API_VERSION_V2 {
            raw.schema_version = raw.api_version;
        }
        Ok(Self {
            id: raw.id,
            name: raw.name,
            version: raw.version,
            schema_version: raw.schema_version,
            api_version: raw.api_version,
            description: raw.description,
            enabled: raw.enabled,
            entry: raw.entry,
            permissions: raw.permissions,
            dependencies: raw.dependencies,
            contributes: raw.contributes,
            activation: raw.activation,
        })
    }
}

impl RuntimePluginDescriptor {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        version: impl Into<String>,
        program: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            schema_version: EXTENSION_HOST_SCHEMA_VERSION,
            api_version: EXTENSION_HOST_API_VERSION,
            description: String::new(),
            enabled: true,
            entry: RuntimeHostEntry::new(program),
            permissions: Vec::new(),
            dependencies: Vec::new(),
            contributes: HostContributions::default(),
            activation: Vec::new(),
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_entry(mut self, entry: RuntimeHostEntry) -> Self {
        self.entry = entry;
        self
    }

    pub fn with_permission(mut self, permission: RuntimePermission) -> Self {
        if !self
            .permissions
            .iter()
            .any(|grant| grant.permission == permission && grant.constraints.is_none())
        {
            self.permissions
                .push(RuntimePermissionGrant::simple(permission));
        }
        self
    }

    pub fn with_permission_grant(mut self, grant: RuntimePermissionGrant) -> Self {
        self.permissions.push(grant);
        self
    }

    pub fn with_dependency(mut self, dependency: RuntimeDependency) -> Self {
        self.dependencies.push(dependency);
        self
    }

    pub fn with_schema_version(mut self, schema_version: u32) -> Self {
        self.schema_version = schema_version;
        self
    }

    pub fn with_api_version(mut self, api_version: u32) -> Self {
        self.api_version = api_version;
        self
    }

    /// 标记为协议 v2（schema/api 版本均为 2），启用静态贡献与延迟激活语义。
    pub fn with_v2(mut self) -> Self {
        self.schema_version = EXTENSION_HOST_SCHEMA_VERSION_V2;
        self.api_version = EXTENSION_HOST_API_VERSION_V2;
        self
    }

    pub fn with_contributes(mut self, contributes: HostContributions) -> Self {
        self.contributes = contributes;
        self
    }

    pub fn with_activation(mut self, rule: ActivationRule) -> Self {
        if !self.activation.contains(&rule) {
            self.activation.push(rule);
        }
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn is_v2(&self) -> bool {
        self.schema_version >= EXTENSION_HOST_SCHEMA_VERSION_V2
            || self.api_version >= EXTENSION_HOST_API_VERSION_V2
    }

    pub fn has_permission(&self, permission: RuntimePermission) -> bool {
        self.permissions
            .iter()
            .any(|grant| grant.permission == permission)
    }

    pub fn grants_for(&self, permission: RuntimePermission) -> Vec<&RuntimePermissionGrant> {
        self.permissions
            .iter()
            .filter(|grant| grant.permission == permission)
            .collect()
    }

    /// 命令权限约束检查：有任意允许该 id 的 `command` 授予即可。
    pub fn allows_command_id(&self, id: &str) -> bool {
        self.grants_for(RuntimePermission::Command)
            .iter()
            .any(|grant| grant.allows_id(id))
    }

    /// 语言权限约束检查：有任意允许该 id 的 `language` 授予即可。
    pub fn allows_language_id(&self, id: &str) -> bool {
        self.grants_for(RuntimePermission::Language)
            .iter()
            .any(|grant| grant.allows_id(id))
    }

    /// 有效激活规则：v1 清单恒为 `onStartup`；v2 清单按显式 `activation`（缺省不自动启动）。
    pub fn effective_activation(&self) -> Vec<ActivationRule> {
        if self.is_v2() {
            self.activation.clone()
        } else {
            vec![ActivationRule::Startup]
        }
    }

    pub fn activates_on_startup(&self) -> bool {
        self.effective_activation()
            .contains(&ActivationRule::Startup)
    }

    pub fn matches_activation(&self, trigger: &ActivationTrigger) -> bool {
        self.effective_activation()
            .iter()
            .any(|rule| trigger.matches_rule(rule))
    }

    pub fn static_contribution_counts(&self) -> RuntimeContributionCounts {
        RuntimeContributionCounts {
            commands: self.contributes.commands.len(),
            settings: self.contributes.settings.len(),
            languages: self.contributes.languages.len(),
            file_types: self.contributes.file_types.len(),
            debug_adapters: self.contributes.debug_adapters.len(),
        }
    }

    pub fn parsed_version(&self) -> Result<Version, String> {
        Version::parse(&self.version)
            .map_err(|error| format!("插件 {} 的 version 无效: {error}", self.id))
    }
}

/// 静态贡献计数摘要（清单/快照/设置页共用）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeContributionCounts {
    pub commands: usize,
    pub settings: usize,
    pub languages: usize,
    pub file_types: usize,
    pub debug_adapters: usize,
}

impl RuntimeContributionCounts {
    pub fn total(&self) -> usize {
        self.commands + self.settings + self.languages + self.file_types + self.debug_adapters
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    Io {
        path: PathBuf,
        message: String,
    },
    Json {
        path: Option<PathBuf>,
        message: String,
    },
    Invalid {
        plugin: String,
        message: String,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "读取运行时插件清单失败 {}: {message}", path.display())
            }
            Self::Json {
                path: Some(path),
                message,
            } => write!(f, "解析运行时插件清单失败 {}: {message}", path.display()),
            Self::Json {
                path: None,
                message,
            } => {
                write!(f, "解析运行时插件清单失败: {message}")
            }
            Self::Invalid { plugin, message } => {
                write!(f, "运行时插件清单 {plugin} 无效: {message}")
            }
        }
    }
}

impl std::error::Error for ManifestError {}

fn validate_contribution_id(
    kind: &str,
    id: &str,
    ids: &mut BTreeSet<String>,
) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err(format!("{kind} id 不能为空"));
    }
    if !ids.insert(id.to_string()) {
        return Err(format!("{kind} id 重复: {id}"));
    }
    Ok(())
}

fn validate_static_contributions(descriptor: &RuntimePluginDescriptor) -> Result<(), String> {
    let contributes = &descriptor.contributes;
    let mut command_ids = BTreeSet::new();
    for command in &contributes.commands {
        validate_contribution_id("贡献命令", &command.id, &mut command_ids)?;
        if command.text.trim().is_empty() {
            return Err(format!("贡献命令 {} 的文本不能为空", command.id));
        }
    }
    let mut setting_keys = BTreeSet::new();
    for setting in &contributes.settings {
        if setting.key.trim().is_empty() {
            return Err("贡献设置 key 不能为空".to_string());
        }
        if setting.title.trim().is_empty() {
            return Err(format!("贡献设置 {} 的标题不能为空", setting.key));
        }
        if let HostSettingKind::Choice { values } = &setting.kind
            && values.is_empty()
        {
            return Err(format!("贡献设置 {} 的选项列表不能为空", setting.key));
        }
        let default = setting.effective_default();
        setting
            .kind
            .validate(&default)
            .map_err(|message| format!("贡献设置 {} 的默认值无效: {message}", setting.key))?;
        if !setting_keys.insert(setting.key.clone()) {
            return Err(format!("贡献设置 key 重复: {}", setting.key));
        }
    }
    let mut language_ids = BTreeSet::new();
    for language in &contributes.languages {
        validate_contribution_id("贡献语言", &language.id, &mut language_ids)?;
        if language.name.trim().is_empty() {
            return Err(format!("贡献语言 {} 的名称不能为空", language.id));
        }
        if let Some(server) = &language.server
            && server.command.trim().is_empty()
        {
            return Err(format!(
                "贡献语言 {} 的 server.command 不能为空",
                language.id
            ));
        }
    }
    let mut file_type_ids = BTreeSet::new();
    for file_type in &contributes.file_types {
        validate_contribution_id("贡献文件类型", &file_type.id, &mut file_type_ids)?;
        if file_type.name.trim().is_empty() {
            return Err(format!("贡献文件类型 {} 的名称不能为空", file_type.id));
        }
    }
    let mut adapter_ids = BTreeSet::new();
    for adapter in &contributes.debug_adapters {
        validate_contribution_id("贡献调试适配器", &adapter.id, &mut adapter_ids)?;
        if adapter.display_name.trim().is_empty() {
            return Err(format!(
                "贡献调试适配器 {} 的 display_name 不能为空",
                adapter.id
            ));
        }
        if adapter.command.trim().is_empty() {
            return Err(format!("贡献调试适配器 {} 的 command 不能为空", adapter.id));
        }
    }

    let require_permission =
        |needed: bool, permission: RuntimePermission, what: &str| -> Result<(), String> {
            if needed && !descriptor.has_permission(permission) {
                Err(format!(
                    "插件 {} 静态贡献{what}需要声明 `{permission}` 权限",
                    descriptor.id
                ))
            } else {
                Ok(())
            }
        };
    require_permission(!command_ids.is_empty(), RuntimePermission::Command, "命令")?;
    require_permission(
        !setting_keys.is_empty(),
        RuntimePermission::Settings,
        "设置",
    )?;
    require_permission(
        !language_ids.is_empty() || !file_type_ids.is_empty(),
        RuntimePermission::Language,
        "语言/文件类型",
    )?;
    require_permission(
        !adapter_ids.is_empty(),
        RuntimePermission::DebugAdapter,
        "调试适配器",
    )?;

    for id in &command_ids {
        if descriptor.has_permission(RuntimePermission::Command)
            && !descriptor.allows_command_id(id)
        {
            return Err(format!(
                "插件 {} 的静态命令 {id} 不在 command 权限 ids 约束内",
                descriptor.id
            ));
        }
    }
    for id in &language_ids {
        if descriptor.has_permission(RuntimePermission::Language)
            && !descriptor.allows_language_id(id)
        {
            return Err(format!(
                "插件 {} 的静态语言 {id} 不在 language 权限 ids 约束内",
                descriptor.id
            ));
        }
    }
    Ok(())
}

fn validate_activation_rules(descriptor: &RuntimePluginDescriptor) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for rule in &descriptor.activation {
        rule.validate()?;
        let spec = rule.spec();
        if !seen.insert(spec.clone()) {
            return Err(format!("激活规则重复: {spec}"));
        }
    }
    Ok(())
}

/// 清单校验：id 形状、版本、schema/API 版本、启动命令、权限约束、静态贡献重复/权限匹配、
/// 激活规则与依赖 id/版本区间去重。
pub fn validate_runtime_descriptor(descriptor: &RuntimePluginDescriptor) -> Result<(), String> {
    if descriptor.id.is_empty() || descriptor.id.len() > MAX_ID_LEN {
        return Err(format!("id 必须非空且长度不超过 {MAX_ID_LEN} 字符"));
    }
    if !descriptor
        .id
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        || !descriptor.id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
        })
    {
        return Err(format!(
            "id `{}` 只能由小写字母/数字/`.`/`_`/`-` 组成且以字母或数字开头",
            descriptor.id
        ));
    }
    if descriptor.name.trim().is_empty() {
        return Err("name 不能为空".to_string());
    }
    descriptor
        .parsed_version()
        .map(|_| ())
        .map_err(|error| error.to_string())?;
    if !is_supported_schema_version(descriptor.schema_version) {
        return Err(format!(
            "schema_version {} 不受支持（支持 {:?}）",
            descriptor.schema_version, SUPPORTED_EXTENSION_HOST_SCHEMA_VERSIONS
        ));
    }
    if !is_supported_host_api_version(descriptor.api_version) {
        return Err(format!(
            "API 版本 {} 不受支持（支持 {:?}）",
            descriptor.api_version, SUPPORTED_EXTENSION_HOST_API_VERSIONS
        ));
    }
    if descriptor.entry.program.trim().is_empty() {
        return Err("entry.program 不能为空".to_string());
    }
    for grant in &descriptor.permissions {
        grant.validate(&descriptor.id)?;
    }
    let mut dependency_ids = BTreeSet::new();
    for dependency in &descriptor.dependencies {
        if dependency.id.trim().is_empty() {
            return Err("依赖 id 不能为空".to_string());
        }
        if !dependency_ids.insert(dependency.id.as_str()) {
            return Err(format!("依赖 {} 重复声明", dependency.id));
        }
        let range = dependency.version_range()?;
        if let (Some(min), Some(max)) = (range.min, range.max)
            && min > max
        {
            return Err(format!(
                "依赖 {} 的版本区间下界 {min} 高于上界 {max}",
                dependency.id
            ));
        }
    }
    if descriptor.is_v2() {
        validate_static_contributions(descriptor)?;
        validate_activation_rules(descriptor)?;
    } else if !host_contributions_is_empty(&descriptor.contributes)
        || !descriptor.activation.is_empty()
    {
        return Err(
            "v1 清单不支持 contributes/activation；请显式声明 schema_version=2 且 api_version=2"
                .to_string(),
        );
    }
    Ok(())
}

/// 解析并校验一份清单 JSON 文本。
pub fn parse_runtime_manifest(
    text: &str,
    source: Option<&Path>,
) -> Result<RuntimePluginDescriptor, ManifestError> {
    let descriptor: RuntimePluginDescriptor =
        serde_json::from_str(text).map_err(|error| ManifestError::Json {
            path: source.map(Path::to_path_buf),
            message: error.to_string(),
        })?;
    validate_runtime_descriptor(&descriptor).map_err(|message| ManifestError::Invalid {
        plugin: descriptor.id.clone(),
        message,
    })?;
    Ok(descriptor)
}

/// 读取单个清单文件。
pub fn load_runtime_manifest(path: &Path) -> Result<RuntimePluginDescriptor, ManifestError> {
    let text = std::fs::read_to_string(path).map_err(|error| ManifestError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    parse_runtime_manifest(&text, Some(path))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimePluginFailure {
    pub plugin: String,
    pub message: String,
}

impl fmt::Display for RuntimePluginFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "运行时插件 {}: {}", self.plugin, self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestLoadFailure {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for ManifestLoadFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

/// 运行时插件版本变化方向（更新管理：本地清单版本升级/降级记录）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimePluginUpdateKind {
    Upgrade,
    Downgrade,
}

/// 一次已持久化记录的运行时插件版本变化。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimePluginUpdate {
    pub plugin_id: String,
    pub from_version: String,
    pub to_version: String,
    pub kind: RuntimePluginUpdateKind,
}

impl fmt::Display for RuntimePluginUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let direction = match self.kind {
            RuntimePluginUpdateKind::Upgrade => "升级",
            RuntimePluginUpdateKind::Downgrade => "降级",
        };
        write!(
            f,
            "{}: {} {} → {}",
            self.plugin_id, direction, self.from_version, self.to_version
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManifestLoadReport {
    pub descriptors: Vec<RuntimePluginDescriptor>,
    pub failures: Vec<ManifestLoadFailure>,
    pub updates: Vec<RuntimePluginUpdate>,
}

/// 扫描 `<插件 ID>/plugin.json` 或随旧版布局迁移的根目录 `*.json` 清单。
pub fn load_manifest_dir(dir: &Path) -> ManifestLoadReport {
    let mut report = ManifestLoadReport::default();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return report,
        Err(error) => {
            report.failures.push(ManifestLoadFailure {
                path: dir.to_path_buf(),
                message: format!("读取扩展目录失败: {error}"),
            });
            return report;
        }
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter_map(|path| {
            if path.is_dir() {
                let manifest = path.join("plugin.json");
                manifest.is_file().then_some(manifest)
            } else {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                    .then_some(path)
            }
        })
        .collect();
    files.sort();
    for path in files {
        match load_runtime_manifest(&path) {
            Ok(descriptor) => report.descriptors.push(descriptor),
            Err(error) => report.failures.push(ManifestLoadFailure {
                path: path.clone(),
                message: error.to_string(),
            }),
        }
    }
    report
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimeDisabledReason {
    Descriptor,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisabledRuntimePlugin {
    pub id: String,
    pub reason: RuntimeDisabledReason,
}

/// 依赖解析结果：`loaded` 按依赖优先拓扑序排列（可依次启动外部宿主）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuntimePluginResolution {
    pub loaded: Vec<RuntimePluginDescriptor>,
    pub disabled: Vec<DisabledRuntimePlugin>,
    pub failures: Vec<RuntimePluginFailure>,
}

impl RuntimePluginResolution {
    pub fn loaded_ids(&self) -> Vec<&str> {
        self.loaded
            .iter()
            .map(|descriptor| descriptor.id.as_str())
            .collect()
    }

    pub fn is_loaded(&self, id: &str) -> bool {
        self.loaded.iter().any(|descriptor| descriptor.id == id)
    }
}

impl From<&RuntimePluginDescriptor> for CatalogDescriptor {
    fn from(descriptor: &RuntimePluginDescriptor) -> Self {
        Self {
            id: PluginId::interned(&descriptor.id),
            name: descriptor.name.clone(),
            version: descriptor.version.clone(),
            origin: PluginOrigin::Runtime,
            enabled: descriptor.enabled,
            dependencies: descriptor
                .dependencies
                .iter()
                .map(|dependency| CatalogDependency {
                    id: PluginId::interned(&dependency.id),
                    optional: dependency.optional,
                    min_version: dependency.min_version.clone(),
                    max_version: dependency.max_version.clone(),
                })
                .collect(),
            api_version: Some(descriptor.api_version),
            validation_error: validate_runtime_descriptor(descriptor).err(),
        }
    }
}

fn resolution_from_catalog(
    descriptors: &[RuntimePluginDescriptor],
    resolution: crate::plugin::CatalogResolution,
    filter_runtime_only: bool,
) -> RuntimePluginResolution {
    let runtime_ids: BTreeSet<PluginId> = descriptors
        .iter()
        .map(|descriptor| PluginId::interned(&descriptor.id))
        .collect();
    let keep = |id: PluginId| !filter_runtime_only || runtime_ids.contains(&id);
    let loaded = resolution
        .loaded
        .iter()
        .filter(|catalog_descriptor| keep(catalog_descriptor.id))
        .filter_map(|catalog_descriptor| {
            descriptors
                .iter()
                .find(|descriptor| PluginId::interned(&descriptor.id) == catalog_descriptor.id)
                .cloned()
        })
        .collect();
    let disabled = resolution
        .disabled
        .into_iter()
        .filter(|disabled| keep(disabled.id))
        .map(|disabled| DisabledRuntimePlugin {
            id: disabled.id.0.to_string(),
            reason: match disabled.reason {
                crate::plugin::DisabledReason::Descriptor => RuntimeDisabledReason::Descriptor,
                crate::plugin::DisabledReason::User => RuntimeDisabledReason::User,
            },
        })
        .collect();
    let failures = resolution
        .failures
        .into_iter()
        .filter(|failure| keep(failure.plugin))
        .map(|failure| RuntimePluginFailure {
            plugin: failure.plugin.0.to_string(),
            message: failure.message,
        })
        .collect();
    RuntimePluginResolution {
        loaded,
        disabled,
        failures,
    }
}

/// 解析运行时插件清单集合：委托统一 `PluginCatalog`（只含 Runtime 条目，精确匹配一个 API 版本），
/// 保留旧返回形状与 v1 语义以兼容既有调用方。
pub fn resolve_runtime_plugins(
    descriptors: &[RuntimePluginDescriptor],
    disabled_by_user: &BTreeSet<String>,
    host_api_version: u32,
) -> RuntimePluginResolution {
    let mut catalog = PluginCatalog::new();
    catalog.add_runtime(
        descriptors
            .iter()
            .map(CatalogDescriptor::from)
            .collect::<Vec<_>>(),
    );
    let resolution = catalog.resolve(disabled_by_user, host_api_version);
    resolution_from_catalog(descriptors, resolution, true)
}

/// 支持一组 API 版本（v1 兼容 + v2）的解析；服务默认解析使用它。
pub fn resolve_runtime_plugins_supported(
    descriptors: &[RuntimePluginDescriptor],
    disabled_by_user: &BTreeSet<String>,
    supported_api_versions: &[u32],
) -> RuntimePluginResolution {
    let mut catalog = PluginCatalog::new();
    catalog.add_runtime(
        descriptors
            .iter()
            .map(CatalogDescriptor::from)
            .collect::<Vec<_>>(),
    );
    let resolution = catalog.resolve_supported(disabled_by_user, supported_api_versions);
    resolution_from_catalog(descriptors, resolution, true)
}

/// 合并内置插件目录与运行时描述符后解析（运行时插件可依赖内置插件；只返回运行时视角）。
pub fn resolve_runtime_with_catalog(
    catalog: &PluginCatalog,
    descriptors: &[RuntimePluginDescriptor],
    disabled_by_user: &BTreeSet<String>,
    supported_api_versions: &[u32],
) -> RuntimePluginResolution {
    let resolution = catalog.resolve_supported(disabled_by_user, supported_api_versions);
    resolution_from_catalog(descriptors, resolution, true)
}
