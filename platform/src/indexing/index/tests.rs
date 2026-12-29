//! INF-P0.4a IndexService / CacheManager 契约测试。

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use std::sync::Arc;

use crate::language::{
    DocumentSymbol, LineColumn, OutlineKind, SyntaxError, SyntaxLanguage, SyntaxRegistry,
    SyntaxSnapshot, TextRange, analysis_exclusions,
};
use crate::plugin::PluginId;
use crate::test_support::gpui_runtime as test_rt;
use gpui_kit::TestAppContext;

use crate::application::Application;
use crate::index::{
    CacheError, CacheManager, FileIndex, INDEX_CACHE_FILE, INDEX_CACHE_SCHEMA_VERSION,
    INDEX_MAX_FILE_BYTES_KEY, IndexEvent, IndexLimits, IndexOrigin, IndexPathTypes, IndexService,
    IndexStatus, SymbolIndex, TextIndex, TextSearchHit, index_max_file_bytes_key,
};
use crate::project_model::{ContentRoot, Module, ModuleKind, ProjectModel, ProjectModelSnapshot};
use crate::readiness::ReadinessTracker;
use crate::settings::SettingScope;
use crate::tasks::TaskService;
use crate::vfs::FileType;

struct LineFunctionGrammar;

impl SyntaxLanguage for LineFunctionGrammar {
    fn parse(&self, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
        let mut snapshot = SyntaxSnapshot::empty("test-syntax");
        for (line_index, line) in text.lines().enumerate() {
            let Some(start) = line.find("fn ") else {
                continue;
            };
            let rest = &line[start + 3..];
            let name: String = rest
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .collect();
            if name.is_empty() {
                continue;
            }
            let line_index = line_index as u32;
            let start_char = (line[..start].chars().count() + 3) as u32;
            let end_char = start_char + name.chars().count() as u32;
            let range = TextRange::new(
                LineColumn::new(line_index, start_char),
                LineColumn::new(line_index, end_char),
            );
            snapshot.outline.push(DocumentSymbol {
                name,
                detail: None,
                kind: OutlineKind::Function,
                range,
                selection_range: range,
                children: Vec::new(),
            });
        }
        Ok(snapshot)
    }
}

fn test_syntax() -> SyntaxRegistry {
    let registry = SyntaxRegistry::new();
    registry.register_owned(
        PluginId("test-index"),
        "test-syntax",
        Arc::new(LineFunctionGrammar),
    );
    registry
}

fn test_types() -> IndexPathTypes {
    use crate::file_types::{FileTypeDescriptor, FileTypeRegistry};
    use crate::language::{LanguageDescriptor, LanguageRegistry};

    let file_types = FileTypeRegistry::new();
    for (id, extension) in [("rust", "rs"), ("text", "txt")] {
        file_types
            .register(FileTypeDescriptor::new(id, id).with_extension(extension))
            .expect("注册测试文件类型");
    }
    file_types
        .register(FileTypeDescriptor::new("unknown", "Unknown"))
        .expect("注册兜底类型");
    let languages = LanguageRegistry::new();
    languages
        .register(
            LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
                .with_syntax("test-syntax"),
        )
        .expect("注册测试语法语言");
    languages
        .register(LanguageDescriptor::new(
            "text",
            "Plain Text",
            [FileType::new("text")],
        ))
        .expect("注册测试文本语言");
    IndexPathTypes::from_registries(&file_types, &languages)
}

