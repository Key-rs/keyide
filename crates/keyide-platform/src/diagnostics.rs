//! 诊断包与错误边界（INF-P0.5c）。
//!
//! `DiagnosticBundle` 汇总应用/工程/插件状态、最近结构化日志与通知历史，可写成目录包；
//! `ErrorBoundary` 把异常/错误统一写入日志并按去重键发布通知，避免各处重复胶水。

use std::collections::BTreeMap;
use std::fmt;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::application::Application;
use crate::crash::{CrashReport, recent_crashes};
use crate::extensions::ExtensionRegistry;
use crate::logging::{LogLevel, LogRecord, LogService, now_ms};
use crate::notifications::{
    GENERAL_GROUP, Notification, NotificationGroup, NotificationGroupId, NotificationRecord,
    NotificationRequest, NotificationService, NotificationSeverity,
};

pub const DIAGNOSTIC_BUNDLE_SCHEMA_VERSION: u32 = 2;
const DIAGNOSTIC_LOG_TAIL: usize = 500;
const DIAGNOSTIC_RECENT_ERRORS: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticBundle {
    pub schema_version: u32,
    pub generated_at_ms: u64,
    pub metadata: BTreeMap<String, String>,
    pub state: Value,
    pub logs: Vec<LogRecord>,
    /// 最近错误/Warning 日志（按时间正序，最多 50 条），便于报告快速查看。
    #[serde(default)]
    pub recent_errors: Vec<LogRecord>,
    pub notifications: Vec<NotificationRecord>,
    pub notification_groups: Vec<NotificationGroup>,
    pub muted_groups: Vec<NotificationGroupId>,
    /// 配置目录 `crashes/` 中最近崩溃记录（最多 5 条）。
    #[serde(default)]
    pub crashes: Vec<CrashReport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticFiles {
    pub directory: PathBuf,
    pub report: PathBuf,
    pub logs: PathBuf,
    pub notifications: PathBuf,
}

#[derive(Debug)]
pub enum DiagnosticError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Serialize(serde_json::Error),
}

impl fmt::Display for DiagnosticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "写入诊断包失败 {}: {source}", path.display())
            }
            Self::Serialize(error) => write!(f, "序列化诊断包失败: {error}"),
        }
    }
}

impl std::error::Error for DiagnosticError {}

