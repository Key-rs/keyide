//! 产品测试运行时测试：命令 runner 真实执行、EP runner 合并、Run 控制台输出与降级。

use super::*;
use crate::plugins::platform::CommandTestRunner;
use gpui_kit::TestAppContext;
use keyide_platform::execution::RunConfiguration;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::tasks::{CancelToken, ProgressReporter};
use keyide_platform::test_runner::{
    TestCase, TestEvent, TestEventSink, TestResult, TestRunError, TestRunSummary, TestRunner,
    TestRunnerCapabilities, TestStatus, TestSuite,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn temp_root(tag: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-test-runtime-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

fn shell_config(id: &str, name: &str, script: &str) -> RunConfiguration {
    #[cfg(windows)]
    {
        RunConfiguration::new(id, name, "cmd").with_args(["/C", script])
    }
    #[cfg(not(windows))]
    {
        RunConfiguration::new(id, name, "sh").with_args(["-c", script])
    }
}

fn collect_events() -> (TestEventSink, Arc<Mutex<Vec<TestEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink: TestEventSink = {
        let events = events.clone();
        Arc::new(move |event| {
            if let Ok(mut guard) = events.lock() {
                guard.push(event);
            }
        })
    };
    (sink, events)
}

#[test]
fn command_runner_executes_real_command_and_reports_pass_fail_missing_and_cancel() {
    let root = std::env::temp_dir();
    let cancel = CancelToken::new();
    let progress = ProgressReporter::new();

    let runner = CommandTestRunner::new(shell_config("cmd", "命令套件", "echo hello-test"));
    let suites = runner.discover(&root, &cancel).expect("发现套件");
    assert_eq!(suites.len(), 1);
    assert_eq!(suites[0].name, "命令套件");
    assert_eq!(suites[0].cases[0].name, "命令套件");

    let (sink, events) = collect_events();
    let summary = runner
        .run(&root, &suites[0], &cancel, &progress, &sink)
        .expect("运行命令测试");
    assert_eq!(summary.total, 1);
    assert_eq!(summary.passed, 1);
    assert_eq!(summary.failed, 0);
    assert!(summary.succeeded());
    let events = events.lock().expect("events").clone();
    assert_eq!(events.len(), 4);
    assert!(matches!(events[0], TestEvent::SuiteStarted { .. }));
    assert!(matches!(events[1], TestEvent::CaseStarted { .. }));
    assert!(matches!(
        &events[2],
        TestEvent::CaseFinished(result)
            if result.status == TestStatus::Passed && result.output.contains("hello-test")
    ));
    assert!(matches!(events[3], TestEvent::SuiteFinished { .. }));

    let failing = CommandTestRunner::new(shell_config("cmd", "失败命令", "exit 3"));
    let suites = failing.discover(&root, &cancel).expect("发现失败套件");
    let (sink, _events) = collect_events();
    let summary = failing
        .run(&root, &suites[0], &cancel, &progress, &sink)
        .expect("失败命令也返回汇总");
    assert_eq!(summary.failed, 1);
    assert!(!summary.succeeded());
    assert_eq!(progress.snapshot().total, Some(1));

    let missing = CommandTestRunner::new(RunConfiguration::new(
        "missing",
        "缺失程序",
        "keyide-no-such-test-program-xyz",
    ));
    let suites = missing.discover(&root, &cancel).expect("发现缺失程序套件");
    let (sink, events) = collect_events();
    let summary = missing
        .run(&root, &suites[0], &cancel, &progress, &sink)
        .expect("缺失程序记失败用例");
    assert_eq!(summary.failed, 1);
    let events = events.lock().expect("events").clone();
    assert!(matches!(
        &events[2],
        TestEvent::CaseFinished(result)
            if matches!(&result.status, TestStatus::Failed { message } if message.contains("无法启动"))
    ));

    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        runner.discover(&root, &cancelled),
        Err(TestRunError::Cancelled)
    );
    let (sink, _events) = collect_events();
    assert_eq!(
        runner.run(&root, &suites[0], &cancelled, &progress, &sink),
        Err(TestRunError::Cancelled)
    );
}

struct FakeRunner;

impl TestRunner for FakeRunner {
    fn id(&self) -> &'static str {
        "fake-tests"
    }

    fn display_name(&self) -> &'static str {
        "Fake 测试"
    }

    fn discover(
        &self,
        _project_root: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<TestSuite>, TestRunError> {
        if cancel.is_cancelled() {
            return Err(TestRunError::Cancelled);
        }
        Ok(vec![TestSuite::new(
            "fake",
            "Fake 套件",
            vec![
                TestCase::new("pass", "用例通过"),
                TestCase::new("fail", "用例失败"),
            ],
        )])
    }

    fn run(
        &self,
        _project_root: &Path,
        suite: &TestSuite,
        cancel: &CancelToken,
        progress: &ProgressReporter,
        emit: &TestEventSink,
    ) -> Result<TestRunSummary, TestRunError> {
        let mut summary = TestRunSummary::default();
        emit(TestEvent::SuiteStarted {
            suite_id: suite.id.clone(),
        });
        for (index, case) in suite.cases.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(TestRunError::Cancelled);
            }
            progress.set_progress(index as u64, Some(suite.cases.len() as u64));
            emit(TestEvent::CaseStarted {
                case_id: case.id.clone(),
            });
            let result = if case.id == "fail" {
                TestResult {
                    case_id: case.id.clone(),
                    status: TestStatus::Failed {
                        message: "断言失败".into(),
                    },
                    duration_ms: 3,
                    output: "boom".into(),
                }
            } else {
                TestResult {
                    case_id: case.id.clone(),
                    status: TestStatus::Passed,
                    duration_ms: 2,
                    output: "ok-output".into(),
                }
            };
            summary.record(&result.status);
            emit(TestEvent::CaseFinished(result));
        }
        emit(TestEvent::SuiteFinished {
            suite_id: suite.id.clone(),
        });
        Ok(summary)
    }
}

