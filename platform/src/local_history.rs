//! 本地历史（LocalHistory，INF-P1.4c）：不依赖 VCS 的文件编辑历史、标签、查询与 Diff 内容来源。
//!
//! 服务是 Project 级服务（[`crate::application::Project::local_history`]），自动监听工程
//! VFS 事件记录文件创建/修改/删除/重命名，并把历史持久化到工程状态目录下的
//! `local-history/history.json`。历史快照可经 [`DiffService`] 的 `local-history` 内容来源
//! 与当前工作区/任意修订做差异比较（`DiffContentRequest::local_history`）。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use futures::StreamExt as _;
use futures::channel::mpsc;
use serde::{Deserialize, Serialize};

use crate::bus::Subscription;
use crate::diff::{DiffContentRequest, DiffContentSource, DiffError, LOCAL_HISTORY_CONTENT_SOURCE};
use crate::tasks::CancelToken;
use crate::vfs::{FileKind, VfsEvent, VfsService};

pub const LOCAL_HISTORY_SCHEMA_VERSION: u32 = 1;
/// 单个文件最多保留的历史版本数。
pub const DEFAULT_MAX_REVISIONS_PER_FILE: usize = 50;
/// 默认跟踪的最大文件数。
pub const DEFAULT_MAX_FILES: usize = 500;
/// 默认可保存的单文件快照上限（512 KiB，超出不记录内容）。
pub const DEFAULT_MAX_ENTRY_BYTES: usize = 512 * 1024;
/// 默认所有快照的总字节上限（8 MiB）。
pub const DEFAULT_MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;
/// 默认标签数量上限。
pub const DEFAULT_MAX_LABELS: usize = 100;
/// 打开工程时基线扫描最多读取的文件数（避免大工程启动时同步扫盘过久）。
const BASELINE_SCAN_LIMIT: usize = 200;

/// 历史版本产生的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryChangeKind {
    /// 打开工程时记录的基线快照。
    Initial,
    Created,
    Modified,
    Deleted,
}

/// 标签类型（用户/事件/系统三类标签）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryLabelKind {
    User,
    Event,
    System,
}

/// 文件的一个本地历史快照。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRevision {
    /// 全局唯一、单调递增的修订号（`DiffContentRequest::local_history` 的 revision）。
    pub id: u64,
    pub path: PathBuf,
    pub timestamp_ms: u64,
    pub kind: HistoryChangeKind,
    /// 文本快照内容；删除后的版本为空字符串。
    pub content: String,
    pub size_bytes: u64,
}

impl HistoryRevision {
    pub fn revision_id(&self) -> String {
        self.id.to_string()
    }
}

/// 本地历史标签。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryLabel {
    pub id: u64,
    pub name: String,
    pub kind: HistoryLabelKind,
    /// 可选 ARGB 颜色（0xRRGGBB / 0xAARRGGBB），供 UI 展示。
    pub color: Option<u32>,
    pub timestamp_ms: u64,
}

/// 本地历史容量配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalHistoryLimits {
    pub max_files: usize,
    pub max_revisions_per_file: usize,
    pub max_entry_bytes: usize,
    pub max_total_bytes: usize,
    pub max_labels: usize,
}

impl Default for LocalHistoryLimits {
    fn default() -> Self {
        Self {
            max_files: DEFAULT_MAX_FILES,
            max_revisions_per_file: DEFAULT_MAX_REVISIONS_PER_FILE,
            max_entry_bytes: DEFAULT_MAX_ENTRY_BYTES,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_labels: DEFAULT_MAX_LABELS,
        }
    }
}

impl LocalHistoryLimits {
    fn sanitized(self) -> Self {
        let max_entry_bytes = self.max_entry_bytes.max(1);
        Self {
            max_files: self.max_files.max(1),
            max_revisions_per_file: self.max_revisions_per_file.max(1),
            max_entry_bytes,
            max_total_bytes: self.max_total_bytes.max(max_entry_bytes),
            max_labels: self.max_labels.max(1),
        }
    }
}

