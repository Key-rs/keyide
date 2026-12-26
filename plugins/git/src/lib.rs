//! Git 版本控制插件（P5 → INF-P1.4a）：通过本机 `git` CLI 读取状态/差异、提交、
//! 暂存/取消暂存、回滚、历史与行注解（`KEYIDE_GIT` 可覆盖命令），并贡献 `vcs.revision`
//! 内容来源（读取 `git show {revision}:{relative}`）与 IDEA 风格「差异」工具窗口
//! （icon None，按需 reveal，不占竖条与默认布局）。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::settings::SettingScope;
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};
use keyide_platform::ui::settings::{ConfigurableEP, contribute_project_configurable};

use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::{
    self as platform_vcs, CommitRequest, CommitResult, FileStatus, VcsAnnotationLine,
    VcsCapabilities, VcsChange, VcsChangeList, VcsError, VcsProvider, VcsRevision,
    VcsSettingsSupport,
};
use keyide_platform::vfs::LocalFileSystem;

pub mod commit;
pub mod diff;
mod home;
pub mod settings;
pub mod vcs;

pub use commit::CommitPanel as CommitChangesPanel;
pub use diff::DiffPanel;
pub use vcs::*;

use keyide_ui::api::kit::AppContext as _;
use keyide_ui::api::kit::component::dock::panel_handle;
use keyide_ui::api::panels::{PanelFactory, PanelFacts};

/// 插件向通用 UI 注册的提交面板工厂。
pub fn commit_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |window, cx| {
        panel_handle(cx.new(move |cx| commit::CommitPanel::new(facts, window, cx)))
    })
}

/// 插件向通用 UI 注册的差异面板工厂。
pub fn diff_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| diff::DiffPanel::new(facts, cx))))
}

pub struct GitPlugin;

impl Plugin for GitPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("git", "Git", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        settings::register_factories();
        let git: Arc<dyn VcsProvider> = Arc::new(GitVcs::new());
        platform_vcs::contribute(host, 0, git.clone());
        keyide_platform::diff::contribute_content_source(
            host,
            10,
            Arc::new(keyide_platform::diff::VcsRevisionContentSource::new(vec![
                git,
            ])),
        );

        contribute_tool_window(
            host,
            ToolWindowDescriptor::new("diff", "差异", ToolWindowAnchor::Bottom, 5)
                .with_hint("IDEA 风格差异查看器：选中变更文件对比 HEAD 与工作区（Git 插件）。"),
        );
        keyide_ui::api::panels::contribute_panel_factory(host, 0, "commit", commit_factory);
        keyide_ui::api::panels::contribute_panel_factory(host, 0, "diff", diff_factory);
        contribute_project_configurable(
            host,
            ConfigurableEP::new("vcs.git", "Git")
                .with_description("配置 Git 可执行文件、提交/推送行为与受保护分支。")
                .with_keywords([
                    "git",
                    "版本控制",
                    "提交",
                    "推送",
                    "分支",
                    "可执行文件",
                    "受保护分支",
                ])
                .in_scope(SettingScope::Project)
                .with_parent("vcs")
                .with_group_weight(-500)
                .with_factory_key("vcs.git"),
        );
    }
}

pub struct GitVcs {
    program: String,
}

impl Default for GitVcs {
    fn default() -> Self {
        Self::new()
    }
}

impl GitVcs {
    pub fn new() -> Self {
        let program = std::env::var("KEYIDE_GIT")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "git".to_string());
        Self { program }
    }

    fn root_arg(root: &Path) -> &str {
        root.to_str().unwrap_or(".")
    }

    fn head_exists(&self, root: &Path, cancel: &CancelToken) -> Result<bool, VcsError> {
        let output = run_git_output(
            &self.program,
            &[
                "-C",
                Self::root_arg(root),
                "rev-parse",
                "--verify",
                "--quiet",
                "HEAD",
            ],
            cancel,
        )?;
        Ok(output.status.success())
    }
}

