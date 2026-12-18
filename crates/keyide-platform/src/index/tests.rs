//! INF-P0.4a IndexService / CacheManager 契约测试。

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::TestAppContext;

use crate::application::Application;
use crate::index::{
    CacheError, CacheManager, FileIndex, INDEX_CACHE_SCHEMA_VERSION, INDEX_MAX_FILE_BYTES_KEY,
    IndexEvent, IndexLimits, IndexOrigin, IndexPathTypes, IndexService, IndexStatus, SymbolIndex,
    TextIndex, TextSearchHit, index_max_file_bytes_key,
};
use crate::project_model::{ContentRoot, Module, ModuleKind, ProjectModel, ProjectModelSnapshot};
use crate::readiness::ReadinessTracker;
use crate::tasks::TaskService;
use crate::vfs::FileType;

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(name: &str) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "keyide-platform-index-{}-{name}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("创建测试目录");
        Self { path }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        match std::fs::remove_dir_all(&self.path) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => eprintln!("清理测试目录 {} 失败: {err}", self.path.display()),
        }
    }
}

fn write_file(root: &Path, relative: &str, text: &str) -> PathBuf {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("创建父目录");
    }
    std::fs::write(&path, text).expect("写测试文件");
    path
}

fn standalone_service(root: &Path, limits: IndexLimits) -> IndexService {
    IndexService::new(
        Some(root.to_path_buf()),
        root.join("cache"),
        TaskService::new(),
        ReadinessTracker::new(),
    )
    .with_limits(limits)
    .with_languages(IndexPathTypes::builtin())
}

#[gpui_kit::test]
fn background_index_populates_file_text_and_symbol_queries(cx: &mut TestAppContext) {
    let dir = TestDir::new("queries");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    write_file(&root, "src/main.rs", "fn main() {\n    let hello = 1;\n}\n");
    write_file(&root, "notes.txt", "hello world\nsecond line\n");
    let service = standalone_service(&root, IndexLimits::default());
    let mut events = service.event_stream();
    let readiness = {
        let service = service.clone();
        cx.update(|cx| {
            service.start(cx);
            assert_eq!(service.status(), IndexStatus::Building);
            let stats = service.stats();
            assert_eq!(stats.files, 0, "构建完成前快照为空");
        });
        // 独立服务没有工程 Readiness；背景任务仍报告进行中状态。
        service.status()
    };
    assert_eq!(readiness, IndexStatus::Building);
    cx.run_until_parked();

    assert_eq!(service.status(), IndexStatus::Ready);
    assert_eq!(service.origin(), Some(IndexOrigin::Disk));
    assert_eq!(service.file_count(), 2);
    assert_eq!(service.stats().text_files, 2);
    assert!(service.symbol_count() >= 1);
    assert_eq!(service.progress().done, 2);
    assert_eq!(service.progress().total, Some(2));

    let files = service.search_files("main", 10);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "main.rs");
    assert_eq!(files[0].file_type, FileType::Rust);

    let text_hits: Vec<TextSearchHit> = service.search_text("hello", 10);
    assert_eq!(text_hits.len(), 2);
    let main_hit = text_hits
        .iter()
        .find(|hit| hit.path.ends_with("main.rs"))
        .expect("main.rs 命中");
    assert_eq!(main_hit.lines, vec![1]);

    let symbols = service.search_symbols("main", 10);
    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].name, "main");
    assert_eq!(symbols[0].kind, crate::language::OutlineKind::Function);

    // 三类查询契约均可在 trait object 下使用。
    let snapshot = service.snapshot();
    let file_index: &dyn FileIndex = &snapshot;
    let text_index: &dyn TextIndex = &snapshot;
    let symbol_index: &dyn SymbolIndex = &snapshot;
    assert_eq!(file_index.file_count(), 2);
    assert_eq!(
        text_index.search_text("world", 5)[0].path,
        root.join("notes.txt")
    );
    assert_eq!(
        symbol_index.search_symbols("main", 5)[0].path,
        root.join("src/main.rs")
    );

    // 事件流按顺序给出 Started / Finished。
    let event = futures::executor::block_on(events.next()).expect("Started 事件");
    assert!(matches!(event, IndexEvent::Started { full: true, .. }));
    let event = futures::executor::block_on(events.next()).expect("Finished 事件");
    assert!(matches!(
        event,
        IndexEvent::Finished {
            full: true,
            files: 2,
            origin: IndexOrigin::Disk,
            ..
        }
    ));
}