/// 本地历史变更事件（Diff 窗口/历史对话框据此刷新）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalHistoryEvent {
    RevisionRecorded { path: PathBuf, revision_id: u64 },
    PathRenamed { from: PathBuf, to: PathBuf },
    LabelAdded { label_id: u64 },
    Cleared,
}

pub struct LocalHistoryEventStream {
    receiver: mpsc::UnboundedReceiver<LocalHistoryEvent>,
}

impl LocalHistoryEventStream {
    pub async fn next(&mut self) -> Option<LocalHistoryEvent> {
        self.receiver.next().await
    }
}

#[derive(Clone, Debug, Default)]
struct HistoryData {
    next_revision_id: u64,
    next_label_id: u64,
    /// 路径 → 按时间/id 递增排列的快照。
    files: BTreeMap<PathBuf, Vec<HistoryRevision>>,
    labels: Vec<HistoryLabel>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredFileHistory {
    path: PathBuf,
    revisions: Vec<HistoryRevision>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredHistory {
    schema_version: u32,
    next_revision_id: u64,
    next_label_id: u64,
    files: Vec<StoredFileHistory>,
    labels: Vec<HistoryLabel>,
}

/// 线程安全的本地历史存储；`LocalHistoryContentSource` 通过它从后台任务读取快照内容。
struct LocalHistoryStore {
    /// `None` 表示状态目录落在工程根内（例如测试把 config 放进工程目录）时不落盘，
    /// 避免本地历史文件污染工程树/VCS 状态。
    storage_path: Option<PathBuf>,
    limits: LocalHistoryLimits,
    data: Mutex<HistoryData>,
    version: AtomicU64,
}

impl LocalHistoryStore {
    fn new(storage_path: Option<PathBuf>, limits: LocalHistoryLimits) -> Self {
        let limits = limits.sanitized();
        let data = storage_path
            .as_deref()
            .map(load_history)
            .unwrap_or_default();
        Self {
            storage_path,
            limits,
            data: Mutex::new(data),
            version: AtomicU64::new(0),
        }
    }

    fn limits(&self) -> &LocalHistoryLimits {
        &self.limits
    }

    fn version(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }

    fn bump_version(&self) {
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    fn persist(&self, data: &HistoryData) {
        let Some(storage_path) = self.storage_path.as_ref() else {
            return;
        };
        let stored = StoredHistory {
            schema_version: LOCAL_HISTORY_SCHEMA_VERSION,
            next_revision_id: data.next_revision_id,
            next_label_id: data.next_label_id,
            files: data
                .files
                .iter()
                .map(|(path, revisions)| StoredFileHistory {
                    path: path.clone(),
                    revisions: revisions.clone(),
                })
                .collect(),
            labels: data.labels.clone(),
        };
        let Ok(bytes) = serde_json::to_vec_pretty(&stored) else {
            return;
        };
        let Some(parent) = storage_path.parent() else {
            return;
        };
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
        let tmp = storage_path.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_err() {
            return;
        }
        if std::fs::remove_file(storage_path).is_ok() {
            let _ = std::fs::rename(&tmp, storage_path);
        } else {
            let _ = std::fs::write(storage_path, std::fs::read(&tmp).unwrap_or_default());
            let _ = std::fs::remove_file(&tmp);
        }
    }

    fn record_snapshot_at(
        &self,
        path: &Path,
        content: &str,
        kind: HistoryChangeKind,
        timestamp_ms: u64,
    ) -> Option<HistoryRevision> {
        let mut data = self.data.lock().ok()?;
        let revision = insert_revision(&mut data, &self.limits, path, content, kind, timestamp_ms)?;
        self.bump_version();
        self.persist(&data);
        Some(revision)
    }

    fn record_deleted_at(&self, path: &Path, timestamp_ms: u64) -> Option<HistoryRevision> {
        self.record_snapshot_at(path, "", HistoryChangeKind::Deleted, timestamp_ms)
    }

    fn seed_files(&self, files: Vec<(PathBuf, String, u64)>, fallback_timestamp_ms: u64) {
        let mut data = self.data.lock().expect("local history store lock");
        let mut changed = false;
        for (path, content, modified_ms) in files {
            let timestamp = if modified_ms == 0 {
                fallback_timestamp_ms
            } else {
                modified_ms
            };
            if insert_revision(
                &mut data,
                &self.limits,
                &path,
                &content,
                HistoryChangeKind::Initial,
                timestamp,
            )
            .is_some()
            {
                changed = true;
            }
        }
        if changed {
            self.bump_version();
            self.persist(&data);
        }
    }

    fn rename_path(&self, from: &Path, to: &Path) -> bool {
        if from == to {
            return false;
        }
        let Ok(mut data) = self.data.lock() else {
            return false;
        };
        let Some(from_revisions) = data.files.remove(from) else {
            return false;
        };
        let target = data.files.entry(to.to_path_buf()).or_default();
        target.extend(from_revisions);
        target.sort_by_key(|revision| revision.id);
        for revision in target.iter_mut() {
            revision.path = to.to_path_buf();
        }
        self.bump_version();
        self.persist(&data);
        true
    }

    fn revisions(&self, path: &Path) -> Vec<HistoryRevision> {
        let Ok(data) = self.data.lock() else {
            return Vec::new();
        };
        let mut revisions = data.files.get(path).cloned().unwrap_or_default();
        revisions.reverse();
        revisions
    }

    fn recent_revisions(&self, limit: usize) -> Vec<HistoryRevision> {
        let Ok(data) = self.data.lock() else {
            return Vec::new();
        };
        let mut all: Vec<HistoryRevision> = data
            .files
            .values()
            .flat_map(|revisions| revisions.iter().cloned())
            .collect();
        all.sort_by(|left, right| {
            right
                .timestamp_ms
                .cmp(&left.timestamp_ms)
                .then_with(|| right.id.cmp(&left.id))
        });
        all.truncate(limit);
        all
    }

    fn revision(&self, path: &Path, id: u64) -> Option<HistoryRevision> {
        let data = self.data.lock().ok()?;
        data.files
            .get(path)?
            .iter()
            .find(|revision| revision.id == id)
            .cloned()
    }

    fn labels(&self) -> Vec<HistoryLabel> {
        let Ok(data) = self.data.lock() else {
            return Vec::new();
        };
        let mut labels = data.labels.clone();
        labels.sort_by(|left, right| {
            right
                .timestamp_ms
                .cmp(&left.timestamp_ms)
                .then_with(|| right.id.cmp(&left.id))
        });
        labels
    }

    fn put_label_at(
        &self,
        name: &str,
        kind: HistoryLabelKind,
        color: Option<u32>,
        timestamp_ms: u64,
    ) -> Option<HistoryLabel> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let mut data = self.data.lock().ok()?;
        let next_id = data.next_label_id.max(1);
        let label = HistoryLabel {
            id: next_id,
            name: name.to_string(),
            kind,
            color,
            timestamp_ms,
        };
        data.next_label_id = next_id.saturating_add(1);
        data.labels.push(label.clone());
        while data.labels.len() > self.limits.max_labels {
            let oldest = data
                .labels
                .iter()
                .enumerate()
                .min_by_key(|(_, label)| (label.timestamp_ms, label.id))
                .map(|(index, _)| index)?;
            data.labels.remove(oldest);
        }
        self.bump_version();
        self.persist(&data);
        Some(label)
    }

    fn clear(&self) {
        if let Ok(mut data) = self.data.lock() {
            *data = HistoryData::default();
            self.bump_version();
            self.persist(&data);
        }
    }
}

fn current_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

fn system_time_ms(time: Option<SystemTime>) -> u64 {
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

fn insert_revision(
    data: &mut HistoryData,
    limits: &LocalHistoryLimits,
    path: &Path,
    content: &str,
    kind: HistoryChangeKind,
    timestamp_ms: u64,
) -> Option<HistoryRevision> {
    if kind != HistoryChangeKind::Deleted && content.len() > limits.max_entry_bytes {
        return None;
    }
    if data.next_revision_id == 0 {
        data.next_revision_id = 1;
    }
    let is_new_file = !data.files.contains_key(path);
    if let Some(revisions) = data.files.get(path)
        && let Some(latest) = revisions.last()
    {
        if matches!(
            (latest.kind, kind),
            (HistoryChangeKind::Deleted, HistoryChangeKind::Deleted)
        ) {
            return None;
        }
        if kind != HistoryChangeKind::Deleted
            && latest.kind != HistoryChangeKind::Deleted
            && latest.content == content
        {
            return None;
        }
    }
    if is_new_file && data.files.len() >= limits.max_files {
        let oldest_path = data
            .files
            .iter()
            .filter(|(candidate, _)| candidate.as_path() != path)
            .filter_map(|(candidate, revisions)| {
                revisions
                    .last()
                    .map(|latest| (latest.timestamp_ms, latest.id, candidate.clone()))
            })
            .min_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)))
            .map(|(_, _, candidate)| candidate);
        if let Some(oldest_path) = oldest_path {
            data.files.remove(&oldest_path);
        }
    }
    let id = data.next_revision_id;
    data.next_revision_id = id.saturating_add(1).max(1);
    let revision = HistoryRevision {
        id,
        path: path.to_path_buf(),
        timestamp_ms,
        kind,
        content: content.to_string(),
        size_bytes: content.len() as u64,
    };
    let revisions = data.files.entry(path.to_path_buf()).or_default();
    revisions.push(revision.clone());
    while revisions.len() > limits.max_revisions_per_file {
        revisions.remove(0);
    }
    prune_total_bytes(data, limits.max_total_bytes);
    Some(revision)
}

