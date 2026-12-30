use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, Context};
use keyide_platform::application::Project;
use keyide_platform::execution::RunConfiguration;
use keyide_platform::external_system::{
    BuildError, ExternalTestCase, TestCaseLaunch, TestCaseRequest,
};
use keyide_platform::tasks::{TaskError, TaskHandle, TaskOutcome};

use crate::panels::{TargetTestAction, TargetTestCasesSnapshot};
use crate::runtime::TaskServiceGpuiExt as _;
use crate::runtime::run::{ProjectExecutionTasks, restricted_execution};

use super::{BuildRuntime, load_import_options};

enum Prepared {
    Cases(Arc<[ExternalTestCase]>),
    Launch(TestCaseLaunch, RunConfiguration),
}

#[derive(Default)]
pub(super) struct TargetTests {
    group: Option<ProjectExecutionTasks>,
    task: Option<TaskHandle<Prepared>>,
    generation: u64,
    target: Option<String>,
    cases: Arc<[ExternalTestCase]>,
    selected: Option<usize>,
    message: Option<String>,
}

impl TargetTests {
    pub(super) fn bind(project: &Project) -> Self {
        Self {
            group: project
                .is_folder()
                .then(|| ProjectExecutionTasks::new(project, "测试用例")),
            ..Self::default()
        }
    }

    pub(super) fn clear(&mut self) {
        self.cancel();
        self.target = None;
        self.cases = Arc::default();
        self.selected = None;
        self.message = None;
    }

    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.task = None;
    }

    pub(super) fn is_busy(&self) -> bool {
        self.task.is_some()
    }
}

impl BuildRuntime {
    pub(crate) fn clear_target_tests(&mut self, cx: &mut Context<Self>) {
        self.tests.clear();
        cx.notify();
    }

    pub(crate) fn target_test_snapshot(&self, target: &str) -> TargetTestCasesSnapshot {
        let busy = self.tests.is_busy();
        let available = !busy
            && self
                .service
                .as_ref()
                .is_some_and(|service| !service.is_running());
        if self.tests.target.as_deref() != Some(target) {
            return TargetTestCasesSnapshot {
                available,
                ..Default::default()
            };
        }
        TargetTestCasesSnapshot {
            cases: self.tests.cases.clone(),
            selected: self.tests.selected,
            message: self.tests.message.clone(),
            busy,
            available,
        }
    }

    pub(crate) fn target_test_action(
        &mut self,
        action: TargetTestAction,
        target_root: Option<PathBuf>,
        launch: impl FnOnce(TestCaseLaunch, &RunConfiguration, &mut App) -> Result<(), String> + 'static,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if matches!(action, TargetTestAction::Cancel) {
            self.tests.cancel();
            self.tests.message = Some("已取消测试准备".into());
            cx.notify();
            return Ok(());
        }
        let project = self.project.as_ref().ok_or("没有打开的工程")?;
        if let Some(message) = restricted_execution(project) {
            return Err(message.into());
        }
        let target = project
            .model()
            .selected_target()
            .ok_or("请先选择构建目标")?;
        if self.tests.is_busy()
            || self
                .service
                .as_ref()
                .is_some_and(|service| service.is_running())
        {
            return Err("正在构建或准备测试，请等待或取消".into());
        }
        if let TargetTestAction::Select(index) = action {
            if self.tests.target.as_deref() != Some(&target)
                || self.tests.cases.get(index).is_none()
            {
                return Err("用例列表已失效，请重新发现用例".into());
            }
            self.tests.selected = Some(index);
            cx.notify();
            return Ok(());
        }
        let case = if let TargetTestAction::Launch(mode) = action {
            let case = self
                .tests
                .selected
                .filter(|_| self.tests.target.as_deref() == Some(&target))
                .and_then(|index| self.tests.cases.get(index))
                .ok_or("请先选择测试用例")?;
            Some((mode, case.clone()))
        } else {
            self.tests.clear();
            None
        };
        let system = project
            .build_service()
            .selected_test_system()
            .filter(|system| system.supports_test_cases())
            .ok_or("当前目标不支持单用例测试")?;
        let request = TestCaseRequest {
            project_root: project.root().ok_or("当前工程没有根目录")?.to_path_buf(),
            target_root: target_root.ok_or("所选目标没有内容根")?,
            target: target.clone(),
            options: load_import_options(project),
        };
        let tasks = self
            .tests
            .group
            .as_ref()
            .ok_or("当前工程不支持测试任务")?
            .service();
        let project_id = project.id();
        let generation = self.tests.generation;
        self.tests.target = Some(target.clone());
        let label = match case.as_ref().map(|(mode, _)| mode) {
            Some(TestCaseLaunch::Debug) => "准备调试用例",
            Some(TestCaseLaunch::Run) => "准备运行用例",
            None => "发现测试用例",
        };
        self.tests.message = Some(format!("{label}…"));
        let weak = cx.weak_entity();
        self.tests.task = Some(tasks.spawn_with_completion_gpui(
            cx,
            label,
            move |cancel, progress| async move {
                let prepared = match case {
                    Some((mode, case)) => system
                        .prepare_test_case(&request, &case, mode, &cancel, &progress)
                        .map(|config| Prepared::Launch(mode, config)),
                    None => system
                        .discover_test_cases(&request, &cancel, &progress)
                        .map(|cases| Prepared::Cases(cases.into())),
                };
                prepared.map_err(|error| match error {
                    BuildError::Cancelled => TaskError::Cancelled,
                    error => TaskError::Failed(error.to_string()),
                })
            },
            move |app, prepared, outcome| {
                let next = weak.update(app, |runtime, cx| {
                    let same_project = runtime.project.as_ref().is_some_and(|project| {
                        project.id() == project_id && !project.is_disposed() && project.is_trusted()
                    });
                    if !same_project || runtime.tests.generation != generation {
                        return None;
                    }
                    runtime.tests.task = None;
                    if runtime.selected_target().as_deref() != Some(&target) {
                        runtime.clear_target_tests(cx);
                        return None;
                    }
                    cx.notify();
                    match (outcome, prepared) {
                        (TaskOutcome::Cancelled, _) => {
                            runtime.tests.message = Some("已取消测试准备".into())
                        }
                        (TaskOutcome::Failed(error), _) => {
                            runtime.tests.message = Some(error.clone())
                        }
                        (_, Some(Prepared::Cases(cases))) => {
                            runtime.tests.message = Some(if cases.is_empty() {
                                "所选包没有可用的原生 libtest 用例".into()
                            } else {
                                format!("发现 {} 个测试用例", cases.len())
                            });
                            runtime.tests.cases = cases.clone();
                        }
                        (_, Some(Prepared::Launch(mode, config))) => {
                            runtime.tests.message = None;
                            return Some((*mode, config.clone()));
                        }
                        _ => runtime.tests.message = Some("未返回测试准备结果".into()),
                    }
                    None
                });
                if let Ok(Some((mode, config))) = next
                    && let Err(error) = launch(mode, &config, app)
                {
                    let _ = weak.update(app, |runtime, cx| {
                        runtime.tests.message = Some(error);
                        cx.notify();
                    });
                }
            },
        ));
        cx.notify();
        Ok(())
    }
}
