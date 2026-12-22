use super::*;
use crate::extensions::{ExtensionArea, ExtensionPoint};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const VALUES: ExtensionPoint<String> =
    ExtensionPoint::new("test.plugin.values", ExtensionArea::Application);
const EXTRA: ExtensionPoint<u32> = ExtensionPoint::new("test.plugin.extra", ExtensionArea::Project);

fn application() -> Application {
    Application::new(PathBuf::from("target/test-tmp/platform-plugin-tests"))
}

fn fresh_application(tag: &str) -> (Application, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "keyide-platform-plugin-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    (Application::new(&root), root)
}

struct Recorder {
    id: &'static str,
    version: &'static str,
    dependencies: Vec<PluginDependency>,
    enabled: bool,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Plugin for Recorder {
    fn descriptor(&self) -> PluginDescriptor {
        let mut descriptor = PluginDescriptor::new(self.id, self.id, self.version);
        descriptor.dependencies = self.dependencies.clone();
        descriptor.enabled = self.enabled;
        descriptor
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        self.log.borrow_mut().push(self.id);
        let _ = host.plugin_id();
    }
}

fn recorder(id: &'static str, log: &Rc<RefCell<Vec<&'static str>>>) -> Recorder {
    Recorder {
        id,
        version: "1.0",
        dependencies: Vec::new(),
        enabled: true,
        log: log.clone(),
    }
}

struct Declarer {
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Plugin for Declarer {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("declarer", "Declarer", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        self.log.borrow_mut().push("declarer");
        host.declare_extension_point(&VALUES);
    }
}

struct Contributor {
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Plugin for Contributor {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("contributor", "Contributor", "1.0").depends_on("declarer")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        self.log.borrow_mut().push("contributor");
        host.register_extension(&VALUES, 0, "hello".to_string());
    }
}

#[test]
fn dependencies_load_before_dependents_and_preserve_declaration_order() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut dependent = recorder("dependent", &log);
    dependent.dependencies = vec![PluginDependency::required("dependency")];
    let plugins: [&dyn Plugin; 2] = [&dependent, &recorder("dependency", &log)];
    let app = application();
    let report = load_plugins(&app, &plugins);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(&*log.borrow(), &["dependency", "dependent"]);
    let ids: Vec<_> = report.loaded.iter().map(|d| d.id.0).collect();
    assert_eq!(ids, ["dependency", "dependent"]);
}

#[test]
fn a_missing_dependency_fails_only_the_dependent() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut broken = recorder("broken", &log);
    broken.dependencies = vec![PluginDependency::required("missing")];
    let plugins: [&dyn Plugin; 2] = [&broken, &recorder("healthy", &log)];
    let app = application();
    let report = load_plugins(&app, &plugins);
    assert_eq!(&*log.borrow(), &["healthy"]);
    assert_eq!(report.loaded.len(), 1);
    assert_eq!(report.loaded[0].id, PluginId("healthy"));
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures[0].message.contains("missing"));
    assert_eq!(report.failures[0].plugin, PluginId("broken"));
}

#[test]
fn a_disabled_plugin_is_not_contributed_and_dependents_fail() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut disabled = recorder("sleeping", &log);
    disabled.enabled = false;
    let mut dependent = recorder("needs-sleeping", &log);
    dependent.dependencies = vec![PluginDependency::required("sleeping")];
    let plugins: [&dyn Plugin; 2] = [&disabled, &dependent];
    let app = application();
    let report = load_plugins(&app, &plugins);
    assert!(log.borrow().is_empty());
    assert_eq!(
        report.disabled,
        vec![DisabledPlugin {
            id: PluginId("sleeping"),
            reason: DisabledReason::Descriptor,
        }]
    );
    assert_eq!(
        report.disabled_reason(PluginId("sleeping")),
        Some(DisabledReason::Descriptor)
    );
    assert!(report.loaded.is_empty());
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].plugin, PluginId("needs-sleeping"));
    assert!(report.failures[0].message.contains("未启用"));
}

#[test]
fn duplicate_plugin_ids_keep_the_first_and_report_the_later() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let first = recorder("same", &log);
    let second = recorder("same", &log);
    let plugins: [&dyn Plugin; 2] = [&first, &second];
    let app = application();
    let report = load_plugins(&app, &plugins);
    assert_eq!(&*log.borrow(), &["same"]);
    assert_eq!(report.loaded.len(), 1);
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures[0].message.contains("重复"));
}