fn prune_total_bytes(data: &mut HistoryData, max_total_bytes: usize) {
    fn total_bytes(data: &HistoryData) -> usize {
        data.files
            .values()
            .flat_map(|revisions| revisions.iter())
            .map(|revision| revision.content.len())
            .sum()
    }
    while total_bytes(data) > max_total_bytes {
        let oldest = data
            .files
            .iter()
            .flat_map(|(path, revisions)| {
                revisions.iter().enumerate().map(move |(index, revision)| {
                    (revision.timestamp_ms, revision.id, path.clone(), index)
                })
            })
            .min_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
        let Some((_, _, path, index)) = oldest else {
            break;
        };
        let remove_file = if let Some(revisions) = data.files.get_mut(&path) {
            if index < revisions.len() {
                revisions.remove(index);
            }
            revisions.is_empty()
        } else {
            false
        };
        if remove_file {
            data.files.remove(&path);
        }
    }
}

fn load_history(storage_path: &Path) -> HistoryData {
    let Ok(text) = std::fs::read_to_string(storage_path) else {
        return HistoryData::default();
    };
    let Ok(stored) = serde_json::from_str::<StoredHistory>(&text) else {
        return HistoryData::default();
    };
    if stored.schema_version != LOCAL_HISTORY_SCHEMA_VERSION {
        return HistoryData::default();
    }
    let mut data = HistoryData {
        next_revision_id: stored.next_revision_id.max(1),
        next_label_id: stored.next_label_id.max(1),
        files: BTreeMap::new(),
        labels: stored.labels,
    };
    for file in stored.files {
        if file.revisions.is_empty() {
            continue;
        }
        let max_id = file
            .revisions
            .iter()
            .map(|revision| revision.id)
            .max()
            .unwrap_or(0);
        data.next_revision_id = data.next_revision_id.max(max_id.saturating_add(1));
        let mut revisions = file.revisions;
        revisions.sort_by_key(|revision| revision.id);
        for revision in &mut revisions {
            revision.path = file.path.clone();
        }
        data.files.entry(file.path).or_default().extend(revisions);
    }
    data.next_label_id = data
        .next_label_id
        .max(data.labels.iter().map(|label| label.id).max().unwrap_or(0) + 1);
    data
}

