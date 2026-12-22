//! 设置页目录/文件事实检查（平台中性 helper，供 UI 页面与插件页复用）。

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryAccess {
    Empty,
    Missing,
    Readable,
    ReadDenied,
    WriteDenied,
    NotDirectory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnsureDirectoryError {
    Empty,
    NotDirectory,
    CreateFailed(String),
}

/// 检查目录；不存在返回 `Missing`（允许后续创建），存在则区分读/写权限与类型。
pub fn check_directory(path: &Path) -> DirectoryAccess {
    if path.as_os_str().is_empty() {
        return DirectoryAccess::Empty;
    }
    if !path.exists() {
        return DirectoryAccess::Missing;
    }
    if !path.is_dir() {
        return DirectoryAccess::NotDirectory;
    }
    if std::fs::read_dir(path).is_err() {
        return DirectoryAccess::ReadDenied;
    }
    if std::fs::metadata(path)
        .map(|metadata| metadata.permissions().readonly())
        .unwrap_or(false)
    {
        return DirectoryAccess::WriteDenied;
    }
    DirectoryAccess::Readable
}

/// 确保目录存在（不存在则递归创建），返回规范化前原路径校验结果。
pub fn ensure_directory(path: &Path) -> Result<(), EnsureDirectoryError> {
    if path.as_os_str().is_empty() {
        return Err(EnsureDirectoryError::Empty);
    }
    if path.exists() {
        return if path.is_dir() {
            Ok(())
        } else {
            Err(EnsureDirectoryError::NotDirectory)
        };
    }
    std::fs::create_dir_all(path)
        .map_err(|error| EnsureDirectoryError::CreateFailed(error.to_string()))
}

/// 文件事实大小（仅普通文件返回 `Some`）。
pub fn file_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
}
