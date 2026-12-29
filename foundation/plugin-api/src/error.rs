//! 契约版本与兼容性错误：区分清单格式版本和插件 API 主版本。

use std::fmt;

/// 当前宿主实现的清单格式版本。
pub const HOST_MANIFEST_VERSION: u32 = 1;

/// 宿主支持的插件 API 主版本列表；新增能力保持主版本兼容，破坏性变更必须提升主版本。
pub const SUPPORTED_PLUGIN_API_VERSIONS: &[u32] = &[1];

/// 宿主对外承诺的契约版本集合。测试或其他宿主可构造不同实例验证协商行为。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostContract {
    pub manifest_version: u32,
    pub api_versions: &'static [u32],
}

impl HostContract {
    pub const fn new(manifest_version: u32, api_versions: &'static [u32]) -> Self {
        Self {
            manifest_version,
            api_versions,
        }
    }
}

/// 当前 KeyIDE 宿主使用的契约版本。
pub const HOST_CONTRACT: HostContract =
    HostContract::new(HOST_MANIFEST_VERSION, SUPPORTED_PLUGIN_API_VERSIONS);

/// 清单版本或 API 版本不被宿主支持。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompatibilityError {
    ManifestVersion {
        declared: u32,
        supported: u32,
    },
    ApiVersion {
        declared: u32,
        supported: &'static [u32],
    },
}

impl fmt::Display for CompatibilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ManifestVersion {
                declared,
                supported,
            } => write!(
                f,
                "清单格式版本 {declared} 不受支持（当前宿主支持 {supported}）"
            ),
            Self::ApiVersion {
                declared,
                supported,
            } => write!(
                f,
                "插件 API 版本 {declared} 不受支持（当前宿主支持 {supported:?}）"
            ),
        }
    }
}

impl std::error::Error for CompatibilityError {}

/// 清单字段校验问题。`field` 是稳定的 JSON 路径，便于编辑器和 CLI 定位。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractViolation {
    pub field: String,
    pub message: String,
}

impl ContractViolation {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ContractViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

/// 解析第三方插件清单时的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    /// JSON 语法错误、未知字段或字段类型错误。
    Json(String),
    /// JSON 结构合法但违反契约规则。
    Invalid(Vec<ContractViolation>),
    /// 清单合法，但当前宿主版本无法加载。
    Incompatible(CompatibilityError),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(f, "清单 JSON 无效: {message}"),
            Self::Invalid(violations) => {
                for (index, violation) in violations.iter().enumerate() {
                    if index > 0 {
                        writeln!(f)?;
                    }
                    write!(f, "{violation}")?;
                }
                Ok(())
            }
            Self::Incompatible(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ManifestError {}

impl From<CompatibilityError> for ManifestError {
    fn from(error: CompatibilityError) -> Self {
        Self::Incompatible(error)
    }
}
