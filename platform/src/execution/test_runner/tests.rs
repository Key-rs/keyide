use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::*;
use crate::plugin::{Plugin, PluginDescriptor};

struct FakeRunner {
    cancel_after: Option<usize>,
    log: Arc<Mutex<Vec<TestEvent>>>,
}

impl TestRunner for FakeRunner {
    fn id(&self) -> &'static str {
        "fake-tests"
    }

    fn display_name(&self) -> &'static str {
        "Fake Tests"
    }

    fn capabilities(&self) -> TestRunnerCapabilities {
        TestRunnerCapabilities {
            parallel: true,
            filtering: true,
            tree_suites: true,
            cancellation: true,
        }
    }

    fn discover(
        &self,
        project_root: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<TestSuite>, TestRunError> {
        if cancel.is_cancelled() {
            return Err(TestRunError::Cancelled);
        }
        Ok(vec![TestSuite::new(
            "suite",
            "Fake 套件",
            vec![
                TestCase::new("a", "通过用例").with_location(project_root.join("tests/a.rs"), 3),
                TestCase::new("b", "失败用例"),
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
        let send = |event: TestEvent| {
            self.log.lock().unwrap().push(event.clone());
            emit(event);
        };
        send(TestEvent::SuiteStarted {
            suite_id: suite.id.clone(),
        });
        for (index, case) in suite.cases.iter().enumerate() {
            if cancel.is_cancelled() || self.cancel_after.is_some_and(|limit| index >= limit) {
                return Err(TestRunError::Cancelled);
            }
            progress.set_stage(format!("运行 {}", case.name));
            progress.set_progress(index as u64, Some(suite.cases.len() as u64));
            send(TestEvent::CaseStarted {
                case_id: case.id.clone(),
            });
            let result = if case.id == "b" {
                TestResult::failed(case.id.clone(), "断言失败")
            } else {
                TestResult::passed(case.id.clone(), 12)
            };
            summary.record(&result.status);
            send(TestEvent::CaseFinished(result));
        }
        send(TestEvent::SuiteFinished {
            suite_id: suite.id.clone(),
        });
        Ok(summary)
    }
}

struct FakePlugin(Arc<dyn TestRunner>);

impl Plugin for FakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.fake-tests", "Fake Tests", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute(host, 0, self.0.clone());
    }
}

#[test]
fn summary_counts_each_status_and_reports_failure_or_cancel() {
    let mut summary = TestRunSummary::default();
    summary.record(&TestStatus::Passed);
    summary.record(&TestStatus::Failed {
        message: "bad".into(),
    });
    summary.record(&TestStatus::Skipped);
    summary.record(&TestStatus::Cancelled);
    assert_eq!(summary.total, 4);
    assert_eq!(summary.passed, 1);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.skipped, 1);
    assert_eq!(summary.cancelled, 1);
    assert!(!summary.succeeded());
    assert!(
        TestRunSummary {
            passed: 1,
            total: 1,
            ..Default::default()
        }
        .succeeded()
    );
}

#[test]
fn plugin_contributed_runner_discovers_and_emits_ordered_events() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let app = crate::Application::new(
        std::env::temp_dir().join(format!("keyide-test-runner-{}", std::process::id())),
    );
    app.extensions()
        .declare(&TEST_RUNNER_EP)
        .expect("声明测试运行器扩展点");
    let runner: Arc<dyn TestRunner> = Arc::new(FakeRunner {
        cancel_after: None,
        log: log.clone(),
    });
    let plugin = FakePlugin(runner.clone());
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let runners = runners(&app);
    assert_eq!(runners.len(), 1);
    assert_eq!(runners[0].display_name(), "Fake Tests");
    assert_eq!(
        runners[0].capabilities(),
        TestRunnerCapabilities {
            parallel: true,
            filtering: true,
            tree_suites: true,
            cancellation: true,
        }
    );

    let root = PathBuf::from("D:/demo");
    let cancel = CancelToken::new();
    let suites = runners[0].discover(&root, &cancel).expect("发现套件");
    assert_eq!(suites.len(), 1);
    assert_eq!(suites[0].cases[1].name, "失败用例");

    let progress = ProgressReporter::new();
    let (sink, mut stream) = TestEventStream::channel();
    let summary = runners[0]
        .run(&root, &suites[0], &cancel, &progress, &sink)
        .expect("运行套件");
    assert_eq!(summary.total, 2);
    assert_eq!(summary.passed, 1);
    assert_eq!(summary.failed, 1);
    assert!(!summary.succeeded());
    assert_eq!(progress.snapshot().total, Some(2));

    let events = log.lock().unwrap().clone();
    assert_eq!(events.len(), 6);
    assert!(matches!(events[0], TestEvent::SuiteStarted { .. }));
    assert!(matches!(events[1], TestEvent::CaseStarted { .. }));
    assert!(
        matches!(&events[2], TestEvent::CaseFinished(result) if result.status == TestStatus::Passed)
    );
    assert!(
        matches!(&events[4], TestEvent::CaseFinished(result) if matches!(result.status, TestStatus::Failed { .. }))
    );
    assert!(matches!(events[5], TestEvent::SuiteFinished { .. }));

    // 事件确实送入异步流（供产品前台任务消费）。
    let received = futures::executor::block_on(stream.next()).expect("第一事件");
    assert_eq!(received, events[0]);
}

