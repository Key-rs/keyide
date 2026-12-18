//! 测试运行框架（P5）：测试套件/用例模型、结果汇总、事件流与 `TestRunner` 扩展点。
//!
//! 具体测试发现/执行由插件贡献的 `TestRunner` 实现；平台只定义中性模型、取消协作、
//! 结果汇总与事件回调，不绑定具体测试框架或进程协议。

#[cfg(test)]
mod tests;

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::channel::mpsc;

use crate::application::{Application, Project};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::tasks::{CancelToken, ProgressReporter};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestCase {
    pub id: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub line: Option<u32>,
}

impl TestCase {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            path: None,
            line: None,
        }
    }

    pub fn with_location(mut self, path: impl Into<PathBuf>, line: u32) -> Self {
        self.path = Some(path.into());
        self.line = Some(line);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestSuite {
    pub id: String,
    pub name: String,
    pub cases: Vec<TestCase>,
    /// 嵌套子套件（供支持树形发现的 runner 使用；空时保持平面套件）。
    pub suites: Vec<TestSuite>,
}

impl TestSuite {
    pub fn new(id: impl Into<String>, name: impl Into<String>, cases: Vec<TestCase>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            cases,
            suites: Vec::new(),
        }
    }

    pub fn with_suites(mut self, suites: impl IntoIterator<Item = TestSuite>) -> Self {
        self.suites = suites.into_iter().collect();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestStatus {
    Passed,
    Failed { message: String },
    Skipped,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestResult {
    pub case_id: String,
    pub status: TestStatus,
    pub duration_ms: u64,
    pub output: String,
}

impl TestResult {
    pub fn passed(case_id: impl Into<String>, duration_ms: u64) -> Self {
        Self {
            case_id: case_id.into(),
            status: TestStatus::Passed,
            duration_ms,
            output: String::new(),
        }
    }

    pub fn failed(case_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            case_id: case_id.into(),
            status: TestStatus::Failed {
                message: message.into(),
            },
            duration_ms: 0,
            output: String::new(),
        }
    }

    pub fn cancelled(case_id: impl Into<String>) -> Self {
        Self {
            case_id: case_id.into(),
            status: TestStatus::Cancelled,
            duration_ms: 0,
            output: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestRunSummary {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub cancelled: usize,
}

impl TestRunSummary {
    pub fn record(&mut self, status: &TestStatus) {
        self.total += 1;
        match status {
            TestStatus::Passed => self.passed += 1,
            TestStatus::Failed { .. } => self.failed += 1,
            TestStatus::Skipped => self.skipped += 1,
            TestStatus::Cancelled => self.cancelled += 1,
        }
    }

    pub fn merge(&mut self, other: &Self) {
        self.total += other.total;
        self.passed += other.passed;
        self.failed += other.failed;
        self.skipped += other.skipped;
        self.cancelled += other.cancelled;
    }

    pub fn succeeded(&self) -> bool {
        self.failed == 0 && self.cancelled == 0
    }
}

/// 测试运行器能力声明；产品可据此展示/选择树形报告、并发或过滤能力。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestRunnerCapabilities {
    pub parallel: bool,
    pub filtering: bool,
    pub tree_suites: bool,
    pub cancellation: bool,
}

impl Default for TestRunnerCapabilities {
    fn default() -> Self {
        Self {
            parallel: false,
            filtering: false,
            tree_suites: false,
            cancellation: true,
        }
    }
}

/// 单个用例的树形报告项：发现元数据 + 可选执行结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestCaseReport {
    pub case: TestCase,
    pub result: Option<TestResult>,
}

/// 套件树形报告节点：自身用例、子套件与聚合汇总。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestSuiteReport {
    pub suite_id: String,
    pub name: String,
    pub cases: Vec<TestCaseReport>,
    pub suites: Vec<TestSuiteReport>,
    pub summary: TestRunSummary,
}

/// 一次测试运行的完整树形报告。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestRunReport {
    pub suites: Vec<TestSuiteReport>,
    pub summary: TestRunSummary,
}

impl TestRunReport {
    /// 由发现的套件树与用例结果构建树形报告；按用例 id 匹配结果，汇总各层节点。
    pub fn build(suites: &[TestSuite], results: &[TestResult]) -> Self {
        let mut remaining: HashMap<String, VecDeque<TestResult>> = HashMap::new();
        for result in results {
            remaining
                .entry(result.case_id.clone())
                .or_default()
                .push_back(result.clone());
        }
        let mut summary = TestRunSummary::default();
        let mut reports = Vec::with_capacity(suites.len());
        for suite in suites {
            let report = build_suite_report(suite, &mut remaining);
            summary.merge(&report.summary);
            reports.push(report);
        }
        Self {
            suites: reports,
            summary,
        }
    }

    /// 全部已执行用例结果（深度优先、与套件呈现顺序一致）。
    pub fn results(&self) -> Vec<TestResult> {
        fn collect(suite: &TestSuiteReport, out: &mut Vec<TestResult>) {
            for case in &suite.cases {
                if let Some(result) = &case.result {
                    out.push(result.clone());
                }
            }
            for child in &suite.suites {
                collect(child, out);
            }
        }
        let mut out = Vec::new();
        for suite in &self.suites {
            collect(suite, &mut out);
        }
        out
    }
}

fn build_suite_report(
    suite: &TestSuite,
    remaining: &mut HashMap<String, VecDeque<TestResult>>,
) -> TestSuiteReport {
    let mut summary = TestRunSummary::default();
    let mut cases = Vec::with_capacity(suite.cases.len());
    for case in &suite.cases {
        let result = remaining.get_mut(&case.id).and_then(VecDeque::pop_front);
        if let Some(result) = &result {
            summary.record(&result.status);
        }
        cases.push(TestCaseReport {
            case: case.clone(),
            result,
        });
    }
    let mut child_reports = Vec::with_capacity(suite.suites.len());
    for child in &suite.suites {
        let report = build_suite_report(child, remaining);
        summary.merge(&report.summary);
        child_reports.push(report);
    }
    TestSuiteReport {
        suite_id: suite.id.clone(),
        name: suite.name.clone(),
        cases,
        suites: child_reports,
        summary,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestEvent {
    SuiteStarted { suite_id: String },
    CaseStarted { case_id: String },
    CaseFinished(TestResult),
    SuiteFinished { suite_id: String },
}

/// 后台测试任务经它向前台推事件（实现方可接到 UI 通道）。
pub type TestEventSink = Arc<dyn Fn(TestEvent) + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestRunError {
    Cancelled,
    Failed(String),
}

impl fmt::Display for TestRunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("测试运行已取消"),
            Self::Failed(message) => write!(f, "测试运行失败: {message}"),
        }
    }
}

