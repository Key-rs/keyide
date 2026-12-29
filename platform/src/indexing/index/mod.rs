//! 工程索引服务（INF-P0.4a）：文件/文本/符号索引、后台构建、增量失效、取消与磁盘缓存。
//!
//! `IndexService` 是 Project 级服务：持有共享索引快照与缓存管理器，订阅 VFS / 工程模型 /
//! Settings 事件标记脏状态并发出 `IndexEvent::Invalidated`；产品运行时监听事件并调度
//! `flush(cx)` 执行后台增量或全量重建。解析与磁盘遍历全部走 `TaskService` 后台任务，
//! 结果回到前台前校验 generation，陈旧结果直接丢弃；构建期间接入工程 `Readiness`。

mod build;
mod cache;
mod model;

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use futures::channel::mpsc;

use crate::bus::{MessageBus, Subscription, Topic};
use crate::language::analysis_exclusions::{self, AnalysisExclusions};
use crate::language::psi::PsiService;
use crate::language::{SyntaxRegistry, WorkspaceSymbol};
use crate::project_model::{PROJECT_MODEL_CHANGED, ProjectModel, ProjectModelChange};
use crate::readiness::{ReadinessKind, ReadinessTracker};
use crate::runtime::Runtime;
use crate::settings::{SettingKey, SettingScope, SettingsChanged, SettingsService};
use crate::tasks::{ProgressReporter, ProgressSnapshot, TaskHandle, TaskOutcome, TaskService};
use crate::vfs::{FileKind, VfsEvent, VfsService};

pub use build::{
    DEFAULT_INDEX_MAX_FILE_BYTES, DEFAULT_INDEX_MAX_FILES, DEFAULT_INDEX_MAX_LINE_BYTES,
    DEFAULT_INDEX_MAX_WORD_OCCURRENCES, IndexLimits,
};
pub use cache::{CacheError, CacheManager, INDEX_CACHE_FILE, INDEX_CACHE_SCHEMA_VERSION};
pub use model::{
    FileIndex, FileIndexEntry, IndexPathTypes, IndexSnapshot, ResolvedPathType, SymbolIndex,
    SymbolIndexEntry, TextIndex, TextIndexEntry, TextSearchHit,
};

use build::{
    IndexBuildRequest, IndexPatch, build_incremental_patches, build_index, index_file_parts,
};

/// 索引相关设置键前缀；改动会触发全量失效。
pub const INDEX_SETTINGS_PREFIX: &str = "index.";
/// 单文件文本/符号索引大小上限（字节）；文件索引仍保留超限文件条目。
pub const INDEX_MAX_FILE_BYTES_KEY: &str = "index.max-file-bytes";

pub fn index_max_file_bytes_key() -> SettingKey<u64> {
    SettingKey::new(
        INDEX_MAX_FILE_BYTES_KEY,
        "index",
        SettingScope::Project,
        DEFAULT_INDEX_MAX_FILE_BYTES,
    )
    .with_validator(|value| {
        if *value == 0 {
            Err("索引文件大小上限必须大于 0".to_owned())
        } else {
            Ok(())
        }
    })
}

/// 索引结果来源（缓存 / 磁盘重建 / 增量同步 / 手动更新）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexOrigin {
    Cache,
    Disk,
    Incremental,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexStatus {
    Idle,
    Building,
    Syncing,
    Ready,
    Failed(String),
}

impl IndexStatus {
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Building | Self::Syncing)
    }
}

/// 索引服务事件；异步事件流与项目总线同步广播。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexEvent {
    Started {
        generation: u64,
        full: bool,
    },
    Finished {
        generation: u64,
        full: bool,
        revision: u64,
        files: usize,
        symbols: usize,
        origin: IndexOrigin,
    },
    Failed {
        generation: u64,
        message: String,
    },
    Invalidated {
        paths: Vec<PathBuf>,
        full: bool,
        revision: u64,
    },
    Updated {
        revision: u64,
        files: usize,
        symbols: usize,
    },
}

pub const INDEX_EVENTS: Topic<IndexEvent> = Topic::new("keyide.index.events");

/// 索引事件异步流（产品运行时用 `.next().await` 消费，不直接依赖 `futures`）。
pub struct IndexEventStream {
    receiver: mpsc::UnboundedReceiver<IndexEvent>,
}

impl IndexEventStream {
    pub async fn next(&mut self) -> Option<IndexEvent> {
        use futures::StreamExt as _;
        self.receiver.next().await
    }
}

/// 索引服务诊断快照（状态/进度/规模）；不克隆完整索引数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexStats {
    pub status: IndexStatus,
    pub revision: u64,
    pub generation: u64,
    pub files: usize,
    pub text_files: usize,
    pub symbols: usize,
    pub pending_paths: usize,
    pub pending_full: bool,
    pub progress: ProgressSnapshot,
    pub origin: Option<IndexOrigin>,
}

struct IndexState {
    snapshot: IndexSnapshot,
    snapshot_exclusions: Arc<AnalysisExclusions>,
    status: IndexStatus,
    revision: u64,
    generation: u64,
    pending_upserts: std::collections::BTreeSet<PathBuf>,
    pending_removals: std::collections::BTreeSet<PathBuf>,
    pending_full: bool,
    progress: ProgressReporter,
    origin: Option<IndexOrigin>,
}

