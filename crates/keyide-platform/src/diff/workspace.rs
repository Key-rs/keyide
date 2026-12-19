//! 工作区文件内容来源：读取磁盘文本并按行保留（Diff 引擎统一按行比较）。

use std::path::Path;

use crate::diff::{DiffContentRequest, DiffContentSource, DiffError, WORKSPACE_CONTENT_SOURCE};
use crate::tasks::CancelToken;

/// 工作区当前文件内容：读取磁盘文本，并按行保留（Diff 引擎统一按行比较）。
pub struct WorkspaceContentSource;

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

pub fn read_workspace_file(path: &Path, cancel: &CancelToken) -> Result<String, DiffError> {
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