impl std::error::Error for TestRunError {}

/// 测试运行器插件接口：发现套件并在后台执行，按用例发事件、写汇总与进度。
pub trait TestRunner: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn capabilities(&self) -> TestRunnerCapabilities {
        TestRunnerCapabilities::default()
    }
    fn discover(
        &self,
        project_root: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<TestSuite>, TestRunError>;
    fn run(
        &self,
        project_root: &Path,
        suite: &TestSuite,
        cancel: &CancelToken,
        progress: &ProgressReporter,
        emit: &TestEventSink,
    ) -> Result<TestRunSummary, TestRunError>;
}

pub const TEST_RUNNER_EP: ExtensionPoint<TestRunnerContribution> =
    ExtensionPoint::new("keyide.testRunner", ExtensionArea::Application);
pub const TEST_RUNNER_PROVIDER_EP: ExtensionPoint<TestRunnerProviderContribution> =
    ExtensionPoint::new("keyide.testRunnerProvider", ExtensionArea::Application);

/// 测试运行器提供者：按当前工程动态创建 runner（例如项目设置驱动的命令测试）。
pub trait TestRunnerProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn runners(&self, project: &Project) -> Vec<Arc<dyn TestRunner>>;
}

#[derive(Clone)]
pub struct TestRunnerProviderContribution {
    provider: Arc<dyn TestRunnerProvider>,
}

impl TestRunnerProviderContribution {
    pub fn new(provider: Arc<dyn TestRunnerProvider>) -> Self {
        Self { provider }
    }

    pub fn provider(&self) -> Arc<dyn TestRunnerProvider> {
        self.provider.clone()
    }
}

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&TEST_RUNNER_EP)?;
    application.extensions().declare(&TEST_RUNNER_PROVIDER_EP)
}

#[derive(Clone)]
pub struct TestRunnerContribution {
    runner: Arc<dyn TestRunner>,
}

impl TestRunnerContribution {
    pub fn new(runner: Arc<dyn TestRunner>) -> Self {
        Self { runner }
    }

    pub fn runner(&self) -> Arc<dyn TestRunner> {
        self.runner.clone()
    }
}

pub fn contribute(host: &mut PluginHost<'_>, order: i32, runner: Arc<dyn TestRunner>) {
    host.register_extension(&TEST_RUNNER_EP, order, TestRunnerContribution::new(runner));
}

pub fn contribute_provider(
    host: &mut PluginHost<'_>,
    order: i32,
    provider: Arc<dyn TestRunnerProvider>,
) {
    host.register_extension(
        &TEST_RUNNER_PROVIDER_EP,
        order,
        TestRunnerProviderContribution::new(provider),
    );
}

pub fn runners(application: &Application) -> Vec<Arc<dyn TestRunner>> {
    application
        .extensions()
        .items(&TEST_RUNNER_EP)
        .into_iter()
        .map(|entry| entry.value.runner())
        .collect()
}

/// 汇总提供者按工程生成的 runner 与直接 `TEST_RUNNER_EP` 贡献。
pub fn runners_for_project(
    application: &Application,
    project: &Project,
) -> Vec<Arc<dyn TestRunner>> {
    let mut out = Vec::new();
    for entry in application.extensions().items(&TEST_RUNNER_PROVIDER_EP) {
        out.extend(entry.value.provider().runners(project));
    }
    out.extend(runners(application));
    out
}

/// 把测试事件转成可从前台消费的异步流（产品把 `TestEventSink` 接到发送端即可）。
pub struct TestEventStream {
    receiver: mpsc::UnboundedReceiver<TestEvent>,
}

impl TestEventStream {
    pub fn channel() -> (TestEventSink, Self) {
        let (sender, receiver) = mpsc::unbounded();
        let sink: TestEventSink = Arc::new(move |event| {
            let _ = sender.unbounded_send(event);
        });
        (sink, Self { receiver })
    }

    pub async fn next(&mut self) -> Option<TestEvent> {
        use futures::StreamExt as _;
        self.receiver.next().await
    }
}
