//! Cargo External System 适配器：后台运行 `cargo metadata --no-deps`，
//! 把 workspace 包/目标/源码根/依赖映射成平台中性的工程模型。
//!
//! 支持包级构建、运行建议和测试；标准 libtest 用例可以单独运行或调试。
//! `KEYIDE_CARGO` 可覆盖 cargo 路径，也可以注入 metadata 运行器。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use keyide_platform::execution::{
    ProcessConfig, ProcessEncoding, ProcessError, ProcessService, ProcessStdio, RunConfiguration,
};
use keyide_platform::external_system::{
    BuildAction, BuildCommand, BuildError, BuildRequest, ExternalProjectSystem, ExternalTestCase,
    ImportError, ImportRequest, ImportResult, TestCaseLaunch, TestCaseRequest,
};
use keyide_platform::project_model::{
    ContentRoot, DependencyScope, Library, Module, ModuleKind, OrderEntry, ProjectModelSnapshot,
    Sdk, SourceRoot, SourceRootKind,
};
use keyide_platform::tasks::{CancelToken, ProgressReporter};
use serde::Deserialize;

use crate::find_marker_dir;
use crate::toolchain;

mod test_cases;

pub type CargoMetadataRunner =
    Arc<dyn Fn(&ImportRequest, &CancelToken, &str) -> Result<String, ImportError> + Send + Sync>;

/// Cargo 外部系统：识别工作区或嵌套 `Cargo.toml`，通过 `cargo metadata` 导入模型。
pub struct CargoSystem {
    tool: String,
    runner: Option<CargoMetadataRunner>,
    suggestions: Mutex<BTreeMap<PathBuf, Vec<RunConfiguration>>>,
}

impl Default for CargoSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl CargoSystem {
    pub fn new() -> Self {
        let tool = std::env::var("KEYIDE_CARGO")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "cargo".to_string());
        Self {
            tool,
            runner: None,
            suggestions: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn with_tool(tool: impl Into<String>) -> Self {
        Self {
            tool: tool.into(),
            runner: None,
            suggestions: Mutex::new(BTreeMap::new()),
        }
    }

    /// 测试/嵌入式注入 metadata 输出；不启动真实 cargo 进程。
    pub fn with_runner(runner: CargoMetadataRunner) -> Self {
        Self {
            tool: "cargo".into(),
            runner: Some(runner),
            suggestions: Mutex::new(BTreeMap::new()),
        }
    }

    fn import_inner(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
        progress: &ProgressReporter,
    ) -> Result<ImportResult, ImportError> {
        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        let manifest = crate_manifest(&request.project_root).ok_or(ImportError::NotApplicable)?;
        let manifest_dir = manifest.parent().unwrap_or(&request.project_root);
        let resolved = toolchain::resolve(manifest_dir, &request.options.env, &self.tool)
            .map_err(ImportError::Failed)?;
        progress.set_stage("读取 Cargo 工程");
        progress.set_message("运行 cargo metadata");
        progress.set_progress(1, Some(3));
        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        let output = match &self.runner {
            Some(runner) => runner(request, cancel, &resolved.cargo)?,
            None => run_metadata(
                &resolved.cargo,
                &manifest,
                &resolved.env,
                &request.project_root,
                cancel,
            )?,
        };
        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        progress.set_stage("解析 Cargo 模型");
        progress.set_message("解析 cargo metadata 输出");
        progress.set_progress(2, Some(3));
        let metadata: CargoMetadata = keyide_platform::serde_json::from_str(output.trim())
            .map_err(|error| {
                ImportError::Failed(format!("解析 cargo metadata 输出失败: {error}"))
            })?;
        let (result, suggestions) = build_import_result(
            metadata,
            &request.project_root,
            &resolved.cargo,
            resolved.name.as_deref(),
            Some(resolved.sdk()),
        );
        if let Ok(mut cache) = self.suggestions.lock() {
            cache.insert(manifest, suggestions);
        }
        progress.set_stage("生成工程模型");
        progress.set_message("写入 Cargo workspace 模型");
        progress.set_progress(3, Some(3));
        Ok(result)
    }
}

impl ExternalProjectSystem for CargoSystem {
    fn id(&self) -> &'static str {
        "cargo"
    }

