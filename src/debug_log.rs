//! 轻量诊断日志：设置环境变量 `KEYIDE_DEBUG=1` 后，把工具窗口点击、显隐、焦点与
//! 布局变化写到 stderr，并追加到 `<config>/debug.log`（`KEYIDE_DEBUG_LOG` 可覆盖路径）。
//! 未开启时零输出、不建文件；不依赖日志 crate，供交互问题复现时留痕。

use std::ffi::OsString;
use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn enabled() -> bool {
    match std::env::var_os("KEYIDE_DEBUG") {
        None => false,
        Some(value) => !value.is_empty() && value != "0",
    }
}

fn resolve_log_path(config_dir: PathBuf, override_path: Option<OsString>) -> PathBuf {
    match override_path.filter(|value| !value.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => config_dir.join("debug.log"),
    }
}

pub fn log_path() -> PathBuf {
    resolve_log_path(
        keyide_platform::paths::config_dir(),
        std::env::var_os("KEYIDE_DEBUG_LOG"),
    )
}

fn timestamp_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

pub fn log(args: fmt::Arguments<'_>) {
    if !enabled() {
        return;
    }
    let line = format!("{} [keyide] {args}", timestamp_ms());
    eprintln!("{line}");
    append_line(&log_path(), &line);
}

fn append_line(path: &Path, line: &str) {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        eprintln!("keyide: 创建调试日志目录失败 ({}): {err}", parent.display());
        return;
    }
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        Ok(mut file) => {
            if let Err(err) = writeln!(file, "{line}") {
                eprintln!("keyide: 写调试日志失败 ({}): {err}", path.display());
            }
        }
        Err(err) => eprintln!("keyide: 打开调试日志失败 ({}): {err}", path.display()),
    }
}

/// 进程启动时记录一次日志落点，便于用户直接找到文件。
pub fn startup() {
    if enabled() {
        log(format_args!(
            "start pid={} config={} log={}",
            std::process::id(),
            keyide_platform::paths::config_dir().display(),
            log_path().display()
        ));
    }
}

#[macro_export]
macro_rules! debug_log {
    ($($arg:tt)*) => {
        $crate::debug_log::log(format_args!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_path_defaults_to_config_dir_and_honors_override() {
        assert_eq!(
            resolve_log_path(PathBuf::from(r"D:\cfg"), None),
            PathBuf::from(r"D:\cfg").join("debug.log")
        );
        assert_eq!(
            resolve_log_path(
                PathBuf::from(r"D:\cfg"),
                Some(OsString::from(r"D:\logs\custom.log"))
            ),
            PathBuf::from(r"D:\logs\custom.log")
        );
    }
}
