//! 平台工程模型（P4 / INF-P1.2）：Module / 内容根 / 源码根 / 依赖 / Library / SDK。
//!
//! `ProjectModel` 是 Project 级服务：持有当前 `WorkspaceModel`（导入快照 + 来源/编译数据库/
//! 工具链注册表），`replace`/`edit`/`clear` 递增 revision、落盘到工程设置 `project.model`
//! 并在 `PROJECT_MODEL_CHANGED` Topic 与事件流广播；外部构建系统经
//! `external_system` 产出 `ProjectModelSnapshot` 后写入这里，Project View / Index / 语言运行时消费。

mod facets;
mod index;
mod types;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::Path;

use futures::StreamExt as _;
use futures::channel::mpsc;

use crate::bus::{MessageBus, Topic};
use crate::settings::{SettingKey, SettingScope, SettingsError, SettingsService};

pub use facets::{
    PROJECT_FACET_EP, ProjectFacet, ProjectFacetChange, ProjectFacetContribution,
    ProjectFacetDetector, ProjectFacetEventStream, ProjectFacets, contribute, detect, detectors,
    watched_marker_names,
};
pub use index::{FileLocation, ProjectFileIndex};
pub use types::{
    BuildTarget, ContentRoot, DependencyScope, Library, Module, ModuleKind, OrderEntry,
    ProjectModelError, ProjectModelSnapshot, Sdk, SourceRoot, SourceRootKind, Toolchain,
    ToolchainRegistry, WorkspaceModel,
};

pub const WORKSPACE_MODEL_KEY: &str = "project.model";

/// 工作区模型持久化 setting（工程作用域）。
pub fn workspace_model_key() -> SettingKey<WorkspaceModel> {
    SettingKey::new(
        WORKSPACE_MODEL_KEY,
        "core",
        SettingScope::Project,
        WorkspaceModel::default(),
    )
    .with_validator(|workspace| {
        let mut module_ids = std::collections::HashSet::new();
        for module in &workspace.snapshot.modules {
            if module.id.trim().is_empty() || module.name.trim().is_empty() {
                return Err("工程模块 id 与名称不能为空".to_string());
            }
            if !module_ids.insert(module.id.as_str()) {
                return Err(format!("工程模块 id 重复: {}", module.id));
            }
        }
        let mut library_ids = std::collections::HashSet::new();
        for library in &workspace.snapshot.libraries {
            if library.id.trim().is_empty() || library.name.trim().is_empty() {
                return Err("工程库 id 与名称不能为空".to_string());
            }
            if !library_ids.insert(library.id.as_str()) {
                return Err(format!("工程库 id 重复: {}", library.id));
            }
        }
        let mut toolchain_ids = std::collections::HashSet::new();
        for toolchain in &workspace.toolchains.toolchains {
            if toolchain.id.trim().is_empty() || toolchain.name.trim().is_empty() {
                return Err("工具链 id 与名称不能为空".to_string());
            }
            if !toolchain_ids.insert(toolchain.id.as_str()) {
                return Err(format!("工具链 id 重复: {}", toolchain.id));
            }
        }
        if let Some(active) = &workspace.toolchains.active
            && !toolchain_ids.contains(active.as_str())
        {
            return Err(format!("活动工具链不存在: {active}"));
        }
        Ok(())
    })
}

/// 工程模型变更事件（`PROJECT_MODEL_CHANGED` 的载荷）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectModelChange {
    pub revision: u64,
    pub modules: usize,
    pub cleared: bool,
}

pub const PROJECT_MODEL_CHANGED: Topic<ProjectModelChange> = Topic::new("project-model.changed");

/// 工程模型异步事件流（产品 Tree/运行时消费，不依赖宿主 UI 类型）。
pub struct ProjectModelEventStream {
    receiver: mpsc::UnboundedReceiver<ProjectModelChange>,
}

impl ProjectModelEventStream {
    pub async fn next(&mut self) -> Option<ProjectModelChange> {
        self.receiver.next().await
    }
}

struct ModelState {
    workspace: WorkspaceModel,
    revision: u64,
    streams: Vec<mpsc::UnboundedSender<ProjectModelChange>>,
}

/// Project 级工程模型服务（主线程 `RefCell`，工作副本用不可变快照）。
pub struct ProjectModel {
    state: RefCell<ModelState>,
    bus: MessageBus,
    settings: Option<SettingsService>,
}

impl ProjectModel {
    pub fn new(bus: MessageBus) -> Self {
        Self {
            state: RefCell::new(ModelState {
                workspace: WorkspaceModel::default(),
                revision: 0,
                streams: Vec::new(),
            }),
            bus,
            settings: None,
        }
    }

