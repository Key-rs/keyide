use super::*;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::ui::settings::{
    DEFAULT_OTHER_GROUP_TITLE, OTHER_SETTINGS_GROUP_ID, SearchableOptionContribution,
    SettingsDiagnosticKind, SettingsOwner, SettingsPlacement, SettingsSnapshot,
    contribute_application_configurable, contribute_project_configurable,
    contribute_searchable_options, contribute_settings_editor, contribute_settings_group,
    declare_extensions,
};
use std::cell::Cell;

struct PagePlugin;
impl Plugin for PagePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("settings-plugin", "Settings Plugin", "1.0")
    }
    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_settings_group(
            host,
            ConfigurableGroupDescriptor::new("group.appearance", "外观"),
        );
        contribute_application_configurable(
            host,
            ConfigurableEP::new("app.page", "应用页")
                .with_group("group.appearance")
                .with_description("应用设置")
                .with_keywords(["alpha"])
                .with_field(SettingsField::integer("app.count", "数量")),
        );
        contribute_project_configurable(
            host,
            ConfigurableEP::new("project.page", "工程页")
                .in_scope(SettingScope::Project)
                .as_custom(),
        );
        contribute_searchable_options(
            host,
            SearchableOptionContribution::new("app.page").with_option("隐藏选项"),
        );
        contribute_settings_editor(
            host,
            SettingsEditorDescriptor::new("editor.keymap", "keymap", "keymap.factory"),
        );
    }
}

