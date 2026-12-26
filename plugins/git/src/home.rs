use std::fs;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use keyide_platform::execution::{ProcessConfig, ProcessError, ProcessExitReason, ProcessService};
use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::VcsError;
use keyide_platform::vfs::LocalFileSystem;

const MAX_CONTROL_FILE_SIZE: u64 = 8192;
static NEXT_STAGE_ID: AtomicU64 = AtomicU64::new(0);

pub(super) fn branch(root: &Path) -> Option<String> {
    let marker = root.join(".git");
    let git_dir = if marker.is_dir() {
        marker
    } else {
        let link = read_control_file(&marker)?;
        let path = link
            .trim_end_matches(['\r', '\n'])
            .strip_prefix("gitdir: ")?;
        if path.is_empty() {
            return None;
        }
        root.join(path)
    };
    let head = read_control_file(&git_dir.join("HEAD"))?;
    let branch = head
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("ref: refs/heads/")?;
    (!branch.is_empty() && !branch.bytes().any(|byte| byte <= b' ' || byte == 0x7f))
        .then(|| branch.to_owned())
}

fn read_control_file(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_CONTROL_FILE_SIZE {
        return None;
    }
    let mut text = String::with_capacity(metadata.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(MAX_CONTROL_FILE_SIZE + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= MAX_CONTROL_FILE_SIZE).then_some(text)
}

pub(super) fn suggested_name(source: &str) -> Option<&str> {
    let source = if source.contains("://") {
        source.split(['?', '#']).next()?
    } else {
        source
    };
    let name = source
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\', ':'])
        .next()?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    (!name.is_empty()).then_some(name)
}

pub(super) fn clone(
    program: &str,
    source: &str,
    destination: &Path,
    cancel: &CancelToken,
) -> Result<(), VcsError> {
    super::check_cancel(cancel)?;
    #[cfg(windows)]
    if Path::new(program)
        .extension()
        .is_some_and(|extension| !extension.eq_ignore_ascii_case("exe"))
    {
        return Err(failed("请将 KEYIDE_GIT 指向 Git 可执行文件，而不是脚本。"));
    }
    if source.trim().is_empty() || source.chars().any(char::is_control) {
        return Err(failed("请输入有效的仓库 URL 或本地仓库路径。"));
    }
    let parent = destination
        .parent()
        .filter(|parent| destination.is_absolute() && parent.is_dir())
        .ok_or_else(|| failed(format!("目标的父目录不存在：{}", destination.display())))?;
    ensure_vacant(destination)?;
    // Clone out of the final path. If another process creates the destination meanwhile,
    // publish will refuse it instead of letting Git write into the other process's directory.
    let stage = CloneStage::new(parent)?;
    let checkout = stage.0.join("repository");
    let checkout_arg = checkout
        .to_str()
        .ok_or_else(|| failed("目标目录名称不是有效的 UTF-8 文本。"))?;
    let config = ProcessConfig::new(program)
        .with_args([
            "-c",
            "core.hooksPath=.git/hooks",
            "clone",
            "--no-local",
            "--no-recurse-submodules",
            "--template=",
            "--",
            source,
            checkout_arg,
        ])
        .with_env([
            ("GIT_ALLOW_PROTOCOL", "file:git:http:https:ssh"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GCM_INTERACTIVE", "Never"),
        ])
        .with_working_directory(parent)
        .with_timeout(Duration::from_secs(600));
    let output =
        ProcessService::new()
            .run_capture(&config, cancel)
            .map_err(|error| match error {
                ProcessError::Cancelled => VcsError::Cancelled,
                error => failed(error.to_string()),
            })?;
    if !output.success() {
        if output.reason == ProcessExitReason::Timeout {
            return Err(failed("等待仓库克隆完成时超时。"));
        }
        // Git diagnostics can contain credentials from the remote URL.
        return Err(failed(match output.code {
            Some(code) => {
                format!("克隆进程退出（代码 {code}）。请检查仓库地址、访问权限和网络连接。")
            }
            None => "克隆进程意外结束。请检查仓库地址和访问权限。".to_string(),
        }));
    }
    super::check_cancel(cancel)?;
    ensure_vacant(destination)?;
    LocalFileSystem::new()
        .move_path(&checkout, destination)
        .map_err(|error| failed(error.to_string()))
}

fn failed(message: impl Into<String>) -> VcsError {
    VcsError::Failed(message.into())
}

fn ensure_vacant(destination: &Path) -> Result<(), VcsError> {
    match fs::symlink_metadata(destination) {
        Ok(_) => Err(failed(format!("目标已存在：{}", destination.display()))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failed(format!(
            "无法检查 {}：{error}",
            destination.display()
        ))),
    }
}

struct CloneStage(PathBuf);

impl CloneStage {
    fn new(parent: &Path) -> Result<Self, VcsError> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let sequence = NEXT_STAGE_ID.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            ".keyide-clone-{}-{stamp}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path).map_err(|error| failed(format!("无法创建临时目录：{error}")))?;
        Ok(Self(path))
    }
}

impl Drop for CloneStage {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0)
            && error.kind() != ErrorKind::NotFound
        {
            keyide_platform::debug_log::warn(format!("无法清理 {}：{error}", self.0.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_worktree_uses_its_own_head_and_omits_detached_branch() {
        let temp = CloneStage::new(&std::env::temp_dir()).unwrap();
        let worktree = temp.0.join("worktree");
        let git_dir = temp.0.join("repo/.git/worktrees/worktree");
        fs::create_dir_all(&worktree).unwrap();
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(
            worktree.join(".git"),
            "gitdir: ../repo/.git/worktrees/worktree\r\n",
        )
        .unwrap();
        fs::write(temp.0.join("repo/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let head = git_dir.join("HEAD");
        fs::write(&head, "ref: refs/heads/feature/home\r\n").unwrap();
        assert_eq!(branch(&worktree).as_deref(), Some("feature/home"));
        fs::write(&head, "2f62dced95481de27f1aeb3931c3133eff33afbd\n").unwrap();
        assert_eq!(branch(&worktree), None);
    }

    #[test]
    fn clone_leaves_an_existing_destination_untouched() {
        let temp = CloneStage::new(&std::env::temp_dir()).unwrap();
        let destination = temp.0.join("existing");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("keep"), "preexisting data").unwrap();
        let error = clone("unused", "unused", &destination, &CancelToken::new()).unwrap_err();
        assert!(error.to_string().contains("目标已存在"));
        assert_eq!(
            fs::read_to_string(destination.join("keep")).unwrap(),
            "preexisting data"
        );
    }
}