struct FakePlugin;

impl Plugin for FakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.fake-tests", "Fake Tests", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        keyide_platform::test_runner::contribute(host, 0, Arc::new(FakeRunner));
    }
}

struct EmptyRunner;

impl TestRunner for EmptyRunner {
    fn id(&self) -> &'static str {
        "empty-tests"
    }

    fn display_name(&self) -> &'static str {
        "Empty 测试"
    }

    fn discover(
        &self,
        _project_root: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<TestSuite>, TestRunError> {
        if cancel.is_cancelled() {
            return Err(TestRunError::Cancelled);
        }
        Ok(Vec::new())
    }

    fn run(
        &self,
        _project_root: &Path,
        _suite: &TestSuite,
        _cancel: &CancelToken,
        _progress: &ProgressReporter,
        _emit: &TestEventSink,
    ) -> Result<TestRunSummary, TestRunError> {
        Ok(TestRunSummary::default())
    }
}

struct EmptyPlugin;

impl Plugin for EmptyPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.empty-tests", "Empty Tests", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        keyide_platform::test_runner::contribute(host, 0, Arc::new(EmptyRunner));
    }
}

#[gpui_kit::test]
fn test_runtime_merges_ep_and_command_runners_and_writes_run_console(cx: &mut TestAppContext) {
    let (root, config) = temp_root("merge");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&FakePlugin])
            .expect("装配测试运行时");
    });
    cx.run_until_parked();

    let tests = cx.update(|cx| crate::workspace_session::tests(cx).expect("测试运行时"));
    cx.read(|cx| {
        let tests = tests.read(cx);
        assert_eq!(tests.suite_count(), 1);
        assert_eq!(tests.suite_names(), vec!["Fake 套件"]);
        assert_eq!(tests.runner_names(), vec!["Fake 测试"]);
        assert_eq!(tests.state(), &TestRunState::Ready);
    });

    // 配置项目命令 runner：重新打开工程后两个 runner 的套件都进入发现结果。
    cx.update(|cx| {
        let project = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone();
        project
            .settings()
            .save_json(
                TEST_COMMAND_KEY,
                &shell_config("cmd-suite", "命令套件", "echo cmd-ok"),
            )
            .expect("保存测试命令");
        tests.update(cx, |tests, cx| {
            tests.open_project(Some(root.clone()), &project, cx);
        });
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let tests = tests.read(cx);
        assert_eq!(tests.suite_count(), 2);
        assert_eq!(tests.suite_names(), vec!["命令套件", "Fake 套件"]);
        assert_eq!(tests.runner_names(), vec!["命令测试", "Fake 测试"]);
        assert_eq!(tests.case_names(), vec!["命令套件", "用例通过", "用例失败"]);
    });

    cx.update(|cx| {
        tests.update(cx, |tests, cx| {
            assert_eq!(tests.run_tests(cx), Ok(()));
        });
    });
    cx.run_until_parked();

    cx.read(|cx| {
        let tests = tests.read(cx);
        assert!(matches!(
            tests.state(),
            TestRunState::Finished { summary }
                if summary.total == 3 && summary.passed == 2 && summary.failed == 1
        ));
        assert_eq!(tests.results().len(), 3);
        assert_eq!(tests.results()[0].status, TestStatus::Passed);
        assert!(tests.results()[0].output.contains("cmd-ok"));
        assert_eq!(tests.results()[1].status, TestStatus::Passed);
        assert!(matches!(
            &tests.results()[2].status,
            TestStatus::Failed { message } if message == "断言失败"
        ));
        let summary = tests.summary().expect("汇总");
        assert_eq!((summary.total, summary.passed, summary.failed), (3, 2, 1));
    });

    let run = cx.update(|cx| crate::workspace_session::run(cx).expect("Run 运行时"));
    cx.read(|cx| {
        let run = run.read(cx);
        assert_eq!(
            run.status(),
            &crate::run::RunStatus::Exited {
                config_name: "测试 命令套件".into(),
                code: Some(1),
            }
        );
        let text = run.console().text();
        for needle in [
            "测试 命令套件",
            "✓ 命令套件",
            "cmd-ok",
            "✓ 用例通过",
            "ok-output",
            "✗ 用例失败：断言失败",
            "boom",
            "测试结束：通过 2 · 失败 1 · 跳过 0 · 取消 0",
        ] {
            assert!(text.contains(needle), "Run 控制台缺 {needle:?}：{text}");
        }
    });

    // 已有真实运行进程时拒绝启动测试。
    cx.update(|cx| {
        run.update(cx, |run, cx| run.test_begin_run("demo", 7, cx));
        let error = tests
            .update(cx, |tests, cx| tests.run_tests(cx))
            .expect_err("运行中不该启动测试");
        assert!(error.contains("已有运行中的配置"), "{error}");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn run_tests_degrades_visibly_without_runner_or_suites(cx: &mut TestAppContext) {
    let (root, config) = temp_root("none");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[])
            .expect("装配无 runner 工程");
    });
    cx.run_until_parked();
    let tests = cx.update(|cx| crate::workspace_session::tests(cx).expect("测试运行时"));
    cx.update(|cx| {
        tests.update(cx, |tests, cx| {
            assert!(tests.runner_names().is_empty());
            assert_eq!(tests.suite_count(), 0);
            assert_eq!(tests.state(), &TestRunState::Ready);
            let error = tests.run_tests(cx).expect_err("无 runner 应失败");
            assert!(error.contains("没有测试运行器"), "{error}");
            assert!(matches!(tests.state(), TestRunState::Failed { message } if message == &error));
        });
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();

    // 有 runner 但没有发现任何测试套件：允许发现，运行时给出"没有可运行的测试套件"。
    let (root, config) = temp_root("empty");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&EmptyPlugin])
            .expect("装配空 runner 工程");
    });
    cx.run_until_parked();
    let tests = cx.update(|cx| crate::workspace_session::tests(cx).expect("测试运行时"));
    cx.read(|cx| {
        let tests = tests.read(cx);
        assert_eq!(tests.runner_names(), vec!["Empty 测试"]);
        assert_eq!(tests.suite_count(), 0);
        assert_eq!(tests.state(), &TestRunState::Ready);
    });
    cx.update(|cx| {
        tests.update(cx, |tests, cx| {
            let error = tests.run_tests(cx).expect_err("无套件应失败");
            assert!(error.contains("没有可运行的测试套件"), "{error}");
        });
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

struct NestedRunner;

impl TestRunner for NestedRunner {
    fn id(&self) -> &'static str {
        "nested-tests"
    }

    fn display_name(&self) -> &'static str {
        "Nested Tests"
    }

    fn capabilities(&self) -> TestRunnerCapabilities {
        TestRunnerCapabilities {
            parallel: false,
            filtering: false,
            tree_suites: true,
            cancellation: true,
        }
    }

    fn discover(
        &self,
        _project_root: &Path,
        _cancel: &CancelToken,
    ) -> Result<Vec<TestSuite>, TestRunError> {
        Ok(vec![
            TestSuite::new("root", "根套件", vec![TestCase::new("root.case", "根用例")])
                .with_suites(vec![TestSuite::new(
                    "child",
                    "子套件",
                    vec![TestCase::new("child.case", "子用例")],
                )]),
        ])
    }

    fn run(
        &self,
        _project_root: &Path,
        suite: &TestSuite,
        _cancel: &CancelToken,
        _progress: &ProgressReporter,
        emit: &TestEventSink,
    ) -> Result<TestRunSummary, TestRunError> {
        let mut summary = TestRunSummary::default();
        emit(TestEvent::SuiteStarted {
            suite_id: suite.id.clone(),
        });
        emit(TestEvent::CaseStarted {
            case_id: "root.case".into(),
        });
        let root_result = TestResult::passed("root.case", 5);
        summary.record(&root_result.status);
        emit(TestEvent::CaseFinished(root_result));
        let child = &suite.suites[0];
        emit(TestEvent::SuiteStarted {
            suite_id: child.id.clone(),
        });
        emit(TestEvent::CaseStarted {
            case_id: "child.case".into(),
        });
        let child_result = TestResult::failed("child.case", "子用例失败");
        summary.record(&child_result.status);
        emit(TestEvent::CaseFinished(child_result));
        emit(TestEvent::SuiteFinished {
            suite_id: child.id.clone(),
        });
        emit(TestEvent::SuiteFinished {
            suite_id: suite.id.clone(),
        });
        Ok(summary)
    }
}