impl DiagnosticBundle {
    pub fn collect<I, K, V>(
        logs: &LogService,
        notifications: &NotificationService,
        metadata: I,
        state: Value,
    ) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let tail = logs.recent(DIAGNOSTIC_LOG_TAIL);
        let mut recent_errors: Vec<LogRecord> = tail
            .iter()
            .filter(|record| record.level >= LogLevel::Warn)
            .cloned()
            .collect();
        let skip = recent_errors.len().saturating_sub(DIAGNOSTIC_RECENT_ERRORS);
        recent_errors.drain(..skip);
        Self {
            schema_version: DIAGNOSTIC_BUNDLE_SCHEMA_VERSION,
            generated_at_ms: now_ms(),
            metadata: metadata
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
            state,
            logs: tail,
            recent_errors,
            notifications: notifications.history(),
            notification_groups: notifications.groups(),
            muted_groups: notifications.muted_groups(),
            crashes: Vec::new(),
        }
    }

    pub fn with_metadata_field(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }

    pub fn with_state_field(mut self, key: impl Into<String>, value: Value) -> Self {
        if !self.state.is_object() {
            self.state = json!({});
        }
        if let Some(object) = self.state.as_object_mut() {
            object.insert(key.into(), value);
        }
        self
    }

    pub fn with_crashes(mut self, crashes: Vec<CrashReport>) -> Self {
        self.crashes = crashes;
        self
    }

    /// 从 Application 收集日志、通知、工程与插件装载状态。
    pub fn from_application(application: &Application) -> Self {
        let projects: Vec<Value> = application
            .projects()
            .into_iter()
            .map(|project| {
                json!({
                    "id": project.id().to_string(),
                    "name": project.name(),
                    "root": project.root().map(|path| path.display().to_string()),
                    "tasks": project.tasks().tasks().len(),
                    "extensions": extension_diagnostics_json(project.extensions()),
                    "settings": settings_summary_json(project.settings_service()),
                })
            })
            .collect();
        let plugin_state = match application.plugin_report() {
            Some(report) => json!({
                "loaded": report.loaded.iter().map(|descriptor| json!({
                    "id": descriptor.id.0,
                    "name": descriptor.name,
                    "version": descriptor.version,
                })).collect::<Vec<_>>(),
                "disabled": report.disabled.iter().map(|disabled| json!({
                    "id": disabled.id.0,
                    "reason": format!("{:?}", disabled.reason),
                })).collect::<Vec<_>>(),
                "failures": report.failures.iter().map(|failure| json!({
                    "plugin": failure.plugin.0,
                    "message": failure.message,
                })).collect::<Vec<_>>(),
            }),
            None => Value::Null,
        };
        let state = json!({
            "projects": projects,
            "plugins": plugin_state,
            "extensions": extension_diagnostics_json(application.extensions()),
            "settings": settings_summary_json(application.settings_service()),
        });
        let metadata = [
            ("config_dir", application.config_dir().display().to_string()),
            ("project_count", application.projects().len().to_string()),
            ("os", std::env::consts::OS.to_string()),
            ("arch", std::env::consts::ARCH.to_string()),
            ("platform_version", env!("CARGO_PKG_VERSION").to_string()),
        ];
        let logs = application.logs();
        let notifications = application.notifications();
        let crashes = recent_crashes(&application.config_dir().join("crashes"), 5);
        Self::collect(&logs, &notifications, metadata, state).with_crashes(crashes)
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// 把诊断包写成目录：`report.json`（完整结构）、`logs.txt`、`notifications.txt`。
    pub fn write_to_dir(&self, directory: &Path) -> Result<DiagnosticFiles, DiagnosticError> {
        std::fs::create_dir_all(directory).map_err(|source| DiagnosticError::Io {
            path: directory.to_path_buf(),
            source,
        })?;
        let report = directory.join("report.json");
        let logs = directory.join("logs.txt");
        let notifications = directory.join("notifications.txt");
        let report_text = self.to_json().map_err(DiagnosticError::Serialize)?;
        write_file(&report, &report_text)?;

        let mut log_text = String::new();
        for record in &self.logs {
            log_text.push_str(&record.format_line());
            log_text.push('\n');
        }
        write_file(&logs, &log_text)?;

        let mut notification_text = String::new();
        for record in &self.notifications {
            let notification = &record.notification;
            notification_text.push_str(&format!(
                "{} [{}] {} | {} | {}{}\n",
                notification.id.value(),
                notification.severity.as_str(),
                notification.group,
                notification.title,
                notification.content,
                if record.dismissed { " | dismissed" } else { "" }
            ));
        }
        write_file(&notifications, &notification_text)?;
        Ok(DiagnosticFiles {
            directory: directory.to_path_buf(),
            report,
            logs,
            notifications,
        })
    }
}

