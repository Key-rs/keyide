//! SET-5 扩展子页/复合页接入测试：真实父子层级总览链接与导航、插件子页动态撤回、
//! VCS hub provider 子页（产品测试覆盖）与无扁平化错误分组。

use super::*;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{
    ConfigurableEP, SettingsOwner, contribute_application_configurable,
};
use keyide_ui::api::settings::ui::SettingsView;
use keyide_ui::api::settings::ui::tree::{TreeNode, find as find_node, path_ids};

fn temp_root(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-set5-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

fn node_title<'a>(tree: &'a [TreeNode], id: &str) -> Option<&'a str> {
    find_node(tree, id).map(|node| node.title.as_str())
}

#[gpui_kit::test]
fn nested_parent_overviews_links_navigation_follow_community_hierarchy(cx: &mut TestAppContext) {
    let (root, config) = temp_root("overviews");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    let tree = view.read_with(cx, |view, _| view.tree().to_vec());
    let path_titles: Vec<&str> = path_ids(&tree, "editor.code.smart-keys.json")
        .expect("JSON 智能键页进入树")
        .iter()
        .filter_map(|id| node_title(&tree, id))
        .collect();
    assert_eq!(
        path_titles,
        vec!["编辑器", "常规", "智能键", "JSON"],
        "真实父子层级不得扁平化"
    );
    assert_eq!(
        path_titles_of(&tree, "system-settings.updates"),
        vec!["外观与行为", "系统设置", "更新"]
    );
    assert_eq!(
        path_titles_of(&tree, "vcs.changelist"),
        vec!["版本控制", "更改列表"]
    );

    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page("editor.general", true, cx));
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("常规"));
        assert!(
            window
                .find("settings-overview-description")
                .label()
                .is_some_and(|text| text.contains("编辑器常规行为"))
        );
        for id in [
            "editor.general.tabs",
            "editor.general.gutter-icons",
            "editor.code.smart-keys",
            "editor.code.completion",
            "editor.code.folding",
            "editor.code.postfix",
            "editor.general.console",
            "editor.general.import",
            "editor.general.breadcrumbs",
            "editor.general.sticky-lines",
        ] {
            assert!(
                window.try_find(format!("settings-link-{id}")).is_some(),
                "Editor General 总览缺少子页链接 {id}"
            );
        }
        window.click("settings-link-editor.code.smart-keys", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("智能键"));
        for id in [
            "editor.code.smart-keys.html-css",
            "editor.code.smart-keys.json",
            "editor.code.smart-keys.markdown",
            "editor.code.smart-keys.yaml",
        ] {
            assert!(
                window.try_find(format!("settings-link-{id}")).is_some(),
                "Smart Keys 总览缺少语言子页链接 {id}"
            );
        }
        window.click("settings-link-editor.code.smart-keys.json", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("JSON"));
        assert!(
            window
                .try_find("settings-editor-code-smart-keys-json-page")
                .is_some()
        );

        view.update(cx, |view, cx| view.select_page("system-settings", true, cx));
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("系统设置"));
        for id in [
            "system-settings.updates",
            "system-settings.privacy",
            "system-settings.date-format",
            "system-settings.language-region",
            "system-settings.certificates",
            "system-settings.http-proxy",
            "system-settings.passwords",
        ] {
            assert!(window.try_find(format!("settings-link-{id}")).is_some());
        }

        view.update(cx, |view, cx| {
            view.select_page("language.external-resources", true, cx)
        });
        window.render_frame(cx);
        for id in [
            "language.default-xml-schemas",
            "language.xml.catalog",
            "language.json-schema",
            "language.json-schema.remote",
        ] {
            assert!(window.try_find(format!("settings-link-{id}")).is_some());
        }

        view.update(cx, |view, cx| {
            view.select_page("group.editor.proofread", true, cx)
        });
        window.render_frame(cx);
        assert!(window.try_find("settings-link-editor.spelling").is_some());
        assert!(window.try_find("settings-link-editor.grazi").is_some());

        view.update(cx, |view, cx| view.select_page("vcs", true, cx));
        window.render_frame(cx);
        for id in [
            "vcs.changelist",
            "vcs.commit",
            "vcs.confirmation",
            "vcs.mapping",
            "vcs.file-status-colors",
            "vcs.issue-navigation",
            "vcs.log",
            "vcs.shelf",
            "vcs.git",
            "vcs.github",
            "vcs.gitlab",
        ] {
            assert!(
                window.try_find(format!("settings-link-{id}")).is_some(),
                "Version Control hub 缺少链接 {id}"
            );
        }
        for (parent, child) in [
            ("editor.code.completion", "editor.code.completion.popup"),
            ("editor.colors", "editor.console-font"),
            ("tools.diff-merge", "tools.external-diff-tools"),
            ("tools.web-browsers", "tools.web-browsers.live-preview"),
        ] {
            view.update(cx, |view, cx| view.select_page(parent, true, cx));
            window.render_frame(cx);
            assert!(
                window.try_find(format!("settings-link-{child}")).is_some(),
                "{parent} 应渲染 GroupOverview 总览并链接到 {child}"
            );
        }
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

