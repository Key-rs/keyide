//! 平台通用 Diff 内容来源：通过已贡献的 `VcsProvider` 读取指定修订的文件内容。
//!
//! 属于通用能力（不认识具体 VCS 进程）；产品静态插件通过 `DiffContentSource` 契约复用。

use std::sync::Arc;

use crate::diff::service::{DiffContentRequest, DiffContentSource, DiffError};
use crate::tasks::CancelToken;
use crate::vcs::{VcsError, VcsProvider};

/// 版本库指定修订的文件内容：依次尝试可处理工程的 `VcsProvider::file_content`。
pub struct VcsRevisionContentSource {
    providers: Vec<Arc<dyn VcsProvider>>,
}

impl VcsRevisionContentSource {
    pub fn new(providers: Vec<Arc<dyn VcsProvider>>) -> Self {
        Self { providers }
    }

    fn read_revision<T>(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
        read: impl Fn(&dyn VcsProvider, &str) -> Result<T, VcsError>,
    ) -> Result<T, DiffError> {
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
            match read(provider.as_ref(), revision) {
                Ok(content) => return Ok(content),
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

impl DiffContentSource for VcsRevisionContentSource {
    fn id(&self) -> &'static str {
        crate::diff::service::VCS_REVISION_CONTENT_SOURCE
    }

    fn display_name(&self) -> &'static str {
        "版本库修订"
    }

    fn read(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<String, DiffError> {
        self.read_revision(request, cancel, |provider, revision| {
            provider.file_content(&request.root, &request.path, revision, cancel)
        })
    }

    fn read_bytes(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, DiffError> {
        self.read_revision(request, cancel, |provider, revision| {
            provider.file_content_bytes(&request.root, &request.path, revision, cancel)
        })
    }
}
