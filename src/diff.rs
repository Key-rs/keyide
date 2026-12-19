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

#[cfg(test)]
mod tests;
