//! 结构化日志与轻量 tracing（INF-P0.5c）。
//!
//! `LogService` 记录时间戳/级别/目标/字段/活动 span 上下文，并保留有界历史用于诊断包；
//! 输出端抽象为 [`LogSink`]，默认不输出，产品可替换为 stderr/文件 sink，测试可替换为
//! [`MemoryLogSink`]。日志调用可来自任意线程，span 上下文按线程隔离。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const DEFAULT_HISTORY_LIMIT: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogField {
    pub key: String,
    pub value: String,
}

impl LogField {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogSpanContext {
    pub name: String,
    pub fields: Vec<LogField>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogRecord {
    pub timestamp_ms: u64,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
    pub fields: Vec<LogField>,
    pub spans: Vec<LogSpanContext>,
}

impl LogRecord {
    /// 单行结构化文本：时间戳、级别、目标、消息、活动 span 与字段。
    pub fn format_line(&self) -> String {
        let mut line = format!(
            "{} [{}] {}: {}",
            self.timestamp_ms,
            self.level.as_str().to_ascii_uppercase(),
            self.target,
            self.message
        );
        if !self.spans.is_empty() {
            line.push_str(" spans=");
            for (index, span) in self.spans.iter().enumerate() {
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
        for field in &self.fields {
            line.push(' ');
            line.push_str(&field.key);
            line.push('=');
            line.push_str(&field.value);
        }
        line
    }
}

/// 日志输出端；测试可替换为内存 sink，产品可写 stderr/文件。
pub trait LogSink: Send + Sync {
    fn write(&self, record: &LogRecord);
    fn flush(&self) {}
}

#[derive(Default)]
pub struct NullLogSink;

impl LogSink for NullLogSink {
    fn write(&self, _record: &LogRecord) {}
}

/// 内存日志 sink；测试/诊断替换用。
#[derive(Default)]
pub struct MemoryLogSink {
    records: Mutex<Vec<LogRecord>>,
}

impl MemoryLogSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn records(&self) -> Vec<LogRecord> {
        self.records
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub fn clear(&self) {
        self.records
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
    }

    pub fn len(&self) -> usize {
        self.records
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl LogSink for MemoryLogSink {
    fn write(&self, record: &LogRecord) {
        self.records
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(record.clone());
    }
}

struct LogState {
    sink: Arc<dyn LogSink>,
    min_level: LogLevel,
    history: VecDeque<LogRecord>,
    history_limit: usize,
}

struct LogInner {
    id: u64,
    state: Mutex<LogState>,
}

/// Application 级结构化日志服务；克隆共享同一状态与输出端。
#[derive(Clone)]
pub struct LogService {
    inner: Arc<LogInner>,
}

impl fmt::Debug for LogService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogService")
            .field("min_level", &self.min_level())
            .field("history", &self.history().len())
            .finish()
    }
}

impl Default for LogService {
    fn default() -> Self {
        Self::new()
    }
}

impl LogService {
    pub fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            inner: Arc::new(LogInner {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                state: Mutex::new(LogState {
                    sink: Arc::new(NullLogSink),
                    min_level: LogLevel::Trace,
                    history: VecDeque::new(),
                    history_limit: DEFAULT_HISTORY_LIMIT,
                }),
            }),
        }
    }

    pub fn with_sink(sink: Arc<dyn LogSink>) -> Self {
        let service = Self::new();
        service.set_sink(sink);
        service
    }

    fn lock(&self) -> MutexGuard<'_, LogState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// 替换输出端（测试替身/产品文件 sink 都走这里）。
    pub fn set_sink(&self, sink: Arc<dyn LogSink>) {
        self.lock().sink = sink;
    }

    pub fn sink(&self) -> Arc<dyn LogSink> {
        Arc::clone(&self.lock().sink)
    }

    pub fn set_min_level(&self, level: LogLevel) {
        self.lock().min_level = level;
    }

    pub fn min_level(&self) -> LogLevel {
        self.lock().min_level
    }

    pub fn enabled(&self, level: LogLevel) -> bool {
        level >= self.min_level()
    }

    pub fn set_history_limit(&self, limit: usize) {
        let mut state = self.lock();
        state.history_limit = limit.max(1);
        while state.history.len() > state.history_limit {
            state.history.pop_front();
        }
    }