#[test]
fn a_cycle_is_reported_and_none_of_the_cycle_loads() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut a = recorder("a", &log);
    a.dependencies = vec![PluginDependency::required("b")];
    let mut b = recorder("b", &log);
    b.dependencies = vec![PluginDependency::required("a")];
    let plugins: [&dyn Plugin; 2] = [&a, &b];
    let app = application();
    let report = load_plugins(&app, &plugins);
    assert!(log.borrow().is_empty());
    assert!(report.loaded.is_empty());
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.message.contains("循环依赖")),
        "{:?}",
        report.failures
    );
}

#[test]
fn plugin_can_declare_an_extension_point_that_dependents_contribute_to() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let declarer = Declarer { log: log.clone() };
    let contributor = Contributor { log: log.clone() };
    let plugins: [&dyn Plugin; 2] = [&contributor, &declarer];
    let app = application();
    let report = load_plugins(&app, &plugins);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(&*log.borrow(), &["declarer", "contributor"]);
    let items = app.extensions().items(&VALUES);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].plugin, PluginId("contributor"));
    assert_eq!(items[0].value.as_str(), "hello");
}

struct DuplicateDeclarer {
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Plugin for DuplicateDeclarer {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("dup-declarer", "DuplicateDeclarer", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        self.log.borrow_mut().push("dup-declarer");
        host.declare_extension_point(&VALUES);
    }
}

#[test]
fn duplicate_contributions_are_recorded_as_plugin_failures_without_stopping_others() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let declarer = Declarer { log: log.clone() };
    let bad = DuplicateDeclarer { log: log.clone() }; // 不同插件 id，但重复声明同一个扩展点
    let contributor = Contributor { log: log.clone() };
    let app = application();
    let plugins: [&dyn Plugin; 3] = [&declarer, &bad, &contributor];
    let report = load_plugins(&app, &plugins);
    assert!(
        report
            .loaded
            .iter()
            .any(|d| d.id == PluginId("contributor"))
    );
    assert!(
        report.failures.iter().any(|f| {
            f.plugin == PluginId("dup-declarer") && f.message.contains("重复声明")
        })
    );
    let items = app.extensions().items(&VALUES);
    assert_eq!(items.len(), 1);
}

#[test]
fn plugin_context_registers_services_and_scope_cleans_them_on_dispose() {
    struct ServicePlugin;
    impl Plugin for ServicePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("service-plugin", "Service", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            let value = host.register_service::<u32>(7);
            assert_eq!(*value, 7);
            assert_eq!(host.scope().plugin_id(), host.plugin_id());
        }
    }
    let app = application();
    let plugins: [&dyn Plugin; 1] = [&ServicePlugin];
    let report = load_plugins(&app, &plugins);
    assert!(report.failures.is_empty());
    assert_eq!(*app.services().get::<u32>().expect("已注册"), 7);
    let scope = app
        .plugin_scope(PluginId("service-plugin"))
        .expect("插件装载后应登记作用域");
    assert_eq!(scope.registration_count(), 2, "服务清理 + 扩展点清理");
    scope.dispose();
    assert!(
        app.services().get::<u32>().is_none(),
        "scope 释放应移除已注册服务"
    );
    assert!(scope.is_disposed());
}

#[test]
fn plugin_reload_disposes_previous_scope_before_new_contributions() {
    struct ReloadPlugin;
    impl Plugin for ReloadPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("reload.plugin", "Reload", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            host.register_extension(&VALUES, 0, "reloaded".to_string());
        }
    }
    let app = application();
    app.extensions().declare(&VALUES).expect("声明测试扩展点");
    let first = load_plugins(&app, &[&ReloadPlugin]);
    assert!(first.failures.is_empty(), "{:?}", first.failures);
    let old_scope = app
        .plugin_scope(PluginId("reload.plugin"))
        .expect("首次 scope");
    let second = load_plugins(&app, &[&ReloadPlugin]);
    assert!(second.failures.is_empty(), "{:?}", second.failures);
    assert!(old_scope.is_disposed(), "重装应先释放旧 scope");
    let items = app.extensions().items(&VALUES);
    assert_eq!(items.len(), 1, "重装后仅保留新贡献");
    assert_eq!(items[0].plugin, PluginId("reload.plugin"));
}

