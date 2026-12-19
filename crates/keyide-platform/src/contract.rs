//! 平台稳定插件契约出口（PLG-0）：汇总稳定 ID/描述符、扩展点、版本、中性运行时与
//! 窄服务能力 trait。
//!
//! 本模块不依赖 GPUI，也不依赖具体产品/语言/生态实现；后续可评估物理拆为独立 crate。
//! 旧导入路径继续可用，新插件代码优先通过 `keyide_platform::contract` 引用稳定接口。

use std::path::Path;

use serde_json::Value;

pub use crate::contribution::{
    ContributionBatch, ContributionError, ContributionKind, ContributionOwner,
    ContributionPipeline, ContributionReceipt, ContributionSink, SettingContribution,
    SettingValueKind, SyntaxContribution,
};
pub use crate::extensions::{ExtensionArea, ExtensionEntry, ExtensionPoint};
pub use crate::file_types::FileTypeId;
pub use crate::language::{
    MAX_PSI_INJECTIONS, PsiByteRange, PsiContribution, PsiDiagnostic, PsiDocument, PsiElementRef,
    PsiError, PsiFile, PsiFileView, PsiFileViewProvider, PsiInjectedFile, PsiInjectionProvider,
    PsiInjectionRegion, PsiLanguageProvider, PsiLocalDefinition, PsiLocalReference, PsiNode,
    PsiNodeId, PsiParseInput, PsiParseOutcome, PsiProviderRegistry, PsiReferenceMatch,
    PsiReferenceProvider, PsiRenamePlan, PsiRenameProvider, PsiResolveProvider, PsiResolveResult,
    PsiScope, PsiSemanticRequest, PsiService, PsiSeverity, PsiStampSnapshot, PsiStamps, PsiStub,
    PsiStubIndex, PsiStubProvider, PsiStubRef, PsiStubTree, PsiSymbol, PsiSymbolProvider,
    PsiTarget, PsiTextEdit,
};
pub use crate::plugin::{
    CatalogDependency, CatalogDescriptor, CatalogResolution, Plugin, PluginCatalog, PluginContext,
    PluginDescriptor, PluginId, PluginOrigin, PluginScope,
};
pub use crate::runtime::{
    BoxFuture, LocalBoxFuture, Runtime, RuntimeContext, RuntimeExecutor, RuntimeTask,
};
pub use crate::version::{Version, VersionRange};

/// 进程启动能力使用的协议 DTO 与错误。
pub use crate::execution::{ProcessConfig, ProcessError, ProcessLaunch, ProcessService};
/// 运行时插件贡献的声明式 DTO（v1/v2 兼容形状；PLG-1 起并入统一贡献流水线）。
pub use crate::extension_host::{
    ActivationRule, HostCommandContribution, HostContributions, HostDebugAdapterContribution,
    HostFileTypeContribution, HostLanguageContribution, HostSettingContribution,
};
/// 外部系统/运行时插件权限与描述符的公共形状。
pub use crate::extension_host::{
    PermissionConstraints, RuntimePermission, RuntimePermissionGrant, RuntimePluginDescriptor,
};
pub use crate::language::{LanguageDescriptor, LanguageRegistry, SyntaxLanguage, SyntaxRegistry};

use crate::application::{Application, Project};
use crate::bus::{MessageBus, Topic};
use crate::settings::{SettingScope, SettingsError, SettingsService};
use crate::tasks::TaskService;
use crate::vfs::{FileMetadata, VfsEntry, VfsError, VirtualFileSystem};

/// 任务运行时能力：插件/服务通过窄接口取得中性任务服务与宿主运行时，
/// 不接触 GPUI `App`/执行器类型。
pub trait TaskRuntime {
    /// 作用域绑定的任务服务（Project 绑定工程任务组，Application 绑定应用任务服务）。
    fn task_service(&self) -> TaskService;
    /// 宿主注入的中性运行时；未注入时为 `None`。
    fn runtime(&self) -> Option<Runtime>;
}

impl TaskRuntime for Application {
    fn task_service(&self) -> TaskService {
        (*Application::tasks(self)).clone()
    }

    fn runtime(&self) -> Option<Runtime> {
        Application::runtime(self)
    }
}

impl TaskRuntime for Project {
    fn task_service(&self) -> TaskService {
        Project::tasks(self)
    }

    fn runtime(&self) -> Option<Runtime> {
        self.application().runtime()
    }
}

/// 进程启动能力：把配置交给中性运行时启动进程并返回句柄/事件流/原始管道。
pub trait ProcessLauncher {
    fn launch(
        &self,
        runtime: &Runtime,
        config: &ProcessConfig,
    ) -> Result<ProcessLaunch, ProcessError>;
}

impl ProcessLauncher for ProcessService {
    fn launch(
        &self,
        runtime: &Runtime,
        config: &ProcessConfig,
    ) -> Result<ProcessLaunch, ProcessError> {
        ProcessService::spawn(self, runtime, config)
    }
}

/// 文件系统能力：插件只依赖读写/元数据窄接口，不直接绑定 `VfsService` 或本机路径实现。
pub trait FileSystem {
    fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError>;
    fn read_text(&self, path: &Path) -> Result<String, VfsError>;
    fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError>;
    fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError>;
    fn is_dir(&self, path: &Path) -> bool;
    fn is_file(&self, path: &Path) -> bool;
}

impl<T: VirtualFileSystem + ?Sized> FileSystem for T {
    fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        VirtualFileSystem::read_dir(self, dir)
    }

    fn read_text(&self, path: &Path) -> Result<String, VfsError> {
        VirtualFileSystem::read_text(self, path)
    }

    fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        VirtualFileSystem::write_text(self, path, text)
    }

    fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError> {
        VirtualFileSystem::metadata(self, path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        VirtualFileSystem::is_dir(self, path)
    }

    fn is_file(&self, path: &Path) -> bool {
        VirtualFileSystem::is_file(self, path)
    }
}

