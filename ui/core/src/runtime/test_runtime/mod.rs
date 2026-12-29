//! 产品测试运行时（P6.1）：合并 `TEST_RUNNER_EP` runner 与项目命令 runner，后台发现/运行测试，
//! 把用例结果与汇总写入 Run 控制台（复用 RunRuntime 控制台输出）。

mod report;

pub use report::TestRunState;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::runtime::TaskServiceGpuiExt as _;
use gpui_kit::{Context, Entity};
use keyide_platform::application::Project;
use keyide_platform::tasks::{TaskHandle, TaskOutcome};
use keyide_platform::test_runner::{
    self, TestEvent, TestEventSink, TestResult, TestRunReport as PlatformTestRunReport,
    TestRunSummary, TestRunner, TestRunnerCapabilities,
};

use super::run::{ProjectExecutionTasks, restricted_execution};
use report::{CollectedTestRun, RegisteredSuite, render_report_lines, test_error_to_task};

pub struct TestRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    tasks: Option<ProjectExecutionTasks>,
    run: Option<Entity<crate::runtime::run::RunRuntime>>,
    runners: Vec<Arc<dyn TestRunner>>,
    suites: Vec<RegisteredSuite>,
    state: TestRunState,
    results: Vec<TestResult>,
    summary: Option<TestRunSummary>,
    report_tree: Option<PlatformTestRunReport>,
    generation: u64,
    _discover_task: Option<TaskHandle<Vec<RegisteredSuite>>>,
    _run_task: Option<TaskHandle<CollectedTestRun>>,
}

