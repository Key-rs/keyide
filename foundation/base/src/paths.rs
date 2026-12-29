//! 配置目录解析：环境变量由调用方注入，解析本身是纯函数。

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// 仅识别安装器标记过的目录，不会把 Cargo 产物或某个工作目录误当作安装。
pub fn install_root_for_exe(exe: &Path) -> Option<&Path> {
    let bin = exe.parent()?;
    if !bin.file_name()?.eq_ignore_ascii_case("bin") || !bin.join("keyide.install").is_file() {
        return None;
    }
    bin.parent()
}

pub fn install_root() -> Option<PathBuf> {
    install_root_for_exe(&std::env::current_exe().ok()?).map(Path::to_path_buf)
}

/// 显式覆盖用于开发和隔离测试；发行版默认只写安装目录内的 data。
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("KEYIDE_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(root) = install_root() {
        return root.join("data");
    }
    resolve_config_dir(|key| std::env::var_os(key))
}

/// 路径解析成纯函数，环境变量由调用方注入，测试里就能覆盖全部缺失分支。
///
/// 优先级：显式指定 > 系统配置目录 > 当前目录下的相对路径。最后一级是降级，
/// 走到那里说明宿主环境异常，但配置只有几 KB，不值得为此拒绝启动。
pub fn resolve_config_dir(var: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    if let Some(dir) = var("KEYIDE_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    if let Some(appdata) = var("APPDATA") {
        return PathBuf::from(appdata).join("keyide");
    }
    #[cfg(not(windows))]
    if let Some(xdg) = var("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("keyide");
    }
    #[cfg(not(windows))]
    if let Some(home) = var("HOME") {
        return PathBuf::from(home).join(".config").join("keyide");
    }
    PathBuf::from(".keyide")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explicit_directory_beats_the_system_one() {
        let dir = resolve_config_dir(|key| match key {
            "KEYIDE_CONFIG_DIR" => Some(OsString::from(r"D:\custom")),
            "APPDATA" => Some(OsString::from(r"C:\Users\me\AppData\Roaming")),
            "XDG_CONFIG_HOME" => Some(OsString::from("/home/me/.config")),
            "HOME" => Some(OsString::from("/home/me")),
            _ => None,
        });
        assert_eq!(dir, PathBuf::from(r"D:\custom"));
    }

    #[cfg(windows)]
    #[test]
    fn appdata_selects_the_keyide_subdirectory() {
        let dir = resolve_config_dir(|key| match key {
            "APPDATA" => Some(OsString::from(r"C:\Users\me\AppData\Roaming")),
            _ => None,
        });
        assert_eq!(
            dir,
            PathBuf::from(r"C:\Users\me\AppData\Roaming").join("keyide")
        );
    }

    #[cfg(windows)]
    #[test]
    fn appdata_beats_xdg_and_home_on_windows() {
        let dir = resolve_config_dir(|key| match key {
            "APPDATA" => Some(OsString::from(r"C:\Users\me\AppData\Roaming")),
            "XDG_CONFIG_HOME" => Some(OsString::from(r"C:\xdg")),
            "HOME" => Some(OsString::from(r"C:\home\me")),
            _ => None,
        });
        assert_eq!(
            dir,
            PathBuf::from(r"C:\Users\me\AppData\Roaming").join("keyide")
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_falls_back_when_appdata_is_missing_even_if_xdg_or_home_is_set() {
        let dir = resolve_config_dir(|key| match key {
            "XDG_CONFIG_HOME" => Some(OsString::from(r"C:\xdg")),
            "HOME" => Some(OsString::from(r"C:\home\me")),
            _ => None,
        });
        assert_eq!(dir, PathBuf::from(".keyide"));
    }

    #[cfg(not(windows))]
    #[test]
    fn xdg_config_home_beats_home() {
        let dir = resolve_config_dir(|key| match key {
            "XDG_CONFIG_HOME" => Some(OsString::from("/home/me/.config")),
            "HOME" => Some(OsString::from("/home/me")),
            _ => None,
        });
        assert_eq!(dir, PathBuf::from("/home/me/.config").join("keyide"));
    }

    #[cfg(not(windows))]
    #[test]
    fn home_falls_back_to_dot_config_keyide() {
        let dir = resolve_config_dir(|key| match key {
            "HOME" => Some(OsString::from("/home/me")),
            _ => None,
        });
        assert_eq!(
            dir,
            PathBuf::from("/home/me").join(".config").join("keyide")
        );
    }

    #[test]
    fn a_missing_host_directory_still_yields_a_writable_relative_path() {
        assert_eq!(resolve_config_dir(|_| None), PathBuf::from(".keyide"));
    }

    #[test]
    fn unmarked_executable_does_not_claim_an_installation() {
        assert_eq!(
            install_root_for_exe(Path::new("target/bin/keyide.exe")),
            None
        );
    }

    #[test]
    fn marked_bin_directory_resolves_its_parent_as_the_install_root() {
        let root =
            std::env::temp_dir().join(format!("keyide-install-root-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("keyide.install"), "").unwrap();
        assert_eq!(
            install_root_for_exe(&bin.join("KeyIDE.exe")),
            Some(root.as_path())
        );
        assert_eq!(install_root_for_exe(&root.join("KeyIDE.exe")), None);

        let not_bin = root.join("other");
        std::fs::create_dir_all(&not_bin).unwrap();
        std::fs::write(not_bin.join("keyide.install"), "").unwrap();
        assert_eq!(install_root_for_exe(&not_bin.join("KeyIDE.exe")), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn config_dir_matches_the_environment_driven_resolution() {
        assert_eq!(
            config_dir(),
            resolve_config_dir(|key| std::env::var_os(key))
        );
    }
}
