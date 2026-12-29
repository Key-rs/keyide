//! Search Everywhere 产品适配（INF-P0.4b）：内置 Actions / Files / Symbols / Text / Settings 五类 contributor。
//!
//! 平台 `search` 模块定义统一的查询/高亮/动作/取消/空态模型与 `SEARCH_EVERYWHERE_EP`；
//! 本模块提供真实产品上下文 [`ProductSearchHost`]，并把内置类别注册进应用扩展点。

use std::any::Any;
use std::path::Path;

use gpui_kit::App;
use keyide_platform::application::{Application, Project};
use keyide_platform::plugin::PluginId;
use keyide_platform::search::{
    SEARCH_EVERYWHERE_EP, SearchAction, SearchContributorDescriptor, SearchEverywhereContributor,
    SearchHost, SearchRequest, SearchResult, is_class_symbol_kind,
};

/// 产品查询宿主：把当前 GPUI `App` 暴露为平台搜索契约。
pub struct ProductSearchHost<'a> {
    app: &'a App,
    application: Application,
    project: Option<Project>,
}

impl<'a> ProductSearchHost<'a> {
    pub fn new(app: &'a App) -> Self {
        let application = crate::host::host_application(app)
            .or_else(|| crate::host::current_application(app))
            .unwrap_or_else(|| Application::new(keyide_platform::paths::config_dir()));
        let project = crate::host::host_project(app);
        Self {
            app,
            application,
            project,
        }
    }

    pub fn for_project(app: &'a App, application: Application, project: Option<Project>) -> Self {
        Self {
            app,
            application,
            project,
        }
    }
}

impl SearchHost for ProductSearchHost<'_> {
    fn application(&self) -> &Application {
        &self.application
    }

    fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }

    fn native_app(&self) -> Option<&dyn Any> {
        Some(self.app as &dyn Any)
    }
}

/// 把内置搜索类别注册到应用扩展点；插件随后可继续贡献自己的类别。
pub fn install_contributors(application: &Application) {
    let builtins: [(i32, Box<dyn SearchEverywhereContributor>); 5] = [
        (-100, Box::new(ActionsContributor)),
        (-50, Box::new(FilesContributor)),
        (-25, Box::new(SymbolsContributor)),
        (0, Box::new(TextContributor)),
        (100, Box::new(SettingsContributor)),
    ];
    for (order, contributor) in builtins {
        if let Err(error) = application.extensions().register(
            &SEARCH_EVERYWHERE_EP,
            PluginId("core"),
            order,
            contributor,
        ) {
            let _ = application
                .logs()
                .error("search", format!("内置搜索类别注册失败: {error}"));
        }
    }
}

fn display_path(project: &Project, path: &Path) -> String {
    let display = project
        .root()
        .and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or(path);
    display.to_string_lossy().replace('\\', "/")
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// 操作：复用既有动作搜索内核（`action::search`），动作通过 `SearchAction::Command` 派发。
struct ActionsContributor;

impl SearchEverywhereContributor for ActionsContributor {
    fn descriptor(&self) -> SearchContributorDescriptor {
        SearchContributorDescriptor::new("actions", "操作")
    }

    fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
        let Some(app) = request
            .native_app
            .and_then(|native| native.downcast_ref::<App>())
        else {
            return Vec::new();
        };
        let candidates = crate::actions::search::candidates(app);
        let hits = crate::actions::search::search(request.query, &candidates);
        hits.into_iter()
            .take(request.limit)
            .map(|candidate| {
                let mut result = SearchResult::new(
                    format!("action:{}", candidate.id.as_str()),
                    candidate.title.to_string(),
                )
                .with_subtitle(candidate.group.to_string())
                .highlighted_for(request.query)
                .with_action(SearchAction::Command(candidate.id.as_str().to_owned()));
                if !candidate.enabled {
                    result = result.disabled();
                }
                result
            })
            .collect()
    }
}

/// 文件：按文件名/路径搜索，动作打开文件。
struct FilesContributor;

impl SearchEverywhereContributor for FilesContributor {
    fn descriptor(&self) -> SearchContributorDescriptor {
        SearchContributorDescriptor::new("files", "文件")
    }

    fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
        let Some(project) = request.project else {
            return Vec::new();
        };
        let mut results: Vec<SearchResult> = project
            .search()
            .search_files_with_cancel(request.query, request.scope, request.limit, &request.cancel)
            .into_iter()
            .map(|entry| {
                let subtitle = display_path(project, &entry.path);
                SearchResult::new(format!("file:{}", entry.path.display()), entry.name.clone())
                    .with_subtitle(subtitle)
                    .highlighted_for(request.query)
                    .with_action(SearchAction::OpenFile {
                        path: entry.path,
                        line: None,
                        column: None,
                        range: None,
                    })
            })
            .collect();
        if request.include_non_project && results.len() < request.limit {
            // Outside the project index, open documents are the only files we can
            // reliably surface without building an external index.
            let root = project.root().map(Path::to_path_buf);
            let query = request.query.trim().to_lowercase();
            if !query.is_empty() {
                for document in project.documents().documents() {
                    let document = document.borrow();
                    let path = document.path().to_path_buf();
                    if root.as_ref().is_some_and(|root| path.starts_with(root)) {
                        continue;
                    }
                    let name = file_name(&path);
                    let full = path.to_string_lossy();
                    let matches = query.split_whitespace().all(|term| {
                        name.to_lowercase().contains(term) || full.to_lowercase().contains(term)
                    });
                    if !matches {
                        continue;
                    }
                    results.push(
                        SearchResult::new(format!("file:{}", path.display()), name)
                            .with_subtitle(path.to_string_lossy().replace('\\', "/"))
                            .highlighted_for(request.query)
                            .with_action(SearchAction::OpenFile {
                                path,
                                line: None,
                                column: None,
                                range: None,
                            }),
                    );
                    if results.len() >= request.limit {
                        break;
                    }
                }
            }
        }
        results
    }
}

/// 符号：索引中的 Tree-sitter 符号，动作打开文件并选中符号位置。
struct SymbolsContributor;

impl SearchEverywhereContributor for SymbolsContributor {
    fn descriptor(&self) -> SearchContributorDescriptor {
        SearchContributorDescriptor::new("symbols", "符号")
    }

    fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
        if request.query.trim().is_empty() {
            return Vec::new();
        }
        let Some(project) = request.project else {
            return Vec::new();
        };
        let classes_only = request.tab == Some("classes");
        let symbols = if classes_only {
            project.search().search_symbols_filtered_with_cancel(
                request.query,
                request.scope,
                request.limit,
                &request.cancel,
                |symbol| is_class_symbol_kind(symbol.kind),
            )
        } else {
            project.search().search_symbols_with_cancel(
                request.query,
                request.scope,
                request.limit,
                &request.cancel,
            )
        };
        symbols
            .into_iter()
            .map(|symbol| {
                let line = symbol.selection_range.start.line;
                let subtitle = format!("{}:{}", display_path(project, &symbol.path), line + 1);
                SearchResult::new(
                    format!("symbol:{}:{}:{}", symbol.path.display(), line, symbol.name),
                    symbol.name.clone(),
                )
                .with_subtitle(subtitle)
                .with_symbol_kind(symbol.kind)
                .highlighted_for(request.query)
                .with_action(SearchAction::OpenFile {
                    path: symbol.path,
                    line: None,
                    column: None,
                    range: Some(symbol.selection_range),
                })
            })
            .collect()
    }
}

/// 文本：全文词项搜索，动作打开文件并定位到首个命中行。
struct TextContributor;

impl SearchEverywhereContributor for TextContributor {
    fn descriptor(&self) -> SearchContributorDescriptor {
        SearchContributorDescriptor::new("text", "文本")
    }

    fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
        if request.query.trim().is_empty() {
            return Vec::new();
        }
        let Some(project) = request.project else {
            return Vec::new();
        };
        project
            .search()
            .search_text_with_cancel(request.query, request.scope, request.limit, &request.cancel)
            .into_iter()
            .map(|hit| {
                let relative = display_path(project, &hit.path);
                let lines = hit
                    .lines
                    .iter()
                    .map(|line| (line + 1).to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                let subtitle = if lines.is_empty() {
                    relative
                } else {
                    format!("{relative}:{lines}")
                };
                let first_line = hit.lines.first().copied();
                SearchResult::new(format!("text:{}", hit.path.display()), file_name(&hit.path))
                    .with_subtitle(subtitle)
                    .highlighted_for(request.query)
                    .with_action(SearchAction::OpenFile {
                        path: hit.path,
                        line: first_line,
                        column: Some(0),
                        range: None,
                    })
            })
            .collect()
    }
}

/// 设置：搜索产品设置分类树，动作打开设置窗口并定位到页面。
struct SettingsContributor;

impl SearchEverywhereContributor for SettingsContributor {
    fn descriptor(&self) -> SearchContributorDescriptor {
        SearchContributorDescriptor::new("settings", "设置")
    }

    fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
        if request.query.trim().is_empty() {
            return Vec::new();
        }
        let Some(app) = request
            .native_app
            .and_then(|native| native.downcast_ref::<App>())
        else {
            return Vec::new();
        };
        let hits = crate::settings::ui::search(
            app,
            Some(request.application),
            request.query,
            request.limit,
        );
        hits.into_iter()
            .map(|hit| {
                let subtitle = if hit.path.trim().is_empty() {
                    hit.description
                } else {
                    format!("{} — {}", hit.path, hit.description)
                };
                SearchResult::new(format!("settings:{}", hit.page_id), hit.title)
                    .with_subtitle(subtitle)
                    .highlighted_for(request.query)
                    .with_action(SearchAction::OpenSettings {
                        page: Some(hit.page_id),
                        query: Some(request.query.to_owned()),
                    })
            })
            .collect()
    }
}