    fn display_name(&self) -> &'static str {
        "Cargo"
    }

    fn can_import(&self, project_root: &Path) -> bool {
        crate_manifest(project_root).is_some()
    }

    fn build_script_filter(&self) -> Option<fn(&Path) -> bool> {
        Some(cargo_script_filter)
    }

    fn supports_build(&self) -> bool {
        true
    }

    fn supports_test(&self) -> bool {
        true
    }

    fn supports_test_cases(&self) -> bool {
        true
    }

    fn discover_test_cases(
        &self,
        request: &TestCaseRequest,
        cancel: &CancelToken,
        progress: &ProgressReporter,
    ) -> Result<Vec<ExternalTestCase>, BuildError> {
        test_cases::discover(&self.tool, request, cancel, progress)
    }

    fn prepare_test_case(
        &self,
        request: &TestCaseRequest,
        case: &ExternalTestCase,
        launch: TestCaseLaunch,
        cancel: &CancelToken,
        progress: &ProgressReporter,
    ) -> Result<RunConfiguration, BuildError> {
        test_cases::prepare(&self.tool, request, case, launch, cancel, progress)
    }

    fn build_command(&self, request: &BuildRequest) -> Result<BuildCommand, BuildError> {
        let manifest = crate_manifest(&request.project_root).ok_or(BuildError::NotApplicable)?;
        let package = cargo_package_for_target(request.target.as_deref())?;
        if request.action == BuildAction::Test && package.is_none() {
            return Err(BuildError::Failed("请先选择要测试的 Cargo 包".to_string()));
        }
        let manifest_dir = manifest.parent().unwrap_or(&request.project_root);
        let resolved = toolchain::resolve(manifest_dir, &request.options.env, &self.tool)
            .map_err(BuildError::Failed)?;
        let env = toolchain::merge_env(
            &resolved.env,
            [("CARGO_TERM_COLOR".to_string(), "never".to_string())],
        );
        let command = |subcommand| {
            cargo_build_command(
                &resolved.cargo,
                subcommand,
                &manifest,
                package,
                &env,
                &request.project_root,
            )
        };
        match request.action {
            BuildAction::Build => Ok(command("build")),
            BuildAction::Clean => Ok(command("clean")),
            BuildAction::Rebuild => Ok(command("build").with_pre_command(command("clean"))),
            BuildAction::Test => Ok(command("test")),
        }
    }

    fn suggested_run_configurations(&self, project_root: &Path) -> Vec<RunConfiguration> {
        let Some(manifest) = crate_manifest(project_root) else {
            return Vec::new();
        };
        self.suggestions
            .lock()
            .ok()
            .and_then(|cache| cache.get(&manifest).cloned())
            .unwrap_or_default()
    }

    fn import(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError> {
        self.import_inner(request, cancel, &ProgressReporter::new())
    }

    fn import_with_progress(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
        progress: &ProgressReporter,
    ) -> Result<ImportResult, ImportError> {
        self.import_inner(request, cancel, progress)
    }
}

fn crate_manifest(project_root: &Path) -> Option<PathBuf> {
    find_marker_dir(project_root, &["Cargo.toml"]).map(|root| root.join("Cargo.toml"))
}

fn cargo_package_for_target(target: Option<&str>) -> Result<Option<&str>, BuildError> {
    let Some(id) = target else {
        return Ok(None);
    };
    id.strip_prefix("cargo:")
        .filter(|name| !name.is_empty())
        .map(Some)
        .ok_or_else(|| BuildError::Failed(format!("无法解析 Cargo 目标 `{id}`")))
}

fn cargo_build_command(
    tool: &str,
    subcommand: &str,
    manifest: &Path,
    package: Option<&str>,
    env: &[(String, String)],
    working_directory: &Path,
) -> BuildCommand {
    BuildCommand::new(tool)
        .with_args(cargo_build_args(subcommand, manifest, package))
        .with_env(env.iter().cloned())
        .with_working_directory(working_directory.to_path_buf())
}

fn cargo_build_args(subcommand: &str, manifest: &Path, package: Option<&str>) -> Vec<String> {
    let mut args = vec![
        subcommand.to_string(),
        "--manifest-path".to_string(),
        manifest.to_string_lossy().into_owned(),
    ];
    if let Some(package) = package {
        args.push("-p".to_string());
        args.push(package.to_string());
    }
    args
}

