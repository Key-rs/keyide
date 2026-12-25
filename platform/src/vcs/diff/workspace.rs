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

    fn read_bytes(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        std::fs::read(&request.path).map_err(|error| workspace_read_error(&request.path, error))
    }
}

pub fn read_workspace_file(path: &Path, cancel: &CancelToken) -> Result<String, DiffError> {
    if cancel.is_cancelled() {
        return Err(DiffError::Cancelled);
    }
    std::fs::read_to_string(path).map_err(|error| workspace_read_error(path, error))
}

fn workspace_read_error(path: &Path, error: std::io::Error) -> DiffError {
    if error.kind() == std::io::ErrorKind::NotFound {
        DiffError::ContentNotFound(path.display().to_string())
    } else {
        DiffError::Failed(format!("{}: {error}", path.display()))
    }
}
