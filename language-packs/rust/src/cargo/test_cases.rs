use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keyide_platform::execution::{
    ProcessConfig, ProcessEncoding, ProcessError, ProcessOutput, ProcessService, ProcessStdio,
    RunConfiguration,
};
use keyide_platform::external_system::{
    BuildError, ExternalTestCase, TestCaseLaunch, TestCaseRequest,
};
use keyide_platform::tasks::{CancelToken, ProgressReporter};
use serde::Deserialize;

use super::{cargo_build_args, cargo_package_for_target, crate_manifest, last_lines};
use crate::toolchain::{self, CargoToolchain};

const EXACT_ARGS: [&str; 2] = ["--exact", "--include-ignored"];

pub(super) fn discover(
    tool: &str,
    request: &TestCaseRequest,
    cancel: &CancelToken,
    progress: &ProgressReporter,
) -> Result<Vec<ExternalTestCase>, BuildError> {
    let cargo = CargoTest::new(tool, request)?;
    progress.set_stage("编译 Cargo 测试目标");
    let harnesses = cargo.compile(None, cancel)?;
    progress.set_stage("发现 Cargo 测试用例");
    let mut cases = Vec::new();
    for (suite, executable) in harnesses {
        progress.set_message(suite.as_str());
        let output = cargo.list(&executable, None, cancel)?;
        cases.extend(test_names(&output).map(|name| ExternalTestCase {
            suite: suite.clone(),
            name: name.to_owned(),
        }));
    }
    Ok(cases)
}

pub(super) fn prepare(
    tool: &str,
    request: &TestCaseRequest,
    case: &ExternalTestCase,
    launch: TestCaseLaunch,
    cancel: &CancelToken,
    progress: &ProgressReporter,
) -> Result<RunConfiguration, BuildError> {
    let cargo = CargoTest::new(tool, request)?;
    progress.set_stage("刷新所选用例的测试产物");
    let mut harnesses = cargo.compile(Some(&case.suite), cancel)?;
    let executable = harnesses
        .remove(&case.suite)
        .ok_or_else(|| BuildError::Failed(format!("测试目标已不可用：{}", case.suite)))?;
    let output = cargo.list(&executable, Some(&case.name), cancel)?;
    if !test_names(&output).any(|name| name == case.name) {
        return Err(BuildError::Failed(format!(
            "用例已不存在：{}，请重新发现用例",
            case.name
        )));
    }
    let (program, args, cwd) = match launch {
        TestCaseLaunch::Run => {
            // Let Cargo launch the selected harness so it supplies its normal runner and environment.
            let mut args = cargo.args(Some(&case.suite))?;
            args.extend(["--".into(), case.name.clone()]);
            args.extend(EXACT_ARGS.map(str::to_owned));
            (cargo.cargo.cargo.clone(), args, &request.project_root)
        }
        TestCaseLaunch::Debug => {
            let program = executable
                .to_str()
                .ok_or_else(|| BuildError::Failed("测试程序路径不是有效 Unicode".into()))?;
            (
                program.to_owned(),
                [
                    EXACT_ARGS[0].into(),
                    EXACT_ARGS[1].into(),
                    case.name.clone(),
                ]
                .into(),
                &request.target_root,
            )
        }
    };
    Ok(RunConfiguration::new(
        format!("{}:{}:{}", request.target, case.suite, case.name),
        format!("{} · {}", case.suite, case.name),
        program,
    )
    .with_args(args)
    .with_working_directory(cwd)
    .with_env(cargo.env))
}

struct CargoTest<'a> {
    cargo: CargoToolchain,
    request: &'a TestCaseRequest,
    manifest: PathBuf,
    package: &'a str,
    env: Vec<(String, String)>,
    overrides: HarnessOverrides,
}

impl<'a> CargoTest<'a> {
    fn new(tool: &str, request: &'a TestCaseRequest) -> Result<Self, BuildError> {
        let manifest = crate_manifest(&request.project_root).ok_or(BuildError::NotApplicable)?;
        let package = cargo_package_for_target(Some(&request.target))?
            .ok_or_else(|| BuildError::Failed("请先选择要测试的 Cargo 包".into()))?;
        let package_manifest = request.target_root.join("Cargo.toml");
        let text = std::fs::read_to_string(&package_manifest).map_err(|error| {
            BuildError::Failed(format!("无法读取 {}：{error}", package_manifest.display()))
        })?;
        let overrides = toml::from_str(&text).map_err(|error| {
            BuildError::Failed(format!("无法解析 {}：{error}", package_manifest.display()))
        })?;
        let manifest_dir = manifest.parent().unwrap_or(&request.project_root);
        let cargo = toolchain::resolve(manifest_dir, &request.options.env, tool)
            .map_err(BuildError::Failed)?;
        let env = toolchain::merge_env(&cargo.env, [("CARGO_TERM_COLOR".into(), "never".into())]);
        Ok(Self {
            cargo,
            request,
            manifest,
            package,
            env,
            overrides,
        })
    }

