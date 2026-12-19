use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gpui_kit::TestAppContext;

use super::*;
use crate::application::Application;
use crate::notifications::{BUILD_GROUP, NotificationSeverity};
use crate::plugin::{Plugin, PluginDescriptor};
use crate::project_model::{Module, ModuleKind, ProjectModelSnapshot, Sdk, SourceRoot};
use crate::readiness::ReadinessKind;
use crate::test_support::gpui_runtime as test_rt;

struct FakeSystem {
    id: &'static str,
    marker: &'static str,
}

impl ExternalProjectSystem for FakeSystem {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        "Fake External System"
    }

    fn can_import(&self, project_root: &Path) -> bool {
        project_root.join(self.marker).is_file()
    }

    fn import(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError> {
        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        let root = request.project_root.clone();
        let module = Module::new(
            self.id,
            self.display_name(),
            ModuleKind::Library,
            vec![crate::project_model::ContentRoot::new(
                root.join("src"),
                vec![crate::project_model::SourceRoot::main(root.join("src"))],
            )],
        );
        Ok(ImportResult {
            system_id: self.id.into(),
            model: ProjectModelSnapshot {
                modules: vec![module],
                ..Default::default()
            },
            artifacts: BTreeMap::from([(
                "build-db".to_string(),
                request.build_dir().join("build-db.json"),
            )]),
            warnings: Vec::new(),
            diagnostics: Vec::new(),
            generated_dirs: Vec::new(),
            excluded_dirs: Vec::new(),
        })
    }
}

struct FakePlugin(Arc<dyn ExternalProjectSystem>);

impl Plugin for FakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.fake-external", "Fake External", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute(host, 0, self.0.clone());
    }
}

#[test]
fn import_options_resolve_relative_and_default_build_dirs_and_round_trip_json() {
    let root = PathBuf::from("D:/demo");
    let default = ImportOptions::default();
    assert_eq!(default.build_dir_for(&root), root.join("build"));

    let relative = ImportOptions {
        build_dir: Some(PathBuf::from("out/debug")),
        extra_args: vec!["-G".into(), "Ninja".into()],
        env: vec![("CC".into(), "clang".into())],
    };
    assert_eq!(relative.build_dir_for(&root), root.join("out/debug"));
    let json = serde_json::to_string(&relative).expect("序列化 ImportOptions");
    let parsed: ImportOptions = serde_json::from_str(&json).expect("反序列化 ImportOptions");
    assert_eq!(parsed, relative);

    let absolute = ImportOptions {
        build_dir: Some(PathBuf::from("D:/builds/demo")),
        ..Default::default()
    };
    assert_eq!(
        absolute.build_dir_for(&root),
        PathBuf::from("D:/builds/demo")
    );
}

