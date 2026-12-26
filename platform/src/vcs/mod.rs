//! VCS 抽象（P5 → INF-P1.4a）：版本控制提供者、能力协商、根映射、变更列表与扩展点。
//! 具体 Git 实现由产品插件贡献；平台只保留中性类型与契约。

pub mod diff;

mod changes;

#[cfg(test)]
mod tests;

pub use changes::{
    ChangeListEvent, ChangeListEventStream, ChangeListManager, DEFAULT_CHANGE_LIST_ID,
    LocalChangeList,
};

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::tasks::CancelToken;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    Untracked,
    Renamed,
    Conflicted,
}

impl FileStatus {
    pub fn marker(self) -> char {
        match self {
            Self::Modified => 'M',
            Self::Added => 'A',
            Self::Deleted => 'D',
            Self::Untracked => '?',
            Self::Renamed => 'R',
            Self::Conflicted => 'U',
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsChange {
    pub path: PathBuf,
    pub status: FileStatus,
}

impl VcsChange {
    pub fn new(path: impl Into<PathBuf>, status: FileStatus) -> Self {
        Self {
            path: path.into(),
            status,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsChangeList {
    pub root: PathBuf,
    pub branch: Option<String>,
    pub changes: Vec<VcsChange>,
}

impl VcsChangeList {
    pub fn empty(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            branch: None,
            changes: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VcsCapabilities {
    pub stage: bool,
    pub unstage: bool,
    pub commit: bool,
    pub amend: bool,
    pub push: bool,
    pub rollback: bool,
    pub history: bool,
    pub annotate: bool,
}

impl VcsCapabilities {
    pub const ALL: Self = Self {
        stage: true,
        unstage: true,
        commit: true,
        amend: true,
        push: true,
        rollback: true,
        history: true,
        annotate: true,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRequest {
    pub message: String,
    pub paths: Vec<PathBuf>,
    pub amend: bool,
}

impl CommitRequest {
    pub fn new(message: impl Into<String>, paths: Vec<PathBuf>) -> Self {
        Self {
            message: message.into(),
            paths,
            amend: false,
        }
    }

    pub fn amend(mut self, amend: bool) -> Self {
        self.amend = amend;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitResult {
    pub revision: String,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsRevision {
    pub id: String,
    pub short_id: String,
    pub summary: String,
    pub message: String,
    pub author: String,
    pub email: String,
    /// ISO-8601 作者日期（`git log %aI`）。
    pub date: String,
    pub parents: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsAnnotationLine {
    pub line: u32,
    pub revision: String,
    pub author: String,
    pub email: String,
    pub timestamp: i64,
    pub timezone: String,
    pub summary: String,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VcsError {
    Cancelled,
    Unsupported(String),
    Failed(String),
}

impl fmt::Display for VcsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("版本控制操作已取消"),
            Self::Unsupported(message) => write!(f, "版本控制操作不受支持: {message}"),
            Self::Failed(message) => write!(f, "版本控制操作失败: {message}"),
        }
    }
}

impl std::error::Error for VcsError {}

/// 标准 VCS 选项 id（对齐 IDEA `VcsConfiguration.StandardOption`，用于“Show options before”等页面）。
pub const VCS_STANDARD_OPTIONS: &[&str] =
    &["Add", "Remove", "Checkout", "Update", "Status", "Edit"];

/// provider 向通用 VCS 设置页声明的最小能力/身份信息（不依赖具体插件实现）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VcsSettingsSupport {
    /// 用于设置页注释/适用列表的显示名（例如 `Git`）。
    pub display_name: &'static str,
    /// 该 provider 支持的标准选项 id（如 `Update`）。
    pub standard_options: &'static [&'static str],
}

pub trait VcsProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn can_handle(&self, root: &Path) -> bool;

    /// Returns the checked-out branch without performing a working tree status scan.
    fn current_branch(&self, _root: &Path) -> Option<String> {
        None
    }

    fn supports_clone(&self) -> bool {
        false
    }

    /// Suggests a single directory name for the repository source.
    fn clone_directory_name<'a>(&self, _source: &'a str) -> Option<&'a str> {
        None
    }

    /// Clones into a new absolute destination, leaving an existing path untouched.
    fn clone_repository(
        &self,
        _source: &str,
        _destination: &Path,
        _cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持克隆仓库",
            self.display_name()
        )))
    }

    /// 设置页能力声明；默认无任何额外设置能力。
    fn settings_support(&self) -> VcsSettingsSupport {
        VcsSettingsSupport::default()
    }
    fn status(&self, root: &Path, cancel: &CancelToken) -> Result<VcsChangeList, VcsError>;
    /// 返回指定文件的 unified diff 文本（无差异/未跟踪文件可为空）。
    fn diff(&self, root: &Path, path: &Path, cancel: &CancelToken) -> Result<String, VcsError>;

    /// 读取指定修订中的文件内容（Diff 内容来源用）；默认不支持。
    fn file_content(
        &self,
        _root: &Path,
        _path: &Path,
        _revision: &str,
        _cancel: &CancelToken,
    ) -> Result<String, VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持读取指定修订的文件内容",
            self.display_name()
        )))
    }