impl VcsProvider for GitVcs {
    fn id(&self) -> &'static str {
        "git"
    }

    fn display_name(&self) -> &'static str {
        "Git"
    }

    fn can_handle(&self, root: &Path) -> bool {
        let marker = root.join(".git");
        LocalFileSystem.is_dir(&marker) || LocalFileSystem.is_file(&marker)
    }

    fn current_branch(&self, root: &Path) -> Option<String> {
        home::branch(root)
    }

    fn supports_clone(&self) -> bool {
        true
    }

    fn clone_directory_name<'a>(&self, source: &'a str) -> Option<&'a str> {
        home::suggested_name(source)
    }

    fn clone_repository(
        &self,
        source: &str,
        destination: &Path,
        cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        home::clone(&self.program, source, destination, cancel)
    }

    fn settings_support(&self) -> VcsSettingsSupport {
        VcsSettingsSupport {
            display_name: "Git",
            standard_options: &["Update"],
        }
    }

    fn status(&self, root: &Path, cancel: &CancelToken) -> Result<VcsChangeList, VcsError> {
        check_cancel(cancel)?;
        let arguments = [
            "-C",
            Self::root_arg(root),
            "status",
            "--porcelain=v1",
            "-b",
            "--untracked-files=all",
        ];
        let output = run_git(&self.program, &arguments, cancel)?;
        Ok(parse_git_status(root, &output))
    }

    fn diff(&self, root: &Path, path: &Path, cancel: &CancelToken) -> Result<String, VcsError> {
        check_cancel(cancel)?;
        let relative = relative_git_path(root, path)?;
        let arguments = [
            "-C",
            Self::root_arg(root),
            "diff",
            "--no-color",
            "--",
            relative.as_str(),
        ];
        run_git(&self.program, &arguments, cancel)
    }

    fn file_content(
        &self,
        root: &Path,
        path: &Path,
        revision: &str,
        cancel: &CancelToken,
    ) -> Result<String, VcsError> {
        self.file_content_bytes(root, path, revision, cancel)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    fn file_content_bytes(
        &self,
        root: &Path,
        path: &Path,
        revision: &str,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, VcsError> {
        check_cancel(cancel)?;
        let revision = revision.trim();
        if revision.is_empty() {
            return Err(VcsError::Failed("修订不能为空".to_string()));
        }
        let relative = relative_git_path(root, path)?;
        let spec = format!("{revision}:{relative}");
        let output = run_git_output(
            &self.program,
            &["-C", Self::root_arg(root), "show", spec.as_str()],
            cancel,
        )?;
        output_bytes(&self.program, output)
    }

    fn capabilities(&self) -> VcsCapabilities {
        VcsCapabilities::ALL
    }

    fn stage(&self, root: &Path, paths: &[PathBuf], cancel: &CancelToken) -> Result<(), VcsError> {
        if paths.is_empty() {
            return Ok(());
        }
        let relative = relative_git_paths(root, paths)?;
        let mut arguments = vec![
            "-C".to_string(),
            Self::root_arg(root).to_string(),
            "add".to_string(),
            "-A".to_string(),
            "--".to_string(),
        ];
        arguments.extend(relative);
        run_git_owned(&self.program, &arguments, cancel).map(|_| ())
    }

    fn unstage(
        &self,
        root: &Path,
        paths: &[PathBuf],
        cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        if paths.is_empty() {
            return Ok(());
        }
        let relative = relative_git_paths(root, paths)?;
        let mut arguments = if self.head_exists(root, cancel)? {
            vec![
                "-C".to_string(),
                Self::root_arg(root).to_string(),
                "reset".to_string(),
                "-q".to_string(),
                "HEAD".to_string(),
                "--".to_string(),
            ]
        } else {
            vec![
                "-C".to_string(),
                Self::root_arg(root).to_string(),
                "rm".to_string(),
                "--cached".to_string(),
                "--ignore-unmatch".to_string(),
                "-q".to_string(),
                "--".to_string(),
            ]
        };
        arguments.extend(relative);
        run_git_owned(&self.program, &arguments, cancel).map(|_| ())
    }

    fn commit(
        &self,
        root: &Path,
        request: &CommitRequest,
        cancel: &CancelToken,
    ) -> Result<CommitResult, VcsError> {
        let message = request.message.trim();
        if message.is_empty() {
            return Err(VcsError::Failed("请填写提交消息".to_string()));
        }
        if request.paths.is_empty() {
            return Err(VcsError::Failed("请选择要提交的更改".to_string()));
        }
        let relative = relative_git_paths(root, &request.paths)?;
        let mut add_arguments = vec![
            "-C".to_string(),
            Self::root_arg(root).to_string(),
            "add".to_string(),
            "-A".to_string(),
            "--".to_string(),
        ];
        add_arguments.extend(relative.iter().cloned());
        run_git_owned(&self.program, &add_arguments, cancel)?;

        let mut commit_arguments = vec![
            "-C".to_string(),
            Self::root_arg(root).to_string(),
            "commit".to_string(),
            "-m".to_string(),
            message.to_string(),
        ];
        if request.amend {
            commit_arguments.push("--amend".to_string());
        }
        commit_arguments.push("--".to_string());
        commit_arguments.extend(relative);
        run_git_owned(&self.program, &commit_arguments, cancel)?;

        let revision = run_git(
            &self.program,
            &["-C", Self::root_arg(root), "rev-parse", "--short", "HEAD"],
            cancel,
        )?
        .trim()
        .to_string();
        Ok(CommitResult {
            revision,
            summary: message.lines().next().unwrap_or(message).to_string(),
        })
    }

    fn push(&self, root: &Path, cancel: &CancelToken) -> Result<String, VcsError> {
        check_cancel(cancel)?;
        run_git(&self.program, &["-C", Self::root_arg(root), "push"], cancel)
    }

    fn rollback(
        &self,
        root: &Path,
        paths: &[PathBuf],
        cancel: &CancelToken,
    ) -> Result<(), VcsError> {
        let head_exists = self.head_exists(root, cancel)?;
        for path in paths {
            check_cancel(cancel)?;
            let relative = relative_git_path(root, path)?;
            let in_index = run_git_output(
                &self.program,
                &[
                    "-C",
                    Self::root_arg(root),
                    "ls-files",
                    "--error-unmatch",
                    "--",
                    relative.as_str(),
                ],
                cancel,
            )?
            .status
            .success();
            if head_exists {
                // 已跟踪文件（含已暂存修改/删除）：优先从 HEAD 恢复工作区与索引。
                let restored = run_git_output(
                    &self.program,
                    &[
                        "-C",
                        Self::root_arg(root),
                        "checkout",
                        "-q",
                        "HEAD",
                        "--",
                        relative.as_str(),
                    ],
                    cancel,
                )?;
                if restored.status.success() {
                    continue;
                }
            }
            if in_index {
                // 新加入索引但不在 HEAD 中：回滚等价于删除该文件。
                let arguments = vec![
                    "-C".to_string(),
                    Self::root_arg(root).to_string(),
                    "rm".to_string(),
                    "-f".to_string(),
                    "-q".to_string(),
                    "--".to_string(),
                    relative,
                ];
                run_git_owned(&self.program, &arguments, cancel)?;
            } else if path.exists() {
                if path.is_dir() {
                    std::fs::remove_dir_all(path).map_err(|error| {
                        VcsError::Failed(format!("{}: {error}", path.display()))
                    })?;
                } else {
                    std::fs::remove_file(path).map_err(|error| {
                        VcsError::Failed(format!("{}: {error}", path.display()))
                    })?;
                }
            }
        }
        Ok(())
    }

    fn history(
        &self,
        root: &Path,
        path: Option<&Path>,
        limit: usize,
        cancel: &CancelToken,
    ) -> Result<Vec<VcsRevision>, VcsError> {
        check_cancel(cancel)?;
        if limit == 0 {
            return Ok(Vec::new());
        }
        if !self.head_exists(root, cancel)? {
            return Ok(Vec::new());
        }
        let spec = format!("--max-count={limit}");
        let format = "--format=%H%x1f%h%x1f%an%x1f%ae%x1f%aI%x1f%s%x1f%P%x1f%B%x1e";
        let mut arguments = vec!["-C", Self::root_arg(root), "log", spec.as_str(), format];
        let relative = path.map(|path| relative_git_path(root, path)).transpose()?;
        if let Some(relative) = relative.as_deref() {
            arguments.push("--");
            arguments.push(relative);
        }
        let output = run_git(&self.program, &arguments, cancel)?;
        Ok(parse_git_history(&output))
    }

    fn annotate(
        &self,
        root: &Path,
        path: &Path,
        cancel: &CancelToken,
    ) -> Result<Vec<VcsAnnotationLine>, VcsError> {
        check_cancel(cancel)?;
        let relative = relative_git_path(root, path)?;
        let output = run_git(
            &self.program,
            &[
                "-C",
                Self::root_arg(root),
                "blame",
                "--line-porcelain",
                "--",
                relative.as_str(),
            ],
            cancel,
        )?;
        Ok(parse_git_annotations(&output))
    }
}

fn check_cancel(cancel: &CancelToken) -> Result<(), VcsError> {
    if cancel.is_cancelled() {
        Err(VcsError::Cancelled)
    } else {
        Ok(())
    }
}

fn relative_git_path(root: &Path, path: &Path) -> Result<String, VcsError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| VcsError::Failed(format!("路径不在仓库根下：{}", path.display())))?;
    Ok(relative.to_string_lossy().replace('\\', "/"))
}

