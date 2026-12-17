//! VCS 抽象（P5）：版本控制提供者接口、变更列表与扩展点；具体 Git 实现由产品插件贡献。

#[cfg(test)]
mod tests;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VcsError {
    Cancelled,
    Failed(String),
}

impl fmt::Display for VcsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("版本控制操作已取消"),
            Self::Failed(message) => write!(f, "版本控制操作失败: {message}"),
        }
    }
}

impl std::error::Error for VcsError {}

pub trait VcsProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn can_handle(&self, root: &Path) -> bool;
    fn status(&self, root: &Path, cancel: &CancelToken) -> Result<VcsChangeList, VcsError>;
    /// 返回指定文件的 unified diff 文本（无差异/未跟踪文件可为空）。
    fn diff(&self, root: &Path, path: &Path, cancel: &CancelToken) -> Result<String, VcsError>;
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