    /// Reads a revision without transcoding it for an external viewer.
    fn file_content_bytes(
        &self,
        root: &Path,
        path: &Path,
        revision: &str,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, VcsError> {
        self.file_content(root, path, revision, cancel)
            .map(String::into_bytes)
    }

    fn capabilities(&self) -> VcsCapabilities {
        VcsCapabilities::default()
    }

    fn stage(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持暂存更改",
            self.display_name()
        )))
    }

    fn unstage(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持取消暂存",
            self.display_name()
        )))
    }

    fn commit(
        &self,
        _root: &Path,
        _request: &CommitRequest,
        _cancel: &CancelToken,
    ) -> Result<CommitResult, VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持提交",
            self.display_name()
        )))
    }

    fn push(&self, _root: &Path, _cancel: &CancelToken) -> Result<String, VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持推送",
            self.display_name()
        )))
    }

    fn rollback(
        &self,
        _root: &Path,
        _paths: &[PathBuf],
        _cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持回滚",
            self.display_name()
        )))
    }

    fn history(
        &self,
        _root: &Path,
        _path: Option<&Path>,
        _limit: usize,
        _cancel: &CancelToken,
    ) -> Result<Vec<VcsRevision>, VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持历史记录",
            self.display_name()
        )))
    }

    fn annotate(
        &self,
        _root: &Path,
        _path: &Path,
        _cancel: &CancelToken,
    ) -> Result<Vec<VcsAnnotationLine>, VcsError> {
        Err(VcsError::Unsupported(format!(
            "{} 不支持行注解",
            self.display_name()
        )))
    }
}

/// 一个已识别的 VCS 根（目录 + 处理它的提供者 id）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsRoot {
    pub path: PathBuf,
    pub provider_id: String,
}

/// 目录到 VCS 的映射；`vcs = None` 表示该目录未关联版本控制。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsDirectoryMapping {
    pub directory: PathBuf,
    pub vcs: Option<String>,
}

impl VcsDirectoryMapping {
    pub fn unversioned(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            vcs: None,
        }
    }

    pub fn versioned(directory: impl Into<PathBuf>, provider_id: impl Into<String>) -> Self {
        Self {
            directory: directory.into(),
            vcs: Some(provider_id.into()),
        }
    }
}

/// 工程内 VCS 根与目录映射表：支持一个工程下多个 VCS 根/多种 VCS 提供者，
/// 按最长目录前缀决定文件归属。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VcsRootMap {
    roots: Vec<VcsRoot>,
    mappings: Vec<VcsDirectoryMapping>,
}