#[test]
fn plugin_scope_cleans_extension_contributions_and_settings_schema() {
    struct ScopedPlugin;
    impl Plugin for ScopedPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("scoped.plugin", "Scoped", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            host.register_setting(&SettingKey::new(
                "scoped.plugin.flag",
                "scoped.plugin",
                SettingScope::Application,
                false,
            ))
            .expect("注册设置 schema");
            host.register_extension(&VALUES, 0, "owned".to_string());
        }
    }
    let app = application();
    app.extensions().declare(&VALUES).expect("声明测试扩展点");
    let report = load_plugins(&app, &[&ScopedPlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(app.extensions().items(&VALUES).len(), 1);
    assert!(app.settings_service().is_registered("scoped.plugin.flag"));
    assert!(
        app.dispose_plugin_scope(PluginId("scoped.plugin")),
        "应存在插件 scope"
    );
    assert!(app.extensions().items(&VALUES).is_empty());
    assert!(!app.settings_service().is_registered("scoped.plugin.flag"));
}

#[test]
fn registering_to_an_undeclared_or_wrong_typed_point_is_reported() {
    struct WrongPlugin;
    impl Plugin for WrongPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("wrong", "Wrong", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            host.register_extension(&EXTRA, 0, 7);
        }
    }
    let app = application();
    let report = load_plugins(&app, &[&WrongPlugin]);
    assert_eq!(report.loaded.len(), 1, "贡献失败不推翻已装载插件");
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures[0].message.contains("未声明"));
}

