//! External System 导入接口（P4）：把外部构建系统的模型导入成平台工程模型。
//!
//! 平台核心只认识本模块的中性类型与 `EXTERNAL_SYSTEM_EP`；具体构建系统由插件贡献
//! `ExternalProjectSystem` 实现。导入在后台任务中执行，实现须 `Send + Sync`。

mod build;
mod build_script_watch;
mod service;
mod test_cases;

#[cfg(test)]
mod tests;

pub use build::{
    BUILD_EVENTS, BuildAction, BuildCommand, BuildError, BuildEvent, BuildEventStream,
    BuildRequest, BuildService, BuildSnapshot, BuildStartError, BuildStatus,
};
pub use build_script_watch::BuildScriptWatch;
pub use test_cases::{ExternalTestCase, TestCaseLaunch, TestCaseRequest};

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::execution::RunConfiguration;
use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::project_model::ProjectModelSnapshot;
use crate::tasks::{CancelToken, ProgressReporter};

pub use service::{
    EXTERNAL_SYNC_CHANGED, ExternalSystemService, SyncError, SyncEventStream, SyncSnapshot,
    SyncStatus,
};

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

/// 同步诊断级别。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncDiagnosticSeverity {
    Info,
    Warning,
    Error,
}

impl SyncDiagnosticSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// 外部构建系统同步产出的结构化诊断（警告/错误/信息，可带路径与稳定 code）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncDiagnostic {
    pub severity: SyncDiagnosticSeverity,
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub path: Option<PathBuf>,
}

impl SyncDiagnostic {
    pub fn info(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: SyncDiagnosticSeverity::Info,
            code: code.into(),
            message: message.into(),
            path: None,
        }
    }

    pub fn warning(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: SyncDiagnosticSeverity::Warning,
            code: code.into(),
            message: message.into(),
            path: None,
        }
    }

    pub fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: SyncDiagnosticSeverity::Error,
            code: code.into(),
            message: message.into(),
            path: None,
        }
    }

    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }
}

/// 导入产出的工程模型、中性产物路径表与诊断。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportResult {
    pub system_id: String,
    pub model: ProjectModelSnapshot,
    /// 导入产物：key 由外部系统定义（如构建数据库/索引文件），平台只透传不解释。
    pub artifacts: BTreeMap<String, PathBuf>,
    pub warnings: Vec<String>,
    /// 结构化诊断（警告/错误/信息）；同步服务会把它并入状态与持久化警告。
    pub diagnostics: Vec<SyncDiagnostic>,
    /// 构建生成目录（同步服务纳入工作区模型，并匹配内容根生成源码根）。
    pub generated_dirs: Vec<PathBuf>,
    /// 需要从索引/语言分析排除的目录（同步服务写入模型/工作区并驱动索引失效）。
    pub excluded_dirs: Vec<PathBuf>,
}

impl ImportResult {
    pub fn new(system_id: impl Into<String>, model: ProjectModelSnapshot) -> Self {
        Self {
            system_id: system_id.into(),
            model,
            ..Self::default()
        }
    }

    /// 追加/覆盖一个由外部系统命名的产物路径（如 `with_artifact("index", path)`）。
    pub fn with_artifact(mut self, id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        let id = id.into();
        if !id.trim().is_empty() {
            self.artifacts.insert(id, path.into());
        }
        self
    }

    pub fn with_artifacts(mut self, artifacts: BTreeMap<String, PathBuf>) -> Self {
        self.artifacts = artifacts;
        self
    }

    pub fn artifact(&self, id: &str) -> Option<&Path> {
        self.artifacts.get(id).map(PathBuf::as_path)
    }

    pub fn with_warnings(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }

    pub fn with_diagnostics(mut self, diagnostics: Vec<SyncDiagnostic>) -> Self {
        self.diagnostics = diagnostics;
        self
    }

    pub fn with_generated_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.generated_dirs = dirs;
        self
    }

    pub fn with_excluded_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.excluded_dirs = dirs;
        self
    }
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
///
/// 同步服务调用 [`ExternalProjectSystem::import_with_progress`]；实现可覆盖它以上报阶段
/// 与进度，缺省退回同步的 [`ExternalProjectSystem::import`]。
pub trait ExternalProjectSystem: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn can_import(&self, project_root: &Path) -> bool;

    /// 返回识别工程构建脚本路径的谓词；缺省不监听构建脚本。
    /// 删除和重命名的原路径可能已不存在，谓词不应依赖文件仍在磁盘上。
    fn build_script_filter(&self) -> Option<fn(&Path) -> bool> {
        None
    }

    fn import(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError>;

    fn import_with_progress(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
        progress: &ProgressReporter,
    ) -> Result<ImportResult, ImportError> {
        let _ = progress;
        self.import(request, cancel)
    }

    /// 该构建系统是否支持 Build/Rebuild/Clean 动作（缺省不支持）。
    fn supports_build(&self) -> bool {
        false
    }

    /// 是否支持对选定目标运行测试。
    fn supports_test(&self) -> bool {
        false
    }

    fn supports_test_cases(&self) -> bool {
        false
    }

    /// Discover cases only in the requested target. Called by a cancellable background task.
    fn discover_test_cases(
        &self,
        _request: &TestCaseRequest,
        _cancel: &CancelToken,
        _progress: &ProgressReporter,
    ) -> Result<Vec<ExternalTestCase>, BuildError> {
        Err(BuildError::NotSupported)
    }

    /// Resolve a named case against current build artifacts before running or debugging it.
    fn prepare_test_case(
        &self,
        _request: &TestCaseRequest,
        _case: &ExternalTestCase,
        _launch: TestCaseLaunch,
        _cancel: &CancelToken,
        _progress: &ProgressReporter,
    ) -> Result<RunConfiguration, BuildError> {
        Err(BuildError::NotSupported)
    }

    /// 把中性构建请求翻译成外部工具命令；平台 `BuildService` 负责执行/取消/进度。
    fn build_command(&self, request: &BuildRequest) -> Result<BuildCommand, BuildError> {
        let _ = request;
        Err(BuildError::NotSupported)
    }

    /// 导入成功后建议安装的运行配置（中性数据）；缺省不提供。
    fn suggested_run_configurations(&self, project_root: &Path) -> Vec<RunConfiguration> {
        let _ = project_root;
        Vec::new()
    }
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

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let model = context.require::<crate::project_model::ProjectModel>();
    let external_sync = ExternalSystemService::new(
        context.application.clone(),
        context.root.map(Path::to_path_buf),
        context.tasks.clone(),
        context.readiness.clone(),
        model.clone(),
        context.bus.clone(),
    )
    .with_trust(context.require::<crate::project_trust::ProjectTrust>());
    context.services.register(external_sync);
    let build_service = BuildService::new(
        context.application.clone(),
        context.root.map(Path::to_path_buf),
        context.tasks.clone(),
        context.readiness.clone(),
        model,
        context.bus.clone(),
        context.require::<crate::project_trust::ProjectTrust>(),
    );
    context.services.register(build_service);
}
