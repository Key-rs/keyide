//! 平台装配器（PLG-0）：把应用级默认服务安装与工程级服务构建从
//! `application.rs` 中拆分出来，让 `Application` 只保留生命周期、容器、总线、
//! 设置、任务运行时与扩展注册等内核职责。
//!
//! 宿主（GPUI/测试）在创建应用时注入中性 [`Runtime`]；安装器只注册平台默认服务，
//! 工程服务构建器负责一个工程作用域内各基础设施服务的创建、注册与释放挂钩。

use std::path::PathBuf;
use std::rc::Rc;

use super::{Application, ProjectId, ProjectInner};
use crate::contribution::ContributionPipeline;
use crate::dialogs::DialogService;
use crate::disposer::Disposer;
use crate::document::DocumentService;
use crate::execution::RunManager;
use crate::extension_host::ExtensionHostService;
use crate::external_system::{BuildService, ExternalSystemService};
use crate::file_types::FileTypeRegistry;
use crate::i18n::I18nService;
use crate::index::{IndexPathTypes, IndexService};
use crate::keymap::KeymapService;
use crate::language::LanguageRegistry;
use crate::language::psi::{PsiProviderRegistry, PsiService};
use crate::logging::LogService;
use crate::notifications::NotificationService;
use crate::project_model::ProjectModel;
use crate::readiness::ReadinessTracker;
use crate::runtime::Runtime;
use crate::scan_policy::WorkspaceScanPolicy;
use crate::search::SearchService;
use crate::services::ServiceContainer;
use crate::settings::{SettingScope, SettingsStore};
use crate::tasks::TaskGroupOptions;
use crate::vfs::VfsService;
use crate::window_sessions::WindowSessionService;

/// 平台默认应用服务安装器：Application 核心构造完成后一次性安装。
pub struct PlatformServices;

impl PlatformServices {
    /// 安装平台默认应用服务，并记录宿主注入的中性运行时（可为 `None`，
    /// 例如只构造工程作用域、不调度异步任务的平台单测）。
    pub fn install(application: &Application, runtime: Option<Runtime>) {
        *application.inner.runtime.borrow_mut() = runtime;
        let config_dir = application.config_dir();
        let services = &application.inner.services;
        services.register(crate::language::SyntaxRegistry::new());
        services.register(PsiProviderRegistry::new());
        let pipeline = ContributionPipeline::new();
        crate::commands::install_contribution_sink(&pipeline);
        crate::ui::action::install_contribution_sink(&pipeline);
        crate::settings::contribution::install_contribution_sink(&pipeline);
        crate::language::registry::install_contribution_sink(&pipeline);
        crate::file_types::install_contribution_sink(&pipeline);
        crate::language::syntax::install_contribution_sink(&pipeline);
        crate::language::psi::install_contribution_sink(&pipeline);
        crate::debugger::install_contribution_sink(&pipeline);
        services.register(pipeline);
        services.register(LanguageRegistry::new());
        services.register(FileTypeRegistry::new());
        services.register(WorkspaceScanPolicy::new());
        services.register(NotificationService::new());
        services.register(LogService::new());
        services.register(KeymapService::new());
        services.register(I18nService::new());
        services.register(DialogService::new());
        services.register_rc(Rc::new(WindowSessionService::new(config_dir)));
        services.register(ExtensionHostService::with_state_path(
            config_dir.join(crate::extension_host::EXTENSIONS_STATE_FILE),
        ));
        services.register(crate::telemetry::TelemetryService::new());
        services.register(crate::updater::UpdaterService::with_feed_path(
            config_dir.join(crate::updater::UPDATES_FEED_FILE),
        ));
    }
}

/// 工程作用域服务构建器：`Application::open_project_inner` 只负责工程身份、
/// 生命周期与事件登记，服务创建/注册/释放挂钩全部由本构建器编排。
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
        let settings = SettingsStore::new(state_dir.join("settings"));
        let bus = crate::bus::MessageBus::new();
        let file_types = application
            .inner
            .services
            .get::<FileTypeRegistry>()
            .map(|registry| (*registry).clone())
            .unwrap_or_default();
        let languages = application
            .inner
            .services
            .get::<LanguageRegistry>()
            .map(|registry| (*registry).clone())
            .unwrap_or_default();
        let scan_policy = application
            .inner
            .services
            .get::<WorkspaceScanPolicy>()
            .map(|policy| (*policy).clone())
            .unwrap_or_default();
        let vfs = VfsService::with_file_types(bus.clone(), file_types.clone());
        let documents = DocumentService::new(vfs.clone());
        services.register(documents.clone());
        let extensions = Rc::new(application.inner.extensions.fork_project());
        let settings_service = application
            .inner
            .settings_service
            .child_with_store(SettingScope::Project, settings.clone());
        let model = services.register(ProjectModel::with_persistence(
            bus.clone(),
            settings_service.clone(),
        ));
        let readiness = ReadinessTracker::new();
        let application_tasks = (*application.tasks()).clone();
        let task_group = application_tasks.create_group("project", TaskGroupOptions::default());
        let tasks = task_group.service();
        let external_sync = ExternalSystemService::new(
            application.clone(),
            root.clone(),
            tasks.clone(),
            readiness.clone(),
            Rc::clone(&model),
            bus.clone(),
        );
        services.register(external_sync.clone());
        let build_service = BuildService::new(
            application.clone(),
            root.clone(),
            tasks.clone(),
            readiness.clone(),
            Rc::clone(&model),
            bus.clone(),
        );
        services.register(build_service.clone());
        let psi = PsiService::new(application.psi_registry());
        services.register(psi.clone());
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
        .with_syntax_registry(application.syntax_registry())
        .with_psi(psi.clone())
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
        let mut diff_sources = crate::diff::content_sources(&application);
        diff_sources.push(local_history.content_source());
        let diff_service = crate::diff::DiffService::from_sources(diff_sources);
        services.register(diff_service);
        let run_manager = RunManager::new(
            application.clone(),
            root.clone(),
            name.clone(),
            settings_service.clone(),
        );
        services.register(run_manager.clone());
        let index_for_dispose = index.clone();
        disposer.register(move || index_for_dispose.dispose());
        let psi_for_dispose = psi.clone();
        disposer.register(move || {
            psi_for_dispose.clear();
        });
        let group_for_dispose = task_group.clone();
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
            vfs,
            documents,
            psi,
            index,
            search,
            run_manager,
            external_sync,
            build_service,
            tasks,
            task_group,
            extensions,
            plugin_report: std::cell::RefCell::new(None),
            plugin_scopes: Default::default(),
        }
    }
}