fn write_file(path: &Path, contents: &str) -> Result<(), DiagnosticError> {
    std::fs::write(path, contents).map_err(|source| DiagnosticError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn extension_diagnostics_json(registry: &ExtensionRegistry) -> Value {
    Value::Array(
        registry
            .diagnostics()
            .into_iter()
            .map(|point| {
                json!({
                    "id": point.id,
                    "area": point.area.to_string(),
                    "type_name": point.type_name,
                    "contributions": point.contributions,
                })
            })
            .collect(),
    )
}

fn settings_summary_json(service: &crate::settings::SettingsService) -> Value {
    let mut settings = service.registered_settings();
    settings.sort_by(|left, right| left.key.cmp(&right.key));
    Value::Array(
        settings
            .into_iter()
            .map(|metadata| {
                let stored = service
                    .get_raw_in(&metadata.key, metadata.scope)
                    .ok()
                    .flatten()
                    .is_some();
                json!({
                    "key": metadata.key,
                    "owner": metadata.owner,
                    "scope": metadata.scope.to_string(),
                    "version": metadata.version,
                    "type_name": metadata.type_name,
                    "stored": stored,
                })
            })
            .collect(),
    )
}

impl Application {
    pub fn diagnostic_bundle(&self) -> DiagnosticBundle {
        DiagnosticBundle::from_application(self)
    }

    pub fn export_diagnostics(&self, directory: &Path) -> Result<DiagnosticFiles, DiagnosticError> {
        self.diagnostic_bundle().write_to_dir(directory)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorReport {
    pub component: String,
    pub operation: String,
    pub message: String,
    pub notification: Option<Notification>,
}

/// 错误边界：统一写结构化错误日志并按去重键发布错误通知；`catch` 额外捕获 panic。
#[derive(Clone)]
pub struct ErrorBoundary {
    logs: LogService,
    notifications: NotificationService,
    component: String,
    group: NotificationGroupId,
}

impl ErrorBoundary {
    pub fn new(
        logs: &LogService,
        notifications: &NotificationService,
        component: impl Into<String>,
    ) -> Self {
        Self {
            logs: logs.clone(),
            notifications: notifications.clone(),
            component: component.into(),
            group: NotificationGroupId::new(GENERAL_GROUP),
        }
    }

    pub fn with_group(mut self, group: impl Into<NotificationGroupId>) -> Self {
        self.group = group.into();
        self
    }

    pub fn component(&self) -> &str {
        &self.component
    }

    /// 记录一次错误并发布去重通知（同一组件+操作的连续错误在原通知上累加次数）。
    pub fn report<E: fmt::Display>(&self, operation: &str, error: E) -> ErrorReport {
        let message = error.to_string();
        let _ = self.logs.error_with_fields(
            "error_boundary",
            format!("{}: {} 失败", self.component, operation),
            [
                ("component", self.component.clone()),
                ("operation", operation.to_string()),
                ("error", message.clone()),
            ],
        );
        let request = NotificationRequest::new(
            self.group.clone(),
            format!("{} 出错", self.component),
            message.clone(),
        )
        .with_severity(NotificationSeverity::Error)
        .with_dedupe_key(format!("{}.{}", self.component, operation));
        let notification = match self.notifications.publish(request) {
            Ok(Some(notification)) => Some(notification),
            Ok(None) => None,
            Err(error) => {
                let _ = self.logs.error_with_fields(
                    "error_boundary",
                    "发布错误通知失败",
                    [
                        ("component", self.component.clone()),
                        ("operation", operation.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                None
            }
        };
        ErrorReport {
            component: self.component.clone(),
            operation: operation.to_string(),
            message,
            notification,
        }
    }

    /// 错误边界包裹同步执行：正常返回 `Ok`，panic 被捕获并转为 [`ErrorReport`]。
    pub fn catch<T>(
        &self,
        operation: &str,
        run: impl FnOnce() -> T,
    ) -> Result<T, Box<ErrorReport>> {
        std::panic::catch_unwind(AssertUnwindSafe(run))
            .map_err(|payload| Box::new(self.report(operation, panic_payload_message(payload))))
    }
}

fn panic_payload_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "未知 panic".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging::{LogField, LogLevel};
    use crate::notifications::NotificationAction;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "keyide-platform-diagnostics-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn diagnostic_bundle_collects_logs_notifications_and_writes_files() {
        let logs = LogService::new();
        let notifications = NotificationService::new();
        logs.set_min_level(LogLevel::Trace);
        let _ = logs.info("app", "启动完成");
        let notice = notifications
            .publish(
                NotificationRequest::new("build", "构建失败", "缺少编译器")
                    .with_severity(NotificationSeverity::Error)
                    .with_action(NotificationAction::new("retry", "重试")),
            )
            .unwrap()
            .unwrap();
        notifications.dismiss(notice.id);

        let bundle = DiagnosticBundle::collect(
            &logs,
            &notifications,
            [("app", "keyide"), ("version", "0.1.0")],
            json!({"project": "demo"}),
        );
        assert_eq!(bundle.schema_version, DIAGNOSTIC_BUNDLE_SCHEMA_VERSION);
        assert_eq!(
            bundle.metadata.get("app").map(String::as_str),
            Some("keyide")
        );
        assert_eq!(bundle.logs.len(), 1);
        assert_eq!(bundle.notifications.len(), 1);
        assert!(bundle.notifications[0].dismissed);
        assert_eq!(bundle.state["project"], "demo");

        let dir = temp_dir("write");
        let files = bundle.write_to_dir(&dir).expect("写诊断包");
        assert_eq!(files.report, dir.join("report.json"));
        let report_text = std::fs::read_to_string(&files.report).expect("读 report");
        let parsed: Value = serde_json::from_str(&report_text).expect("解析 report");
        assert_eq!(parsed["schema_version"], DIAGNOSTIC_BUNDLE_SCHEMA_VERSION);
        assert_eq!(parsed["logs"].as_array().unwrap().len(), 1);
        let log_text = std::fs::read_to_string(&files.logs).expect("读 logs");
        assert!(log_text.contains("启动完成"));
        let notice_text = std::fs::read_to_string(&files.notifications).expect("读通知");
        assert!(notice_text.contains("构建失败"));
        assert!(notice_text.contains("dismissed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn application_bundle_includes_project_and_plugin_state() {
        let root = temp_dir("app");
        std::fs::create_dir_all(&root).unwrap();
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开工程");
        assert!(project.root().is_some());
        let _ = app.logs().warn("test", "应用日志");
        let _ = app
            .notifications()
            .publish(NotificationRequest::new("run", "运行", "配置缺失"));
        let bundle = app.diagnostic_bundle();
        assert_eq!(
            bundle.metadata.get("config_dir").map(String::as_str),
            Some(root.join("config").to_string_lossy().as_ref())
        );
        assert_eq!(bundle.logs.len(), 1);
        assert_eq!(bundle.notifications.len(), 1);
        assert_eq!(bundle.state["projects"].as_array().unwrap().len(), 1);
        assert!(bundle.state["plugins"].is_null());
        let files = app
            .export_diagnostics(&root.join("diag"))
            .expect("导出诊断包");
        assert!(files.report.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn error_boundary_logs_notifies_and_dedupes() {
        let logs = LogService::new();
        let notifications = NotificationService::new();
        logs.set_min_level(LogLevel::Trace);
        let boundary = ErrorBoundary::new(&logs, &notifications, "构建导入")
            .with_group(crate::notifications::BUILD_GROUP);
        let first = boundary.report("tool.configure", "未找到 builder");
        let second = boundary.report("tool.configure", "仍未找到 builder");
        let third = boundary.report("tool.parse", "语法错误");
        assert_eq!(first.component, "构建导入");
        assert_eq!(
            first.notification.as_ref().unwrap().id,
            second.notification.as_ref().unwrap().id
        );
        assert_eq!(second.notification.as_ref().unwrap().occurrences, 2);
        assert_ne!(
            first.notification.as_ref().unwrap().id,
            third.notification.as_ref().unwrap().id
        );
        assert_eq!(notifications.active().len(), 2);
        assert!(
            notifications
                .active()
                .iter()
                .all(|n| n.severity == NotificationSeverity::Error)
        );
        let history = logs.history();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].level, LogLevel::Error);
        assert!(
            history[0]
                .fields
                .iter()
                .any(|field| field == &LogField::new("error", "未找到 builder"))
        );

        let caught = boundary.catch("parse", || -> u32 { panic!("解析器崩溃") });
        let report = caught.expect_err("panic 应被边界捕获");
        assert_eq!(report.operation, "parse");
        assert!(report.message.contains("解析器崩溃"));
        assert!(notifications.history().iter().any(|record| {
            record.notification.content.contains("解析器崩溃")
                && record.notification.title == "构建导入 出错"
        }));
        let ok = boundary.catch("ok", || 42);
        assert_eq!(ok, Ok(42));
    }

    #[test]
    fn application_services_can_be_replaced_in_tests() {
        let root = temp_dir("replace");
        let app = Application::new(&root);
        let sink = std::sync::Arc::new(crate::logging::MemoryLogSink::new());
        let logs = LogService::with_sink(sink.clone());
        logs.set_min_level(LogLevel::Trace);
        app.services().register(logs);
        app.services()
            .register(NotificationService::with_history_limit(1));
        assert_eq!(app.notifications().history_limit(), 1);
        let _ = app.logs().info("test", "替换后的日志");
        assert_eq!(sink.records().len(), 1);
        app.notifications()
            .publish(NotificationRequest::new("general", "一", "第一条"))
            .unwrap();
        app.notifications()
            .publish(NotificationRequest::new("general", "二", "第二条"))
            .unwrap();
        assert_eq!(app.notifications().history().len(), 1);
    }
}