fn relative_git_paths(root: &Path, paths: &[PathBuf]) -> Result<Vec<String>, VcsError> {
    paths
        .iter()
        .map(|path| relative_git_path(root, path))
        .collect()
}

fn run_git_output(
    program: &str,
    arguments: &[&str],
    cancel: &CancelToken,
) -> Result<Output, VcsError> {
    check_cancel(cancel)?;
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|error| {
            VcsError::Failed(format!(
                "无法运行 `{program}`（可用 KEYIDE_GIT 指定）: {error}"
            ))
        })?;
    check_cancel(cancel)?;
    Ok(output)
}

fn output_bytes(program: &str, output: Output) -> Result<Vec<u8>, VcsError> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        return Err(VcsError::Failed(format!(
            "{program} 退出状态 {}：{detail}",
            output.status
        )));
    }
    Ok(output.stdout)
}

fn output_text(program: &str, output: Output) -> Result<String, VcsError> {
    output_bytes(program, output).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn run_git(program: &str, arguments: &[&str], cancel: &CancelToken) -> Result<String, VcsError> {
    let output = run_git_output(program, arguments, cancel)?;
    output_text(program, output)
}

fn run_git_owned(
    program: &str,
    arguments: &[String],
    cancel: &CancelToken,
) -> Result<String, VcsError> {
    check_cancel(cancel)?;
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|error| {
            VcsError::Failed(format!(
                "无法运行 `{program}`（可用 KEYIDE_GIT 指定）: {error}"
            ))
        })?;
    check_cancel(cancel)?;
    output_text(program, output)
}

