//! SET-4 插件注册页面接入测试：插件 crate owner、禁用/卸载/恢复、设置值保留、
//! Extension Host SchemaForm 统一投影与 minimal 产品隔离。

use super::*;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::plugin::PluginId;
use keyide_platform::settings::SettingScope;
use keyide_platform::settings_pages::SettingsField;
use keyide_platform::ui::settings::{
    APPLICATION_CONFIGURABLE_EP, ConfigurableEP, PROJECT_CONFIGURABLE_EP, SCHEMA_FORM_FACTORY_KEY,
};
use keyide_ui::api::settings::ui::SettingsView;

fn temp_root(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-set4-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

fn find_node<'a>(
    nodes: &'a [keyide_ui::api::settings::ui::tree::TreeNode],
    id: &str,
) -> Option<&'a keyide_ui::api::settings::ui::tree::TreeNode> {
    for node in nodes {
        if node.id == id {
            return Some(node);
        }
        if let Some(found) = find_node(&node.children, id) {
            return Some(found);
        }
    }
    None
}

#[gpui_kit::test]
fn plugin_crates_contribute_owned_pages_toggle_and_preserve_settings(cx: &mut TestAppContext) {
    use keyide_platform::serde_json::json;

    let (root, config) = temp_root("plugin-owner");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    for (id, owner, title) in [
        ("vcs.git", "git", "Git"),
        ("vcs.github", "vcs-github", "GitHub"),
        ("tools.terminal", "terminal", "终端"),
    ] {
        let entries = application.extensions().items(&PROJECT_CONFIGURABLE_EP);
        let entry = entries
            .iter()
            .find(|entry| entry.value.id == id)
            .unwrap_or_else(|| panic!("插件 crate 应贡献统一配置页 {id}"));
        assert_eq!(entry.plugin, PluginId::interned(owner));
        assert_eq!(entry.value.display_name, title);
        assert_eq!(entry.value.scope, SettingScope::Project);
        let expected_factory = match id {
            "vcs.git" => "vcs.git",
            "vcs.github" => "vcs.github",
            _ => "generic.page",
        };
        assert_eq!(entry.value.kind.factory_key(), Some(expected_factory));
    }

    let tree = crate::settings::catalog::build_tree(Some(&application));
    for (id, owner) in [
        ("vcs.git", "git"),
        ("vcs.github", "vcs-github"),
        ("tools.terminal", "terminal"),
    ] {
        let node = find_node(&tree, id).unwrap_or_else(|| panic!("树中缺少插件页 {id}"));
        assert_eq!(
            node.owner,
            Some(keyide_platform::ui::settings::SettingsOwner::plugin(owner))
        );
        assert_eq!(
            node.kind,
            keyide_ui::api::settings::ui::tree::NodeKind::Page
        );
    }
    assert_eq!(
        tree::path_ids(&tree, "vcs.git")
            .unwrap()
            .into_iter()
            .map(|id| find_node(&tree, &id).unwrap().title.clone())
            .collect::<Vec<_>>(),
        vec!["版本控制".to_string(), "Git".to_string()]
    );

    // 打开真实设置窗口：终端页修改并应用持久化。
    let (view, cx) = cx.add_window_view(SettingsView::new);
    let project = view.read_with(cx, |view, _| view.project().cloned().expect("工程"));
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page("tools.terminal", true, cx));
        window.render_frame(cx);
        let pages = view.read_with(cx, |view, _| {
            let controller = view.pages_controller();
            let controller = controller.borrow();
            controller
                .as_any()
                .downcast_ref::<keyide_product_idea::settings_pages::IdeaSettingsPagesController>()
                .expect("IDEA 设置控制器")
                .pages_entity()
        });
        let input = pages
            .read_with(cx, |pages, _| {
                pages
                    .generic_pages()
                    .input_for("tools.terminal", "scrollback_lines")
            })
            .expect("终端回滚行数输入框");
        input.update(cx, |input, cx| input.set_value("3000", window, cx));
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
    });
    assert_eq!(
        project
            .settings_service()
            .get_raw("idea.settings.tools.terminal.scrollback_lines")
            .expect("终端设置已持久化"),
        json!(3000)
    );

    // 禁用插件：页面从新树消失但设置值保留；重新启用恢复页面与草稿值。
    application
        .set_plugin_enabled("terminal", false)
        .expect("禁用终端插件");
    let disabled_tree = crate::settings::catalog::build_tree(Some(&application));
    assert!(find_node(&disabled_tree, "tools.terminal").is_none());
    assert!(find_node(&disabled_tree, "vcs.git").is_some());
    assert_eq!(
        project
            .settings_service()
            .get_raw("idea.settings.tools.terminal.scrollback_lines")
            .expect("禁用后设置值保留"),
        json!(3000)
    );
    application
        .set_plugin_enabled("terminal", true)
        .expect("重新启用终端插件");
    let restored_tree = crate::settings::catalog::build_tree(Some(&application));
    assert!(find_node(&restored_tree, "tools.terminal").is_some());

    // 卸载插件 scope：其扩展贡献撤回，页面消失；重新装载后恢复。
    assert!(application.dispose_plugin_scope(PluginId::interned("git")));
    let unloaded_tree = crate::settings::catalog::build_tree(Some(&application));
    assert!(
        find_node(&unloaded_tree, "vcs.git").is_none(),
        "卸载插件后页面应撤回"
    );
    let report = application.load_plugins(crate::plugins::BUILTIN_PLUGINS);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let reloaded_tree = crate::settings::catalog::build_tree(Some(&application));
    assert!(find_node(&reloaded_tree, "vcs.git").is_some());

    // 重新打开设置窗读取持久化值（仍为 3000）。
    let (view2, cx2) = cx.add_window_view(SettingsView::new);
    cx2.update(|window, cx| {
        window.render_frame(cx);
        view2.update(cx, |view, cx| view.select_page("tools.terminal", true, cx));
        window.render_frame(cx);
        let pages = view2.read_with(cx, |view, _| {
            let controller = view.pages_controller();
            let controller = controller.borrow();
            controller
                .as_any()
                .downcast_ref::<keyide_product_idea::settings_pages::IdeaSettingsPagesController>()
                .expect("IDEA 设置控制器")
                .pages_entity()
        });
        let input = pages
            .read_with(cx, |pages, _| {
                pages
                    .generic_pages()
                    .input_for("tools.terminal", "scrollback_lines")
            })
            .expect("终端回滚行数输入框");
        assert_eq!(input.read(cx).value().as_ref(), "3000");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn extension_host_schema_form_projection_renders_applies_and_withdraws(cx: &mut TestAppContext) {
    use keyide_platform::serde_json::json;

    let (root, config) = temp_root("schema-projection");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let owner = PluginId::interned("runtime.vendor.demo");
    let page = ConfigurableEP::new("runtime.vendor.demo.settings", "Demo 设置")
        .with_description("由运行时插件贡献的声明式设置页")
        .with_keywords(["demo", "vendor", "插件"])
        .in_scope(SettingScope::Application)
        .with_group("group.other")
        .with_fields([
            SettingsField::text("vendor.demo.name", "名称").with_description("演示名称字段"),
            SettingsField::boolean("vendor.demo.enabled", "启用"),
        ])
        .with_factory_key(SCHEMA_FORM_FACTORY_KEY);
    application
        .extensions()
        .register(&APPLICATION_CONFIGURABLE_EP, owner, 100, page)
        .expect("注册统一插件设置页");
    let hits = crate::settings::search(Some(&application), "Demo 设置", 10);
    assert!(
        hits.iter()
            .any(|hit| hit.page_id == "runtime.vendor.demo.settings"),
        "{hits:?}"
    );

    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.select_page("runtime.vendor.demo.settings", true, cx)
        });
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-schema-form-runtime.vendor.demo.settings")
                .is_some()
        );
        let input = view
            .read(cx)
            .schema_form_input("runtime.vendor.demo.settings", "vendor.demo.name")
            .expect("SchemaForm 名称输入框");
        input.update(cx, |input, cx| input.set_value("demo-value", window, cx));
        window.click(
            "settings-schema-runtime.vendor.demo.settings-vendor.demo.enabled",
            cx,
        );
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
    });
    assert_eq!(
        project
            .settings_service()
            .get_raw("vendor.demo.name")
            .expect("SchemaForm 字段持久化"),
        json!("demo-value")
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw("vendor.demo.enabled")
            .expect("SchemaForm 布尔字段持久化"),
        json!(true)
    );

    // 撤回插件贡献：页面从目录/搜索消失，持久化设置值保留。
    application
        .extensions()
        .remove_plugin_from(&APPLICATION_CONFIGURABLE_EP, owner);
    let hits = crate::settings::search(Some(&application), "Demo 设置", 10);
    assert!(
        hits.iter()
            .all(|hit| hit.page_id != "runtime.vendor.demo.settings")
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw("vendor.demo.name")
            .expect("撤回后设置值保留"),
        json!("demo-value")
    );
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[test]
fn minimal_product_catalog_excludes_platform_and_unloaded_plugin_pages() {
    let tree = crate::product::MINIMAL
        .settings_catalog_provider()
        .build_tree(None);
    assert_eq!(tree.len(), 1);
    assert_eq!(tree[0].id, "general");
    let ids: Vec<&str> = tree[0]
        .children
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(ids, vec!["look-feel", "keymap"]);
    for forbidden in [
        "notifications",
        "vcs",
        "vcs.git",
        "tools.terminal",
        "plugins",
        "editor.general",
    ] {
        assert!(
            find_node(&tree, forbidden).is_none(),
            "minimal 不应出现 {forbidden}"
        );
    }
}