impl IndexState {
    fn new() -> Self {
        Self {
            snapshot: IndexSnapshot::new(),
            snapshot_exclusions: Arc::default(),
            status: IndexStatus::Idle,
            revision: 0,
            generation: 0,
            pending_upserts: std::collections::BTreeSet::new(),
            pending_removals: std::collections::BTreeSet::new(),
            pending_full: false,
            progress: ProgressReporter::new(),
            origin: None,
        }
    }
}

#[derive(Clone, Debug)]
enum IndexTaskOutputKind {
    Full {
        snapshot: IndexSnapshot,
        exclusions: Arc<AnalysisExclusions>,
        origin: IndexOrigin,
    },
    Incremental {
        patches: Vec<IndexPatch>,
    },
}

#[derive(Clone, Debug)]
struct IndexTaskOutput {
    kind: IndexTaskOutputKind,
}

struct IndexServiceInner {
    root: Option<PathBuf>,
    cache: CacheManager,
    tasks: TaskService,
    readiness: ReadinessTracker,
    own_bus: MessageBus,
    bus: RefCell<Option<MessageBus>>,
    vfs: RefCell<Option<VfsService>>,
    settings: RefCell<Option<SettingsService>>,
    model: RefCell<Option<Rc<ProjectModel>>>,
    excluded: RefCell<Vec<PathBuf>>,
    analysis_exclusions: RefCell<Arc<AnalysisExclusions>>,
    ignored_dir_names: RefCell<Vec<String>>,
    limits: RefCell<IndexLimits>,
    types: RefCell<IndexPathTypes>,
    syntax: RefCell<SyntaxRegistry>,
    psi: RefCell<Option<PsiService>>,
    state: RefCell<IndexState>,
    streams: RefCell<Vec<mpsc::UnboundedSender<IndexEvent>>>,
    subscriptions: RefCell<Vec<Subscription>>,
    active_handle: RefCell<Option<TaskHandle<IndexTaskOutput>>>,
    disposed: Cell<bool>,
}

/// Project 级索引服务；克隆共享同一状态。
#[derive(Clone)]
pub struct IndexService {
    inner: Rc<IndexServiceInner>,
}

impl IndexService {
    pub fn new(
        root: Option<PathBuf>,
        cache_dir: impl Into<PathBuf>,
        tasks: TaskService,
        readiness: ReadinessTracker,
    ) -> Self {
        Self {
            inner: Rc::new(IndexServiceInner {
                root,
                cache: CacheManager::new(cache_dir),
                tasks,
                readiness,
                own_bus: MessageBus::new(),
                bus: RefCell::new(None),
                vfs: RefCell::new(None),
                settings: RefCell::new(None),
                model: RefCell::new(None),
                excluded: RefCell::new(Vec::new()),
                analysis_exclusions: RefCell::new(Arc::default()),
                ignored_dir_names: RefCell::new(Vec::new()),
                limits: RefCell::new(IndexLimits::default()),
                types: RefCell::new(IndexPathTypes::default()),
                syntax: RefCell::new(SyntaxRegistry::new()),
                psi: RefCell::new(None),
                state: RefCell::new(IndexState::new()),
                streams: RefCell::new(Vec::new()),
                subscriptions: RefCell::new(Vec::new()),
                active_handle: RefCell::new(None),
                disposed: Cell::new(false),
            }),
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.inner.root.as_deref()
    }

    pub fn cache(&self) -> &CacheManager {
        &self.inner.cache
    }

    /// Current analysis/search rules shared with the editor and index workers.
    pub fn analysis_exclusions(&self) -> Arc<AnalysisExclusions> {
        Arc::clone(&self.inner.analysis_exclusions.borrow())
    }

    pub fn with_limits(self, limits: IndexLimits) -> Self {
        *self.inner.limits.borrow_mut() = limits;
        self
    }

    pub fn with_languages(self, types: IndexPathTypes) -> Self {
        *self.inner.types.borrow_mut() = types;
        self
    }

    /// 注入应用级语法注册表克隆句柄；后台构建/增量同步使用该句柄解析符号大纲。
    pub fn with_syntax_registry(self, syntax: SyntaxRegistry) -> Self {
        *self.inner.syntax.borrow_mut() = syntax;
        self
    }

    /// 注入工程级 PSI 服务；符号索引优先消费 PSI 快照/symbols，缺 provider 时回退 SyntaxRegistry。
    pub fn with_psi(self, psi: PsiService) -> Self {
        *self.inner.psi.borrow_mut() = Some(psi);
        self
    }

    /// 配置全量扫描时跳过的目录名（由应用级 `WorkspaceScanPolicy` 注入；默认空）。
    pub fn with_ignored_dir_names(
        self,
        names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let mut out = Vec::new();
        for name in names {
            let name = name.into().trim().to_ascii_lowercase();
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
        *self.inner.ignored_dir_names.borrow_mut() = out;
        self
    }

    pub fn ignored_dir_names(&self) -> Vec<String> {
        self.inner.ignored_dir_names.borrow().clone()
    }

    /// Project-model generated/excluded roots (for example build output) that outlines skip.
    pub fn excluded_paths(&self) -> Vec<PathBuf> {
        self.inner.excluded.borrow().clone()
    }

    pub fn with_vfs(self, vfs: VfsService) -> Self {
        if self.inner.bus.borrow().is_none() {
            *self.inner.bus.borrow_mut() = Some(vfs.message_bus().clone());
        }
        let weak = Rc::downgrade(&self.inner);
        let subscription = vfs.subscribe(move |event| {
            if let Some(inner) = weak.upgrade() {
                inner.on_vfs_event(event);
            }
        });
        self.inner.subscriptions.borrow_mut().push(subscription);
        *self.inner.vfs.borrow_mut() = Some(vfs);
        self
    }

    pub fn with_settings(self, settings: SettingsService) -> Self {
        if !settings.is_registered(analysis_exclusions::KEY) {
            analysis_exclusions::register_defaults(&settings, Vec::new())
                .expect("register neutral analysis exclusions");
        }
        if !settings.is_registered(INDEX_MAX_FILE_BYTES_KEY) {
            let _ = settings.register(&index_max_file_bytes_key());
        }
        if let Ok(value) = settings.get(&index_max_file_bytes_key()) {
            self.inner.limits.borrow_mut().max_file_bytes = value;
        }
        let weak = Rc::downgrade(&self.inner);
        let subscription = settings.subscribe(move |event| {
            if let Some(inner) = weak.upgrade() {
                inner.on_settings_changed(event);
            }
        });
        self.inner.subscriptions.borrow_mut().push(subscription);
        *self.inner.settings.borrow_mut() = Some(settings);
        self.inner.refresh_analysis_exclusions();
        self
    }

    pub fn with_model(self, model: Rc<ProjectModel>, bus: &MessageBus) -> Self {
        *self.inner.bus.borrow_mut() = Some(bus.clone());
        *self.inner.model.borrow_mut() = Some(Rc::clone(&model));
        self.inner.refresh_excluded();
        let weak = Rc::downgrade(&self.inner);
        let subscription = bus.subscribe(
            &PROJECT_MODEL_CHANGED,
            move |_event: &ProjectModelChange| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_model_changed();
                }
            },
        );
        self.inner.subscriptions.borrow_mut().push(subscription);
        self
    }