struct LocalHistoryContentSource {
    store: Arc<LocalHistoryStore>,
}

impl DiffContentSource for LocalHistoryContentSource {
    fn id(&self) -> &'static str {
        LOCAL_HISTORY_CONTENT_SOURCE
    }

    fn display_name(&self) -> &'static str {
        "本地历史"
    }

    fn read(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<String, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let raw_revision = request.revision.as_deref().unwrap_or("").trim();
        let Ok(revision_id) = raw_revision.parse::<u64>() else {
            return Err(DiffError::ContentNotFound(format!(
                "无效的本地历史版本: {raw_revision}"
            )));
        };
        let Some(revision) = self.store.revision(&request.path, revision_id) else {
            return Err(DiffError::ContentNotFound(format!(
                "{} 的本地历史版本 {revision_id} 不存在",
                request.path.display()
            )));
        };
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        Ok(revision.content)
    }
}

struct LocalHistoryServiceInner {
    root: Option<PathBuf>,
    store: Arc<LocalHistoryStore>,
    streams: RefCell<Vec<mpsc::UnboundedSender<LocalHistoryEvent>>>,
    _subscriptions: RefCell<Vec<Subscription>>,
}

/// Project 级本地历史服务；克隆共享同一状态。自动记录工程 VFS 文件事件并持久化。
#[derive(Clone)]
pub struct LocalHistoryService {
    inner: Rc<LocalHistoryServiceInner>,
}

