//! 产品侧构建导入编排（P4）：工程打开时检测 External System，消费平台同步服务并写回工程模型。
//!
//! 同步状态机/任务/进度/取消/重试/诊断由 `keyide_platform::external_system` 的 Project 服务
//! 承担；本模块只把同步快照映射成 UI 状态，并把成功/失败结果同步给 Project 树与语言运行时。

use std::path::{Path, PathBuf};

use gpui_kit::{App, Context, Entity, Task};
use keyide_platform::application::Project;
use keyide_platform::external_system::{
    self, ImportOptions, SyncDiagnostic, SyncSnapshot, SyncStatus,
};
use keyide_platform::project_model::ProjectModelSnapshot;
use keyide_platform::tasks::ProgressSnapshot;

/// 工程级导入选项在 Project settings 中的 key。
pub const IMPORT_OPTIONS_KEY: &str = "external.import.options";
/// 产品约定：外部系统经 `ImportResult.artifacts` 贡献的编译数据库产物 key。
pub(crate) const COMPILE_COMMANDS_ARTIFACT_ID: &str = "compile_commands";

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
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    tree: Option<Entity<crate::file_tree::FileTreeState>>,
    language: Option<Entity<crate::language::runtime::LanguageRuntime>>,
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
    pub fn new_with_handle(
        handle: Option<crate::workspace_runtime::WorkspaceHandle>,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            handle,
            tree: None,
            language: None,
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

    /// 绑定同窗口的树/语言运行时消费者（模型同步结果写回本窗口实体）。
    pub fn bind_consumers(
        &mut self,
        tree: Entity<crate::file_tree::FileTreeState>,
        language: Entity<crate::language::runtime::LanguageRuntime>,
    ) {
        self.tree = Some(tree);
        self.language = Some(language);
    }

    fn project(&self, cx: &App) -> Option<Project> {
        self.handle
            .as_ref()
            .map(crate::workspace_runtime::WorkspaceHandle::project)
            .or_else(|| crate::kernel::project(cx).cloned())
    }

    fn tree_consumer(&self, cx: &App) -> Option<Entity<crate::file_tree::FileTreeState>> {
        self.tree
            .clone()
            .or_else(|| crate::workspace_session::tree(cx))
    }

    fn language_consumer(
        &self,
        cx: &App,
    ) -> Option<Entity<crate::language::runtime::LanguageRuntime>> {
        self.language
            .clone()
            .or_else(|| crate::workspace_session::language(cx))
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
        self.compile_commands = workspace
            .artifact(COMPILE_COMMANDS_ARTIFACT_ID)
            .map(Path::to_path_buf);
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
        if let Some(language) = self.language_consumer(cx) {
            let database_dir = self
                .compile_commands
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf);
            language.update(cx, |runtime, cx| {
                runtime.set_compile_commands_dir(database_dir, cx);
            });
        }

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
                            .artifact(COMPILE_COMMANDS_ARTIFACT_ID)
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
            .unwrap_or_else(|| keyide_ui::runtime::runtime(cx));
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
        crate::settings_schema::save_import_options(project, &options)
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
            .unwrap_or_else(|| keyide_ui::runtime::runtime(cx));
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
                        workspace
                            .artifact(COMPILE_COMMANDS_ARTIFACT_ID)
                            .map(Path::to_path_buf),
                    ),
                    None => (
                        self.model.clone(),
                        snapshot
                            .artifacts
                            .get(COMPILE_COMMANDS_ARTIFACT_ID)
                            .cloned(),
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
                if let Some(language) = self.language_consumer(cx) {
                    let database_dir = compile_commands
                        .as_deref()
                        .and_then(Path::parent)
                        .map(Path::to_path_buf);
                    language.update(cx, |runtime, cx| {
                        runtime.set_compile_commands_dir(database_dir, cx);
                    });
                }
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
        if let Some(language) = self.language_consumer(cx) {
            language.update(cx, |runtime, cx| runtime.set_compile_commands_dir(None, cx));
        }
    }
}