    pub fn history_limit(&self) -> usize {
        self.lock().history_limit
    }

    /// 记录一条结构化日志；低于最低级别时返回 `None`。
    pub fn log_with_fields<I, K, V>(
        &self,
        level: LogLevel,
        target: impl Into<String>,
        message: impl Into<String>,
        fields: I,
    ) -> Option<LogRecord>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let spans = current_spans(self.inner.id);
        let record = LogRecord {
            timestamp_ms: now_ms(),
            level,
            target: target.into(),
            message: message.into(),
            fields: fields
                .into_iter()
                .map(|(key, value)| LogField::new(key, value))
                .collect(),
            spans,
        };
        let sink = {
            let mut state = self.lock();
            if level < state.min_level {
                return None;
            }
            state.history.push_back(record.clone());
            while state.history.len() > state.history_limit {
                state.history.pop_front();
            }
            Arc::clone(&state.sink)
        };
        sink.write(&record);
        Some(record)
    }

    pub fn log(
        &self,
        level: LogLevel,
        target: impl Into<String>,
        message: impl Into<String>,
    ) -> Option<LogRecord> {
        self.log_with_fields(level, target, message, std::iter::empty::<(&str, &str)>())
    }

    pub fn trace(
        &self,
        target: impl Into<String>,
        message: impl Into<String>,
    ) -> Option<LogRecord> {
        self.log(LogLevel::Trace, target, message)
    }

    pub fn debug(
        &self,
        target: impl Into<String>,
        message: impl Into<String>,
    ) -> Option<LogRecord> {
        self.log(LogLevel::Debug, target, message)
    }

    pub fn info(&self, target: impl Into<String>, message: impl Into<String>) -> Option<LogRecord> {
        self.log(LogLevel::Info, target, message)
    }

    pub fn warn(&self, target: impl Into<String>, message: impl Into<String>) -> Option<LogRecord> {
        self.log(LogLevel::Warn, target, message)
    }

    pub fn error(
        &self,
        target: impl Into<String>,
        message: impl Into<String>,
    ) -> Option<LogRecord> {
        self.log(LogLevel::Error, target, message)
    }

    pub fn warn_with_fields<I, K, V>(
        &self,
        target: impl Into<String>,
        message: impl Into<String>,
        fields: I,
    ) -> Option<LogRecord>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.log_with_fields(LogLevel::Warn, target, message, fields)
    }

    pub fn error_with_fields<I, K, V>(
        &self,
        target: impl Into<String>,
        message: impl Into<String>,
        fields: I,
    ) -> Option<LogRecord>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.log_with_fields(LogLevel::Error, target, message, fields)
    }

    /// 开始一段线程内 tracing span；后续日志自动携带 span 名称与字段，Drop 时出栈。
    pub fn span(&self, name: impl Into<String>) -> LogSpan {
        self.span_with_fields(name, std::iter::empty::<(&str, &str)>())
    }

    pub fn span_with_fields<I, K, V>(&self, name: impl Into<String>, fields: I) -> LogSpan
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);
        let span_id = NEXT_SPAN_ID.fetch_add(1, Ordering::Relaxed);
        let context = LogSpanContext {
            name: name.into(),
            fields: fields
                .into_iter()
                .map(|(key, value)| LogField::new(key, value))
                .collect(),
        };
        let service_id = self.inner.id;
        ACTIVE_SPANS.with(|spans| {
            spans
                .borrow_mut()
                .entry(service_id)
                .or_default()
                .push(SpanFrame {
                    id: span_id,
                    context: context.clone(),
                });
        });
        LogSpan {
            _service: self.clone(),
            service_id,
            span_id,
            context,
            _not_send: PhantomData,
        }
    }

    pub fn history(&self) -> Vec<LogRecord> {
        self.lock().history.iter().cloned().collect()
    }

    /// 最近 `limit` 条日志（按时间正序），用于诊断包/状态展示。
    pub fn recent(&self, limit: usize) -> Vec<LogRecord> {
        let state = self.lock();
        let skip = state.history.len().saturating_sub(limit);
        state.history.iter().skip(skip).cloned().collect()
    }

    pub fn clear_history(&self) {
        self.lock().history.clear();
    }

    pub fn flush(&self) {
        let sink = self.sink();
        sink.flush();
    }
}