impl LocalHistoryService {
    /// 打开工程本地历史：加载已持久化快照、扫描工程基线文件并订阅 VFS 变更事件。
    pub fn open(
        root: Option<PathBuf>,
        storage_dir: impl Into<PathBuf>,
        limits: LocalHistoryLimits,
        vfs: VfsService,
    ) -> Self {
        Self::open_with_ignored_dirs(root, storage_dir, limits, vfs, Vec::<String>::new())
    }

    /// 同 [`Self::open`]，但基线扫描跳过调用方提供的目录名（由应用级 `WorkspaceScanPolicy` 注入）。
    pub fn open_with_ignored_dirs(
        root: Option<PathBuf>,
        storage_dir: impl Into<PathBuf>,
        limits: LocalHistoryLimits,
        vfs: VfsService,
        ignored_dir_names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let mut ignored: Vec<String> = Vec::new();
        for name in ignored_dir_names {
            let name = name.into().trim().to_ascii_lowercase();
            if !name.is_empty() && !ignored.contains(&name) {
                ignored.push(name);
            }
        }
        let storage_path = storage_dir.into().join("history.json");
        let persist = root
            .as_ref()
            .is_none_or(|root| !storage_path.starts_with(root));
        let store = Arc::new(LocalHistoryStore::new(
            persist.then_some(storage_path),
            limits,
        ));
        let service = Self {
            inner: Rc::new(LocalHistoryServiceInner {
                root: root.clone(),
                store,
                streams: RefCell::new(Vec::new()),
                _subscriptions: RefCell::new(Vec::new()),
            }),
        };
        if let Some(root) = root.as_deref() {
            service.seed_baseline(root, &vfs, &ignored);
        }
        let weak = Rc::downgrade(&service.inner);
        let vfs_for_events = vfs.clone();
        let subscription = vfs.subscribe(move |event| {
            if let Some(inner) = weak.upgrade() {
                let service = LocalHistoryService { inner };
                service.handle_vfs_event(&vfs_for_events, event);
            }
        });
        service.inner._subscriptions.borrow_mut().push(subscription);
        service
    }

    pub fn root(&self) -> Option<&Path> {
        self.inner.root.as_deref()
    }

    pub fn limits(&self) -> &LocalHistoryLimits {
        self.inner.store.limits()
    }

    pub fn version(&self) -> u64 {
        self.inner.store.version()
    }

    /// 注册给 `DiffService` 的 `local-history` 内容来源。
    pub fn content_source(&self) -> Arc<dyn DiffContentSource> {
        Arc::new(LocalHistoryContentSource {
            store: Arc::clone(&self.inner.store),
        })
    }

