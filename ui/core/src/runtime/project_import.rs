//! 产品侧构建导入编排（P4）：工程打开时检测 External System，消费平台同步服务并写回工程模型。
//!
//! 同步状态机/任务/进度/取消/重试/诊断由 `keyide_platform::external_system` 的 Project 服务
//! 承担；本模块只把同步快照映射成 UI 状态，并把成功/失败结果同步给 Project 树与语言运行时。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{App, Context, Entity, Task};
use keyide_platform::application::Project;
use keyide_platform::external_system::{
    self, ImportOptions, SyncDiagnostic, SyncSnapshot, SyncStatus,
};
use keyide_platform::project_model::ProjectModelSnapshot;
use keyide_platform::tasks::ProgressSnapshot;

use crate::runtime::file_tree::FileTreeState;

/// 编译数据库目录消费者：由组合根绑定具体语言运行时。
pub type CompileCommandsHandler = Rc<dyn Fn(Option<PathBuf>, &mut App)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ImportStatus {
    #[default]
    Idle,
    Running {
        system: String,
    },
    Ready {
        system: String,
        warnings: Vec<String>,
    },
    Failed {
        system: String,
        message: String,
    },
    Cancelled {
        system: String,
        message: String,
    },
}

pub struct ProjectImportState {
    artifact_id: String,
    project: Option<Project>,
    tree: Option<Entity<FileTreeState>>,
    compile_commands_handler: Option<CompileCommandsHandler>,
    root: Option<PathBuf>,
    status: ImportStatus,
    model: ProjectModelSnapshot,
    compile_commands: Option<PathBuf>,
    diagnostics: Vec<SyncDiagnostic>,
    generated_dirs: Vec<PathBuf>,
    excluded_dirs: Vec<PathBuf>,
    progress: ProgressSnapshot,
    retryable: bool,
    _sync_task: Option<Task<()>>,
    _model_task: Option<Task<()>>,
}

impl ProjectImportState {
    pub fn new_with_artifact(artifact_id: impl Into<String>, _cx: &mut Context<Self>) -> Self {
        Self {
            artifact_id: artifact_id.into(),
            project: None,
            tree: None,
            compile_commands_handler: None,
            root: None,
            status: ImportStatus::Idle,
            model: ProjectModelSnapshot::default(),
            compile_commands: None,
            diagnostics: Vec::new(),
            generated_dirs: Vec::new(),
            excluded_dirs: Vec::new(),
            progress: ProgressSnapshot::default(),
            retryable: false,
            _sync_task: None,
            _model_task: None,
        }
    }

    /// 绑定同窗口的树与编译数据库目录消费者（模型同步结果写回本窗口实体）。
    pub fn bind_consumers(
        &mut self,
        tree: Entity<FileTreeState>,
        compile_commands_handler: CompileCommandsHandler,
    ) {
        self.tree = Some(tree);
        self.compile_commands_handler = Some(compile_commands_handler);
    }

    fn project(&self, _cx: &App) -> Option<Project> {
        self.project.clone()
    }

    fn tree_consumer(&self, _cx: &App) -> Option<Entity<FileTreeState>> {
        self.tree.clone()
    }