#[test]
fn persisted_user_disabled_plugin_is_skipped_across_restarts() {
    let (app, root) = fresh_application("user-disabled");
    let log = Rc::new(RefCell::new(Vec::new()));
    let disabled = recorder("toggled", &log);
    let mut dependent = recorder("dependent", &log);
    dependent.dependencies = vec![PluginDependency::required("toggled")];

    assert!(app.is_plugin_enabled("toggled").expect("查询启用状态"));
    app.set_plugin_enabled("toggled", false)
        .expect("持久化禁用");
    assert!(!app.is_plugin_enabled("toggled").expect("禁用已生效"));
    assert_eq!(
        app.disabled_plugin_ids().expect("禁用列表"),
        vec!["toggled".to_owned()]
    );

    let report = app.load_plugins(&[&disabled, &dependent]);
    assert!(log.borrow().is_empty());
    assert_eq!(
        report.disabled,
        vec![DisabledPlugin {
            id: PluginId("toggled"),
            reason: DisabledReason::User,
        }]
    );
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].plugin, PluginId("dependent"));
    assert!(report.failures[0].message.contains("未启用"));

    let restarted = Application::new(&root);
    assert!(
        !restarted
            .is_plugin_enabled("toggled")
            .expect("重启后仍禁用")
    );
    let project = restarted.open_project("demo");
    let project_report = project.load_plugins(&[&disabled]);
    assert_eq!(
        project_report.disabled_reason(PluginId("toggled")),
        Some(DisabledReason::User)
    );

    restarted
        .set_plugin_enabled("toggled", true)
        .expect("重新启用");
    assert!(restarted.is_plugin_enabled("toggled").expect("启用生效"));
    assert!(
        restarted
            .disabled_plugin_ids()
            .expect("禁用列表为空")
            .is_empty()
    );
    let report = restarted.load_plugins(&[&disabled]);
    assert_eq!(report.loaded.len(), 1);
    assert!(report.disabled.is_empty());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn version_requirements_fail_dependents_below_the_minimum() {
    let (app, root) = fresh_application("versions-fail");
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut core = recorder("core", &log);
    core.version = "1.1.9";
    let mut needs = recorder("needs", &log);
    needs.dependencies = vec![PluginDependency::required("core").with_min_version("1.2.0")];

    let report = load_plugins(&app, &[&needs, &core]);
    assert_eq!(&*log.borrow(), &["core"]);
    assert_eq!(report.loaded.len(), 1);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].plugin, PluginId("needs"));
    assert!(report.failures[0].message.contains("低于最低要求"));
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn version_requirements_compare_numerically_and_allow_newer_versions() {
    let (app, root) = fresh_application("versions-pass");
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut core = recorder("core", &log);
    core.version = "1.10.0";
    let mut needs = recorder("needs", &log);
    needs.dependencies = vec![PluginDependency::required("core").with_min_version("1.2.0")];

    let report = load_plugins(&app, &[&needs, &core]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(&*log.borrow(), &["core", "needs"]);
    assert_eq!(report.loaded.len(), 2);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn optional_dependencies_are_ordered_when_present_but_never_block() {
    let (app, root) = fresh_application("optional");
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut happy = recorder("happy", &log);
    happy.dependencies = vec![
        PluginDependency::optional("missing"),
        PluginDependency::optional("sleeping"),
        PluginDependency::optional("present"),
    ];
    let present = recorder("present", &log);
    let mut sleeping = recorder("sleeping", &log);
    sleeping.enabled = false;

    let report = load_plugins(&app, &[&happy, &present, &sleeping]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(&*log.borrow(), &["present", "happy"]);
    assert_eq!(
        report
            .loaded
            .iter()
            .map(|descriptor| descriptor.id)
            .collect::<Vec<_>>(),
        vec![PluginId("present"), PluginId("happy")]
    );
    assert_eq!(
        report.disabled,
        vec![DisabledPlugin {
            id: PluginId("sleeping"),
            reason: DisabledReason::Descriptor,
        }]
    );

    let mut broken = recorder("broken", &log);
    broken.dependencies = vec![PluginDependency::required("missing")];
    let mut tolerant = recorder("tolerant", &log);
    tolerant.dependencies = vec![PluginDependency::optional("broken")];
    let report = load_plugins(&app, &[&tolerant, &broken]);
    assert!(report.loaded.iter().any(|d| d.id == PluginId("tolerant")));
    assert!(!report.loaded.iter().any(|d| d.id == PluginId("broken")));
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.plugin == PluginId("broken"))
    );
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn plugin_contributions_can_be_revoked_by_owner() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let declarer = Declarer { log: log.clone() };
    let contributor = Contributor { log: log.clone() };
    let app = application();
    let report = load_plugins(&app, &[&declarer, &contributor]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(app.extensions().items(&VALUES).len(), 1);

    assert_eq!(app.extensions().remove_plugin(PluginId("contributor")), 1);
    assert!(app.extensions().items(&VALUES).is_empty());
    assert!(app.extensions().is_declared(VALUES.id()));
}

const PROJECT_STRINGS: ExtensionPoint<String> =
    ExtensionPoint::new("test.plugin.project_values", ExtensionArea::Project);
const PROJECT_OWNED: ExtensionPoint<u32> =
    ExtensionPoint::new("test.plugin.project_owned", ExtensionArea::Project);

struct ProjectContributor;

impl Plugin for ProjectContributor {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("project-contributor", "Project Contributor", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        assert!(host.is_project_scope());
        host.register_extension(&PROJECT_STRINGS, 0, "from-project".to_string());
        host.register_service(41u32);
    }
}

#[test]
fn project_plugins_contribute_project_extensions_and_services_in_isolation() {
    let app = application();
    app.extensions()
        .declare(&PROJECT_STRINGS)
        .expect("声明工程扩展点");
    let first = app.open_project("first-project");
    let second = app.open_project("second-project");

    let report = first.load_plugins(&[&ProjectContributor]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(first.plugin_report(), Some(report));
    let items = first.extensions().items(&PROJECT_STRINGS);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].plugin, PluginId("project-contributor"));
    assert_eq!(items[0].value.as_str(), "from-project");
    assert_eq!(*first.services().get::<u32>().expect("工程服务"), 41);
    assert!(app.services().get::<u32>().is_none());
    assert!(app.extensions().items(&PROJECT_STRINGS).is_empty());

    assert!(second.extensions().items(&PROJECT_STRINGS).is_empty());
    assert!(second.services().get::<u32>().is_none());
    assert!(second.plugin_report().is_none());
}

struct ProjectDeclarer;

impl Plugin for ProjectDeclarer {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("project-declarer", "Project Declarer", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        host.declare_extension_point(&PROJECT_OWNED);
    }
}

struct ProjectDeclarerUser;

impl Plugin for ProjectDeclarerUser {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("project-declarer-user", "Project User", "1.0")
            .depends_on("project-declarer")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        host.register_extension(&PROJECT_OWNED, 0, 5u32);
    }
}

#[test]
fn project_plugins_can_declare_and_consume_project_area_points() {
    let app = application();
    let project = app.open_project("owned");
    let report = project.load_plugins(&[&ProjectDeclarerUser, &ProjectDeclarer]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(project.extensions().is_declared(PROJECT_OWNED.id()));
    let items = project.extensions().items(&PROJECT_OWNED);
    assert_eq!(items.len(), 1);
    assert_eq!(*items[0].value, 5);
    assert!(!app.extensions().is_declared(PROJECT_OWNED.id()));
}

#[test]
fn project_loading_rejects_application_area_contributions() {
    struct Misplaced;

    impl Plugin for Misplaced {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("misplaced", "Misplaced", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            host.register_extension(&VALUES, 0, "not-allowed".to_string());
        }
    }

    let app = application();
    let project = app.open_project("misplaced-project");
    let report = project.load_plugins(&[&Misplaced]);
    assert_eq!(report.loaded.len(), 1);
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures[0].message.contains("应用级扩展点"));
    assert!(app.extensions().items(&VALUES).is_empty());
    assert!(project.extensions().items(&VALUES).is_empty());
}