    pub fn event_stream(&self) -> LocalHistoryEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.streams.borrow_mut().push(sender);
        LocalHistoryEventStream { receiver }
    }

    fn emit(&self, event: LocalHistoryEvent) {
        let mut streams = self.inner.streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(event.clone()).is_ok());
    }

    /// 按时间倒序返回某文件的本地历史版本。
    pub fn revisions(&self, path: &Path) -> Vec<HistoryRevision> {
        self.inner.store.revisions(path)
    }

    /// 最近历史版本（跨文件，按时间倒序，最多 `limit` 条）。
    pub fn recent_revisions(&self, limit: usize) -> Vec<HistoryRevision> {
        self.inner.store.recent_revisions(limit)
    }

    pub fn revision(&self, path: &Path, id: u64) -> Option<HistoryRevision> {
        self.inner.store.revision(path, id)
    }

    pub fn labels(&self) -> Vec<HistoryLabel> {
        self.inner.store.labels()
    }

    /// 记录一次文本快照（手动/测试入口；重复内容自动去重）。
    pub fn record_snapshot(
        &self,
        path: &Path,
        content: &str,
        kind: HistoryChangeKind,
    ) -> Option<HistoryRevision> {
        self.record_snapshot_at(path, content, kind, current_timestamp_ms())
    }

    /// 带显式时间戳的记录入口（确定性测试/导入使用）。
    pub fn record_snapshot_at(
        &self,
        path: &Path,
        content: &str,
        kind: HistoryChangeKind,
        timestamp_ms: u64,
    ) -> Option<HistoryRevision> {
        let revision = self
            .inner
            .store
            .record_snapshot_at(path, content, kind, timestamp_ms)?;
        self.emit(LocalHistoryEvent::RevisionRecorded {
            path: path.to_path_buf(),
            revision_id: revision.id,
        });
        Some(revision)
    }

    /// 记录文件删除；重复删除不产生新版本。
    pub fn record_deleted(&self, path: &Path) -> Option<HistoryRevision> {
        self.record_snapshot(path, "", HistoryChangeKind::Deleted)
    }

    pub fn put_user_label(&self, name: &str) -> Option<HistoryLabel> {
        self.put_label(name, HistoryLabelKind::User, None)
    }

    pub fn put_label(
        &self,
        name: &str,
        kind: HistoryLabelKind,
        color: Option<u32>,
    ) -> Option<HistoryLabel> {
        self.put_label_at(name, kind, color, current_timestamp_ms())
    }

    pub fn put_label_at(
        &self,
        name: &str,
        kind: HistoryLabelKind,
        color: Option<u32>,
        timestamp_ms: u64,
    ) -> Option<HistoryLabel> {
        let label = self
            .inner
            .store
            .put_label_at(name, kind, color, timestamp_ms)?;
        self.emit(LocalHistoryEvent::LabelAdded { label_id: label.id });
        Some(label)
    }

    /// 清空当前工程全部本地历史与标签。
    pub fn clear(&self) {
        self.inner.store.clear();
        self.emit(LocalHistoryEvent::Cleared);
    }

    fn seed_baseline(&self, root: &Path, vfs: &VfsService, ignored_dir_names: &[String]) {
        let limits = &self.inner.store.limits;
        let max_files = limits.max_files.min(BASELINE_SCAN_LIMIT);
        let mut files = Vec::new();
        let mut total_bytes = 0usize;
        collect_baseline_files(
            vfs,
            root,
            0,
            max_files,
            limits.max_entry_bytes,
            limits.max_total_bytes,
            &mut total_bytes,
            ignored_dir_names,
            &mut files,
        );
        if !files.is_empty() {
            self.inner.store.seed_files(files, current_timestamp_ms());
        }
    }

    fn handle_vfs_event(&self, vfs: &VfsService, event: &VfsEvent) {
        match event {
            VfsEvent::Changed { path } => {
                self.capture_file(vfs, path, HistoryChangeKind::Modified);
            }
            VfsEvent::Created {
                path,
                kind: FileKind::File,
            } => {
                self.capture_file(vfs, path, HistoryChangeKind::Created);
            }
            VfsEvent::Deleted {
                path,
                kind: FileKind::File,
            } => {
                if !self.within_root(path) {
                    return;
                }
                if let Some(revision) = self
                    .inner
                    .store
                    .record_deleted_at(path, current_timestamp_ms())
                {
                    self.emit(LocalHistoryEvent::RevisionRecorded {
                        path: path.clone(),
                        revision_id: revision.id,
                    });
                }
            }
            VfsEvent::Renamed { from, to } => {
                if !self.within_root(from) && !self.within_root(to) {
                    return;
                }
                let moved = self.inner.store.rename_path(from, to);
                if moved {
                    self.emit(LocalHistoryEvent::PathRenamed {
                        from: from.clone(),
                        to: to.clone(),
                    });
                }
                let kind = if moved {
                    HistoryChangeKind::Modified
                } else {
                    HistoryChangeKind::Created
                };
                self.capture_file(vfs, to, kind);
            }
            _ => {}
        }
    }

    fn within_root(&self, path: &Path) -> bool {
        self.inner
            .root
            .as_ref()
            .is_none_or(|root| path.starts_with(root))
    }

    fn capture_file(&self, vfs: &VfsService, path: &Path, kind: HistoryChangeKind) {
        if !self.within_root(path) {
            return;
        }
        let Ok(metadata) = vfs.metadata(path) else {
            return;
        };
        if metadata.kind != FileKind::File
            || metadata.size > self.inner.store.limits.max_entry_bytes as u64
        {
            return;
        }
        let Ok(content) = vfs.read_text(path) else {
            return;
        };
        if content.contains('\0') {
            return;
        }
        if let Some(revision) =
            self.inner
                .store
                .record_snapshot_at(path, &content, kind, current_timestamp_ms())
        {
            self.emit(LocalHistoryEvent::RevisionRecorded {
                path: path.to_path_buf(),
                revision_id: revision.id,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_baseline_files(
    vfs: &VfsService,
    dir: &Path,
    depth: usize,
    max_files: usize,
    max_entry_bytes: usize,
    max_total_bytes: usize,
    total_bytes: &mut usize,
    ignored_dir_names: &[String],
    out: &mut Vec<(PathBuf, String, u64)>,
) {
    if depth > 16 || out.len() >= max_files || *total_bytes >= max_total_bytes {
        return;
    }
    let Ok(entries) = vfs.read_dir(dir) else {
        return;
    };
    for entry in entries {
        if out.len() >= max_files || *total_bytes >= max_total_bytes {
            return;
        }
        match entry.kind {
            FileKind::Directory => {
                if ignored_dir_names
                    .iter()
                    .any(|ignored| ignored.eq_ignore_ascii_case(&entry.name))
                {
                    continue;
                }
                collect_baseline_files(
                    vfs,
                    &entry.path,
                    depth + 1,
                    max_files,
                    max_entry_bytes,
                    max_total_bytes,
                    total_bytes,
                    ignored_dir_names,
                    out,
                );
            }
            FileKind::File => {
                let Ok(metadata) = vfs.metadata(&entry.path) else {
                    continue;
                };
                if metadata.size > max_entry_bytes as u64 {
                    continue;
                }
                let Ok(content) = vfs.read_text(&entry.path) else {
                    continue;
                };
                if content.contains('\0') || *total_bytes + content.len() > max_total_bytes {
                    continue;
                }
                *total_bytes += content.len();
                let modified = system_time_ms(metadata.modified);
                out.push((entry.path, content, modified));
            }
        }
    }
}

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let scan_policy = context.app_service::<crate::scan_policy::WorkspaceScanPolicy>();
    let vfs = context.require::<VfsService>();
    let local_history = LocalHistoryService::open_with_ignored_dirs(
        context.root.map(Path::to_path_buf),
        context.state_dir.join("local-history"),
        LocalHistoryLimits::default(),
        vfs.as_ref().clone(),
        scan_policy
            .local_history_ignored_dir_names()
            .iter()
            .cloned(),
    );
    context.services.register(local_history);
}

#[cfg(test)]
mod tests;