impl TestRuntime {
    pub fn new_with_run(
        run: Option<Entity<crate::runtime::run::RunRuntime>>,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            root: None,
            project: None,
            tasks: None,
            run,
            runners: Vec::new(),
            suites: Vec::new(),
            state: TestRunState::Idle,
            results: Vec::new(),
            summary: None,
            report_tree: None,
            generation: 0,
            _discover_task: None,
            _run_task: None,
        }
    }

    #[allow(dead_code)] // 测试与后续测试面板读取入口
    pub fn state(&self) -> &TestRunState {
        &self.state
    }

    #[allow(dead_code)]
    pub fn suite_count(&self) -> usize {
        self.suites.len()
    }

    #[allow(dead_code)]
    pub fn suite_names(&self) -> Vec<String> {
        self.suites
            .iter()
            .map(|entry| entry.suite.name.clone())
            .collect()
    }

    #[allow(dead_code)]
    pub fn case_names(&self) -> Vec<String> {
        self.suites
            .iter()
            .flat_map(|entry| entry.suite.cases.iter().map(|case| case.name.clone()))
            .collect()
    }

    #[allow(dead_code)]
    pub fn results(&self) -> &[TestResult] {
        &self.results
    }

    #[allow(dead_code)]
    pub fn summary(&self) -> Option<&TestRunSummary> {
        self.summary.as_ref()
    }

    /// 最近一次运行构建的树形报告（含嵌套套件、用例结果与各层汇总）。
    #[allow(dead_code)]
    pub fn report_tree(&self) -> Option<&PlatformTestRunReport> {
        self.report_tree.as_ref()
    }

    #[allow(dead_code)]
    pub fn runner_names(&self) -> Vec<&'static str> {
        self.runners
            .iter()
            .map(|runner| runner.display_name())
            .collect()
    }

    /// 当前 runner 的能力声明（id + capabilities），供 UI/测试选择展示方式。
    #[allow(dead_code)]
    pub fn runner_capabilities(&self) -> Vec<(&'static str, TestRunnerCapabilities)> {
        self.runners
            .iter()
            .map(|runner| (runner.id(), runner.capabilities()))
            .collect()
    }

    pub fn is_running(&self) -> bool {
        matches!(
            self.state,
            TestRunState::Running { .. } | TestRunState::Discovering
        )
    }

    /// 打开/切换工程：读取项目设置 `test.command` 并合并 `TEST_RUNNER_EP` runner，后台发现测试套件。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.generation = self.generation.wrapping_add(1);
        self._discover_task = None;
        self._run_task = None;
        let root = root.and_then(|_| project.root().map(Path::to_path_buf));
        self.root = root.clone();
        if self.project.as_ref().map(Project::id) != Some(project.id()) {
            self.tasks = project
                .is_folder()
                .then(|| ProjectExecutionTasks::new(project, "测试"));
        }
        self.project = Some(project.clone());
        self.runners.clear();
        self.suites.clear();
        self.results.clear();
        self.summary = None;
        self.report_tree = None;
        self.state = TestRunState::Idle;
        let Some(root) = root.filter(|_| project.is_trusted()) else {
            cx.notify();
            return;
        };
        self.runners = test_runner::runners_for_project(project.application(), project);
        if self.runners.is_empty() {
            self.state = TestRunState::Ready;
            cx.notify();
            return;
        }
        self.state = TestRunState::Discovering;
        self.spawn_discover(root, cx);
        cx.notify();
    }

    pub(crate) fn trust_changed(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let Some(message) = restricted_execution(&project) else {
            self.reload_project(cx);
            return;
        };
        self.generation = self.generation.wrapping_add(1);
        self._discover_task = None;
        self._run_task = None;
        self.runners.clear();
        self.suites.clear();
        if let TestRunState::Running { name } = &self.state
            && let Some(run) = &self.run
        {
            run.update(cx, |run, cx| {
                run.fail_external_task(&format!("测试 {name}"), message, cx);
            });
        }
        self.state = match self.state {
            TestRunState::Discovering | TestRunState::Running { .. } | TestRunState::Cancelled => {
                TestRunState::Cancelled
            }
            _ => TestRunState::Idle,
        };
        cx.notify();
    }

    /// 重新读取工程级测试设置并重新发现套件；设置页保存 `test.command` 后调用。
    pub fn reload_project(&mut self, cx: &mut Context<Self>) {
        if let (Some(root), Some(project)) = (self.root.clone(), self.project.clone()) {
            self.open_project(Some(root), &project, cx);
        }
    }

    fn spawn_discover(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let Some(tasks) = self.tasks.as_ref() else {
            return;
        };
        let tasks = tasks.service();
        let runners = self.runners.clone();
        let generation = self.generation;
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            "发现测试",
            move |cancel, progress| async move {
                progress.set_stage("发现测试");
                let mut found = Vec::new();
                for runner in runners {
                    cancel.check()?;
                    let suites = runner
                        .discover(&root, &cancel)
                        .map_err(test_error_to_task)?;
                    for suite in suites {
                        found.push(RegisteredSuite {
                            runner: runner.clone(),
                            suite,
                        });
                    }
                }
                Ok(found)
            },
            move |app, result, outcome| {
                let found = result.cloned();
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    TaskOutcome::Cancelled => Some("测试发现已取消".to_string()),
                    _ => None,
                };
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.generation != generation {
                        return;
                    }
                    match found {
                        Some(entries) => {
                            runtime.suites = entries;
                            runtime.state = TestRunState::Ready;
                        }
                        None => {
                            runtime.suites.clear();
                            runtime.state = TestRunState::Failed {
                                message: failure.unwrap_or_else(|| "测试发现失败".to_string()),
                            };
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._discover_task = Some(handle);
    }

    /// 运行全部已发现的测试套件；复用 Run 控制台展示结果与汇总。
    pub fn run_tests(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some(message) = self.project.as_ref().and_then(restricted_execution) {
            return Err(message.to_string());
        }
        if self.is_running() {
            return Err("测试正在发现或运行中".to_string());
        }
        if self.suites.is_empty() {
            let message = if self.runners.is_empty() {
                "当前工程没有测试运行器（可在工程设置 test.command 配置测试命令）".to_string()
            } else {
                "没有可运行的测试套件".to_string()
            };
            self.state = TestRunState::Failed {
                message: message.clone(),
            };
            cx.notify();
            return Err(message);
        }
        let Some(root) = self.root.clone() else {
            return Err("没有打开的工程".to_string());
        };
        let Some(tasks) = self.tasks.as_ref() else {
            return Err("测试运行时未绑定工程".to_string());
        };
        let tasks = tasks.service();
        let label = self.suites[0].suite.name.clone();
        if let Some(run) = self.run.clone() {
            run.update(cx, |run, cx| run.begin_external_task(&label, "测试", cx))?;
        }
        let entries = self.suites.clone();
        let generation = self.generation;
        let label_for_task = label.clone();
        self.results.clear();
        self.summary = None;
        self.report_tree = None;
        self.state = TestRunState::Running { name: label };
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            "运行测试",
            move |cancel, progress| async move {
                progress.set_stage("运行测试");
                let mut report = CollectedTestRun {
                    summary: TestRunSummary::default(),
                    results: Vec::new(),
                };
                let total_cases: u64 = entries
                    .iter()
                    .map(|entry| entry.suite.cases.len() as u64)
                    .sum();
                let mut done = 0u64;
                for entry in entries {
                    cancel.check()?;
                    let events = Arc::new(Mutex::new(Vec::new()));
                    let sink: TestEventSink = {
                        let events = events.clone();
                        Arc::new(move |event| {
                            if let Ok(mut guard) = events.lock() {
                                guard.push(event);
                            }
                        })
                    };
                    let summary = entry
                        .runner
                        .run(&root, &entry.suite, &cancel, &progress, &sink)
                        .map_err(test_error_to_task)?;
                    report.summary.total += summary.total;
                    report.summary.passed += summary.passed;
                    report.summary.failed += summary.failed;
                    report.summary.skipped += summary.skipped;
                    report.summary.cancelled += summary.cancelled;
                    if let Ok(events) = events.lock() {
                        for event in events.iter() {
                            if let TestEvent::CaseFinished(result) = event {
                                report.results.push(result.clone());
                            }
                        }
                    }
                    done += summary.total as u64;
                    progress.set_progress(done, Some(total_cases.max(1)));
                    cancel.check()?;
                }
                Ok(report)
            },
            move |app, result, outcome| {
                let report = result.cloned();
                let cancelled = matches!(outcome, TaskOutcome::Cancelled);
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    TaskOutcome::Cancelled => Some("测试已取消".to_string()),
                    _ => None,
                };
                let label = label_for_task.clone();
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.generation != generation {
                        return;
                    }
                    match report {
                        Some(report) => {
                            runtime.results = report.results.clone();
                            runtime.summary = Some(report.summary.clone());
                            let suites: Vec<keyide_platform::test_runner::TestSuite> = runtime
                                .suites
                                .iter()
                                .map(|entry| entry.suite.clone())
                                .collect();
                            let tree = PlatformTestRunReport::build(&suites, &report.results);
                            runtime.report_tree = Some(tree.clone());
                            let lines = render_report_lines(&tree);
                            runtime.state = TestRunState::Finished {
                                summary: report.summary.clone(),
                            };
                            if let Some(run) = runtime.run.clone() {
                                run.update(cx, |run, cx| {
                                    for (stream, text) in lines {
                                        run.append_console(stream, &text, cx);
                                    }
                                    run.finish_external_task(&label, &report.summary, cx);
                                });
                            }
                        }
                        None => {
                            let message = failure
                                .clone()
                                .unwrap_or_else(|| "测试运行失败".to_string());
                            runtime.results.clear();
                            runtime.summary = None;
                            runtime.report_tree = None;
                            runtime.state = if cancelled {
                                TestRunState::Cancelled
                            } else {
                                TestRunState::Failed {
                                    message: message.clone(),
                                }
                            };
                            if let Some(run) = runtime.run.clone() {
                                run.update(cx, |run, cx| {
                                    run.fail_external_task(&format!("测试 {label}"), &message, cx);
                                });
                            }
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._run_task = Some(handle);
        cx.notify();
        Ok(())
    }

    /// 请求取消当前发现/运行任务（命令 runner 通过 ProcessService 取消回调立即终止进程树）。
    pub fn cancel(&mut self, _cx: &mut Context<Self>) {
        if let Some(task) = &self._discover_task {
            task.cancel();
        }
        if let Some(task) = &self._run_task {
            task.cancel();
        }
    }
}

impl crate::runtime::window_services::WindowService for TestRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        TestRuntime::open_project(self, root, project, cx);
    }
}
