//! SET-6 动态生命周期测试：目录/插件/Extension Host 变化时设置窗按需重建树，
//! 保持选择/展开/搜索/历史与脏页确认，页消失回退父页/相邻可见页；
//! SchemaForm 页动态增删字段保持草稿，通用页随插件装载/卸载动态加入/撤回。

use super::fixture_pages::{GENERIC_PAGE, VendorFixturePlugin};
use super::*;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost, PluginId};
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;
use keyide_platform::settings_pages::SettingsField;
use keyide_platform::ui::settings::{
    APPLICATION_CONFIGURABLE_EP, ConfigurableEP, OTHER_SETTINGS_GROUP_ID, SCHEMA_FORM_FACTORY_KEY,
    contribute_project_configurable,
};
use keyide_ui::api::settings::ui::SettingsView;
use keyide_ui::api::settings::ui::tree::{self, find as find_node};

fn temp_root(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-set6-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

fn init_app(cx: &mut TestAppContext, root: &std::path::Path, config: &std::path::Path) {
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, root, config.to_path_buf(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
}

fn set_search(
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
    view: &gpui_kit::Entity<SettingsView>,
    text: &str,
) {
    let search = view.read(cx).search_input();
    search.update(cx, |input, cx| input.set_value(text, window, cx));
    view.update(cx, |view, cx| view.sync_selection_to_search(cx));
}

#[gpui_kit::test]
fn settings_view_refreshes_plugin_tree_keeps_navigation_state_and_falls_back(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_root("plugin-tree");
    init_app(cx, &root, &config);
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "look-feel");
        assert!(find_node(view.read(cx).tree(), "tools.terminal").is_some());
        assert!(find_node(view.read(cx).tree(), "vcs.git").is_some());

        // 展开 Editor General 并切换到插件页，保留历史。
        view.update(cx, |view, cx| view.select_page("editor.general", true, cx));
        window.render_frame(cx);
        window.click("settings-toggle-editor.general", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-page-editor.general.tabs")
                .is_some()
        );
        view.update(cx, |view, cx| view.select_page("tools.terminal", true, cx));
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "tools.terminal");
        assert!(
            window
                .try_find("settings-generic-page-tools.terminal")
                .is_some()
        );
        let terminal_parent =
            tree::parent_id(view.read(cx).tree(), "tools.terminal").expect("终端页父节点");
        assert!(
            window
                .try_find("settings-page-editor.general.tabs")
                .is_some()
        );

        // 禁用终端插件：树刷新（无需重建设置窗），选中页消失回退父页。
        application
            .set_plugin_enabled("terminal", false)
            .expect("禁用终端插件");
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "tools.terminal").is_none());
        assert_eq!(view.read(cx).selected_page(), terminal_parent);
        assert!(
            window
                .try_find("settings-generic-page-tools.terminal")
                .is_none()
        );
        assert!(
            window
                .try_find("settings-page-editor.general.tabs")
                .is_some(),
            "无关目录刷新应保留展开状态"
        );

        // 历史保留并跳过已撤回的 tools.terminal 条目。
        window.click("settings-back", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "editor.general");
        window.click("settings-forward", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), terminal_parent);

        // 重新启用插件：页面实时恢复且可再次打开。
        application
            .set_plugin_enabled("terminal", true)
            .expect("重新启用终端插件");
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "tools.terminal").is_some());
        view.update(cx, |view, cx| view.select_page("tools.terminal", true, cx));
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-generic-page-tools.terminal")
                .is_some()
        );

        // 搜索过滤态下无关插件页撤回：搜索词与当前页均保持，其余页按新目录刷新。
        set_search(window, cx, &view, "Git");
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "vcs.git");
        application
            .set_plugin_enabled("vcs-github", false)
            .expect("禁用 GitHub 插件");
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).search_input().read(cx).value().as_ref(),
            "Git"
        );
        assert!(find_node(view.read(cx).tree(), "vcs.github").is_none());
        assert!(find_node(view.read(cx).tree(), "vcs.git").is_some());
        assert_eq!(view.read(cx).selected_page(), "vcs.git");

        // 清搜索后展开状态仍在。
        set_search(window, cx, &view, "");
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "vcs.git");
        assert!(
            window
                .try_find("settings-page-editor.general.tabs")
                .is_some()
        );
        application
            .set_plugin_enabled("vcs-github", true)
            .expect("恢复 GitHub 插件");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn dirty_leave_confirmation_survives_unrelated_refresh_and_dropped_page_clears_it(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_root("dirty-confirm");
    init_app(cx, &root, &config);
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let report = application.load_plugins(&[&VendorFixturePlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page(GENERIC_PAGE, false, cx));
        window.render_frame(cx);
        window.click("settings-generic-vendor.fixture.settings-bool-enabled", cx);
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        // 进入离开确认后，无关插件禁用/启用触发目录刷新，确认态与草稿保持。
        view.update(cx, |view, cx| view.select_page("notifications", false, cx));
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).pending_switch_target().map(str::to_string),
            Some("notifications".to_string())
        );
        assert!(window.try_find("settings-leave-confirm").is_some());
        application
            .set_plugin_enabled("git", false)
            .expect("禁用 Git 插件");
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "vcs.git").is_none());
        assert_eq!(view.read(cx).selected_page(), GENERIC_PAGE);
        assert_eq!(
            view.read(cx).pending_switch_target().map(str::to_string),
            Some("notifications".to_string())
        );
        assert!(view.read(cx).is_dirty(cx));
        assert!(window.try_find("settings-leave-confirm").is_some());
        application
            .set_plugin_enabled("git", true)
            .expect("启用 Git 插件");
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "vcs.git").is_some());

        // 取消保留当前页与草稿；放宽确认后按 BHV 规则丢弃草稿并切换。
        view.update(cx, |view, cx| {
            view.resolve_pending_switch(false, window, cx);
        });
        assert_eq!(view.read(cx).selected_page(), GENERIC_PAGE);
        assert!(view.read(cx).is_dirty(cx));
        view.update(cx, |view, cx| view.select_page("notifications", false, cx));
        view.update(cx, |view, cx| {
            view.resolve_pending_switch(true, window, cx);
        });
        assert_eq!(view.read(cx).selected_page(), "notifications");
        assert!(!view.read(cx).is_dirty(cx));

        // 脏插件页在离开确认期间被撤回：页面消失后回退并清除确认与草稿。
        view.update(cx, |view, cx| view.select_page("tools.terminal", false, cx));
        window.render_frame(cx);
        window.click("settings-generic-tools.terminal-bool-copy_on_select", cx);
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));
        view.update(cx, |view, cx| view.select_page("vcs.git", false, cx));
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).pending_switch_target().map(str::to_string),
            Some("vcs.git".to_string())
        );
        let terminal_parent =
            tree::parent_id(view.read(cx).tree(), "tools.terminal").expect("终端页父节点");
        application
            .set_plugin_enabled("terminal", false)
            .expect("禁用终端插件");
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), terminal_parent);
        assert!(find_node(view.read(cx).tree(), "tools.terminal").is_none());
        assert_eq!(view.read(cx).pending_switch_target(), None);
        assert!(window.try_find("settings-leave-confirm").is_none());
        assert!(!view.read(cx).is_dirty(cx));
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn schema_form_page_sync_preserves_draft_across_field_changes_and_withdrawal(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_root("schema-sync");
    init_app(cx, &root, &config);
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let owner = PluginId::interned("runtime.vendor.demo");
    let page_with_fields = |fields: Vec<SettingsField>| {
        ConfigurableEP::new("runtime.vendor.demo.settings", "Demo 设置")
            .with_description("动态字段演示页")
            .with_keywords(["demo", "vendor", "设置"])
            .in_scope(SettingScope::Application)
            .with_group(OTHER_SETTINGS_GROUP_ID)
            .with_fields(fields)
            .with_factory_key(SCHEMA_FORM_FACTORY_KEY)
    };
    application
        .extensions()
        .register(
            &APPLICATION_CONFIGURABLE_EP,
            owner,
            100,
            page_with_fields(vec![
                SettingsField::text("vendor.demo.name", "名称"),
                SettingsField::boolean("vendor.demo.enabled", "启用"),
            ]),
        )
        .expect("注册演示设置页");
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "runtime.vendor.demo.settings").is_some());
        view.update(cx, |view, cx| {
            view.select_page("runtime.vendor.demo.settings", true, cx)
        });
        window.render_frame(cx);
        let name = view
            .read(cx)
            .schema_form_input("runtime.vendor.demo.settings", "vendor.demo.name")
            .expect("名称输入框");
        name.update(cx, |input, cx| input.set_value("draft-name", window, cx));
        window.click(
            "settings-schema-runtime.vendor.demo.settings-vendor.demo.enabled",
            cx,
        );
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        // 目录刷新：同页新增整数字段，已有草稿文本保持、新字段输入框创建。
        application
            .extensions()
            .remove_plugin_from(&APPLICATION_CONFIGURABLE_EP, owner);
        application
            .extensions()
            .register(
                &APPLICATION_CONFIGURABLE_EP,
                owner,
                100,
                page_with_fields(vec![
                    SettingsField::text("vendor.demo.name", "名称（更新）"),
                    SettingsField::boolean("vendor.demo.enabled", "启用"),
                    SettingsField::integer("vendor.demo.limit", "上限"),
                ]),
            )
            .expect("重新注册动态字段页");
        window.render_frame(cx);
        let name = view
            .read(cx)
            .schema_form_input("runtime.vendor.demo.settings", "vendor.demo.name")
            .expect("保留的名称输入框");
        assert_eq!(name.read(cx).value().as_ref(), "draft-name");
        assert!(
            view.read(cx)
                .schema_form_input("runtime.vendor.demo.settings", "vendor.demo.limit")
                .is_some()
        );
        assert!(view.read(cx).is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));

        // 撤回页面：选中回退父分组，状态移除且渲染不 panic。
        application
            .extensions()
            .remove_plugin_from(&APPLICATION_CONFIGURABLE_EP, owner);
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "runtime.vendor.demo.settings").is_none());
        assert_eq!(view.read(cx).selected_page(), OTHER_SETTINGS_GROUP_ID);
        assert!(
            view.read(cx)
                .schema_form_input("runtime.vendor.demo.settings", "vendor.demo.name")
                .is_none()
        );

        // 再次注册仅含布尔字段：页面回来，旧字段不显示，字段集合已重组装。
        application
            .extensions()
            .register(
                &APPLICATION_CONFIGURABLE_EP,
                owner,
                100,
                page_with_fields(vec![SettingsField::boolean("vendor.demo.enabled", "启用")]),
            )
            .expect("再次注册页");
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "runtime.vendor.demo.settings").is_some());
        view.update(cx, |view, cx| {
            view.select_page("runtime.vendor.demo.settings", true, cx)
        });
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .schema_form_input("runtime.vendor.demo.settings", "vendor.demo.name")
                .is_none()
        );
        assert!(
            window
                .try_find("settings-schema-runtime.vendor.demo.settings-vendor.demo.enabled")
                .is_some()
        );
        window.click(
            "settings-schema-runtime.vendor.demo.settings-vendor.demo.enabled",
            cx,
        );
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
    });
    let project = cx.update(|_, cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    assert_eq!(
        project
            .settings_service()
            .get_raw("vendor.demo.name")
            .expect("名称已持久化"),
        json!("draft-name")
    );
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

struct LateGenericPlugin;

impl Plugin for LateGenericPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("vendor.late", "Late Plugin", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        keyide_ui::api::settings::pages::register_generic_page_spec("tools.late", || {
            vec![keyide_ui::api::settings::pages::SectionSpec {
                title: "",
                description: "",
                options: vec![keyide_ui::api::settings::pages::OptionSpec {
                    key: "enabled",
                    label: "启用",
                    help: "",
                    kind: keyide_ui::api::settings::pages::OptionKind::Bool { default: false },
                }],
            }]
        });
        contribute_project_configurable(
            host,
            ConfigurableEP::new("tools.late", "后加载插件页")
                .with_description("运行期装载插件贡献的通用设置页")
                .with_keywords(["late", "插件"])
                .in_scope(SettingScope::Project)
                .with_group("group.tools")
                .with_factory_key("generic.page"),
        );
    }
}

#[gpui_kit::test]
fn late_loaded_generic_plugin_page_syncs_into_existing_settings_view(cx: &mut TestAppContext) {
    let (root, config) = temp_root("late-generic");
    init_app(cx, &root, &config);
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "tools.late").is_none());
        let report = application.load_plugins(&[&LateGenericPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "tools.late").is_some());
        view.update(cx, |view, cx| view.select_page("tools.late", true, cx));
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-generic-page-tools.late")
                .is_some(),
            "后加载插件页应由产品页宿主实时创建通用页草稿"
        );
        window.click("settings-generic-tools.late-bool-enabled", cx);
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        application.dispose_plugin_scope(PluginId::interned("vendor.late"));
        window.render_frame(cx);
        assert!(find_node(view.read(cx).tree(), "tools.late").is_none());
        assert_eq!(view.read(cx).selected_page(), "group.tools");
        assert!(!view.read(cx).is_dirty(cx));
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
