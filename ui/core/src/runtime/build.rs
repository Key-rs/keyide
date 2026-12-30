//! 产品构建运行时（INF-P1.2c）：消费平台 `BuildService` 快照/输出事件，维护 Build 面板控制台。
//!
//! 目标选择来自 `ProjectModel::selected_target()`；构建动作（构建/重新构建/清理）通过
//! Workspace 动作进入，经平台服务统一执行与取消。

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::execution::{ConsoleBuffer, OutputStream};
use keyide_platform::external_system::{
    BuildAction, BuildEvent, BuildService, BuildSnapshot, BuildStatus,
};
use keyide_platform::project_model::BuildTarget;

mod test_cases;

use test_cases::TargetTests;

pub struct BuildRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    service: Option<BuildService>,
    snapshot: BuildSnapshot,
    console: ConsoleBuffer,
    tests: TargetTests,
    _events_task: Option<Task<()>>,
}

impl BuildRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            project: None,
            service: None,
            snapshot: BuildSnapshot::default(),
            console: ConsoleBuffer::default(),
            tests: TargetTests::default(),
            _events_task: None,
        }
    }

    #[allow(dead_code)]
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn service(&self) -> Option<&BuildService> {
        self.service.as_ref()
    }

    pub fn snapshot(&self) -> &BuildSnapshot {
        &self.snapshot
    }

    #[allow(dead_code)]
    pub fn status(&self) -> BuildStatus {
        self.snapshot.status
    }

    pub fn console(&self) -> &ConsoleBuffer {
        &self.console
    }

    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.snapshot.status.is_running()
    }

    #[allow(dead_code)]
    pub fn targets(&self) -> Vec<BuildTarget> {
        self.project
            .as_ref()
            .map(|project| project.model().targets())
            .unwrap_or_default()
    }

    pub fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }

    pub fn selected_target(&self) -> Option<String> {
        self.project
            .as_ref()
            .and_then(|project| project.model().selected_target())
    }

    /// 打开/切换工程：绑定平台构建服务的事件流并清空旧控制台。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self._events_task = None;
        self.root = root;
        self.project = Some(project.clone());
        self.tests = TargetTests::bind(project);
        self.snapshot = BuildSnapshot::default();
        self.console.clear();
        let service = project.build_service();
        self.service = Some(service.clone());
        let mut events = service.event_stream();
        self._events_task = Some(cx.spawn(async move |weak, cx| {
            while let Some(event) = events.next().await {
                if weak
                    .update(cx, |runtime, cx| {
                        runtime.on_event(event, cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// 选择/清空当前构建目标并持久化（写入 WorkspaceModel.selected_target）。
    pub fn select_target(
        &mut self,
        project: &Project,
        target: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let previous = project.model().selected_target();
        project
            .model()
            .set_selected_target(target.map(str::to_string))
            .map_err(|error| error.to_string())?;
        if previous.as_deref() != target {
            self.tests.clear();
            if let Err(error) = project.run_manager().follow_selected_target(target) {
                let logs = project.application().logs();
                let _ = logs.warn_with_fields(
                    "run.manager",
                    "同步选中目标到自动运行配置失败",
                    [("error", error.to_string())],
                );
            }
        }
        self.project = Some(project.clone());
        cx.notify();
        Ok(())
    }

    /// 启动构建动作（使用当前目标），把平台 Running 快照同步映射进控制台。
    pub fn run_action(
        &mut self,
        project: &Project,
        action: BuildAction,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(message) = super::run::restricted_execution(project) {
            return Err(message.to_string());
        }
        if self.project.is_none() {
            self.open_project(project.root().map(Path::to_path_buf), project, cx);
        }
        if self.tests.is_busy() {
            return Err("正在准备测试用例，请等待或取消".to_string());
        }
        let service = project.build_service();
        self.service = Some(service.clone());
        let options = load_import_options(project);
        let target = project.model().selected_target();
        let runtime = project
            .application()
            .runtime()
            .unwrap_or_else(|| crate::runtime::runtime(cx));
        match service.start(&runtime, options, action, target) {
            Ok(_) => {
                self.apply_snapshot(service.state(), cx);
                cx.notify();
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// 请求取消进行中的构建或测试。
    pub fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(service) = self.service.clone() else {
            return false;
        };
        if service.cancel() {
            self.apply_snapshot(service.state(), cx);
            cx.notify();
            true
        } else {
            false
        }
    }

    fn on_event(&mut self, event: BuildEvent, cx: &mut Context<Self>) {
        match event {
            BuildEvent::State(snapshot) => self.apply_snapshot(snapshot, cx),
            BuildEvent::Output {
                generation,
                stream,
                text,
            } => {
                if generation == self.snapshot.generation {
                    self.console.push_line(stream, text);
                }
            }
        }
    }

    fn apply_snapshot(&mut self, snapshot: BuildSnapshot, cx: &mut Context<Self>) {
        let previous = &self.snapshot;
        let action_label = snapshot.action.map(BuildAction::label).unwrap_or("构建");
        let is_new_run = snapshot.status == BuildStatus::Running
            && (previous.generation != snapshot.generation
                || previous.status != BuildStatus::Running);
        if is_new_run {
            self.console.clear();
            let target = snapshot.target.as_deref().unwrap_or("全部目标");
            let header = match &snapshot.command {
                Some(command) => format!("{action_label} {target}：{command}"),
                None => format!("{action_label} {target}"),
            };
            self.console.push_line(OutputStream::System, header);
        }
        let terminal_transition =
            previous.status != snapshot.status && snapshot.status.is_terminal();
        if terminal_transition {
            match snapshot.status {
                BuildStatus::Succeeded => {
                    self.console
                        .push_line(OutputStream::System, format!("{action_label}完成"));
                }
                BuildStatus::Failed => {
                    let message = snapshot
                        .error
                        .clone()
                        .unwrap_or_else(|| format!("{action_label}失败"));
                    self.console.push_line(OutputStream::System, message);
                }
                BuildStatus::Cancelled => {
                    self.console
                        .push_line(OutputStream::System, format!("{action_label}已取消"));
                }
                _ => {}
            }
        }
        self.snapshot = snapshot;
        cx.notify();
    }
}

fn load_import_options(project: &Project) -> keyide_platform::external_system::ImportOptions {
    match crate::settings::schema::load_import_options(project) {
        Ok(options) => options,
        Err(error) => {
            let logs = project.application().logs();
            let _ = logs.warn_with_fields(
                "build.import",
                "读取构建导入选项失败，使用默认值",
                [("error", error.to_string())],
            );
            keyide_platform::external_system::ImportOptions::default()
        }
    }
}

impl crate::runtime::window_services::WindowService for BuildRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        BuildRuntime::open_project(self, root, project, cx);
    }
}
