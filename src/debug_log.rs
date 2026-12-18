//! 产品诊断日志适配层（INF-P0.5c）：把 `debug_log!` 与错误报告接入平台统一 `LogService`。
//!
//! `KEYIDE_DEBUG=1` 时记录全部级别到 stderr 并追加 `<config>/debug.log`（`KEYIDE_DEBUG_LOG`
//! 可覆盖路径）；未开启时仅 Warn/Error 输出到 stderr，保持原有零诊断噪音行为。

use std::cell::RefCell;
use std::ffi::OsString;
use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

use keyide_platform::logging::{LogLevel, LogRecord, LogService, LogSink};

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

fn format_debug_line(record: &LogRecord) -> String {
    let mut line = format!(
        "{} [keyide] {} (level={} target={})",
        record.timestamp_ms,
        record.message,
        record.level.as_str(),
        record.target
    );
    if !record.spans.is_empty() {
        line.push_str(" spans=");
        for (index, span) in record.spans.iter().enumerate() {
            if index > 0 {
                line.push_str(" > ");
            }
            line.push_str(&span.name);
            for field in &span.fields {
                line.push(' ');
                line.push_str(&field.key);
                line.push('=');
                line.push_str(&field.value);
            }
        }
    }
    for field in &record.fields {
        line.push(' ');
        line.push_str(&field.key);
        line.push('=');
        line.push_str(&field.value);
    }
    line
}

struct DebugLogSink;

impl LogSink for DebugLogSink {
    fn write(&self, record: &LogRecord) {
        let debug_enabled = enabled();
        if !debug_enabled && record.level < LogLevel::Warn {
            return;
        }
        let line = format_debug_line(record);
        if debug_enabled || record.level >= LogLevel::Warn {
            eprintln!("{line}");
        }
        if debug_enabled {
            append_line(&log_path(), &line);
        }
    }
}

static ACTIVE: RwLock<Option<LogService>> = RwLock::new(None);

thread_local! {
    // 测试/多实例并行时，当前线程的 bootstrap 安装的日志服务优先于进程级最近安装值。
    static THREAD_ACTIVE: RefCell<Option<LogService>> = const { RefCell::new(None) };
}

fn fallback_logger() -> LogService {
    static FALLBACK: OnceLock<LogService> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            let logs = LogService::new();
            logs.set_sink(Arc::new(DebugLogSink));
            logs.set_min_level(if enabled() {
                LogLevel::Trace
            } else {
                LogLevel::Info
            });
            logs
        })
        .clone()
}

/// 由应用启动时安装当前 `LogService`：统一日志服务接管 `debug_log!` 与错误报告。
pub fn install(logs: LogService) {
    logs.set_sink(Arc::new(DebugLogSink));
    logs.set_min_level(if enabled() {
        LogLevel::Trace
    } else {
        LogLevel::Info
    });
    THREAD_ACTIVE.with(|active| {
        *active.borrow_mut() = Some(logs.clone());
    });
    if let Ok(mut active) = ACTIVE.write() {
        *active = Some(logs);
    }
}

#[cfg(not(test))]
fn global_active() -> Option<LogService> {
    ACTIVE.read().ok().and_then(|active| active.clone())
}

#[cfg(test)]
fn global_active() -> Option<LogService> {
    None
}

fn current() -> LogService {
    THREAD_ACTIVE
        .with(|active| active.borrow().clone())
        .or_else(global_active)
        .unwrap_or_else(fallback_logger)
}

/// 旧的诊断追踪入口：仅在 `KEYIDE_DEBUG` 开启时写 Debug 日志。
pub fn log(args: fmt::Arguments<'_>) {
    if !enabled() {
        return;
    }
    let _ = current().debug("keyide", args.to_string());
}

pub fn info(message: impl Into<String>) {
    let _ = current().info("keyide", message);
}

pub fn warn(message: impl Into<String>) {
    let _ = current().warn("keyide", message);
}

pub fn error(message: impl Into<String>) {
    let _ = current().error("keyide", message);
}

pub fn warn_with_fields<I, K, V>(message: impl Into<String>, fields: I)
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Into<String>,
{
    let _ = current().warn_with_fields("keyide", message, fields);
}

pub fn error_with_fields<I, K, V>(message: impl Into<String>, fields: I)
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Into<String>,
{
    let _ = current().error_with_fields("keyide", message, fields);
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
    use keyide_platform::logging::{LogField, LogLevel, LogSpanContext};
    use keyide_platform::notifications::NotificationRequest;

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

    #[test]
    fn debug_line_formats_structured_fields_and_span_context() {
        let record = LogRecord {
            timestamp_ms: 42,
            level: LogLevel::Error,
            target: "keyide".into(),
            message: "构建失败".into(),
            fields: vec![LogField::new("component", "cmake")],
            spans: vec![LogSpanContext {
                name: "build".into(),
                fields: vec![LogField::new("project", "demo")],
            }],
        };
        let line = format_debug_line(&record);
        assert!(line.starts_with("42 [keyide] 构建失败"));
        assert!(line.contains("level=error target=keyide"));
        assert!(line.contains("spans=build project=demo"));
        assert!(line.contains("component=cmake"));
    }

    #[test]
    fn debug_log_feeds_unified_service_and_diagnostic_bundle() {
        let root =
            std::env::temp_dir().join(format!("keyide-debug-log-unified-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = keyide_platform::Application::new(root.join("config"));
        let logs = (*app.logs()).clone();
        logs.set_min_level(LogLevel::Trace);
        install(logs);
        error_with_fields("诊断导出失败", [("component", "test")]);
        let history = app.logs().history();
        assert!(
            history.iter().any(|record| record.level == LogLevel::Error
                && record.message == "诊断导出失败"
                && record
                    .fields
                    .iter()
                    .any(|field| field.key == "component" && field.value == "test")),
            "debug_log 应写入统一 LogService: {history:?}"
        );
        let _ = app.notifications().publish(NotificationRequest::new(
            "general",
            "测试通知",
            "诊断包应包含此通知",
        ));
        let files = app
            .export_diagnostics(&root.join("diag"))
            .expect("导出诊断包");
        let report: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&files.report).expect("读报告"))
                .expect("解析报告");
        assert!(
            report["logs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|record| { record["message"].as_str() == Some("诊断导出失败") })
        );
        assert!(
            report["notifications"]
                .as_array()
                .unwrap()
                .iter()
                .any(|record| { record["notification"]["title"].as_str() == Some("测试通知") })
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