pub(crate) fn load_import_options(project: &Project) -> ImportOptions {
    match crate::settings_schema::load_import_options(project) {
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::Application;
    use keyide_platform::SourceRootKind;
    use keyide_platform::external_system::SyncDiagnosticSeverity;
    use keyide_platform::external_system::{
        self, ExternalProjectSystem, ImportError, ImportOptions, ImportRequest, ImportResult,
    };
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::project_model::{
        ContentRoot, Module, ModuleKind, ProjectModel, SourceRoot,
    };
    use keyide_platform::readiness::ReadinessKind;
    use keyide_platform::tasks::CancelToken;

    use super::*;

    struct FakeSystem {
        fail_remaining: AtomicUsize,
        log: Arc<Mutex<Vec<ImportOptions>>>,
    }

    impl ExternalProjectSystem for FakeSystem {
        fn id(&self) -> &'static str {
            "fake-import"
        }

        fn display_name(&self) -> &'static str {
            "Fake Import"
        }

        fn can_import(&self, project_root: &Path) -> bool {
            project_root.join("keyide.fake-import").is_file()
        }

        fn import(
            &self,
            request: &ImportRequest,
            cancel: &CancelToken,
        ) -> Result<ImportResult, ImportError> {
            if cancel.is_cancelled() {
                return Err(ImportError::Cancelled);
            }
            self.log.lock().unwrap().push(request.options.clone());
            if self.fail_remaining.load(Ordering::SeqCst) > 0 {
                self.fail_remaining.fetch_sub(1, Ordering::SeqCst);
                return Err(ImportError::Failed("fake import failed".into()));
            }
            let root = &request.project_root;
            let module = Module::new(
                "fake_target",
                "fake_target",
                ModuleKind::Executable,
                vec![ContentRoot::new(
                    root.join("src"),
                    vec![SourceRoot::main(root.join("src"))],
                )],
            );
            Ok(ImportResult {
                system_id: "fake-import".into(),
                model: ProjectModelSnapshot {
                    modules: vec![module],
                    ..Default::default()
                },
                artifacts: std::collections::BTreeMap::from([(
                    COMPILE_COMMANDS_ARTIFACT_ID.to_string(),
                    request.build_dir().join("compile_commands.json"),
                )]),
                warnings: vec!["fake warning".into()],
                diagnostics: vec![keyide_platform::external_system::SyncDiagnostic::warning(
                    "fake-import.warning",
                    "fake warning",
                )],
                generated_dirs: vec![request.build_dir()],
                excluded_dirs: vec![request.build_dir()],
            })
        }
    }

    struct FakeImportPlugin {
        system: Arc<FakeSystem>,
    }

    impl Plugin for FakeImportPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("example.fake-import", "Fake Import", "0.1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            external_system::contribute(host, -1, self.system.clone());
        }
    }

    fn temp_project(tag: &str) -> (PathBuf, PathBuf) {
        let base =
            std::env::temp_dir().join(format!("keyide-p4-import-{}-{tag}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("src/main.cpp"), "int main() {}\n").expect("写 main.cpp");
        std::fs::write(root.join("README.md"), "# demo\n").expect("写 README");
        (base, root)
    }

    fn fake_plugin(fail: bool) -> (FakeImportPlugin, Arc<Mutex<Vec<ImportOptions>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let plugin = FakeImportPlugin {
            system: Arc::new(FakeSystem {
                fail_remaining: AtomicUsize::new(usize::from(fail)),
                log: log.clone(),
            }),
        };
        (plugin, log)
    }

    #[gpui_kit::test]
    fn fake_external_system_imports_model_updates_tree_targets_and_settings(
        cx: &mut TestAppContext,
    ) {
        let (base, root) = temp_project("success");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, log) = fake_plugin(false);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin])
                .expect("按文件夹初始化");
        });

        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        assert_eq!(
            project.readiness().state().kind,
            ReadinessKind::Importing,
            "后台导入期间工程应为 Importing"
        );
        assert!(matches!(
            cx.read(|cx| import_entity.read(cx).status().clone()),
            ImportStatus::Running { .. }
        ));
        cx.run_until_parked();
        assert!(
            project.readiness().is_ready(),
            "导入完成回调必须释放 ReadinessGuard"
        );

        let expected_db = root.join("build").join("compile_commands.json");
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert_eq!(
                state.status(),
                &ImportStatus::Ready {
                    system: "Fake Import".into(),
                    warnings: vec!["fake warning".into()],
                }
            );
            assert_eq!(state.model().modules.len(), 1);
            assert_eq!(state.compile_commands(), Some(expected_db.as_path()));
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter()
                    .any(|row| row.label == "fake_target" && row.module.is_some()),
                "Project 树应按模型显示模块: {rows:?}"
            );
            let language = crate::workspace_session::language(cx).expect("语言运行时");
            assert_eq!(
                language.read(cx).compile_commands_dir(),
                Some(root.join("build").as_path())
            );
        });
        let model = project
            .services()
            .get::<ProjectModel>()
            .expect("ProjectModel 服务")
            .snapshot();
        assert_eq!(model.modules[0].id, "fake_target");
        assert_eq!(log.lock().unwrap().len(), 1);

        // Targets 面板观察导入状态并渲染模块行。
        let window =
            crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("targets")]);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find(("target-row", 0usize)).is_some(),
                "Targets 面板应渲染导入结果行"
            );
        })
        .expect("窗口更新");

        // 工程级导入选项持久化并触发重新导入。
        let options = ImportOptions {
            build_dir: Some(PathBuf::from("out/debug")),
            extra_args: vec!["-G".into(), "Ninja".into()],
            env: Vec::new(),
        };
        cx.update(|cx| {
            import_entity
                .update(cx, |state, cx| {
                    state.update_options(&project, options.clone(), cx)
                })
                .expect("保存导入选项");
        });
        cx.run_until_parked();
        assert_eq!(load_import_options(&project), options);
        assert_eq!(
            log.lock().unwrap().last().unwrap().build_dir,
            Some(PathBuf::from("out/debug"))
        );
        cx.read(|cx| {
            assert_eq!(
                import_entity.read(cx).compile_commands(),
                Some(root.join("out/debug/compile_commands.json").as_path())
            );
        });

        // 同一配置目录重开 Application：工程级设置仍在。
        let reopened = Application::new(config)
            .open_folder(&root)
            .expect("重开工程");
        assert_eq!(load_import_options(&reopened), options);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn failed_import_falls_back_to_folder_tree_and_releases_readiness(cx: &mut TestAppContext) {
        let (base, root) = temp_project("failure");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, _log) = fake_plugin(true);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&plugin]).expect("初始化");
        });
        cx.run_until_parked();

        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let notifications = project.application().notifications();
        assert!(
            notifications.history().iter().any(|record| {
                record.notification.group.as_str() == keyide_platform::notifications::BUILD_GROUP
                    && record.notification.severity
                        == keyide_platform::notifications::NotificationSeverity::Error
                    && record.notification.content.contains("fake import failed")
            }),
            "构建导入失败应通过错误边界进入通知服务: {:?}",
            notifications.history()
        );
        assert!(project.readiness().is_ready(), "失败后 Readiness 必须释放");
        assert!(
            project
                .services()
                .get::<ProjectModel>()
                .expect("ProjectModel 服务")
                .snapshot()
                .is_empty()
        );
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Failed { system, message }
                    if system == "Fake Import" && message.contains("fake import failed")
            ));
            assert!(state.model().is_empty());
            assert_eq!(state.compile_commands(), None);
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(rows.iter().all(|row| row.module.is_none()));
            assert!(rows.iter().any(|row| row.label == "src"));
            assert!(rows.iter().any(|row| row.label == "README.md"));
            let language = crate::workspace_session::language(cx).expect("语言运行时");
            assert_eq!(language.read(cx).compile_commands_dir(), None);
        });

        let window =
            crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("targets")]);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("targets-notice", 0usize)).is_some());
        })
        .expect("窗口更新");
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn imported_workspace_model_persists_restores_tree_and_reacts_to_edits(
        cx: &mut TestAppContext,
    ) {
        let (base, root) = temp_project("persist-model");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, _log) = fake_plugin(false);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin])
                .expect("初始化并导入");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let workspace = project.model().workspace();
        assert_eq!(workspace.origin.as_deref(), Some("Fake Import"));
        assert_eq!(
            workspace.artifact(COMPILE_COMMANDS_ARTIFACT_ID),
            Some(root.join("build/compile_commands.json").as_path())
        );
        assert_eq!(workspace.warnings, vec!["fake warning".to_string()]);
        assert_eq!(workspace.generated_dirs, vec![root.join("build")]);
        assert_eq!(workspace.excluded_dirs, vec![root.join("build")]);
        assert!(
            workspace
                .snapshot
                .modules
                .iter()
                .any(|module| module.id == "fake_target")
        );

        // 重新打开（此时没有插件检测）：模型应从工程设置恢复，并同步到树与语言运行时。
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[])
                .expect("重开无插件工程");
        });
        cx.run_until_parked();
        let reopened = cx.update(|cx| crate::kernel::project(cx).expect("重开工程").clone());
        assert_eq!(reopened.model().snapshot().modules[0].id, "fake_target");
        assert_eq!(
            reopened.model().workspace().origin.as_deref(),
            Some("Fake Import")
        );
        assert_eq!(
            reopened.model().workspace().generated_dirs,
            vec![root.join("build")]
        );
        assert_eq!(
            reopened.model().workspace().excluded_dirs,
            vec![root.join("build")]
        );
        cx.read(|cx| {
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter()
                    .any(|row| row.module.as_deref() == Some("fake_target")),
                "恢复的模型应驱动 Project 树模块行: {rows:?}"
            );
            let import_entity = crate::workspace_session::import(cx).expect("导入状态");
            assert!(matches!(
                import_entity.read(cx).status(),
                ImportStatus::Ready { system, .. } if system == "Fake Import"
            ));
            let language = crate::workspace_session::language(cx).expect("语言运行时");
            assert_eq!(
                language.read(cx).compile_commands_dir(),
                Some(root.join("build").as_path())
            );
        });

        // 模型编辑事件应驱动树更新。
        let extra = Module::new(
            "extra",
            "额外模块",
            ModuleKind::Library,
            vec![ContentRoot::new(
                root.join("extra"),
                vec![SourceRoot::main(root.join("extra"))],
            )],
        );
        let model = reopened.model();
        model.add_module(extra).expect("编辑模型添加模块");
        model
            .add_source_root(
                "fake_target",
                &root.join("src"),
                SourceRoot {
                    path: root.join("src/test"),
                    kind: SourceRootKind::Test,
                },
            )
            .expect("编辑源码根");
        cx.run_until_parked();
        cx.read(|cx| {
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter()
                    .any(|row| row.module.as_deref() == Some("extra") && row.label == "额外模块"),
                "模型事件应驱动树新增模块行: {rows:?}"
            );
            let source_roots = reopened
                .model()
                .snapshot()
                .module("fake_target")
                .unwrap()
                .content_roots[0]
                .source_roots
                .clone();
            assert!(
                source_roots
                    .iter()
                    .any(|root| root.kind == SourceRootKind::Test)
            );
        });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[gpui_kit::test]
    fn failed_sync_retry_succeeds_and_targets_shows_diagnostics(cx: &mut TestAppContext) {
        let (base, root) = temp_project("retry");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, log) = fake_plugin(true);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&plugin]).expect("初始化并导入");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        assert!(project.readiness().is_ready());
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(state.status(), ImportStatus::Failed { .. }));
            assert!(state.can_retry());
            assert!(
                state
                    .diagnostics()
                    .iter()
                    .any(|diag| diag.severity == SyncDiagnosticSeverity::Error)
            );
            assert!(state.generated_dirs().is_empty());
        });

        let window =
            crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("targets")]);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("targets-notice", 0usize)).is_some());
            assert!(
                window.try_find(("target-row", 0usize)).is_some(),
                "失败时应渲染结构化错误诊断行"
            );
        })
        .expect("窗口更新");

        cx.update(|cx| {
            import_entity
                .update(cx, |state, cx| state.retry(&project, cx))
                .expect("重试成功");
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Ready { system, .. } if system == "Fake Import"
            ));
            assert!(!state.can_retry());
            assert_eq!(state.diagnostics().len(), 1);
            assert_eq!(state.generated_dirs(), &[root.join("build")]);
            assert_eq!(state.excluded_dirs(), &[root.join("build")]);
            assert_eq!(state.model().modules[0].id, "fake_target");
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            assert!(
                tree.read(cx)
                    .visible_rows()
                    .iter()
                    .any(|row| row.module.as_deref() == Some("fake_target"))
            );
        });
        let workspace = project.model().workspace();
        assert_eq!(workspace.generated_dirs, vec![root.join("build")]);
        assert_eq!(workspace.excluded_dirs, vec![root.join("build")]);
        assert_eq!(log.lock().unwrap().len(), 2);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn cancelled_sync_maps_to_cancelled_status_and_can_retry(cx: &mut TestAppContext) {
        let (base, root) = temp_project("cancel");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, _log) = fake_plugin(false);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&plugin]).expect("初始化并导入");
        });
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.update(|cx| {
            let cancelled = import_entity.update(cx, |state, cx| state.cancel(&project, cx));
            assert!(cancelled, "进行中的导入应可取消");
        });
        cx.run_until_parked();
        assert!(project.readiness().is_ready());
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Cancelled { system, message }
                    if system == "Fake Import" && message.contains("取消")
            ));
            assert!(state.can_retry());
            assert!(state.model().is_empty());
            assert_eq!(state.compile_commands(), None);
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            assert!(
                tree.read(cx)
                    .visible_rows()
                    .iter()
                    .all(|row| row.module.is_none())
            );
        });
        cx.update(|cx| {
            import_entity
                .update(cx, |state, cx| state.retry(&project, cx))
                .expect("取消后重试");
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Ready { system, .. } if system == "Fake Import"
            ));
            assert_eq!(state.model().modules[0].id, "fake_target");
        });
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn plain_folder_without_external_system_stays_idle(cx: &mut TestAppContext) {
        let (base, root) = temp_project("plain");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("初始化");
        });
        cx.run_until_parked();
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.read(|cx| {
            assert_eq!(import_entity.read(cx).status(), &ImportStatus::Idle);
            assert!(import_entity.read(cx).model().is_empty());
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(rows.iter().any(|row| row.label == "src"));
        });
        std::fs::remove_dir_all(&base).ok();
    }
}