#[gpui_kit::test]
fn background_build_respects_limits_and_cancel_discards_results(cx: &mut TestAppContext) {
    let dir = TestDir::new("limits");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    write_file(
        &root,
        "large.rs",
        &format!("fn main() {{}}\n// {}", "x".repeat(128)),
    );
    write_file(&root, "long.txt", "short\n012345678901234567890123456789\n");
    std::fs::write(root.join("binary.txt"), [0xffu8, 0xfe, 0x00, 0x01]).expect("写二进制文件");
    write_file(&root, "small.rs", "fn tiny() {}\n");

    let limits = IndexLimits {
        max_file_bytes: 64,
        max_line_bytes: 12,
        max_files: 100,
        max_word_occurrences: 4,
    };
    let service = standalone_service(&root, limits);
    cx.update(|cx| service.start(cx));
    cx.run_until_parked();

    assert_eq!(service.status(), IndexStatus::Ready);
    assert_eq!(service.file_count(), 4);
    assert!(
        service.file(&root.join("large.rs")).is_some(),
        "超限文件仍保留文件索引条目"
    );
    assert!(
        service
            .file(&root.join("large.rs"))
            .is_some_and(|entry| entry.size > 64),
        "文件条目保留真实大小"
    );
    assert!(service.symbols_for(&root.join("large.rs")).is_empty());
    assert!(service.symbols_for(&root.join("binary.txt")).is_empty());
    let snapshot = service.snapshot();
    let long_entry = snapshot
        .text_entry(&root.join("long.txt"))
        .expect("long.txt 文本条目");
    assert!(long_entry.words.contains_key("short"));
    assert!(
        !long_entry.words.keys().any(|word| word.starts_with("0123")),
        "超长行跳过词项索引"
    );
    assert!(
        service
            .search_text("tiny", 5)
            .iter()
            .any(|hit| hit.path.ends_with("small.rs"))
    );

    // 启动后立即取消：任务结果不允许写回快照。
    let cancelled = standalone_service(&root, IndexLimits::default());
    cx.update(|cx| cancelled.start(cx));
    cancelled.cancel();
    cx.run_until_parked();
    assert_eq!(cancelled.status(), IndexStatus::Idle);
    assert_eq!(cancelled.file_count(), 0);
    assert_eq!(cancelled.origin(), None);
}

#[test]
fn cache_round_trips_validates_schema_and_clears() {
    let dir = TestDir::new("cache");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    write_file(&root, "lib.rs", "pub fn cached() {}\n");
    let cache_dir = dir.path.join("cache");
    let cache = CacheManager::new(&cache_dir);
    assert_eq!(cache.load(&root).expect("未写入缓存"), None);

    let mut snapshot = crate::index::IndexSnapshot::new();
    let parts = crate::index::build::index_file_parts(
        &root.join("lib.rs"),
        18,
        Some("pub fn cached() {}\n"),
        &IndexLimits::default(),
        &IndexPathTypes::builtin(),
    );
    snapshot.upsert_parts(parts);
    cache.save(&root, &snapshot).expect("写缓存");
    let loaded = cache.load(&root).expect("读缓存").expect("有缓存");
    assert_eq!(loaded, snapshot);
    assert_eq!(loaded.file_count(), 1);
    assert!(loaded.text_entry(&root.join("lib.rs")).is_some());

    // schema 版本不兼容与根路径不匹配都要被识别。
    let raw = std::fs::read_to_string(cache.cache_path()).expect("读缓存 JSON");
    let mut value: serde_json::Value = serde_json::from_str(&raw).expect("缓存 JSON");
    value["schema_version"] = serde_json::json!(INDEX_CACHE_SCHEMA_VERSION + 7);
    std::fs::write(cache.cache_path(), value.to_string()).expect("写坏版本");
    assert!(matches!(
        cache.load(&root),
        Err(CacheError::SchemaVersion { found, supported, .. })
            if found == INDEX_CACHE_SCHEMA_VERSION + 7 && supported == INDEX_CACHE_SCHEMA_VERSION
    ));

    cache.save(&root, &snapshot).expect("重写缓存");
    let other_root = dir.path.join("other-project");
    assert!(matches!(
        cache.load(&other_root),
        Err(CacheError::RootMismatch { .. })
    ));

    assert!(cache.clear().expect("清理缓存"));
    assert!(!cache.clear().expect("再次清理"));
    assert_eq!(cache.load(&root).expect("清理后读取"), None);
}

