//! 测试运行框架（P5）：测试套件/用例模型、结果汇总、事件流与 `TestRunner` 扩展点。
//!
//! 具体测试发现/执行由插件贡献的 `TestRunner` 实现；平台只定义中性模型、取消协作、
//! 结果汇总与事件回调，不绑定具体测试框架或进程协议。

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::channel::mpsc;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionPoint};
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
}

impl TestSuite {
    pub fn new(id: impl Into<String>, name: impl Into<String>, cases: Vec<TestCase>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            cases,
        }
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

    pub fn succeeded(&self) -> bool {
        self.failed == 0 && self.cancelled == 0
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

pub fn runners(application: &Application) -> Vec<Arc<dyn TestRunner>> {
    application
        .extensions()
        .items(&TEST_RUNNER_EP)
        .into_iter()
        .map(|entry| entry.value.runner())
        .collect()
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