fn app() -> Application {
    let app = Application::new(
        std::env::temp_dir().join(format!("keyide-ui-settings-{}", std::process::id())),
    );
    declare_extensions(&app).expect("声明设置 EP");
    let report = app.load_plugins(&[&PagePlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    app
}

fn schema_ep(id: &str, title: &str) -> ConfigurableEP {
    ConfigurableEP::new(id, title).with_field(SettingsField::text(
        format!("{}.value", id.replace(['.', '-'], "_")),
        "值",
    ))
}

#[test]
fn catalog_ingests_eps_groups_legacy_pages_search_options_and_editors() {
    let app = app();
    let legacy = settings_pages::Configurable::new("legacy.page", "旧页")
        .with_parent("group.appearance")
        .with_keywords(&["legacy"])
        .with_field(SettingsField::text("legacy.value", "值"));
    let mut catalog = SettingsCatalog::from_application(&app);
    catalog.add_legacy_page(&legacy, Some("legacy-plugin".to_string()));
    assert_eq!(catalog.page_count(), 3);
    assert!(catalog.page("app.page").is_some());
    assert_eq!(
        catalog.page("project.page").unwrap().scope,
        SettingScope::Project
    );
    assert_eq!(
        catalog.page("legacy.page").unwrap().plugin.as_deref(),
        Some("legacy-plugin")
    );
    assert_eq!(
        catalog.page("legacy.page").unwrap().kind,
        SettingsNodeKind::Schema
    );
    assert_eq!(
        catalog.page("legacy.page").unwrap().owner,
        SettingsOwner::plugin("legacy-plugin")
    );
    assert_eq!(catalog.editor_for("app.page"), None);
    assert_eq!(
        catalog
            .editor_for("keymap")
            .map(|editor| editor.factory_key.as_str()),
        Some("keymap.factory")
    );
    assert!(catalog.find("app.page").is_some());
    assert!(catalog.path_of("app.page").is_some());
    assert!(catalog.first_page().is_some());
    let hits = catalog.search("alpha", 10);
    assert!(hits.iter().any(|hit| hit.page_id == "app.page"));
    assert!(
        catalog
            .search("隐藏选项", 10)
            .iter()
            .any(|hit| hit.page_id == "app.page")
    );
    assert!(
        catalog
            .search("legacy", 10)
            .iter()
            .any(|hit| hit.page_id == "legacy.page")
    );
    assert!(catalog.search("", 10).is_empty());
}

struct FakeConfigurable {
    name: &'static str,
    modified: Rc<Cell<bool>>,
    applied: Rc<Cell<u32>>,
    reset: Rc<Cell<u32>>,
    error: Rc<RefCell<Option<ValidationInfo>>>,
}

impl Configurable for FakeConfigurable {
    fn is_modified(&self) -> bool {
        self.modified.get()
    }
    fn apply(&self) -> Result<(), ValidationInfo> {
        if let Some(error) = self.error.borrow().clone() {
            return Err(error);
        }
        self.applied.set(self.applied.get() + 1);
        self.modified.set(false);
        Ok(())
    }
    fn reset(&self) {
        self.reset.set(self.reset.get() + 1);
        self.modified.set(false);
    }
    fn display_name(&self) -> String {
        self.name.to_string()
    }
    fn validate(&self) -> Option<ValidationInfo> {
        self.error.borrow().clone()
    }
}

struct Colleague(Rc<RefCell<Vec<String>>>);
impl OptionsEditorColleague for Colleague {
    fn on_selection_changed(&self, page_id: Option<&str>) {
        self.0
            .borrow_mut()
            .push(format!("select:{}", page_id.unwrap_or("none")));
    }
    fn on_modified_changed(&self, page_id: &str, modified: bool) {
        self.0
            .borrow_mut()
            .push(format!("modified:{page_id}:{modified}"));
    }
    fn on_errors_changed(&self, page_id: &str, error: Option<&str>) {
        self.0
            .borrow_mut()
            .push(format!("error:{page_id}:{}", error.unwrap_or("none")));
    }
}

#[test]
fn session_apply_all_failure_selects_page_and_keeps_dirty_then_cancel_resets() {
    let context = OptionsEditorContext::new();
    let events = Rc::new(RefCell::new(Vec::new()));
    context.add_colleague(Rc::new(Colleague(Rc::clone(&events))));
    let session = SettingsSession::new(context.clone());
    let modified = Rc::new(Cell::new(true));
    let applied = Rc::new(Cell::new(0));
    let reset = Rc::new(Cell::new(0));
    let error = Rc::new(RefCell::new(Some(ValidationInfo::new("校验失败"))));
    session.register(
        "bad",
        Rc::new(FakeConfigurable {
            name: "坏页",
            modified: Rc::clone(&modified),
            applied: Rc::clone(&applied),
            reset: Rc::clone(&reset),
            error: Rc::clone(&error),
        }),
    );
    context.set_modified("bad", true);
    let (page, info) = session.apply_all().expect_err("校验失败");
    assert_eq!(page, "bad");
    assert_eq!(info.message, "校验失败");
    assert_eq!(context.current_page().as_deref(), Some("bad"));
    assert_eq!(context.error("bad").as_deref(), Some("校验失败"));
    assert!(context.is_modified("bad"));
    *error.borrow_mut() = None;
    let applied_pages = session.apply_all().expect("应用成功");
    assert_eq!(applied_pages, vec!["bad".to_string()]);
    assert_eq!(applied.get(), 1);
    assert!(!context.is_modified("bad"));
    assert!(context.error("bad").is_none());
    context.set_modified("bad", true);
    session.cancel_all();
    assert_eq!(reset.get(), 1);
    assert!(!context.is_modified("bad"));
    assert!(events.borrow().iter().any(|event| event == "select:bad"));
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| event == "modified:bad:true")
    );
}