    pub fn event_stream(&self) -> IndexEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.streams.borrow_mut().push(sender);
        IndexEventStream { receiver }
    }

    pub fn subscribe(&self, handler: impl Fn(&IndexEvent) + 'static) -> Subscription {
        self.inner.event_bus().subscribe(&INDEX_EVENTS, handler)
    }

    /// 启动索引：优先读取与当前 schema/工程根匹配的缓存，缺失或失效时后台全量构建。
    pub fn start(&self, runtime: &Runtime) {
        let Some(root) = self.inner.root.clone() else {
            return;
        };
        self.start_full_task(runtime, root, true);
    }

    /// 强制后台全量重建（跳过并清理旧缓存）。
    pub fn rebuild(&self, runtime: &Runtime) {
        let Some(root) = self.inner.root.clone() else {
            return;
        };
        let _ = self.inner.cache.clear();
        self.start_full_task(runtime, root, false);
    }

    /// 应用待处理的失效变更：全量失效触发重建，否则后台增量同步脏路径。
    /// 返回是否真的启动了任务。
    pub fn flush(&self, runtime: &Runtime) -> bool {
        let Some(root) = self.inner.root.clone() else {
            return false;
        };
        if self.inner.disposed.get() {
            return false;
        }
        let pending = {
            let state = self.inner.state.borrow();
            if state.pending_full {
                Some((true, Vec::new(), Vec::new()))
            } else if !state.pending_upserts.is_empty() || !state.pending_removals.is_empty() {
                Some((
                    false,
                    state.pending_upserts.iter().cloned().collect::<Vec<_>>(),
                    state.pending_removals.iter().cloned().collect::<Vec<_>>(),
                ))
            } else {
                None
            }
        };
        match pending {
            Some((true, _, _)) => {
                self.start_full_task(runtime, root, false);
                true
            }
            Some((false, upserts, removals)) => {
                self.start_incremental_task(runtime, upserts, removals);
                true
            }
            None => false,
        }
    }

    /// 取消正在进行的构建/同步任务；未完成的结果会被 generation 校验丢弃。
    pub fn cancel(&self) {
        self.inner.active_handle.borrow_mut().take();
        let mut state = self.inner.state.borrow_mut();
        state.generation = state.generation.wrapping_add(1).max(1);
        if state.status.is_busy() {
            state.status = if state.snapshot.is_empty() && state.revision == 0 {
                IndexStatus::Idle
            } else {
                IndexStatus::Ready
            };
        }
    }

    /// 清空内存索引与磁盘缓存，回到 Idle。
    pub fn reset(&self) {
        self.inner.active_handle.borrow_mut().take();
        let (revision, files, symbols) = {
            let mut state = self.inner.state.borrow_mut();
            state.generation = state.generation.wrapping_add(1).max(1);
            state.snapshot = IndexSnapshot::new();
            state.revision = state.revision.wrapping_add(1).max(1);
            state.status = IndexStatus::Idle;
            state.pending_full = false;
            state.pending_upserts.clear();
            state.pending_removals.clear();
            state.origin = None;
            state.progress = ProgressReporter::new();
            (state.revision, 0, 0)
        };
        let _ = self.inner.cache.clear();
        self.emit_event(IndexEvent::Updated {
            revision,
            files,
            symbols,
        });
    }

    pub fn clear_cache(&self) -> Result<bool, CacheError> {
        self.inner.cache.clear()
    }

    /// 将当前内存快照写入磁盘缓存（例如增量同步后的补齐）。
    pub fn persist_cache(&self) -> Result<(), CacheError> {
        let Some(root) = self.inner.root.as_ref() else {
            return Ok(());
        };
        let state = self.inner.state.borrow();
        self.inner
            .cache
            .save_matching(root, &state.snapshot, &state.snapshot_exclusions)
    }

    /// 工程/插件被释放时取消任务并断开事件订阅。
    pub fn dispose(&self) {
        self.inner.disposed.set(true);
        self.inner.active_handle.borrow_mut().take();
        self.inner.subscriptions.borrow_mut().clear();
        self.inner.streams.borrow_mut().clear();
        let mut state = self.inner.state.borrow_mut();
        state.generation = state.generation.wrapping_add(1).max(1);
        state.status = IndexStatus::Idle;
    }

    /// 直接同步更新单个文件的索引（用于已持有文本的调用方与测试）。
    pub fn update_file_text(&self, path: &Path, text: &str) -> bool {
        let Some(root) = self.inner.root.as_ref() else {
            return false;
        };
        if !path.starts_with(root) || self.inner.is_excluded(path) {
            return false;
        }
        let limits = self.inner.limits.borrow().clone();
        let types = self.inner.types.borrow().clone();
        let syntax = self.inner.syntax.borrow().clone();
        let psi = self.inner.psi.borrow().clone();
        let parts = index_file_parts(
            path,
            text.len() as u64,
            Some(text),
            &limits,
            &types,
            &syntax,
            psi.as_ref(),
        );
        self.cancel();
        let (revision, files, symbols) = {
            let mut state = self.inner.state.borrow_mut();
            state.snapshot.upsert_parts(parts);
            state.revision = state.revision.wrapping_add(1).max(1);
            state.origin = Some(IndexOrigin::Manual);
            state.status = IndexStatus::Ready;
            (
                state.revision,
                state.snapshot.file_count_internal(),
                state.snapshot.symbol_count(),
            )
        };
        let _ = self.inner.cache.clear();
        self.emit_event(IndexEvent::Updated {
            revision,
            files,
            symbols,
        });
        true
    }

    /// 直接同步移除单个文件条目（用于删除事件或测试）。
    pub fn remove_file(&self, path: &Path) -> bool {
        if !self.inner.state.borrow().snapshot.files.contains_key(path) {
            return false;
        }
        if let Some(psi) = self.inner.psi.borrow().clone() {
            psi.remove_file(path);
        }
        self.cancel();
        let (revision, files, symbols) = {
            let mut state = self.inner.state.borrow_mut();
            let removed = state.snapshot.remove_path(path);
            if !removed {
                return false;
            }
            state.revision = state.revision.wrapping_add(1).max(1);
            state.origin = Some(IndexOrigin::Manual);
            (
                state.revision,
                state.snapshot.file_count_internal(),
                state.snapshot.symbol_count(),
            )
        };
        let _ = self.inner.cache.clear();
        self.emit_event(IndexEvent::Updated {
            revision,
            files,
            symbols,
        });
        true
    }

    /// 用 LSP `workspace/symbol` 结果替换符号索引的 LSP 覆盖层（仅保留工程根内、未被排除的路径）。
    ///
    /// 语法大纲符号保持不变；同文件同位置的 LSP 条目会在 [`IndexSnapshot::symbols_for`] 中覆盖语法条目，
    /// 搜索时按 `(路径, 名称, 起始位置)` 去重。返回实际入库的符号数量。
    pub fn apply_lsp_workspace_symbols(
        &self,
        symbols: impl IntoIterator<Item = WorkspaceSymbol>,
    ) -> usize {
        let Some(root) = self.inner.root.clone() else {
            return 0;
        };
        let mut grouped: BTreeMap<PathBuf, Vec<SymbolIndexEntry>> = BTreeMap::new();
        for symbol in symbols {
            let path = symbol.location.path;
            if !path.starts_with(&root) || self.inner.is_excluded(&path) {
                continue;
            }
            let range = symbol.location.range;
            grouped
                .entry(path.clone())
                .or_default()
                .push(SymbolIndexEntry {
                    path,
                    name: symbol.name,
                    detail: symbol.detail,
                    kind: symbol.kind,
                    range,
                    selection_range: range,
                });
        }
        let applied = grouped.values().map(Vec::len).sum();
        let (revision, files, symbols) = {
            let mut state = self.inner.state.borrow_mut();
            let changed = state.snapshot.replace_lsp_symbols(grouped);
            if changed {
                state.revision = state.revision.wrapping_add(1).max(1);
            }
            (
                state.revision,
                state.snapshot.file_count_internal(),
                state.snapshot.symbol_count(),
            )
        };
        self.emit_event(IndexEvent::Updated {
            revision,
            files,
            symbols,
        });
        applied
    }

    /// 清空 LSP 符号覆盖层（语言服务器重启/工程切换时调用）；返回是否有变更。
    pub fn clear_lsp_symbols(&self) -> bool {
        let (changed, revision, files, symbols) = {
            let mut state = self.inner.state.borrow_mut();
            let changed = state.snapshot.clear_lsp_symbols();
            if changed {
                state.revision = state.revision.wrapping_add(1).max(1);
            }
            (
                changed,
                state.revision,
                state.snapshot.file_count_internal(),
                state.snapshot.symbol_count(),
            )
        };
        if changed {
            self.emit_event(IndexEvent::Updated {
                revision,
                files,
                symbols,
            });
        }
        changed
    }

    pub fn status(&self) -> IndexStatus {
        self.inner.state.borrow().status.clone()
    }

    pub fn revision(&self) -> u64 {
        self.inner.state.borrow().revision
    }

    pub fn origin(&self) -> Option<IndexOrigin> {
        self.inner.state.borrow().origin
    }

    pub fn progress(&self) -> ProgressSnapshot {
        self.inner.state.borrow().progress.snapshot()
    }

    pub fn stats(&self) -> IndexStats {
        let state = self.inner.state.borrow();
        IndexStats {
            status: state.status.clone(),
            revision: state.revision,
            generation: state.generation,
            files: state.snapshot.file_count_internal(),
            text_files: state.snapshot.text_count(),
            symbols: state.snapshot.symbol_count(),
            pending_paths: state.pending_upserts.len() + state.pending_removals.len(),
            pending_full: state.pending_full,
            progress: state.progress.snapshot(),
            origin: state.origin,
        }
    }

    pub fn snapshot(&self) -> IndexSnapshot {
        self.inner.state.borrow().snapshot.clone()
    }

    /// 在主线程借用当前快照执行只读查询（避免整体克隆索引）。
    pub fn query_snapshot<R>(&self, query: impl FnOnce(&IndexSnapshot) -> R) -> R {
        query(&self.inner.state.borrow().snapshot)
    }

    pub fn file_count(&self) -> usize {
        self.inner.state.borrow().snapshot.file_count_internal()
    }

    pub fn symbol_count(&self) -> usize {
        self.inner.state.borrow().snapshot.symbol_count()
    }

    pub fn file(&self, path: &Path) -> Option<FileIndexEntry> {
        self.inner.state.borrow().snapshot.file(path)
    }

    pub fn search_files(&self, query: &str, limit: usize) -> Vec<FileIndexEntry> {
        self.inner
            .state
            .borrow()
            .snapshot
            .search_files(query, limit)
    }

    pub fn search_text(&self, query: &str, limit: usize) -> Vec<TextSearchHit> {
        self.inner.state.borrow().snapshot.search_text(query, limit)
    }

    pub fn search_symbols(&self, query: &str, limit: usize) -> Vec<SymbolIndexEntry> {
        self.inner
            .state
            .borrow()
            .snapshot
            .search_symbols(query, limit)
    }

    pub fn symbols_for(&self, path: &Path) -> Vec<SymbolIndexEntry> {
        self.inner.state.borrow().snapshot.symbols_for(path)
    }

    fn emit_event(&self, event: IndexEvent) {
        self.inner.emit_event(event);
    }

    fn start_full_task(&self, runtime: &Runtime, root: PathBuf, allow_cache: bool) {
        if self.inner.disposed.get() {
            return;
        }
        self.inner.active_handle.borrow_mut().take();
        let limits = self.inner.limits.borrow().clone();
        let types = self.inner.types.borrow().clone();
        let syntax = self.inner.syntax.borrow().clone();
        let psi = self.inner.psi.borrow().clone();
        let excluded = self.inner.excluded.borrow().clone();
        let ignored_dir_names = self.inner.ignored_dir_names.borrow().clone();
        let reporter = ProgressReporter::new();
        reporter.set_stage("准备建立索引");
        let (generation, label) = {
            let mut state = self.inner.state.borrow_mut();
            state.generation = state.generation.wrapping_add(1).max(1);
            state.status = IndexStatus::Building;
            state.pending_full = false;
            state.pending_upserts.clear();
            state.pending_removals.clear();
            state.progress = reporter.clone();
            (
                state.generation,
                if allow_cache {
                    "加载工程索引"
                } else {
                    "重建工程索引"
                },
            )
        };
        let guard = self.inner.readiness.begin(ReadinessKind::Indexing);
        let cache = self.inner.cache.clone();
        let request = IndexBuildRequest {
            root,
            excluded,
            analysis_exclusions: Arc::clone(&self.inner.analysis_exclusions.borrow()),
            ignored_dir_names,
            limits,
            types,
            syntax,
            psi,
        };
        let service = self.clone();
        let handle = self.inner.tasks.spawn_with_completion(
            runtime,
            label,
            move |cancel, task_progress| {
                let reporter = reporter.clone();
                reporter.mirror_to(task_progress);
                let cache = cache.clone();
                let request = request.clone();
                async move {
                    if allow_cache {
                        reporter.set_stage("读取索引缓存");
                        cancel.check()?;
                        match cache.load_matching(&request.root, Some(&request.analysis_exclusions))
                        {
                            Ok(Some(snapshot)) => {
                                let files = snapshot.file_count_internal() as u64;
                                reporter.set_stage("完成");
                                reporter.set_progress(files, Some(files));
                                return Ok(IndexTaskOutput {
                                    kind: IndexTaskOutputKind::Full {
                                        snapshot,
                                        exclusions: request.analysis_exclusions,
                                        origin: IndexOrigin::Cache,
                                    },
                                });
                            }
                            Ok(None) => {}
                            Err(_) => {
                                let _ = cache.clear();
                            }
                        }
                    }
                    let snapshot = build_index(&request, &cancel, &reporter)?;
                    reporter.set_stage("写入索引缓存");
                    let _ =
                        cache.save_matching(&request.root, &snapshot, &request.analysis_exclusions);
                    let files = snapshot.file_count_internal() as u64;
                    reporter.set_stage("完成");
                    reporter.set_progress(files, Some(files));
                    Ok(IndexTaskOutput {
                        kind: IndexTaskOutputKind::Full {
                            snapshot,
                            exclusions: request.analysis_exclusions,
                            origin: IndexOrigin::Disk,
                        },
                    })
                }
            },
            move |_app, result, outcome| {
                drop(guard);
                service.finish_task(generation, result.cloned(), outcome);
            },
        );
        *self.inner.active_handle.borrow_mut() = Some(handle);
        self.emit_event(IndexEvent::Started {
            generation,
            full: true,
        });
    }

    fn start_incremental_task(
        &self,
        runtime: &Runtime,
        upserts: Vec<PathBuf>,
        removals: Vec<PathBuf>,
    ) {
        if self.inner.disposed.get() {
            return;
        }
        self.inner.active_handle.borrow_mut().take();
        let limits = self.inner.limits.borrow().clone();
        let types = self.inner.types.borrow().clone();
        let syntax = self.inner.syntax.borrow().clone();
        let psi = self.inner.psi.borrow().clone();
        let reporter = ProgressReporter::new();
        reporter.set_stage("准备同步索引");
        let generation = {
            let mut state = self.inner.state.borrow_mut();
            state.generation = state.generation.wrapping_add(1).max(1);
            state.status = IndexStatus::Syncing;
            state.progress = reporter.clone();
            state.generation
        };
        let guard = self.inner.readiness.begin(ReadinessKind::Indexing);
        let service = self.clone();
        let handle = self.inner.tasks.spawn_with_completion(
            runtime,
            "同步工程索引",
            move |cancel, task_progress| {
                let reporter = reporter.clone();
                reporter.mirror_to(task_progress);
                async move {
                    let patches = build_incremental_patches(
                        &upserts,
                        &removals,
                        &limits,
                        &types,
                        &syntax,
                        psi.as_ref(),
                        &cancel,
                        &reporter,
                    )?;
                    reporter.set_stage("完成");
                    Ok(IndexTaskOutput {
                        kind: IndexTaskOutputKind::Incremental { patches },
                    })
                }
            },
            move |_app, result, outcome| {
                drop(guard);
                service.finish_task(generation, result.cloned(), outcome);
            },
        );
        *self.inner.active_handle.borrow_mut() = Some(handle);
        self.emit_event(IndexEvent::Started {
            generation,
            full: false,
        });
    }

    fn finish_task(&self, generation: u64, output: Option<IndexTaskOutput>, outcome: &TaskOutcome) {
        if self.inner.disposed.get() {
            return;
        }
        if self.inner.state.borrow().generation != generation {
            return;
        }
        match outcome {
            TaskOutcome::Done => {
                let Some(output) = output else {
                    return;
                };
                match output.kind {
                    IndexTaskOutputKind::Full {
                        snapshot,
                        exclusions,
                        origin,
                    } => {
                        let (revision, files, symbols) = {
                            let mut state = self.inner.state.borrow_mut();
                            let files = snapshot.file_count_internal();
                            let lsp_symbols: BTreeMap<PathBuf, Vec<SymbolIndexEntry>> =
                                std::mem::take(&mut state.snapshot.lsp_symbols)
                                    .into_iter()
                                    .filter(|(path, _)| snapshot.files.contains_key(path))
                                    .collect();
                            state.snapshot = snapshot;
                            state.snapshot_exclusions = exclusions;
                            state.snapshot.lsp_symbols = lsp_symbols;
                            let symbols = state.snapshot.symbol_count();
                            state.revision = state.revision.wrapping_add(1).max(1);
                            state.pending_full = false;
                            state.pending_upserts.clear();
                            state.pending_removals.clear();
                            state.status = IndexStatus::Ready;
                            state.origin = Some(origin);
                            state.progress.set_stage("完成");
                            state
                                .progress
                                .set_progress(files as u64, Some(files as u64));
                            (state.revision, files, symbols)
                        };
                        self.emit_event(IndexEvent::Finished {
                            generation,
                            full: true,
                            revision,
                            files,
                            symbols,
                            origin,
                        });
                    }
                    IndexTaskOutputKind::Incremental { patches } => {
                        let (revision, files, symbols, changed) = {
                            let mut state = self.inner.state.borrow_mut();
                            let mut changed = false;
                            for patch in patches {
                                match patch {
                                    IndexPatch::Upsert(parts) => {
                                        state.snapshot.upsert_parts(parts);
                                        changed = true;
                                    }
                                    IndexPatch::Remove { path } => {
                                        if let Some(psi) = self.inner.psi.borrow().clone() {
                                            psi.remove_file(&path);
                                        }
                                        if state.snapshot.remove_path(&path) {
                                            changed = true;
                                        }
                                    }
                                }
                            }
                            state.pending_full = false;
                            state.pending_upserts.clear();
                            state.pending_removals.clear();
                            if changed {
                                state.revision = state.revision.wrapping_add(1).max(1);
                            }
                            state.status = IndexStatus::Ready;
                            state.origin = Some(IndexOrigin::Incremental);
                            let files = state.snapshot.file_count_internal();
                            let symbols = state.snapshot.symbol_count();
                            state.progress.set_stage("完成");
                            state
                                .progress
                                .set_progress(files as u64, Some(files as u64));
                            (state.revision, files, symbols, changed)
                        };
                        if changed {
                            // 增量修改后旧缓存不再完整；标记失效，下次启动重建。
                            let _ = self.inner.cache.clear();
                        }
                        self.emit_event(IndexEvent::Finished {
                            generation,
                            full: false,
                            revision,
                            files,
                            symbols,
                            origin: IndexOrigin::Incremental,
                        });
                    }
                }
            }
            TaskOutcome::Cancelled => {
                let mut state = self.inner.state.borrow_mut();
                if state.generation == generation {
                    state.status = if state.snapshot.is_empty() && state.revision == 0 {
                        IndexStatus::Idle
                    } else {
                        IndexStatus::Ready
                    };
                }
            }
            TaskOutcome::Failed(message) => {
                {
                    let mut state = self.inner.state.borrow_mut();
                    if state.generation == generation {
                        state.status = IndexStatus::Failed(message.clone());
                    }
                }
                self.emit_event(IndexEvent::Failed {
                    generation,
                    message: message.clone(),
                });
            }
        }
    }
}

