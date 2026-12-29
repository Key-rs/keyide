//! 权限契约：能力种类、结构化约束与安全的序列化形式。
//!
//! 与宿主内部旧的 `RuntimePermission` 不是同一个公开类型；旧的 JSON-RPC 清单格式由平台在
//! Phase 1 通过适配器转换，第三方插件只写本模块定义的规范清单。

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 规范权限名称。`Permissions` 的字符串形式与 JSON 中的 `name` 使用这些值。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PermissionName {
    Commands,
    Settings,
    Language,
    DebugAdapter,
    Filesystem,
    Network,
    Process,
    Secrets,
}

impl PermissionName {
    pub const ALL: &'static [PermissionName] = &[
        Self::Commands,
        Self::Settings,
        Self::Language,
        Self::DebugAdapter,
        Self::Filesystem,
        Self::Network,
        Self::Process,
        Self::Secrets,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commands => "commands",
            Self::Settings => "settings",
            Self::Language => "language",
            Self::DebugAdapter => "debug_adapter",
            Self::Filesystem => "filesystem",
            Self::Network => "network",
            Self::Process => "process",
            Self::Secrets => "secrets",
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "commands" => Ok(Self::Commands),
            "settings" => Ok(Self::Settings),
            "language" => Ok(Self::Language),
            "debug_adapter" => Ok(Self::DebugAdapter),
            "filesystem" => Ok(Self::Filesystem),
            "network" => Ok(Self::Network),
            "process" => Ok(Self::Process),
            "secrets" => Ok(Self::Secrets),
            other => Err(format!("未知权限 `{other}`")),
        }
    }

    /// 需要显式结构化约束的能力；无约束形式不安全也不可审计。
    pub const fn requires_constraints(self) -> bool {
        matches!(
            self,
            Self::Filesystem | Self::Network | Self::Process | Self::Secrets
        )
    }
}

impl fmt::Display for PermissionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 权限的可审计约束。字段按能力种类使用，其他字段必须缺省。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PermissionConstraints {
    /// `commands` / `language` 允许的 id；缺省表示该权限允许所有已声明贡献。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
    /// `filesystem`：`workspace` 或 `workspace:<相对路径>`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roots: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<bool>,
    /// `network`：精确主机或 `*.example.com` 子域通配。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    /// `secrets`：允许读写的凭据键名（精确匹配）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<String>>,
    /// `process`：程序名（PATH）或包内 `./` 相对路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
}

/// 一条权限声明。简单能力可写成字符串 `"commands"`；带约束时写成
/// `{"name":"filesystem","constraints":{...}}`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginPermission {
    pub name: PermissionName,
    pub constraints: Option<PermissionConstraints>,
}

impl PluginPermission {
    pub fn simple(name: PermissionName) -> Self {
        Self {
            name,
            constraints: None,
        }
    }

    pub fn constrained(name: PermissionName, constraints: PermissionConstraints) -> Self {
        Self {
            name,
            constraints: Some(constraints),
        }
    }

    pub fn allows_id(&self, id: &str) -> bool {
        self.constraints
            .as_ref()
            .and_then(|constraints| constraints.ids.as_ref())
            .is_none_or(|ids| ids.iter().any(|allowed| allowed == id))
    }
}

impl From<PermissionName> for PluginPermission {
    fn from(name: PermissionName) -> Self {
        Self::simple(name)
    }
}

impl fmt::Display for PluginPermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.constraints {
            None => f.write_str(self.name.as_str()),
            Some(constraints) => write!(
                f,
                "{} {}",
                self.name,
                serde_json::to_string(constraints).unwrap_or_else(|_| "{}".to_string())
            ),
        }
    }
}

impl Serialize for PluginPermission {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.constraints {
            None => serializer.serialize_str(self.name.as_str()),
            Some(constraints) => {
                use serde::ser::SerializeStruct;
                let mut state = serializer.serialize_struct("PluginPermission", 2)?;
                state.serialize_field("name", self.name.as_str())?;
                state.serialize_field("constraints", constraints)?;
                state.end()
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PermissionRepr {
    Simple(String),
    Detailed {
        name: String,
        constraints: PermissionConstraints,
    },
}

impl<'de> Deserialize<'de> for PluginPermission {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match PermissionRepr::deserialize(deserializer)? {
            PermissionRepr::Simple(name) => PermissionName::parse(&name)
                .map(Self::simple)
                .map_err(serde::de::Error::custom),
            PermissionRepr::Detailed { name, constraints } => PermissionName::parse(&name)
                .map(|name| Self::constrained(name, constraints))
                .map_err(serde::de::Error::custom),
        }
    }
}
