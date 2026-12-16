//! 编译期插件内核：描述符、依赖排序、插件宿主与装载失败清单。
//!
//! 本轮只支持编译期 Rust 插件（`&dyn Plugin`）；描述符字段对齐 IntelliJ 的
//! id / 依赖 / 启用状态，扩展点贡献走 [`crate::extensions`]。

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::application::Application;
use crate::extensions::ExtensionPoint;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PluginId(pub &'static str);

impl PluginId {
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDescriptor {
    pub id: PluginId,
    pub name: &'static str,
    pub version: &'static str,
    pub dependencies: Vec<PluginId>,
    pub enabled: bool,
}

impl PluginDescriptor {
    pub fn new(id: &'static str, name: &'static str, version: &'static str) -> Self {
        Self {
            id: PluginId(id),
            name,
            version,
            dependencies: Vec::new(),
            enabled: true,
        }
    }

    pub fn depends_on(mut self, dependency: &'static str) -> Self {
        self.dependencies.push(PluginId(dependency));
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

/// 一个编译期插件：声明自己的描述符，在 `contribute` 里声明扩展点 / 注册贡献 / 注册服务。
pub trait Plugin {
    fn descriptor(&self) -> PluginDescriptor;
    fn contribute(&self, host: &mut PluginHost<'_>);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginFailure {
    pub plugin: PluginId,
    pub message: String,
}

impl fmt::Display for PluginFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "插件 {}: {}", self.plugin, self.message)
    }
}

impl std::error::Error for PluginFailure {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginLoadReport {
    pub loaded: Vec<PluginDescriptor>,
    pub disabled: Vec<PluginId>,
    pub failures: Vec<PluginFailure>,
}

/// 插件装载时拿到的宿主：声明/注册扩展点、注册应用服务、上报失败。
pub struct PluginHost<'a> {
    application: &'a Application,
    plugin: PluginId,
    failures: Vec<PluginFailure>,
}

impl<'a> PluginHost<'a> {
    fn new(application: &'a Application, plugin: PluginId) -> Self {
        Self {
            application,
            plugin,
            failures: Vec::new(),
        }
    }

    pub fn plugin_id(&self) -> PluginId {
        self.plugin
    }

    pub fn application(&self) -> &'a Application {
        self.application
    }

    /// 声明一个扩展点。失败（重复声明等）记入本插件失败清单，不打断装载。
    pub fn declare_extension_point<T: 'static>(&mut self, point: &ExtensionPoint<T>) {
        if let Err(err) = self.application.extensions().declare(point) {
            self.fail(err.to_string());
        }
    }

    /// 注册一条扩展贡献；失败（未声明、类型不符等）记入失败清单。
    pub fn register_extension<T: 'static>(
        &mut self,
        point: &ExtensionPoint<T>,
        order: i32,
        value: T,
    ) {
        if let Err(err) = self
            .application
            .extensions()
            .register(point, self.plugin, order, value)
        {
            self.fail(err.to_string());
        }
    }

    /// 注册一个应用服务，返回其共享句柄（与 `Application::services` 是同一容器）。
    pub fn register_service<T: 'static>(&self, service: T) -> Rc<T> {
        self.application.services().register(service)
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.failures.push(PluginFailure {
            plugin: self.plugin,
            message: message.into(),
        });
    }

    pub fn failures(&self) -> &[PluginFailure] {
        &self.failures
    }

    fn into_failures(self) -> Vec<PluginFailure> {
        self.failures
    }
}

/// 装载一组插件：先校验依赖并拓扑排序，再按依赖顺序调用 `contribute`。
///
/// - 重复 id：保留先声明的那个，后者记失败。
/// - 依赖缺失 / 依赖禁用 / 依赖装载失败：本插件不调用 `contribute`，记失败。
/// - 禁用插件：不调用 `contribute`，记入 `disabled`；依赖它的插件按「依赖未启用」失败。
/// - 循环依赖：环上插件记失败，不调用 `contribute`。
/// - `contribute` 里的贡献错误进 `failures`，但该插件仍算已装载（其它贡献有效）。
pub fn load_plugins(application: &Application, plugins: &[&dyn Plugin]) -> PluginLoadReport {
    let mut loader = Loader::new(application, plugins);
    loader.run();
    loader.finish()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisitState {
    Unvisited,
    Visiting,
    Done,
    Failed,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisitResult {
    Done,
    Disabled,
    Failed,
}

struct Loader<'a> {
    application: &'a Application,
    plugins: &'a [&'a dyn Plugin],
    descriptors: Vec<PluginDescriptor>,
    by_id: HashMap<PluginId, usize>,
    states: Vec<VisitState>,
    loaded: Vec<PluginDescriptor>,
    disabled: Vec<PluginId>,
    failures: Vec<PluginFailure>,
}

