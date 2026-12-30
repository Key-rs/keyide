//! `cmake` 单元：CMake 工具窗口占位 + External System 导入实现（P4）。
//!
//! 解析轻量 `CMakeLists.txt` 产出目标模型，并在后台调用真实 `cmake` 配置生成
//! `compile_commands.json` 供 clangd 使用；命令可用 `KEYIDE_CMAKE` 覆盖。

pub(crate) mod parser;
pub mod targets;

pub use targets::TargetsPanel;

use keyide_ui::api::kit::AppContext as _;
use keyide_ui::api::kit::component::dock::panel_handle;
use keyide_ui::api::panels::{PanelFactory, PanelFacts};

/// 插件向通用 UI 注册的目标面板工厂。
pub fn targets_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| TargetsPanel::new(facts, cx))))
}

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use keyide_platform::execution::{
    ProcessConfig, ProcessEncoding, ProcessError, ProcessService, ProcessStdio,
};
use keyide_platform::external_system::{
    self, BuildAction, BuildCommand, BuildError, BuildRequest, ExternalProjectSystem, ImportError,
    ImportRequest, ImportResult, SyncDiagnostic,
};
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::project_model::{ProjectModelSnapshot, Sdk};
use keyide_platform::tasks::{CancelToken, ProgressReporter};
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};
use keyide_platform::vfs::LocalFileSystem;

pub type ConfigureRunner =
    Arc<dyn Fn(&ImportRequest, &CancelToken, &str) -> Result<(), ImportError> + Send + Sync>;

pub const COMPILE_COMMANDS_ARTIFACT_ID: &str = "compile_commands";

pub struct CMakePlugin;

impl Plugin for CMakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("cmake", "CMake", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        external_system::contribute(host, 0, Arc::new(CMakeSystem::new()));
        keyide_platform::file_types::contribute(
            host,
            keyide_platform::file_types::FileTypeDescriptor::new("cmake", "CMake")
                .with_file_name("CMakeLists.txt")
                .with_pattern("*.cmake")
                .with_icon("cmake"),
        );

        keyide_ui::api::panels::contribute_panel_factory(host, 0, "targets", targets_factory);
        contribute_tool_window(
            host,
            ToolWindowDescriptor::new("targets", "目标", ToolWindowAnchor::Right, 4)
                .with_hint("未找到 CMake 目标")
                // 归口未定（PLAN §2.5 缺口 4）：平台默认表把 `Services` 放在 BOTTOM，而实测右竖条
                // 没有一枚明显是目标管理的按钮。核实之前先按现状留在 RIGHT，不改名也不挪。
                // 归口未定，图标先取 CMake 工程 flavor 的工具窗字形：
                // CMakePlainProjectFlavor.getToolwindowIcon() → IDEACMakeIcons.CMakeToolWindow
                // → icons/expui/CMakeToolWindow@20x20_dark.svg（cmake core jar）
                .with_icon(include_bytes!(
                    "../assets/icons/CMakeToolWindow@20x20_dark.svg"
                )),
        );
    }
}

/// CMake 外部系统：检测 `CMakeLists.txt`、解析目标模型并调用 cmake 生成编译数据库。
pub struct CMakeSystem {
    tool: String,
    runner: Option<ConfigureRunner>,
}

impl Default for CMakeSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl CMakeSystem {
    pub fn new() -> Self {
        let tool = std::env::var("KEYIDE_CMAKE")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "cmake".to_string());
        Self { tool, runner: None }
    }

    /// 测试注入自定义配置运行器（根包集成测试使用）。
    pub fn with_runner(runner: ConfigureRunner) -> Self {
        Self {
            tool: "cmake".into(),
            runner: Some(runner),
        }
    }

    #[cfg(test)]
    fn with_tool(tool: impl Into<String>) -> Self {
        Self {
            tool: tool.into(),
            runner: None,
        }
    }
}

impl ExternalProjectSystem for CMakeSystem {
    fn id(&self) -> &'static str {
        "cmake"
    }

    fn display_name(&self) -> &'static str {
        "CMake"
    }

    fn can_import(&self, project_root: &Path) -> bool {
        LocalFileSystem.is_file(&project_root.join("CMakeLists.txt"))
    }

    /// 识别 CMake 脚本，但不把 in-source 配置生成的脚本当成源码修改。
    fn build_script_filter(&self) -> Option<fn(&Path) -> bool> {
        Some(|path| {
            if path
                .components()
                .any(|part| part.as_os_str() == "CMakeFiles")
            {
                return false;
            }
            match path.file_name().and_then(|name| name.to_str()) {
                Some("CMakeLists.txt") => true,
                Some(
                    "cmake_install.cmake"
                    | "CTestTestfile.cmake"
                    | "CPackConfig.cmake"
                    | "CPackSourceConfig.cmake",
                ) => false,
                _ => path
                    .extension()
                    .is_some_and(|extension| extension == "cmake"),
            }
        })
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

    fn supports_build(&self) -> bool {
        true
    }

    fn build_command(&self, request: &BuildRequest) -> Result<BuildCommand, BuildError> {
        let build_dir = request.build_dir();
        let mut args = vec![
            "--build".to_string(),
            build_dir.to_string_lossy().into_owned(),
        ];
        match request.action {
            BuildAction::Build => {
                if let Some(target) = &request.target {
                    args.push("--target".to_string());
                    args.push(target.clone());
                }
            }
            BuildAction::Rebuild => {
                args.push("--clean-first".to_string());
                if let Some(target) = &request.target {
                    args.push("--target".to_string());
                    args.push(target.clone());
                }
            }
            BuildAction::Clean => {
                args.push("--target".to_string());
                args.push("clean".to_string());
            }
            BuildAction::Test => return Err(BuildError::NotSupported),
        }
        Ok(BuildCommand::new(&self.tool)
            .with_args(args)
            .with_env(request.options.env.iter().cloned())
            .with_working_directory(request.project_root.clone()))
    }
}

