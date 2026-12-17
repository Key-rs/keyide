//! 可配置的命令测试 runner（P6.1）：真实启动项目设置 `test.command` 指定的测试命令。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use keyide_platform::execution::RunConfiguration;
use keyide_platform::tasks::{CancelToken, ProgressReporter};
use keyide_platform::test_runner::{
    TestCase, TestEvent, TestEventSink, TestResult, TestRunError, TestRunSummary, TestRunner,
    TestStatus, TestSuite,
};

#[derive(Clone, Debug)]
pub struct CommandTestRunner {
    config: RunConfiguration,
}

impl CommandTestRunner {
    pub fn new(config: RunConfiguration) -> Self {
        Self { config }
    }

    fn suite_name(&self) -> String {
        if self.config.name.trim().is_empty() {
            self.config.program.clone()
        } else {
            self.config.name.clone()
        }
    }

    fn working_directory(&self, project_root: &Path) -> PathBuf {
        match &self.config.working_directory {
            Some(dir) if dir.is_absolute() => dir.clone(),
            Some(dir) => project_root.join(dir),
            None => project_root.to_path_buf(),
        }
    }
}

impl TestRunner for CommandTestRunner {
    fn id(&self) -> &'static str {
        "command"
    }

    fn display_name(&self) -> &'static str {
        "命令测试"
    }

    fn discover(
        &self,
        _project_root: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<TestSuite>, TestRunError> {
        if cancel.is_cancelled() {
            return Err(TestRunError::Cancelled);
        }
        let name = self.suite_name();
        let suite_id = if self.config.id.trim().is_empty() {
            "command".to_string()
        } else {
            self.config.id.clone()
        };
        Ok(vec![TestSuite::new(
            suite_id,
            name.clone(),
            vec![TestCase::new("command", name)],
        )])
    }

    fn run(
        &self,
        project_root: &Path,
        suite: &TestSuite,
        cancel: &CancelToken,
        progress: &ProgressReporter,
        emit: &TestEventSink,
    ) -> Result<TestRunSummary, TestRunError> {
        emit(TestEvent::SuiteStarted {
            suite_id: suite.id.clone(),
        });
        if cancel.is_cancelled() {
            return Err(TestRunError::Cancelled);
        }
        let case = suite
            .cases
            .first()
            .cloned()
            .unwrap_or_else(|| TestCase::new("command", suite.name.clone()));
        progress.set_stage(format!("运行 {}", self.suite_name()));
        emit(TestEvent::CaseStarted {
            case_id: case.id.clone(),
        });

        let mut command = Command::new(&self.config.program);
        command.args(&self.config.args);
        command.current_dir(self.working_directory(project_root));
        for (key, value) in &self.config.env {
            command.env(key, value);
        }

        let started = Instant::now();
        let result = match command.output() {
            Ok(output) => {
                let duration_ms = started.elapsed().as_millis() as u64;
                let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                let mut text = stdout;
                if !stderr.is_empty() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&stderr);
                }
                if cancel.is_cancelled() {
                    return Err(TestRunError::Cancelled);
                }
                let status = if output.status.success() {
                    TestStatus::Passed
                } else {
                    let code = output
                        .status
                        .code()
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "未知".to_string());
                    TestStatus::Failed {
                        message: format!("退出码 {code}"),
                    }
                };
                TestResult {
                    case_id: case.id.clone(),
                    status,
                    duration_ms,
                    output: text,
                }
            }
            Err(error) => TestResult {
                case_id: case.id.clone(),
                status: TestStatus::Failed {
                    message: format!("无法启动 {}：{error}", self.config.program),
                },
                duration_ms: started.elapsed().as_millis() as u64,
                output: String::new(),
            },
        };

        let mut summary = TestRunSummary::default();
        summary.record(&result.status);
        progress.set_progress(1, Some(1));
        emit(TestEvent::CaseFinished(result));
        emit(TestEvent::SuiteFinished {
            suite_id: suite.id.clone(),
        });
        Ok(summary)
    }
}
