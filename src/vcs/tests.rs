//! `VcsRuntime` 测试：真实 git 仓库状态/变更/差异读取，以及无 VCS 时的空闲降级。

use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::Application;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::vcs::FileStatus;

struct TestVcsPlugin(Arc<dyn VcsProvider>);

impl Plugin for TestVcsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("test.git-vcs", "Test Git VCS", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        vcs::contribute(host, 0, self.0.clone());
    }
}

fn temp_repo(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("keyide-vcs-rt-{}-{tag}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).expect("建测试仓库目录");
    root
}

fn git(root: &Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("运行 git")
}

fn has_git() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[gpui_kit::test]
fn git_status_lists_changes_and_select_file_loads_unified_diff(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let root = temp_repo("git");
    assert!(git(&root, &["init", "--quiet"]).status.success());
    let readme = root.join("README.md");
    std::fs::write(&readme, "first line\nsecond line\n").expect("写 README");
    assert!(git(&root, &["add", "README.md"]).status.success());
    assert!(
        git(
            &root,
            &[
                "-c",
                "user.name=Keyide Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-q",
                "-m",
                "init",
            ],
        )
        .status
        .success()
    );
    std::fs::write(&readme, "first line\nchanged line\nsecond line\n").expect("改 README");
    std::fs::write(root.join("new.txt"), "untracked\n").expect("写未跟踪文件");

    let app = Application::new(root.join("config"));
    app.extensions()
        .declare(&vcs::VCS_EP)
        .expect("声明 VCS 扩展点");
    let provider: Arc<dyn VcsProvider> = Arc::new(crate::plugins::git::GitVcs::new());
    let plugin = TestVcsPlugin(provider);
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let project = app.open_folder(&root).expect("打开工程");
    let runtime = cx.update(|cx| cx.new(VcsRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
        });
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert_eq!(runtime.provider_name(), Some("Git"));
        assert!(runtime.branch().is_some(), "应读到当前分支");
        assert_eq!(runtime.changes().len(), 2, "{:?}", runtime.changes());
        assert!(
            runtime
                .changes()
                .iter()
                .any(|change| change.path == readme && change.status == FileStatus::Modified)
        );
        assert!(runtime.changes().iter().any(|change| {
            change.path == root.join("new.txt") && change.status == FileStatus::Untracked
        }));
    });

    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| runtime.select_file(&readme, cx));
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.selected(), Some(readme.as_path()));
        assert!(runtime.diff_error().is_none(), "{:?}", runtime.diff_error());
        assert_eq!(runtime.diff().files.len(), 1);
        let hunk = &runtime.diff().files[0].hunks[0];
        assert!(hunk.lines.iter().any(|line| line.kind
            == keyide_platform::diff::DiffLineKind::Added
            && line.text == "changed line"));
        assert!(runtime.diff_text().contains("changed line"));
        assert_eq!(relative_display(Some(&root), &readme), "README.md");
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn plain_folder_without_vcs_stays_idle(cx: &mut TestAppContext) {
    let root = temp_repo("plain");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开工程");
    let runtime = cx.update(|cx| cx.new(VcsRuntime::new));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.open_project(Some(root.clone()), &project, cx);
        });
    });
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Idle);
        assert!(runtime.provider_name().is_none());
        assert!(runtime.changes().is_empty());
        assert!(runtime.selected().is_none());
    });
    std::fs::remove_dir_all(&root).ok();
}
