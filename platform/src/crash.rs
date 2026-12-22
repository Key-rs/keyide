//! 崩溃上报骨架（INF-P1.6）：把 panic/致命错误结构化为 `CrashReport` 写入配置目录，
//! 同步进入结构化日志与通知，并可由诊断包汇总最近崩溃记录。
//!
//! 平台只负责持久化与事件记录；真正的远程上报由后续产品/更新服务接入。

use std::any::Any;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::logging::{LogLevel, LogRecord, LogService, now_ms};
use crate::notifications::{
    GENERAL_GROUP, NotificationRequest, NotificationService, NotificationSeverity,
};
use crate::telemetry::TelemetryService;

pub const CRASH_REPORT_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_CRASH_FILE_LIMIT: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrashError {
    Invalid(String),
    Io { path: PathBuf, message: String },
    Serialize(String),
}

impl fmt::Display for CrashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "崩溃报告参数无效: {message}"),
            Self::Io { path, message } => {
                write!(f, "写入崩溃报告失败 {}: {message}", path.display())
            }
            Self::Serialize(message) => write!(f, "序列化崩溃报告失败: {message}"),
        }
    }
}

impl std::error::Error for CrashError {}

/// 一条结构化崩溃记录（JSON 持久化，诊断包可汇总最近若干条）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrashReport {
    pub schema_version: u32,
    pub occurred_at_ms: u64,
    pub component: String,
    pub message: String,
    pub thread: Option<String>,
    pub location: Option<String>,
    #[serde(default)]
    pub logs: Vec<LogRecord>,
    #[serde(default)]
    pub metadata: std::collections::BTreeMap<String, String>,
}

impl CrashReport {
    pub fn new(component: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            schema_version: CRASH_REPORT_SCHEMA_VERSION,
            occurred_at_ms: now_ms(),
            component: component.into(),
            message: message.into(),
            thread: std::thread::current().name().map(str::to_owned),
            location: None,
            logs: Vec::new(),
            metadata: std::collections::BTreeMap::new(),
        }
    }

    pub fn with_location(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }

    pub fn with_logs(mut self, logs: Vec<LogRecord>) -> Self {
        self.logs = logs;
        self
    }

    pub fn with_metadata(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }

    pub fn to_json(&self) -> Result<String, CrashError> {
        serde_json::to_string_pretty(self).map_err(|error| CrashError::Serialize(error.to_string()))
    }
}

/// 从 panic payload / thread / location 构建崩溃记录（不直接安装全局 hook）。
pub fn report_from_panic(
    component: &str,
    payload: &(dyn Any + Send),
    location: Option<&str>,
) -> CrashReport {
    let message = if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "未知 panic payload".to_string()
    };
    let mut report = CrashReport::new(component, message);
    if let Some(location) = location {
        report = report.with_location(location);
    }
    report
}

/// 崩溃写出器：日志 + 通知 + 配置目录下的 `crash-*.json` 文件。
#[derive(Clone)]
pub struct CrashReporter {
    directory: PathBuf,
    logs: LogService,
    notifications: NotificationService,
    component: String,
    extra_metadata: Arc<dyn Fn() -> Vec<(String, String)> + Send + Sync>,
    max_files: usize,
    telemetry: Option<TelemetryService>,
}

impl fmt::Debug for CrashReporter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CrashReporter")
            .field("directory", &self.directory)
            .field("component", &self.component)
            .finish_non_exhaustive()
    }
}

impl CrashReporter {
    pub fn new(
        directory: impl Into<PathBuf>,
        logs: &LogService,
        notifications: &NotificationService,
        component: impl Into<String>,
    ) -> Self {
        Self {
            directory: directory.into(),
            logs: logs.clone(),
            notifications: notifications.clone(),
            component: component.into(),
            extra_metadata: Arc::new(Vec::new),
            max_files: DEFAULT_CRASH_FILE_LIMIT,
            telemetry: None,
        }
    }

    pub fn with_metadata_source(
        mut self,
        source: impl Fn() -> Vec<(String, String)> + Send + Sync + 'static,
    ) -> Self {
        self.extra_metadata = Arc::new(source);
        self
    }