struct NestedPlugin;

impl Plugin for NestedPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.nested-tests", "Nested Tests", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        keyide_platform::test_runner::contribute(host, 0, Arc::new(NestedRunner));
    }
}

#[gpui_kit::test]
fn nested_runner_capabilities_and_tree_report_drive_indented_console(cx: &mut TestAppContext) {
    let (root, config) = temp_root("nested-tree");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[&NestedPlugin])
            .expect("装配树形测试 runner");
    });
    cx.run_until_parked();
    let tests = cx.update(|cx| crate::workspace_session::tests(cx).expect("测试运行时"));
    cx.read(|cx| {
        let tests = tests.read(cx);
        let capabilities = tests.runner_capabilities();
        assert!(capabilities.iter().any(|(id, capabilities)| {
            *id == "nested-tests" && capabilities.tree_suites && capabilities.cancellation
        }));
    });
    cx.update(|cx| {
        tests.update(cx, |tests, cx| {
            tests.run_tests(cx).expect("运行嵌套测试");
        });
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let tests = tests.read(cx);
        assert!(matches!(
            tests.state(),
            TestRunState::Finished { summary }
                if summary.total == 2 && summary.passed == 1 && summary.failed == 1
        ));
        let tree = tests.report_tree().expect("树形报告");
        assert_eq!(tree.suites.len(), 1);
        assert_eq!(tree.suites[0].name, "根套件");
        assert_eq!(tree.suites[0].suites.len(), 1);
        assert_eq!(tree.suites[0].suites[0].name, "子套件");
        assert_eq!(tree.suites[0].suites[0].summary.failed, 1);
        assert_eq!(tree.results().len(), 2);
    });
    let run = cx.update(|cx| crate::workspace_session::run(cx).expect("Run 运行时"));
    cx.read(|cx| {
        let text = run.read(cx).console().text();
        assert!(text.contains("▸ 根套件"), "{text}");
        assert!(text.contains("  ▸ 子套件"), "{text}");
        assert!(text.contains("✓ 根用例"), "{text}");
        assert!(text.contains("  ✗ 子用例：子用例失败"), "{text}");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