#[gpui_kit::test]
fn cache_is_reused_on_restart_and_incompatible_schema_forces_rebuild(cx: &mut TestAppContext) {
    let dir = TestDir::new("cache-service");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    let source = write_file(&root, "lib.rs", "pub fn cached() {}\n");
    let config = dir.path.join("config");

    let first_app = Application::new(&config);
    let first_project = first_app.open_folder(&root).expect("打开工程");
    cx.update(|cx| first_project.index().start(cx));
    cx.run_until_parked();
    assert_eq!(first_project.index().origin(), Some(IndexOrigin::Disk));
    assert!(first_project.index().cache().cache_path().is_file());
    let cache_path = first_project.index().cache().cache_path();
    drop(first_project);
    drop(first_app);

    // 删除源文件后重启：有效缓存仍恢复出旧索引，证明走的是缓存而不是重建。
    std::fs::remove_file(&source).expect("删除源文件");
    let second_app = Application::new(&config);
    let second_project = second_app.open_folder(&root).expect("重开工程");
    cx.update(|cx| second_project.index().start(cx));
    cx.run_until_parked();
    assert_eq!(second_project.index().origin(), Some(IndexOrigin::Cache));
    assert_eq!(second_project.index().file_count(), 1);
    assert_eq!(second_project.index().origin(), Some(IndexOrigin::Cache));

    // 破坏 schema 版本：丢弃缓存并重新扫描磁盘（源文件已删除，因此快照为空）并重写缓存。
    let raw = std::fs::read_to_string(&cache_path).expect("读缓存");
    let mut value: serde_json::Value = serde_json::from_str(&raw).expect("缓存 JSON");
    value["schema_version"] = serde_json::json!(999);
    std::fs::write(&cache_path, value.to_string()).expect("改 schema 版本");
    drop(second_project);
    drop(second_app);

    let third_app = Application::new(&config);
    let third_project = third_app.open_folder(&root).expect("再次打开工程");
    cx.update(|cx| third_project.index().start(cx));
    cx.run_until_parked();
    assert_eq!(third_project.index().origin(), Some(IndexOrigin::Disk));
    assert_eq!(third_project.index().file_count(), 0);
    let rewritten: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&cache_path).expect("读重写缓存"))
            .expect("重写缓存 JSON");
    assert_eq!(
        rewritten["schema_version"],
        serde_json::json!(INDEX_CACHE_SCHEMA_VERSION)
    );
}