impl IndexServiceInner {
    fn event_bus(&self) -> MessageBus {
        self.bus
            .borrow()
            .clone()
            .unwrap_or_else(|| self.own_bus.clone())
    }

    fn emit_event(&self, event: IndexEvent) {
        self.event_bus().publish(&INDEX_EVENTS, &event);
        let mut streams = self.streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(event.clone()).is_ok());
    }

    fn refresh_excluded(&self) {
        if let Some(model) = self.model.borrow().as_ref() {
            let workspace = model.workspace();
            let mut excluded = collect_excluded(&workspace.snapshot);
            for path in &workspace.excluded_dirs {
                if !excluded.contains(path) {
                    excluded.push(path.clone());
                }
            }
            *self.excluded.borrow_mut() = excluded;
        }
    }

    fn refresh_analysis_exclusions(&self) -> bool {
        let (Some(root), Some(settings)) = (self.root.as_deref(), self.settings.borrow().clone())
        else {
            return false;
        };
        let next = AnalysisExclusions::for_root(root, &settings);
        let mut rules = self.analysis_exclusions.borrow_mut();
        if **rules == next {
            return false;
        }
        *rules = Arc::new(next);
        true
    }

    fn is_excluded(&self, path: &Path) -> bool {
        self.excluded
            .borrow()
            .iter()
            .any(|excluded| path.starts_with(excluded))
            || self
                .root
                .as_deref()
                .is_some_and(|root| self.analysis_exclusions.borrow().contains(root, path))
    }

    fn path_is_directory(&self, path: &Path) -> bool {
        let vfs = self.vfs.borrow().clone();
        vfs.is_some_and(|vfs| {
            vfs.metadata(path)
                .is_ok_and(|metadata| metadata.kind == FileKind::Directory)
        })
    }

    fn on_model_changed(&self) {
        if self.disposed.get() {
            return;
        }
        self.refresh_excluded();
        self.invalidate(Vec::new(), Vec::new(), true, Vec::new());
    }

    fn on_settings_changed(&self, event: &SettingsChanged) {
        if self.disposed.get() {
            return;
        }
        if event.key == analysis_exclusions::KEY {
            if self.refresh_analysis_exclusions() {
                self.invalidate(Vec::new(), Vec::new(), true, Vec::new());
            }
            return;
        }
        if !event.key.starts_with(INDEX_SETTINGS_PREFIX) {
            return;
        }
        if event.key == INDEX_MAX_FILE_BYTES_KEY {
            let settings = self.settings.borrow().clone();
            if let Some(settings) = settings
                && let Ok(value) = settings.get(&index_max_file_bytes_key())
            {
                self.limits.borrow_mut().max_file_bytes = value;
            }
        }
        self.invalidate(Vec::new(), Vec::new(), true, Vec::new());
    }

    fn on_vfs_event(&self, event: &VfsEvent) {
        if self.disposed.get() {
            return;
        }
        let Some(root) = self.root.as_ref() else {
            return;
        };
        let root_ignore = |path: &Path| {
            path.strip_prefix(root)
                .is_ok_and(|path| path == Path::new(analysis_exclusions::IGNORE_FILE))
        };
        let ignore_changed = match event {
            VfsEvent::Created { path, .. }
            | VfsEvent::Deleted { path, .. }
            | VfsEvent::Changed { path } => root_ignore(path),
            VfsEvent::Renamed { from, to } => root_ignore(from) || root_ignore(to),
            VfsEvent::Refreshed { path } => path == root || root_ignore(path),
        };
        if ignore_changed && self.refresh_analysis_exclusions() {
            self.invalidate(Vec::new(), Vec::new(), true, Vec::new());
            return;
        }
        let inside = |path: &Path| path.starts_with(root);
        match event {
            VfsEvent::Created { path, kind } => {
                if !inside(path) || self.is_excluded(path) {
                    return;
                }
                match kind {
                    FileKind::Directory => {
                        self.invalidate(Vec::new(), Vec::new(), true, vec![path.clone()]);
                    }
                    FileKind::File => {
                        let full = self.state.borrow().pending_full;
                        self.invalidate(vec![path.clone()], Vec::new(), full, vec![path.clone()]);
                    }
                }
            }
            VfsEvent::Deleted { path, kind } => {
                if !inside(path) || self.is_excluded(path) {
                    return;
                }
                match kind {
                    FileKind::Directory => {
                        self.invalidate(Vec::new(), Vec::new(), true, vec![path.clone()]);
                    }
                    FileKind::File => {
                        let full = self.state.borrow().pending_full;
                        self.invalidate(Vec::new(), vec![path.clone()], full, vec![path.clone()]);
                    }
                }
            }
            VfsEvent::Changed { path } => {
                if !inside(path) || self.is_excluded(path) {
                    return;
                }
                if self.path_is_directory(path) {
                    self.invalidate(Vec::new(), Vec::new(), true, vec![path.clone()]);
                } else {
                    let full = self.state.borrow().pending_full;
                    self.invalidate(vec![path.clone()], Vec::new(), full, vec![path.clone()]);
                }
            }
            VfsEvent::Renamed { from, to } => {
                if !inside(from) && !inside(to) {
                    return;
                }
                if self.path_is_directory(to) {
                    self.invalidate(Vec::new(), Vec::new(), true, vec![from.clone(), to.clone()]);
                    return;
                }
                let mut upserts = Vec::new();
                let mut removals = Vec::new();
                if inside(to) && !self.is_excluded(to) {
                    upserts.push(to.clone());
                }
                if inside(from) && !self.is_excluded(from) {
                    removals.push(from.clone());
                }
                if upserts.is_empty() && removals.is_empty() {
                    return;
                }
                let full = self.state.borrow().pending_full;
                self.invalidate(upserts, removals, full, vec![from.clone(), to.clone()]);
            }
            VfsEvent::Refreshed { path } => {
                if inside(path) && !self.is_excluded(path) {
                    self.invalidate(Vec::new(), Vec::new(), true, vec![path.clone()]);
                }
            }
        }
    }

    fn invalidate(
        &self,
        upserts: Vec<PathBuf>,
        removals: Vec<PathBuf>,
        full: bool,
        event_paths: Vec<PathBuf>,
    ) {
        if self.disposed.get() || self.root.is_none() {
            return;
        }
        self.active_handle.borrow_mut().take();
        let (revision, pending_full) = {
            let mut state = self.state.borrow_mut();
            state.generation = state.generation.wrapping_add(1).max(1);
            state.pending_full |= full;
            if full {
                state.pending_upserts.clear();
                state.pending_removals.clear();
            } else {
                for path in upserts {
                    state.pending_removals.remove(&path);
                    state.pending_upserts.insert(path);
                }
                for path in removals {
                    state.pending_upserts.remove(&path);
                    state.pending_removals.insert(path);
                }
            }
            state.status = if state.snapshot.is_empty() && state.revision == 0 {
                IndexStatus::Idle
            } else {
                IndexStatus::Ready
            };
            (state.revision, state.pending_full)
        };
        let event_paths = if event_paths.is_empty() && !full {
            let state = self.state.borrow();
            state
                .pending_upserts
                .iter()
                .chain(state.pending_removals.iter())
                .cloned()
                .collect()
        } else {
            event_paths
        };
        let event = IndexEvent::Invalidated {
            paths: event_paths,
            full: pending_full,
            revision,
        };
        self.emit_event(event);
    }
}

