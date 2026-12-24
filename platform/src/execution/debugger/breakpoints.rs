//! 断点服务（INF-P1.1b）：条件/日志/命中次数断点、异常断点过滤、事件流与兼容存档。
//!
//! 序列化兼容旧 `files: [(path, [line...])]` 形态：纯行断点继续写数字，带条件/日志/命中
//! 条件的断点写完整对象；反序列化两种形态都接受。

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use futures::StreamExt as _;
use futures::channel::mpsc;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::types::SourceBreakpoint;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BreakpointEvent {
    Changed { path: PathBuf },
    ExceptionFiltersChanged,
    Cleared,
}

pub struct BreakpointEventStream {
    receiver: mpsc::UnboundedReceiver<BreakpointEvent>,
}

impl BreakpointEventStream {
    pub async fn next(&mut self) -> Option<BreakpointEvent> {
        self.receiver.next().await
    }
}

struct BreakpointState {
    files: BTreeMap<PathBuf, Vec<SourceBreakpoint>>,
    exception_filters: Vec<String>,
    subscribers: Vec<mpsc::UnboundedSender<BreakpointEvent>>,
}

impl BreakpointState {
    fn emit(&mut self, event: BreakpointEvent) {
        self.subscribers
            .retain(|subscriber| subscriber.unbounded_send(event.clone()).is_ok());
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BreakpointSnapshot {
    files: BTreeMap<PathBuf, Vec<SourceBreakpoint>>,
    exception_filters: Vec<String>,
}

/// 断点服务：克隆共享同一状态，持久化兼容旧行号数组格式。
#[derive(Clone)]
pub struct BreakpointService {
    state: Arc<Mutex<BreakpointState>>,
}

impl Default for BreakpointService {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for BreakpointService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let snapshot = self.snapshot();
        f.debug_struct("BreakpointService")
            .field("files", &snapshot.files.len())
            .field("exception_filters", &snapshot.exception_filters)
            .finish()
    }
}

impl PartialEq for BreakpointService {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.state, &other.state) {
            return true;
        }
        self.snapshot() == other.snapshot()
    }
}

impl Eq for BreakpointService {}

