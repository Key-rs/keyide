//! F-5 通用设置壳测试：provider 注册/覆盖/缺失降级、页面控制器委托与 Apply 编排。

use std::cell::Cell;
use std::rc::Rc;

use super::factory::{
    GROUP_OVERVIEW_FACTORY_KEY, PageFactoryContext, PageFactoryMode, SCHEMA_FORM_FACTORY_KEY,
    SettingsPageFactory, SettingsPageFactoryRegistry, page_factory_mode,
};
use super::tree::{NodeKind, TreeNode};
use super::{
    SettingsApplyContext, SettingsCatalogProvider, SettingsPageInit, SettingsPagesController,
    SettingsPagesProvider, SettingsView, catalog_tree, install_settings_catalog_provider,
    install_settings_pages_provider, search, settings_catalog_provider, settings_pages_provider,
};
use crate::host::{UiHost, WindowHost, install_host_services};
use gpui_kit::{AnyWindowHandle, TestAppContext};
use keyide_platform::application::{Application, Project};

struct StaticCatalogProvider(Vec<TreeNode>);

impl SettingsCatalogProvider for StaticCatalogProvider {
    fn build_tree(&self, _: Option<&Application>) -> Vec<TreeNode> {
        self.0.clone()
    }
}

fn tree(ids: &[&str]) -> Vec<TreeNode> {
    ids.iter()
        .map(|id| TreeNode::leaf_with(id, id, "probe", NodeKind::Page))
        .collect()
}

#[derive(Default)]
struct ControllerStats {
    dirty: Cell<bool>,
    validate_calls: Cell<u32>,
    apply_calls: Cell<u32>,
    mark_saved_calls: Cell<u32>,
    event_batches: Cell<u32>,
    key_down_calls: Cell<u32>,
}

struct FakePagesController {
    default_page: Option<String>,
    stats: Rc<ControllerStats>,
}

impl SettingsPagesController for FakePagesController {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn default_page(&self) -> Option<String> {
        self.default_page.clone()
    }

    fn is_dirty(&self, _: &gpui_kit::App) -> bool {
        self.stats.dirty.get()
    }

    fn page_dirty(&self, page_id: &str, _: &gpui_kit::App) -> bool {
        self.stats.dirty.get() && self.default_page.as_deref() == Some(page_id)
    }

    fn validate(&self, _: &gpui_kit::App) -> Result<(), (String, String)> {
        self.stats
            .validate_calls
            .set(self.stats.validate_calls.get() + 1);
        Ok(())
    }

    fn apply(
        &mut self,
        _: &mut gpui_kit::App,
        _: &SettingsApplyContext,
    ) -> Result<(), (String, String)> {
        self.stats.apply_calls.set(self.stats.apply_calls.get() + 1);
        self.stats.dirty.set(false);
        Ok(())
    }

    fn mark_saved(&mut self, _: &mut gpui_kit::App) {
        self.stats
            .mark_saved_calls
            .set(self.stats.mark_saved_calls.get() + 1);
    }

    fn consume_settings_events(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::App,
        _: &[keyide_platform::settings::SettingsChanged],
    ) {
        self.stats
            .event_batches
            .set(self.stats.event_batches.get() + 1);
    }

    fn render_page(
        &self,
        _: &str,
        _: &str,
        _: &TreeNode,
        _: &crate::design::Settings,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::App,
    ) -> Option<gpui_kit::AnyElement> {
        None
    }

    fn on_key_down(
        &self,
        _: &gpui_kit::KeyDownEvent,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::App,
    ) -> bool {
        self.stats
            .key_down_calls
            .set(self.stats.key_down_calls.get() + 1);
        false
    }
}

struct FakePagesProvider {
    default_page: &'static str,
    dirty: bool,
    stats: Rc<ControllerStats>,
}

impl SettingsPagesProvider for FakePagesProvider {
    fn create(
        &self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<SettingsView>,
        init: &SettingsPageInit,
    ) -> Box<dyn SettingsPagesController> {
        assert!(
            init.view.upgrade().is_some(),
            "初始化上下文应携带有效视图弱引用"
        );
        self.stats.dirty.set(self.dirty);
        Box::new(FakePagesController {
            default_page: Some(self.default_page.to_string()),
            stats: Rc::clone(&self.stats),
        })
    }
}

struct FakeWindowHost {
    application: Application,
    project: Project,
}

