//! Search Everywhere 薄出口（F-8.2 起实现位于 `keyide_ui::api::search`）。

pub use keyide_ui::api::search::{ProductSearchHost, install_contributors};

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::search::{
        SearchAction, SearchContributorDescriptor, SearchEverywhereContributor, SearchRequest,
        SearchResult, SearchScope,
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
            "fn alpha_symbol() {\n    let needle_token = 1;\n}\n\nstruct Widget {}\n",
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
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });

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

    #[gpui_kit::test]
    fn search_everywhere_tabs_restrict_and_classes_filter_symbol_kinds(cx: &mut TestAppContext) {
        let (base, root) = temp_root("tabs");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let cancel = CancelToken::new();
        cx.update(|cx| {
            let host = ProductSearchHost::new(cx);
            let classes = project.search().search_everywhere_in_tab(
                "Widget",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
                Some("classes"),
                false,
            );
            assert!(
                classes
                    .groups
                    .iter()
                    .all(|group| group.contributor_id == "symbols"),
                "Classes tab must only run the symbol contributor: {classes:?}"
            );
            assert!(
                classes
                    .groups
                    .iter()
                    .flat_map(|group| group.results.iter())
                    .any(|result| result.title == "Widget"
                        && result.symbol_kind
                            == Some(keyide_platform::language::OutlineKind::Struct)),
                "Classes tab keeps class-like symbol kinds: {classes:?}"
            );

            let files = project.search().search_everywhere_in_tab(
                "main",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
                Some("files"),
                false,
            );
            assert!(
                files
                    .groups
                    .iter()
                    .all(|group| group.contributor_id == "files"),
                "Files tab must only run the file contributor: {files:?}"
            );

            let text = project.search().search_everywhere_in_tab(
                "solo_word",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
                Some("text"),
                false,
            );
            assert!(
                text.groups
                    .iter()
                    .all(|group| group.contributor_id == "text"),
                "Text tab must only run the text contributor: {text:?}"
            );

            let actions = project.search().search_everywhere_in_tab(
                "终端",
                &SearchScope::Project,
                30,
                &cancel,
                &host,
                Some("actions"),
                false,
            );
            assert!(
                actions.groups.iter().all(|group| {
                    group.contributor_id == "actions" || group.contributor_id == "settings"
                }),
                "Actions tab combines actions and settings: {actions:?}"
            );
        });
        std::fs::remove_dir_all(&base).ok();
    }
}
