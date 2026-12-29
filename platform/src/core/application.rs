//! Application / Project 作用域与生命周期。
//!
//! `Application` 是 `Rc` 句柄：持有根 Disposer、应用 ServiceContainer、MessageBus、
//! ExtensionRegistry、SettingsStore 与 TaskService。`Project` 同样是句柄：持有子
//! Disposer、自己的 services / bus / settings / readiness / 工程级扩展注册表，
//! 并随 Application 关闭级联释放。

mod assembly;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;

pub(crate) use assembly::ProjectInstallContext;
use assembly::{PlatformServices, ProjectServicesBuilder};

use crate::bus::{MessageBus, Topic};
use crate::credentials::{CredentialStore, SystemCredentialStore};
use crate::dialogs::DialogService;
use crate::disposer::Disposer;
use crate::document::DocumentService;
use crate::execution::RunManager;
use crate::extensions::ExtensionRegistry;
use crate::external_system::{BuildService, ExternalSystemService};
use crate::i18n::I18nService;
use crate::index::IndexService;
use crate::keymap::KeymapService;
use crate::logging::LogService;
use crate::notifications::NotificationService;
use crate::plugin::{Plugin, PluginCatalog, PluginId, PluginLoadReport, PluginScope, load_plugins};
use crate::project_model::ProjectModel;
use crate::readiness::ReadinessTracker;
use crate::runtime::Runtime;
use crate::search::SearchService;
use crate::services::ServiceContainer;
use crate::settings::{SettingScope, SettingsError, SettingsService, SettingsStore};
use crate::tasks::{TaskGroup, TaskService};
use crate::vfs::VfsService;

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

pub(crate) const OPTIONS_DIR: &str = "options";
pub(crate) const WORKSPACE_DIR: &str = "workspace";

pub(crate) fn project_data_dir(data_root: &Path, category: &str, id: ProjectId) -> PathBuf {
    let mut dir = data_root.join(category);
    dir.push(id.to_string());
    dir
}

#[derive(Clone)]
pub struct Application {
    inner: Rc<ApplicationInner>,
}