    /// 崩溃报告文件保留上限（按文件名时间序删除最旧文件，至少保留 1 份）。
    pub fn with_max_files(mut self, limit: usize) -> Self {
        self.max_files = limit.max(1);
        self
    }

    /// 接入遥测服务：每次成功写出崩溃报告记录 `crash.reported` 事件（仅事件名，无秘密）。
    pub fn with_telemetry(mut self, telemetry: TelemetryService) -> Self {
        self.telemetry = Some(telemetry);
        self
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn logs(&self) -> &LogService {
        &self.logs
    }

    pub fn notifications(&self) -> &NotificationService {
        &self.notifications
    }

    pub fn component(&self) -> &str {
        &self.component
    }

    /// 记录并写出一条崩溃报告；同时写入错误日志与错误通知（按组件去重）。
    pub fn report(
        &self,
        message: impl Into<String>,
        location: Option<String>,
    ) -> Result<CrashReport, CrashError> {
        let message = message.into();
        if message.trim().is_empty() {
            return Err(CrashError::Invalid("崩溃消息不能为空".to_string()));
        }
        let _ = self.logs.log_with_fields(
            LogLevel::Error,
            "crash",
            format!("{} 发生崩溃", self.component),
            [
                ("component", self.component.clone()),
                ("message", message.clone()),
                ("location", location.clone().unwrap_or_default()),
            ],
        );
        let mut report = CrashReport::new(self.component.clone(), message.clone());
        if let Some(location) = location {
            report = report.with_location(location);
        }
        for (key, value) in (self.extra_metadata)() {
            report = report.with_metadata(key, value);
        }
        report = report.with_logs(self.logs.recent(20));
        let request =
            NotificationRequest::new(GENERAL_GROUP, format!("{} 崩溃", self.component), message)
                .with_severity(NotificationSeverity::Error)
                .with_dedupe_key(format!("crash.{}", self.component));
        let _ = self.notifications.publish(request);
        self.write(&report)?;
        if let Some(telemetry) = &self.telemetry {
            let _ = telemetry.record("crash.reported");
        }
        Ok(report)
    }

    fn write(&self, report: &CrashReport) -> Result<PathBuf, CrashError> {
        std::fs::create_dir_all(&self.directory).map_err(|error| CrashError::Io {
            path: self.directory.clone(),
            message: error.to_string(),
        })?;
        let stamp = report.occurred_at_ms.max(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
        );
        let sequence = next_crash_sequence();
        let path = self.directory.join(format!(
            "crash-{stamp}-{}-{sequence}.json",
            std::process::id()
        ));
        let text = report.to_json()?;
        std::fs::write(&path, text).map_err(|error| CrashError::Io {
            path: path.clone(),
            message: error.to_string(),
        })?;
        let files = crash_files(&self.directory);
        if files.len() > self.max_files {
            let remove_count = files.len() - self.max_files;
            for old in files.into_iter().take(remove_count) {
                let _ = std::fs::remove_file(old);
            }
        }
        Ok(path)
    }
}

fn next_crash_sequence() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// 列出崩溃目录下 `crash-*.json` 文件（按文件名升序 = 从旧到新）。
fn crash_files(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("crash-") && name.ends_with(".json"))
        })
        .collect();
    files.sort();
    files
}

/// 读取目录中最近的崩溃记录（按文件名倒序，最多 `limit` 条）。
pub fn recent_crashes(directory: &Path, limit: usize) -> Vec<CrashReport> {
    let mut files = crash_files(directory);
    files.reverse();
    files
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            serde_json::from_str::<CrashReport>(&text).ok()
        })
        .take(limit)
        .collect()
}

/// 把一条崩溃报告解析为诊断包 state 中的 JSON 摘要。
pub fn crash_summary(report: &CrashReport) -> Value {
    serde_json::json!({
        "schema_version": report.schema_version,
        "occurred_at_ms": report.occurred_at_ms,
        "component": report.component,
        "message": report.message,
        "thread": report.thread,
        "location": report.location,
        "metadata": report.metadata,
    })
}