fn install_test_types(app: &Application) {
    use crate::file_types::{FileTypeDescriptor, FileTypeRegistry};
    use crate::language::{LanguageDescriptor, LanguageRegistry};

    app.syntax_registry().register_owned(
        PluginId("test-index"),
        "test-syntax",
        Arc::new(LineFunctionGrammar),
    );
    let file_types = app
        .services()
        .get::<FileTypeRegistry>()
        .expect("FileTypeRegistry");
    for descriptor in [
        FileTypeDescriptor::new("rust", "Rust").with_extension("rs"),
        FileTypeDescriptor::new("text", "Text").with_extension("txt"),
        FileTypeDescriptor::new("unknown", "Unknown"),
    ] {
        file_types.register(descriptor).expect("注册测试文件类型");
    }
    let languages = app
        .services()
        .get::<LanguageRegistry>()
        .expect("LanguageRegistry");
    languages
        .register(
            LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
                .with_syntax("test-syntax"),
        )
        .expect("注册测试语言");
    languages
        .register(LanguageDescriptor::new(
            "text",
            "Plain Text",
            [FileType::new("text")],
        ))
        .expect("注册文本语言");
}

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
    .with_languages(test_types())
    .with_syntax_registry(test_syntax())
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
            service.start(&test_rt::runtime(cx));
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
    assert_eq!(files[0].file_type, FileType::new("rust"));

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
    cx.update(|cx| service.start(&test_rt::runtime(cx)));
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
    cx.update(|cx| cancelled.start(&test_rt::runtime(cx)));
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
        &test_types(),
        &test_syntax(),
        None,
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
    cx.update(|cx| first_project.index().start(&test_rt::runtime(cx)));
    cx.run_until_parked();
    assert_eq!(first_project.index().origin(), Some(IndexOrigin::Disk));
    let cache_path = config
        .join("cache")
        .join(first_project.id().to_string())
        .join(INDEX_CACHE_FILE);
    assert!(cache_path.is_file());
    drop(first_project);
    drop(first_app);

    // 删除源文件后重启：有效缓存仍恢复出旧索引，证明走的是缓存而不是重建。
    std::fs::remove_file(&source).expect("删除源文件");
    let second_app = Application::new(&config);
    let second_project = second_app.open_folder(&root).expect("重开工程");
    cx.update(|cx| second_project.index().start(&test_rt::runtime(cx)));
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
    cx.update(|cx| third_project.index().start(&test_rt::runtime(cx)));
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
fn analysis_exclusion_cache_rebuilds_when_a_root_ignore_file_replaces_defaults(
    cx: &mut TestAppContext,
) {
    let dir = TestDir::new("analysis-exclusion-cache");
    let root = dir.path.join("project");
    let generated = write_file(&root, "target/generated.rs", "fn generated() {}\n");
    let example = write_file(&root, "examples/example.rs", "fn example() {}\n");
    let custom = write_file(&root, "custom.rs", "fn custom() {}\n");
    let config = dir.path.join("config");
    let start = |cx: &mut TestAppContext| {
        let app = Application::new(&config);
        analysis_exclusions::register_defaults(app.settings_service(), vec!["/target/".to_owned()])
            .unwrap();
        let project = app.open_folder(&root).unwrap();
        cx.update(|cx| project.index().start(&test_rt::runtime(cx)));
        cx.run_until_parked();
        (app, project)
    };
    let (app, project) = start(cx);
    assert!(project.index().file(&generated).is_none());
    assert!(project.index().file(&example).is_some());
    assert!(project.index().file(&custom).is_some());
    let mut patterns = analysis_exclusions::load_patterns(app.settings_service());
    patterns.push("custom.rs".to_owned());
    app.settings_service()
        .set_raw(
            analysis_exclusions::KEY,
            SettingScope::Application,
            serde_json::json!(patterns),
        )
        .unwrap();
    drop(project);
    drop(app);

    let (app, project) = start(cx);
    assert!(
        project
            .index()
            .analysis_exclusions()
            .contains(&root, &custom)
    );
    assert!(project.index().file(&custom).is_none());
    drop(project);
    drop(app);

    let ignore = write_file(&root, ".analysisignore", "# Project policy\n/examples/\n");
    let (_app, project) = start(cx);
    let index = project.index();
    assert_eq!(
        index.origin(),
        Some(IndexOrigin::Disk),
        "cache must not hide newly included paths"
    );
    assert!(index.file(&generated).is_some());
    assert!(index.file(&example).is_none());
    assert!(index.file(&custom).is_some());

    project.vfs().delete(&ignore).unwrap();
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
    cx.run_until_parked();
    assert!(index.file(&generated).is_none());
    assert!(index.file(&example).is_some());
    assert!(index.file(&custom).is_none());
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
    install_test_types(&app);
    let project = app.open_folder(&root).expect("打开工程");
    let index = project.index().clone();
    cx.update(|cx| index.start(&test_rt::runtime(cx)));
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
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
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
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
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
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
    cx.run_until_parked();
    assert!(index.file(&added).is_none());
    assert!(index.file(&moved).is_some());
    assert!(
        index
            .file(&moved)
            .is_some_and(|entry| entry.file_type == FileType::new("rust"))
    );

    // 删除文件 → 增量移除。
    project.vfs().delete(&moved).expect("删除");
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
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
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
    cx.run_until_parked();
    assert!(index.file(&build_file).is_none());
    assert_eq!(index.file_count(), 1);

    // Settings 变更（index.*）→ 全量失效并按新阈值重建。
    let key = index_max_file_bytes_key();
    assert!(project.settings_service().set(&key, 0).is_err());
    project.settings_service().set(&key, 8).expect("设置小阈值");
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
    cx.run_until_parked();
    assert_eq!(key.key(), INDEX_MAX_FILE_BYTES_KEY);
    assert!(
        index.snapshot().text_entry(&root.join("main.rs")).is_none(),
        "超过新阈值后不再建立文本索引"
    );
    assert_eq!(index.file_count(), 1);
}

