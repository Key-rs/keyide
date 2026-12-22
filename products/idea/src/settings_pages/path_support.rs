//! 设置页目录路径校验公共 helper（供 Shelf/目录映射等弹层复用）。
//!
//! 仅封装文件系统事实判断，错误文案由各页面按对应 IDEA bundle 映射；不读写配置、不创建
//! 文件，仅在 `ensure_directory` 确认目标不存在时调用 `create_dir_all`。

// 供后续 Shelf/目录映射等页面使用的公共校验能力。
#![allow(dead_code)]

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DirectoryAccess {
    Empty,
    Missing,
    Readable,
    ReadDenied,
    WriteDenied,
    NotDirectory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EnsureDirectoryError {
    Empty,
    NotDirectory,
    CreateFailed(String),
}

/// 检查目录；不存在返回 `Missing`（允许后续创建），存在则区分读/写权限与类型。
pub(super) fn check_directory(path: &Path) -> DirectoryAccess {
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
pub(super) fn ensure_directory(path: &Path) -> Result<(), EnsureDirectoryError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_access_and_creation_helpers_cover_missing_existing_and_errors() {
        assert_eq!(check_directory(Path::new("")), DirectoryAccess::Empty);
        let base = std::env::temp_dir().join(format!(
            "keyide-settings-path-support-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        let nested = base.join("nested").join("shelf");
        assert_eq!(check_directory(&nested), DirectoryAccess::Missing);
        assert_eq!(ensure_directory(&nested), Ok(()));
        assert_eq!(check_directory(&nested), DirectoryAccess::Readable);
        assert_eq!(ensure_directory(&nested), Ok(()));

        std::fs::write(base.join("file.txt"), b"x").unwrap();
        assert_eq!(
            check_directory(&base.join("file.txt")),
            DirectoryAccess::NotDirectory
        );
        assert_eq!(
            ensure_directory(&base.join("file.txt")),
            Err(EnsureDirectoryError::NotDirectory)
        );
        assert_eq!(
            ensure_directory(Path::new("")),
            Err(EnsureDirectoryError::Empty)
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
