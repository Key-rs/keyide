//! Git 版本控制插件（P5）：通过本机 `git` CLI 读取状态/差异（`KEYIDE_GIT` 可覆盖命令），
//! 并贡献「差异」面板（icon None，按需 reveal，不占竖条与默认布局）。

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use gpui_kit::component::dock::DockPlacement;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::{self, FileStatus, VcsChange, VcsChangeList, VcsError, VcsProvider};
use keyide_platform::vfs::LocalFileSystem;

use crate::dock::panels;
use crate::plugin::{self, PanelFacts, PanelName, ToolWindowContribution};

pub struct GitPlugin;

impl Plugin for GitPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("git", "Git", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        vcs::contribute(host, 0, Arc::new(GitVcs::new()));

        let facts = PanelFacts {
            name: PanelName("diff"),
            title: "差异",
            hint: "选中变更文件的 unified diff（Git 插件）。",
            closable: true,
        };
        plugin::contribute_tool_window(
            host,
            ToolWindowContribution {
                name: facts.name,
                title: facts.title,
                hint: facts.hint,
                anchor: DockPlacement::Bottom,
                icon: None,
                closable: facts.closable,
                split: false,
                order: 5,
                plugin: "git",
                factory: panels::diff_factory(facts),
            },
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

    fn status(&self, root: &Path, cancel: &CancelToken) -> Result<VcsChangeList, VcsError> {
        check_cancel(cancel)?;
        let arguments = [
            "-C",
            root.to_str().unwrap_or("."),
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
        let relative = path.strip_prefix(root).unwrap_or(path);
        let relative_text = relative.to_string_lossy().into_owned();
        let arguments = [
            "-C",
            root.to_str().unwrap_or("."),
            "diff",
            "--no-color",
            "--",
            relative_text.as_str(),
        ];
        run_git(&self.program, &arguments, cancel)
    }
}

fn check_cancel(cancel: &CancelToken) -> Result<(), VcsError> {
    if cancel.is_cancelled() {
        Err(VcsError::Cancelled)
    } else {
        Ok(())
    }
}

fn run_git(program: &str, arguments: &[&str], cancel: &CancelToken) -> Result<String, VcsError> {
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|error| {
            VcsError::Failed(format!(
                "无法运行 `{program}`（可用 KEYIDE_GIT 指定）: {error}"
            ))
        })?;
    check_cancel(cancel)?;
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
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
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