#[test]
fn lsp_workspace_symbols_overlay_merges_into_symbol_search_and_clears_on_file_change() {
    use crate::language::{Location, OutlineKind, TextRange, WorkspaceSymbol};

    let dir = TestDir::new("lsp-symbols");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    let source = root.join("lib.rs");
    let index = IndexService::new(
        Some(root.clone()),
        root.join("cache"),
        TaskService::new(),
        ReadinessTracker::new(),
    )
    .with_languages(test_types())
    .with_syntax_registry(test_syntax());
    assert!(index.update_file_text(&source, "fn syntax_fn() {}\n"));
    let syntax = index.symbols_for(&source);
    assert_eq!(syntax.len(), 1);
    let syntax_range = syntax[0].selection_range;

    let applied = index.apply_lsp_workspace_symbols([
        WorkspaceSymbol {
            name: "syntax_fn".into(),
            detail: Some("LSP 精化".into()),
            kind: OutlineKind::Function,
            location: Location {
                path: source.clone(),
                range: syntax_range,
            },
        },
        WorkspaceSymbol {
            name: "lsp_only_symbol".into(),
            detail: Some("generated".into()),
            kind: OutlineKind::Macro,
            location: Location {
                path: source.clone(),
                range: TextRange::new(
                    crate::language::LineColumn::new(1, 0),
                    crate::language::LineColumn::new(1, 14),
                ),
            },
        },
        WorkspaceSymbol {
            name: "outside_symbol".into(),
            detail: None,
            kind: OutlineKind::Struct,
            location: Location {
                path: dir.path.join("outside.rs"),
                range: TextRange::default(),
            },
        },
    ]);
    assert_eq!(applied, 2, "工程根外的 LSP 符号应被过滤");
    let symbols = index.symbols_for(&source);
    assert_eq!(symbols.len(), 2, "同位置 LSP 条目覆盖语法条目而不是重复");
    let syntax_fn = symbols
        .iter()
        .find(|symbol| symbol.name == "syntax_fn")
        .expect("语法/LSP 合并条目");
    assert_eq!(syntax_fn.detail.as_deref(), Some("LSP 精化"));
    assert_eq!(syntax_fn.kind, OutlineKind::Function, "覆盖保留 LSP 元数据");
    let lsp_only = index.search_symbols("lsp_only", 10);
    assert_eq!(lsp_only.len(), 1);
    assert_eq!(lsp_only[0].detail.as_deref(), Some("generated"));
    assert_eq!(lsp_only[0].kind, OutlineKind::Macro);
    assert!(index.search_symbols("outside", 10).is_empty());
    assert_eq!(index.symbol_count(), 2);

    // 文件内容更新：旧 LSP 覆盖层对该路径失效，语法符号重新建立。
    assert!(index.update_file_text(&source, "fn syntax_fn() {}\nfn second() {}\n"));
    assert!(index.search_symbols("lsp_only", 10).is_empty());
    assert_eq!(index.symbol_count(), 2, "syntax_fn + second 两条语法符号");

    // 重新应用后 clear 清空覆盖层但保留语法符号。
    assert!(
        index.apply_lsp_workspace_symbols([WorkspaceSymbol {
            name: "lsp_only_symbol".into(),
            detail: None,
            kind: OutlineKind::Macro,
            location: Location {
                path: source.clone(),
                range: TextRange::default(),
            },
        }]) == 1
    );
    assert_eq!(index.symbol_count(), 3);
    assert!(index.clear_lsp_symbols());
    assert!(!index.clear_lsp_symbols());
    assert!(index.search_symbols("lsp_only", 10).is_empty());
    assert_eq!(index.symbol_count(), 2);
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

#[gpui_kit::test]
fn full_build_uses_configured_directory_filter_and_default_is_neutral(cx: &mut TestAppContext) {
    let dir = TestDir::new("ignored-dirs");
    let project = dir.path.join("project");
    std::fs::create_dir_all(&project).expect("建工程根");
    write_file(&project, "src/main.rs", "fn main() {}\n");
    write_file(&project, ".cache/hidden.rs", "fn hidden() {}\n");
    write_file(&project, "node_modules/dep.rs", "fn dep() {}\n");

    let filtered = standalone_service(&project, IndexLimits::default())
        .with_ignored_dir_names([".cache", "NODE_MODULES"]);
    cx.update(|cx| filtered.start(&test_rt::runtime(cx)));
    cx.run_until_parked();
    assert_eq!(filtered.file_count(), 1);
    assert!(filtered.file(&project.join(".cache/hidden.rs")).is_none());
    assert!(
        filtered
            .file(&project.join("node_modules/dep.rs"))
            .is_none()
    );
    assert!(filtered.file(&project.join("src/main.rs")).is_some());

    let neutral_root = dir.path.join("neutral");
    std::fs::create_dir_all(&neutral_root).expect("建默认工程根");
    write_file(&neutral_root, "src/main.rs", "fn main() {}\n");
    write_file(&neutral_root, ".cache/hidden.rs", "fn hidden() {}\n");
    write_file(&neutral_root, "node_modules/dep.rs", "fn dep() {}\n");
    let neutral = standalone_service(&neutral_root, IndexLimits::default());
    assert!(neutral.ignored_dir_names().is_empty());
    cx.update(|cx| neutral.start(&test_rt::runtime(cx)));
    cx.run_until_parked();
    assert_eq!(
        neutral.file_count(),
        3,
        "平台未配置策略时不内置任何生态目录过滤"
    );
}

#[gpui_kit::test]
fn application_injects_scan_policy_into_index_and_local_history(cx: &mut TestAppContext) {
    use crate::scan_policy::WorkspaceScanPolicy;

    let dir = TestDir::new("app-policy");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    write_file(&root, "src/main.rs", "fn main() {}\n");
    write_file(&root, ".cache/hidden.rs", "fn hidden() {}\n");
    write_file(&root, "node_modules/dep.rs", "fn dep() {}\n");

    let app = Application::new(dir.path.join("config"));
    app.services().register(
        WorkspaceScanPolicy::new()
            .with_index_ignored_dir_names([".cache", "node_modules"])
            .with_local_history_ignored_dir_names([".cache"]),
    );
    install_test_types(&app);
    let project = app.open_folder(&root).expect("打开工程");
    let history = project.local_history();
    assert!(!history.revisions(&root.join("src/main.rs")).is_empty());
    assert!(history.revisions(&root.join(".cache/hidden.rs")).is_empty());
    assert!(
        !history
            .revisions(&root.join("node_modules/dep.rs"))
            .is_empty(),
        "本地历史策略与索引策略相互独立"
    );

    cx.update(|cx| project.index().start(&test_rt::runtime(cx)));
    cx.run_until_parked();
    assert_eq!(project.index().file_count(), 1);
    assert!(
        project
            .index()
            .file(&root.join(".cache/hidden.rs"))
            .is_none()
    );
    assert!(
        project
            .index()
            .file(&root.join("node_modules/dep.rs"))
            .is_none()
    );
    assert!(project.index().file(&root.join("src/main.rs")).is_some());
}

#[gpui_kit::test]
fn watcher_and_model_changes_keep_index_consistent_with_disk(cx: &mut TestAppContext) {
    let dir = TestDir::new("watcher-consistency");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    write_file(&root, "src/main.rs", "fn keep_symbol() {}\n");
    write_file(&root, "src/remove.rs", "fn remove_me() {}\n");
    write_file(&root, "ignored/hidden.rs", "fn hidden_symbol() {}\n");
    let config = dir.path.join("config");
    let app = Application::new(&config);
    install_test_types(&app);
    let project = app.open_folder(&root).expect("打开工程");
    let index = project.index().clone();
    cx.update(|cx| index.start(&test_rt::runtime(cx)));
    cx.run_until_parked();
    let root = project.root().expect("工程根").to_path_buf();
    assert_eq!(index.file_count(), 3);
    assert!(!index.search_symbols("hidden_symbol", 5).is_empty());

    let watcher = crate::vfs::VfsWatcher::new(project.vfs().clone());
    watcher.watch(&root).expect("监视工程根");

    // 外部文件系统改动只通过 watcher 事件进入索引服务。
    std::fs::write(
        root.join("src/main.rs"),
        "fn keep_symbol() {}\nfn updated_symbol() {}\n",
    )
    .expect("外部修改");
    std::fs::remove_file(root.join("src/remove.rs")).expect("外部删除");
    write_file(&root, "src/added.rs", "fn disk_added() {}\n");
    let events = watcher.poll_force().expect("扫描变更");
    assert!(
        events
            .iter()
            .any(|event| matches!(event, crate::vfs::VfsEvent::Changed { .. }))
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, crate::vfs::VfsEvent::Deleted { .. }))
    );
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
    cx.run_until_parked();
    assert!(
        index
            .search_symbols("updated_symbol", 5)
            .iter()
            .any(|s| s.path.ends_with("main.rs"))
    );
    assert!(index.search_symbols("remove_me", 5).is_empty());
    assert!(
        index
            .search_symbols("disk_added", 5)
            .iter()
            .any(|s| s.path.ends_with("added.rs"))
    );
    assert_eq!(
        index.file_count(),
        3,
        "main + added + 被忽略目录里的 hidden（模型尚未排除）"
    );

    // 工程模型排除 ignored 目录：全量失效重建后与模型范围一致。
    let model = project
        .services()
        .get::<ProjectModel>()
        .expect("ProjectModel 服务");
    model.replace(ProjectModelSnapshot {
        modules: vec![Module::new(
            "app",
            "app",
            ModuleKind::Executable,
            vec![ContentRoot::new(root.clone(), Vec::new()).with_excluded([root.join("ignored")])],
        )],
        ..ProjectModelSnapshot::default()
    });
    assert!(cx.update(|cx| index.flush(&test_rt::runtime(cx))));
    cx.run_until_parked();
    let tracked: std::collections::BTreeSet<PathBuf> = index
        .snapshot()
        .files()
        .into_iter()
        .map(|entry| entry.path)
        .collect();
    let expected: std::collections::BTreeSet<PathBuf> = walk_disk_files(&root)
        .into_iter()
        .filter(|path| !path.starts_with(root.join("ignored")))
        .collect();
    assert_eq!(tracked, expected, "索引文件集合必须与磁盘/模型范围一致");
    assert!(index.search_symbols("hidden_symbol", 5).is_empty());
    assert_eq!(index.file_count(), 2);
}