#[test]
fn dialog_navigation_search_sidebar_pin_apply_cancel_and_show_settings_util() {
    let app = app();
    let catalog = SettingsCatalog::from_application(&app);
    let mut dialog = SettingsDialog::new("d1", catalog.clone());
    assert!(dialog.is_open());
    assert!(dialog.select_page("app.page"));
    assert!(dialog.select_page("project.page"));
    assert_eq!(dialog.back().as_deref(), Some("app.page"));
    assert_eq!(dialog.forward().as_deref(), Some("project.page"));
    assert!(!dialog.select_page("missing"));
    dialog.set_search_query("alpha");
    assert_eq!(dialog.search(10).len(), 1);
    dialog.toggle_sidebar();
    assert!(!dialog.sidebar_visible());
    dialog.pin(true);
    assert!(dialog.is_pinned());

    let schema = Rc::new(SchemaConfigurable::new(
        ConfigurableEP::new("app.page", "应用页")
            .with_field(SettingsField::integer("app.count", "数量")),
    ));
    schema.mark_saved();
    schema.set_value("app.count", "3");
    assert!(schema.is_modified());
    dialog.session.register("app.page", schema.clone());
    dialog.session.context().set_modified("app.page", true);
    let applied = dialog.apply().expect("应用");
    assert_eq!(applied, vec!["app.page".to_string()]);
    assert!(!schema.is_modified());
    schema.set_value("app.count", "bad");
    dialog.session.context().set_modified("app.page", true);
    let (page, error) = dialog.apply().expect_err("整数校验失败");
    assert_eq!(page, "app.page");
    assert!(error.message.contains("整数"));
    dialog.cancel();
    assert!(!dialog.is_open());

    let util = ShowSettingsUtil::default_factory();
    let first = util.open(catalog.clone());
    let second = util.open(catalog.clone());
    assert_eq!(first, second, "单实例复用");
    assert_eq!(util.current_id().as_deref(), Some(first.as_str()));
    util.close();
    let reopened = util.open(catalog);
    assert_eq!(reopened, first);
    let custom = ShowSettingsUtil::new(Rc::new(CustomFactory));
    assert_eq!(custom.open(SettingsCatalog::new()), "custom-dialog");
}

struct CustomFactory;
impl SettingsDialogFactory for CustomFactory {
    fn create_dialog(&self, catalog: SettingsCatalog) -> SettingsDialog {
        SettingsDialog::new("custom-dialog", catalog)
    }
}

#[test]
fn configurable_wrapper_and_editor_registry_delegate() {
    let modified = Rc::new(Cell::new(true));
    let applied = Rc::new(Cell::new(0));
    let reset = Rc::new(Cell::new(0));
    let wrapper = ConfigurableWrapper::new(
        "page",
        Rc::new(FakeConfigurable {
            name: "页",
            modified: Rc::clone(&modified),
            applied: Rc::clone(&applied),
            reset: Rc::clone(&reset),
            error: Rc::new(RefCell::new(None)),
        }),
    );
    assert!(wrapper.is_modified());
    wrapper.apply().unwrap();
    assert_eq!(applied.get(), 1);
    wrapper.reset();
    assert_eq!(reset.get(), 1);
    wrapper.dispose_ui_resources();

    struct FakeEditor(&'static str);
    impl SettingsEditor for FakeEditor {
        fn id(&self) -> &str {
            self.0
        }
    }
    let mut registry = SettingsEditorRegistry::new();
    assert!(registry.register(Rc::new(FakeEditor("keymap"))));
    assert!(!registry.register(Rc::new(FakeEditor("keymap"))));
    assert_eq!(registry.len(), 1);
    assert!(registry.get("keymap").is_some());
    assert!(registry.unregister("keymap"));
    assert!(registry.is_empty());
    let _ = gpui_kit::div();
    let _: Option<AnyElement> = None;
}

struct OptionTreePlugin;
impl Plugin for OptionTreePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("option-tree-plugin", "Option Tree Plugin", "1.0")
    }
    fn contribute(&self, host: &mut PluginHost<'_>) {
        use keyide_platform::ui::settings::{
            SettingsOptionControl, SettingsOptionDescriptor, SettingsOptionValue,
        };
        contribute_settings_group(
            host,
            ConfigurableGroupDescriptor::new("group.tree", "树分组").with_icon("settings.general"),
        );
        contribute_application_configurable(
            host,
            ConfigurableEP::new("tree.page", "树设置页")
                .with_group("group.tree")
                .with_help_link("settings://tree")
                .with_keywords(["tree-root"])
                .with_option(
                    SettingsOptionDescriptor::new(
                        "proxy",
                        "代理开关",
                        SettingsOptionControl::CheckBox,
                        SettingsOptionValue::Bool(false),
                    )
                    .with_keywords(["network"]),
                )
                .with_option(
                    SettingsOptionDescriptor::new(
                        "proxy.host",
                        "代理主机",
                        SettingsOptionControl::Text,
                        SettingsOptionValue::Text(String::new()),
                    )
                    .with_description("上游代理地址")
                    .with_keywords(["upstream", "endpoint"])
                    .linked_to("proxy"),
                )
                .with_child(
                    ConfigurableEP::new("tree.page.editor", "编辑器子页")
                        .with_option(SettingsOptionDescriptor::new(
                            "soft_wrap",
                            "自动换行",
                            SettingsOptionControl::CheckBox,
                            SettingsOptionValue::Bool(true),
                        ))
                        .with_child(
                            ConfigurableEP::new("tree.page.editor.advanced", "高级子页")
                                .with_help_link("settings://tree/editor/advanced"),
                        ),
                ),
        );
    }
}