fn path_titles_of<'a>(tree: &'a [TreeNode], id: &str) -> Vec<&'a str> {
    path_ids(tree, id)
        .unwrap_or_default()
        .iter()
        .filter_map(|path_id| node_title(tree, path_id))
        .collect()
}

struct ChildPagePlugin;

impl Plugin for ChildPagePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("vendor.child", "Vendor Child", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        use keyide_ui::api::settings::pages::{
            OptionKind, OptionSpec, SectionSpec, register_generic_page_spec,
        };

        register_generic_page_spec("editor.general.vendor-child", || {
            vec![SectionSpec {
                title: "",
                description: "",
                options: vec![OptionSpec {
                    key: "use_project_rules",
                    label: "使用工程规则",
                    help: "",
                    kind: OptionKind::Bool { default: true },
                }],
            }]
        });
        contribute_application_configurable(
            host,
            ConfigurableEP::new("editor.general.vendor-child", "插件子页")
                .with_description("由外部插件注册的 Editor General 扩展子页")
                .with_keywords(["vendor", "child", "插件子页"])
                .in_scope(SettingScope::Application)
                .with_parent("editor.general")
                .with_slot("com.intellij.editorOptionsProvider")
                .with_factory_key("generic.page"),
        );
    }
}

#[gpui_kit::test]
fn plugin_child_page_appears_withdraws_and_restores_with_parent_intact(cx: &mut TestAppContext) {
    let (root, config) = temp_root("plugin-child");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&ChildPagePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let tree = crate::settings::catalog::build_tree(Some(&application));
    let child = find_node(&tree, "editor.general.vendor-child").expect("插件子页应挂入父页");
    assert_eq!(child.owner, Some(SettingsOwner::plugin("vendor.child")));
    assert_eq!(
        path_titles_of(&tree, "editor.general.vendor-child"),
        vec!["编辑器", "常规", "插件子页"]
    );
    assert!(find_node(&tree, "editor.general.tabs").is_some());

    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page("editor.general", true, cx));
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-link-editor.general.vendor-child")
                .is_some()
        );
        window.click("settings-link-editor.general.vendor-child", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("插件子页"));
        assert!(
            window
                .try_find("settings-generic-page-editor.general.vendor-child")
                .is_some()
        );
    });

    // 禁用插件：子页撤回，父页与其它内建子页保持。
    application
        .set_plugin_enabled("vendor.child", false)
        .expect("禁用子页插件");
    let disabled_tree = crate::settings::catalog::build_tree(Some(&application));
    assert!(find_node(&disabled_tree, "editor.general.vendor-child").is_none());
    assert!(find_node(&disabled_tree, "editor.general").is_some());
    assert!(find_node(&disabled_tree, "editor.general.tabs").is_some());
    let (disabled_view, cx2) = cx.add_window_view(SettingsView::new);
    cx2.update(|window, cx| {
        window.render_frame(cx);
        disabled_view.update(cx, |view, cx| view.select_page("editor.general", true, cx));
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-link-editor.general.vendor-child")
                .is_none()
        );
        assert!(
            window
                .try_find("settings-link-editor.general.tabs")
                .is_some()
        );
    });

    // 重新启用：子页恢复。
    application
        .set_plugin_enabled("vendor.child", true)
        .expect("重新启用子页插件");
    cx2.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(disabled_view.read(cx).selected_page(), "editor.general");
        window.click("settings-link-editor.general.vendor-child", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-generic-editor.general.vendor-child-bool-use_project_rules")
                .is_some()
        );
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