fn walk_disk_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[gpui_kit::test]
#[ignore = "规模基准：cargo test -p keyide-platform --lib scale_benchmark_10k_disk_files -- --ignored --nocapture"]
fn scale_benchmark_10k_disk_files(cx: &mut TestAppContext) {
    use std::time::Instant;

    let dir = TestDir::new("bench-10k");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    let create_start = Instant::now();
    for directory in 0..100 {
        let dir_path = root.join(format!("pkg{directory:03}"));
        std::fs::create_dir_all(&dir_path).expect("建分片目录");
        for file in 0..100 {
            let id = directory * 100 + file;
            std::fs::write(
                dir_path.join(format!("f{id:05}.rs")),
                format!("fn symbol_{id:05}() {{ let token_{id:05} = {id}; }}\n"),
            )
            .expect("写基准文件");
        }
    }
    let create_ms = create_start.elapsed().as_millis();
    let index = standalone_service(&root, IndexLimits::default());
    let build_start = Instant::now();
    cx.update(|cx| index.start(&test_rt::runtime(cx)));
    cx.run_until_parked();
    let build_ms = build_start.elapsed().as_millis();
    assert_eq!(index.file_count(), 10_000);
    let search_start = Instant::now();
    let files = index.search_files("f09999", 10);
    let file_ms = search_start.elapsed().as_micros();
    let search_start = Instant::now();
    let text = index.search_text("token_05000", 10);
    let text_ms = search_start.elapsed().as_micros();
    let search_start = Instant::now();
    let symbols = index.search_symbols("symbol_04242", 10);
    let symbol_ms = search_start.elapsed().as_micros();
    assert_eq!(files.len(), 1);
    assert_eq!(text.len(), 1);
    assert_eq!(symbols.len(), 1);
    eprintln!(
        "scale_benchmark_10k_disk_files create_ms={create_ms} build_ms={build_ms} file_us={file_ms} text_us={text_ms} symbol_us={symbol_ms}"
    );
    assert!(build_ms < 60_000, "10k 文件构建预算 60s，实测 {build_ms}ms");
}

