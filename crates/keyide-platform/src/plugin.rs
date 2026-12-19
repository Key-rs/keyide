//! 编译期插件内核：描述符、依赖排序、插件宿主与装载失败清单。
//!
//! 本轮只支持编译期 Rust 插件（`&dyn Plugin`）；描述符字段对齐 IntelliJ 的
//! id / 依赖 / 启用状态，扩展点贡献走 [`crate::extensions`]。

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

use crate::application::{Application, Project};
use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::settings::{SettingKey, SettingScope, SettingsError, SettingsService};

/// 持久化的用户禁用插件 id 列表（JSON 字符串数组）。P0.2 设置服务落地后迁移进 typed schema。
pub const PLUGIN_DISABLED_SETTING_KEY: &str = "plugins.disabled";

const PLUGIN_HOST_ID: PluginId = PluginId("keyide.plugin-host");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PluginId(pub &'static str);

impl PluginId {
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// 运行时插件（进程外 Extension Host）的 id 驻留：同一字符串全局复用同一 `'static str`，
    /// 让既有编译期 `PluginId(&'static str)` 契约与扩展点条目元数据无需改形状即可承载外部插件。
    pub fn interned(id: &str) -> Self {
        if id.is_empty() {
            return Self("");
        }
        static INTERNED: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
        let mut set = INTERNED
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(existing) = set.get(id) {
            return Self(existing);
        }
        let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
        set.insert(leaked);
        Self(leaked)
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// 一条插件依赖；可带最低版本约束，可选依赖缺失/禁用/失败时不阻断本插件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDependency {
    pub id: PluginId,
    pub optional: bool,
    pub min_version: Option<&'static str>,
}

impl PluginDependency {
    pub fn required(id: &'static str) -> Self {
        Self {
            id: PluginId(id),
            optional: false,
            min_version: None,
        }
    }

    pub fn optional(id: &'static str) -> Self {
        Self {
            id: PluginId(id),
            optional: true,
            min_version: None,
        }
    }

    pub fn with_min_version(mut self, minimum: &'static str) -> Self {
        self.min_version = Some(minimum);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDescriptor {
    pub id: PluginId,
    pub name: &'static str,
    pub version: &'static str,
    pub dependencies: Vec<PluginDependency>,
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
        self.dependencies
            .push(PluginDependency::required(dependency));
        self
    }

    pub fn depends_on_version(
        mut self,
        dependency: &'static str,
        minimum_version: &'static str,
    ) -> Self {
        self.dependencies
            .push(PluginDependency::required(dependency).with_min_version(minimum_version));
        self
    }

    pub fn optionally_depends_on(mut self, dependency: &'static str) -> Self {
        self.dependencies
            .push(PluginDependency::optional(dependency));
        self
    }

    pub fn optionally_depends_on_version(
        mut self,
        dependency: &'static str,
        minimum_version: &'static str,
    ) -> Self {
        self.dependencies
            .push(PluginDependency::optional(dependency).with_min_version(minimum_version));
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisabledReason {
    /// 插件描述符里声明的 `disabled()`。
    Descriptor,
    /// 用户在持久化设置里禁用。
    User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisabledPlugin {
    pub id: PluginId,
    pub reason: DisabledReason,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginLoadReport {
    pub loaded: Vec<PluginDescriptor>,
    pub disabled: Vec<DisabledPlugin>,
    pub failures: Vec<PluginFailure>,
}

impl PluginLoadReport {
    pub fn disabled_reason(&self, id: PluginId) -> Option<DisabledReason> {
        self.disabled
            .iter()
            .find(|disabled| disabled.id == id)
            .map(|disabled| disabled.reason)
    }
}

fn plugin_disabled_key() -> SettingKey<Vec<String>> {
    SettingKey::new(
        PLUGIN_DISABLED_SETTING_KEY,
        "plugin-system",
        SettingScope::Application,
        Vec::new(),
    )
}

fn ensure_plugin_state(settings: &SettingsService) -> Result<(), SettingsError> {
    if !settings.is_registered(PLUGIN_DISABLED_SETTING_KEY) {
        settings.register(&plugin_disabled_key())?;
    }
    Ok(())
}

/// 读取持久化的用户禁用插件 id（排序去重）。旧裸 JSON 数组按 v0 兼容读取。
pub fn disabled_plugin_ids(settings: &SettingsService) -> Result<Vec<String>, SettingsError> {
    ensure_plugin_state(settings)?;
    let ids: Vec<String> = settings.get(&plugin_disabled_key())?;
    let unique: BTreeSet<String> = ids.into_iter().collect();
    Ok(unique.into_iter().collect())
}

fn read_disabled_set(settings: &SettingsService) -> Result<BTreeSet<String>, SettingsError> {
    Ok(disabled_plugin_ids(settings)?.into_iter().collect())
}

/// 查询插件是否未被用户禁用；缺省为启用。
pub fn is_plugin_enabled(settings: &SettingsService, id: &str) -> Result<bool, SettingsError> {
    Ok(!read_disabled_set(settings)?.contains(id))
}

/// 持久化启用/禁用状态；幂等，无变化时不写盘。
pub fn set_plugin_enabled(
    settings: &SettingsService,
    id: &str,
    enabled: bool,
) -> Result<(), SettingsError> {
    let mut disabled = read_disabled_set(settings)?;
    let changed = if enabled {
        disabled.remove(id)
    } else {
        disabled.insert(id.to_owned())
    };
    if !changed {
        return Ok(());
    }
    let ids: Vec<String> = disabled.into_iter().collect();
    ensure_plugin_state(settings)?;
    settings.set(&plugin_disabled_key(), ids)
}

/// 插件装载时拿到的宿主：声明/注册扩展点、注册服务、上报失败。
///
/// 应用作用域写 `Application` 的扩展注册表与服务容器；工程作用域写所属 `Project`
/// 的扩展注册表与服务容器，并拒绝在工程装载中声明/贡献应用级扩展点。
pub struct PluginHost<'a> {
    application: &'a Application,
    project: Option<&'a Project>,
    plugin: PluginId,
    failures: Vec<PluginFailure>,
}

impl<'a> PluginHost<'a> {
    fn new_application(application: &'a Application, plugin: PluginId) -> Self {
        Self {
            application,
            project: None,
            plugin,
            failures: Vec::new(),
        }
    }

    fn new_project(project: &'a Project, plugin: PluginId) -> Self {
        Self {
            application: project.application(),
            project: Some(project),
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

    /// 工程装载时返回所属工程；应用装载时为 `None`。
    pub fn project(&self) -> Option<&'a Project> {
        self.project
    }

    /// 声明一个扩展点。工程装载只能声明 Project-area 扩展点。
    /// 失败（重复声明等）记入本插件失败清单，不打断装载。
    pub fn declare_extension_point<T: 'static>(&mut self, point: &ExtensionPoint<T>) {
        if let Some(project) = self.project {
            if point.area() != ExtensionArea::Project {
                self.fail(format!(
                    "工程作用域不能声明应用级扩展点: {} ({})",
                    point.id(),
                    point.area()
                ));
                return;
            }
            if let Err(err) = project.extensions().declare(point) {
                self.fail(err.to_string());
            }
        } else if let Err(err) = self.application.extensions().declare(point) {
            self.fail(err.to_string());
        }
    }

    /// 注册一条扩展贡献；失败（未声明、类型不符、作用域不符等）记入失败清单。
    pub fn register_extension<T: 'static>(
        &mut self,
        point: &ExtensionPoint<T>,
        order: i32,
        value: T,
    ) {
        if let Some(project) = self.project {
            if point.area() != ExtensionArea::Project {
                self.fail(format!(
                    "工程作用域不能贡献应用级扩展点: {} ({})",
                    point.id(),
                    point.area()
                ));
                return;
            }
            if let Err(err) = project
                .extensions()
                .register(point, self.plugin, order, value)
            {
                self.fail(err.to_string());
            }
        } else if let Err(err) =
            self.application
                .extensions()
                .register(point, self.plugin, order, value)
        {
            self.fail(err.to_string());
        }
    }

    /// 注册一个服务，返回其共享句柄；作用域跟随本次装载目标（Application / Project）。
    pub fn register_service<T: 'static>(&self, service: T) -> Rc<T> {
        if let Some(project) = self.project {
            project.services().register(service)
        } else {
            self.application.services().register(service)
        }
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

/// 装载一组应用插件：先校验依赖并拓扑排序，再按依赖顺序调用 `contribute`。
///
/// - 重复 id：保留先声明的那个，后者记失败。
/// - 依赖缺失 / 依赖禁用 / 依赖装载失败 / 最低版本不满足：本插件不调用 `contribute`，记失败。
/// - 禁用插件（描述符或用户设置）：不调用 `contribute`，记入 `disabled` 并带原因；
///   依赖它的插件按「依赖未启用」失败。
/// - 可选依赖缺失/禁用/失败时跳过，不阻断本插件。
/// - 循环依赖：环上插件记失败，不调用 `contribute`。
/// - `contribute` 里的贡献错误进 `failures`，但该插件仍算已装载（其它贡献有效）。
pub fn load_plugins(application: &Application, plugins: &[&dyn Plugin]) -> PluginLoadReport {
    load_plugins_for(LoadTarget::Application(application), plugins)
}

/// 装载一组工程插件：贡献落在该工程的扩展注册表/服务容器；启用状态沿用应用设置。
pub fn load_project_plugins(project: &Project, plugins: &[&dyn Plugin]) -> PluginLoadReport {
    load_plugins_for(LoadTarget::Project(project), plugins)
}

#[derive(Clone, Copy)]
enum LoadTarget<'a> {
    Application(&'a Application),
    Project(&'a Project),
}

impl<'a> LoadTarget<'a> {
    fn application(self) -> &'a Application {
        match self {
            Self::Application(application) => application,
            Self::Project(project) => project.application(),
        }
    }

    fn host(self, plugin: PluginId) -> PluginHost<'a> {
        match self {
            Self::Application(application) => PluginHost::new_application(application, plugin),
            Self::Project(project) => PluginHost::new_project(project, plugin),
        }
    }
}

fn load_plugins_for<'a, 'p>(
    target: LoadTarget<'a>,
    plugins: &'p [&'p dyn Plugin],
) -> PluginLoadReport {
    let settings = target.application().settings_service();
    let mut initial_failures = Vec::new();
    let disabled_by_user = match read_disabled_set(settings) {
        Ok(disabled) => disabled,
        Err(err) => {
            initial_failures.push(PluginFailure {
                plugin: PLUGIN_HOST_ID,
                message: format!("读取插件启用状态失败: {err}"),
            });
            BTreeSet::new()
        }
    };
    let mut loader = Loader::new(target, plugins, disabled_by_user, initial_failures);
    loader.run();
    loader.finish()
}

fn parse_version(text: &str) -> Option<Vec<u64>> {
    let core = text.split(['-', '+']).next().unwrap_or(text);
    if core.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for part in core.split('.') {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        parts.push(part.parse::<u64>().ok()?);
    }
    Some(parts)
}

fn compare_versions(actual: &[u64], minimum: &[u64]) -> Ordering {
    let len = actual.len().max(minimum.len());
    for index in 0..len {
        let left = actual.get(index).copied().unwrap_or(0);
        let right = minimum.get(index).copied().unwrap_or(0);
        match left.cmp(&right) {
            Ordering::Equal => {}
            ordering => return ordering,
        }
    }
    Ordering::Equal
}

fn verify_min_version(
    dependent: PluginId,
    dependency: &PluginDependency,
    dependency_descriptor: &PluginDescriptor,
) -> Result<(), String> {
    let Some(minimum_text) = dependency.min_version else {
        return Ok(());
    };
    let Some(minimum) = parse_version(minimum_text) else {
        return Err(format!(
            "插件 {dependent} 对依赖 {} 的版本约束 {minimum_text} 无效",
            dependency.id
        ));
    };
    let Some(actual) = parse_version(dependency_descriptor.version) else {
        return Err(format!(
            "插件 {} 的版本 {} 无法解析（被 {dependent} 依赖）",
            dependency_descriptor.id, dependency_descriptor.version
        ));
    };
    if compare_versions(&actual, &minimum) == Ordering::Less {
        return Err(format!(
            "插件 {dependent} 依赖的插件 {} 版本 {} 低于最低要求 {minimum_text}",
            dependency_descriptor.id, dependency_descriptor.version
        ));
    }
    Ok(())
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

struct Loader<'a, 'p> {
    target: LoadTarget<'a>,
    plugins: &'p [&'p dyn Plugin],
    descriptors: Vec<PluginDescriptor>,
    by_id: HashMap<PluginId, usize>,
    states: Vec<VisitState>,
    disabled_by_user: BTreeSet<String>,
    loaded: Vec<PluginDescriptor>,
    disabled: Vec<DisabledPlugin>,
    failures: Vec<PluginFailure>,
}

impl<'a, 'p> Loader<'a, 'p> {
    fn new(
        target: LoadTarget<'a>,
        plugins: &'p [&'p dyn Plugin],
        disabled_by_user: BTreeSet<String>,
        mut failures: Vec<PluginFailure>,
    ) -> Self {
        let descriptors: Vec<PluginDescriptor> =
            plugins.iter().map(|plugin| plugin.descriptor()).collect();
        let mut by_id = HashMap::new();
        let mut states = vec![VisitState::Unvisited; plugins.len()];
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
            target,
            plugins,
            descriptors,
            by_id,
            states,
            disabled_by_user,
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
        let disabled_reason = if !descriptor.enabled {
            Some(DisabledReason::Descriptor)
        } else if self.disabled_by_user.contains(descriptor.id.0) {
            Some(DisabledReason::User)
        } else {
            None
        };
        if let Some(reason) = disabled_reason {
            self.states[index] = VisitState::Disabled;
            self.disabled.push(DisabledPlugin {
                id: descriptor.id,
                reason,
            });
            return VisitResult::Disabled;
        }

        self.states[index] = VisitState::Visiting;
        for dependency in &descriptor.dependencies {
            let Some(&dep_index) = self.by_id.get(&dependency.id) else {
                if dependency.optional {
                    continue;
                }
                self.fail(
                    descriptor.id,
                    format!("插件 {} 依赖缺失的插件 {}", descriptor.id, dependency.id.0),
                );
                self.states[index] = VisitState::Failed;
                return VisitResult::Failed;
            };
            if dependency.optional && self.states[dep_index] == VisitState::Visiting {
                continue;
            }
            match self.visit(dep_index) {
                VisitResult::Done => {
                    let version_check = {
                        let dependency_descriptor = &self.descriptors[dep_index];
                        verify_min_version(descriptor.id, dependency, dependency_descriptor)
                    };
                    if let Err(message) = version_check {
                        if dependency.optional {
                            continue;
                        }
                        self.fail(descriptor.id, message);
                        self.states[index] = VisitState::Failed;
                        return VisitResult::Failed;
                    }
                }
                VisitResult::Disabled => {
                    if dependency.optional {
                        continue;
                    }
                    self.fail(
                        descriptor.id,
                        format!(
                            "插件 {} 依赖未启用的插件 {}",
                            descriptor.id, dependency.id.0
                        ),
                    );
                    self.states[index] = VisitState::Failed;
                    return VisitResult::Failed;
                }
                VisitResult::Failed => {
                    if dependency.optional {
                        continue;
                    }
                    self.fail(
                        descriptor.id,
                        format!(
                            "插件 {} 依赖的插件 {} 装载失败",
                            descriptor.id, dependency.id.0
                        ),
                    );
                    self.states[index] = VisitState::Failed;
                    return VisitResult::Failed;
                }
            }
        }
        if self.states[index] == VisitState::Failed {
            return VisitResult::Failed;
        }

        let mut host = self.target.host(descriptor.id);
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
            assert!(host.project().is_some());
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
}