    fn apply_compile_commands_dir(&self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(handler) = &self.compile_commands_handler {
            handler(dir, cx);
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn status(&self) -> &ImportStatus {
        &self.status
    }

    pub fn model(&self) -> &ProjectModelSnapshot {
        &self.model
    }

    pub fn compile_commands(&self) -> Option<&Path> {
        self.compile_commands.as_deref()
    }

    pub fn diagnostics(&self) -> &[SyncDiagnostic] {
        &self.diagnostics
    }

    pub fn generated_dirs(&self) -> &[PathBuf] {
        &self.generated_dirs
    }

    pub fn excluded_dirs(&self) -> &[PathBuf] {
        &self.excluded_dirs
    }

    pub fn progress(&self) -> &ProgressSnapshot {
        &self.progress
    }

    pub fn can_retry(&self) -> bool {
        self.retryable
    }

    /// 工程打开/切换时调用：恢复持久化模型、订阅同步事件，并在检测到外部系统后启动同步。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.root = root;
        self.project = Some(project.clone());
        self.status = ImportStatus::Idle;
        self.model = ProjectModelSnapshot::default();
        self.compile_commands = None;
        self.diagnostics.clear();
        self.generated_dirs.clear();
        self.excluded_dirs.clear();
        self.progress = ProgressSnapshot::default();
        self.retryable = false;
        self._sync_task = None;
        self._model_task = None;

        let workspace = project.model().workspace();
        self.model = workspace.snapshot.clone();
        self.compile_commands = workspace.artifact(&self.artifact_id).map(Path::to_path_buf);
        self.generated_dirs = workspace.generated_dirs.clone();
        self.excluded_dirs = workspace.excluded_dirs.clone();
        self.diagnostics = workspace
            .warnings
            .iter()
            .map(|warning| SyncDiagnostic::warning("workspace.warning", warning.clone()))
            .collect();
        if !self.model.is_empty() || !workspace.toolchains.toolchains.is_empty() {
            self.status = ImportStatus::Ready {
                system: workspace
                    .origin
                    .clone()
                    .unwrap_or_else(|| "已保存模型".to_string()),
                warnings: workspace.warnings.clone(),
            };
        }
        if let Some(tree) = self.tree_consumer(cx) {
            tree.update(cx, |tree, cx| tree.set_workspace_model(&workspace, cx));
        }
        let database_dir = self
            .compile_commands
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        self.apply_compile_commands_dir(database_dir, cx);

        let mut events = project.external_sync().event_stream();
        self._sync_task = Some(cx.spawn(async move |weak, cx| {
            while let Some(snapshot) = events.next().await {
                if weak
                    .update(cx, |state, cx| {
                        state.apply_sync_snapshot(snapshot, cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        let mut model_events = project.model().event_stream();
        self._model_task = Some(cx.spawn(async move |weak, cx| {
            while model_events.next().await.is_some() {
                if weak
                    .update(cx, |state, cx| {
                        let Some(project) = state.project(cx) else {
                            return;
                        };
                        let workspace = project.model().workspace();
                        let has_model = !workspace.is_empty();
                        let origin = workspace.origin.clone();
                        let warnings = workspace.warnings.clone();
                        let compile_commands = workspace
                            .artifact(&state.artifact_id)
                            .map(Path::to_path_buf);
                        state.model = workspace.snapshot;
                        state.compile_commands = compile_commands;
                        state.generated_dirs = workspace.generated_dirs;
                        state.excluded_dirs = workspace.excluded_dirs;
                        match &state.status {
                            ImportStatus::Idle if has_model => {
                                state.diagnostics = warnings
                                    .iter()
                                    .map(|warning| {
                                        SyncDiagnostic::warning(
                                            "workspace.warning",
                                            warning.clone(),
                                        )
                                    })
                                    .collect();
                                state.status = ImportStatus::Ready {
                                    system: origin.unwrap_or_else(|| "已保存模型".to_string()),
                                    warnings,
                                };
                            }
                            ImportStatus::Ready { .. } if !has_model => {
                                state.status = ImportStatus::Idle;
                                state.diagnostics.clear();
                            }
                            _ => {}
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));

        let Some(root) = self.root.clone() else {
            cx.notify();
            return;
        };
        if external_system::detect(project.application(), &root).is_some() {
            self.start_sync(project, cx);
        } else {
            cx.notify();
        }
    }

    /// 用当前工程设置重新导入（新 generation，重新检测外部系统）。
    #[allow(dead_code)]
    pub fn reimport(&mut self, project: &Project, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if external_system::detect(project.application(), &root).is_none() {
            cx.notify();
            return;
        }
        self.start_sync(project, cx);
    }

    /// 重试上次失败/取消的同步（沿用系统与选项，attempt 递增）。
    #[allow(dead_code)]
    pub fn retry(&mut self, project: &Project, cx: &mut Context<Self>) -> Result<(), String> {
        let service = project.external_sync();
        let runtime = project
            .application()
            .runtime()
            .unwrap_or_else(|| crate::runtime::runtime(cx));
        match service.retry(&runtime) {
            Ok(_) => {
                self.apply_sync_snapshot(service.state(), cx);
                cx.notify();
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// 取消进行中的同步；状态先进入 Cancelling，任务取消完成后变为 Cancelled。
    #[allow(dead_code)]
    pub fn cancel(&mut self, project: &Project, cx: &mut Context<Self>) -> bool {
        let service = project.external_sync();
        if service.cancel() {
            self.apply_sync_snapshot(service.state(), cx);
            cx.notify();
            true
        } else {
            false
        }
    }

    /// 保存工程级导入选项并触发重新导入。
    #[allow(dead_code)]
    pub fn update_options(
        &mut self,
        project: &Project,
        options: ImportOptions,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        crate::settings::schema::save_import_options(project, &options)
            .map_err(|err| err.to_string())?;
        self.reimport(project, cx);
        Ok(())
    }

    fn start_sync(&mut self, project: &Project, cx: &mut Context<Self>) {
        let service = project.external_sync();
        let options = load_import_options(project);
        let runtime = project
            .application()
            .runtime()
            .unwrap_or_else(|| crate::runtime::runtime(cx));
        match service.start(&runtime, options) {
            Ok(_) => {
                self.apply_sync_snapshot(service.state(), cx);
                cx.notify();
            }
            Err(error) => {
                let logs = project.application().logs();
                let _ = logs.warn_with_fields(
                    "build.import",
                    "启动外部构建系统同步失败",
                    [("error", error.to_string())],
                );
                cx.notify();
            }
        }
    }

    fn apply_sync_snapshot(&mut self, snapshot: SyncSnapshot, cx: &mut Context<Self>) {
        let system_name = snapshot
            .system_name
            .clone()
            .or_else(|| snapshot.system_id.clone())
            .unwrap_or_else(|| "外部构建系统".to_string());
        self.progress = snapshot.progress.clone();
        self.diagnostics = snapshot.diagnostics.clone();
        self.generated_dirs = snapshot.generated_dirs.clone();
        self.excluded_dirs = snapshot.excluded_dirs.clone();
        self.retryable = matches!(snapshot.status, SyncStatus::Failed | SyncStatus::Cancelled)
            && snapshot.system_id.is_some();

        match snapshot.status {
            SyncStatus::Idle => {
                self.status = ImportStatus::Idle;
            }
            SyncStatus::Running | SyncStatus::Cancelling => {
                self.status = ImportStatus::Running {
                    system: system_name,
                };
                self.model = ProjectModelSnapshot::default();
                self.compile_commands = None;
            }
            SyncStatus::Succeeded => {
                let workspace = self.project(cx).map(|project| project.model().workspace());
                let (model, compile_commands) = match &workspace {
                    Some(workspace) => (
                        workspace.snapshot.clone(),
                        workspace.artifact(&self.artifact_id).map(Path::to_path_buf),
                    ),
                    None => (
                        self.model.clone(),
                        snapshot.artifacts.get(&self.artifact_id).cloned(),
                    ),
                };
                self.model = model.clone();
                self.compile_commands = compile_commands.clone();
                self.status = ImportStatus::Ready {
                    system: system_name,
                    warnings: snapshot.warnings(),
                };
                if let Some(tree) = self.tree_consumer(cx) {
                    if let Some(workspace) = &workspace {
                        tree.update(cx, |tree, cx| tree.set_workspace_model(workspace, cx));
                    } else {
                        tree.update(cx, |tree, cx| tree.set_project_model(model, cx));
                    }
                }
                let database_dir = compile_commands
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf);
                self.apply_compile_commands_dir(database_dir, cx);
            }
            SyncStatus::Failed => {
                let message = snapshot
                    .error
                    .clone()
                    .unwrap_or_else(|| "导入失败".to_string());
                self.model = ProjectModelSnapshot::default();
                self.compile_commands = None;
                self.status = ImportStatus::Failed {
                    system: system_name,
                    message,
                };
                self.clear_model_consumers(cx);
            }
            SyncStatus::Cancelled => {
                let message = snapshot
                    .error
                    .clone()
                    .unwrap_or_else(|| "导入已取消".to_string());
                self.model = ProjectModelSnapshot::default();
                self.compile_commands = None;
                self.status = ImportStatus::Cancelled {
                    system: system_name,
                    message,
                };
                self.clear_model_consumers(cx);
            }
        }
    }

    fn clear_model_consumers(&self, cx: &mut Context<Self>) {
        if let Some(tree) = self.tree_consumer(cx) {
            tree.update(cx, |tree, cx| {
                tree.set_project_model(ProjectModelSnapshot::default(), cx);
            });
        }
        self.apply_compile_commands_dir(None, cx);
    }
}

pub fn load_import_options(project: &Project) -> ImportOptions {
    match crate::settings::schema::load_import_options(project) {
        Ok(options) => options,
        Err(error) => {
            let logs = project.application().logs();
            let _ = logs.warn_with_fields(
                "build.import",
                "读取构建导入选项失败，使用默认值",
                [("error", error.to_string())],
            );
            ImportOptions::default()
        }
    }
}

impl crate::runtime::window_services::WindowService for ProjectImportState {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        ProjectImportState::open_project(self, root, project, cx);
    }
}