/// 设置访问能力：面向动态/外部插件的 JSON 读写窄接口（受已注册 schema 校验约束）。
pub trait SettingsAccess {
    fn get_raw(&self, key: &str) -> Result<Value, SettingsError>;
    fn set_raw(&self, key: &str, scope: SettingScope, value: Value) -> Result<(), SettingsError>;
    fn is_registered(&self, key: &str) -> bool;
}

impl SettingsAccess for SettingsService {
    fn get_raw(&self, key: &str) -> Result<Value, SettingsError> {
        SettingsService::get_raw(self, key)
    }

    fn set_raw(&self, key: &str, scope: SettingScope, value: Value) -> Result<(), SettingsError> {
        SettingsService::set_raw(self, key, scope, value)
    }

    fn is_registered(&self, key: &str) -> bool {
        SettingsService::is_registered(self, key)
    }
}

/// 事件发布能力：插件/服务经类型化主题向宿主总线发布事件，不直接持有应用容器。
pub trait EventSink {
    fn emit<T: 'static>(&self, topic: &Topic<T>, event: &T);
}

impl EventSink for MessageBus {
    fn emit<T: 'static>(&self, topic: &Topic<T>, event: &T) {
        MessageBus::publish(self, topic, event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{BoxFuture, LocalBoxFuture};
    use crate::settings::{SettingKey, SettingScope};
    use crate::test_support::TempProject;
    use crate::vfs::LocalFileSystem;

    struct PanicRuntime;

    impl RuntimeExecutor for PanicRuntime {
        fn spawn_background(&self, _future: BoxFuture<'static, ()>) -> RuntimeTask {
            panic!("契约测试桩不应被调度")
        }

        fn spawn_dedicated(
            &self,
            _make: Box<dyn FnOnce() -> LocalBoxFuture<'static, ()> + Send + 'static>,
        ) -> RuntimeTask {
            panic!("契约测试桩不应被调度")
        }

        fn spawn_foreground(&self, _future: LocalBoxFuture<'static, ()>) -> RuntimeTask {
            panic!("契约测试桩不应被调度")
        }

        fn with_foreground_context(&self, _callback: &mut dyn FnMut(&mut RuntimeContext<'_>)) {
            panic!("契约测试桩不应被调度")
        }
    }

    #[test]
    fn contract_types_are_reachable_from_stable_path_and_version_is_shared() {
        let id = PluginId::new("keyide.contract-test");
        let descriptor = PluginDescriptor::new(id.as_str(), "契约测试", "1.2.3");
        assert_eq!(descriptor.id, id);
        let point: ExtensionPoint<u32> =
            ExtensionPoint::new("test.contract.point", ExtensionArea::Application);
        assert_eq!(point.area(), ExtensionArea::Application);
        let range = VersionRange::new(Some(Version::new(1, 0, 0)), Some(Version::new(2, 0, 0)));
        assert!(range.contains(Version::new(1, 2, 3)));
    }

    #[test]
    fn capability_traits_are_implemented_by_real_platform_services() {
        let temp = TempProject::new("contract-capabilities");
        temp.write("file.txt", "contract");
        let (app, project) = temp.open_folder().expect("打开临时工程");

        assert!(app.runtime().is_none());
        assert!(TaskRuntime::runtime(&project).is_none());
        let tasks = TaskRuntime::task_service(&project);
        assert_eq!(tasks.active_count(), 0);
        let app_tasks = TaskRuntime::task_service(&app);
        assert_eq!(app_tasks.active_count(), 0);

        let key = SettingKey::new(
            "contract.capability",
            "test",
            SettingScope::Application,
            false,
        );
        let settings = app.settings_service().clone();
        settings.register(&key).expect("注册设置");
        SettingsAccess::set_raw(
            &settings,
            "contract.capability",
            SettingScope::Application,
            Value::Bool(true),
        )
        .expect("写入设置");
        assert_eq!(
            SettingsAccess::get_raw(&settings, "contract.capability").expect("读取设置"),
            Value::Bool(true)
        );
        assert!(SettingsAccess::is_registered(
            &settings,
            "contract.capability"
        ));

        let file = temp.root().join("file.txt");
        assert_eq!(
            FileSystem::read_text(&LocalFileSystem, &file).expect("读取文件"),
            "contract"
        );
        assert!(FileSystem::is_file(&LocalFileSystem, &file));

        let topic = Topic::<u32>::new("test.contract.event-sink");
        let seen = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen_sub = seen.clone();
        let _subscription = app
            .message_bus()
            .subscribe(&topic, move |value| seen_sub.set(*value));
        EventSink::emit(app.message_bus(), &topic, &7);
        assert_eq!(seen.get(), 7);

        let launcher = ProcessService::new();
        let result = ProcessLauncher::launch(
            &launcher,
            &Runtime::new(PanicRuntime),
            &ProcessConfig::new("keyide-definitely-missing-contract-program"),
        );
        assert!(matches!(result, Err(ProcessError::NotFound { .. })));
    }

    #[test]
    fn application_with_runtime_exposes_injected_runtime_to_task_capability() {
        let temp = TempProject::new("contract-runtime");
        let app = Application::with_runtime(temp.config_dir(), Runtime::new(PanicRuntime));
        assert!(TaskRuntime::runtime(&app).is_some());
        let project = app.open_project("demo");
        assert!(TaskRuntime::runtime(&project).is_some());
    }
}