struct SpanFrame {
    id: u64,
    context: LogSpanContext,
}

thread_local! {
    static ACTIVE_SPANS: RefCell<HashMap<u64, Vec<SpanFrame>>> = RefCell::new(HashMap::new());
}

fn current_spans(service_id: u64) -> Vec<LogSpanContext> {
    ACTIVE_SPANS.with(|spans| {
        spans
            .borrow()
            .get(&service_id)
            .map(|stack| stack.iter().map(|frame| frame.context.clone()).collect())
            .unwrap_or_default()
    })
}

/// 线程内活动的 tracing span 守卫；不可跨线程 Drop。
pub struct LogSpan {
    _service: LogService,
    service_id: u64,
    span_id: u64,
    context: LogSpanContext,
    _not_send: PhantomData<Rc<()>>,
}

impl LogSpan {
    pub fn context(&self) -> &LogSpanContext {
        &self.context
    }
}

impl Drop for LogSpan {
    fn drop(&mut self) {
        let service_id = self.service_id;
        let span_id = self.span_id;
        ACTIVE_SPANS.with(|spans| {
            let mut map = spans.borrow_mut();
            if let Some(stack) = map.get_mut(&service_id) {
                if let Some(index) = stack.iter().rposition(|frame| frame.id == span_id) {
                    stack.remove(index);
                }
                if stack.is_empty() {
                    map.remove(&service_id);
                }
            }
        });
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(LogService::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_sink_captures_structured_fields_and_filters_by_level() {
        let sink = Arc::new(MemoryLogSink::new());
        let logs = LogService::with_sink(sink.clone());
        assert!(logs.enabled(LogLevel::Trace));
        let record = logs
            .warn_with_fields(
                "index",
                "跳过文件",
                [("path", "big.bin"), ("reason", "limit")],
            )
            .expect("记录日志");
        assert_eq!(record.level, LogLevel::Warn);
        assert_eq!(record.fields[0], LogField::new("path", "big.bin"));
        assert!(sink.records()[0].format_line().contains("path=big.bin"));
        assert!(sink.records()[0].format_line().contains("reason=limit"));

        logs.set_min_level(LogLevel::Error);
        assert!(logs.info("index", "被过滤").is_none());
        assert!(sink.records().len() == 1);
        assert!(logs.enabled(LogLevel::Error));
        assert!(!logs.enabled(LogLevel::Info));
    }

    #[test]
    fn span_context_attaches_to_logs_and_pops_on_drop() {
        let logs = LogService::new();
        let record = logs.info("outer", "无 span");
        assert!(record.expect("记录").spans.is_empty());
        {
            let _outer = logs.span_with_fields("index.build", [("project", "demo")]);
            let outer_record = logs.info("index", "开始构建").expect("记录");
            assert_eq!(outer_record.spans.len(), 1);
            assert_eq!(outer_record.spans[0].name, "index.build");
            assert!(
                outer_record
                    .format_line()
                    .contains("index.build project=demo")
            );
            {
                let _inner = logs.span("parse");
                let inner_record = logs.info("index", "解析文件").expect("记录");
                assert_eq!(inner_record.spans.len(), 2);
                assert_eq!(inner_record.spans[1].name, "parse");
            }
            let after_inner = logs.info("index", "解析完成").expect("记录");
            assert_eq!(after_inner.spans.len(), 1);
        }
        let after_outer = logs.info("index", "构建结束").expect("记录");
        assert!(after_outer.spans.is_empty());
    }

    #[test]
    fn history_is_bounded_and_recent_returns_chronological_tail() {
        let logs = LogService::new();
        logs.set_history_limit(3);
        for index in 0..5 {
            logs.info("test", format!("line-{index}"));
        }
        let history = logs.history();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].message, "line-2");
        assert_eq!(history[2].message, "line-4");
        let tail = logs.recent(2);
        assert_eq!(tail.len(), 2);
        assert_eq!(tail[0].message, "line-3");
        assert_eq!(tail[1].message, "line-4");
        logs.clear_history();
        assert!(logs.history().is_empty());
    }
}
