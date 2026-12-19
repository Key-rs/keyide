//! INF-P0.4b 统一搜索模型 / SearchService / contributor 扩展点契约测试。

use std::cell::{Cell, RefCell};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::application::Application;
use crate::index::{IndexLimits, IndexPathTypes, IndexService};
use crate::plugin::{Plugin, PluginDescriptor, PluginHost};
use crate::readiness::ReadinessTracker;
use crate::tasks::TaskService;

fn test_types() -> IndexPathTypes {
    use std::sync::{Arc, Once};

    use crate::file_types::{FileTypeDescriptor, FileTypeRegistry};
    use crate::language::{
        DocumentSymbol, LanguageDescriptor, LanguageRegistry, LineColumn, OutlineKind,
        SyntaxEngine, SyntaxError, SyntaxLanguage, SyntaxSnapshot, TextRange,
    };
    use crate::vfs::FileType;

    static INIT: Once = Once::new();
    INIT.call_once(|| {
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
        SyntaxEngine::register_grammar("test-syntax", Arc::new(LineFunctionGrammar));
    });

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

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(name: &str) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "keyide-platform-search-{}-{name}-{id}",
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

struct TestHost<'a> {
    application: &'a Application,
    project: Option<&'a Project>,
    native: Option<&'a dyn Any>,
}

impl SearchHost for TestHost<'_> {
    fn application(&self) -> &Application {
        self.application
    }

    fn project(&self) -> Option<&Project> {
        self.project
    }

    fn native_app(&self) -> Option<&dyn Any> {
        self.native
    }
}

struct StaticContributor {
    descriptor: SearchContributorDescriptor,
    results: Rc<RefCell<Vec<SearchResult>>>,
    calls: Rc<Cell<usize>>,
    cancel_on_search: Option<CancelToken>,
}

impl SearchEverywhereContributor for StaticContributor {
    fn descriptor(&self) -> SearchContributorDescriptor {
        self.descriptor.clone()
    }

    fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
        self.calls.set(self.calls.get() + 1);
        if let Some(token) = &self.cancel_on_search {
            token.cancel();
        }
        self.results
            .borrow()
            .iter()
            .filter(|result| {
                request.query.is_empty()
                    || result
                        .title
                        .to_lowercase()
                        .contains(&request.query.to_lowercase())
            })
            .cloned()
            .collect()
    }
}

fn contributor(
    id: &str,
    title: &str,
    results: Vec<SearchResult>,
    calls: Rc<Cell<usize>>,
) -> Box<dyn SearchEverywhereContributor> {
    Box::new(StaticContributor {
        descriptor: SearchContributorDescriptor::new(id, title),
        results: Rc::new(RefCell::new(results)),
        calls,
        cancel_on_search: None,
    })
}

struct SearchPlugin {
    contributor: RefCell<Option<Box<dyn SearchEverywhereContributor>>>,
}

impl Plugin for SearchPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("search-plugin", "Search Plugin", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        if let Some(contributor) = self.contributor.borrow_mut().take() {
            contribute(host, contributor);
        }
    }
}

#[test]
fn scope_matches_project_directory_and_file_sets() {
    let project = SearchScope::project();
    assert!(project.contains(Path::new("src/main.rs")));
    let dir = SearchScope::directory("src");
    assert!(dir.contains(Path::new("src/main.rs")));
    assert!(!dir.contains(Path::new("tests/main.rs")));
    let files = SearchScope::files(["src/main.rs", "README.md"]);
    assert!(files.contains(Path::new("src/main.rs")));
    assert!(!files.contains(Path::new("src/lib.rs")));
}

#[test]
fn file_text_and_symbol_apis_honor_scope_limit_and_cancellation() {
    let dir = TestDir::new("api");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    let index = IndexService::new(
        Some(root.clone()),
        root.join("cache"),
        TaskService::new(),
        ReadinessTracker::new(),
    )
    .with_limits(IndexLimits::default())
    .with_languages(test_types());
    let main = root.join("src/main.rs");
    let lib = root.join("src/lib.rs");
    let notes = root.join("notes.txt");
    assert!(index.update_file_text(&main, "fn main() {\n    let hello = 1;\n}\n"));
    assert!(index.update_file_text(&lib, "pub fn helper() {}\n"));
    assert!(index.update_file_text(&notes, "hello world\n"));
    let search = SearchService::new(index);

    let all_files = search.search_files("", &SearchScope::project(), 10);
    assert_eq!(all_files.len(), 3);
    let limited = search.search_files("", &SearchScope::project(), 1);
    assert_eq!(limited.len(), 1, "limit 在截断前过滤并限制结果");
    let src_files = search.search_files("", &SearchScope::directory(root.join("src")), 10);
    assert_eq!(src_files.len(), 2);
    assert!(
        src_files
            .iter()
            .all(|file| file.path.starts_with(root.join("src")))
    );
    let only_notes = search.search_files("notes", &SearchScope::files([notes.clone()]), 10);
    assert_eq!(only_notes.len(), 1);
    assert_eq!(only_notes[0].path, notes);

    let by_name = search.search_files("main", &SearchScope::project(), 10);
    assert_eq!(by_name[0].path, main);

    let text_hits = search.search_text("hello", &SearchScope::project(), 10);
    assert_eq!(text_hits.len(), 2);
    let scoped_text = search.search_text("hello", &SearchScope::directory(root.join("src")), 10);
    assert_eq!(scoped_text.len(), 1);
    assert_eq!(scoped_text[0].path, main);
    assert_eq!(scoped_text[0].lines, vec![1]);

    let symbols = search.search_symbols("main", &SearchScope::project(), 10);
    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].name, "main");
    let scoped_symbols =
        search.search_symbols("helper", &SearchScope::directory(root.join("src")), 10);
    assert_eq!(scoped_symbols[0].path, lib);

    // 预先取消的令牌不会继续扫描。
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert!(
        search
            .search_files_with_cancel("", &SearchScope::project(), 10, &cancelled)
            .is_empty()
    );
    assert!(
        search
            .search_text_with_cancel("hello", &SearchScope::project(), 10, &cancelled)
            .is_empty()
    );
    assert!(
        search
            .search_symbols_with_cancel("main", &SearchScope::project(), 10, &cancelled)
            .is_empty()
    );
}

