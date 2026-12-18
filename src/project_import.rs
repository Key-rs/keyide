//! 产品侧构建导入编排（P4）：工程打开时检测 External System，后台导入并写回工程模型。
//!
//! 导入期间持工程级 `ReadinessKind::Importing`；成功后写入 `ProjectModel` 服务、刷新
//! Project 树分组并通知语言运行时使用编译数据库；失败/取消降级回文件夹视图。

use std::path::{Path, PathBuf};

use gpui_kit::Context;
use keyide_platform::application::Project;
use keyide_platform::external_system::{
    self, ExternalProjectSystem, ImportOptions, ImportRequest, ImportResult,
};
use keyide_platform::project_model::{ProjectModelSnapshot, Toolchain, WorkspaceModel};
use keyide_platform::readiness::{ReadinessGuard, ReadinessKind};
use keyide_platform::tasks::{TaskError, TaskHandle, TaskOutcome};

/// 工程级导入选项在 Project settings 中的 key。
pub const IMPORT_OPTIONS_KEY: &str = "external.import.options";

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
}

pub struct ProjectImportState {
    root: Option<PathBuf>,
    status: ImportStatus,
    model: ProjectModelSnapshot,
    compile_commands: Option<PathBuf>,
    generation: u64,
    _task: Option<TaskHandle<ImportResult>>,
}

impl ProjectImportState {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            status: ImportStatus::Idle,
            model: ProjectModelSnapshot::default(),
            compile_commands: None,
            generation: 0,
            _task: None,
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

    /// 工程打开/切换时调用：重置状态并在检测到外部系统后启动后台导入。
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
        self.generation = self.generation.wrapping_add(1);
        self._task = None;

