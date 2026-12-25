//! Diff/Merge 服务（INF-P1.4b）：可插拔内容来源、文本比较与冲突解决。
//!
//! 内容来源通过 `DIFF_CONTENT_SOURCE_EP` 贡献；平台只定义中性的请求/文本契约，
//! 工作区、VCS 修订、本地历史等由产品/插件实现。

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::tasks::CancelToken;

use super::merge::{MergeError, MergeResolution, resolve_conflict, resolve_conflicts};
use super::text::{TextDiff, TextDiffOptions};

/// 空内容来源：一侧不存在（新增/删除文件）时使用。
pub const EMPTY_CONTENT_SOURCE: &str = "empty";
/// 工作区当前文件内容来源。
pub const WORKSPACE_CONTENT_SOURCE: &str = "workspace";
/// 版本库指定修订内容来源；`revision` 传修订号或引用名（如 `HEAD`）。
pub const VCS_REVISION_CONTENT_SOURCE: &str = "vcs.revision";
/// 本地历史快照内容来源（INF-P1.4c 接入）；`revision` 传快照标识。
pub const LOCAL_HISTORY_CONTENT_SOURCE: &str = "local-history";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffError {
    Cancelled,
    SourceNotFound(String),
    ContentNotFound(String),
    Failed(String),
}

impl fmt::Display for DiffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("差异读取已取消"),
            Self::SourceNotFound(source) => write!(f, "未找到差异内容来源: {source}"),
            Self::ContentNotFound(path) => write!(f, "未找到差异内容: {path}"),
            Self::Failed(message) => write!(f, "读取差异内容失败: {message}"),
        }
    }
}

impl std::error::Error for DiffError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffContentRequest {
    pub root: PathBuf,
    pub path: PathBuf,
    /// 内容来源 id（`DiffContentSource::id`）。
    pub source: String,
    /// 修订号/快照标识等来源私有参数。
    pub revision: Option<String>,
}

impl DiffContentRequest {
    pub fn empty(root: impl Into<PathBuf>, path: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            path: path.into(),
            source: EMPTY_CONTENT_SOURCE.to_string(),
            revision: None,
        }
    }

    pub fn workspace(root: impl Into<PathBuf>, path: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            path: path.into(),
            source: WORKSPACE_CONTENT_SOURCE.to_string(),
            revision: None,
        }
    }

    pub fn vcs_revision(
        root: impl Into<PathBuf>,
        path: impl Into<PathBuf>,
        revision: impl Into<String>,
    ) -> Self {
        Self {
            root: root.into(),
            path: path.into(),
            source: VCS_REVISION_CONTENT_SOURCE.to_string(),
            revision: Some(revision.into()),
        }
    }

    pub fn local_history(
        root: impl Into<PathBuf>,
        path: impl Into<PathBuf>,
        revision: impl Into<String>,
    ) -> Self {
        Self {
            root: root.into(),
            path: path.into(),
            source: LOCAL_HISTORY_CONTENT_SOURCE.to_string(),
            revision: Some(revision.into()),
        }
    }

    pub fn custom(
        root: impl Into<PathBuf>,
        path: impl Into<PathBuf>,
        source: impl Into<String>,
        revision: Option<String>,
    ) -> Self {
        Self {
            root: root.into(),
            path: path.into(),
            source: source.into(),
            revision,
        }
    }
}

pub trait DiffContentSource: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str {
        self.id()
    }
    fn read(&self, request: &DiffContentRequest, cancel: &CancelToken)
    -> Result<String, DiffError>;

    /// Text-only sources can reuse their existing representation; binary sources override this.
    fn read_bytes(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, DiffError> {
        self.read(request, cancel).map(String::into_bytes)
    }
}

#[derive(Clone)]
pub struct DiffContentSourceContribution {
    source: Arc<dyn DiffContentSource>,
}

impl DiffContentSourceContribution {
    pub fn new(source: Arc<dyn DiffContentSource>) -> Self {
        Self { source }
    }

    pub fn source(&self) -> Arc<dyn DiffContentSource> {
        self.source.clone()
    }
}