#[test]
#[ignore = "规模基准：cargo test -p keyide-platform --lib scale_benchmark_100k_snapshot -- --ignored --nocapture"]
fn scale_benchmark_100k_snapshot_queries_and_cancellation() {
    use std::collections::BTreeMap;
    use std::time::Instant;

    use crate::index::{FileIndexEntry, IndexSnapshot, SymbolIndexEntry, TextIndexEntry};
    use crate::language::{LineColumn, OutlineKind, TextRange};
    use crate::tasks::CancelToken;
    use crate::vfs::FileType;

    let mut snapshot = IndexSnapshot::new();
    let mut files = BTreeMap::new();
    let mut texts = BTreeMap::new();
    let mut symbols = BTreeMap::new();
    let build_start = Instant::now();
    for id in 0..100_000usize {
        let path = PathBuf::from(format!("pkg{:03}/file_{id:06}.rs", id / 100));
        files.insert(
            path.clone(),
            FileIndexEntry {
                path: path.clone(),
                name: format!("file_{id:06}.rs"),
                file_type: FileType::new("rust"),
                size: 128,
            },
        );
        texts.insert(
            path.clone(),
            TextIndexEntry {
                path: path.clone(),
                line_count: 2,
                word_count: 4,
                words: BTreeMap::from([
                    ("fn".to_owned(), vec![LineColumn::new(0, 0)]),
                    (format!("symbol_{id:06}"), vec![LineColumn::new(0, 3)]),
                    (format!("token_{id:06}"), vec![LineColumn::new(0, 21)]),
                ]),
            },
        );
        symbols.insert(
            path.clone(),
            vec![SymbolIndexEntry {
                path,
                name: format!("symbol_{id:06}"),
                detail: None,
                kind: OutlineKind::Function,
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 24)),
                selection_range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 17)),
            }],
        );
    }
    snapshot.files = files;
    snapshot.texts = texts;
    snapshot.symbols = symbols;
    let build_ms = build_start.elapsed().as_millis();

    let start = Instant::now();
    let file_hits = snapshot.search_files("file_099999", 10);
    let file_us = start.elapsed().as_micros();
    let start = Instant::now();
    let text_hits = snapshot.search_text("token_055555", 10);
    let text_us = start.elapsed().as_micros();
    let start = Instant::now();
    let symbol_hits = snapshot.search_symbols("symbol_088888", 10);
    let symbol_us = start.elapsed().as_micros();
    assert_eq!(file_hits.len(), 1);
    assert_eq!(text_hits.len(), 1);
    assert_eq!(symbol_hits.len(), 1);

    let cancelled = CancelToken::new();
    cancelled.cancel();
    let start = Instant::now();
    assert!(
        snapshot
            .search_files_scoped("", 10, |_| true, Some(&cancelled))
            .is_empty()
    );
    assert!(
        snapshot
            .search_text_scoped("token", 10, |_| true, Some(&cancelled))
            .is_empty()
    );
    assert!(
        snapshot
            .search_symbols_scoped("symbol", 10, |_| true, Some(&cancelled))
            .is_empty()
    );
    let cancelled_us = start.elapsed().as_micros();
    eprintln!(
        "scale_benchmark_100k_snapshot build_ms={build_ms} file_us={file_us} text_us={text_us} symbol_us={symbol_us} cancelled_us={cancelled_us}"
    );
    assert!(snapshot.file_count() == 100_000);
    assert!(snapshot.symbol_count() == 100_000);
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
