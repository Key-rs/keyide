use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::Application;
use keyide_platform::external_system::{
    self, BuildAction, BuildCommand, BuildError, BuildRequest, BuildStatus, ExternalProjectSystem,
    ImportError, ImportRequest, ImportResult,
};
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::project_model::{
    ContentRoot, Module, ModuleKind, ProjectModelSnapshot, SourceRoot,
};
use keyide_platform::tasks::CancelToken;

struct FakeBuildSystem {
    requests: Arc<Mutex<Vec<BuildRequest>>>,
}

impl ExternalProjectSystem for FakeBuildSystem {
    fn id(&self) -> &'static str {
        "fake-build-runtime"
    }

    fn display_name(&self) -> &'static str {
        "Fake Build Runtime"
    }

    fn can_import(&self, project_root: &Path) -> bool {
        project_root.join("keyide.build-runtime").is_file()
    }

    fn import(
        &self,
        request: &ImportRequest,
        _cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError> {
        let root = &request.project_root;
        let module = Module::new(
            "app",
            "demo_app",
            ModuleKind::Executable,
            vec![ContentRoot::new(
                root.join("src"),
                vec![SourceRoot::main(root.join("src"))],
            )],
        );
        Ok(ImportResult::new(
            self.id(),
            ProjectModelSnapshot {
                modules: vec![module],
                ..Default::default()
            },
        ))
    }

    fn supports_build(&self) -> bool {
        true
    }

    fn build_command(&self, request: &BuildRequest) -> Result<BuildCommand, BuildError> {
        self.requests.lock().unwrap().push(request.clone());
        #[cfg(windows)]
        let script = "echo build-ok & echo build-warn 1>&2 & exit /b 0".to_string();
        #[cfg(not(windows))]
        let script = "echo build-ok; echo build-warn 1>&2; exit 0".to_string();
        #[cfg(windows)]
        let command = BuildCommand::new("cmd")
            .with_args(["/C", script.as_str()])
            .with_working_directory(request.project_root.clone());
        #[cfg(not(windows))]
        let command = BuildCommand::new("sh")
            .with_args(["-c", script.as_str()])
            .with_working_directory(request.project_root.clone());
        Ok(command)
    }
}

struct FakeBuildPlugin {
    system: Arc<FakeBuildSystem>,
}

impl Plugin for FakeBuildPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.fake-build-runtime", "Fake Build Runtime", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        external_system::contribute(host, 0, self.system.clone());
    }
}

fn temp_project(tag: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-build-runtime-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    std::fs::create_dir_all(root.join("src")).expect("建 src");
    std::fs::write(root.join("src/main.cpp"), "int main() {}\n").expect("写 main.cpp");
    std::fs::write(root.join("keyide.build-runtime"), "1").expect("写检测标记");
    (base, root)
}

fn fake_plugin() -> (FakeBuildPlugin, Arc<Mutex<Vec<BuildRequest>>>) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let plugin = FakeBuildPlugin {
        system: Arc::new(FakeBuildSystem {
            requests: requests.clone(),
        }),
    };
    (plugin, requests)
}

#[gpui_kit::test]
fn build_runtime_runs_selected_target_and_build_panel_shows_output(cx: &mut TestAppContext) {
    let (base, root) = temp_project("success");
    let config = base.join("config");
    let (plugin, requests) = fake_plugin();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin]).expect("初始化工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let build = cx.update(|cx| crate::workspace_session::build(cx).expect("构建运行时"));

    cx.read(|cx| {
        let runtime = build.read(cx);
        assert_eq!(runtime.targets().len(), 1);
        assert_eq!(runtime.targets()[0].id, "app");
        assert_eq!(runtime.targets()[0].kind, ModuleKind::Executable);
        assert_eq!(runtime.selected_target(), None);
    });
    cx.update(|cx| {
        build
            .update(cx, |runtime, cx| {
                runtime.select_target(&project, Some("app"), cx)
            })
            .expect("选择目标");
    });
    assert_eq!(project.model().selected_target().as_deref(), Some("app"));
    cx.read(|cx| assert_eq!(build.read(cx).selected_target().as_deref(), Some("app")));

    cx.update(|cx| {
        build
            .update(cx, |runtime, cx| {
                runtime.run_action(&project, BuildAction::Build, cx)
            })
            .expect("启动构建");
        assert_eq!(build.read(cx).status(), BuildStatus::Running);
        assert!(build.read(cx).is_running());
    });
    cx.run_until_parked();
    assert!(project.readiness().is_ready());
    cx.read(|cx| {
        let runtime = build.read(cx);
        assert_eq!(runtime.status(), BuildStatus::Succeeded);
        let text = runtime.console().text();
        assert!(text.contains("构建 app"), "头部应包含动作与目标: {text}");
        assert!(text.contains("build-ok"), "stdout 应进入控制台: {text}");
        assert!(text.contains("build-warn"), "stderr 应进入控制台: {text}");
        assert!(text.contains("构建完成"), "完成摘要应进入控制台: {text}");
    });
    {
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].action, BuildAction::Build);
        assert_eq!(requests[0].target.as_deref(), Some("app"));
    }

    let window = crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("build")]);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("build-status", 0usize)).is_some());
        assert!(
            window.try_find(("build-line", 0usize)).is_some(),
            "Build 面板应渲染构建输出行"
        );
    })
    .expect("窗口更新");

    // 选择目标随工程设置持久化，重开工程恢复；未知目标被拒绝。
    let reopened = Application::new(&config)
        .open_folder(&root)
        .expect("重开工程");
    assert_eq!(reopened.model().selected_target().as_deref(), Some("app"));
    cx.update(|cx| {
        assert!(
            build
                .update(cx, |runtime, cx| {
                    runtime.select_target(&project, Some("missing"), cx)
                })
                .is_err()
        );
        assert_eq!(project.model().selected_target().as_deref(), Some("app"));
    });

    // Rebuild/Clean 同样经平台服务传参。
    cx.update(|cx| {
        build
            .update(cx, |runtime, cx| {
                runtime.run_action(&project, BuildAction::Clean, cx)
            })
            .expect("清理");
    });
    cx.run_until_parked();
    cx.read(|cx| assert_eq!(build.read(cx).status(), BuildStatus::Succeeded));
    assert_eq!(
        requests.lock().unwrap().last().unwrap().action,
        BuildAction::Clean
    );
    assert_eq!(
        requests.lock().unwrap().last().unwrap().target.as_deref(),
        Some("app")
    );
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn build_runtime_cancel_maps_to_cancelled_console_summary(cx: &mut TestAppContext) {
    let (base, root) = temp_project("cancel");
    let config = base.join("config");
    let (plugin, _requests) = fake_plugin();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[&plugin]).expect("初始化工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let build = cx.update(|cx| crate::workspace_session::build(cx).expect("构建运行时"));

    cx.update(|cx| {
        build
            .update(cx, |runtime, cx| {
                runtime.run_action(&project, BuildAction::Rebuild, cx)
            })
            .expect("启动重新构建");
        assert!(build.update(cx, |runtime, cx| runtime.cancel(cx)));
        assert_eq!(build.read(cx).status(), BuildStatus::Cancelling);
    });
    cx.run_until_parked();
    assert!(project.readiness().is_ready());
    cx.read(|cx| {
        let runtime = build.read(cx);
        assert_eq!(runtime.status(), BuildStatus::Cancelled);
        let text = runtime.console().text();
        assert!(text.contains("重新构建"), "{text}");
        assert!(text.contains("重新构建已取消"), "{text}");
    });
    std::fs::remove_dir_all(&base).ok();
}