#[test]
fn catalog_option_level_search_dynamic_nested_subpages_icons_and_help_links() {
    let app = Application::new(
        std::env::temp_dir().join(format!("keyide-ui-settings-tree-{}", std::process::id())),
    );
    declare_extensions(&app).expect("声明设置 EP");
    let report = app.load_plugins(&[&OptionTreePlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let catalog = SettingsCatalog::from_application(&app);
    // 动态 EP 子页多层递归投影
    assert!(catalog.page("tree.page").is_some());
    assert!(catalog.page("tree.page.editor").is_some());
    let advanced = catalog.page("tree.page.editor.advanced").expect("三级子页");
    assert_eq!(advanced.path, "树分组 / 树设置页 / 编辑器子页 / 高级子页");
    assert_eq!(
        advanced.help_link.as_deref(),
        Some("settings://tree/editor/advanced")
    );
    assert_eq!(
        catalog.page("tree.page").unwrap().help_link.as_deref(),
        Some("settings://tree")
    );
    // 分组图标与范围标记
    assert_eq!(catalog.icon_for("group.tree"), Some("settings.general"));
    assert_eq!(catalog.icon_for("tree.page"), None);
    assert_eq!(
        SettingsCatalog::scope_badge(SettingScope::Project),
        "project"
    );
    assert_eq!(
        SettingsCatalog::scope_badge(SettingScope::Application),
        "application"
    );
    // 选项级搜索命中并返回 option_id
    assert_eq!(catalog.options_for("tree.page").len(), 2);
    let hits = catalog.search("upstream endpoint", 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].page_id, "tree.page");
    assert_eq!(hits[0].option_id.as_deref(), Some("proxy.host"));
    let page_hits = catalog.search("tree-root", 10);
    assert_eq!(page_hits.len(), 1);
    assert_eq!(page_hits[0].option_id, None);
    let child_hits = catalog.search("自动换行", 10);
    assert_eq!(child_hits.len(), 1);
    assert_eq!(child_hits[0].page_id, "tree.page.editor");
    assert_eq!(child_hits[0].option_id.as_deref(), Some("soft_wrap"));
    // 空 Schema 子页产生 MissingContent 诊断（不影响目录投影）。
    let missing = catalog
        .snapshot()
        .diagnostics_of(SettingsDiagnosticKind::MissingContent);
    assert!(
        missing
            .iter()
            .any(|diagnostic| diagnostic.id == "tree.page.editor.advanced")
    );
}

#[test]
fn catalog_orders_roots_and_siblings_by_weight_desc_then_title_then_id() {
    let mut catalog = SettingsCatalog::new();
    catalog.add_group(ConfigurableGroupDescriptor::new("group.main", "主分组").with_weight(50));
    catalog.add_page(&schema_ep("root.low", "Beta").with_group_weight(1), None);
    catalog.add_page(&schema_ep("root.high", "Zeta").with_group_weight(9), None);
    catalog.add_page(
        &schema_ep("root.same.b", "Alpha").with_group_weight(5),
        None,
    );
    catalog.add_page(
        &schema_ep("root.same.a", "Alpha").with_group_weight(5),
        None,
    );
    catalog.add_page(
        &schema_ep("child.b", "乙")
            .with_group("group.main")
            .with_group_weight(2),
        None,
    );
    catalog.add_page(
        &schema_ep("child.a", "甲")
            .with_group("group.main")
            .with_group_weight(3),
        None,
    );
    catalog.add_page(
        &schema_ep("child.c", "丙")
            .with_group("group.main")
            .with_group_weight(2),
        None,
    );
    let root_ids: Vec<&str> = catalog
        .roots()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(
        root_ids,
        vec![
            "group.main",
            "root.high",
            "root.same.a",
            "root.same.b",
            "root.low"
        ]
    );
    let main = catalog.find("group.main").expect("主分组");
    let child_ids: Vec<&str> = main.children.iter().map(|node| node.id.as_str()).collect();
    assert_eq!(child_ids, vec!["child.a", "child.c", "child.b"]);
    assert_eq!(catalog.find("child.a").unwrap().path, "主分组 / 甲");
    assert_eq!(catalog.find("child.a").unwrap().weight, 3);
    assert_eq!(catalog.find("child.b").unwrap().weight, 2);
    assert!(
        catalog.diagnostics().is_empty(),
        "{:?}",
        catalog.diagnostics()
    );
}

#[test]
fn catalog_resolves_root_group_page_and_slot_placements_with_slot_mismatch_diagnostic() {
    let mut catalog = SettingsCatalog::new();
    catalog.add_group(
        ConfigurableGroupDescriptor::new("group.general", "通用")
            .with_children_ep("general.children"),
    );
    catalog.add_page(&schema_ep("root.page", "根页"), None);
    catalog.add_page(
        &schema_ep("group.page", "组内页").with_group("group.general"),
        None,
    );
    catalog.add_page(
        &schema_ep("composite.page", "复合页").with_group("group.general"),
        None,
    );
    catalog.add_page(
        &schema_ep("page.child", "父页子页").with_parent("composite.page"),
        None,
    );
    catalog.add_page(
        &schema_ep("slot.child", "槽子页")
            .with_parent("group.general")
            .with_slot("general.children"),
        None,
    );
    assert_eq!(
        catalog.find("root.page").unwrap().placement,
        SettingsPlacement::Root
    );
    assert_eq!(
        catalog.find("group.page").unwrap().placement,
        SettingsPlacement::Group {
            group_id: "group.general".to_string()
        }
    );
    assert_eq!(
        catalog.find("composite.page").unwrap().placement,
        SettingsPlacement::Group {
            group_id: "group.general".to_string()
        }
    );
    assert_eq!(
        catalog.find("page.child").unwrap().placement,
        SettingsPlacement::Page {
            parent_id: "composite.page".to_string()
        }
    );
    let expected_slot = SettingsPlacement::Slot {
        parent_id: "group.general".to_string(),
        slot: "general.children".to_string(),
    };
    assert_eq!(catalog.find("slot.child").unwrap().placement, expected_slot);
    assert_eq!(
        catalog.page("slot.child").unwrap().placement,
        SettingsPlacement::Slot {
            parent_id: "group.general".to_string(),
            slot: "general.children".to_string()
        }
    );
    assert_eq!(
        catalog.find("slot.child").unwrap().slot.as_deref(),
        Some("general.children")
    );
    assert!(
        catalog.diagnostics().is_empty(),
        "{:?}",
        catalog.diagnostics()
    );

    let mut mismatch = SettingsCatalog::new();
    mismatch.add_group(
        ConfigurableGroupDescriptor::new("group.a", "甲").with_children_ep("a.children"),
    );
    mismatch.add_page(
        &schema_ep("bad.slot", "错槽页")
            .with_parent("group.a")
            .with_slot("b.children"),
        None,
    );
    let slot_errors = mismatch
        .snapshot()
        .diagnostics_of(SettingsDiagnosticKind::SlotMismatch);
    assert_eq!(slot_errors.len(), 1);
    assert_eq!(slot_errors[0].id, "bad.slot");
    assert_eq!(mismatch.diagnostics().len(), 1);
    assert_eq!(
        mismatch.diagnostics()[0].kind,
        SettingsDiagnosticKind::SlotMismatch
    );
    assert!(mismatch.page("bad.slot").is_some());
}

struct FilterPlugin;

impl Plugin for FilterPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("filter.plugin", "Filter Plugin", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_settings_group(
            host,
            ConfigurableGroupDescriptor::new("filter.group", "过滤组"),
        );
        contribute_application_configurable(
            host,
            ConfigurableEP::new("filter.app", "过滤应用页")
                .with_group("filter.group")
                .with_field(SettingsField::text("filter.app.value", "值")),
        );
        contribute_project_configurable(
            host,
            ConfigurableEP::new("filter.project", "非默认工程页")
                .in_scope(SettingScope::Project)
                .non_default_project()
                .with_field(SettingsField::text("filter.project.value", "值")),
        );
    }
}