#[test]
fn search_everywhere_aggregates_in_order_and_models_action_highlight_cancel_and_empty() {
    let dir = TestDir::new("everywhere");
    let application = Application::new(dir.path.join("config"));
    declare_extensions(&application).expect("声明搜索扩展点");
    let project = application.open_folder(&dir.path).expect("打开工程");

    let alpha_calls = Rc::new(Cell::new(0));
    let alpha_result = SearchResult::new("alpha-1", "Alpha Symbol")
        .with_subtitle("src/alpha.rs")
        .highlighted_for("alpha")
        .with_action(SearchAction::OpenFile {
            path: dir.path.join("src/alpha.rs"),
            line: Some(3),
            column: Some(0),
            range: None,
        });
    let disabled_result = SearchResult::new("alpha-2", "Alpha Stub").disabled();
    application
        .extensions()
        .register(
            &SEARCH_EVERYWHERE_EP,
            crate::plugin::PluginId("test"),
            10,
            contributor(
                "alpha",
                "Alpha 类别",
                vec![alpha_result.clone(), disabled_result.clone()],
                Rc::clone(&alpha_calls),
            ),
        )
        .expect("注册 alpha contributor");

    let beta_calls = Rc::new(Cell::new(0));
    let plugin_contributor = Box::new(StaticContributor {
        descriptor: SearchContributorDescriptor::new("plugin", "插件类别"),
        results: Rc::new(RefCell::new(vec![
            SearchResult::new("plugin-1", "Plugin Category Item")
                .with_highlights(highlight_ranges("Plugin Category Item", "category"))
                .with_action(SearchAction::Command("Plugin.CategoryAction".into())),
        ])),
        calls: Rc::clone(&beta_calls),
        cancel_on_search: None,
    });
    let plugin = SearchPlugin {
        contributor: RefCell::new(Some(plugin_contributor)),
    };
    let report = application.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    application
        .extensions()
        .register(
            &SEARCH_EVERYWHERE_EP,
            crate::plugin::PluginId("test"),
            -5,
            contributor("early", "Early 类别", vec![], Rc::new(Cell::new(0))),
        )
        .expect("注册 early contributor");

    let host = TestHost {
        application: &application,
        project: Some(&project),
        native: None,
    };
    let cancel = CancelToken::new();
    let response =
        project
            .search()
            .search_everywhere("alpha", &SearchScope::Project, 30, &cancel, &host);
    assert_eq!(response.state(), SearchState::Results);
    assert_eq!(response.query, "alpha");
    assert!(!response.cancelled);
    let ids: Vec<&str> = response
        .results()
        .iter()
        .map(|(group, result)| {
            assert_eq!(group.contributor_id, "alpha");
            result.id.as_str()
        })
        .collect();
    // 空结果分组不出现；alpha 结果按扩展点顺序在最前，插件类别随后（空查询才会命中插件项）。
    assert_eq!(ids, ["alpha-1", "alpha-2"]);
    let (group, first) = response.results()[0];
    assert_eq!(group.contributor_title, "Alpha 类别");
    assert_eq!(first.highlights, vec![SearchHighlight { start: 0, end: 5 }]);
    assert!(first.enabled);
    assert_eq!(
        first.action,
        SearchAction::OpenFile {
            path: dir.path.join("src/alpha.rs"),
            line: Some(3),
            column: Some(0),
            range: None,
        }
    );
    assert!(!response.results()[1].1.enabled, "disabled 结果保留但置灰");

    // 空查询命中插件类别与 alpha 类别，按 order 排序。
    let response = project.search().search_everywhere(
        "",
        &SearchScope::Project,
        30,
        &CancelToken::new(),
        &host,
    );
    let group_ids: Vec<&str> = response
        .groups
        .iter()
        .map(|group| group.contributor_id.as_str())
        .collect();
    assert_eq!(group_ids, vec!["plugin", "alpha"], "order 升序，空分组剔除");
    let plugin_result = &response.groups[0].results[0];
    assert_eq!(
        plugin_result.action,
        SearchAction::Command("Plugin.CategoryAction".into())
    );
    assert_eq!(
        plugin_result.highlights,
        vec![SearchHighlight { start: 7, end: 15 }]
    );

    // 没有命中 → Empty。
    let empty = project.search().search_everywhere(
        "zzz-no-hit",
        &SearchScope::Project,
        30,
        &CancelToken::new(),
        &host,
    );
    assert_eq!(empty.state(), SearchState::Empty);
    assert!(empty.is_empty());
    assert_eq!(empty.total(), 0);

    // 预先取消 → Cancelled，不调用任何 contributor。
    let before = alpha_calls.get() + beta_calls.get();
    let pre_cancelled = CancelToken::new();
    pre_cancelled.cancel();
    let cancelled = project.search().search_everywhere(
        "alpha",
        &SearchScope::Project,
        30,
        &pre_cancelled,
        &host,
    );
    assert_eq!(cancelled.state(), SearchState::Cancelled);
    assert!(cancelled.cancelled);
    assert_eq!(
        alpha_calls.get() + beta_calls.get(),
        before,
        "取消后不再查询 contributor"
    );

    // contributor 自己取消令牌 → 停止后续 contributor 并标记取消。
    let cancelling_token = CancelToken::new();
    let cancel_calls = Rc::new(Cell::new(0));
    let cancel_application = Application::new(dir.path.join("config-cancel"));
    declare_extensions(&cancel_application).expect("声明搜索扩展点");
    let cancel_project = cancel_application.open_project("demo");
    cancel_application
        .extensions()
        .register(
            &SEARCH_EVERYWHERE_EP,
            crate::plugin::PluginId("test"),
            0,
            Box::new(StaticContributor {
                descriptor: SearchContributorDescriptor::new("first", "First"),
                results: Rc::new(RefCell::new(vec![SearchResult::new("one", "One")])),
                calls: Rc::clone(&cancel_calls),
                cancel_on_search: Some(cancelling_token.clone()),
            }),
        )
        .expect("注册 first");
    cancel_application
        .extensions()
        .register(
            &SEARCH_EVERYWHERE_EP,
            crate::plugin::PluginId("test"),
            1,
            contributor(
                "second",
                "Second",
                vec![SearchResult::new("two", "Two")],
                Rc::new(Cell::new(0)),
            ),
        )
        .expect("注册 second");
    let cancel_host = TestHost {
        application: &cancel_application,
        project: Some(&cancel_project),
        native: None,
    };
    let response = cancel_project.search().search_everywhere(
        "",
        &SearchScope::Project,
        30,
        &cancelling_token,
        &cancel_host,
    );
    assert!(response.cancelled);
    assert_eq!(response.state(), SearchState::Cancelled);
    assert_eq!(cancel_calls.get(), 1);
    assert!(response.results().is_empty(), "取消后的批次不进入响应");
}

