//! `VcsRuntime` 测试：真实 git 仓库状态/变更/差异读取，以及无 VCS 时的空闲降级。

use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::Application;
use keyide_platform::diff::SideRowKind;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::vcs::FileStatus;

struct TestVcsPlugin(Arc<dyn VcsProvider>);

impl Plugin for TestVcsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("test.git-vcs", "Test Git VCS", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        vcs::contribute(host, 0, self.0.clone());
        keyide_platform::diff::contribute_content_source(
            host,
            10,
            Arc::new(keyide_platform::diff::VcsRevisionContentSource::new(vec![
                self.0.clone(),
            ])),
        );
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
    crate::diff::declare_extensions(&app);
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
        let structured = runtime.diff_result().expect("应生成结构化并排差异");
        assert_eq!(structured.change_count(), 1);
        assert_eq!(structured.left.source, "vcs.revision");
        assert_eq!(structured.right.source, "workspace");
        assert!(structured.left.text.contains("second line"));
        assert!(structured.right.text.contains("changed line"));
        assert_eq!(
            structured
                .diff
                .rows()
                .iter()
                .filter(|row| row.change_index.is_some())
                .count(),
            1
        );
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

#[gpui_kit::test]
fn saving_a_dirty_document_refreshes_git_status_and_selected_diff(cx: &mut TestAppContext) {
    use gpui_kit::AnyWindowHandle;
    use gpui_kit::test::TestWindowExt as _;

    if !has_git() {
        return;
    }
    let root = temp_repo("save-refresh");
    assert!(git(&root, &["init", "--quiet"]).status.success());
    let readme = root.join("README.md");
    std::fs::write(&readme, "first line\nsecond line\n").expect("write README");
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
    let config = root.with_file_name(format!(
        "keyide-vcs-cfg-{}-save-refresh",
        std::process::id()
    ));
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("init project");
    });
    cx.run_until_parked();
    let vcs = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VcsRuntime"));
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert!(runtime.changes().is_empty(), "clean repo before edit");
    });

    let window = cx.open_window(
        gpui_kit::size(gpui_kit::px(1384.), gpui_kit::px(992.)),
        |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        },
    );
    let window: AnyWindowHandle = window.into();
    cx.update_window(window, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("editor session");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("project")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(&readme, &vfs, window, cx)
                .expect("open README");
        });
        let editor = session
            .read(cx)
            .active_tab()
            .expect("active tab")
            .editor()
            .clone();
        editor.update(cx, |state, cx| {
            state.insert("changed line\n", window, cx);
        });
        window.dispatch_action(Box::new(crate::workspace_actions::SaveAllAction), cx);
        window.render_frame(cx);
    })
    .expect("save via SaveAllAction");
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert!(
            runtime
                .changes()
                .iter()
                .any(|change| change.path == readme && change.status == FileStatus::Modified),
            "保存后应刷新出 README.md Modified：{:?}",
            runtime.changes()
        );
    });

    cx.update(|cx| {
        vcs.update(cx, |vcs, cx| vcs.select_file(&readme, cx));
    });
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(vcs.read(cx).diff_text().contains("changed line"));
    });

    cx.update_window(window, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("editor session");
        let editor = session
            .read(cx)
            .active_tab()
            .expect("active tab")
            .editor()
            .clone();
        editor.update(cx, |state, cx| {
            state.insert("again line\n", window, cx);
        });
        window.dispatch_action(Box::new(crate::workspace_actions::SaveAllAction), cx);
        window.render_frame(cx);
    })
    .expect("save again");
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert_eq!(runtime.selected(), Some(readme.as_path()));
        let text = runtime.diff_text();
        assert!(
            text.contains("changed line") && text.contains("again line"),
            "刷新后选中文件 diff 应重读：{text}"
        );
    });
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn git_provider_supports_stage_unstage_commit_amend_rollback_history_annotate_and_push() {
    use keyide_platform::vcs::{CommitRequest, VcsCapabilities};
    use std::sync::Arc;

    if !has_git() {
        return;
    }
    let root = temp_repo("git-ops");
    let bare = temp_repo("git-ops-remote");
    assert!(git(&root, &["init", "--quiet"]).status.success());
    assert!(git(&bare, &["init", "--bare", "--quiet"]).status.success());
    for (key, value) in [
        ("user.name", "Keyide Test"),
        ("user.email", "test@example.com"),
    ] {
        assert!(git(&root, &["config", key, value]).status.success());
    }
    let a = root.join("a.txt");
    let b = root.join("b.txt");
    let d = root.join("d.txt");
    let e = root.join("e.txt");
    std::fs::write(&a, "a1\n").expect("写 a");
    std::fs::write(&b, "b1\n").expect("写 b");
    assert!(git(&root, &["add", "a.txt", "b.txt"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    let bare_str = bare.to_string_lossy().into_owned();
    assert!(
        git(&root, &["remote", "add", "origin", bare_str.as_str()])
            .status
            .success()
    );
    assert!(
        git(&root, &["push", "-q", "-u", "origin", "HEAD"])
            .status
            .success()
    );

    let app = Application::new(root.join("config"));
    app.extensions()
        .declare(&vcs::VCS_EP)
        .expect("声明 VCS 扩展点");
    crate::diff::declare_extensions(&app);
    let provider: Arc<dyn VcsProvider> = Arc::new(crate::plugins::git::GitVcs::new());
    let plugin = TestVcsPlugin(provider.clone());
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(provider.capabilities(), VcsCapabilities::ALL);
    let cancel = keyide_platform::tasks::CancelToken::new();

    // 修改 a/b 并新建 d；stage/unstage 走真实 git 索引。
    std::fs::write(&a, "a2\n").expect("改 a");
    std::fs::write(&b, "b2\n").expect("改 b");
    std::fs::write(&d, "d1\n").expect("写 d");
    provider
        .stage(&root, std::slice::from_ref(&d), &cancel)
        .expect("暂存 d");
    let status = provider.status(&root, &cancel).expect("状态");
    assert!(
        status
            .changes
            .iter()
            .any(|change| change.path == d && change.status == FileStatus::Added)
    );
    provider
        .unstage(&root, std::slice::from_ref(&d), &cancel)
        .expect("取消暂存 d");
    let status = provider.status(&root, &cancel).expect("状态");
    assert!(
        status
            .changes
            .iter()
            .any(|change| change.path == d && change.status == FileStatus::Untracked)
    );

    // 只提交选中的 a；b/d 留在工作区。
    let commit = provider
        .commit(
            &root,
            &CommitRequest::new("only a", vec![a.clone()]),
            &cancel,
        )
        .expect("提交 a");
    assert_eq!(commit.summary, "only a");
    assert!(!commit.revision.is_empty());
    assert_eq!(
        provider
            .file_content(&root, &a, "HEAD", &cancel)
            .expect("HEAD 文件内容")
            .replace("\r\n", "\n"),
        "a2\n"
    );
    assert!(provider.file_content(&root, &a, "", &cancel).is_err());
    assert!(
        provider
            .file_content(&root, &root.join("missing.txt"), "HEAD", &cancel)
            .is_err()
    );
    let status = provider.status(&root, &cancel).expect("提交后状态");
    assert_eq!(status.changes.len(), 2, "{:?}", status.changes);
    assert!(status.changes.iter().all(|change| change.path != a));

    // 修正提交：把 b 的修改合并进上一次提交，提交数不增加。
    std::fs::write(&b, "b3\n").expect("再改 b");
    let amended = provider
        .commit(
            &root,
            &CommitRequest::new("only a amended", vec![b.clone()]).amend(true),
            &cancel,
        )
        .expect("修正提交");
    assert_ne!(amended.revision, commit.revision);
    let history = provider
        .history(&root, None, 10, &cancel)
        .expect("读取历史");
    assert_eq!(history.len(), 2, "{:?}", history);
    assert_eq!(history[0].summary, "only a amended");
    assert_eq!(history[0].author, "Keyide Test");
    assert_eq!(history[0].email, "test@example.com");
    assert!(history[0].date.contains('T'));
    assert!(history[0].message.contains("only a amended"));
    assert_eq!(history[0].parents.len(), 1);
    let limited = provider
        .history(&root, Some(&a), 1, &cancel)
        .expect("单文件单条历史");
    assert_eq!(limited.len(), 1);
    let annotations = provider.annotate(&root, &a, &cancel).expect("行注解");
    assert_eq!(annotations.len(), 1);
    assert_eq!(annotations[0].line, 1);
    assert_eq!(annotations[0].author, "Keyide Test");
    assert_eq!(annotations[0].content, "a2");
    assert!(annotations[0].timestamp > 0);
    assert!(!annotations[0].timezone.is_empty());

    // 回滚：修改的已跟踪文件恢复 HEAD；未跟踪文件删除；新增暂存文件也从索引与磁盘移除。
    std::fs::write(&a, "a4\n").expect("改 a 待回滚");
    std::fs::write(&e, "e1\n").expect("写未跟踪 e");
    provider
        .rollback(&root, std::slice::from_ref(&e), &cancel)
        .expect("回滚未跟踪 e");
    assert!(!e.exists(), "未跟踪文件回滚应删除");
    provider
        .rollback(&root, std::slice::from_ref(&a), &cancel)
        .expect("回滚 a");
    assert_eq!(
        std::fs::read_to_string(&a)
            .expect("读 a")
            .replace("\r\n", "\n"),
        "a2\n"
    );
    let f = root.join("f.txt");
    std::fs::write(&f, "f1\n").expect("写 f");
    provider
        .stage(&root, std::slice::from_ref(&f), &cancel)
        .expect("暂存 f");
    provider
        .rollback(&root, std::slice::from_ref(&f), &cancel)
        .expect("回滚新增 f");
    assert!(!f.exists(), "新增暂存文件回滚应删除");

    // 推送：向已配置 upstream 的 bare 远端推送成功。
    std::fs::write(&b, "b5\n").expect("改 b 待推送");
    provider
        .commit(
            &root,
            &CommitRequest::new("push me", vec![b.clone()]),
            &cancel,
        )
        .expect("提交待推送");
    provider.push(&root, &cancel).expect("推送远端");
    let log = git(&bare, &["log", "--format=%s", "-1"]);
    assert_eq!(String::from_utf8_lossy(&log.stdout).trim(), "push me");

    // 已暂存删除的已跟踪文件回滚应恢复 HEAD 版本。
    std::fs::remove_file(&a).expect("删除 a");
    provider
        .stage(&root, std::slice::from_ref(&a), &cancel)
        .expect("暂存删除 a");
    let status = provider.status(&root, &cancel).expect("删除状态");
    assert!(
        status
            .changes
            .iter()
            .any(|change| change.path == a && change.status == FileStatus::Deleted),
        "{:?}",
        status.changes
    );
    provider
        .rollback(&root, std::slice::from_ref(&a), &cancel)
        .expect("回滚已暂存删除");
    assert!(a.exists(), "回滚已暂存删除应恢复文件");
    assert_eq!(
        std::fs::read_to_string(&a)
            .expect("读 a")
            .replace("\r\n", "\n"),
        "a2\n"
    );

    let missing = CommitRequest::new("", vec![a.clone()]);
    assert!(provider.commit(&root, &missing, &cancel).is_err());
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&bare).ok();
}

#[gpui_kit::test]
fn runtime_wires_stage_inclusion_commit_amend_and_push_with_error_reporting(
    cx: &mut TestAppContext,
) {
    if !has_git() {
        return;
    }
    let root = temp_repo("rt-ops");
    let bare = temp_repo("rt-ops-remote");
    assert!(git(&root, &["init", "--quiet"]).status.success());
    assert!(git(&bare, &["init", "--bare", "--quiet"]).status.success());
    for (key, value) in [
        ("user.name", "Keyide Test"),
        ("user.email", "test@example.com"),
    ] {
        assert!(git(&root, &["config", key, value]).status.success());
    }
    let a = root.join("a.txt");
    let b = root.join("b.txt");
    std::fs::write(&a, "a1\n").expect("写 a");
    assert!(git(&root, &["add", "a.txt"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    let bare_str = bare.to_string_lossy().into_owned();
    assert!(
        git(&root, &["remote", "add", "origin", bare_str.as_str()])
            .status
            .success()
    );
    assert!(
        git(&root, &["push", "-q", "-u", "origin", "HEAD"])
            .status
            .success()
    );

    let app = Application::new(root.join("config"));
    app.extensions()
        .declare(&vcs::VCS_EP)
        .expect("声明 VCS 扩展点");
    crate::diff::declare_extensions(&app);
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
        assert_eq!(runtime.root_map().map(|map| map.roots().len()), Some(1));
        assert_eq!(runtime.active_list_id(), "default");
        assert!(runtime.change_lists().version() >= 1);
    });

    // 运行时 stage/unstage 走真实 Git 索引。
    std::fs::write(&b, "b1\n").expect("写 b");
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert!(runtime.stage(vec![b.clone()], cx))
        })
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert!(
            runtime
                .changes()
                .iter()
                .any(|change| change.path == b && change.status == FileStatus::Added),
            "{:?}",
            runtime.changes()
        );
    });
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert!(runtime.unstage(vec![b.clone()], cx))
        });
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert!(
            runtime
                .changes()
                .iter()
                .any(|change| change.path == b && change.status == FileStatus::Untracked),
            "{:?}",
            runtime.changes()
        );
    });

    // 包含状态 API：取消勾选、切换、全选/全不选与错误报告。
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert!(runtime.is_included(&b));
            assert_eq!(runtime.toggle_included(&b, cx), Some(false));
            assert!(!runtime.is_included(&b));
            assert_eq!(runtime.set_all_included(true, cx), 1);
            assert_eq!(runtime.set_all_included(false, cx), 1);
            assert!(!runtime.commit("no changes".into(), cx));
        });
    });
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.operation_error(), Some("请选择要提交的更改"));
        assert_eq!(runtime.all_changes().len(), 1);
    });
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert_eq!(runtime.set_all_included(true, cx), 1);
            assert!(!runtime.commit(String::new(), cx));
        });
    });
    cx.read(|cx| {
        assert_eq!(runtime.read(cx).operation_error(), Some("请填写提交消息"));
    });

    // 提交 b 后修正提交（注意修正后 b 会变成已修改，需要再次包含）。
    std::fs::write(&b, "b2\n").expect("再写 b");
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.clear_operation_error(cx);
            runtime.refresh(cx);
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert_eq!(runtime.set_all_included(false, cx), 1);
            assert_eq!(runtime.set_all_included(true, cx), 1);
            assert!(runtime.commit("add b".into(), cx));
        });
    });
    cx.run_until_parked();
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert_eq!(runtime.commit_serial(), 1);
        assert_eq!(
            runtime.last_commit().map(|c| c.summary.as_str()),
            Some("add b")
        );
        assert!(runtime.operation_error().is_none());
    });
    std::fs::write(&b, "b3\n").expect("改 b 待修正");
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.refresh(cx);
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert_eq!(runtime.set_all_included(false, cx), 1);
            assert_eq!(runtime.set_all_included(true, cx), 1);
            runtime.set_amend(true, cx);
            assert!(runtime.commit("add b amended".into(), cx));
        });
    });
    cx.run_until_parked();
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.commit_serial(), 2);
        assert!(!runtime.amend(), "提交成功后修正开关自动复位");
        let log = git(&root, &["log", "--format=%s"]);
        let subjects: Vec<_> = String::from_utf8_lossy(&log.stdout)
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(subjects, vec!["add b amended", "init"]);
    });

    // 提交并推送：远端 bare 仓库收到新提交。
    std::fs::write(&b, "b4\n").expect("改 b 待推送");
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.refresh(cx);
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert_eq!(runtime.set_all_included(false, cx), 1);
            assert_eq!(runtime.set_all_included(true, cx), 1);
            assert!(runtime.commit_and_push("push from runtime".into(), cx));
        });
    });
    cx.run_until_parked();
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert_eq!(runtime.commit_serial(), 3);
        assert!(
            runtime.operation_error().is_none(),
            "{:?}",
            runtime.operation_error()
        );
        let log = git(&bare, &["log", "--format=%s", "-1"]);
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            "push from runtime"
        );
    });

    // 推送失败时保留已创建的提交，并把推送错误放进 operation_error。
    let good_remote = bare.to_string_lossy().into_owned();
    let broken_remote = root.join("not-a-remote").to_string_lossy().into_owned();
    assert!(
        git(
            &root,
            &["remote", "set-url", "origin", broken_remote.as_str()]
        )
        .status
        .success()
    );
    std::fs::write(&b, "b5\n").expect("改 b 待失败推送");
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            runtime.refresh(cx);
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert_eq!(runtime.set_all_included(false, cx), 1);
            assert_eq!(runtime.set_all_included(true, cx), 1);
            assert!(runtime.commit_and_push("keep commit on push failure".into(), cx));
        });
    });
    cx.run_until_parked();
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert_eq!(runtime.commit_serial(), 4);
        assert_eq!(
            runtime.last_commit().map(|c| c.summary.as_str()),
            Some("keep commit on push failure")
        );
        assert!(
            runtime
                .operation_error()
                .is_some_and(|error| error.contains("推送失败")),
            "{:?}",
            runtime.operation_error()
        );
        let log = git(&root, &["log", "--format=%s", "-1"]);
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            "keep commit on push failure"
        );
    });
    assert!(
        git(
            &root,
            &["remote", "set-url", "origin", good_remote.as_str()]
        )
        .status
        .success()
    );
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&bare).ok();
}

