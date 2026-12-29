//! 平台装配器（PLG-0）：把应用级默认服务安装与工程级服务构建从
//! `application.rs` 中拆分出来，让 `Application` 只保留生命周期、容器、总线、
//! 设置、任务运行时与扩展注册等内核职责。
//!
//! 宿主（GPUI/测试）在创建应用时注入中性 [`Runtime`]；安装器只注册平台默认服务，
//! 工程服务构建器负责一个工程作用域内各基础设施服务的创建、注册与释放挂钩。
//! 各领域服务的构造与释放细节由所属模块的 `install_application_services` /
//! `install_project_services` 自行提供，`Application` / `Project` 只保存内核字段。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::{Application, OPTIONS_DIR, ProjectId, ProjectInner, project_data_dir};
use crate::bus::MessageBus;
use crate::contribution::ContributionPipeline;
use crate::disposer::Disposer;
use crate::readiness::ReadinessTracker;
use crate::runtime::Runtime;
use crate::services::ServiceContainer;
use crate::settings::{SettingScope, SettingsService, SettingsStore};
use crate::tasks::{TaskGroupOptions, TaskService};

/// 工程服务安装上下文：按模块 install_project_services 共享的只读装配句柄。
///
/// 只暴露工程作用域已有的内核状态与父级 Application；领域服务统一经
/// [`Self::require`] 从当前工程 `ServiceContainer` 解析，避免在 `ProjectInner`
/// 里复制字段或形成模块间构造顺序耦合。
pub(crate) struct ProjectInstallContext<'a> {
    pub(crate) application: &'a Application,
    pub(crate) name: &'a str,
    pub(crate) root: Option<&'a Path>,
    pub(crate) id: ProjectId,
    pub(crate) services: &'a Rc<ServiceContainer>,
    pub(crate) bus: &'a MessageBus,
    pub(crate) settings_service: &'a SettingsService,
    pub(crate) tasks: &'a TaskService,
    pub(crate) readiness: &'a ReadinessTracker,
    pub(crate) disposer: &'a Rc<Disposer>,
    disposers: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl ProjectInstallContext<'_> {
    pub(crate) fn data_dir(&self, category: &str) -> PathBuf {
        project_data_dir(self.application.config_dir(), category, self.id)
    }

    /// 登记工程服务释放钩子；安装器按调用顺序收集，构建器统一按原 LIFO 语义落盘。
    pub(crate) fn on_dispose(&self, dispose: impl FnOnce() + 'static) {
        self.disposers.borrow_mut().push(Box::new(dispose));
    }

    /// 以相反顺序注册收集到的释放钩子，保持工程 Disposer 的 LIFO 执行顺序与
    /// 原先集中装配时一致（任务组最后注册，因此最先取消；随后 PSI、索引）。
    fn flush_disposers(&self) {
        let disposes: Vec<Box<dyn FnOnce()>> = self.disposers.borrow_mut().drain(..).collect();
        for dispose in disposes.into_iter().rev() {
            self.disposer.register(dispose);
        }
    }

    /// 从当前工程服务容器解析已安装的领域服务；缺失即装配顺序/接线错误。
    pub(crate) fn require<T: 'static>(&self) -> Rc<T> {
        self.services
            .get::<T>()
            .unwrap_or_else(|| panic!("{} 尚未在工程服务容器中注册", std::any::type_name::<T>()))
    }

    /// 克隆应用级注册表快照（文件类型/语言/扫描策略等构造工程服务所需）。
    pub(crate) fn app_service<T: Clone + Default + 'static>(&self) -> T {
        self.application
            .services()
            .get::<T>()
            .map(|service| (*service).clone())
            .unwrap_or_default()
    }
}

/// 平台默认应用服务安装器：Application 核心构造完成后一次性安装。
pub struct PlatformServices;