impl WindowHost for FakeWindowHost {
    fn window_id(&self) -> keyide_platform::ui::host::HostWindowId {
        keyide_platform::ui::host::HostWindowId::new(0)
    }

    fn application(&self) -> Application {
        self.application.clone()
    }

    fn project(&self) -> Project {
        self.project.clone()
    }

    fn active_file(&self, _: &gpui_kit::App) -> Option<keyide_platform::ui::host::ActiveFileInfo> {
        None
    }

    fn context_data(&self, _: &gpui_kit::App, _: &str) -> Option<String> {
        None
    }

    fn open_file(
        &self,
        _: &std::path::Path,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::App,
    ) -> Result<(), String> {
        Ok(())
    }
}

struct FakeUiHost {
    application: Application,
    project: Project,
}

impl UiHost for FakeUiHost {
    fn application(&self, _: &gpui_kit::App) -> Option<Application> {
        Some(self.application.clone())
    }

    fn project(&self, _: &gpui_kit::App) -> Option<Project> {
        Some(self.project.clone())
    }

    fn window_host(&self, _: &gpui_kit::App, _: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
        Some(Rc::new(FakeWindowHost {
            application: self.application.clone(),
            project: self.project.clone(),
        }))
    }

    fn log_error(&self, _: &str) {}

    fn log_warn(&self, _: &str) {}
}

fn install_fake_project_host(cx: &mut gpui_kit::App) -> Project {
    let base = std::env::temp_dir().join(format!(
        "keyide-ui-settings-provider-{}",
        std::process::id()
    ));
    let application = Application::new(base.join("config"));
    let project = application.open_project("probe-project");
    install_host_services(
        cx,
        Rc::new(FakeUiHost {
            application,
            project: project.clone(),
        }),
    );
    project
}

#[gpui_kit::test]
fn missing_providers_use_default_core_tree_and_page_host(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert!(settings_catalog_provider(cx).is_none());
        assert!(settings_pages_provider(cx).is_none());
        assert!(!catalog_tree(cx, None).is_empty());
        assert!(!search(cx, None, "外观", 10).is_empty());
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert!(!view.tree().is_empty());
        assert_eq!(view.selected_page(), "look-feel");
        assert!(view.message().is_none());
        assert!(view.error_page().is_none());
        let controller = view.pages_controller();
        let controller = controller.borrow();
        assert_eq!(controller.default_page().as_deref(), Some("look-feel"));
        assert!(!controller.inputs(cx).is_empty());
        assert!(!controller.is_dirty(cx));
        assert!(!controller.page_dirty("run", cx));
    });
}

#[gpui_kit::test]
fn catalog_provider_install_overrides_previous_tree_and_search(cx: &mut TestAppContext) {
    let first = Rc::new(StaticCatalogProvider(tree(&["alpha", "shared"])));
    cx.update(|cx| install_settings_catalog_provider(cx, first));
    cx.read(|cx| {
        let tree = catalog_tree(cx, None);
        assert_eq!(
            tree.iter().map(|node| node.id.as_str()).collect::<Vec<_>>(),
            vec!["alpha", "shared"]
        );
        let hits = search(cx, None, "alpha", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page_id, "alpha");
        assert!(search(cx, None, "beta", 10).is_empty());
    });

    let second = Rc::new(StaticCatalogProvider(tree(&["beta"])));
    cx.update(|cx| install_settings_catalog_provider(cx, second));
    cx.read(|cx| {
        let tree = catalog_tree(cx, None);
        assert_eq!(
            tree.iter().map(|node| node.id.as_str()).collect::<Vec<_>>(),
            vec!["beta"]
        );
        assert!(search(cx, None, "alpha", 10).is_empty());
        let hits = search(cx, None, "beta", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page_id, "beta");
    });
}

