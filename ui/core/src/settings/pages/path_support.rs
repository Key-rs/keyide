//! 设置页目录路径校验公共 helper（实现位于平台中性层，UI/插件页复用同一入口）。

#![allow(dead_code)]

pub use keyide_platform::ui::settings::{
    DirectoryAccess, EnsureDirectoryError, check_directory, ensure_directory,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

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
