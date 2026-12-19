//! Application / Project 作用域与生命周期。
//!
//! `Application` 是 `Rc` 句柄：持有根 Disposer、应用 ServiceContainer、MessageBus、
//! ExtensionRegistry、SettingsStore 与 TaskService。`Project` 同样是句柄：持有子
//! Disposer、自己的 services / bus / settings / readiness / 工程级扩展注册表，
//! 并随 Application 关闭级联释放。

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use crate::bus::{MessageBus, Topic};
use crate::credentials::{CredentialStore, SystemCredentialStore};
use crate::dialogs::DialogService;
use crate::disposer::Disposer;
use crate::document::DocumentService;
use crate::execution::RunManager;
use crate::extension_host::ExtensionHostService;
use crate::extensions::ExtensionRegistry;
use crate::external_system::{BuildService, ExternalSystemService};
use crate::file_types::FileTypeRegistry;
use crate::i18n::I18nService;
use crate::index::{IndexPathTypes, IndexService};
use crate::keymap::KeymapService;
use crate::language::LanguageRegistry;
use crate::logging::LogService;
use crate::notifications::NotificationService;
use crate::plugin::{Plugin, PluginLoadReport, load_plugins};
use crate::project_model::ProjectModel;
use crate::readiness::ReadinessTracker;
use crate::scan_policy::WorkspaceScanPolicy;
use crate::search::SearchService;
use crate::services::ServiceContainer;
use crate::settings::{SettingScope, SettingsError, SettingsService, SettingsStore};
use crate::tasks::{TaskGroup, TaskGroupOptions, TaskService};
use crate::vfs::VfsService;
use crate::window_sessions::WindowSessionService;

/// 稳定的工程身份：同一配置根下，规范化工程根路径映射到固定 id；与显示名和目录名解耦。
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct ProjectId(u64);

impl ProjectId {
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "project-{}", self.0)
    }
}

/// 工程打开/关闭事件载荷；挂在 Application 总线上。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectEvent {
    pub id: ProjectId,
    pub name: String,
    pub root: Option<PathBuf>,
}

pub const PROJECT_OPENED: Topic<ProjectEvent> = Topic::new("keyide.project.opened");
pub const PROJECT_CLOSED: Topic<ProjectEvent> = Topic::new("keyide.project.closed");

#[derive(Clone)]
pub struct Application {
    inner: Rc<ApplicationInner>,
}

struct ApplicationInner {
    config_dir: PathBuf,
    disposer: Rc<Disposer>,
    services: Rc<ServiceContainer>,
    bus: MessageBus,
    extensions: ExtensionRegistry,
    settings: SettingsStore,
    settings_service: SettingsService,
    tasks: Rc<TaskService>,
    credentials: RefCell<Arc<dyn CredentialStore>>,
    next_project_id: Cell<u64>,
    projects: RefCell<Vec<(ProjectId, Weak<ProjectInner>)>>,
    plugin_report: RefCell<Option<PluginLoadReport>>,
}

/// 规范化根路径的稳定工程身份：FNV-1a 64 位并置最高位，避免与占位工程顺序 id 冲突。
fn stable_project_id(root: &Path) -> ProjectId {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    for byte in root.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    ProjectId(hash | (1u64 << 63))
}