#[gpui_kit::test]
fn pages_provider_override_drives_default_page_dirty_state_and_apply(cx: &mut TestAppContext) {
    cx.update(|cx| {
        install_settings_catalog_provider(
            cx,
            Rc::new(StaticCatalogProvider(tree(&["alpha", "beta"]))),
        );
        let _project = install_fake_project_host(cx);
    });
    let stats_a = Rc::new(ControllerStats::default());
    cx.update(|cx| {
        install_settings_pages_provider(
            cx,
            Rc::new(FakePagesProvider {
                default_page: "alpha",
                dirty: true,
                stats: Rc::clone(&stats_a),
            }),
        );
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.selected_page(), "alpha");
            assert!(view.is_dirty(cx));
            assert!(view.node_dirty(&TreeNode::leaf("alpha", "alpha"), cx));
            assert!(!view.node_dirty(&TreeNode::leaf("beta", "beta"), cx));
            assert_eq!(view.apply_all(cx), Ok(()));
            assert!(!view.is_dirty(cx));
            assert_eq!(view.message(), Some("设置已应用"));
        });
    });
    assert_eq!(stats_a.validate_calls.get(), 1);
    assert_eq!(stats_a.apply_calls.get(), 1);
    assert_eq!(stats_a.mark_saved_calls.get(), 1);

    let stats_b = Rc::new(ControllerStats::default());
    cx.update(|_, cx| {
        install_settings_pages_provider(
            cx,
            Rc::new(FakePagesProvider {
                default_page: "beta",
                dirty: false,
                stats: Rc::clone(&stats_b),
            }),
        );
    });
    let (view_b, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|_, cx| {
        let view_b = view_b.read(cx);
        assert_eq!(view_b.selected_page(), "beta");
        assert!(!view_b.is_dirty(cx));
        assert_eq!(stats_b.apply_calls.get(), 0);
        assert_eq!(stats_b.mark_saved_calls.get(), 0);
    });
}

struct ProbeFactory(&'static str);

impl SettingsPageFactory for ProbeFactory {
    fn render(
        &self,
        _context: &PageFactoryContext,
        node: &TreeNode,
        _style: &crate::design::Settings,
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

#[test]
fn page_factory_mode_classifies_group_overview_schema_form_and_custom() {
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

    let mut registry = SettingsPageFactoryRegistry::new();
    assert!(registry.is_empty());
    assert!(
        registry
            .register("custom.page", Rc::new(ProbeFactory("first")))
            .is_none()
    );
    assert!(registry.contains_key("custom.page"));
    assert_eq!(registry.keys(), vec!["custom.page".to_string()]);
    assert_eq!(registry.len(), 1);
    assert!(registry.get("custom.page").is_some());
    assert!(
        registry
            .register("custom.page", Rc::new(ProbeFactory("second")))
            .is_some()
    );
    assert!(registry.unregister("custom.page").is_some());
    assert!(registry.is_empty());
}

#[test]
fn fallback_after_removal_prefers_parent_then_nearest_visible_node() {
    use super::tree::fallback_after_removal;

    let old_group = vec![TreeNode::group(
        "root",
        "Root",
        "",
        vec![
            TreeNode::leaf_with("a", "A", "", NodeKind::Page),
            TreeNode::leaf_with("b", "B", "", NodeKind::Page),
            TreeNode::leaf_with("c", "C", "", NodeKind::Page),
        ],
    )];
    let new_group = vec![TreeNode::group(
        "root",
        "Root",
        "",
        vec![
            TreeNode::leaf_with("a", "A", "", NodeKind::Page),
            TreeNode::leaf_with("c", "C", "", NodeKind::Page),
        ],
    )];
    assert_eq!(
        fallback_after_removal(&old_group, "b", &new_group, &[]),
        Some("root".to_string()),
        "父页仍在时优先回退父页"
    );

    let old_flat = vec![
        TreeNode::leaf_with("a", "A", "", NodeKind::Page),
        TreeNode::leaf_with("b", "B", "", NodeKind::Page),
        TreeNode::leaf_with("c", "C", "", NodeKind::Page),
    ];
    let new_flat = vec![
        TreeNode::leaf_with("a", "A", "", NodeKind::Page),
        TreeNode::leaf_with("c", "C", "", NodeKind::Page),
    ];
    assert_eq!(
        fallback_after_removal(&old_flat, "b", &new_flat, &[]),
        Some("a".to_string()),
        "无父页时回退旧树中最近的可见相邻页"
    );

    let new_unrelated = vec![TreeNode::leaf_with("x", "X", "", NodeKind::Page)];
    assert_eq!(
        fallback_after_removal(&old_group, "a", &new_unrelated, &[]),
        None
    );
    assert_eq!(
        fallback_after_removal(&old_group, "a", &new_group, &["zzz".to_string()]),
        None,
        "父页与相邻页都被搜索过滤时交由调用方继续回退"
    );
}
