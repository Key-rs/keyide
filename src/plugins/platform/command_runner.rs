//! 平台插件单元内置的命令测试 runner：按工程 `test.command` 约定创建命令 runner 并通过
//! `TEST_RUNNER_PROVIDER_EP` 贡献；只依赖 `keyide_platform` 公共契约与产品约定常量。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use keyide_platform::application::Project;
use keyide_platform::execution::{
    ProcessConfig, ProcessEncoding, ProcessError, ProcessService, ProcessStdio, RunConfiguration,
};
use keyide_platform::settings::{SettingKey, SettingScope, SettingsError};
use keyide_platform::tasks::{CancelToken, ProgressReporter};
use keyide_platform::test_runner::{
    TestCase, TestEvent, TestEventSink, TestResult, TestRunError, TestRunSummary, TestRunner,
    TestRunnerCapabilities, TestRunnerProvider, TestStatus, TestSuite,
};

use crate::product_conventions::TEST_COMMAND_KEY;

#[derive(Clone, Debug)]
pub struct CommandTestRunner {
    config: RunConfiguration,
}

/// 插件贡献的命令测试提供者：按工程 `test.command` 设置创建命令 runner。
pub struct CommandTestRunnerProvider;

fn load_test_command(project: &Project) -> Result<Option<RunConfiguration>, SettingsError> {
    let key = SettingKey::<Option<RunConfiguration>>::new(
        TEST_COMMAND_KEY,
        "core",
        SettingScope::Project,
        None,
    );
    project.settings_service().get(&key)
}

impl TestRunnerProvider for CommandTestRunnerProvider {
    fn id(&self) -> &'static str {
        "command-test-runner"
    }

    fn display_name(&self) -> &'static str {
        "命令测试"
    }

    fn runners(&self, project: &Project) -> Vec<Arc<dyn TestRunner>> {
        match load_test_command(project) {
            Ok(Some(config)) => vec![Arc::new(CommandTestRunner::new(config))],
            Ok(None) => Vec::new(),
            Err(error) => {
                let _ = project.application().logs().warn(
                    "test-runtime",
                    format!("读取测试命令配置失败，忽略: {error}"),
                );
                Vec::new()
            }
        }
    }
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

    fn capabilities(&self) -> TestRunnerCapabilities {
        TestRunnerCapabilities::default()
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

        let process_config = ProcessConfig::new(&self.config.program)
            .with_args(self.config.args.clone())
            .with_env(
                self.config
                    .env
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            )
            .with_working_directory(self.working_directory(project_root))
            .with_stdin(ProcessStdio::Null)
            .with_encoding(ProcessEncoding::Utf8);

        let started = Instant::now();
        let result = match ProcessService::new().run_capture(&process_config, cancel) {
            Ok(output) => {
                let duration_ms = started.elapsed().as_millis() as u64;
                let success = output.success();
                let mut text = output.stdout;
                if !output.stderr.is_empty() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&output.stderr);
                }
                let status = if success {
                    TestStatus::Passed
                } else {
                    let code = output
                        .code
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
            Err(ProcessError::Cancelled) => return Err(TestRunError::Cancelled),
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