fn parse_git_status(root: &Path, output: &str) -> VcsChangeList {
    let mut branch = None;
    let mut changes = Vec::new();
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            branch = parse_branch(rest);
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let status = &line[..2];
        let raw_path = line[3..].trim();
        let chars: Vec<char> = status.chars().collect();
        let x = chars.first().copied().unwrap_or(' ');
        let y = chars.get(1).copied().unwrap_or(' ');
        let status = match (x, y) {
            ('?', '?') => FileStatus::Untracked,
            ('!', '!') => continue,
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D') => FileStatus::Conflicted,
            ('R', _) | (_, 'R') | ('C', _) | (_, 'C') => FileStatus::Renamed,
            ('A', _) => FileStatus::Added,
            ('D', _) | (_, 'D') => FileStatus::Deleted,
            _ => FileStatus::Modified,
        };
        let path_text = raw_path
            .rsplit_once(" -> ")
            .map(|(_, new_path)| new_path)
            .unwrap_or(raw_path)
            .trim_matches('"');
        if path_text.is_empty() {
            continue;
        }
        changes.push(VcsChange::new(root.join(path_text), status));
    }
    VcsChangeList {
        root: root.to_path_buf(),
        branch,
        changes,
    }
}

fn parse_git_history(output: &str) -> Vec<VcsRevision> {
    let mut revisions = Vec::new();
    for record in output.split('\u{1e}') {
        let record = record.trim_start_matches(['\r', '\n']);
        if record.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = record.splitn(8, '\u{1f}').collect();
        if fields.len() < 8 {
            continue;
        }
        revisions.push(VcsRevision {
            id: fields[0].to_string(),
            short_id: fields[1].to_string(),
            author: fields[2].to_string(),
            email: fields[3].to_string(),
            date: fields[4].to_string(),
            summary: fields[5].to_string(),
            parents: fields[6].split_whitespace().map(str::to_string).collect(),
            message: fields[7].trim_end().to_string(),
        });
    }
    revisions
}

