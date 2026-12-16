//! 配置目录解析：环境变量由调用方注入，解析本身是纯函数。

use std::ffi::OsString;
use std::path::PathBuf;

/// 读取当前进程的环境变量，解析配置根目录。
pub fn config_dir() -> PathBuf {
    // 闭包而不是 `std::env::var_os` 本身：那个函数对参数生命周期不是多态的，直接传进去过不了 HRTB。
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
    fn config_dir_matches_the_environment_driven_resolution() {
        assert_eq!(
            config_dir(),
            resolve_config_dir(|key| std::env::var_os(key))
        );
    }
}