impl Application {
    /// 创建应用作用域。`config_dir` 是产品配置根（settings 在其 `settings/` 子目录）。
    /// 本调用不创建磁盘目录；首次保存设置时才落盘。
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        let config_dir = config_dir.into();
        let disposer = Disposer::new();
        let services = Rc::new(ServiceContainer::new(disposer.clone()));
        let tasks = Rc::new(TaskService::new());
        services.register_rc(tasks.clone());
        services.register(crate::language::LanguageRegistry::new());
        services.register(FileTypeRegistry::new());
        services.register(WorkspaceScanPolicy::new());
        services.register(NotificationService::new());
        services.register(LogService::new());
        services.register(KeymapService::new());
        services.register(I18nService::new());
        services.register(DialogService::new());
        services.register_rc(Rc::new(WindowSessionService::new(&config_dir)));
        services.register(ExtensionHostService::with_state_path(
            config_dir.join(crate::extension_host::EXTENSIONS_STATE_FILE),
        ));
        services.register(crate::telemetry::TelemetryService::new());
        services.register(crate::updater::UpdaterService::with_feed_path(
            config_dir.join(crate::updater::UPDATES_FEED_FILE),
        ));
        let settings = SettingsStore::new(config_dir.join("settings"));
        let settings_service = SettingsService::new();
        settings_service.attach_store(SettingScope::Application, settings.clone());
        Self {
            inner: Rc::new(ApplicationInner {
                config_dir,
                disposer,
                services,
                bus: MessageBus::new(),
                extensions: ExtensionRegistry::new(),
                settings,
                settings_service,
                tasks,
                credentials: RefCell::new(Arc::new(SystemCredentialStore::new())),
                next_project_id: Cell::new(1),
                projects: RefCell::new(Vec::new()),
                plugin_report: RefCell::new(None),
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

    /// 应用作用域 Settings v2 服务：共享 schema 注册表与变更总线，挂应用层存储。
    pub fn settings_service(&self) -> &SettingsService {
        &self.inner.settings_service
    }

    pub fn tasks(&self) -> Rc<TaskService> {
        self.inner.tasks.clone()
    }

    /// 应用级通知服务（当前注册实例，可在测试中通过服务容器替换）。
    pub fn notifications(&self) -> Rc<NotificationService> {
        self.inner
            .services
            .get::<NotificationService>()
            .expect("NotificationService 在 Application::new 中注册")
    }

    /// 应用级结构化日志服务（当前注册实例，可在测试中通过服务容器替换）。
    pub fn logs(&self) -> Rc<LogService> {
        self.inner
            .services
            .get::<LogService>()
            .expect("LogService 在 Application::new 中注册")
    }

    /// 应用级键位方案/用户覆盖服务（测试可替换服务容器中的实例）。
    pub fn keymap(&self) -> Rc<KeymapService> {
        self.inner
            .services
            .get::<KeymapService>()
            .expect("KeymapService 在 Application::new 中注册")
    }

    /// 应用级国际化消息服务（测试可替换服务容器中的实例）。
    pub fn i18n(&self) -> Rc<I18nService> {
        self.inner
            .services
            .get::<I18nService>()
            .expect("I18nService 在 Application::new 中注册")
    }

    /// 应用级通用对话框服务（队列/响应/历史；UI 层订阅事件流并渲染）。
    pub fn dialogs(&self) -> Rc<DialogService> {
        self.inner
            .services
            .get::<DialogService>()
            .expect("DialogService 在 Application::new 中注册")
    }

    /// 当前凭据存储实现（默认系统密钥库；测试/嵌入式可替换为内存实现）。
    pub fn credential_store(&self) -> Arc<dyn CredentialStore> {
        self.inner.credentials.borrow().clone()
    }

    /// 替换凭据存储实现；秘密不进普通 settings JSON。
    pub fn set_credential_store(&self, store: Arc<dyn CredentialStore>) {
        *self.inner.credentials.borrow_mut() = store;
    }

    /// 装载应用插件并保存最近一次装载报告（供诊断/插件管理查询）。
    pub fn load_plugins(&self, plugins: &[&dyn Plugin]) -> PluginLoadReport {
        let report = load_plugins(self, plugins);
        *self.inner.plugin_report.borrow_mut() = Some(report.clone());
        report
    }

    /// 最近一次应用插件装载报告；尚未装载过插件时为 `None`。
    pub fn plugin_report(&self) -> Option<PluginLoadReport> {
        self.inner.plugin_report.borrow().clone()
    }

    /// 持久化设置中被用户禁用的插件 id。
    pub fn disabled_plugin_ids(&self) -> Result<Vec<String>, SettingsError> {
        crate::plugin::disabled_plugin_ids(self.settings_service())
    }

    /// 查询插件是否未被用户禁用（缺省启用）。
    pub fn is_plugin_enabled(&self, id: &str) -> Result<bool, SettingsError> {
        crate::plugin::is_plugin_enabled(self.settings_service(), id)
    }

    /// 持久化启用/禁用插件；下次装载插件（应用或工程）时生效。
    pub fn set_plugin_enabled(&self, id: &str, enabled: bool) -> Result<(), SettingsError> {
        crate::plugin::set_plugin_enabled(self.settings_service(), id, enabled)
    }

    /// 当前仍存活的工程，按打开顺序返回。已被释放或已丢弃的工程自动排除。
    pub fn projects(&self) -> Vec<Project> {
        let mut registry = self.inner.projects.borrow_mut();
        let mut projects = Vec::with_capacity(registry.len());
        registry.retain(|(_, weak)| {
            if let Some(inner) = weak.upgrade() {
                projects.push(Project { inner });
                true
            } else {
                false
            }
        });
        projects
    }

    /// 按 [`ProjectId`] 查找存活工程。
    pub fn project(&self, id: ProjectId) -> Option<Project> {
        let inner = self
            .inner
            .projects
            .borrow()
            .iter()
            .find(|(project_id, _)| *project_id == id)
            .and_then(|(_, weak)| weak.upgrade());
        inner.map(|inner| Project { inner })
    }

    /// 当前存活的工程数量。
    pub fn project_count(&self) -> usize {
        self.inner
            .projects
            .borrow()
            .iter()
            .filter(|(_, weak)| weak.upgrade().is_some())
            .count()
    }

    /// 打开一个占位工程作用域（无根路径）；状态/设置目录为 `config_dir/projects/<ProjectId>`。
    pub fn open_project(&self, name: impl Into<String>) -> Project {
        self.open_project_inner(name.into(), None)
    }

    /// 按规范化根路径查找已打开的工程作用域（多窗口共享同一工程时复用同一 Project）。
    pub fn project_for_root(&self, path: &Path) -> Option<Project> {
        let root = normalize_folder(path).ok()?;
        self.project(stable_project_id(&root))
    }

    /// 打开一个真实文件夹作为单文件夹工程（P2 最小工程模型：一个内容根 = 文件夹）。
    /// 同一规范化根目录若已打开则复用原工程作用域，避免多窗口/重复打开产生两份状态。
    pub fn open_folder(&self, path: &Path) -> Result<Project, ProjectError> {
        let root = normalize_folder(path)?;
        let id = stable_project_id(&root);
        if let Some(existing) = self.project(id) {
            return Ok(existing);
        }
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| root.to_string_lossy().into_owned());
        Ok(self.open_project_inner(name, Some(root)))
    }

    fn open_project_inner(&self, name: String, root: Option<PathBuf>) -> Project {
        let id = match &root {
            Some(root) => stable_project_id(root),
            None => {
                let id = ProjectId(self.inner.next_project_id.get());
                self.inner.next_project_id.set(id.0 + 1);
                id
            }
        };
        let state_dir = self.inner.config_dir.join("projects").join(id.to_string());
        let disposer = self.inner.disposer.create_child();
        let services =
            ServiceContainer::new_child(Rc::clone(&self.inner.services), Rc::clone(&disposer));
        let settings = SettingsStore::new(state_dir.join("settings"));
        let bus = MessageBus::new();
        let file_types = self
            .inner
            .services
            .get::<FileTypeRegistry>()
            .map(|registry| (*registry).clone())
            .unwrap_or_default();
        let languages = self
            .inner
            .services
            .get::<LanguageRegistry>()
            .map(|registry| (*registry).clone())
            .unwrap_or_default();
        let scan_policy = self
            .inner
            .services
            .get::<WorkspaceScanPolicy>()
            .map(|policy| (*policy).clone())
            .unwrap_or_default();
        let vfs = VfsService::with_file_types(bus.clone(), file_types.clone());
        let documents = DocumentService::new(vfs.clone());
        services.register(documents.clone());
        let extensions = self.inner.extensions.fork_project();
        let settings_service = self
            .inner
            .settings_service
            .child_with_store(SettingScope::Project, settings.clone());
        let model = services.register(ProjectModel::with_persistence(
            bus.clone(),
            settings_service.clone(),
        ));
        let readiness = ReadinessTracker::new();
        let application_tasks = (*self.tasks()).clone();
        let task_group = application_tasks.create_group("project", TaskGroupOptions::default());
        let tasks = task_group.service();
        let external_sync = ExternalSystemService::new(
            self.clone(),
            root.clone(),
            tasks.clone(),
            readiness.clone(),
            Rc::clone(&model),
            bus.clone(),
        );
        services.register(external_sync.clone());
        let build_service = BuildService::new(
            self.clone(),
            root.clone(),
            tasks.clone(),
            readiness.clone(),
            Rc::clone(&model),
            bus.clone(),
        );
        services.register(build_service.clone());
        let index = IndexService::new(
            root.clone(),
            state_dir.join("index"),
            tasks.clone(),
            readiness.clone(),
        )
        .with_vfs(vfs.clone())
        .with_settings(settings_service.clone())
        .with_model(model, &bus)
        .with_languages(IndexPathTypes::from_registries(&file_types, &languages))
        .with_ignored_dir_names(scan_policy.index_ignored_dir_names().iter().cloned());
        services.register(index.clone());
        let search = SearchService::new(index.clone());
        services.register(search.clone());
        let local_history = crate::local_history::LocalHistoryService::open_with_ignored_dirs(
            root.clone(),
            state_dir.join("local-history"),
            crate::local_history::LocalHistoryLimits::default(),
            vfs.clone(),
            scan_policy
                .local_history_ignored_dir_names()
                .iter()
                .cloned(),
        );
        services.register(local_history.clone());
        let mut diff_sources = crate::diff::content_sources(self);
        diff_sources.push(local_history.content_source());
        let diff_service = crate::diff::DiffService::from_sources(diff_sources);
        services.register(diff_service);
        let run_manager = RunManager::new(
            self.clone(),
            root.clone(),
            name.clone(),
            settings_service.clone(),
        );
        services.register(run_manager.clone());
        let index_for_dispose = index.clone();
        disposer.register(move || index_for_dispose.dispose());
        let group_for_dispose = task_group.clone();
        disposer.register(move || {
            group_for_dispose.dispose();
        });
        let project_inner = Rc::new(ProjectInner {
            id,
            state_dir,
            application: self.clone(),
            name: name.clone(),
            root: root.clone(),
            disposer: Rc::clone(&disposer),
            services,
            bus,
            settings,
            settings_service,
            readiness,
            vfs,
            documents,
            index,
            search,
            run_manager,
            external_sync,
            build_service,
            tasks,
            task_group,
            extensions,
            plugin_report: RefCell::new(None),
        });
        let project = Project {
            inner: Rc::clone(&project_inner),
        };
        if !disposer.is_disposed() {
            self.inner
                .projects
                .borrow_mut()
                .push((id, Rc::downgrade(&project_inner)));
            let application = Rc::downgrade(&self.inner);
            let opened = ProjectEvent { id, name, root };
            let closed = opened.clone();
            disposer.register(move || {
                if let Some(inner) = application.upgrade() {
                    inner
                        .projects
                        .borrow_mut()
                        .retain(|(project_id, _)| *project_id != id);
                    inner.bus.publish(&PROJECT_CLOSED, &closed);
                }
            });
            self.inner.bus.publish(&PROJECT_OPENED, &opened);
        }
        project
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
    id: ProjectId,
    state_dir: PathBuf,
    application: Application,
    name: String,
    root: Option<PathBuf>,
    disposer: Rc<Disposer>,
    services: ServiceContainer,
    bus: MessageBus,
    settings: SettingsStore,
    settings_service: SettingsService,
    readiness: ReadinessTracker,
    vfs: VfsService,
    documents: DocumentService,
    index: IndexService,
    search: SearchService,
    run_manager: RunManager,
    external_sync: ExternalSystemService,
    build_service: BuildService,
    tasks: TaskService,
    task_group: TaskGroup,
    extensions: ExtensionRegistry,
    plugin_report: RefCell<Option<PluginLoadReport>>,
}

impl Project {
    pub fn id(&self) -> ProjectId {
        self.inner.id
    }

    /// 工程状态目录：`config_dir/projects/<project-id>`（设置目录为其下 `settings/`）。
    pub fn state_dir(&self) -> &Path {
        &self.inner.state_dir
    }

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

    /// 工程级共享文档服务（同一路径在多个编辑器窗口/标签间共享同一 Document）。
    pub fn documents(&self) -> &DocumentService {
        &self.inner.documents
    }

    /// 工程级索引服务（文件/文本/符号索引、缓存与后台构建）。
    pub fn index(&self) -> &IndexService {
        &self.inner.index
    }

    /// 工程级搜索服务（SearchScope、文件/文本/符号搜索与 contributor 聚合）。
    pub fn search(&self) -> &SearchService {
        &self.inner.search
    }

    /// 工程级运行配置管理器（持久化、模板、活动配置与执行计划）。
    pub fn run_manager(&self) -> RunManager {
        self.inner.run_manager.clone()
    }

    /// 工程级模型服务（WorkspaceModel 持久化、模型编辑与事件流）。
    pub fn model(&self) -> Rc<ProjectModel> {
        self.inner
            .services
            .get::<ProjectModel>()
            .expect("ProjectModel 在 open_project_inner 中注册")
    }

    /// 工程级 External System 同步服务（状态机、任务、进度、取消/重试、诊断、生成/排除目录）。
    pub fn external_sync(&self) -> ExternalSystemService {
        self.inner.external_sync.clone()
    }

    /// 工程级 Diff/Merge 服务（内容来源解析、文本比较、冲突解决）。
    pub fn diff(&self) -> crate::diff::DiffService {
        self.inner
            .services
            .get::<crate::diff::DiffService>()
            .expect("DiffService 在 open_project_inner 中注册")
            .as_ref()
            .clone()
    }

    /// 工程级本地历史服务（自动记录 VFS 变更、标签与持久化，并向 `diff` 注册
    /// `local-history` 内容来源）。
    pub fn local_history(&self) -> crate::local_history::LocalHistoryService {
        self.inner
            .services
            .get::<crate::local_history::LocalHistoryService>()
            .expect("LocalHistoryService 在 open_project_inner 中注册")
            .as_ref()
            .clone()
    }

    /// 工程级构建服务（目标/动作/进程输出/取消/进度）。
    pub fn build_service(&self) -> BuildService {
        self.inner.build_service.clone()
    }

    /// 工程作用域任务服务：提交的任务绑定工程任务组，Project dispose 时自动取消/回收。
    pub fn tasks(&self) -> TaskService {
        self.inner.tasks.clone()
    }

    /// 工程根任务组（可用于创建子任务组、查询工程任务或手动取消全部）。
    pub fn task_group(&self) -> TaskGroup {
        self.inner.task_group.clone()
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

    /// 本工程自己的扩展注册表：按应用已声明的 Project-area 扩展点分叉，贡献按工程隔离。
    pub fn extensions(&self) -> &ExtensionRegistry {
        &self.inner.extensions
    }

    /// 装载工程作用域插件：贡献落在本工程的扩展注册表与服务容器，并保存最近报告。
    pub fn load_plugins(&self, plugins: &[&dyn Plugin]) -> PluginLoadReport {
        let report = crate::plugin::load_project_plugins(self, plugins);
        *self.inner.plugin_report.borrow_mut() = Some(report.clone());
        report
    }

    /// 最近一次本工程插件装载报告；尚未装载过时为 `None`。
    pub fn plugin_report(&self) -> Option<PluginLoadReport> {
        self.inner.plugin_report.borrow().clone()
    }

    pub fn settings(&self) -> &SettingsStore {
        &self.inner.settings
    }

    /// 工程作用域 Settings v2 服务：共享应用 schema/事件总线，按 Application ← Project 层合并。
    pub fn settings_service(&self) -> &SettingsService {
        &self.inner.settings_service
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("keyide-platform-app-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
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
        let expected_state = root.join("projects").join(project.id().to_string());
        assert_eq!(project.state_dir(), expected_state.as_path());
        assert_eq!(project.settings().root(), expected_state.join("settings"));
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
    fn project_services_fall_back_to_application_and_can_override_locally() {
        let root = temp_root("services");
        let app = Application::new(&root);
        app.services().register(7u32);
        let project = app.open_project("demo");
        assert_eq!(*project.services().get::<u32>().expect("回退应用服务"), 7);
        project.services().register(9u32);
        assert_eq!(*project.services().get::<u32>().expect("工程服务"), 9);
        assert_eq!(*app.services().get::<u32>().expect("应用服务"), 7);
        assert!(project.services().contains_local::<u32>());
        assert!(app.services().contains_local::<u32>());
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
    fn same_name_folders_get_distinct_stable_state_directories() {
        use crate::settings::{SettingKey, SettingScope};

        let base = temp_root("stable-ids");
        let _ = std::fs::remove_dir_all(&base);
        let config = base.join("config");
        let root_a = base.join("one/demo");
        let root_b = base.join("two/demo");
        std::fs::create_dir_all(&root_a).expect("建工程 A");
        std::fs::create_dir_all(&root_b).expect("建工程 B");
        let app = Application::new(&config);
        let first = app.open_folder(&root_a).expect("打开 A");
        let second = app.open_folder(&root_b).expect("打开 B");
        assert_eq!(first.name(), "demo");
        assert_eq!(second.name(), "demo");
        assert_ne!(first.id(), second.id());
        assert_ne!(first.state_dir(), second.state_dir());
        assert_ne!(first.settings().root(), second.settings().root());
        assert_eq!(
            first.state_dir(),
            config.join("projects").join(first.id().to_string())
        );

        let key = SettingKey::new("test.owner", "core", SettingScope::Project, String::new());
        app.settings_service().register(&key).expect("注册");
        first
            .settings_service()
            .set(&key, "first".to_owned())
            .expect("工程 A 设置");
        second
            .settings_service()
            .set(&key, "second".to_owned())
            .expect("工程 B 设置");
        assert_eq!(first.settings_service().get(&key).expect("A 独立"), "first");
        assert_eq!(
            second.settings_service().get(&key).expect("B 独立"),
            "second"
        );

        let expected_id = first.id();
        let expected_state = first.state_dir().to_path_buf();
        drop(first);
        drop(second);
        let restarted = Application::new(&config);
        restarted
            .settings_service()
            .register(&key)
            .expect("重新注册");
        let reopened = restarted.open_folder(&root_a).expect("重开 A");
        assert_eq!(reopened.id(), expected_id);
        assert_eq!(reopened.state_dir(), expected_state.as_path());
        assert_eq!(
            reopened.settings_service().get(&key).expect("重开读回"),
            "first"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[gpui_kit::test]
    fn disposing_a_project_cancels_scoped_tasks_and_rejects_late_spawns(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use crate::tasks::{TaskError, TaskOutcome};

        let base = temp_root("project-tasks");
        let folder = base.join("project");
        std::fs::create_dir_all(&folder).expect("建工程目录");
        let app = Application::new(base.join("config"));
        let project = app.open_folder(&folder).expect("打开文件夹");
        let handle = cx.update(|cx| {
            project
                .tasks()
                .spawn(cx, "工程长任务", |cancel, _| async move {
                    cancel.wait().await;
                    Err::<(), TaskError>(TaskError::Cancelled)
                })
        });
        cx.run_until_parked();
        assert_eq!(project.tasks().active_count(), 1);
        assert_eq!(project.task_group().active_count(), 1);
        app.close_project(&project);
        cx.run_until_parked();
        assert_eq!(
            handle.outcome(),
            Some(TaskOutcome::Cancelled),
            "Project dispose 应自动取消工程作用域任务"
        );
        assert_eq!(project.tasks().active_count(), 0);
        let late = cx.update(|cx| {
            project
                .tasks()
                .spawn(cx, "迟到任务", |_, _| async { Ok::<(), TaskError>(()) })
        });
        assert_eq!(late.outcome(), Some(TaskOutcome::Cancelled));
        assert_eq!(late.take_result(), Some(Err(TaskError::Cancelled)));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn project_ids_are_unique_and_registry_tracks_lifecycle_events() {
        let root = temp_root("ids");
        let app = Application::new(&root);
        let opened = Rc::new(RefCell::new(Vec::new()));
        let closed = Rc::new(RefCell::new(Vec::new()));
        let opened_log = Rc::clone(&opened);
        let closed_log = Rc::clone(&closed);
        let _opened_sub = app.message_bus().subscribe(&PROJECT_OPENED, move |event| {
            opened_log.borrow_mut().push(event.clone());
        });
        let _closed_sub = app.message_bus().subscribe(&PROJECT_CLOSED, move |event| {
            closed_log.borrow_mut().push(event.clone());
        });

        let first = app.open_project("first");
        let second = app.open_project("second");
        assert_ne!(first.id(), second.id());
        assert_eq!(first.clone().id(), first.id());
        assert_eq!(app.project_count(), 2);
        assert_eq!(
            app.projects().iter().map(Project::id).collect::<Vec<_>>(),
            vec![first.id(), second.id()]
        );
        assert_eq!(app.project(first.id()).expect("工程可查").name(), "first");
        assert_eq!(opened.borrow().len(), 2);
        assert_eq!(
            opened.borrow()[0],
            ProjectEvent {
                id: first.id(),
                name: "first".into(),
                root: None,
            }
        );

        app.close_project(&first);
        assert_eq!(closed.borrow().len(), 1);
        assert_eq!(
            closed.borrow()[0],
            ProjectEvent {
                id: first.id(),
                name: "first".into(),
                root: None,
            }
        );
        assert_eq!(app.project_count(), 1);
        assert!(app.project(first.id()).is_none());
        assert!(app.project(second.id()).is_some());

        app.close_project(&second);
        assert_eq!(closed.borrow().len(), 2);
        assert_eq!(app.project_count(), 0);
        assert!(app.projects().is_empty());
    }

    #[test]
    fn application_shutdown_publishes_project_closed_and_clears_registry() {
        let root = temp_root("shutdown-events");
        let app = Application::new(&root);
        let closed = Rc::new(RefCell::new(Vec::new()));
        let closed_log = Rc::clone(&closed);
        let _sub = app.message_bus().subscribe(&PROJECT_CLOSED, move |event| {
            closed_log.borrow_mut().push(event.clone());
        });
        let project = app.open_project("demo");

        app.shutdown();

        assert!(app.disposer().is_disposed());
        assert!(project.is_disposed());
        assert_eq!(closed.borrow().len(), 1);
        assert_eq!(closed.borrow()[0].id, project.id());
        assert_eq!(closed.borrow()[0].name, "demo");
        assert_eq!(app.project_count(), 0);
        assert!(app.project(project.id()).is_none());
    }

    #[test]
    fn dropping_a_project_without_dispose_does_not_leak_in_registry() {
        let root = temp_root("drop");
        let app = Application::new(&root);
        let project = app.open_project("temporary");
        let weak = Rc::downgrade(&project.inner);

        drop(project);

        assert!(weak.upgrade().is_none());
        assert_eq!(app.project_count(), 0);
        assert!(app.projects().is_empty());
    }

    #[test]
    fn project_extensions_fork_project_area_points_and_isolate_contributions() {
        use crate::extensions::{ExtensionArea, ExtensionPoint};
        use crate::plugin::PluginId;

        const APP_POINT: ExtensionPoint<String> =
            ExtensionPoint::new("test.app.extension", ExtensionArea::Application);
        const PROJECT_POINT: ExtensionPoint<u32> =
            ExtensionPoint::new("test.project.extension", ExtensionArea::Project);

        let root = temp_root("extensions");
        let app = Application::new(&root);
        app.extensions()
            .declare(&APP_POINT)
            .expect("声明应用扩展点");
        app.extensions()
            .declare(&PROJECT_POINT)
            .expect("声明工程扩展点");
        app.extensions()
            .register(&APP_POINT, PluginId("app"), 0, "app-value".into())
            .expect("注册应用贡献");

        let first = app.open_project("first");
        let second = app.open_project("second");
        assert_eq!(first.extensions().descriptors().len(), 1);
        assert_eq!(first.extensions().descriptors()[0].id, PROJECT_POINT.id());

        first
            .extensions()
            .register(&PROJECT_POINT, PluginId("first-plugin"), 0, 42)
            .expect("注册工程贡献");
        assert_eq!(*first.extensions().items(&PROJECT_POINT)[0].value, 42);
        assert!(second.extensions().items(&PROJECT_POINT).is_empty());
        assert!(app.extensions().items(&PROJECT_POINT).is_empty());
        assert!(first.extensions().items(&APP_POINT).is_empty());
        assert_eq!(app.extensions().items(&APP_POINT).len(), 1);
    }

    #[test]
    fn application_and_project_expose_layered_settings_services() {
        use crate::settings::{SettingKey, SettingScope};

        let root = temp_root("settings-service");
        let app = Application::new(&root);
        let theme = SettingKey::new(
            "ui.theme",
            "core",
            SettingScope::Application,
            "dark".to_owned(),
        );
        app.settings_service().register(&theme).expect("注册");
        app.settings_service()
            .set(&theme, "light".to_owned())
            .expect("应用层");
        let project = app.open_project("demo");
        assert_eq!(
            project
                .settings_service()
                .get(&theme)
                .expect("工程继承应用层"),
            "light"
        );
        project
            .settings_service()
            .set_in(&theme, SettingScope::Project, "solarized".to_owned())
            .expect("工程覆盖");
        assert_eq!(
            project.settings_service().get(&theme).expect("工程覆盖"),
            "solarized"
        );
        assert_eq!(
            app.settings_service().get(&theme).expect("应用层不变"),
            "light"
        );
    }

    #[test]
    fn credentials_can_be_swapped_for_memory_store_without_touching_settings() {
        use crate::credentials::MemoryCredentialStore;

        let root = temp_root("credentials");
        let app = Application::new(&root);
        let store = Arc::new(MemoryCredentialStore::new());
        app.set_credential_store(store.clone());
        let credentials = app.credential_store();
        credentials
            .set("git", "alice", "super-secret-token")
            .expect("写入");
        assert_eq!(
            credentials.get("git", "alice").expect("读取"),
            Some("super-secret-token".to_owned())
        );
        assert_eq!(store.len(), 1);
        // 普通 settings 目录不应出现秘密。
        let settings_root = root.join("settings");
        if settings_root.exists() {
            for entry in std::fs::read_dir(&settings_root).expect("读设置目录") {
                let entry = entry.expect("目录项");
                let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
                assert!(!text.contains("super-secret-token"));
            }
        }
    }

    #[test]
    fn latest_plugin_load_report_is_available_from_application() {
        use crate::plugin::{
            DisabledPlugin, DisabledReason, PluginDescriptor, PluginHost, PluginId,
        };

        struct DisabledSamplePlugin;
        impl Plugin for DisabledSamplePlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("report-plugin", "Report Plugin", "1.0").disabled()
            }
            fn contribute(&self, _host: &mut PluginHost<'_>) {}
        }

        let root = temp_root("plugin-report");
        let app = Application::new(&root);
        assert_eq!(app.plugin_report(), None);
        let report = app.load_plugins(&[&DisabledSamplePlugin]);
        assert_eq!(app.plugin_report(), Some(report.clone()));
        assert_eq!(
            report.disabled,
            vec![DisabledPlugin {
                id: PluginId("report-plugin"),
                reason: DisabledReason::Descriptor,
            }]
        );
    }
}