#[test]
fn highlight_ranges_merges_overlapping_terms_in_character_offsets() {
    assert_eq!(
        highlight_ranges("Alpha Beta", "alpha"),
        vec![SearchHighlight { start: 0, end: 5 }]
    );
    assert_eq!(
        highlight_ranges("你好世界", "世界"),
        vec![SearchHighlight { start: 2, end: 4 }]
    );
    assert_eq!(
        highlight_ranges("testing", "test ing"),
        vec![SearchHighlight { start: 0, end: 7 }],
        "重叠/相邻区间合并"
    );
    assert!(highlight_ranges("abc", "  ").is_empty());
}

#[test]
fn project_registers_search_service_and_native_app_is_forwarded() {
    let dir = TestDir::new("service");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).expect("建工程根");
    let application = Application::new(dir.path.join("config"));
    let project = application.open_folder(&root).expect("打开工程");
    assert!(project.services().get::<SearchService>().is_some());
    assert!(project.search().index().root().is_some());

    declare_extensions(&application).expect("声明");
    struct NativeContributor;
    impl SearchEverywhereContributor for NativeContributor {
        fn descriptor(&self) -> SearchContributorDescriptor {
            SearchContributorDescriptor::new("native", "Native")
        }
        fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
            let has_native = request.native_app.is_some();
            vec![SearchResult::new("native", format!("native={has_native}"))]
        }
    }
    application
        .extensions()
        .register(
            &SEARCH_EVERYWHERE_EP,
            crate::plugin::PluginId("test"),
            0,
            Box::new(NativeContributor),
        )
        .expect("注册");
    let marker = 42u32;
    let host = TestHost {
        application: &application,
        project: Some(&project),
        native: Some(&marker),
    };
    let response = project.search().search_everywhere(
        "",
        &SearchScope::Project,
        30,
        &CancelToken::new(),
        &host,
    );
    assert_eq!(response.groups[0].results[0].title, "native=true");
}
