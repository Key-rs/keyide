//! Application / Project 作用域与生命周期。
//!
//! `Application` 是 `Rc` 句柄：持有根 Disposer、应用 ServiceContainer、MessageBus、
//! ExtensionRegistry、SettingsStore 与 TaskService。`Project` 同样是句柄：持有子
//! Disposer、自己的 services / bus / settings / readiness，并随 Application 关闭级联释放。

use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::bus::MessageBus;
use crate::disposer::Disposer;
use crate::extensions::ExtensionRegistry;
use crate::plugin::{Plugin, PluginLoadReport, load_plugins};
use crate::project_model::ProjectModel;
use crate::readiness::ReadinessTracker;
use crate::services::ServiceContainer;
use crate::settings::SettingsStore;
use crate::tasks::TaskService;
use crate::vfs::VfsService;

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
        services.register(crate::language::LanguageRegistry::builtin());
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
        self.open_project_inner(name.into(), None)
    }

    /// 打开一个真实文件夹作为单文件夹工程（P2 最小工程模型：一个内容根 = 文件夹）。
    pub fn open_folder(&self, path: &Path) -> Result<Project, ProjectError> {
        let root = normalize_folder(path)?;
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| root.to_string_lossy().into_owned());
        Ok(self.open_project_inner(name, Some(root)))
    }

    fn open_project_inner(&self, name: String, root: Option<PathBuf>) -> Project {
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
        let bus = MessageBus::new();
        let vfs = VfsService::new(bus.clone());
        services.register(ProjectModel::new(bus.clone()));
        Project {
            inner: Rc::new(ProjectInner {
                application: self.clone(),
                name,
                root,
                disposer,
                services,
                bus,
                settings,
                readiness: ReadinessTracker::new(),
                vfs,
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
    root: Option<PathBuf>,
    disposer: Rc<Disposer>,
    services: ServiceContainer,
    bus: MessageBus,
    settings: SettingsStore,
    readiness: ReadinessTracker,
    vfs: VfsService,
}

impl Project {
    pub fn application(&self) -> &Application {
        &self.inner.application
    }

    pub fn name(&self) -> &str {
        &self.inner.name
    }

    /// 单文件夹工程的根目录；`open_project(name)` 创建的占位工程没有根。
    pub fn root(&self) -> Option<&Path> {
        self.inner.root.as_deref()
    }

    pub fn is_folder(&self) -> bool {
        self.inner.root.is_some()
    }

    pub fn vfs(&self) -> &VfsService {
        &self.inner.vfs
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectError {
    NotFound(PathBuf),
    NotDirectory(PathBuf),
    Io { path: PathBuf, message: String },
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(path) => write!(f, "文件夹不存在: {}", path.display()),
            Self::NotDirectory(path) => write!(f, "不是文件夹: {}", path.display()),
            Self::Io { path, message } => write!(f, "读取文件夹失败 {}: {message}", path.display()),
        }
    }
}

impl std::error::Error for ProjectError {}

fn normalize_folder(path: &Path) -> Result<PathBuf, ProjectError> {
    let metadata = std::fs::metadata(path).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => ProjectError::NotFound(path.to_path_buf()),
        _ => ProjectError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        },
    })?;
    if !metadata.is_dir() {
        return Err(ProjectError::NotDirectory(path.to_path_buf()));
    }
    let canonical = std::fs::canonicalize(path).map_err(|err| ProjectError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    })?;
    #[cfg(windows)]
    {
        if let Some(text) = canonical.to_str()
            && let Some(stripped) = text.strip_prefix(r"\\?\")
        {
            return Ok(PathBuf::from(stripped));
        }
    }
    Ok(canonical)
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
    fn open_folder_sets_root_name_and_vfs_and_rejects_invalid_paths() {
        let base = temp_root("folder");
        let folder = base.join("real-project");
        std::fs::create_dir_all(&folder).expect("建工程目录");
        let file = folder.join("note.txt");
        std::fs::write(&file, "hello").expect("写样例文件");

        let app = Application::new(base.join("config"));
        let project = app.open_folder(&folder).expect("打开文件夹");
        assert_eq!(project.name(), "real-project");
        assert!(project.is_folder());
        let root = project.root().expect("有根目录");
        assert!(root.is_dir());
        assert_eq!(
            root.file_name().and_then(|name| name.to_str()),
            Some("real-project")
        );
        assert_eq!(project.vfs().read_text(&file).expect("VFS 读取"), "hello");

        assert!(matches!(
            app.open_folder(&base.join("missing")),
            Err(ProjectError::NotFound(_))
        ));
        assert!(matches!(
            app.open_folder(&file),
            Err(ProjectError::NotDirectory(_))
        ));
        std::fs::remove_dir_all(&base).ok();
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