    fn args(&self, suite: Option<&str>) -> Result<Vec<String>, BuildError> {
        let mut args = cargo_build_args("test", &self.manifest, Some(self.package));
        if let Some(suite) = suite {
            let Some((kind, name)) = suite.split_once(':') else {
                return Err(BuildError::Failed(format!("未知测试目标：{suite}")));
            };
            if kind == "lib" {
                args.push("--lib".into());
            } else if matches!(kind, "test" | "bin" | "example" | "bench") {
                args.extend([format!("--{kind}"), name.to_owned()]);
            } else {
                return Err(BuildError::Failed(format!("未知测试目标：{suite}")));
            }
        }
        Ok(args)
    }

    fn compile(
        &self,
        suite: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<BTreeMap<String, PathBuf>, BuildError> {
        let mut args = self.args(suite)?;
        args.extend(["--no-run".into(), "--message-format=json".into()]);
        let output = self.capture(
            &self.cargo.cargo,
            args,
            &self.request.project_root,
            None,
            cancel,
        )?;
        if !output.success() {
            let diagnostics = output
                .stdout
                .lines()
                .filter_map(|line| {
                    let message: CompilerDiagnostic =
                        keyide_platform::serde_json::from_str(line).ok()?;
                    message.message.rendered
                })
                .collect::<String>();
            let text = if diagnostics.trim().is_empty() {
                &output.stderr
            } else {
                &diagnostics
            };
            return Err(BuildError::Failed(format!(
                "Cargo 测试编译失败：{}",
                last_lines(text, 24)
            )));
        }
        Ok(output
            .stdout
            .lines()
            .filter_map(|line| {
                let artifact: Artifact = keyide_platform::serde_json::from_str(line).ok()?;
                if artifact.reason != "compiler-artifact"
                    || !artifact.profile.test
                    || !artifact
                        .manifest_path
                        .parent()
                        .is_some_and(|root| root == self.request.target_root)
                {
                    return None;
                }
                let executable = artifact.executable?;
                let kind = artifact.target.selector_kind();
                if !self
                    .overrides
                    .uses_libtest(kind, &artifact.target, &self.request.target_root)
                {
                    return None;
                }
                let key = format!("{kind}:{}", artifact.target.name);
                suite
                    .is_none_or(|suite| suite == key)
                    .then_some((key, executable))
            })
            .collect())
    }

    fn list(
        &self,
        executable: &Path,
        exact: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<String, BuildError> {
        let program = executable
            .to_str()
            .ok_or_else(|| BuildError::Failed("测试程序路径不是有效 Unicode".into()))?;
        let mut args = vec!["--list".into(), "--format".into(), "terse".into()];
        if let Some(exact) = exact {
            args.extend(["--exact".into(), exact.into()]);
        }
        let output = self.capture(
            program,
            args,
            &self.request.target_root,
            Some(Duration::from_secs(15)),
            cancel,
        )?;
        if !output.success() {
            return Err(BuildError::Failed(format!(
                "无法列出 {} 中的用例（{:?}，退出码 {:?}）：{}",
                executable.display(),
                output.reason,
                output.code,
                last_lines(&output.stderr, 8)
            )));
        }
        Ok(output.stdout)
    }

    fn capture(
        &self,
        program: &str,
        args: Vec<String>,
        cwd: &Path,
        timeout: Option<Duration>,
        cancel: &CancelToken,
    ) -> Result<ProcessOutput, BuildError> {
        let mut config = ProcessConfig::new(program)
            .with_args(args)
            .with_working_directory(cwd)
            .with_env(self.env.iter().cloned())
            .with_encoding(ProcessEncoding::Utf8)
            .with_stdin(ProcessStdio::Null);
        if let Some(timeout) = timeout {
            config = config.with_timeout(timeout);
        }
        ProcessService::new()
            .run_capture(&config, cancel)
            .map_err(|error| match error {
                ProcessError::Cancelled => BuildError::Cancelled,
                ProcessError::NotFound { .. } => BuildError::ToolMissing(program.to_owned()),
                error => BuildError::Failed(error.to_string()),
            })
    }
}

fn test_names(output: &str) -> impl Iterator<Item = &str> {
    output
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
}

#[derive(Deserialize)]
struct Artifact {
    reason: String,
    manifest_path: PathBuf,
    executable: Option<PathBuf>,
    profile: TestProfile,
    target: ArtifactTarget,
}

#[derive(Deserialize)]
struct TestProfile {
    test: bool,
}

#[derive(Deserialize)]
struct ArtifactTarget {
    kind: Vec<String>,
    name: String,
    src_path: PathBuf,
}

impl ArtifactTarget {
    fn selector_kind(&self) -> &str {
        self.kind
            .iter()
            .map(String::as_str)
            .find(|kind| matches!(*kind, "bin" | "test" | "bench" | "example"))
            .unwrap_or("lib")
    }
}

#[derive(Deserialize)]
struct CompilerDiagnostic {
    message: RenderedDiagnostic,
}

#[derive(Deserialize)]
struct RenderedDiagnostic {
    rendered: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct HarnessOverrides {
    lib: Option<ManifestTarget>,
    bin: Vec<ManifestTarget>,
    test: Vec<ManifestTarget>,
    bench: Vec<ManifestTarget>,
    example: Vec<ManifestTarget>,
}

#[derive(Deserialize)]
struct ManifestTarget {
    name: Option<String>,
    path: Option<PathBuf>,
    harness: Option<bool>,
}

impl HarnessOverrides {
    fn uses_libtest(&self, kind: &str, target: &ArtifactTarget, package_root: &Path) -> bool {
        let overrides = match kind {
            "bin" => &self.bin,
            "test" => &self.test,
            "bench" => &self.bench,
            "example" => &self.example,
            _ => {
                return self
                    .lib
                    .as_ref()
                    .is_none_or(|entry| entry.harness != Some(false));
            }
        };
        !overrides.iter().any(|entry| {
            entry.harness == Some(false)
                && if let Some(name) = &entry.name {
                    *name == target.name
                } else if let Some(path) = &entry.path {
                    package_root.join(path) == target.src_path
                } else {
                    true
                }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::external_system::ImportOptions;

    #[test]
    fn debug_prepares_native_exact_harness_and_refuses_removed_case() {
        let temp =
            std::env::temp_dir().join(format!("keyide-cargo-debug-case-{}", std::process::id()));
        std::fs::create_dir_all(temp.join("tests")).unwrap();
        std::fs::write(
            temp.join("Cargo.toml"),
            "[package]\nname = \"debug_case\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        let source = temp.join("tests/check.rs");
        std::fs::write(
            &source,
            "mod group { #[test] fn wanted() {} #[test] fn wanted_extra() { panic!(\"prefix ran\") } }",
        )
        .unwrap();
        let request = TestCaseRequest {
            project_root: temp.clone(),
            target_root: temp.clone(),
            target: "cargo:debug_case".into(),
            options: ImportOptions::default(),
        };
        let case = ExternalTestCase {
            suite: "test:check".into(),
            name: "group::wanted".into(),
        };
        let cancel = CancelToken::new();
        let progress = ProgressReporter::new();
        let config = prepare(
            "cargo",
            &request,
            &case,
            TestCaseLaunch::Debug,
            &cancel,
            &progress,
        )
        .expect("prepare exact debug case");
        assert!(
            Path::new(&config.program).is_file(),
            "must launch a native test harness"
        );
        assert_eq!(config.working_directory.as_deref(), Some(temp.as_path()));
        let output = ProcessService::new()
            .run_capture(&ProcessConfig::from_run_configuration(&config), &cancel)
            .unwrap();
        assert!(
            output.success() && output.stdout.contains("test group::wanted ... ok"),
            "{output:?}"
        );
        assert!(!output.stdout.contains("wanted_extra"), "{output:?}");

        std::fs::write(&source, "#[test] fn replacement() {}").unwrap();
        let error = prepare(
            "cargo",
            &request,
            &case,
            TestCaseLaunch::Debug,
            &cancel,
            &progress,
        )
        .expect_err("must not debug a stale executable or silently run zero tests");
        assert!(error.to_string().contains("用例已不存在"), "{error}");
        let _ = std::fs::remove_dir_all(temp);
    }
}