    /// 带工程设置持久化的模型服务：启动时读取 `project.model`，后续编辑自动落盘。
    pub fn with_persistence(bus: MessageBus, settings: SettingsService) -> Self {
        let service = Self {
            state: RefCell::new(ModelState {
                workspace: WorkspaceModel::default(),
                revision: 0,
                streams: Vec::new(),
            }),
            bus,
            settings: Some(settings),
        };
        if let Ok(mut workspace) = service.load_workspace() {
            workspace.prune_selected_target();
            service.state.borrow_mut().workspace = workspace;
        }
        service
    }

    fn ensure_settings(&self) -> Result<(), SettingsError> {
        let Some(settings) = &self.settings else {
            return Ok(());
        };
        if !settings.is_registered(WORKSPACE_MODEL_KEY) {
            settings.register(&workspace_model_key())?;
        }
        Ok(())
    }

    fn load_workspace(&self) -> Result<WorkspaceModel, SettingsError> {
        self.ensure_settings()?;
        let Some(settings) = &self.settings else {
            return Ok(WorkspaceModel::default());
        };
        settings.get(&workspace_model_key())
    }

    fn persist(&self, workspace: &WorkspaceModel) {
        if self.settings.is_none() {
            return;
        }
        if let Err(error) = self.ensure_settings() {
            let _ = error;
            return;
        }
        if let Some(settings) = &self.settings {
            let _ = settings.set(&workspace_model_key(), workspace.clone());
        }
    }

    pub fn workspace(&self) -> WorkspaceModel {
        self.state.borrow().workspace.clone()
    }

    /// 重新从工程设置读取模型（外部修改/诊断同步入口）。
    pub fn reload(&self) -> Result<WorkspaceModel, SettingsError> {
        let workspace = self.load_workspace()?;
        self.replace_workspace_inner(workspace, false);
        Ok(self.workspace())
    }

    pub fn snapshot(&self) -> ProjectModelSnapshot {
        self.state.borrow().workspace.snapshot.clone()
    }

    pub fn revision(&self) -> u64 {
        self.state.borrow().revision
    }

    pub fn is_empty(&self) -> bool {
        self.state.borrow().workspace.is_empty()
    }

    /// 当前选中的构建目标 id（`None` 表示全部目标）。
    pub fn selected_target(&self) -> Option<String> {
        self.state.borrow().workspace.selected_target.clone()
    }

    /// 选择构建目标并持久化；选择变化属于元数据更新，不递增模型 revision/不触发索引失效。
    pub fn set_selected_target(&self, target: Option<String>) -> Result<(), ProjectModelError> {
        if let Some(id) = &target
            && self.state.borrow().workspace.snapshot.module(id).is_none()
        {
            return Err(ProjectModelError::ModuleNotFound(id.clone()));
        }
        let workspace = {
            let mut state = self.state.borrow_mut();
            if state.workspace.selected_target == target {
                return Ok(());
            }
            state.workspace.selected_target = target;
            state.workspace.clone()
        };
        self.persist(&workspace);
        Ok(())
    }

    pub fn targets(&self) -> Vec<BuildTarget> {
        self.state.borrow().workspace.snapshot.targets()
    }

    pub fn file_index(&self) -> ProjectFileIndex {
        ProjectFileIndex::build(&self.state.borrow().workspace.snapshot)
    }

    pub fn locate(&self, path: &Path) -> Option<FileLocation> {
        self.file_index().locate(path)
    }

