//! External System 导入接口（P4）：把外部构建系统（CMake 等）的模型导入成平台工程模型。
//!
//! 平台核心只认识本模块的中性类型与 `EXTERNAL_SYSTEM_EP`；具体构建系统由插件贡献
//! `ExternalProjectSystem` 实现。导入在后台任务中执行，实现须 `Send + Sync`。

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::project_model::ProjectModelSnapshot;
use crate::tasks::CancelToken;

/// 外部构建系统贡献扩展点（Application 级；按 `(order, 注册序)` 排序）。
pub const EXTERNAL_SYSTEM_EP: ExtensionPoint<ExternalSystemContribution> =
    ExtensionPoint::new("keyide.externalSystem", ExtensionArea::Application);

/// 导入选项：构建目录、额外参数与进程环境。
///
/// `build_dir` 为相对路径时相对工程根解析；`None` 时默认 `<root>/build`。产品层把
/// 它存进工程级 `SettingsStore`（键 `external.import.options`）实现持久化。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOptions {
    #[serde(default)]
    pub build_dir: Option<PathBuf>,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

impl ImportOptions {
    pub fn build_dir_for(&self, project_root: &Path) -> PathBuf {
        match &self.build_dir {
            Some(dir) if dir.is_absolute() => dir.clone(),
            Some(dir) => project_root.join(dir),
            None => project_root.join("build"),
        }
    }
}

/// 一次导入请求：工程根与解析好的选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportRequest {
    pub project_root: PathBuf,
    pub options: ImportOptions,
}

impl ImportRequest {
    pub fn new(project_root: impl Into<PathBuf>, options: ImportOptions) -> Self {
        Self {
            project_root: project_root.into(),
            options,
        }
    }

    pub fn build_dir(&self) -> PathBuf {
        self.options.build_dir_for(&self.project_root)
    }
}

/// 导入产出的工程模型与构建数据库位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportResult {
    pub system_id: String,
    pub model: ProjectModelSnapshot,
    /// `compile_commands.json` 文件路径；未生成（如工具缺失）为 `None`。
    pub compile_commands: Option<PathBuf>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    NotApplicable,
    ToolMissing(String),
    Failed(String),
    Cancelled,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotApplicable => f.write_str("没有可导入的外部构建系统"),
            Self::ToolMissing(message) => write!(f, "构建工具不可用: {message}"),
            Self::Failed(message) => write!(f, "构建导入失败: {message}"),
            Self::Cancelled => f.write_str("构建导入已取消"),
        }
    }
}

impl std::error::Error for ImportError {}

/// 外部构建系统适配器：检测工程、在后台导入并产出平台工程模型。
pub trait ExternalProjectSystem: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn can_import(&self, project_root: &Path) -> bool;
    fn import(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError>;
}

/// 扩展点值：包一层 `Arc`，既能按 `(order, 注册序)` 排序，也能克隆进后台任务。
#[derive(Clone)]
pub struct ExternalSystemContribution {
    system: Arc<dyn ExternalProjectSystem>,
}

impl ExternalSystemContribution {
    pub fn new(system: Arc<dyn ExternalProjectSystem>) -> Self {
        Self { system }
    }

    pub fn system(&self) -> Arc<dyn ExternalProjectSystem> {
        self.system.clone()
    }
}

/// 供插件在 `Plugin::contribute` 里贡献一个外部系统实现。
pub fn contribute(host: &mut PluginHost<'_>, order: i32, system: Arc<dyn ExternalProjectSystem>) {
    host.register_extension(
        &EXTERNAL_SYSTEM_EP,
        order,
        ExternalSystemContribution::new(system),
    );
}

/// 当前 Application 中已贡献的外部系统（已按 order/注册序排序）。
pub fn systems(application: &Application) -> Vec<Arc<dyn ExternalProjectSystem>> {
    application
        .extensions()
        .items(&EXTERNAL_SYSTEM_EP)
        .into_iter()
        .map(|entry| entry.value.system())
        .collect()
}

/// 选出第一个声明能导入该工程根的外部系统。
pub fn detect(
    application: &Application,
    project_root: &Path,
) -> Option<Arc<dyn ExternalProjectSystem>> {
    systems(application)
        .into_iter()
        .find(|system| system.can_import(project_root))
}