impl CMakeSystem {
    fn import_inner(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
        progress: &ProgressReporter,
    ) -> Result<ImportResult, ImportError> {
        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        if !self.can_import(&request.project_root) {
            return Err(ImportError::NotApplicable);
        }

        progress.set_stage("解析 CMake 工程");
        progress.set_message("解析 CMakeLists.txt");
        progress.set_progress(1, Some(4));
        let parsed =
            parser::parse_cmake_project(&request.project_root).map_err(ImportError::Failed)?;
        let mut warnings = parsed.warnings;
        let mut diagnostics: Vec<SyncDiagnostic> = warnings
            .iter()
            .map(|warning| SyncDiagnostic::warning("cmake.parse-warning", warning.clone()))
            .collect();
        let build_dir = request.build_dir();

        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        progress.set_stage("配置 CMake 工程");
        progress.set_message("运行 cmake 配置");
        progress.set_progress(2, Some(4));
        let configured = match &self.runner {
            Some(runner) => runner(request, cancel, &self.tool),
            None => run_configure(&self.tool, request, cancel),
        };

        let mut compile_commands = None;
        let mut sdk = None;
        match configured {
            Ok(()) => {
                if cancel.is_cancelled() {
                    return Err(ImportError::Cancelled);
                }
                progress.set_message("收集编译数据库");
                progress.set_progress(3, Some(4));
                let database = build_dir.join("compile_commands.json");
                if LocalFileSystem.is_file(&database) {
                    compile_commands = Some(database);
                } else {
                    let message = format!("cmake 未生成 {}", database.display());
                    diagnostics.push(
                        SyncDiagnostic::warning("cmake.compile-commands-missing", message.clone())
                            .with_path(build_dir.clone()),
                    );
                    warnings.push(message);
                }
                sdk = read_cmake_sdk(&build_dir);
            }
            Err(ImportError::ToolMissing(message)) => {
                let warning = format!("{message}；已降级为解析模型，clangd 将退回单文件分析");
                diagnostics.push(
                    SyncDiagnostic::warning("cmake.tool-missing", warning.clone())
                        .with_path(build_dir.clone()),
                );
                warnings.push(warning);
            }
            Err(error) => return Err(error),
        }

        progress.set_stage("生成工程模型");
        progress.set_message("写入工程模型");
        progress.set_progress(4, Some(4));
        let mut result = ImportResult::new(
            self.id(),
            ProjectModelSnapshot {
                modules: parsed.modules,
                libraries: Vec::new(),
                sdk,
            },
        )
        .with_warnings(warnings)
        .with_diagnostics(diagnostics)
        .with_excluded_dirs(vec![build_dir.clone()]);
        if let Some(path) = compile_commands {
            result = result.with_artifact(COMPILE_COMMANDS_ARTIFACT_ID, path);
        }
        // 构建目录同时作为生成目录：存在产物/生成头文件时由同步服务纳入工作区模型。
        result.generated_dirs = vec![build_dir];
        Ok(result)
    }
}

fn configure_args(request: &ImportRequest, build_dir: &Path) -> Vec<String> {
    let mut args = vec![
        "-S".to_string(),
        request.project_root.to_string_lossy().into_owned(),
        "-B".to_string(),
        build_dir.to_string_lossy().into_owned(),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".to_string(),
    ];
    args.extend(request.options.extra_args.iter().cloned());
    args
}

fn run_configure(
    tool: &str,
    request: &ImportRequest,
    cancel: &CancelToken,
) -> Result<(), ImportError> {
    if cancel.is_cancelled() {
        return Err(ImportError::Cancelled);
    }
    let build_dir = request.build_dir();
    let process_config = ProcessConfig::new(tool)
        .with_args(configure_args(request, &build_dir))
        .with_env(
            request
                .options
                .env
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        )
        .with_stdin(ProcessStdio::Null)
        .with_encoding(ProcessEncoding::Utf8);
    let output = match ProcessService::new().run_capture(&process_config, cancel) {
        Ok(output) => output,
        Err(ProcessError::NotFound { .. }) => {
            return Err(ImportError::ToolMissing(format!(
                "未找到 {tool}（可用 KEYIDE_CMAKE 指定）"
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
        let tail = last_lines(&text, 8);
        let status = output
            .code
            .map(|code| format!("退出码 {code}"))
            .unwrap_or_else(|| "无退出码".to_string());
        return Err(ImportError::Failed(format!(
            "{tool} 配置失败（{status}）：{tail}"
        )));
    }
    Ok(())
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(count);
    lines[start..].join("\n")
}

fn read_cmake_sdk(build_dir: &Path) -> Option<Sdk> {
    let cache = LocalFileSystem
        .read_text(&build_dir.join("CMakeCache.txt"))
        .ok()?;
    let compiler = cache.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.starts_with("CMAKE_CXX_COMPILER:") || key.starts_with("CMAKE_C_COMPILER:") {
            let value = value.trim();
            (!value.is_empty()).then(|| PathBuf::from(value))
        } else {
            None
        }
    })?;
    Some(Sdk::new("CMake 工具链").with_path(compiler))
}
