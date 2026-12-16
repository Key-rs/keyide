//! Application / Project 作用域与生命周期。
//!
//! `Application` 是 `Rc` 句柄：持有根 Disposer、应用 ServiceContainer、MessageBus、
//! ExtensionRegistry、SettingsStore 与 TaskService。`Project` 同样是句柄：持有子
//! Disposer、自己的 services / bus / settings / readiness，并随 Application 关闭级联释放。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::bus::MessageBus;
use crate::disposer::Disposer;
use crate::extensions::ExtensionRegistry;
use crate::plugin::{Plugin, PluginLoadReport, load_plugins};
use crate::readiness::ReadinessTracker;
use crate::services::ServiceContainer;
use crate::settings::SettingsStore;
use crate::tasks::TaskService;

#[derive(Clone)]
pub struct Application {
    inner: Rc<ApplicationInner>,
}

struct ApplicationInner {
    config_dir: PathBuf,
    disposer: Rc<Disposer>,
    services: ServiceContainer,
    bus: MessageBus,
    extensions: ExtensionRegistry,
    settings: SettingsStore,
    tasks: Rc<TaskService>,
}

impl Application {
    /// 创建应用作用域。`config_dir` 是产品配置根（settings 在其 `settings/` 子目录）。
    /// 本调用不创建磁盘目录；首次保存设置时才落盘。
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        let config_dir = config_dir.into();
        let disposer = Disposer::new();
        let services = ServiceContainer::new(disposer.clone());
        let tasks = Rc::new(TaskService::new());
        services.register_rc(tasks.clone());
        let settings = SettingsStore::new(config_dir.join("settings"));
        Self {
            inner: Rc::new(ApplicationInner {
                config_dir,
                disposer,
                services,
                bus: MessageBus::new(),
                extensions: ExtensionRegistry::new(),
                settings,
                tasks,
            }),
        }
    }

    pub fn config_dir(&self) -> &Path {
        &self.inner.config_dir
    }

    pub fn disposer(&self) -> &Rc<Disposer> {
        &self.inner.disposer
    }

    pub fn services(&self) -> &ServiceContainer {
        &self.inner.services
    }

    pub fn message_bus(&self) -> &MessageBus {
        &self.inner.bus
    }

    pub fn extensions(&self) -> &ExtensionRegistry {
        &self.inner.extensions
    }

    pub fn settings(&self) -> &SettingsStore {
        &self.inner.settings
    }

    pub fn tasks(&self) -> Rc<TaskService> {
        self.inner.tasks.clone()
    }

    pub fn load_plugins(&self, plugins: &[&dyn Plugin]) -> PluginLoadReport {
        load_plugins(self, plugins)
    }

    /// 打开一个工程作用域。工程状态/设置目录为 `config_dir/projects/<sanitized name>/settings`。
    pub fn open_project(&self, name: impl Into<String>) -> Project {
        let name = name.into();
        let dir_name = project_dir_name(&name);
        let disposer = self.inner.disposer.create_child();
        let services = ServiceContainer::new(disposer.clone());
        let settings = SettingsStore::new(
            self.inner
                .config_dir
                .join("projects")
                .join(dir_name)
                .join("settings"),
        );
        Project {
            inner: Rc::new(ProjectInner {
                application: self.clone(),
                name,
                disposer,
                services,
                bus: MessageBus::new(),
                settings,
                readiness: ReadinessTracker::new(),
            }),
        }
    }

    pub fn close_project(&self, project: &Project) {
        project.dispose();
    }

    /// 关闭应用：释放根 Disposer，级联释放所有工程与注册的清理回调。
    pub fn shutdown(&self) {
        self.inner.disposer.dispose();
    }
}

#[derive(Clone)]
pub struct Project {
    inner: Rc<ProjectInner>,
}

struct ProjectInner {
    application: Application,
    name: String,
    disposer: Rc<Disposer>,
    services: ServiceContainer,
    bus: MessageBus,
    settings: SettingsStore,
    readiness: ReadinessTracker,
}

impl Project {
    pub fn application(&self) -> &Application {
        &self.inner.application
    }

    pub fn name(&self) -> &str {
        &self.inner.name
    }

    pub fn disposer(&self) -> &Rc<Disposer> {
        &self.inner.disposer
    }

    pub fn services(&self) -> &ServiceContainer {
        &self.inner.services
    }

    pub fn message_bus(&self) -> &MessageBus {
        &self.inner.bus
    }

    pub fn settings(&self) -> &SettingsStore {
        &self.inner.settings
    }

    pub fn readiness(&self) -> &ReadinessTracker {
        &self.inner.readiness
    }

    pub fn is_disposed(&self) -> bool {
        self.inner.disposer.is_disposed()
    }

    pub fn dispose(&self) {
        self.inner.disposer.dispose();
    }
}

fn project_dir_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("keyide-platform-app-{}-{tag}", std::process::id()))
    }

    #[test]
    fn application_owns_services_bus_extensions_settings_and_tasks() {
        let root = temp_root("owns");
        let app = Application::new(&root);
        assert_eq!(app.config_dir(), root.as_path());
        assert!(app.settings().root().ends_with("settings"));
        assert_eq!(app.settings().root(), root.join("settings"));
        assert!(app.services().get::<TaskService>().is_some());
        assert!(app.extensions().descriptors().is_empty());
        // MessageBus 是独立实例：用它发布/订阅一次即可证明可用。
        let topic = crate::bus::Topic::<u32>::new("test.app.bus");
        let hits = Rc::new(Cell::new(0));
        let received = hits.clone();
        let subscription = app
            .message_bus()
            .subscribe(&topic, move |_| received.set(received.get() + 1));
        app.message_bus().publish(&topic, &1);
        assert_eq!(hits.get(), 1);
        drop(subscription);
        app.message_bus().publish(&topic, &2);
        assert_eq!(hits.get(), 1);
    }

    #[test]
    fn projects_get_child_disposers_and_isolated_scopes() {
        let root = temp_root("projects");
        let app = Application::new(&root);
        let project = app.open_project("keyide");
        assert_eq!(project.name(), "keyide");
        assert_eq!(project.application().config_dir(), root.as_path());
        assert_eq!(
            project.settings().root(),
            root.join("projects").join("keyide").join("settings")
        );
        assert!(!project.is_disposed());

        let closed = Rc::new(Cell::new(false));
        let flag = closed.clone();
        project.disposer().register(move || flag.set(true));
        app.close_project(&project);
        assert!(closed.get());
        assert!(project.is_disposed());
        assert!(!app.disposer().is_disposed());
    }

    #[test]
    fn closing_the_application_cascades_to_open_projects() {
        let root = temp_root("shutdown");
        let app = Application::new(&root);
        let project = app.open_project("demo");
        app.shutdown();
        assert!(app.disposer().is_disposed());
        assert!(project.is_disposed());
    }

    #[test]
    fn app_and_project_services_are_separate_containers() {
        let root = temp_root("services");
        let app = Application::new(&root);
        app.services().register(7u32);
        let project = app.open_project("demo");
        assert!(project.services().get::<u32>().is_none());
        project.services().register(9u32);
        assert_eq!(*project.services().get::<u32>().expect("工程服务"), 9);
        assert_eq!(*app.services().get::<u32>().expect("应用服务"), 7);
    }

    #[test]
    fn project_directory_names_are_sanitized() {
        let root = temp_root("names");
        let app = Application::new(&root);
        let project = app.open_project("../my project!");
        assert_eq!(
            project.settings().root(),
            root.join("projects")
                .join("___my_project_")
                .join("settings")
        );
    }
}