        let workspace = project.model().workspace();
        self.model = workspace.snapshot.clone();
        self.compile_commands = workspace.compile_commands.clone();
        if !self.model.is_empty() || !workspace.toolchains.toolchains.is_empty() {
            self.status = ImportStatus::Ready {
                system: workspace
                    .origin
                    .clone()
                    .unwrap_or_else(|| "已保存模型".to_string()),
                warnings: workspace.warnings.clone(),
            };
        }
        if let Some(tree) = crate::workspace_session::tree(cx) {
            let next = self.model.clone();
            tree.update(cx, |tree, cx| tree.set_project_model(next, cx));
        }
        if let Some(language) = crate::workspace_session::language(cx) {
            let database_dir = self
                .compile_commands
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf);
            language.update(cx, |runtime, cx| {
                runtime.set_compile_commands_dir(database_dir, cx);
            });
        }
        let Some(root) = self.root.clone() else {
            cx.notify();
            return;
        };
        if let Some(system) = external_system::detect(project.application(), &root) {
            self.start_import(root, system, project, cx);
        } else {
            cx.notify();
        }
    }

    /// 用当前工程设置重新导入（设置变更或手动刷新入口）。
    #[allow(dead_code)]
    pub fn reimport(&mut self, project: &Project, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(system) = external_system::detect(project.application(), &root) else {
            cx.notify();
            return;
        };
        self.generation = self.generation.wrapping_add(1);
        self._task = None;
        self.start_import(root, system, project, cx);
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

    fn start_import(
        &mut self,
        root: PathBuf,
        system: std::sync::Arc<dyn ExternalProjectSystem>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        let system_name = system.display_name().to_string();
        let options = load_import_options(project);
        self.status = ImportStatus::Running {
            system: system_name.clone(),
        };
        self.model = ProjectModelSnapshot::default();
        self.compile_commands = None;

        let generation = self.generation;
        let guard = project.readiness().begin(ReadinessKind::Importing);
        let request = ImportRequest::new(root, options);
        let tasks = project.tasks();
        let project_for_model = project.clone();
        let weak = cx.weak_entity();
        let closure_system = system.clone();

        let handle = tasks.spawn_with_completion(
            cx,
            "导入构建工程",
            move |cancel, progress| {
                progress.set_stage("导入构建工程");
                let system = closure_system.clone();
                async move {
                    if cancel.is_cancelled() {
                        return Err(TaskError::Cancelled);
                    }
                    system
                        .import(&request, &cancel)
                        .map_err(|error| match error {
                            external_system::ImportError::Cancelled => TaskError::Cancelled,
                            other => TaskError::Failed(other.to_string()),
                        })
                }
            },
            move |app, result, outcome| {
                let completion_guard: ReadinessGuard = guard;
                drop(completion_guard);
                let result = result.cloned();
                let outcome = outcome.clone();
                let _ = weak.update(app, |state, cx| {
                    if state.generation != generation {
                        return;
                    }
                    match result {
                        Some(import_result) => apply_success(
                            state,
                            &project_for_model,
                            &system_name,
                            import_result,
                            cx,
                        ),
                        None => {
                            apply_failure(state, &project_for_model, &system_name, &outcome, cx)
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._task = Some(handle);
        cx.notify();
    }
}

fn apply_success(
    state: &mut ProjectImportState,
    project: &Project,
    system_name: &str,
    result: ImportResult,
    cx: &mut Context<ProjectImportState>,
) {
    let snapshot = result.model;
    let mut workspace = WorkspaceModel::new(snapshot.clone())
        .with_origin(system_name)
        .with_compile_commands(result.compile_commands.clone())
        .with_warnings(result.warnings.clone());
    if let Some(sdk) = &snapshot.sdk {
        workspace.upsert_toolchain(Toolchain::from_sdk(system_name, sdk));
        let _ = workspace.set_active_toolchain(Some(system_name));
    }
    project.model().replace_workspace(workspace);
    if let Some(tree) = crate::workspace_session::tree(cx) {
        let next = snapshot.clone();
        tree.update(cx, |tree, cx| tree.set_project_model(next, cx));
    }
    if let Some(language) = crate::workspace_session::language(cx) {
        let database_dir = result
            .compile_commands
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        language.update(cx, |runtime, cx| {
            runtime.set_compile_commands_dir(database_dir, cx);
        });
    }
    state.model = snapshot;
    state.compile_commands = result.compile_commands;
    state.status = ImportStatus::Ready {
        system: system_name.to_string(),
        warnings: result.warnings,
    };
}

fn apply_failure(
    state: &mut ProjectImportState,
    project: &Project,
    system_name: &str,
    outcome: &TaskOutcome,
    cx: &mut Context<ProjectImportState>,
) {
    let message = match outcome {
        TaskOutcome::Failed(message) => message.clone(),
        TaskOutcome::Cancelled => "导入已取消".to_string(),
        TaskOutcome::Done => "导入失败".to_string(),
    };
    project.model().clear();
    if let Some(tree) = crate::workspace_session::tree(cx) {
        tree.update(cx, |tree, cx| {
            tree.set_project_model(ProjectModelSnapshot::default(), cx);
        });
    }
    if let Some(language) = crate::workspace_session::language(cx) {
        language.update(cx, |runtime, cx| runtime.set_compile_commands_dir(None, cx));
    }
    state.model = ProjectModelSnapshot::default();
    state.compile_commands = None;
    state.status = ImportStatus::Failed {
        system: system_name.to_string(),
        message: message.clone(),
    };
    let application = project.application();
    let logs = application.logs();
    let notifications = application.notifications();
    let boundary = keyide_platform::diagnostics::ErrorBoundary::new(
        logs.as_ref(),
        notifications.as_ref(),
        "构建导入",
    )
    .with_group(keyide_platform::notifications::BUILD_GROUP);
    let _ = boundary.report("import", format!("[{system_name}] {message}"));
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
    use std::sync::{Arc, Mutex};

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::Application;
    use keyide_platform::SourceRootKind;
    use keyide_platform::external_system::{
        self, ExternalProjectSystem, ImportError, ImportOptions, ImportRequest, ImportResult,
    };
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::project_model::{
        ContentRoot, Module, ModuleKind, ProjectModel, SourceRoot,
    };
    use keyide_platform::tasks::CancelToken;

    use super::*;

    struct FakeSystem {
        fail: bool,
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
            if self.fail {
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
                compile_commands: Some(request.build_dir().join("compile_commands.json")),
                warnings: vec!["fake warning".into()],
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
                fail,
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
            workspace.compile_commands,
            Some(root.join("build/compile_commands.json"))
        );
        assert_eq!(workspace.warnings, vec!["fake warning".to_string()]);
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