impl PlatformServices {
    /// 安装平台默认应用服务，并记录宿主注入的中性运行时（可为 `None`，
    /// 例如只构造工程作用域、不调度异步任务的平台单测）。
    pub fn install(application: &Application, runtime: Option<Runtime>) {
        *application.inner.runtime.borrow_mut() = runtime;
        let pipeline = ContributionPipeline::new();
        crate::commands::install_contribution_sink(&pipeline);
        crate::ui::action::install_contribution_sink(&pipeline);
        crate::settings_contribution::install_contribution_sink(&pipeline);
        crate::language::registry::install_contribution_sink(&pipeline);
        crate::file_types::install_contribution_sink(&pipeline);
        crate::language::syntax::install_contribution_sink(&pipeline);
        crate::language::psi::install_contribution_sink(&pipeline);
        crate::debugger::install_contribution_sink(&pipeline);
        application.services().register(pipeline);
        crate::language::syntax::install_application_services(application);
        crate::language::psi::install_application_services(application);
        crate::language::registry::install_application_services(application);
        crate::file_types::install_application_services(application);
        crate::diff::external::install_application_services(application);
        crate::scan_policy::install_application_services(application);
        crate::project_trust::install_application_services(application);
        crate::notifications::install_application_services(application);
        crate::logging::install_application_services(application);
        crate::keymap::install_application_services(application);
        crate::i18n::install_application_services(application);
        crate::dialogs::install_application_services(application);
        crate::window_sessions::install_application_services(application);
        crate::extension_host::install_application_services(application);
        crate::telemetry::install_application_services(application);
        crate::updater::install_application_services(application);
    }
}

/// 工程作用域服务构建器：`Application::open_project_inner` 只负责工程身份、
/// 生命周期与事件登记，服务创建/注册/释放挂钩全部由各模块安装器编排。
pub(super) struct ProjectServicesBuilder {
    application: Application,
    id: ProjectId,
    name: String,
    root: Option<PathBuf>,
    state_dir: PathBuf,
    disposer: Rc<Disposer>,
}

impl ProjectServicesBuilder {
    pub(super) fn new(
        application: Application,
        id: ProjectId,
        name: String,
        root: Option<PathBuf>,
        state_dir: PathBuf,
        disposer: Rc<Disposer>,
    ) -> Self {
        Self {
            application,
            id,
            name,
            root,
            state_dir,
            disposer,
        }
    }

    pub(super) fn build(self) -> ProjectInner {
        let Self {
            application,
            id,
            name,
            root,
            state_dir,
            disposer,
        } = self;
        let services = Rc::new(ServiceContainer::new_child(
            Rc::clone(&application.inner.services),
            Rc::clone(&disposer),
        ));
        services.register(crate::project_trust::ProjectTrust::new(
            &application,
            root.as_deref(),
        ));
        let settings = SettingsStore::new(state_dir.join(OPTIONS_DIR));
        let bus = MessageBus::new();
        let extensions = Rc::new(application.inner.extensions.fork_project());
        let settings_service = application
            .inner
            .settings_service
            .child_with_store(SettingScope::Project, settings.clone());
        let readiness = ReadinessTracker::new();
        let application_tasks = (*application.tasks()).clone();
        let task_group = application_tasks.create_group("project", TaskGroupOptions::default());
        let tasks = task_group.service();
        let group_for_dispose = task_group.clone();

        {
            let context = ProjectInstallContext {
                application: &application,
                name: &name,
                root: root.as_deref(),
                id,
                services: &services,
                bus: &bus,
                settings_service: &settings_service,
                tasks: &tasks,
                readiness: &readiness,
                disposer: &disposer,
                disposers: RefCell::new(Vec::new()),
            };
            crate::vfs::install_project_services(&context);
            crate::document::install_project_services(&context);
            crate::project_model::install_project_services(&context);
            crate::external_system::install_project_services(&context);
            crate::language::psi::install_project_services(&context);
            crate::index::install_project_services(&context);
            crate::search::install_project_services(&context);
            crate::local_history::install_project_services(&context);
            crate::diff::install_project_services(&context);
            crate::execution::install_project_services(&context);
            context.flush_disposers();
        }
        disposer.register(move || {
            group_for_dispose.dispose();
        });

        ProjectInner {
            id,
            state_dir,
            application,
            name,
            root,
            disposer,
            services,
            bus,
            settings,
            settings_service,
            readiness,
            tasks,
            task_group,
            extensions,
            plugin_report: std::cell::RefCell::new(None),
            plugin_scopes: Default::default(),
        }
    }
}