fn cargo_script_filter(path: &Path) -> bool {
    if path.components().any(|part| part.as_os_str() == "target") {
        return false;
    }
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some("Cargo.toml" | "Cargo.lock" | "rust-toolchain" | "rust-toolchain.toml")
    )
}

fn run_metadata(
    tool: &str,
    manifest: &Path,
    base_env: &[(String, String)],
    project_root: &Path,
    cancel: &CancelToken,
) -> Result<String, ImportError> {
    let args = vec![
        "metadata".to_string(),
        "--format-version".to_string(),
        "1".to_string(),
        "--no-deps".to_string(),
        "--manifest-path".to_string(),
        manifest.to_string_lossy().into_owned(),
    ];
    let env = toolchain::merge_env(
        base_env,
        [("CARGO_TERM_COLOR".to_string(), "never".to_string())],
    );
    let mut config = ProcessConfig::new(tool)
        .with_args(args)
        .with_env(env)
        .with_stdin(ProcessStdio::Null)
        .with_encoding(ProcessEncoding::Utf8);
    if let Some(dir) = manifest
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .or(Some(project_root))
    {
        config = config.with_working_directory(dir.to_path_buf());
    }
    let output = match ProcessService::new().run_capture(&config, cancel) {
        Ok(output) => output,
        Err(ProcessError::NotFound { .. }) => {
            return Err(ImportError::ToolMissing(format!(
                "未找到 {tool}（可用 KEYIDE_CARGO 指定）"
            )));
        }
        Err(ProcessError::Cancelled) => return Err(ImportError::Cancelled),
        Err(error) => return Err(ImportError::Failed(format!("无法启动 {tool}: {error}"))),
    };
    if !output.success() {
        let text = if output.stderr.trim().is_empty() {
            output.stdout.trim().to_string()
        } else {
            output.stderr.trim().to_string()
        };
        let status = output
            .code
            .map(|code| format!("退出码 {code}"))
            .unwrap_or_else(|| "无退出码".to_string());
        return Err(ImportError::Failed(format!(
            "{tool} metadata 失败（{status}）：{}",
            last_lines(&text, 8)
        )));
    }
    Ok(output.stdout)
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

#[derive(Debug, Deserialize)]
struct CargoMetadata {
    #[serde(default)]
    packages: Vec<CargoPackage>,
    #[serde(default)]
    workspace_members: Vec<String>,
    #[serde(default)]
    target_directory: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct CargoPackage {
    #[serde(default)]
    id: String,
    name: String,
    manifest_path: PathBuf,
    #[serde(default)]
    targets: Vec<CargoTarget>,
    #[serde(default)]
    dependencies: Vec<CargoDependency>,
}

#[derive(Debug, Deserialize)]
struct CargoTarget {
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    src_path: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct CargoDependency {
    name: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    path: Option<PathBuf>,
}

fn build_import_result(
    metadata: CargoMetadata,
    project_root: &Path,
    tool: &str,
    toolchain_name: Option<&str>,
    sdk: Option<Sdk>,
) -> (ImportResult, Vec<RunConfiguration>) {
    let members: BTreeSet<&str> = metadata
        .workspace_members
        .iter()
        .map(String::as_str)
        .collect();
    let mut packages: Vec<&CargoPackage> = metadata
        .packages
        .iter()
        .filter(|package| members.is_empty() || members.contains(package.id.as_str()))
        .collect();
    packages.sort_by(|left, right| left.manifest_path.cmp(&right.manifest_path));

    let mut warnings = Vec::new();
    if packages.is_empty() {
        warnings.push("cargo metadata 未返回工作区包".to_string());
    }

    let mut used_ids = BTreeSet::new();
    let mut name_to_module: BTreeMap<String, String> = BTreeMap::new();
    let mut root_to_module: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut package_roots: Vec<(String, &CargoPackage, PathBuf)> = Vec::new();
    for package in &packages {
        let package_root = package
            .manifest_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| project_root.to_path_buf());
        let base = format!("cargo:{}", package.name);
        let mut module_id = base.clone();
        let mut suffix = 2;
        while !used_ids.insert(module_id.clone()) {
            module_id = format!("{base}-{suffix}");
            suffix += 1;
        }
        name_to_module.insert(package.name.clone(), module_id.clone());
        root_to_module.insert(package_root.clone(), module_id.clone());
        package_roots.push((module_id, package, package_root));
    }

    let target_directory = metadata.target_directory;
    let excluded_dirs: Vec<PathBuf> = target_directory.iter().cloned().collect();
    let mut libraries: BTreeMap<String, Library> = BTreeMap::new();
    let mut modules = Vec::new();
    let mut run_configurations = Vec::new();
    for (module_id, package, package_root) in package_roots {
        let mut source_roots = Vec::new();
        for (dir, kind) in [
            ("src", SourceRootKind::Main),
            ("tests", SourceRootKind::Test),
            ("benches", SourceRootKind::Test),
            ("examples", SourceRootKind::Main),
        ] {
            let path = package_root.join(dir);
            if path.is_dir() {
                source_roots.push(SourceRoot { path, kind });
            }
        }
        for target in &package.targets {
            let Some(parent) = target.src_path.as_deref().and_then(Path::parent) else {
                continue;
            };
            if parent.starts_with(&package_root)
                && !source_roots.iter().any(|root| root.path == parent)
            {
                source_roots.push(SourceRoot::main(parent.to_path_buf()));
            }
        }
        source_roots.sort_by(|left, right| left.path.cmp(&right.path));
        source_roots.dedup();
        let excluded: Vec<PathBuf> = target_directory
            .iter()
            .filter(|dir| dir.starts_with(&package_root))
            .cloned()
            .collect();
        let content_root =
            ContentRoot::new(package_root.clone(), source_roots).with_excluded(excluded);
        let kind = if package.targets.iter().any(|target| {
            target
                .kind
                .iter()
                .any(|kind| matches!(kind.as_str(), "bin" | "example"))
        }) {
            ModuleKind::Executable
        } else {
            ModuleKind::Library
        };

        let mut dependencies = Vec::new();
        for dependency in &package.dependencies {
            if dependency.name == package.name {
                continue;
            }
            let workspace_module = name_to_module.get(&dependency.name).cloned().or_else(|| {
                dependency
                    .path
                    .as_deref()
                    .and_then(|path| root_to_module.get(path).cloned())
            });
            let scope = match dependency.kind.as_deref() {
                Some("dev") => DependencyScope::Test,
                Some("build") => DependencyScope::Provided,
                _ => DependencyScope::Compile,
            };
            let entry = if let Some(id) = workspace_module {
                OrderEntry::Module { id, scope }
            } else {
                let library_id = format!("cargo:{}", dependency.name);
                libraries.entry(library_id.clone()).or_insert_with(|| {
                    Library::new(library_id.clone(), dependency.name.clone(), Vec::new())
                });
                OrderEntry::Library {
                    id: library_id,
                    scope,
                }
            };
            if !dependencies.contains(&entry) {
                dependencies.push(entry);
            }
        }
        run_configurations.extend(package_run_configurations(
            package,
            project_root,
            tool,
            toolchain_name,
        ));
        modules.push(
            Module::new(module_id, package.name.clone(), kind, vec![content_root])
                .with_dependencies(dependencies),
        );
    }

    let mut libraries: Vec<Library> = libraries.into_values().collect();
    libraries.sort_by(|left, right| left.id.cmp(&right.id));
    (
        ImportResult::new(
            "cargo",
            ProjectModelSnapshot {
                modules,
                libraries,
                sdk,
            },
        )
        .with_warnings(warnings)
        .with_excluded_dirs(excluded_dirs),
        run_configurations,
    )
}

fn package_run_configurations(
    package: &CargoPackage,
    project_root: &Path,
    tool: &str,
    toolchain_name: Option<&str>,
) -> Vec<RunConfiguration> {
    let bins: Vec<&CargoTarget> = package
        .targets
        .iter()
        .filter(|target| target.kind.iter().any(|kind| kind == "bin"))
        .filter(|target| !target.name.trim().is_empty())
        .collect();
    let multiple = bins.len() > 1;
    bins.into_iter()
        .map(|target| {
            let bin = target.name.trim();
            let name = if multiple {
                format!("{} ({bin})", package.name)
            } else if bin != package.name {
                bin.to_string()
            } else {
                package.name.clone()
            };
            let manifest_path = package.manifest_path.to_string_lossy().into_owned();
            let mut configuration =
                RunConfiguration::new(format!("cargo:{}:{bin}", package.name), name, tool)
                    .with_type_id(crate::run_config::CARGO_CONFIGURATION_TYPE)
                    .with_working_directory(project_root.to_path_buf())
                    .with_option("keyide.auto", "true")
                    .with_option("keyide.target", format!("cargo:{}", package.name))
                    .with_option("cargo.manifest", manifest_path)
                    .with_option("cargo.package", package.name.clone())
                    .with_option("cargo.bin", bin);
            if let Some(toolchain_name) = toolchain_name {
                configuration = configuration.with_option("cargo.toolchain", toolchain_name);
            }
            configuration
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::external_system::ImportOptions;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn workspace_metadata(target: &Path) -> String {
        keyide_platform::serde_json::json!({
            "packages": [
                {
                    "id": "path+file:///work/app#0.1.0",
                    "name": "app",
                    "manifest_path": "/work/app/Cargo.toml",
                    "targets": [
                        {"name": "app", "kind": ["bin"], "src_path": "/work/app/src/main.rs"}
                    ],
                    "dependencies": [
                        {"name": "core", "kind": null, "path": "/work/core"},
                        {"name": "serde", "kind": "normal"}
                    ]
                },
                {
                    "id": "path+file:///work/core#0.1.0",
                    "name": "core",
                    "manifest_path": "/work/core/Cargo.toml",
                    "targets": [
                        {"name": "core", "kind": ["lib"], "src_path": "/work/core/src/lib.rs"}
                    ],
                    "dependencies": []
                }
            ],
            "workspace_members": ["path+file:///work/app#0.1.0", "path+file:///work/core#0.1.0"],
            "target_directory": target
        })
        .to_string()
    }

    #[test]
    fn metadata_maps_packages_targets_sources_and_dependencies() {
        let target = PathBuf::from("/work/target");
        let metadata: CargoMetadata =
            keyide_platform::serde_json::from_str(&workspace_metadata(&target))
                .expect("metadata JSON");
        let (result, run_configurations) =
            build_import_result(metadata, Path::new("/work"), "cargo", None, None);
        assert_eq!(result.system_id, "cargo");
        assert_eq!(result.model.modules.len(), 2);
        let app = result.model.module("cargo:app").expect("app module");
        assert_eq!(app.kind, ModuleKind::Executable);
        assert_eq!(app.content_roots[0].path, PathBuf::from("/work/app"));
        assert!(app.dependencies.iter().any(|dependency| matches!(
            dependency,
            OrderEntry::Module { id, .. } if id == "cargo:core"
        )));
        assert!(app.dependencies.iter().any(|dependency| matches!(
            dependency,
            OrderEntry::Library { id, .. } if id == "cargo:serde"
        )));
        assert!(
            result
                .model
                .libraries
                .iter()
                .any(|library| library.id == "cargo:serde")
        );
        assert_eq!(result.excluded_dirs, vec![target]);
        assert_eq!(run_configurations.len(), 1);
        let config = &run_configurations[0];
        assert_eq!(config.id, "cargo:app:app");
        assert_eq!(config.name, "app");
        assert_eq!(config.configuration_type(), "cargo");
        assert_eq!(config.program, "cargo");
        assert!(config.args.is_empty());
        assert_eq!(config.option("cargo.package"), Some("app"));
        assert_eq!(config.option("cargo.bin"), Some("app"));
        assert_eq!(
            config.option("cargo.manifest"),
            Some("/work/app/Cargo.toml")
        );
        assert_eq!(config.option("keyide.target"), Some("cargo:app"));
        assert_eq!(config.option("keyide.auto"), Some("true"));
        assert_eq!(
            config.working_directory.as_deref(),
            Some(Path::new("/work"))
        );
    }

    #[test]
    fn injected_metadata_runner_returns_an_import_result_without_spawning_cargo() {
        let base = std::env::temp_dir().join(format!("keyide-cargo-import-{}", std::process::id()));
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n")
            .expect("写 manifest");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main");
        let json = keyide_platform::serde_json::json!({
            "packages": [{
                "id": "path+file:///demo#0.1.0",
                "name": "demo",
                "manifest_path": root.join("Cargo.toml").to_string_lossy(),
                "targets": [{"name": "demo", "kind": ["bin"], "src_path": root.join("src/main.rs").to_string_lossy()}],
                "dependencies": []
            }],
            "workspace_members": ["path+file:///demo#0.1.0"],
            "target_directory": root.join("target").to_string_lossy()
        })
        .to_string();
        let system = CargoSystem::with_runner(Arc::new(move |_, _, _| Ok(json.clone())));
        let request = ImportRequest::new(root.clone(), ImportOptions::default());
        assert!(system.can_import(&root));
        let result = system
            .import(&request, &CancelToken::new())
            .expect("注入 metadata 可导入");
        assert_eq!(result.model.modules.len(), 1);
        assert_eq!(result.model.modules[0].name, "demo");
        assert_eq!(result.model.modules[0].kind, ModuleKind::Executable);
        assert!(
            result
                .excluded_dirs
                .iter()
                .any(|path| path.ends_with("target"))
        );
        let suggested = system.suggested_run_configurations(&root);
        assert_eq!(suggested.len(), 1);
        assert_eq!(suggested[0].id, "cargo:demo:demo");
        assert_eq!(suggested[0].name, "demo");
        assert_eq!(suggested[0].configuration_type(), "cargo");
        assert_eq!(suggested[0].option("cargo.package"), Some("demo"));
        assert_eq!(suggested[0].option("cargo.bin"), Some("demo"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn real_cargo_metadata_imports_dependency_free_project() {
        let base = std::env::temp_dir().join(format!("keyide-cargo-real-{}", std::process::id()));
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("写 manifest");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main");
        let mut options = ImportOptions::default();
        options
            .env
            .push(("CARGO_NET_OFFLINE".to_string(), "true".to_string()));
        let request = ImportRequest::new(root.clone(), options);
        let system = CargoSystem::new();
        let result = system
            .import(&request, &CancelToken::new())
            .expect("真实 cargo metadata 导入");
        let demo = result
            .model
            .module("cargo:demo")
            .expect("Cargo 包映射为模块");
        assert_eq!(demo.name, "demo");
        assert_eq!(demo.kind, ModuleKind::Executable);
        assert_eq!(demo.content_roots[0].path, root);
        assert!(
            demo.content_roots[0]
                .source_roots
                .iter()
                .any(|source| source.path == root.join("src"))
        );
        assert!(
            result
                .excluded_dirs
                .iter()
                .any(|directory| directory == &root.join("target"))
        );
        let suggested = system.suggested_run_configurations(&root);
        assert_eq!(suggested.len(), 1);
        assert_eq!(suggested[0].id, "cargo:demo:demo");
        assert_eq!(suggested[0].configuration_type(), "cargo");
        assert_eq!(suggested[0].option("cargo.package"), Some("demo"));
        assert_eq!(suggested[0].option("cargo.bin"), Some("demo"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_cargo_tool_is_reported_as_tool_missing() {
        let base =
            std::env::temp_dir().join(format!("keyide-cargo-missing-{}", std::process::id()));
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n")
            .expect("写 manifest");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main");
        let system = CargoSystem::with_tool("keyide-missing-cargo-tool");
        let request = ImportRequest::new(root.clone(), ImportOptions::default());
        assert!(matches!(
            system.import(&request, &CancelToken::new()),
            Err(ImportError::ToolMissing(_))
        ));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cancelled_import_does_not_run_metadata() {
        let base = std::env::temp_dir().join(format!("keyide-cargo-cancel-{}", std::process::id()));
        let root = base.join("project");
        std::fs::create_dir_all(&root).expect("建目录");
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n")
            .expect("写 manifest");
        let called = Arc::new(AtomicBool::new(false));
        let called_in_runner = Arc::clone(&called);
        let system = CargoSystem::with_runner(Arc::new(move |_, _, _| {
            called_in_runner.store(true, Ordering::SeqCst);
            Ok("{}".to_string())
        }));
        let cancel = CancelToken::new();
        cancel.cancel();
        let request = ImportRequest::new(root, ImportOptions::default());
        assert!(matches!(
            system.import(&request, &cancel),
            Err(ImportError::Cancelled)
        ));
        assert!(!called.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn malformed_metadata_output_returns_failed() {
        let base =
            std::env::temp_dir().join(format!("keyide-cargo-malformed-{}", std::process::id()));
        let root = base.join("project");
        std::fs::create_dir_all(&root).expect("建目录");
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n")
            .expect("写 manifest");
        let system = CargoSystem::with_runner(Arc::new(|_, _, _| Ok("not json".to_string())));
        let request = ImportRequest::new(root, ImportOptions::default());
        assert!(matches!(
            system.import(&request, &CancelToken::new()),
            Err(ImportError::Failed(message)) if message.contains("解析 cargo metadata 输出失败")
        ));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn can_import_finds_nested_cargo_manifest() {
        let base = std::env::temp_dir().join(format!("keyide-cargo-nested-{}", std::process::id()));
        let root = base.join("project");
        let nested = root.join("crates").join("member");
        std::fs::create_dir_all(&nested).expect("建嵌套目录");
        std::fs::write(nested.join("Cargo.toml"), "[package]\nname = \"member\"\n")
            .expect("写嵌套 manifest");
        let system = CargoSystem::new();
        assert!(system.can_import(&root));
        assert!(!system.can_import(&root.join("missing")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn multiple_bin_targets_generate_distinct_run_configurations() {
        let metadata: CargoMetadata =
            keyide_platform::serde_json::from_value(keyide_platform::serde_json::json!({
                "packages": [{
                    "id": "path+file:///work/multi#0.1.0",
                    "name": "multi",
                    "manifest_path": "/work/multi/Cargo.toml",
                    "targets": [
                        {"name": "one", "kind": ["bin"], "src_path": "/work/multi/src/bin/one.rs"},
                        {"name": "two", "kind": ["bin"], "src_path": "/work/multi/src/bin/two.rs"}
                    ],
                    "dependencies": []
                }],
                "workspace_members": ["path+file:///work/multi#0.1.0"],
                "target_directory": "/work/target"
            }))
            .expect("metadata JSON");
        let (_, configs) = build_import_result(metadata, Path::new("/work"), "cargo", None, None);
        assert_eq!(configs.len(), 2);
        assert_eq!(configs[0].id, "cargo:multi:one");
        assert_eq!(configs[0].name, "multi (one)");
        assert_eq!(configs[0].option("cargo.bin"), Some("one"));
        assert_eq!(configs[1].option("cargo.bin"), Some("two"));
        assert_eq!(configs[1].option("cargo.package"), Some("multi"));
    }

    #[test]
    fn build_command_maps_build_rebuild_clean_and_selected_package() {
        let base = std::env::temp_dir().join(format!("keyide-cargo-build-{}", std::process::id()));
        let root = base.join("project");
        std::fs::create_dir_all(&root).expect("建目录");
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n")
            .expect("写 manifest");
        let system = CargoSystem::with_tool("cargo");
        let mut options = ImportOptions::default();
        options
            .env
            .push(("KEYIDE_TEST_ENV".to_string(), "1".to_string()));
        let manifest_arg = root.join("Cargo.toml").to_string_lossy().into_owned();
        let build = system
            .build_command(&BuildRequest::new(
                root.clone(),
                options.clone(),
                BuildAction::Build,
                Some("cargo:app".into()),
            ))
            .expect("build 命令");
        assert_eq!(build.program, "cargo");
        assert_eq!(
            build.args,
            vec![
                "build".to_string(),
                "--manifest-path".to_string(),
                manifest_arg.clone(),
                "-p".to_string(),
                "app".to_string(),
            ]
        );
        assert_eq!(build.working_directory.as_deref(), Some(root.as_path()));
        assert!(
            build
                .env
                .contains(&("KEYIDE_TEST_ENV".to_string(), "1".to_string()))
        );
        assert!(
            build
                .env
                .contains(&("CARGO_TERM_COLOR".to_string(), "never".to_string()))
        );
        assert!(build.pre_commands.is_empty());

        let clean = system
            .build_command(&BuildRequest::new(
                root.clone(),
                options.clone(),
                BuildAction::Clean,
                Some("cargo:app".into()),
            ))
            .expect("clean 命令");
        assert_eq!(clean.args[0], "clean");
        assert!(clean.pre_commands.is_empty());

        let rebuild = system
            .build_command(&BuildRequest::new(
                root.clone(),
                options.clone(),
                BuildAction::Rebuild,
                Some("cargo:app".into()),
            ))
            .expect("rebuild 命令");
        assert_eq!(rebuild.args[0], "build");
        assert_eq!(rebuild.pre_commands.len(), 1);
        assert_eq!(rebuild.pre_commands[0].args[0], "clean");
        assert!(rebuild.display_line().contains("clean"));
        assert!(rebuild.display_line().contains("&&"));

        let test = system
            .build_command(&BuildRequest::new(
                root.clone(),
                options.clone(),
                BuildAction::Test,
                Some("cargo:app".into()),
            ))
            .expect("test 命令");
        assert_eq!(
            test.args,
            ["test", "--manifest-path", &manifest_arg, "-p", "app"]
        );
        assert_eq!(test.working_directory, build.working_directory);
        assert_eq!(test.env, build.env);
        assert!(matches!(
            system.build_command(&BuildRequest::new(
                root.clone(),
                ImportOptions::default(),
                BuildAction::Test,
                None,
            )),
            Err(BuildError::Failed(message)) if message.contains("选择")
        ));

        let workspace_build = system
            .build_command(&BuildRequest::new(
                root.clone(),
                options,
                BuildAction::Build,
                None,
            ))
            .expect("workspace build");
        assert!(!workspace_build.args.contains(&"-p".to_string()));

        assert!(matches!(
            system.build_command(&BuildRequest::new(
                root.join("missing"),
                ImportOptions::default(),
                BuildAction::Build,
                None,
            )),
            Err(BuildError::NotApplicable)
        ));
        assert!(matches!(
            system.build_command(&BuildRequest::new(
                root,
                ImportOptions::default(),
                BuildAction::Build,
                Some("bad-target".into()),
            )),
            Err(BuildError::Failed(_))
        ));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn explicit_toolchain_maps_to_sdk_suggestions_and_build_command() {
        let Some(toolchain) = crate::available_toolchains().into_iter().next() else {
            return;
        };
        let base =
            std::env::temp_dir().join(format!("keyide-cargo-toolchain-{}", std::process::id()));
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let metadata = keyide_platform::serde_json::json!({
            "packages": [{
                "id": "path+file:///demo#0.1.0",
                "name": "demo",
                "manifest_path": root.join("Cargo.toml").to_string_lossy(),
                "targets": [{"name": "demo", "kind": ["bin"], "src_path": root.join("src/main.rs").to_string_lossy()}],
                "dependencies": []
            }],
            "workspace_members": ["path+file:///demo#0.1.0"],
            "target_directory": root.join("target").to_string_lossy()
        })
        .to_string();
        let expected = metadata.clone();
        let system = CargoSystem::with_runner(Arc::new(move |_, _, tool| {
            assert!(
                Path::new(tool).is_file(),
                "import must use the resolved cargo: {tool}"
            );
            Ok(expected.clone())
        }));
        let mut options = ImportOptions::default();
        options
            .env
            .push(("RUSTUP_TOOLCHAIN".to_string(), toolchain.clone()));
        let result = system
            .import(
                &ImportRequest::new(root.clone(), options.clone()),
                &CancelToken::new(),
            )
            .expect("import with selected toolchain");
        let sdk = result.model.sdk.as_ref().expect("toolchain mapped to sdk");
        assert_eq!(sdk.version.as_deref(), Some(toolchain.as_str()));
        let suggested = system.suggested_run_configurations(&root);
        assert_eq!(
            suggested[0].option("cargo.toolchain"),
            Some(toolchain.as_str())
        );
        let build = system
            .build_command(&BuildRequest::new(
                root.clone(),
                options,
                BuildAction::Build,
                Some("cargo:demo".into()),
            ))
            .expect("build command");
        assert!(Path::new(&build.program).is_file());
        assert!(build.program != "cargo");
        assert!(
            build
                .env
                .contains(&("RUSTUP_TOOLCHAIN".to_string(), toolchain))
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cargo_script_filter_ignores_target_outputs() {
        assert!(cargo_script_filter(Path::new("Cargo.toml")));
        assert!(cargo_script_filter(Path::new("crates/app/Cargo.lock")));
        assert!(!cargo_script_filter(Path::new("target/Cargo.toml")));
        assert!(!cargo_script_filter(Path::new("src/main.rs")));
    }
}