    /// 订阅模型变更事件（产品 Tree 等消费）。
    pub fn event_stream(&self) -> ProjectModelEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.state.borrow_mut().streams.push(sender);
        ProjectModelEventStream { receiver }
    }

    /// 用导入结果替换整个工程模型，并广播变更。
    pub fn replace(&self, snapshot: ProjectModelSnapshot) -> u64 {
        self.replace_workspace(WorkspaceModel::new(snapshot))
    }

    /// 替换完整工作区模型（保留来源/编译数据库/工具链等元数据），落盘并广播。
    pub fn replace_workspace(&self, workspace: WorkspaceModel) -> u64 {
        self.replace_workspace_inner(workspace, false)
    }

    fn replace_workspace_inner(&self, mut workspace: WorkspaceModel, cleared: bool) -> u64 {
        workspace.prune_selected_target();
        let revision = {
            let mut state = self.state.borrow_mut();
            state.revision += 1;
            state.workspace = workspace.clone();
            state.revision
        };
        self.persist(&workspace);
        self.publish(revision, cleared);
        revision
    }

    /// 清空模型（工程切换/导入失败降级），落盘并广播变更。
    pub fn clear(&self) -> u64 {
        self.replace_workspace_inner(WorkspaceModel::default(), true)
    }

    /// 原子编辑工作区模型：校验失败不改变状态/不落盘，成功后落盘并广播。
    pub fn edit<F>(&self, edit: F) -> Result<u64, ProjectModelError>
    where
        F: FnOnce(&mut WorkspaceModel) -> Result<(), ProjectModelError>,
    {
        let mut workspace = self.workspace();
        edit(&mut workspace)?;
        Ok(self.replace_workspace(workspace))
    }

    pub fn add_module(&self, module: Module) -> Result<u64, ProjectModelError> {
        self.edit(move |workspace| workspace.add_module(module))
    }

    pub fn update_module(&self, module: Module) -> Result<u64, ProjectModelError> {
        self.edit(move |workspace| workspace.update_module(module))
    }

    pub fn remove_module(&self, id: &str) -> Result<u64, ProjectModelError> {
        let id = id.to_string();
        self.edit(move |workspace| workspace.remove_module(&id).map(|_| ()))
    }

    pub fn add_content_root(
        &self,
        module_id: &str,
        content_root: ContentRoot,
    ) -> Result<u64, ProjectModelError> {
        let module_id = module_id.to_string();
        self.edit(move |workspace| workspace.add_content_root(&module_id, content_root))
    }

    pub fn add_source_root(
        &self,
        module_id: &str,
        content_root: &Path,
        source_root: SourceRoot,
    ) -> Result<u64, ProjectModelError> {
        let module_id = module_id.to_string();
        let content_root = content_root.to_path_buf();
        self.edit(move |workspace| {
            workspace.add_source_root(&module_id, &content_root, source_root)
        })
    }

    pub fn remove_source_root(
        &self,
        module_id: &str,
        content_root: &Path,
        source_root: &Path,
    ) -> Result<u64, ProjectModelError> {
        let module_id = module_id.to_string();
        let content_root = content_root.to_path_buf();
        let source_root = source_root.to_path_buf();
        self.edit(move |workspace| {
            workspace
                .remove_source_root(&module_id, &content_root, &source_root)
                .map(|_| ())
        })
    }

    pub fn set_excluded(
        &self,
        module_id: &str,
        content_root: &Path,
        excluded: Vec<std::path::PathBuf>,
    ) -> Result<u64, ProjectModelError> {
        let module_id = module_id.to_string();
        let content_root = content_root.to_path_buf();
        self.edit(move |workspace| workspace.set_excluded(&module_id, &content_root, excluded))
    }

    pub fn add_library(&self, library: Library) -> Result<u64, ProjectModelError> {
        self.edit(move |workspace| workspace.add_library(library))
    }

    pub fn remove_library(&self, id: &str) -> Result<u64, ProjectModelError> {
        let id = id.to_string();
        self.edit(move |workspace| {
            if workspace.remove_library(&id) {
                Ok(())
            } else {
                Err(ProjectModelError::Invalid(format!("未知库 `{id}`")))
            }
        })
    }

    pub fn set_sdk(&self, sdk: Option<Sdk>) -> Result<u64, ProjectModelError> {
        self.edit(move |workspace| {
            workspace.set_sdk(sdk);
            Ok(())
        })
    }

    pub fn register_toolchain(&self, toolchain: Toolchain) -> Result<u64, ProjectModelError> {
        self.edit(move |workspace| workspace.register_toolchain(toolchain))
    }

    pub fn upsert_toolchain(&self, toolchain: Toolchain) -> u64 {
        self.edit(move |workspace| {
            workspace.upsert_toolchain(toolchain);
            Ok(())
        })
        .expect("upsert toolchain 不会失败")
    }

    pub fn set_active_toolchain(&self, id: Option<&str>) -> Result<u64, ProjectModelError> {
        let id = id.map(str::to_string);
        self.edit(move |workspace| workspace.set_active_toolchain(id.as_deref()))
    }

    fn publish(&self, revision: u64, cleared: bool) {
        let (modules, streams) = {
            let state = self.state.borrow();
            (
                state.workspace.snapshot.modules.len(),
                state.streams.clone(),
            )
        };
        let change = ProjectModelChange {
            revision,
            modules,
            cleared,
        };
        self.bus.publish(&PROJECT_MODEL_CHANGED, &change);
        for stream in streams {
            let _ = stream.unbounded_send(change.clone());
        }
    }
}

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let model =
        ProjectModel::with_persistence(context.bus.clone(), context.settings_service.clone());
    context.services.register(model);
    context
        .services
        .register(ProjectFacets::new(context.application, context.root));
}
