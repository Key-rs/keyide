//! 测试运行状态、套件注册与 Run 控制台报告行渲染（纯数据/纯函数）。

use std::sync::Arc;

use keyide_platform::execution::OutputStream;
use keyide_platform::tasks::TaskError;
use keyide_platform::test_runner::{
    TestResult, TestRunError, TestRunReport, TestRunSummary, TestRunner, TestStatus, TestSuite,
    TestSuiteReport,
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
pub(super) struct CollectedTestRun {
    pub(super) summary: TestRunSummary,
    pub(super) results: Vec<TestResult>,
}

pub(super) fn test_error_to_task(error: TestRunError) -> TaskError {
    match error {
        TestRunError::Cancelled => TaskError::Cancelled,
        TestRunError::Failed(message) => TaskError::Failed(message),
    }
}

/// 把树形报告折成 Run 控制台逐行文本；平面套件保持原有逐用例输出，嵌套套件缩进展示。
pub(super) fn render_report_lines(report: &TestRunReport) -> Vec<(OutputStream, String)> {
    let mut lines = Vec::new();
    for suite in &report.suites {
        render_suite_lines(suite, 0, true, &mut lines);
    }
    lines
}

fn render_suite_lines(
    suite: &TestSuiteReport,
    depth: usize,
    root: bool,
    lines: &mut Vec<(OutputStream, String)>,
) {
    let has_children = !suite.suites.is_empty();
    let show_header = !root || has_children;
    if show_header {
        lines.push((
            OutputStream::System,
            format!("{}▸ {}", "  ".repeat(depth), suite.name),
        ));
    }
    let case_depth = if show_header { depth + 1 } else { depth };
    for case in &suite.cases {
        let Some(result) = &case.result else {
            continue;
        };
        let indent = if case_depth == 0 {
            String::new()
        } else {
            "  ".repeat(case_depth)
        };
        let name = &case.case.name;
        let (stream, text) = match &result.status {
            TestStatus::Passed => (
                OutputStream::System,
                format!("{indent}✓ {name}（{} ms）", result.duration_ms),
            ),
            TestStatus::Failed { message } => {
                (OutputStream::Stderr, format!("{indent}✗ {name}：{message}"))
            }
            TestStatus::Skipped => (OutputStream::System, format!("{indent}- {name}（跳过）")),
            TestStatus::Cancelled => (OutputStream::System, format!("{indent}… {name}（取消）")),
        };
        lines.push((stream, text));
        let output = result.output.trim_end();
        if !output.is_empty() {
            lines.push((OutputStream::Stdout, output.to_string()));
        }
    }
    for child in &suite.suites {
        render_suite_lines(child, case_depth, false, lines);
    }
}
