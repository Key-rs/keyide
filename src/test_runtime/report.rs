//! 测试运行状态、套件注册与 Run 控制台报告行渲染（纯数据/纯函数）。

use std::sync::Arc;

use keyide_platform::execution::OutputStream;
use keyide_platform::tasks::TaskError;
use keyide_platform::test_runner::{
    TestResult, TestRunError, TestRunSummary, TestRunner, TestStatus, TestSuite,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TestRunState {
    #[default]
    Idle,
    Discovering,
    Ready,
    Running {
        name: String,
    },
    Finished {
        summary: TestRunSummary,
    },
    Cancelled,
    Failed {
        message: String,
    },
}

#[derive(Clone)]
pub(super) struct RegisteredSuite {
    pub(super) runner: Arc<dyn TestRunner>,
    pub(super) suite: TestSuite,
}

#[derive(Clone)]
pub(super) struct TestRunReport {
    pub(super) summary: TestRunSummary,
    pub(super) results: Vec<TestResult>,
}

pub(super) fn test_error_to_task(error: TestRunError) -> TaskError {
    match error {
        TestRunError::Cancelled => TaskError::Cancelled,
        TestRunError::Failed(message) => TaskError::Failed(message),
    }
}

/// 把用例结果与输出折成 Run 控制台逐行文本（每条用例一行状态，附非空输出）。
pub(super) fn render_report_lines(
    suites: &[RegisteredSuite],
    report: &TestRunReport,
) -> Vec<(OutputStream, String)> {
    let mut lines = Vec::new();
    for result in &report.results {
        let name = case_name(suites, &result.case_id);
        let (stream, text) = match &result.status {
            TestStatus::Passed => (
                OutputStream::System,
                format!("✓ {name}（{} ms）", result.duration_ms),
            ),
            TestStatus::Failed { message } => {
                (OutputStream::Stderr, format!("✗ {name}：{message}"))
            }
            TestStatus::Skipped => (OutputStream::System, format!("- {name}（跳过）")),
            TestStatus::Cancelled => (OutputStream::System, format!("… {name}（取消）")),
        };
        lines.push((stream, text));
        let output = result.output.trim_end();
        if !output.is_empty() {
            lines.push((OutputStream::Stdout, output.to_string()));
        }
    }
    lines
}

fn case_name(suites: &[RegisteredSuite], case_id: &str) -> String {
    for entry in suites {
        if let Some(case) = entry.suite.cases.iter().find(|case| case.id == case_id) {
            return case.name.clone();
        }
    }
    case_id.to_string()
}