fn collect_excluded(snapshot: &crate::project_model::ProjectModelSnapshot) -> Vec<PathBuf> {
    let mut excluded = Vec::new();
    for module in &snapshot.modules {
        for content_root in &module.content_roots {
            excluded.extend(content_root.excluded.iter().cloned());
        }
    }
    excluded
}

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let file_types = context.app_service::<crate::file_types::FileTypeRegistry>();
    let languages = context.app_service::<crate::language::LanguageRegistry>();
    let scan_policy = context.app_service::<crate::scan_policy::WorkspaceScanPolicy>();
    let vfs = context.require::<VfsService>();
    let model = context.require::<ProjectModel>();
    let psi = context.require::<PsiService>();
    let index = IndexService::new(
        context.root.map(Path::to_path_buf),
        context.data_dir("cache"),
        context.tasks.clone(),
        context.readiness.clone(),
    )
    .with_vfs(vfs.as_ref().clone())
    .with_settings(context.settings_service.clone())
    .with_model(model, context.bus)
    .with_languages(IndexPathTypes::from_registries(&file_types, &languages))
    .with_syntax_registry(context.application.syntax_registry())
    .with_psi(psi.as_ref().clone())
    .with_ignored_dir_names(scan_policy.index_ignored_dir_names().iter().cloned());
    context.services.register(index.clone());
    context.on_dispose(move || index.dispose());
}