struct ApplicationInner {
    config_dir: PathBuf,
    disposer: Rc<Disposer>,
    services: Rc<ServiceContainer>,
    bus: MessageBus,
    extensions: Rc<ExtensionRegistry>,
    settings: SettingsStore,
    settings_service: SettingsService,
    tasks: Rc<TaskService>,
    runtime: RefCell<Option<Runtime>>,
    credentials: RefCell<Arc<dyn CredentialStore>>,
    next_project_id: Cell<u64>,
    projects: RefCell<Vec<(ProjectId, Weak<ProjectInner>)>>,
    plugin_report: RefCell<Option<PluginLoadReport>>,
    plugin_catalog: RefCell<PluginCatalog>,
    plugin_scopes: RefCell<BTreeMap<PluginId, PluginScope>>,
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
    /// 创建不含宿主运行时的应用作用域（平台单测/无头嵌入；需要调度时由调用方显式传运行时）。
    /// `config_dir` 是产品数据根（设置在其 `options/` 子目录）。
    /// 本调用不创建磁盘目录；首次保存设置时才落盘。
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        Self::build(config_dir.into(), None)
    }

    /// 创建应用作用域并注入宿主运行时（产品组合根调用：GPUI 适配器或测试执行器）。
    pub fn with_runtime(config_dir: impl Into<PathBuf>, runtime: Runtime) -> Self {
        Self::build(config_dir.into(), Some(runtime))
    }

    fn build(config_dir: PathBuf, runtime: Option<Runtime>) -> Self {
        let disposer = Disposer::new();
        let services = Rc::new(ServiceContainer::new(Rc::clone(&disposer)));
        let tasks = Rc::new(TaskService::new());
        services.register_rc(Rc::clone(&tasks));
        let settings = SettingsStore::new(config_dir.join(OPTIONS_DIR));
        let settings_service = SettingsService::new();
        settings_service.attach_store(SettingScope::Application, settings.clone());
        let application = Self {
            inner: Rc::new(ApplicationInner {
                config_dir,
                disposer,
                services,
                bus: MessageBus::new(),
                extensions: Rc::new(ExtensionRegistry::new()),
                settings,
                settings_service,
                tasks,
                runtime: RefCell::new(None),
                credentials: RefCell::new(Arc::new(SystemCredentialStore::new())),
                next_project_id: Cell::new(1),
                projects: RefCell::new(Vec::new()),
                plugin_report: RefCell::new(None),
                plugin_catalog: RefCell::new(PluginCatalog::new()),
                plugin_scopes: RefCell::new(BTreeMap::new()),
            }),
        };
        PlatformServices::install(&application, runtime);
        application
    }

    /// 宿主注入的中性运行时（未注入时为 `None`）。
    pub fn runtime(&self) -> Option<Runtime> {
        self.inner.runtime.borrow().clone()
    }

    pub fn config_dir(&self) -> &Path {
        &self.inner.config_dir
    }

    /// 应用数据目录内的崩溃报告目录。
    pub fn crash_reports_dir(&self) -> PathBuf {
        self.config_dir().join("log").join("crashes")
    }

    pub(crate) fn recovery_dir(&self, project: Option<ProjectId>) -> PathBuf {
        let mut dir = self.config_dir().join("recovery");
        match project {
            Some(id) => dir.push(id.to_string()),
            None => dir.push("standalone"),
        }
        dir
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

    /// 扩展注册表修订号（声明/贡献/撤回递增）；设置窗口据此按需重建目录快照。
    pub fn extensions_revision(&self) -> u64 {
        self.inner.extensions.revision()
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
    /// 同时把本批内置插件描述符同步进统一 `PluginCatalog` 供运行时依赖解析。
    pub fn load_plugins(&self, plugins: &[&dyn Plugin]) -> PluginLoadReport {
        let report = load_plugins(self, plugins);
        *self.inner.plugin_report.borrow_mut() = Some(report.clone());
        self.inner
            .plugin_catalog
            .borrow_mut()
            .update_builtins(plugins.iter().map(|plugin| plugin.descriptor()));
        report
    }

    /// 当前内置插件目录快照（运行时解析时由 ExtensionHostService 合并运行时描述符）。
    pub fn plugin_catalog(&self) -> PluginCatalog {
        self.inner.plugin_catalog.borrow().clone()
    }

    /// 登记/更新一个内置插件描述符（供非 `Plugin` trait 的产品核心子系统声明稳定 id，
    /// 例如产品语言包，使运行时插件可声明依赖它并做版本区间校验）。
    pub fn register_builtin_plugin_descriptor(&self, descriptor: crate::plugin::PluginDescriptor) {
        self.inner
            .plugin_catalog
            .borrow_mut()
            .update_builtins([descriptor]);
    }

    /// 取某插件的生命周期作用域（装载成功后的内置插件/已登记运行时插件）。
    pub fn plugin_scope(&self, plugin: PluginId) -> Option<PluginScope> {
        self.inner.plugin_scopes.borrow().get(&plugin).cloned()
    }

    /// 移除并释放某插件作用域（按逆序清理其服务/设置/扩展贡献）；返回是否存在。
    pub fn dispose_plugin_scope(&self, plugin: PluginId) -> bool {
        let Some(scope) = self.inner.plugin_scopes.borrow_mut().remove(&plugin) else {
            return false;
        };
        scope.dispose();
        true
    }

    pub(crate) fn store_plugin_scope(&self, scope: PluginScope) {
        let plugin = scope.plugin_id();
        let previous = self
            .inner
            .plugin_scopes
            .borrow_mut()
            .insert(plugin, scope.clone());
        self.inner.disposer.register(move || scope.dispose());
        if let Some(previous) = previous {
            previous.dispose();
        }
    }

    pub(crate) fn extensions_handle(&self) -> &Rc<ExtensionRegistry> {
        &self.inner.extensions
    }

    pub(crate) fn services_handle(&self) -> &Rc<ServiceContainer> {
        &self.inner.services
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

    /// 打开一个占位工程作用域（无根路径）；状态目录为 `workspace/<ProjectId>`。
    pub fn open_project(&self, name: impl Into<String>) -> Project {
        self.open_project_inner(name.into(), None)
    }

    /// 按规范化根路径查找已打开的工程作用域（多窗口共享同一工程时复用同一 Project）。
    pub fn project_for_root(&self, path: &Path) -> Option<Project> {
        let root = normalize_folder(path).ok()?;
        self.project(stable_project_id(&root))
    }

    /// True only for a saved project with a recovery journal whose writer is no longer running.
    pub fn project_has_recoverable_documents(&self, path: &Path) -> bool {
        normalize_folder(path).is_ok_and(|root| {
            crate::document::has_project_recovery(
                &self.recovery_dir(Some(stable_project_id(&root))),
            )
        })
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
        let state_dir = project_data_dir(self.config_dir(), WORKSPACE_DIR, id);
        let disposer = self.inner.disposer.create_child();
        let builder = ProjectServicesBuilder::new(
            self.clone(),
            id,
            name.clone(),
            root.clone(),
            state_dir,
            disposer,
        );
        let project_inner = Rc::new(builder.build());
        let project = Project {
            inner: Rc::clone(&project_inner),
        };
        if !project_inner.disposer.is_disposed() {
            self.inner
                .projects
                .borrow_mut()
                .push((id, Rc::downgrade(&project_inner)));
            let application = Rc::downgrade(&self.inner);
            let opened = ProjectEvent { id, name, root };
            let closed = opened.clone();
            project_inner.disposer.register(move || {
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
    services: Rc<ServiceContainer>,
    bus: MessageBus,
    settings: SettingsStore,
    settings_service: SettingsService,
    readiness: ReadinessTracker,
    tasks: TaskService,
    task_group: TaskGroup,
    extensions: Rc<ExtensionRegistry>,
    plugin_report: RefCell<Option<PluginLoadReport>>,
    plugin_scopes: RefCell<BTreeMap<PluginId, PluginScope>>,
}

impl Project {
    /// 唯一服务解析入口：领域服务只在工程 `ServiceContainer` 中持有，
    /// `Project` 字段不再复制实例；旧 getter 保留为薄兼容包装。
    fn service<T: 'static>(&self) -> Rc<T> {
        self.inner
            .services
            .get::<T>()
            .unwrap_or_else(|| panic!("{} 未在工程服务容器中注册", std::any::type_name::<T>()))
    }

    pub fn id(&self) -> ProjectId {
        self.inner.id
    }

    /// 工程状态目录：`workspace/<project-id>`（设置目录为其下 `options/`）。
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

    /// Whether tools may execute with this project as their input or working directory.
    pub fn is_trusted(&self) -> bool {
        self.service::<crate::project_trust::ProjectTrust>()
            .is_trusted()
    }

    /// Save an exact, machine-local trust decision in the IDE's application settings.
    pub fn set_trusted(&self, trusted: bool) -> Result<(), crate::settings::SettingsError> {
        self.service::<crate::project_trust::ProjectTrust>()
            .set_trusted(trusted)
    }

    pub fn subscribe_trust_changes(
        &self,
        handler: impl Fn(&Project) + 'static,
    ) -> crate::settings::SettingsSubscription {
        let project = Rc::downgrade(&self.inner);
        self.service::<crate::project_trust::ProjectTrust>()
            .subscribe(move || {
                if let Some(inner) = project.upgrade() {
                    let project = Project { inner };
                    if !project.is_disposed() {
                        handler(&project);
                    }
                }
            })
    }

    pub fn vfs(&self) -> VfsService {
        self.service::<VfsService>().as_ref().clone()
    }

    /// 工程级共享文档服务（同一路径在多个编辑器窗口/标签间共享同一 Document）。
    pub fn documents(&self) -> DocumentService {
        self.service::<DocumentService>().as_ref().clone()
    }

    /// 工程级 PSI 服务（版本化缓存、provider registry 继承 Application 级静态贡献）。
    pub fn psi(&self) -> crate::language::psi::PsiService {
        self.service::<crate::language::psi::PsiService>()
            .as_ref()
            .clone()
    }

    /// 工程级索引服务（文件/文本/符号索引、缓存与后台构建）。
    pub fn index(&self) -> IndexService {
        self.service::<IndexService>().as_ref().clone()
    }

    /// 工程级搜索服务（SearchScope、文件/文本/符号搜索与 contributor 聚合）。
    pub fn search(&self) -> SearchService {
        self.service::<SearchService>().as_ref().clone()
    }

    /// 工程级运行配置管理器（持久化、模板、活动配置与执行计划）。
    pub fn run_manager(&self) -> RunManager {
        self.service::<RunManager>().as_ref().clone()
    }

    /// 工程级模型服务（WorkspaceModel 持久化、模型编辑与事件流）。
    pub fn model(&self) -> Rc<ProjectModel> {
        self.service::<ProjectModel>()
    }

    /// 工程级 Facet 服务（语言/技术激活状态、工作区根与变更事件流）。
    pub fn facets(&self) -> crate::project_model::ProjectFacets {
        self.service::<crate::project_model::ProjectFacets>()
            .as_ref()
            .clone()
    }

    /// 工程级 External System 同步服务（状态机、任务、进度、取消/重试、诊断、生成/排除目录）。
    pub fn external_sync(&self) -> ExternalSystemService {
        self.service::<ExternalSystemService>().as_ref().clone()
    }

    /// 工程级 Diff/Merge 服务（内容来源解析、文本比较、冲突解决）。
    pub fn diff(&self) -> crate::diff::DiffService {
        self.service::<crate::diff::DiffService>().as_ref().clone()
    }

    /// 工程级本地历史服务（自动记录 VFS 变更、标签与持久化，并向 `diff` 注册
    /// `local-history` 内容来源）。
    pub fn local_history(&self) -> crate::local_history::LocalHistoryService {
        self.service::<crate::local_history::LocalHistoryService>()
            .as_ref()
            .clone()
    }

    /// 工程级构建服务（目标/动作/进程输出/取消/进度）。
    pub fn build_service(&self) -> BuildService {
        self.service::<BuildService>().as_ref().clone()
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

    /// 本工程扩展注册表修订号（声明/贡献/撤回递增）。
    pub fn extensions_revision(&self) -> u64 {
        self.inner.extensions.revision()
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

    /// 取本工程某插件的作用域。
    pub fn plugin_scope(&self, plugin: PluginId) -> Option<PluginScope> {
        self.inner.plugin_scopes.borrow().get(&plugin).cloned()
    }

    /// 移除并释放本工程某插件作用域。
    pub fn dispose_plugin_scope(&self, plugin: PluginId) -> bool {
        let Some(scope) = self.inner.plugin_scopes.borrow_mut().remove(&plugin) else {
            return false;
        };
        scope.dispose();
        true
    }

    pub(crate) fn store_plugin_scope(&self, scope: PluginScope) {
        let plugin = scope.plugin_id();
        let previous = self
            .inner
            .plugin_scopes
            .borrow_mut()
            .insert(plugin, scope.clone());
        self.inner.disposer.register(move || scope.dispose());
        if let Some(previous) = previous {
            previous.dispose();
        }
    }

    pub(crate) fn extensions_handle(&self) -> &Rc<ExtensionRegistry> {
        &self.inner.extensions
    }

    pub(crate) fn services_handle(&self) -> &Rc<ServiceContainer> {
        &self.inner.services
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
        if let Some(text) = canonical.to_str() {
            if let Some(network) = text.strip_prefix(r"\\?\UNC\") {
                return Ok(PathBuf::from(format!(r"\\{network}")));
            }
            if let Some(disk) = text.strip_prefix(r"\\?\")
                && disk.as_bytes().get(1) == Some(&b':')
            {
                return Ok(PathBuf::from(disk));
            }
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
        assert_eq!(app.settings().root(), root.join("options"));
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
        let expected_state = root.join("workspace").join(project.id().to_string());
        assert_eq!(project.state_dir(), expected_state.as_path());
        assert_eq!(project.settings().root(), expected_state.join("options"));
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
    fn project_domain_services_live_in_container_and_overrides_apply() {
        let root = temp_root("container");
        let app = Application::new(&root);
        let project = app.open_project("keyide");
        assert!(project.services().contains_local::<VfsService>());
        assert!(project.services().contains_local::<DocumentService>());
        assert!(
            project
                .services()
                .contains_local::<crate::language::psi::PsiService>()
        );
        assert!(project.services().contains_local::<ProjectModel>());
        assert!(project.services().contains_local::<ExternalSystemService>());
        assert!(project.services().contains_local::<BuildService>());
        assert!(project.services().contains_local::<IndexService>());
        assert!(project.services().contains_local::<SearchService>());
        assert!(
            project
                .services()
                .contains_local::<crate::local_history::LocalHistoryService>()
        );
        assert!(
            project
                .services()
                .contains_local::<crate::diff::DiffService>()
        );
        assert!(project.services().contains_local::<RunManager>());

        let memory =
            crate::vfs::MemoryFileSystem::new().with_file("override.txt", "from-memory-vfs");
        let replacement =
            VfsService::with_file_system(project.message_bus().clone(), Rc::new(memory));
        project.services().register(replacement);
        assert_eq!(
            project
                .vfs()
                .read_text(Path::new("override.txt"))
                .expect("覆盖后的 VFS 应被 Project::vfs 解析到"),
            "from-memory-vfs"
        );
        std::fs::remove_dir_all(&root).ok();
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
            config.join("workspace").join(first.id().to_string())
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
            project.tasks().spawn(
                &crate::test_support::gpui_runtime::runtime(cx),
                "工程长任务",
                |cancel, _| async move {
                    cancel.wait().await;
                    Err::<(), TaskError>(TaskError::Cancelled)
                },
            )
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
            project.tasks().spawn(
                &crate::test_support::gpui_runtime::runtime(cx),
                "迟到任务",
                |_, _| async { Ok::<(), TaskError>(()) },
            )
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
        // 普通设置目录不应出现秘密。
        let settings_root = app.settings().root();
        if settings_root.exists() {
            for entry in std::fs::read_dir(settings_root).expect("读设置目录") {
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