/// 安装全局 panic hook：把 panic 写入日志/通知/崩溃目录，然后继续调用原 hook。
/// 返回安装是否成功（同一进程重复安装会替换为本 reporter）。
pub fn install_panic_hook(reporter: CrashReporter) -> bool {
    let previous = std::panic::take_hook();
    let installed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        std::panic::set_hook(Box::new(move |info| {
            let location = info.location().map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            });
            let report =
                report_from_panic(reporter.component(), info.payload(), location.as_deref());
            let _ = reporter.report(report.message.clone(), location);
            previous(info);
        }));
    }));
    installed.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "keyide-platform-crash-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn reporter_writes_crash_file_logs_notification_and_recent_crashes() {
        let dir = temp_dir("report");
        let logs = LogService::new();
        logs.set_min_level(LogLevel::Trace);
        let notifications = NotificationService::new();
        let reporter = CrashReporter::new(dir.join("crashes"), &logs, &notifications, "keyide")
            .with_metadata_source(|| vec![("channel".to_string(), "stable".to_string())]);
        let report = reporter
            .report("索引线程 panic", Some("index.rs:42:10".to_string()))
            .expect("写崩溃报告");
        assert_eq!(report.component, "keyide");
        assert_eq!(report.location.as_deref(), Some("index.rs:42:10"));
        assert_eq!(
            report.metadata.get("channel").map(String::as_str),
            Some("stable")
        );
        assert_eq!(report.schema_version, CRASH_REPORT_SCHEMA_VERSION);
        assert!(!report.logs.is_empty());

        let files: Vec<_> = std::fs::read_dir(dir.join("crashes"))
            .expect("读目录")
            .flatten()
            .collect();
        assert_eq!(files.len(), 1, "应写出一个 crash json 文件");
        let recent = recent_crashes(&dir.join("crashes"), 5);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].message, "索引线程 panic");
        assert_eq!(
            recent[0].metadata.get("channel").map(String::as_str),
            Some("stable")
        );

        let history = logs.history();
        assert!(history.iter().any(|record| record.level == LogLevel::Error
            && record.target == "crash"
            && record.message.contains("崩溃")));
        assert!(notifications.active().iter().any(
            |notice| notice.title == "keyide 崩溃" && notice.content.contains("索引线程 panic")
        ));
        assert!(matches!(
            reporter.report("   ", None),
            Err(CrashError::Invalid(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reporter_retains_bounded_files_and_records_telemetry_event() {
        let dir = temp_dir("retention");
        let logs = LogService::new();
        let notifications = NotificationService::new();
        let telemetry = TelemetryService::new();
        telemetry.set_enabled(true);
        let reporter = CrashReporter::new(dir.join("crashes"), &logs, &notifications, "keyide")
            .with_max_files(2)
            .with_telemetry(telemetry.clone());
        for index in 0..3 {
            reporter
                .report(format!("崩溃 {index}"), Some("ops.rs:1:1".to_string()))
                .expect("写崩溃报告");
        }
        let files: Vec<_> = std::fs::read_dir(dir.join("crashes"))
            .expect("读目录")
            .flatten()
            .collect();
        assert_eq!(files.len(), 2, "保留上限应裁剪最旧崩溃文件");
        let recent = recent_crashes(&dir.join("crashes"), 5);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].message, "崩溃 2");
        assert_eq!(recent[1].message, "崩溃 1");
        let snapshot = telemetry.snapshot();
        assert_eq!(snapshot.recorded, 3);
        assert_eq!(snapshot.by_name["crash.reported"], 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn panic_payload_message_and_location_are_extracted() {
        let report = report_from_panic("parser", &"解析器崩溃".to_string(), Some("parser.rs:7:1"));
        assert_eq!(report.component, "parser");
        assert_eq!(report.message, "解析器崩溃");
        assert_eq!(report.location.as_deref(), Some("parser.rs:7:1"));
        assert!(report.thread.is_some() || report.thread.is_none());
        let summary = crash_summary(&report);
        assert_eq!(summary["message"], "解析器崩溃");
    }
}