#[test]
fn cancel_stops_runner_with_cancelled_error() {
    let runner = FakeRunner {
        cancel_after: Some(1),
        log: Arc::new(Mutex::new(Vec::new())),
    };
    let suite = TestSuite::new(
        "suite",
        "Fake 套件",
        vec![TestCase::new("a", "一"), TestCase::new("b", "二")],
    );
    let progress = ProgressReporter::new();
    let (sink, _stream) = TestEventStream::channel();
    let error = runner
        .run(
            &PathBuf::from("D:/demo"),
            &suite,
            &CancelToken::new(),
            &progress,
            &sink,
        )
        .expect_err("应在第二个用例前取消");
    assert_eq!(error, TestRunError::Cancelled);
    assert_eq!(error.to_string(), "测试运行已取消");

    let cancel = CancelToken::new();
    cancel.cancel();
    assert_eq!(
        runner
            .discover(&PathBuf::from("D:/demo"), &cancel)
            .expect_err("已取消时发现应失败"),
        TestRunError::Cancelled
    );
}

#[test]
fn tree_report_aggregates_nested_suites_and_matches_results_by_case_id() {
    let inner = TestSuite::new(
        "inner",
        "内层",
        vec![TestCase::new("inner.case", "内层用例")],
    )
    .with_suites(vec![TestSuite::new(
        "leaf",
        "叶子",
        vec![TestCase::new("leaf.case", "叶子用例")],
    )]);
    let root = TestSuite::new("root", "根套件", vec![TestCase::new("root.case", "根用例")])
        .with_suites(vec![inner]);
    let results = vec![
        TestResult::passed("root.case", 10),
        TestResult::failed("inner.case", "失败"),
        TestResult::cancelled("leaf.case"),
    ];
    let report = TestRunReport::build(&[root], &results);
    assert_eq!(report.summary.total, 3);
    assert_eq!(report.summary.passed, 1);
    assert_eq!(report.summary.failed, 1);
    assert_eq!(report.summary.cancelled, 1);
    let root_report = &report.suites[0];
    assert_eq!(root_report.name, "根套件");
    assert_eq!(root_report.summary.total, 3);
    assert_eq!(
        root_report.cases[0].result.as_ref().unwrap().status,
        TestStatus::Passed
    );
    let inner_report = &root_report.suites[0];
    assert_eq!(inner_report.name, "内层");
    assert_eq!(inner_report.summary.total, 2);
    assert_eq!(inner_report.suites[0].name, "叶子");
    assert_eq!(report.results().len(), 3);
}

#[test]
fn provider_creates_project_scoped_runners_and_merges_with_direct_contributions() {
    struct ProjectProvider;

    impl TestRunnerProvider for ProjectProvider {
        fn id(&self) -> &'static str {
            "project-provider"
        }
        fn display_name(&self) -> &'static str {
            "Project Provider"
        }
        fn runners(&self, _project: &Project) -> Vec<Arc<dyn TestRunner>> {
            vec![Arc::new(FakeRunner {
                cancel_after: None,
                log: Arc::new(Mutex::new(Vec::new())),
            })]
        }
    }

    struct ProviderPlugin(Arc<dyn TestRunner>);

    impl Plugin for ProviderPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("example.provider-tests", "Provider Tests", "0.1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_provider(host, 0, Arc::new(ProjectProvider));
            contribute(host, 10, self.0.clone());
        }
    }

    let config = std::env::temp_dir().join(format!("keyide-test-provider-{}", std::process::id()));
    let app = crate::Application::new(&config);
    declare_extensions(&app).expect("声明测试运行器扩展点");
    let direct: Arc<dyn TestRunner> = Arc::new(FakeRunner {
        cancel_after: None,
        log: Arc::new(Mutex::new(Vec::new())),
    });
    let report = app.load_plugins(&[&ProviderPlugin(direct)]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let project = app.open_project("provider-demo");
    let names: Vec<_> = runners_for_project(&app, &project)
        .into_iter()
        .map(|runner| runner.id())
        .collect();
    assert_eq!(names, vec!["fake-tests", "fake-tests"]);
    assert_eq!(runners(&app).len(), 1);
}