#[test]
fn catalog_filters_disabled_plugins_and_non_default_project_pages() {
    let app = Application::new(
        std::env::temp_dir().join(format!("keyide-ui-settings-filter-{}", std::process::id())),
    );
    declare_extensions(&app).expect("声明设置 EP");
    let report = app.load_plugins(&[&FilterPlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let mut catalog = SettingsCatalog::from_application(&app);
    assert!(catalog.page("filter.app").is_some());
    assert!(catalog.page("filter.project").is_none());
    assert!(catalog.find("filter.group").is_some());
    assert_eq!(
        catalog.page("filter.app").unwrap().owner,
        SettingsOwner::plugin("filter.plugin")
    );
    assert!(
        catalog.diagnostics().is_empty(),
        "{:?}",
        catalog.diagnostics()
    );

    catalog.set_non_default_project(true);
    let project = catalog.page("filter.project").expect("非默认工程页");
    assert_eq!(project.scope, SettingScope::Project);
    assert_eq!(project.owner, SettingsOwner::plugin("filter.plugin"));

    app.set_plugin_enabled("filter.plugin", false)
        .expect("禁用插件");
    catalog.refresh();
    assert_eq!(catalog.page_count(), 0);
    assert!(catalog.find("filter.group").is_none());
    assert!(catalog.find("filter.app").is_none());
    assert!(catalog.find("filter.project").is_none());

    app.set_plugin_enabled("filter.plugin", true)
        .expect("启用插件");
    catalog.refresh();
    assert_eq!(catalog.page_count(), 2);
    assert!(catalog.page("filter.app").is_some());
    assert!(catalog.page("filter.project").is_some());

    catalog.set_disabled_plugins(["filter.plugin".to_string()]);
    assert_eq!(catalog.page_count(), 0);
    catalog.set_disabled_plugins(Vec::<String>::new());
    assert_eq!(catalog.page_count(), 2);

    catalog.set_non_default_project(false);
    assert!(catalog.page("filter.project").is_none());
    assert!(catalog.page("filter.app").is_some());
    assert_eq!(catalog.page_count(), 1);
}

#[test]
fn catalog_surfaces_duplicate_orphan_cycle_and_missing_factory_diagnostics() {
    let mut catalog = SettingsCatalog::new();
    catalog.add_page(&schema_ep("dup", "先注册"), None);
    catalog.add_page(&schema_ep("dup", "后注册"), None);
    catalog.add_page(
        &schema_ep("orphan", "孤儿").with_parent("missing.parent"),
        None,
    );
    catalog.add_page(&schema_ep("cycle.a", "环 A").with_parent("cycle.b"), None);
    catalog.add_page(&schema_ep("cycle.b", "环 B").with_parent("cycle.a"), None);
    catalog.add_page(
        &schema_ep("self.cycle", "自环").with_parent("self.cycle"),
        None,
    );
    catalog.add_page(
        &ConfigurableEP::new("missing.factory", "缺工厂").with_factory_key("no.factory"),
        None,
    );
    catalog.register_factory("known.factory");
    catalog.add_page(
        &ConfigurableEP::new("known.factory.page", "已知工厂").with_factory_key("known.factory"),
        None,
    );

    let snapshot = catalog.snapshot();
    assert_eq!(snapshot.find("dup").unwrap().title, "先注册");
    assert_eq!(catalog.page("dup").unwrap().title, "先注册");
    assert_eq!(
        snapshot
            .diagnostics_of(SettingsDiagnosticKind::DuplicateId)
            .len(),
        1
    );
    let orphan = catalog.find("orphan").expect("孤儿页");
    assert_eq!(
        orphan.placement,
        SettingsPlacement::Group {
            group_id: OTHER_SETTINGS_GROUP_ID.to_string()
        }
    );
    let other = catalog.find(OTHER_SETTINGS_GROUP_ID).expect("其他设置分组");
    assert_eq!(other.title, DEFAULT_OTHER_GROUP_TITLE);
    assert_eq!(catalog.page("orphan").unwrap().placement, orphan.placement);
    assert_eq!(
        snapshot.diagnostics_of(SettingsDiagnosticKind::Cycle).len(),
        3
    );
    let missing_factory = snapshot.diagnostics_of(SettingsDiagnosticKind::MissingFactory);
    assert_eq!(missing_factory.len(), 1);
    assert_eq!(missing_factory[0].id, "missing.factory");
    assert!(
        snapshot
            .diagnostics_of(SettingsDiagnosticKind::Orphan)
            .iter()
            .any(|diagnostic| diagnostic.id == "orphan")
    );
    assert!(catalog.diagnostics().iter().any(|diagnostic| {
        diagnostic.kind == SettingsDiagnosticKind::DuplicateId && diagnostic.id == "dup"
    }));
    for id in ["orphan", "cycle.a", "cycle.b", "self.cycle"] {
        assert!(catalog.find(id).is_some(), "{id} 应归入其他设置");
    }
    assert_eq!(
        catalog.snapshot().roots.last().map(|node| node.id.as_str()),
        Some(OTHER_SETTINGS_GROUP_ID)
    );
}

struct LegacyCatalogPlugin;

impl Plugin for LegacyCatalogPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("legacy-ui.plugin", "Legacy UI Plugin", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_settings_group(
            host,
            ConfigurableGroupDescriptor::new("legacy.ui.group", "旧 UI 分组"),
        );
        settings_pages::contribute(
            host,
            settings_pages::Configurable::new("legacy.ui.page", "旧 UI 页")
                .with_description("旧 UI 页说明")
                .with_keywords(&["legacy-ui", "old-ui"])
                .with_parent("legacy.ui.group")
                .in_scope(SettingScope::Project)
                .lazy()
                .with_field(SettingsField::text("legacy.ui.value", "值")),
        );
    }
}

#[test]
fn legacy_settings_page_ep_projects_to_schema_page_with_owner_and_metadata() {
    let app = Application::new(
        std::env::temp_dir().join(format!("keyide-ui-settings-legacy-{}", std::process::id())),
    );
    declare_extensions(&app).expect("声明统一设置 EP");
    settings_pages::declare_extensions(&app).expect("声明旧设置页 EP");
    let report = app.load_plugins(&[&LegacyCatalogPlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let catalog = SettingsCatalog::from_application(&app);
    let page = catalog.page("legacy.ui.page").expect("旧页投影");
    assert_eq!(page.title, "旧 UI 页");
    assert_eq!(page.description, "旧 UI 页说明");
    assert_eq!(
        page.keywords,
        vec!["legacy-ui".to_string(), "old-ui".to_string()]
    );
    assert_eq!(page.scope, SettingScope::Project);
    assert!(page.lazy);
    assert_eq!(page.fields.len(), 1);
    assert_eq!(page.fields[0].key, "legacy.ui.value");
    assert_eq!(page.plugin.as_deref(), Some("legacy-ui.plugin"));
    assert_eq!(page.owner, SettingsOwner::plugin("legacy-ui.plugin"));
    assert_eq!(page.kind, SettingsNodeKind::Schema);
    assert_ne!(page.kind, SettingsNodeKind::Legacy);
    assert_eq!(
        page.placement,
        SettingsPlacement::Group {
            group_id: "legacy.ui.group".to_string()
        }
    );
    assert_eq!(page.factory_key, None);
    assert_eq!(
        catalog.path_of("legacy.ui.page").as_deref(),
        Some("旧 UI 分组 / 旧 UI 页")
    );
    assert_eq!(page.path, "旧 UI 分组 / 旧 UI 页");
    let node = catalog.find("legacy.ui.page").expect("树节点");
    assert_eq!(node.kind, SettingsNodeKind::Schema);
    assert_eq!(node.owner, SettingsOwner::plugin("legacy-ui.plugin"));
    assert!(
        catalog
            .search("legacy-ui", 10)
            .iter()
            .any(|hit| hit.page_id == "legacy.ui.page")
    );
    assert!(
        catalog.diagnostics().is_empty(),
        "{:?}",
        catalog.diagnostics()
    );
}

#[test]
fn catalog_expands_children_provider_into_nested_pages_and_paths() {
    let mut catalog = SettingsCatalog::new();
    catalog.register_children_provider("hub.builder", |_| {
        vec![
            schema_ep("hub.dynamic.a", "动态 A"),
            schema_ep("hub.dynamic.b", "动态 B").with_children_provider("hub.nested"),
        ]
    });
    catalog.register_children_provider("hub.nested", |_| vec![schema_ep("hub.deep", "深层")]);
    catalog.add_page(
        &ConfigurableEP::new("hub", "中枢")
            .as_group()
            .with_children_provider("hub.builder"),
        None,
    );
    catalog.add_page(
        &ConfigurableEP::new("broken.hub", "坏中枢")
            .as_group()
            .with_children_provider("hub.missing"),
        None,
    );
    assert_eq!(
        catalog.path_of("hub.dynamic.a").as_deref(),
        Some("中枢 / 动态 A")
    );
    assert_eq!(
        catalog.path_of("hub.deep").as_deref(),
        Some("中枢 / 动态 B / 深层")
    );
    let deep = catalog.page("hub.deep").expect("深层动态页");
    assert_eq!(deep.path, "中枢 / 动态 B / 深层");
    assert_eq!(
        deep.placement,
        SettingsPlacement::Page {
            parent_id: "hub.dynamic.b".to_string()
        }
    );
    assert_eq!(deep.owner, SettingsOwner::ide("builtin"));
    let missing = catalog
        .snapshot()
        .diagnostics_of(SettingsDiagnosticKind::MissingProvider);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].id, "broken.hub");
    assert!(
        catalog
            .diagnostics()
            .iter()
            .all(|diagnostic| diagnostic.kind != SettingsDiagnosticKind::MissingContent)
    );
}

#[test]
fn catalog_publishes_revisions_notifies_and_unsubscribes_with_immutable_snapshots() {
    let mut catalog = SettingsCatalog::new();
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&events);
    let subscription = catalog.subscribe_changes(move |snapshot| {
        sink.borrow_mut()
            .push((snapshot.revision, snapshot.page_count()));
    });
    assert_eq!(catalog.revision(), 0);
    assert_eq!(catalog.snapshot().revision, 0);
    assert_eq!(catalog.page_count(), 0);

    let previous: Rc<SettingsSnapshot> = Rc::clone(&catalog.snapshot);
    catalog.add_page(&schema_ep("one", "一"), None);
    assert_eq!(catalog.revision(), 1);
    assert_eq!(catalog.snapshot().revision, 1);
    assert_eq!(catalog.page_count(), 1);
    assert_eq!(previous.revision, 0, "旧快照保持不可变");
    assert!(previous.roots.is_empty());
    assert_eq!(previous.page_count(), 0);

    catalog.refresh();
    assert_eq!(catalog.revision(), 2);
    assert_eq!(events.borrow().as_slice(), [(1, 1), (2, 1)]);

    drop(subscription);
    catalog.add_page(&schema_ep("two", "二"), None);
    assert_eq!(catalog.revision(), 3);
    assert_eq!(catalog.page_count(), 2);
    assert_eq!(events.borrow().len(), 2, "退订后不再收到通知");
    assert_eq!(catalog.snapshot().revision, catalog.revision());
}
