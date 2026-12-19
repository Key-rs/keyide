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
    SearchHost, SearchRequest, SearchResult,
};

/// 产品查询宿主：把当前 GPUI `App` 暴露为平台搜索契约。
pub struct ProductSearchHost<'a> {
    app: &'a App,
    application: Application,
    project: Option<Project>,
}

impl<'a> ProductSearchHost<'a> {
    #[cfg(test)]
    pub fn new(app: &'a App) -> Self {
        if let Some(runtime) = crate::workspace_runtime::current_runtime(app) {
            let runtime = runtime.read(app);
            return Self {
                app,
                application: runtime.application(),
                project: Some(runtime.project()),
            };
        }
        let application = crate::kernel::application(app)
            .cloned()
            .unwrap_or_else(|| Application::new(keyide_platform::paths::config_dir()));
        let project = crate::kernel::project(app).cloned();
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
            crate::debug_log::error(format!("内置搜索类别注册失败: {error}"));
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
        let candidates = crate::action::search::candidates(app);
        let hits = crate::action::search::search(request.query, &candidates);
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
        project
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
            .collect()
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
        project
            .search()
            .search_symbols_with_cancel(
                request.query,
                request.scope,
                request.limit,
                &request.cancel,
            )
            .into_iter()
            .map(|symbol| {
                let line = symbol.selection_range.start.line;
                let subtitle = format!("{}:{}", display_path(project, &symbol.path), line + 1);
                SearchResult::new(
                    format!("symbol:{}:{}:{}", symbol.path.display(), line, symbol.name),
                    symbol.name.clone(),
                )
                .with_subtitle(subtitle)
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
        let hits = request
            .native_app
            .and_then(|native| native.downcast_ref::<App>())
            .map(|app| {
                keyide_ui::settings::ui::search(
                    app,
                    Some(request.application),
                    request.query,
                    request.limit,
                )
            })
            .unwrap_or_else(|| {
                crate::settings::search(Some(request.application), request.query, request.limit)
            });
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::search::{
        SearchContributorDescriptor, SearchEverywhereContributor, SearchRequest, SearchResult,
        SearchScope,
    };
    use keyide_platform::tasks::CancelToken;

    struct CustomCategoryContributor;

    impl SearchEverywhereContributor for CustomCategoryContributor {
        fn descriptor(&self) -> SearchContributorDescriptor {
            SearchContributorDescriptor::new("custom", "自定义类别")
        }

        fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult> {
            if !request.query.to_lowercase().contains("frob") {
                return Vec::new();
            }
            vec![
                SearchResult::new("custom:frob", "Frobnicate 插件项")
                    .with_subtitle("plugin category")
                    .highlighted_for(request.query)
                    .with_action(SearchAction::Command("Fake.PluginAction".into())),
            ]
        }
    }

    struct SearchCategoryPlugin;

    impl Plugin for SearchCategoryPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("test.search-category", "Test Search Category", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            keyide_platform::search::contribute_with_order(
                host,
                25,
                Box::new(CustomCategoryContributor),
            );
        }
    }

    fn temp_root(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "keyide-search-everywhere-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建工程目录");
        std::fs::write(
            root.join("src/main.rs"),
            "fn alpha_symbol() {\n    let needle_token = 1;\n}\n",
        )
        .expect("写 Rust 源码");
        std::fs::write(root.join("notes.txt"), "solo_word in notes\n").expect("写文本");
        (base, root)
    }

    #[gpui_kit::test]
    fn builtin_categories_cover_actions_files_text_symbols_settings_and_plugins(
        cx: &mut TestAppContext,
    ) {
        let (base, root) = temp_root("builtins");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&SearchCategoryPlugin])
                .expect("装入文件夹工程与插件");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());

        let response = cx.update(|cx| {
            let host = ProductSearchHost::new(cx);
            let cancel = CancelToken::new();
            let symbols = project.search().search_everywhere(
                "alpha",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
            );
            let files = project.search().search_everywhere(
                "main",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
            );
            let text = project.search().search_everywhere(
                "solo_word",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
            );
            let settings_and_actions = project.search().search_everywhere(
                "终端",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
            );
            let plugin = project.search().search_everywhere(
                "frob",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
            );
            (symbols, files, text, settings_and_actions, plugin)
        });

        let (symbols, files, text, settings_and_actions, plugin) = response;
        // 符号 + 文本（alpha_symbol 词项也能命中文本）
        assert!(
            symbols
                .groups
                .iter()
                .any(|group| group.contributor_id == "symbols"
                    && group.results.iter().any(|result| matches!(
                        result.action,
                        SearchAction::OpenFile { range: Some(_), .. }
                    ))),
            "符号类别返回带选区动作：{symbols:?}"
        );
        assert!(
            symbols
                .groups
                .iter()
                .any(|group| group.contributor_id == "text"
                    && group.results.iter().any(|result| matches!(
                        result.action,
                        SearchAction::OpenFile { line: Some(0), .. }
                    ))),
            "文本类别返回带行号动作：{symbols:?}"
        );
        // 文件
        assert!(
            files
                .groups
                .iter()
                .any(|group| group.contributor_id == "files"
                    && group
                        .results
                        .iter()
                        .any(|result| result.subtitle.ends_with("src/main.rs"))),
            "文件类别命中 main.rs：{files:?}"
        );
        // 文本（notes.txt）
        assert!(
            text.groups
                .iter()
                .any(|group| group.contributor_id == "text"
                    && group
                        .results
                        .iter()
                        .any(|result| result.subtitle.contains("notes.txt:1"))),
            "文本类别命中 notes.txt：{text:?}"
        );
        // 操作 + 设置
        assert!(
            settings_and_actions
                .groups
                .iter()
                .any(|group| group.contributor_id == "actions"
                    && group.results.iter().any(|result| result.title == "终端")),
            "操作类别命中终端动作：{settings_and_actions:?}"
        );
        assert!(
            settings_and_actions
                .groups
                .iter()
                .any(|group| group.contributor_id == "settings"
                    && group.results.iter().any(|result| matches!(
                        &result.action,
                        SearchAction::OpenSettings { page: Some(page), .. } if page == "tools.terminal"
                    ))),
            "设置类别命中终端页面：{settings_and_actions:?}"
        );
        // 插件新类别
        assert_eq!(plugin.groups.len(), 1);
        assert_eq!(plugin.groups[0].contributor_id, "custom");
        assert_eq!(plugin.groups[0].contributor_title, "自定义类别");
        assert_eq!(plugin.groups[0].results[0].title, "Frobnicate 插件项");
        assert_eq!(plugin.groups[0].results[0].highlights[0].start, 0);
        assert_eq!(plugin.groups[0].results[0].highlights[0].end, 4);
        assert_eq!(
            plugin.groups[0].results[0].action,
            SearchAction::Command("Fake.PluginAction".into())
        );

        std::fs::remove_dir_all(&base).ok();
    }
}