struct AnnotationBuilder {
    revision: String,
    line: u32,
    author: String,
    email: String,
    timestamp: i64,
    timezone: String,
    summary: String,
}

fn parse_git_annotations(output: &str) -> Vec<VcsAnnotationLine> {
    let mut annotations = Vec::new();
    let mut current: Option<AnnotationBuilder> = None;
    for raw in output.lines() {
        if let Some(content) = raw.strip_prefix('\t') {
            if let Some(builder) = current.take() {
                annotations.push(VcsAnnotationLine {
                    line: builder.line,
                    revision: builder.revision,
                    author: builder.author,
                    email: builder.email,
                    timestamp: builder.timestamp,
                    timezone: builder.timezone,
                    summary: builder.summary,
                    content: content.to_string(),
                });
            }
            continue;
        }
        let fields: Vec<&str> = raw.split_whitespace().collect();
        if fields.len() >= 3
            && fields[0].len() >= 8
            && fields[0].chars().all(|ch| ch.is_ascii_hexdigit())
            && fields[1].parse::<u32>().is_ok()
            && fields[2].parse::<u32>().is_ok()
        {
            current = Some(AnnotationBuilder {
                revision: fields[0].to_string(),
                line: fields[2].parse().unwrap_or(1),
                author: String::new(),
                email: String::new(),
                timestamp: 0,
                timezone: String::new(),
                summary: String::new(),
            });
            continue;
        }
        let Some(builder) = current.as_mut() else {
            continue;
        };
        if let Some(value) = raw.strip_prefix("author ") {
            builder.author = value.to_string();
        } else if let Some(value) = raw.strip_prefix("author-mail ") {
            builder.email = value
                .trim()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .to_string();
        } else if let Some(value) = raw.strip_prefix("author-time ") {
            builder.timestamp = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = raw.strip_prefix("author-tz ") {
            builder.timezone = value.trim().to_string();
        } else if let Some(value) = raw.strip_prefix("summary ") {
            builder.summary = value.to_string();
        }
    }
    annotations
}

fn parse_branch(rest: &str) -> Option<String> {
    let rest = rest.trim();
    if let Some(name) = rest.strip_prefix("No commits yet on ") {
        return Some(name.trim().to_string());
    }
    let head = rest.split("...").next().unwrap_or(rest);
    head.split_whitespace()
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}