#[gpui_kit::test]
fn vfs_project_model_and_settings_events_invalidate_and_flush_incrementally(
    cx: &mut TestAppContext,
) {
    let dir = TestDir::new("events");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    write_file(&root, "main.rs", "fn start() {}\n");
    write_file(&root, "build/generated.rs", "fn generated() {}\n");
    let config = dir.path.join("config");
    let app = Application::new(&config);
    let project = app.open_folder(&root).expect("打开工程");
    let index = project.index().clone();
    cx.update(|cx| index.start(cx));
    assert_eq!(
        project.readiness().state().kind,
        crate::readiness::ReadinessKind::Indexing,
        "构建期间接入工程 Readiness"
    );
    cx.run_until_parked();
    assert!(project.readiness().is_ready());
    assert_eq!(index.file_count(), 2);
    let root = project.root().expect("工程根").to_path_buf();
    let mut events = index.event_stream();

    // VFS 创建文件 → 失效事件 → 增量同步（父目录由外部准备好，只触发文件级事件）。
    let added = root.join("src/added.rs");
    std::fs::create_dir_all(root.join("src")).expect("创建 src 目录");
    project
        .vfs()
        .create_file(&added, "fn added_symbol() {}\n")
        .expect("创建文件");
    assert!(cx.update(|cx| index.flush(cx)));
    cx.run_until_parked();
    assert_eq!(index.origin(), Some(IndexOrigin::Incremental));
    assert_eq!(index.file_count(), 3);
    assert!(
        index
            .search_symbols("added_symbol", 5)
            .iter()
            .any(|s| s.path == added)
    );

    // 修改文件内容 → 增量同步替换旧词项/符号。
    project
        .vfs()
        .write_text(&added, "fn renamed_symbol() {}\n")
        .expect("改写文件");
    assert!(cx.update(|cx| index.flush(cx)));
    cx.run_until_parked();
    assert!(
        index
            .search_symbols("renamed_symbol", 5)
            .iter()
            .any(|s| s.path == added)
    );
    assert!(index.search_symbols("added_symbol", 5).is_empty());

    // 重命名文件 → 旧路径移除、新路径加入。
    let moved = root.join("src/moved.rs");
    project.vfs().rename(&added, &moved).expect("重命名");
    assert!(cx.update(|cx| index.flush(cx)));
    cx.run_until_parked();
    assert!(index.file(&added).is_none());
    assert!(index.file(&moved).is_some());
    assert!(
        index
            .file(&moved)
            .is_some_and(|entry| entry.file_type == FileType::Rust)
    );

    // 删除文件 → 增量移除。
    project.vfs().delete(&moved).expect("删除");
    assert!(cx.update(|cx| index.flush(cx)));
    cx.run_until_parked();
    assert!(index.file(&moved).is_none());
    assert!(index.search_symbols("renamed_symbol", 5).is_empty());

    // 工程模型排除 build 目录 → 全量失效并重建后移除被排除文件。
    let build_file = root.join("build/generated.rs");
    assert!(index.file(&build_file).is_some());
    let model = project
        .services()
        .get::<ProjectModel>()
        .expect("ProjectModel 服务");
    let snapshot = ProjectModelSnapshot {
        modules: vec![Module::new(
            "app",
            "app",
            ModuleKind::Executable,
            vec![ContentRoot::new(root.clone(), Vec::new()).with_excluded([root.join("build")])],
        )],
        ..ProjectModelSnapshot::default()
    };
    model.replace(snapshot);
    let invalidated = {
        let mut collected = Vec::new();
        while let Some(event) = poll_event(&mut events) {
            collected.push(event);
        }
        collected
    };
    assert!(
        invalidated
            .iter()
            .any(|event| matches!(event, IndexEvent::Invalidated { full: true, .. })),
        "模型变更应发出全量失效事件"
    );
    assert!(cx.update(|cx| index.flush(cx)));
    cx.run_until_parked();
    assert!(index.file(&build_file).is_none());
    assert_eq!(index.file_count(), 1);

    // Settings 变更（index.*）→ 全量失效并按新阈值重建。
    let key = index_max_file_bytes_key();
    assert!(project.settings_service().set(&key, 0).is_err());
    project.settings_service().set(&key, 8).expect("设置小阈值");
    assert!(cx.update(|cx| index.flush(cx)));
    cx.run_until_parked();
    assert_eq!(key.key(), INDEX_MAX_FILE_BYTES_KEY);
    assert!(
        index.snapshot().text_entry(&root.join("main.rs")).is_none(),
        "超过新阈值后不再建立文本索引"
    );
    assert_eq!(index.file_count(), 1);
}

#[test]
fn cache_manager_standalone_handles_corruption_and_missing_directory() {
    let dir = TestDir::new("corrupt");
    let cache = CacheManager::new(dir.path.join("missing-dir"));
    let root = dir.path.join("project");
    assert_eq!(cache.load(&root).expect("缓存目录缺失视为未命中"), None);
    assert!(!cache.clear().expect("没有缓存可清理"));

    let cache = CacheManager::new(&dir.path);
    std::fs::write(cache.cache_path(), "{ not valid json").expect("写坏缓存");
    assert!(matches!(cache.load(&root), Err(CacheError::Corrupt { .. })));
}

fn poll_event(stream: &mut crate::index::IndexEventStream) -> Option<IndexEvent> {
    use std::task::{Context, Poll, Waker};

    let mut future = Box::pin(stream.next());
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(event) => event,
        Poll::Pending => None,
    }
}