#[test]
fn plugin_contributed_external_system_is_detected_and_imports_in_background_shape() {
    let root = std::env::temp_dir().join(format!("keyide-external-{}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).expect("建临时工程");
    std::fs::write(root.join("project.marker"), "demo\n").expect("写标记文件");

    let app = Application::new(root.join("config"));
    app.extensions()
        .declare(&EXTERNAL_SYSTEM_EP)
        .expect("声明外部系统扩展点");
    let system: Arc<dyn ExternalProjectSystem> = Arc::new(FakeSystem {
        id: "fake-system",
        marker: "project.marker",
    });
    let plugin = FakePlugin(system);
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let detected = detect(&app, &root).expect("声明可导入的系统应被检出");
    assert_eq!(detected.id(), "fake-system");
    assert_eq!(detected.display_name(), "Fake External System");

    let request = ImportRequest::new(&root, ImportOptions::default());
    let cancel = CancelToken::new();
    let result = detected.import(&request, &cancel).expect("fake 导入成功");
    assert_eq!(result.system_id, "fake-system");
    assert_eq!(result.model.modules.len(), 1);
    assert_eq!(result.model.modules[0].id, "fake-system");
    let expected_artifact = root.join("build").join("build-db.json");
    assert_eq!(
        result.artifact("build-db"),
        Some(expected_artifact.as_path())
    );
    assert!(result.artifact("missing").is_none());

    cancel.cancel();
    assert_eq!(
        detected.import(&request, &cancel),
        Err(ImportError::Cancelled)
    );

    let other = root.join("other");
    std::fs::create_dir_all(&other).expect("建其它目录");
    assert!(detect(&app, &other).is_none());
    assert_eq!(
        ImportError::ToolMissing("builder".into()).to_string(),
        "构建工具不可用: builder"
    );
    std::fs::remove_dir_all(&root).ok();
}

fn temp_project(tag: &str) -> PathBuf {
    let base =
        std::env::temp_dir().join(format!("keyide-external-sync-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("project/src/generated")).expect("建生成目录");
    std::fs::create_dir_all(base.join("project/src/excluded")).expect("建排除目录");
    let root = base.join("project");
    std::fs::write(root.join("keyide.rich"), "1").expect("写检测标记");
    std::fs::write(root.join("src/main.cpp"), "int main() {}\n").expect("写 main.cpp");
    std::fs::write(root.join("src/generated/auto.cpp"), "int auto_gen;\n").expect("写 auto.cpp");
    std::fs::write(root.join("src/excluded/skip.cpp"), "int skip;\n").expect("写 skip.cpp");
    root
}

struct RichSystem {
    fail_first: AtomicUsize,
}

impl ExternalProjectSystem for RichSystem {
    fn id(&self) -> &'static str {
        "rich-fake"
    }

    fn display_name(&self) -> &'static str {
        "Rich Fake"
    }

    fn can_import(&self, project_root: &Path) -> bool {
        project_root.join("keyide.rich").is_file()
    }

    fn import(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError> {
        self.import_with_progress(request, cancel, &crate::tasks::ProgressReporter::new())
    }

    fn import_with_progress(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
        progress: &crate::tasks::ProgressReporter,
    ) -> Result<ImportResult, ImportError> {
        progress.set_stage("rich-stage");
        progress.set_message("rich-message");
        progress.set_progress(1, Some(2));
        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        let remaining = self.fail_first.load(Ordering::SeqCst);
        if remaining > 0 {
            self.fail_first.fetch_sub(1, Ordering::SeqCst);
            return Err(ImportError::Failed("first attempt failed".into()));
        }
        let root = request.project_root.clone();
        let module = Module::new(
            "app",
            "demo",
            ModuleKind::Executable,
            vec![crate::project_model::ContentRoot::new(
                root.join("src"),
                vec![SourceRoot::main(root.join("src"))],
            )],
        );
        progress.set_progress(2, Some(2));
        Ok(ImportResult {
            system_id: self.id().into(),
            model: ProjectModelSnapshot {
                modules: vec![module],
                sdk: Some(Sdk::new("GCC 15").with_path(root.join("toolchain/gcc"))),
                ..Default::default()
            },
            artifacts: BTreeMap::from([(
                "build-db".to_string(),
                request.build_dir().join("build-db.json"),
            )]),
            warnings: vec!["rich warning".into(), "legacy warning".into()],
            diagnostics: vec![SyncDiagnostic::warning("rich.warn", "rich warning")],
            generated_dirs: vec![root.join("src/generated")],
            excluded_dirs: vec![root.join("src/excluded"), root.join("src/generated")],
        })
    }
}

fn load_rich_plugin(app: &Application, fail_first: usize) -> FakePlugin {
    app.extensions()
        .declare(&EXTERNAL_SYSTEM_EP)
        .expect("声明外部系统扩展点");
    let system: Arc<dyn ExternalProjectSystem> = Arc::new(RichSystem {
        fail_first: AtomicUsize::new(fail_first),
    });
    let plugin = FakePlugin(system);
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    plugin
}

struct FakeBuildSystem {
    requests: Arc<Mutex<Vec<BuildRequest>>>,
    exit_code: AtomicI32,
    buildable: AtomicBool,
}

fn shell_command(script: &str) -> BuildCommand {
    #[cfg(windows)]
    {
        BuildCommand::new("cmd").with_args(["/C", script])
    }
    #[cfg(not(windows))]
    {
        BuildCommand::new("sh").with_args(["-c", script])
    }
}

impl ExternalProjectSystem for FakeBuildSystem {
    fn id(&self) -> &'static str {
        "fake-build"
    }

    fn display_name(&self) -> &'static str {
        "Fake Build"
    }

    fn can_import(&self, project_root: &Path) -> bool {
        project_root.join("keyide.rich").is_file()
    }

    fn import(
        &self,
        request: &ImportRequest,
        _cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError> {
        Ok(ImportResult::new(
            self.id(),
            ProjectModelSnapshot {
                modules: vec![Module::new(
                    "app",
                    "demo_app",
                    ModuleKind::Executable,
                    vec![crate::project_model::ContentRoot::new(
                        request.project_root.join("src"),
                        vec![SourceRoot::main(request.project_root.join("src"))],
                    )],
                )],
                ..Default::default()
            },
        ))
    }

    fn supports_build(&self) -> bool {
        self.buildable.load(Ordering::SeqCst)
    }

    fn build_command(&self, request: &BuildRequest) -> Result<BuildCommand, BuildError> {
        if !self.buildable.load(Ordering::SeqCst) {
            return Err(BuildError::NotSupported);
        }
        self.requests.lock().unwrap().push(request.clone());
        let code = self.exit_code.load(Ordering::SeqCst);
        #[cfg(windows)]
        let script = format!("echo build-ok & echo build-warn 1>&2 & exit /b {code}");
        #[cfg(not(windows))]
        let script = format!("echo build-ok; echo build-warn 1>&2; exit {code}");
        Ok(shell_command(&script))
    }
}

fn load_build_plugin(
    app: &Application,
    exit_code: i32,
    buildable: bool,
) -> (FakePlugin, Arc<FakeBuildSystem>) {
    app.extensions()
        .declare(&EXTERNAL_SYSTEM_EP)
        .expect("声明外部系统扩展点");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let system = Arc::new(FakeBuildSystem {
        requests,
        exit_code: AtomicI32::new(exit_code),
        buildable: AtomicBool::new(buildable),
    });
    let contribution: Arc<dyn ExternalProjectSystem> = system.clone();
    let plugin = FakePlugin(contribution);
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    (plugin, system)
}

#[gpui_kit::test]
fn build_service_runs_action_emits_output_and_updates_state(cx: &mut TestAppContext) {
    let root = temp_project("build-success");
    let config = root.parent().unwrap().join("config");
    let app = Application::new(&config);
    let (plugin, system) = load_build_plugin(&app, 0, true);
    let project = app.open_folder(&root).expect("打开工程");
    project
        .model()
        .add_module(Module::new(
            "app",
            "demo_app",
            ModuleKind::Executable,
            Vec::new(),
        ))
        .expect("添加模块");
    let service = project.build_service();
    assert!(service.can_build());
    assert_eq!(service.status(), BuildStatus::Idle);
    let mut events = service.event_stream();
    let bus_events = Rc::new(RefCell::new(Vec::new()));
    let bus_sink = Rc::clone(&bus_events);
    let _subscription = service.subscribe(move |event| bus_sink.borrow_mut().push(event.clone()));

    cx.update(|cx| {
        let generation = service
            .start(
                &test_rt::runtime(cx),
                ImportOptions::default(),
                BuildAction::Build,
                Some("app".into()),
            )
            .expect("启动构建");
        assert_eq!(generation, 1);
        let running = service.state();
        assert_eq!(running.status, BuildStatus::Running);
        assert_eq!(running.action, Some(BuildAction::Build));
        assert_eq!(running.target.as_deref(), Some("app"));
        assert_eq!(running.system_id.as_deref(), Some("fake-build"));
        assert!(
            running
                .command
                .as_deref()
                .is_some_and(|line| line.contains("build-ok"))
        );
        assert_eq!(project.readiness().state().kind, ReadinessKind::Building);
        assert_eq!(
            service.start(
                &test_rt::runtime(cx),
                ImportOptions::default(),
                BuildAction::Build,
                Some("app".into())
            ),
            Err(BuildStartError::AlreadyRunning)
        );
    });
    cx.run_until_parked();

    assert!(project.readiness().is_ready());
    let done = service.state();
    assert_eq!(done.status, BuildStatus::Succeeded);
    assert_eq!(done.generation, 1);
    assert_eq!(done.exit_code, Some(0));
    assert_eq!(done.error, None);
    assert_eq!(done.progress.stage.as_deref(), Some("构建完成"));
    assert_eq!(done.progress.done, 1);
    assert_eq!(done.progress.total, Some(1));
    {
        let recorded = system.requests.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].action, BuildAction::Build);
        assert_eq!(recorded[0].target.as_deref(), Some("app"));
        assert_eq!(recorded[0].build_dir(), root.join("build"));
    }

    let first = futures::executor::block_on(events.next()).expect("Running 事件");
    assert!(matches!(
        first,
        BuildEvent::State(ref snapshot) if snapshot.status == BuildStatus::Running
    ));
    let mut saw_stdout = false;
    let mut saw_stderr = false;
    let final_state = loop {
        let event = futures::executor::block_on(events.next()).expect("后续构建事件");
        match event {
            BuildEvent::Output {
                stream: crate::execution::OutputStream::Stdout,
                ref text,
                ..
            } if text.contains("build-ok") => saw_stdout = true,
            BuildEvent::Output {
                stream: crate::execution::OutputStream::Stderr,
                ref text,
                ..
            } if text.contains("build-warn") => saw_stderr = true,
            BuildEvent::State(snapshot) => break snapshot,
            _ => {}
        }
    };
    assert!(saw_stdout, "应收到 stdout 行事件");
    assert!(saw_stderr, "应收到 stderr 行事件");
    assert_eq!(final_state.status, BuildStatus::Succeeded);
    assert!(bus_events.borrow().iter().any(|event| matches!(
        event,
        BuildEvent::Output {
            stream: crate::execution::OutputStream::Stdout,
            text,
            ..
        } if text.contains("build-ok")
    )));
    assert!(
        app.logs()
            .recent(64)
            .iter()
            .any(|record| record.message.contains("构建完成"))
    );
    drop(plugin);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[gpui_kit::test]
fn build_service_reports_nonzero_exit_and_validates_targets_and_support(cx: &mut TestAppContext) {
    let root = temp_project("build-failure");
    let config = root.parent().unwrap().join("config");
    let app = Application::new(&config);
    let (plugin, system) = load_build_plugin(&app, 7, true);
    let project = app.open_folder(&root).expect("打开工程");
    let service = project.build_service();

    cx.update(|cx| {
        assert_eq!(
            service.start(
                &test_rt::runtime(cx),
                ImportOptions::default(),
                BuildAction::Build,
                Some("missing".into())
            ),
            Err(BuildStartError::UnknownTarget("missing".into()))
        );
        service
            .start(
                &test_rt::runtime(cx),
                ImportOptions::default(),
                BuildAction::Clean,
                None,
            )
            .expect("启动清理");
    });
    cx.run_until_parked();
    let failed = service.state();
    assert_eq!(failed.status, BuildStatus::Failed);
    assert_eq!(failed.action, Some(BuildAction::Clean));
    assert_eq!(failed.exit_code, Some(7));
    assert!(
        failed
            .error
            .as_deref()
            .is_some_and(|message| message.contains("退出码 7"))
    );
    assert_eq!(failed.progress.stage.as_deref(), Some("构建失败"));
    assert!(project.readiness().is_ready());
    assert!(system.requests.lock().unwrap()[0].action == BuildAction::Clean);
    assert!(
        app.logs()
            .recent(64)
            .iter()
            .any(|record| record.message.contains("构建失败"))
    );

    // 不支持构建动作的系统返回 Unsupported。
    system.buildable.store(false, Ordering::SeqCst);
    assert!(!service.can_build());
    cx.update(|cx| {
        assert_eq!(
            service.start(
                &test_rt::runtime(cx),
                ImportOptions::default(),
                BuildAction::Build,
                None
            ),
            Err(BuildStartError::Unsupported)
        );
    });
    drop(plugin);

    // 没有任何外部系统的工程返回 NoSystem。
    let app2 = Application::new(root.parent().unwrap().join("config2"));
    let project2 = app2.open_folder(&root).expect("打开第二个工程");
    cx.update(|cx| {
        assert_eq!(
            project2.build_service().start(
                &test_rt::runtime(cx),
                ImportOptions::default(),
                BuildAction::Build,
                None
            ),
            Err(BuildStartError::NoSystem)
        );
    });
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[gpui_kit::test]
fn build_service_cancel_transitions_to_cancelled_and_releases_readiness(cx: &mut TestAppContext) {
    let root = temp_project("build-cancel");
    let config = root.parent().unwrap().join("config");
    let app = Application::new(&config);
    let (plugin, _system) = load_build_plugin(&app, 0, true);
    let project = app.open_folder(&root).expect("打开工程");
    let service = project.build_service();

    cx.update(|cx| {
        service
            .start(
                &test_rt::runtime(cx),
                ImportOptions::default(),
                BuildAction::Rebuild,
                None,
            )
            .expect("启动重新构建");
        assert!(service.cancel());
        let cancelling = service.state();
        assert_eq!(cancelling.status, BuildStatus::Cancelling);
        assert_eq!(cancelling.action, Some(BuildAction::Rebuild));
        assert_eq!(project.readiness().state().kind, ReadinessKind::Building);
        assert!(!service.cancel(), "Cancelling 状态重复取消返回 false");
    });
    cx.run_until_parked();
    let cancelled = service.state();
    assert_eq!(cancelled.status, BuildStatus::Cancelled);
    assert_eq!(cancelled.progress.stage.as_deref(), Some("已取消"));
    assert!(project.readiness().is_ready());
    assert!(
        app.logs()
            .recent(64)
            .iter()
            .any(|record| record.message.contains("构建已取消"))
    );
    drop(plugin);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[gpui_kit::test]
fn sync_service_tracks_progress_applies_dirs_diagnostics_and_index(cx: &mut TestAppContext) {
    let root = temp_project("success");
    let config = root.parent().unwrap().join("config");
    let app = Application::new(&config);
    let plugin = load_rich_plugin(&app, 0);
    let project = app.open_folder(&root).expect("打开工程");
    let service = project.external_sync();
    assert!(service.is_idle());
    assert!(!service.is_running());
    assert!(!service.can_retry());

    let mut events = service.event_stream();
    let bus_events = Rc::new(RefCell::new(Vec::new()));
    let bus_sink = Rc::clone(&bus_events);
    let _subscription = service.subscribe(move |snapshot| {
        bus_sink.borrow_mut().push(snapshot.clone());
    });

    cx.update(|cx| {
        let generation = service
            .start(&test_rt::runtime(cx), ImportOptions::default())
            .expect("启动同步");
        assert_eq!(generation, 1);
        let running = service.state();
        assert_eq!(running.status, SyncStatus::Running);
        assert_eq!(running.system_id.as_deref(), Some("rich-fake"));
        assert_eq!(running.system_name(), Some("Rich Fake"));
        assert_eq!(running.attempt, 1);
        assert_eq!(running.progress.stage.as_deref(), Some("导入构建工程"));
        assert_eq!(project.readiness().state().kind, ReadinessKind::Importing);
    });
    cx.run_until_parked();

    assert!(project.readiness().is_ready());
    let done = service.state();
    assert_eq!(done.status, SyncStatus::Succeeded);
    assert_eq!(done.generation, 1);
    assert_eq!(done.attempt, 1);
    assert_eq!(done.progress.stage.as_deref(), Some("同步完成"));
    assert_eq!(done.progress.done, 1);
    assert_eq!(done.progress.total, Some(1));
    let expected_artifact = root.join("build").join("build-db.json");
    assert_eq!(done.artifacts.get("build-db"), Some(&expected_artifact));
    assert_eq!(done.generated_dirs, vec![root.join("src/generated")]);
    assert_eq!(
        done.excluded_dirs,
        vec![root.join("src/excluded"), root.join("src/generated")]
    );
    assert_eq!(done.diagnostics.len(), 2);
    assert!(done.diagnostics.iter().any(|diag| diag.code == "rich.warn"));
    assert!(
        done.diagnostics
            .iter()
            .any(|diag| diag.code == "rich-fake.warning" && diag.message == "legacy warning")
    );
    assert_eq!(
        done.warnings(),
        vec!["rich warning".to_string(), "legacy warning".to_string()]
    );
    assert_eq!(done.error, None);
    assert!(!service.can_retry());

    let workspace = project.model().workspace();
    assert_eq!(workspace.origin.as_deref(), Some("Rich Fake"));
    assert_eq!(workspace.artifacts, done.artifacts);
    assert_eq!(workspace.generated_dirs, done.generated_dirs);
    assert_eq!(workspace.excluded_dirs, done.excluded_dirs);
    assert_eq!(workspace.warnings, done.warnings());
    let module = workspace.snapshot.module("app").expect("模块");
    let content_root = &module.content_roots[0];
    assert!(
        content_root
            .source_roots
            .contains(&SourceRoot::generated(root.join("src/generated")))
    );
    assert_eq!(
        content_root.excluded,
        vec![root.join("src/excluded"), root.join("src/generated")]
    );
    assert_eq!(
        workspace
            .toolchains
            .active_toolchain()
            .map(|toolchain| toolchain.id.as_str()),
        Some("Rich Fake")
    );
    assert!(
        project
            .model()
            .locate(&root.join("src/excluded/skip.cpp"))
            .is_some_and(|location| location.excluded)
    );

    let first = futures::executor::block_on(events.next()).expect("Running 事件");
    assert_eq!(first.status, SyncStatus::Running);
    let second = futures::executor::block_on(events.next()).expect("Succeeded 事件");
    assert_eq!(second.status, SyncStatus::Succeeded);
    assert_eq!(second.generation, 1);
    let bus_statuses: Vec<SyncStatus> = bus_events
        .borrow()
        .iter()
        .map(|snapshot| snapshot.status)
        .collect();
    assert_eq!(
        bus_statuses,
        vec![SyncStatus::Running, SyncStatus::Succeeded]
    );
    assert!(
        app.logs()
            .recent(64)
            .iter()
            .any(|record| record.message.contains("外部构建系统同步完成"))
    );

    // 同步产出的排除目录驱动工程索引过滤（真实消费者 IndexService）。
    cx.update(|cx| project.index().start(&test_rt::runtime(cx)));
    cx.run_until_parked();
    assert!(
        project.index().search_files("auto", 10).is_empty(),
        "生成目录应被索引排除"
    );
    assert!(
        project.index().search_files("skip", 10).is_empty(),
        "排除目录应被索引排除"
    );
    assert_eq!(project.index().search_files("main", 10).len(), 1);

    cx.update(|cx| {
        assert_eq!(
            service.retry(&test_rt::runtime(cx)),
            Err(SyncError::NotRetryable(SyncStatus::Succeeded))
        );
    });
    drop(plugin);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[gpui_kit::test]
fn sync_service_failure_records_diagnostic_notifies_and_retry_succeeds(cx: &mut TestAppContext) {
    let root = temp_project("retry");
    let config = root.parent().unwrap().join("config");
    let app = Application::new(&config);
    let plugin = load_rich_plugin(&app, 1);
    let project = app.open_folder(&root).expect("打开工程");
    let service = project.external_sync();

    cx.update(|cx| {
        service
            .start(&test_rt::runtime(cx), ImportOptions::default())
            .expect("启动同步");
    });
    cx.run_until_parked();

    let failed = service.state();
    assert_eq!(failed.status, SyncStatus::Failed);
    assert_eq!(failed.attempt, 1);
    assert_eq!(failed.diagnostics.len(), 1);
    assert_eq!(
        failed.diagnostics[0].severity,
        SyncDiagnosticSeverity::Error
    );
    assert_eq!(failed.diagnostics[0].code, "rich-fake.failed");
    assert_eq!(failed.diagnostics[0].message, "first attempt failed");
    assert!(
        failed
            .error
            .as_deref()
            .is_some_and(|message| message.contains("first attempt failed"))
    );
    assert!(project.model().snapshot().is_empty());
    assert!(project.readiness().is_ready());
    assert!(service.can_retry());
    assert!(
        app.notifications().history().iter().any(|record| {
            record.notification.group.as_str() == BUILD_GROUP
                && record.notification.severity == NotificationSeverity::Error
                && record.notification.content.contains("first attempt failed")
        }),
        "失败应通过错误边界进入构建通知: {:?}",
        app.notifications().history()
    );

    cx.update(|cx| {
        let generation = service.retry(&test_rt::runtime(cx)).expect("失败后重试");
        assert_eq!(generation, 2);
        let running = service.state();
        assert_eq!(running.status, SyncStatus::Running);
        assert_eq!(running.attempt, 2);
        assert_eq!(running.generation, 2);
        assert_eq!(project.readiness().state().kind, ReadinessKind::Importing);
    });
    cx.run_until_parked();

    let done = service.state();
    assert_eq!(done.status, SyncStatus::Succeeded);
    assert_eq!(done.attempt, 2);
    assert_eq!(done.generation, 2);
    assert_eq!(project.model().snapshot().modules.len(), 1);
    assert!(project.readiness().is_ready());
    assert!(!service.can_retry());
    cx.update(|cx| {
        assert_eq!(
            service.retry(&test_rt::runtime(cx)),
            Err(SyncError::NotRetryable(SyncStatus::Succeeded))
        );
    });
    drop(plugin);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[gpui_kit::test]
fn sync_service_cancel_transitions_and_allows_retry(cx: &mut TestAppContext) {
    let root = temp_project("cancel");
    let config = root.parent().unwrap().join("config");
    let app = Application::new(&config);
    let plugin = load_rich_plugin(&app, 0);
    let project = app.open_folder(&root).expect("打开工程");
    let service = project.external_sync();

    cx.update(|cx| {
        service
            .start(&test_rt::runtime(cx), ImportOptions::default())
            .expect("启动同步");
        assert_eq!(service.state().status, SyncStatus::Running);
        assert!(service.cancel());
        assert_eq!(service.state().status, SyncStatus::Cancelling);
        assert_eq!(project.readiness().state().kind, ReadinessKind::Importing);
        assert!(!service.cancel(), "Cancelling 状态重复取消返回 false");
    });
    cx.run_until_parked();

    let cancelled = service.state();
    assert_eq!(cancelled.status, SyncStatus::Cancelled);
    assert_eq!(cancelled.error.as_deref(), Some("导入已取消"));
    assert!(project.model().snapshot().is_empty());
    assert!(project.readiness().is_ready());
    assert!(service.can_retry());
    assert!(
        !app.notifications().history().iter().any(|record| {
            record.notification.group.as_str() == BUILD_GROUP
                && record.notification.severity == NotificationSeverity::Error
        }),
        "用户取消不应作为错误通知"
    );

    cx.update(|cx| {
        let generation = service.retry(&test_rt::runtime(cx)).expect("取消后重试");
        assert_eq!(generation, 2);
        let running = service.state();
        assert_eq!(running.status, SyncStatus::Running);
        assert_eq!(running.attempt, 2);
    });
    cx.run_until_parked();
    let done = service.state();
    assert_eq!(done.status, SyncStatus::Succeeded);
    assert_eq!(done.attempt, 2);
    assert_eq!(project.model().snapshot().modules.len(), 1);
    drop(plugin);
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}