impl BreakpointService {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(BreakpointState {
                files: BTreeMap::new(),
                exception_filters: Vec::new(),
                subscribers: Vec::new(),
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, BreakpointState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn snapshot(&self) -> BreakpointSnapshot {
        let state = self.lock();
        BreakpointSnapshot {
            files: state.files.clone(),
            exception_filters: state.exception_filters.clone(),
        }
    }

    pub fn event_stream(&self) -> BreakpointEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.lock().subscribers.push(sender);
        BreakpointEventStream { receiver }
    }

    pub fn set_breakpoints(&self, path: &Path, breakpoints: Vec<SourceBreakpoint>) {
        let mut normalized = normalize_breakpoints(breakpoints);
        normalized.sort_by_key(|breakpoint| breakpoint.line);
        let mut state = self.lock();
        let previous = state.files.get(path).cloned().unwrap_or_default();
        if previous == normalized {
            return;
        }
        if normalized.is_empty() {
            state.files.remove(path);
        } else {
            state.files.insert(path.to_path_buf(), normalized);
        }
        state.emit(BreakpointEvent::Changed {
            path: path.to_path_buf(),
        });
    }

    pub fn breakpoints_for(&self, path: &Path) -> Vec<SourceBreakpoint> {
        self.lock().files.get(path).cloned().unwrap_or_default()
    }

    pub fn lines_for(&self, path: &Path) -> Vec<u32> {
        self.breakpoints_for(path)
            .into_iter()
            .map(|breakpoint| breakpoint.line)
            .collect()
    }

    pub fn is_set(&self, path: &Path, line: u32) -> bool {
        self.lock()
            .files
            .get(path)
            .is_some_and(|breakpoints| breakpoints.iter().any(|bp| bp.line == line))
    }

    /// Whether removing this breakpoint would discard a condition or log action.
    pub fn has_options(&self, path: &Path, line: u32) -> bool {
        self.lock().files.get(path).is_some_and(|breakpoints| {
            breakpoints.iter().any(|breakpoint| {
                breakpoint.line == line
                    && (breakpoint.condition.is_some()
                        || breakpoint.log_message.is_some()
                        || breakpoint.hit_condition.is_some())
            })
        })
    }

    /// 切换纯行断点；返回切换后是否处于设置状态。
    pub fn toggle(&self, path: &Path, line: u32) -> bool {
        if line == 0 {
            return false;
        }
        let mut state = self.lock();
        let existing = state.files.get(path).cloned().unwrap_or_default();
        let was_set = existing.iter().any(|bp| bp.line == line);
        let mut next: Vec<SourceBreakpoint> =
            existing.into_iter().filter(|bp| bp.line != line).collect();
        if !was_set {
            next.push(SourceBreakpoint::line(line));
        }
        next.sort_by_key(|bp| bp.line);
        if next.is_empty() {
            state.files.remove(path);
        } else {
            state.files.insert(path.to_path_buf(), next);
        }
        state.emit(BreakpointEvent::Changed {
            path: path.to_path_buf(),
        });
        !was_set
    }

    /// 设置/更新指定行断点（条件、日志消息、命中条件为空时按无处理）。
    pub fn set_options(
        &self,
        path: &Path,
        line: u32,
        condition: Option<&str>,
        log_message: Option<&str>,
        hit_condition: Option<&str>,
    ) -> bool {
        if line == 0 {
            return false;
        }
        let mut breakpoint = SourceBreakpoint::line(line);
        if let Some(condition) = clean_option(condition) {
            breakpoint = breakpoint.with_condition(condition);
        }
        if let Some(message) = clean_option(log_message) {
            breakpoint = breakpoint.with_log_message(message);
        }
        if let Some(hit) = clean_option(hit_condition) {
            breakpoint = breakpoint.with_hit_condition(hit);
        }
        let mut state = self.lock();
        let mut breakpoints = state.files.get(path).cloned().unwrap_or_default();
        if let Some(existing) = breakpoints.iter_mut().find(|bp| bp.line == line) {
            *existing = breakpoint;
        } else {
            breakpoints.push(breakpoint);
        }
        breakpoints.sort_by_key(|bp| bp.line);
        state.files.insert(path.to_path_buf(), breakpoints);
        state.emit(BreakpointEvent::Changed {
            path: path.to_path_buf(),
        });
        true
    }

    pub fn remove(&self, path: &Path, line: u32) -> bool {
        let mut state = self.lock();
        let Some(existing) = state.files.get(path).cloned() else {
            return false;
        };
        let before = existing.len();
        let next: Vec<SourceBreakpoint> = existing
            .into_iter()
            .filter(|breakpoint| breakpoint.line != line)
            .collect();
        if next.len() == before {
            return false;
        }
        if next.is_empty() {
            state.files.remove(path);
        } else {
            state.files.insert(path.to_path_buf(), next);
        }
        state.emit(BreakpointEvent::Changed {
            path: path.to_path_buf(),
        });
        true
    }

    pub fn clear_path(&self, path: &Path) -> usize {
        let mut state = self.lock();
        let removed = state
            .files
            .remove(path)
            .map(|breakpoints| breakpoints.len())
            .unwrap_or(0);
        if removed > 0 {
            state.emit(BreakpointEvent::Changed {
                path: path.to_path_buf(),
            });
        }
        removed
    }

    pub fn clear_all(&self) -> usize {
        let mut state = self.lock();
        let removed: usize = state.files.values().map(Vec::len).sum();
        state.files.clear();
        if removed > 0 {
            state.emit(BreakpointEvent::Cleared);
        }
        removed
    }

    /// 按路径排序的 `(路径, 行号列表)`，供产品列表/树渲染。
    pub fn grouped(&self) -> Vec<(PathBuf, Vec<u32>)> {
        self.lock()
            .files
            .iter()
            .filter_map(|(path, breakpoints)| {
                let lines: Vec<u32> = breakpoints.iter().map(|bp| bp.line).collect();
                (!lines.is_empty()).then(|| (path.clone(), lines))
            })
            .collect()
    }

    /// 按路径排序的完整断点（含条件/日志/命中条件）。
    pub fn all(&self) -> Vec<(PathBuf, Vec<SourceBreakpoint>)> {
        self.lock()
            .files
            .iter()
            .filter(|(_, breakpoints)| !breakpoints.is_empty())
            .map(|(path, breakpoints)| (path.clone(), breakpoints.clone()))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().files.is_empty()
    }

    pub fn exception_filters(&self) -> Vec<String> {
        self.lock().exception_filters.clone()
    }

    pub fn set_exception_filters(&self, filters: Vec<String>) -> bool {
        let normalized = normalize_filters(filters);
        let mut state = self.lock();
        if state.exception_filters == normalized {
            return false;
        }
        state.exception_filters = normalized;
        state.emit(BreakpointEvent::ExceptionFiltersChanged);
        true
    }
}

fn clean_option(value: Option<&str>) -> Option<&str> {
    value.filter(|text| !text.trim().is_empty())
}

fn normalize_breakpoints(breakpoints: Vec<SourceBreakpoint>) -> Vec<SourceBreakpoint> {
    let mut by_line = BTreeMap::new();
    for breakpoint in breakpoints {
        if breakpoint.line == 0 {
            continue;
        }
        by_line.insert(breakpoint.line, breakpoint);
    }
    by_line.into_values().collect()
}

fn normalize_filters(filters: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for filter in filters {
        let filter = filter.trim();
        if !filter.is_empty() && !out.iter().any(|existing| existing == filter) {
            out.push(filter.to_string());
        }
    }
    out
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum StoredBreakpoint {
    Line(u32),
    Full(SourceBreakpoint),
}

impl From<&SourceBreakpoint> for StoredBreakpoint {
    fn from(breakpoint: &SourceBreakpoint) -> Self {
        if breakpoint.condition.is_none()
            && breakpoint.log_message.is_none()
            && breakpoint.hit_condition.is_none()
        {
            Self::Line(breakpoint.line)
        } else {
            Self::Full(breakpoint.clone())
        }
    }
}

impl From<StoredBreakpoint> for SourceBreakpoint {
    fn from(stored: StoredBreakpoint) -> Self {
        match stored {
            StoredBreakpoint::Line(line) => SourceBreakpoint::line(line),
            StoredBreakpoint::Full(breakpoint) => breakpoint,
        }
    }
}

#[derive(Serialize)]
struct BreakpointSnapshotOut<'a> {
    files: Vec<(PathBuf, Vec<StoredBreakpoint>)>,
    exception_filters: &'a [String],
}

#[derive(Deserialize)]
struct BreakpointSnapshotIn {
    #[serde(default)]
    files: Vec<(PathBuf, Vec<StoredBreakpoint>)>,
    #[serde(default)]
    exception_filters: Vec<String>,
}

impl Serialize for BreakpointService {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let state = self.lock();
        let files = state
            .files
            .iter()
            .map(|(path, breakpoints)| {
                (
                    path.clone(),
                    breakpoints.iter().map(StoredBreakpoint::from).collect(),
                )
            })
            .collect();
        BreakpointSnapshotOut {
            files,
            exception_filters: &state.exception_filters,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for BreakpointService {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = BreakpointSnapshotIn::deserialize(deserializer)?;
        let mut files = BTreeMap::new();
        for (path, stored) in raw.files {
            let breakpoints: Vec<SourceBreakpoint> =
                normalize_breakpoints(stored.into_iter().map(SourceBreakpoint::from).collect());
            if !breakpoints.is_empty() {
                files.insert(path, breakpoints);
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(BreakpointState {
                files,
                exception_filters: normalize_filters(raw.exception_filters),
                subscribers: Vec::new(),
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breakpoints_keep_legacy_json_shape_and_full_options_round_trip() {
        let service: BreakpointService =
            serde_json::from_str(r#"{"files":[["D:/demo/main.py",[3,7]]]}"#)
                .expect("旧格式反序列化");
        let path = PathBuf::from("D:/demo/main.py");
        assert_eq!(service.lines_for(&path), vec![3, 7]);
        let value = serde_json::to_value(&service).expect("序列化");
        assert_eq!(value["files"][0][0], "D:/demo/main.py");
        assert_eq!(value["files"][0][1][0], 3);

        let other = PathBuf::from("D:/demo/lib.py");
        assert!(service.set_options(&other, 9, Some("x > 1"), Some("value={x}"), Some(">= 2")));
        let breakpoints = service.breakpoints_for(&other);
        assert_eq!(breakpoints[0].line, 9);
        assert_eq!(breakpoints[0].condition.as_deref(), Some("x > 1"));
        assert_eq!(breakpoints[0].log_message.as_deref(), Some("value={x}"));
        assert_eq!(breakpoints[0].hit_condition.as_deref(), Some(">= 2"));
        let json = serde_json::to_string(&service).expect("序列化");
        let restored: BreakpointService = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(restored, service);
    }

    #[test]
    fn toggle_options_exception_filters_and_events_update_service() {
        let service = BreakpointService::new();
        let mut events = service.event_stream();
        let path = PathBuf::from("src/lib.rs");
        assert!(service.toggle(&path, 4));
        assert!(service.is_set(&path, 4));
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(BreakpointEvent::Changed { .. })
        ));
        assert!(!service.toggle(&path, 4));
        assert!(!service.is_set(&path, 4));
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(BreakpointEvent::Changed { .. })
        ));

        assert!(service.set_options(&path, 6, None, Some("log"), None));
        assert_eq!(service.lines_for(&path), vec![6]);
        assert_eq!(
            service.breakpoints_for(&path)[0].log_message.as_deref(),
            Some("log")
        );
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(BreakpointEvent::Changed { .. })
        ));
        assert!(service.remove(&path, 6));
        assert!(service.is_empty());
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(BreakpointEvent::Changed { .. })
        ));

        assert!(service.set_exception_filters(vec![
            " raised ".into(),
            "uncaught".into(),
            "raised".into(),
            "".into(),
        ]));
        assert_eq!(
            service.exception_filters(),
            vec!["raised".to_string(), "uncaught".to_string()]
        );
        assert!(!service.set_exception_filters(vec!["raised".into(), "uncaught".into()]));
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(BreakpointEvent::ExceptionFiltersChanged)
        ));
    }
}
