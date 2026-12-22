//! SET-3 工厂渲染测试（通用壳 GroupOverview / SchemaForm / Custom(factory_key)）。

use super::*;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::application::Application;
use keyide_platform::ui::settings::{
    SettingsOptionControl, SettingsOptionDescriptor, SettingsOptionValue,
};
use keyide_ui::api::settings::ui::factory::{
    GROUP_OVERVIEW_FACTORY_KEY, PageFactoryContext, PageFactoryMode, SCHEMA_FORM_FACTORY_KEY,
    SettingsPageFactory, clear_settings_page_factories, install_settings_page_factory,
    page_factory_mode,
};
use keyide_ui::api::settings::ui::tree::{NodeKind, TreeNode};
use keyide_ui::api::settings::ui::{SettingsCatalogProvider, install_settings_catalog_provider};
use std::rc::Rc;

struct StaticCatalogProvider(Vec<TreeNode>);

impl SettingsCatalogProvider for StaticCatalogProvider {
    fn build_tree(&self, _: Option<&Application>) -> Vec<TreeNode> {
        self.0.clone()
    }
}

struct ProbeFactory(&'static str);

impl SettingsPageFactory for ProbeFactory {
    fn render(
        &self,
        _context: &PageFactoryContext,
        node: &TreeNode,
        _style: &keyide_ui::api::design::Settings,
        _window: &mut gpui_kit::Window,
        _cx: &mut gpui_kit::App,
    ) -> Option<gpui_kit::AnyElement> {
        use gpui_kit::{
            InteractiveElement as _, IntoElement, ParentElement as _,
            StatefulInteractiveElement as _, TestSupportExt as _,
        };
        let text = format!("{}:{}", self.0, node.id);
        Some(
            gpui_kit::div()
                .id(gpui_kit::SharedString::from("settings-probe-factory"))
                .aria_label(text.clone())
                .test_support()
                .child(text)
                .into_any_element(),
        )
    }
}

fn temp_root(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-set3-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

#[test]
fn page_factory_mode_and_registry_classify_builtins_and_custom_keys() {
    let group = TreeNode::group("group.probe", "分组", "说明", Vec::new());
    assert_eq!(page_factory_mode(&group), PageFactoryMode::GroupOverview);
    let overview = TreeNode::leaf_with("overview", "总览", "说明", NodeKind::Page)
        .with_factory_key(GROUP_OVERVIEW_FACTORY_KEY);
    assert_eq!(page_factory_mode(&overview), PageFactoryMode::GroupOverview);
    let schema = TreeNode::leaf_with("schema", "Schema", "说明", NodeKind::Page)
        .with_factory_key(SCHEMA_FORM_FACTORY_KEY);
    assert_eq!(page_factory_mode(&schema), PageFactoryMode::SchemaForm);
    let custom = TreeNode::leaf_with("custom", "自定义", "说明", NodeKind::Page)
        .with_factory_key("custom.page");
    assert_eq!(
        page_factory_mode(&custom),
        PageFactoryMode::Custom("custom.page".to_string())
    );
    let mut registry = keyide_ui::api::settings::ui::factory::SettingsPageFactoryRegistry::new();
    assert!(
        registry
            .register("custom.page", Rc::new(ProbeFactory("first")))
            .is_none()
    );
    assert!(registry.contains_key("custom.page"));
    assert!(
        registry
            .register("custom.page", Rc::new(ProbeFactory("second")))
            .is_some()
    );
    assert!(registry.unregister("custom.page").is_some());
    assert!(registry.is_empty());
}

#[gpui_kit::test]
fn settings_view_dispatches_group_overview_and_custom_factory_registry(cx: &mut TestAppContext) {
    let (root, config) = temp_root("custom-factory");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let tree = vec![TreeNode::group(
        "group.probe",
        "分组",
        "分组说明",
        vec![
            TreeNode::leaf_with("alpha", "Alpha", "自定义页面", NodeKind::Page)
                .with_factory_key("custom.alpha"),
        ],
    )];
    cx.update(|cx| {
        install_settings_catalog_provider(cx, Rc::new(StaticCatalogProvider(tree)));
        clear_settings_page_factories(cx);
        install_settings_page_factory(cx, "custom.alpha", Rc::new(ProbeFactory("alpha")));
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "group.probe");
        assert_eq!(
            window.find("settings-overview-description").label(),
            Some("分组说明")
        );
        assert!(window.try_find("settings-link-alpha").is_some());
        window.click("settings-link-alpha", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "alpha");
        assert_eq!(
            window.find("settings-probe-factory").label(),
            Some("alpha:alpha")
        );
    });
    cx.update(|_, cx| clear_settings_page_factories(cx));
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

fn schema_form_tree() -> Vec<TreeNode> {
    let options = [
        SettingsOptionDescriptor::new(
            "enabled",
            "启用",
            SettingsOptionControl::CheckBox,
            SettingsOptionValue::Bool(false),
        )
        .with_persist_key("schema.page.enabled"),
        SettingsOptionDescriptor::new(
            "mode",
            "模式",
            SettingsOptionControl::ComboBox(vec!["fast".to_string(), "safe".to_string()]),
            SettingsOptionValue::Text("fast".to_string()),
        )
        .with_persist_key("schema.page.mode"),
        SettingsOptionDescriptor::new(
            "name",
            "名称",
            SettingsOptionControl::Text,
            SettingsOptionValue::Text("init".to_string()),
        )
        .with_persist_key("schema.page.name"),
        SettingsOptionDescriptor::new(
            "limit",
            "上限",
            SettingsOptionControl::Integer { min: 0, max: 10 },
            SettingsOptionValue::Int(5),
        )
        .with_persist_key("schema.page.limit"),
    ];
    vec![
        TreeNode::leaf_with(
            "schema.page",
            "Schema 页",
            "通用 Schema 表单",
            NodeKind::Page,
        )
        .with_factory_key(SCHEMA_FORM_FACTORY_KEY)
        .with_options(options),
    ]
}

#[gpui_kit::test]
fn schema_form_factory_renders_validates_applies_resets_and_searches(cx: &mut TestAppContext) {
    use keyide_platform::serde_json::json;

    let (root, config) = temp_root("schema-form");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    cx.update(|cx| {
        install_settings_catalog_provider(cx, Rc::new(StaticCatalogProvider(schema_form_tree())));
        clear_settings_page_factories(cx);
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "schema.page");
        assert!(
            window
                .try_find("settings-schema-form-schema.page")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-schema-schema.page-enabled")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-schema-schema.page-mode")
                .is_some()
        );
        let name = view
            .read(cx)
            .schema_form_input("schema.page", "name")
            .expect("名称输入框");
        name.update(cx, |input, cx| input.set_value("hello", window, cx));
        let limit = view
            .read(cx)
            .schema_form_input("schema.page", "limit")
            .expect("上限输入框");
        limit.update(cx, |input, cx| input.set_value("99", window, cx));
        window.click("settings-schema-schema.page-enabled", cx);
        window.click("settings-schema-schema.page-mode", cx);
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).error_page(), Some("schema.page"));
        assert_eq!(
            window.find("settings-modified-schema.page").label(),
            Some("错误")
        );
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("10") || message.contains("0–10"),
            "整数范围校验错误应显示: {message}"
        );

        let limit = view
            .read(cx)
            .schema_form_input("schema.page", "limit")
            .expect("上限输入框");
        limit.update(cx, |input, cx| input.set_value("8", window, cx));
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
        assert!(!view.read(cx).is_dirty(cx));

        // 修改后重置：草稿恢复为已保存值（不写盘）。
        window.click("settings-schema-schema.page-enabled", cx);
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));
        window.click("settings-schema-reset-schema.page", cx);
        window.render_frame(cx);
        assert!(!view.read(cx).is_dirty(cx));
        let name = view
            .read(cx)
            .schema_form_input("schema.page", "name")
            .expect("名称输入框");
        assert_eq!(name.read(cx).value().as_ref(), "hello");
    });
    assert_eq!(
        project
            .settings_service()
            .get_raw("schema.page.enabled")
            .expect("enabled 已持久化"),
        json!(true)
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw("schema.page.mode")
            .expect("mode 已持久化"),
        json!("safe")
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw("schema.page.name")
            .expect("name 已持久化"),
        json!("hello")
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw("schema.page.limit")
            .expect("limit 已持久化"),
        json!(8)
    );
    let hits = cx.update(|_, cx| {
        view.read(cx)
            .schema_form_option_search("schema.page", "名称")
    });
    assert!(
        hits.iter()
            .any(|hit| hit.page_id == "schema.page" && hit.option_id == "name"),
        "{hits:?}"
    );
    cx.update(|_, cx| clear_settings_page_factories(cx));
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