impl VcsRootMap {
    pub fn new(roots: Vec<VcsRoot>, mut mappings: Vec<VcsDirectoryMapping>) -> Self {
        mappings.sort_by(|left, right| {
            right
                .directory
                .as_os_str()
                .len()
                .cmp(&left.directory.as_os_str().len())
        });
        Self { roots, mappings }
    }

    /// 按工程根 + 额外候选根（如 WorkspaceModel 内容根）探测 VCS 根与映射。
    pub fn detect_for_roots(
        application: &Application,
        project_root: &Path,
        candidate_roots: &[PathBuf],
    ) -> Self {
        let all_providers = providers(application);
        let mut candidates = vec![project_root.to_path_buf()];
        for candidate in candidate_roots {
            if !candidates.iter().any(|existing| existing == candidate) {
                candidates.push(candidate.clone());
            }
        }
        let mut roots = Vec::new();
        let mut mappings = Vec::new();
        let mut root_handled = false;
        for directory in candidates {
            let provider = all_providers
                .iter()
                .find(|provider| provider.can_handle(&directory));
            if let Some(provider) = provider {
                let provider_id = provider.id().to_string();
                let covered_by_existing = roots.iter().any(|existing: &VcsRoot| {
                    directory.starts_with(&existing.path) && existing.provider_id == provider_id
                });
                if covered_by_existing {
                    continue;
                }
                roots.push(VcsRoot {
                    path: directory.clone(),
                    provider_id: provider_id.clone(),
                });
                mappings.push(VcsDirectoryMapping::versioned(
                    directory.clone(),
                    provider_id,
                ));
                if directory == project_root {
                    root_handled = true;
                }
            } else if directory == project_root {
                mappings.push(VcsDirectoryMapping::unversioned(directory));
            }
        }
        if !root_handled && roots.is_empty() {
            mappings.clear();
            mappings.push(VcsDirectoryMapping::unversioned(project_root));
        }
        Self::new(roots, mappings)
    }

    pub fn detect(application: &Application, project_root: &Path) -> Self {
        Self::detect_for_roots(application, project_root, &[])
    }

    pub fn roots(&self) -> &[VcsRoot] {
        &self.roots
    }

    pub fn mappings(&self) -> &[VcsDirectoryMapping] {
        &self.mappings
    }

    pub fn has_mappings(&self) -> bool {
        !self.mappings.is_empty()
    }

    pub fn provider_for(&self, path: &Path) -> Option<&str> {
        let mapping = self
            .mappings
            .iter()
            .filter(|mapping| path.starts_with(&mapping.directory))
            .max_by_key(|mapping| mapping.directory.as_os_str().len())?;
        mapping.vcs.as_deref()
    }

    pub fn roots_of(&self, provider_id: &str) -> Vec<&VcsRoot> {
        self.roots
            .iter()
            .filter(|root| root.provider_id == provider_id)
            .collect()
    }
}

pub const VCS_EP: ExtensionPoint<VcsContribution> =
    ExtensionPoint::new("keyide.vcs", ExtensionArea::Application);

#[derive(Clone)]
pub struct VcsContribution {
    provider: Arc<dyn VcsProvider>,
}

impl VcsContribution {
    pub fn new(provider: Arc<dyn VcsProvider>) -> Self {
        Self { provider }
    }

    pub fn provider(&self) -> Arc<dyn VcsProvider> {
        self.provider.clone()
    }
}

pub fn contribute(host: &mut PluginHost<'_>, order: i32, provider: Arc<dyn VcsProvider>) {
    host.register_extension(&VCS_EP, order, VcsContribution::new(provider));
}

pub fn providers(application: &Application) -> Vec<Arc<dyn VcsProvider>> {
    application
        .extensions()
        .items(&VCS_EP)
        .into_iter()
        .map(|entry| entry.value.provider())
        .collect()
}

pub fn detect(application: &Application, root: &Path) -> Option<Arc<dyn VcsProvider>> {
    providers(application)
        .into_iter()
        .find(|provider| provider.can_handle(root))
}