impl<'a> Loader<'a> {
    fn new(application: &'a Application, plugins: &'a [&'a dyn Plugin]) -> Self {
        let descriptors: Vec<PluginDescriptor> =
            plugins.iter().map(|plugin| plugin.descriptor()).collect();
        let mut by_id = HashMap::new();
        let mut states = vec![VisitState::Unvisited; plugins.len()];
        let mut failures = Vec::new();
        for (index, descriptor) in descriptors.iter().enumerate() {
            match by_id.entry(descriptor.id) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(index);
                }
                std::collections::hash_map::Entry::Occupied(_) => {
                    failures.push(PluginFailure {
                        plugin: descriptor.id,
                        message: format!("插件 id 重复: {}", descriptor.id),
                    });
                    states[index] = VisitState::Failed;
                }
            }
        }
        Self {
            application,
            plugins,
            descriptors,
            by_id,
            states,
            loaded: Vec::new(),
            disabled: Vec::new(),
            failures,
        }
    }

    fn run(&mut self) {
        for index in 0..self.plugins.len() {
            if self.states[index] == VisitState::Unvisited {
                self.visit(index);
            }
        }
    }

    fn finish(self) -> PluginLoadReport {
        PluginLoadReport {
            loaded: self.loaded,
            disabled: self.disabled,
            failures: self.failures,
        }
    }

    fn fail(&mut self, plugin: PluginId, message: impl Into<String>) {
        self.failures.push(PluginFailure {
            plugin,
            message: message.into(),
        });
    }

    fn visit(&mut self, index: usize) -> VisitResult {
        match self.states[index] {
            VisitState::Done => return VisitResult::Done,
            VisitState::Failed => return VisitResult::Failed,
            VisitState::Disabled => return VisitResult::Disabled,
            VisitState::Visiting => {
                let id = self.descriptors[index].id;
                self.fail(id, format!("插件 {id} 存在循环依赖"));
                self.states[index] = VisitState::Failed;
                return VisitResult::Failed;
            }
            VisitState::Unvisited => {}
        }

        let descriptor = self.descriptors[index].clone();
        if !descriptor.enabled {
            self.states[index] = VisitState::Disabled;
            self.disabled.push(descriptor.id);
            return VisitResult::Disabled;
        }

        self.states[index] = VisitState::Visiting;
        for dependency in &descriptor.dependencies {
            let Some(&dep_index) = self.by_id.get(dependency) else {
                self.fail(
                    descriptor.id,
                    format!("插件 {} 依赖缺失的插件 {}", descriptor.id, dependency.0),
                );
                self.states[index] = VisitState::Failed;
                return VisitResult::Failed;
            };
            match self.visit(dep_index) {
                VisitResult::Done => {}
                VisitResult::Disabled => {
                    self.fail(
                        descriptor.id,
                        format!("插件 {} 依赖未启用的插件 {}", descriptor.id, dependency.0),
                    );
                    self.states[index] = VisitState::Failed;
                    return VisitResult::Failed;
                }
                VisitResult::Failed => {
                    self.fail(
                        descriptor.id,
                        format!(
                            "插件 {} 依赖的插件 {} 装载失败",
                            descriptor.id, dependency.0
                        ),
                    );
                    self.states[index] = VisitState::Failed;
                    return VisitResult::Failed;
                }
            }
        }

        let mut host = PluginHost::new(self.application, descriptor.id);
        self.plugins[index].contribute(&mut host);
        self.failures.extend(host.into_failures());
        self.states[index] = VisitState::Done;
        self.loaded.push(descriptor);
        VisitResult::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::ExtensionArea;
    use std::cell::RefCell;
    use std::path::PathBuf;

    const VALUES: ExtensionPoint<String> =
        ExtensionPoint::new("test.plugin.values", ExtensionArea::Application);
    const EXTRA: ExtensionPoint<u32> =
        ExtensionPoint::new("test.plugin.extra", ExtensionArea::Project);

    fn application() -> Application {
        Application::new(PathBuf::from("target/test-tmp/platform-plugin-tests"))
    }

    struct Recorder {
        id: &'static str,
        dependencies: Vec<PluginId>,
        enabled: bool,
        log: Rc<RefCell<Vec<&'static str>>>,
    }

    impl Plugin for Recorder {
        fn descriptor(&self) -> PluginDescriptor {
            let mut descriptor = PluginDescriptor::new(self.id, self.id, "1.0");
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
        dependent.dependencies = vec![PluginId("dependency")];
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
        broken.dependencies = vec![PluginId("missing")];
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
        dependent.dependencies = vec![PluginId("sleeping")];
        let plugins: [&dyn Plugin; 2] = [&disabled, &dependent];
        let app = application();
        let report = load_plugins(&app, &plugins);
        assert!(log.borrow().is_empty());
        assert_eq!(report.disabled, vec![PluginId("sleeping")]);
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
        a.dependencies = vec![PluginId("b")];
        let mut b = recorder("b", &log);
        b.dependencies = vec![PluginId("a")];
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
        assert!(report.failures.iter().any(|f| {
            f.plugin == PluginId("dup-declarer") && f.message.contains("重复声明")
        }));
        let items = app.extensions().items(&VALUES);
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn plugin_host_registers_services_and_exposes_application() {
        struct ServicePlugin;
        impl Plugin for ServicePlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("service-plugin", "Service", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                let value = host.register_service::<u32>(7);
                assert_eq!(*value, 7);
                assert!(host.application().services().get::<u32>().is_some());
            }
        }
        let app = application();
        let plugins: [&dyn Plugin; 1] = [&ServicePlugin];
        let report = load_plugins(&app, &plugins);
        assert!(report.failures.is_empty());
        assert_eq!(*app.services().get::<u32>().expect("已注册"), 7);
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
}
