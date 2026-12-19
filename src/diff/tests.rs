//! INF-P1.4b 产品 Diff 内容来源测试：真实应用/插件装配下的 workspace 与 vcs.revision
//! 解析、缺失内容与取消错误映射。

use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;

use keyide_platform::diff::{
    DiffContentRequest, DiffContentSource as _, DiffError, DiffRequest,
    VCS_REVISION_CONTENT_SOURCE, WORKSPACE_CONTENT_SOURCE,
};
use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::{VcsChangeList, VcsError, VcsProvider};

use super::WorkspaceContentSource;
use keyide_platform::diff::VcsRevisionContentSource;

fn has_git() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn git(root: &Path, args: &[&str]) -> Output {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("运行 git")
}

fn create_repo(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-diff-sources-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建工程目录");
    assert!(git(&root, &["init", "--quiet"]).status.success());
    assert!(
        git(&root, &["config", "user.name", "Keyide Test"])
            .status
            .success()
    );
    assert!(
        git(&root, &["config", "user.email", "test@example.com"])
            .status
            .success()
    );
    (base, root, config)
}

#[gpui_kit::test]
fn workspace_and_vcs_revision_sources_resolve_through_real_app_assembly(
    cx: &mut gpui_kit::TestAppContext,
) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("app");
    let readme = root.join("README.md");
    std::fs::write(&readme, "one\nkeep\nold\n").expect("写 README");
    assert!(git(&root, &["add", "README.md"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    std::fs::write(&readme, "one\nkeep\nnew\n").expect("改 README");
    let untracked = root.join("new.txt");
    std::fs::write(&untracked, "fresh\n").expect("写未跟踪文件");

    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装入工作区");
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let service = project.diff();
    assert_eq!(
        service
            .source(WORKSPACE_CONTENT_SOURCE)
            .map(|source| source.display_name()),
        Some("工作区")
    );
    assert_eq!(
        service
            .source(VCS_REVISION_CONTENT_SOURCE)
            .map(|source| source.display_name()),
        Some("版本库修订")
    );

    let cancel = CancelToken::new();
    let modified_request = DiffRequest::new(
        DiffContentRequest::vcs_revision(&root, &readme, "HEAD"),
        DiffContentRequest::workspace(&root, &readme),
    );
    let modified = service
        .compare(modified_request, &cancel)
        .expect("比较已修改文件");
    assert_eq!(modified.left.source, VCS_REVISION_CONTENT_SOURCE);
    assert_eq!(modified.right.source, WORKSPACE_CONTENT_SOURCE);
    assert_eq!(modified.left.text.replace("\r\n", "\n"), "one\nkeep\nold\n");
    assert_eq!(modified.right.text, "one\nkeep\nnew\n");
    assert_eq!(modified.change_count(), 1);
    assert_eq!(modified.left.path, readme);
    assert_eq!(modified.right.path, readme);

    // 未跟踪文件不在 HEAD 中：修订来源映射为 ContentNotFound。
    let untracked_request = DiffRequest::new(
        DiffContentRequest::vcs_revision(&root, &untracked, "HEAD"),
        DiffContentRequest::workspace(&root, &untracked),
    );
    assert!(matches!(
        service.compare(untracked_request, &cancel),
        Err(DiffError::ContentNotFound(_))
    ));

    // 新增文件左侧为空来源：只读取工作区内容并产生新增块。
    let added_request = DiffRequest::new(
        DiffContentRequest::empty(&root, &untracked),
        DiffContentRequest::workspace(&root, &untracked),
    );
    let added = service
        .compare(added_request, &cancel)
        .expect("比较新增文件");
    assert_eq!(added.left.source, "empty");
    assert_eq!(added.left.text, "");
    assert_eq!(added.right.text, "fresh\n");
    assert_eq!(added.change_count(), 1);

    // 工作区缺失文件映射为 ContentNotFound。
    let missing = root.join("missing.txt");
    assert!(matches!(
        service.read(&DiffContentRequest::workspace(&root, &missing), &cancel),
        Err(DiffError::ContentNotFound(_))
    ));
    std::fs::remove_dir_all(&base).ok();
}

struct RevisionCapabilityProvider {
    can_handle: bool,
    error: VcsError,
}

impl VcsProvider for RevisionCapabilityProvider {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn display_name(&self) -> &'static str {
        "Fake VCS"
    }

    fn can_handle(&self, _root: &Path) -> bool {
        self.can_handle
    }

    fn status(&self, _root: &Path, _cancel: &CancelToken) -> Result<VcsChangeList, VcsError> {
        Err(self.error.clone())
    }

    fn diff(&self, _root: &Path, _path: &Path, _cancel: &CancelToken) -> Result<String, VcsError> {
        Err(self.error.clone())
    }

    fn file_content(
        &self,
        _root: &Path,
        _path: &Path,
        _revision: &str,
        _cancel: &CancelToken,
    ) -> Result<String, VcsError> {
        Err(self.error.clone())
    }
}

#[test]
fn content_sources_map_cancellation_missing_files_and_provider_errors() {
    let base = std::env::temp_dir().join(format!("keyide-diff-source-unit-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    std::fs::create_dir_all(&root).expect("创建目录");
    let file = root.join("note.txt");
    std::fs::write(&file, "hello\n").expect("写文件");
    let cancel = CancelToken::new();

    let workspace = WorkspaceContentSource;
    assert_eq!(workspace.id(), WORKSPACE_CONTENT_SOURCE);
    assert_eq!(workspace.display_name(), "工作区");
    assert_eq!(
        workspace
            .read(&DiffContentRequest::workspace(&root, &file), &cancel)
            .expect("读取工作区文件"),
        "hello\n"
    );
    assert!(matches!(
        workspace.read(
            &DiffContentRequest::workspace(&root, root.join("absent.txt")),
            &cancel
        ),
        Err(DiffError::ContentNotFound(_))
    ));
    let finished = CancelToken::new();
    finished.cancel();
    assert_eq!(
        workspace.read(&DiffContentRequest::workspace(&root, &file), &finished),
        Err(DiffError::Cancelled)
    );

    let no_provider = VcsRevisionContentSource::new(Vec::new());
    assert_eq!(no_provider.id(), VCS_REVISION_CONTENT_SOURCE);
    assert_eq!(no_provider.display_name(), "版本库修订");
    let request = DiffContentRequest::vcs_revision(&root, &file, "HEAD");
    assert_eq!(
        no_provider.read(&request, &cancel),
        Err(DiffError::Failed("没有可用的版本控制提供者".to_string()))
    );
    let blank_revision = DiffContentRequest::vcs_revision(&root, &file, "   ");
    assert_eq!(
        no_provider.read(&blank_revision, &cancel),
        Err(DiffError::Failed("修订不能为空".to_string()))
    );
    assert_eq!(
        no_provider.read(&request, &finished),
        Err(DiffError::Cancelled)
    );

    let unsupported = VcsRevisionContentSource::new(vec![Arc::new(RevisionCapabilityProvider {
        can_handle: true,
        error: VcsError::Unsupported("no revisions".to_string()),
    })]);
    assert!(matches!(
        unsupported.read(&request, &cancel),
        Err(DiffError::SourceNotFound(message)) if message.contains("no revisions")
    ));

    let failed = VcsRevisionContentSource::new(vec![Arc::new(RevisionCapabilityProvider {
        can_handle: true,
        error: VcsError::Failed("git show failed".to_string()),
    })]);
    assert!(matches!(
        failed.read(&request, &cancel),
        Err(DiffError::ContentNotFound(message)) if message.contains("git show failed")
    ));

    let unhandled = VcsRevisionContentSource::new(vec![Arc::new(RevisionCapabilityProvider {
        can_handle: false,
        error: VcsError::Failed("should not be called".to_string()),
    })]);
    assert!(matches!(
        unhandled.read(&request, &cancel),
        Err(DiffError::ContentNotFound(_))
    ));

    std::fs::remove_dir_all(&base).ok();
}