pub const DIFF_CONTENT_SOURCE_EP: ExtensionPoint<DiffContentSourceContribution> =
    ExtensionPoint::new("keyide.diff.contentSource", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&DIFF_CONTENT_SOURCE_EP)
}

pub fn contribute_content_source(
    host: &mut PluginHost<'_>,
    order: i32,
    source: Arc<dyn DiffContentSource>,
) {
    host.register_extension(
        &DIFF_CONTENT_SOURCE_EP,
        order,
        DiffContentSourceContribution::new(source),
    );
}

pub fn content_sources(application: &Application) -> Vec<Arc<dyn DiffContentSource>> {
    application
        .extensions()
        .items(&DIFF_CONTENT_SOURCE_EP)
        .into_iter()
        .map(|entry| entry.value.source())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffContent {
    pub source: String,
    pub path: PathBuf,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffRequest {
    pub left: DiffContentRequest,
    pub right: DiffContentRequest,
}

impl DiffRequest {
    pub fn new(left: DiffContentRequest, right: DiffContentRequest) -> Self {
        Self { left, right }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffResult {
    pub left: DiffContent,
    pub right: DiffContent,
    pub diff: TextDiff,
}

impl DiffResult {
    pub fn change_count(&self) -> usize {
        self.diff.change_count()
    }

    /// 忽略空白重新比较两侧已读取文本，保留原内容与路径。
    pub fn recompare(&self, options: &TextDiffOptions) -> Self {
        Self {
            left: self.left.clone(),
            right: self.right.clone(),
            diff: TextDiff::compute_with_options(&self.left.text, &self.right.text, options),
        }
    }
}

#[derive(Clone)]
pub struct DiffService {
    sources: Vec<Arc<dyn DiffContentSource>>,
}

impl DiffService {
    pub fn new(application: &Application) -> Self {
        Self {
            sources: content_sources(application),
        }
    }

    pub fn from_sources(sources: Vec<Arc<dyn DiffContentSource>>) -> Self {
        Self { sources }
    }

    pub fn source(&self, id: &str) -> Option<Arc<dyn DiffContentSource>> {
        self.sources
            .iter()
            .find(|source| source.id() == id)
            .cloned()
    }

    pub fn read(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<DiffContent, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let text = if request.source == EMPTY_CONTENT_SOURCE {
            String::new()
        } else {
            let source = self
                .source(&request.source)
                .ok_or_else(|| DiffError::SourceNotFound(request.source.clone()))?;
            source.read(request, cancel)?
        };
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        Ok(DiffContent {
            source: request.source.clone(),
            path: request.path.clone(),
            text,
        })
    }

    pub fn read_bytes(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let bytes = if request.source == EMPTY_CONTENT_SOURCE {
            Vec::new()
        } else {
            let source = self
                .sources
                .iter()
                .find(|source| source.id() == request.source)
                .ok_or_else(|| DiffError::SourceNotFound(request.source.clone()))?;
            source.read_bytes(request, cancel)?
        };
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        Ok(bytes)
    }

    pub fn compare(
        &self,
        request: DiffRequest,
        cancel: &CancelToken,
    ) -> Result<DiffResult, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let left = self.read(&request.left, cancel)?;
        let right = self.read(&request.right, cancel)?;
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let diff = TextDiff::compute(&left.text, &right.text);
        Ok(DiffResult { left, right, diff })
    }

    pub fn compare_with_options(
        &self,
        request: DiffRequest,
        options: &TextDiffOptions,
        cancel: &CancelToken,
    ) -> Result<DiffResult, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let left = self.read(&request.left, cancel)?;
        let right = self.read(&request.right, cancel)?;
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let diff = TextDiff::compute_with_options(&left.text, &right.text, options);
        Ok(DiffResult { left, right, diff })
    }

    pub fn resolve_conflict(
        &self,
        text: &str,
        conflict_index: usize,
        resolution: MergeResolution,
    ) -> Result<String, MergeError> {
        resolve_conflict(text, conflict_index, resolution)
    }

    pub fn resolve_conflicts(
        &self,
        text: &str,
        resolutions: &[MergeResolution],
    ) -> Result<String, MergeError> {
        resolve_conflicts(text, resolutions)
    }
}