#[test]
fn diff_request_for_maps_file_status_to_expected_content_sources() {
    let root = PathBuf::from("repo");
    let path = root.join("src/lib.rs");
    for status in [FileStatus::Added, FileStatus::Untracked] {
        let request = diff_request_for(&root, &path, status);
        assert_eq!(request.left.source, "empty");
        assert!(request.left.revision.is_none());
        assert_eq!(request.right.source, "workspace");
        assert_eq!(request.right.path, path);
    }
    let deleted = diff_request_for(&root, &path, FileStatus::Deleted);
    assert_eq!(deleted.left.source, "vcs.revision");
    assert_eq!(deleted.left.revision.as_deref(), Some("HEAD"));
    assert_eq!(deleted.right.source, "empty");
    for status in [
        FileStatus::Modified,
        FileStatus::Renamed,
        FileStatus::Conflicted,
    ] {
        let request = diff_request_for(&root, &path, status);
        assert_eq!(request.left.source, "vcs.revision");
        assert_eq!(request.left.revision.as_deref(), Some("HEAD"));
        assert_eq!(request.right.source, "workspace");
    }
}

#[gpui_kit::test]
fn revert_change_restores_single_hunk_preserves_crlf_and_refreshes(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let root = temp_repo("revert-hunk");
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
    assert!(
        git(&root, &["config", "core.autocrlf", "false"])
            .status
            .success()
    );
    let readme = root.join("README.md");
    let original = "alpha\r\nbeta\r\ngamma\r\ndelta\r\nepsilon\r\n";
    let modified = "alpha\r\nBETA\r\ngamma\r\nDELTA\r\nepsilon\r\n";
    std::fs::write(&readme, original.as_bytes()).expect("写 README");
    assert!(git(&root, &["add", "README.md"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    std::fs::write(&readme, modified.as_bytes()).expect("修改 README");

    let config = root.with_file_name(format!("keyide-vcs-cfg-{}-revert-hunk", std::process::id()));
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("init project");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("project")
            .clone()
    });
    let document = project.documents().open(&readme).expect("打开 README 文档");
    assert_eq!(document.borrow().text(), modified.replace("\r\n", "\n"));
    let vcs = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VcsRuntime"));
    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| runtime.select_file(&readme, cx));
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert_eq!(runtime.selected(), Some(readme.as_path()));
        assert!(runtime.diff_error().is_none(), "{:?}", runtime.diff_error());
        let result = runtime.diff_result().expect("结构化 DiffResult");
        assert_eq!(result.left.source, "vcs.revision");
        assert_eq!(result.right.source, "workspace");
        assert_eq!(result.left.text, original);
        assert_eq!(result.right.text, modified);
        assert_eq!(result.change_count(), 2);
        assert_eq!(
            result
                .diff
                .rows()
                .iter()
                .filter(|row| row.change_index.is_some())
                .count(),
            2
        );
    });

    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| {
            assert!(runtime.revert_change(1, cx));
        });
    });
    cx.run_until_parked();
    cx.run_until_parked();
    let expected_after_first = "alpha\r\nBETA\r\ngamma\r\ndelta\r\nepsilon\r\n";
    assert_eq!(
        std::fs::read_to_string(&readme).expect("读 README"),
        expected_after_first,
        "只还原第二个差异并保留 CRLF 行尾"
    );
    assert_eq!(
        document.borrow().text(),
        expected_after_first.replace("\r\n", "\n"),
        "已打开文档应随单块还原重载内容"
    );
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert_eq!(runtime.selected(), Some(readme.as_path()));
        assert!(
            runtime.operation_error().is_none(),
            "{:?}",
            runtime.operation_error()
        );
        let result = runtime.diff_result().expect("刷新后的 DiffResult");
        assert_eq!(result.change_count(), 1);
        assert_eq!(result.right.text, expected_after_first);
        assert!(
            result
                .diff
                .rows()
                .iter()
                .any(|row| row.change_index == Some(0)
                    && row.left.as_ref().is_some_and(|cell| cell.text == "beta")
                    && row.right.as_ref().is_some_and(|cell| cell.text == "BETA"))
        );
    });

    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| {
            assert!(!runtime.revert_change(7, cx));
        });
    });
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert_eq!(runtime.operation_error(), Some("无法还原该更改"));
        assert_eq!(
            std::fs::read_to_string(&readme).expect("读 README"),
            expected_after_first,
            "越界还原不应写盘"
        );
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn revert_change_with_options_follows_ignored_whitespace_change_indices(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let root = temp_repo("revert-ignore-ws");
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
    assert!(
        git(&root, &["config", "core.autocrlf", "false"])
            .status
            .success()
    );
    let readme = root.join("README.md");
    std::fs::write(&readme, "alpha\nkeep\nbeta\n").expect("写 README");
    assert!(git(&root, &["add", "README.md"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    std::fs::write(&readme, "alpha  \nkeep\nBETA\n").expect("改空白与 beta");

    let config = root.with_file_name(format!(
        "keyide-vcs-cfg-{}-revert-ignore-ws",
        std::process::id()
    ));
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("init project");
    });
    cx.run_until_parked();
    let vcs = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VcsRuntime"));
    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| runtime.select_file(&readme, cx));
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        let result = runtime.diff_result().expect("结构化 DiffResult");
        assert_eq!(result.change_count(), 2);
        assert_eq!(
            result
                .recompare(&TextDiffOptions {
                    ignore_whitespace: true
                })
                .change_count(),
            1
        );
    });

    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| {
            assert!(runtime.revert_change_with_options(
                0,
                &TextDiffOptions {
                    ignore_whitespace: true
                },
                cx
            ));
        });
    });
    cx.run_until_parked();
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&readme).expect("读 README"),
        "alpha  \nkeep\nbeta\n",
        "忽略空格模式下的第 0 个差异对应 beta 行而不是空白行"
    );
    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| {
            assert!(runtime.revert_change(0, cx));
        });
    });
    cx.run_until_parked();
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&readme).expect("读 README"),
        "alpha\nkeep\nbeta\n"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn structured_diff_uses_empty_sides_for_added_deleted_and_untracked_files(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let root = temp_repo("diff-sides");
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
    assert!(
        git(&root, &["config", "core.autocrlf", "false"])
            .status
            .success()
    );
    let tracked = root.join("tracked.txt");
    std::fs::write(&tracked, "tracked\n").expect("写 tracked");
    assert!(git(&root, &["add", "tracked.txt"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    std::fs::remove_file(&tracked).expect("删除 tracked");
    let added = root.join("new.txt");
    std::fs::write(&added, "fresh\n").expect("写 new");
    assert!(git(&root, &["add", "new.txt"]).status.success());
    let untracked = root.join("untracked.txt");
    std::fs::write(&untracked, "temp\n").expect("写 untracked");

    let config = root.with_file_name(format!("keyide-vcs-cfg-{}-diff-sides", std::process::id()));
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("init project");
    });
    cx.run_until_parked();
    let vcs = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VcsRuntime"));
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert_eq!(runtime.status(), &VcsStatus::Ready);
        assert!(
            runtime
                .changes()
                .iter()
                .any(|change| { change.path == tracked && change.status == FileStatus::Deleted })
        );
        assert!(
            runtime
                .changes()
                .iter()
                .any(|change| { change.path == added && change.status == FileStatus::Added })
        );
        assert!(
            runtime.changes().iter().any(|change| {
                change.path == untracked && change.status == FileStatus::Untracked
            })
        );
    });

    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| runtime.select_file(&added, cx));
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let result = vcs
            .read(cx)
            .diff_result()
            .expect("staged 新增文件结构化差异");
        assert_eq!(result.left.source, "empty");
        assert_eq!(result.left.text, "");
        assert_eq!(result.right.source, "workspace");
        assert_eq!(result.right.text, "fresh\n");
        assert_eq!(result.diff.rows()[0].kind, SideRowKind::Inserted);
        assert_eq!(result.change_count(), 1);
    });

    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| runtime.select_file(&tracked, cx));
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = vcs.read(cx);
        assert!(runtime.diff_error().is_none(), "{:?}", runtime.diff_error());
        let result = runtime.diff_result().expect("删除文件结构化差异");
        assert_eq!(result.left.source, "vcs.revision");
        assert_eq!(result.left.text, "tracked\n");
        assert_eq!(result.right.source, "empty");
        assert_eq!(result.right.text, "");
        assert_eq!(result.diff.rows()[0].kind, SideRowKind::Deleted);
        assert_eq!(result.change_count(), 1);
    });

    cx.update(|cx| {
        vcs.update(cx, |runtime, cx| runtime.select_file(&untracked, cx));
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let result = vcs.read(cx).diff_result().expect("未跟踪文件结构化差异");
        assert_eq!(result.left.source, "empty");
        assert_eq!(result.left.text, "");
        assert_eq!(result.right.source, "workspace");
        assert_eq!(result.right.text, "temp\n");
        assert_eq!(result.diff.rows()[0].kind, SideRowKind::Inserted);
    });
    std::fs::remove_dir_all(&root).ok();
}
