//! 产品侧 Diff 内容来源（INF-P1.4b）：工作区文件与版本库修订。
//!
//! 通过平台 `DIFF_CONTENT_SOURCE_EP` 贡献，供 `Project::diff()` 的 `DiffService`
//! 组合左侧（如 `HEAD`）与右侧（工作区）内容，生成 CLion 风格并排/统一差异视图。

use std::path::Path;
use std::sync::Arc;

use keyide_platform::application::Application;
use keyide_platform::diff::{
    DIFF_CONTENT_SOURCE_EP, DiffContentRequest, DiffContentSource, DiffContentSourceContribution,
    DiffError, WORKSPACE_CONTENT_SOURCE,
};
use keyide_platform::plugin::PluginId;
use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::{VcsError, VcsProvider};

/// 注册产品内置 Diff 内容来源：声明扩展点并贡献工作区来源。
pub(crate) fn declare_extensions(application: &Application) {
    if let Err(error) = keyide_platform::diff::declare_extensions(application) {
        crate::debug_log::error(format!("Diff 内容来源扩展点声明失败: {error}"));
    }
    if let Err(error) = application.extensions().register(
        &DIFF_CONTENT_SOURCE_EP,
        PluginId("core"),
        0,
        DiffContentSourceContribution::new(Arc::new(WorkspaceContentSource)),
    ) {
        crate::debug_log::error(format!("工作区 Diff 内容来源注册失败: {error}"));
    }
}

/// 工作区当前文件内容：读取磁盘文本，并按行保留（Diff 引擎统一按行比较）。
pub(crate) struct WorkspaceContentSource;

impl DiffContentSource for WorkspaceContentSource {
    fn id(&self) -> &'static str {
        WORKSPACE_CONTENT_SOURCE
    }

    fn display_name(&self) -> &'static str {
        "工作区"
    }

    fn read(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<String, DiffError> {
        read_workspace_file(&request.path, cancel)
    }
}

pub(crate) fn read_workspace_file(path: &Path, cancel: &CancelToken) -> Result<String, DiffError> {
    if cancel.is_cancelled() {
        return Err(DiffError::Cancelled);
    }
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(DiffError::ContentNotFound(path.display().to_string()))
        }
        Err(error) => Err(DiffError::Failed(format!("{}: {error}", path.display()))),
    }
}

/// 版本库指定修订的文件内容：通过贡献的 `VcsProvider::file_content` 读取。
pub(crate) struct VcsRevisionContentSource {
    providers: Vec<Arc<dyn VcsProvider>>,
}

impl VcsRevisionContentSource {
    pub(crate) fn new(providers: Vec<Arc<dyn VcsProvider>>) -> Self {
        Self { providers }
    }
}

impl DiffContentSource for VcsRevisionContentSource {
    fn id(&self) -> &'static str {
        keyide_platform::diff::VCS_REVISION_CONTENT_SOURCE
    }

    fn display_name(&self) -> &'static str {
        "版本库修订"
    }

    fn read(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<String, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let revision = request.revision.as_deref().unwrap_or("HEAD");
        if revision.trim().is_empty() {
            return Err(DiffError::Failed("修订不能为空".to_string()));
        }
        if self.providers.is_empty() {
            return Err(DiffError::Failed("没有可用的版本控制提供者".to_string()));
        }
        let mut unsupported = false;
        let mut last_error = None;
        for provider in &self.providers {
            if !provider.can_handle(&request.root) {
                continue;
            }
            match provider.file_content(&request.root, &request.path, revision, cancel) {
                Ok(text) => return Ok(text),
                Err(VcsError::Cancelled) => return Err(DiffError::Cancelled),
                Err(VcsError::Unsupported(message)) => {
                    unsupported = true;
                    last_error = Some(message);
                }
                Err(VcsError::Failed(message)) => {
                    last_error = Some(message);
                }
            }
        }
        if unsupported {
            Err(DiffError::SourceNotFound(
                last_error.unwrap_or_else(|| "版本库修订来源不支持".to_string()),
            ))
        } else if let Some(message) = last_error {
            Err(DiffError::ContentNotFound(message))
        } else {
            Err(DiffError::ContentNotFound(format!(
                "{} 在修订 {revision} 中不存在",
                request.path.display()
            )))
        }
    }
}

#[cfg(test)]
mod tests;
