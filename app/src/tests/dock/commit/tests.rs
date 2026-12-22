//! INF-P1.4a 提交面板契约/集成测试：IDEA 布局几何、IDEA 令牌、变更树复选框、
//! 提交消息 + Ctrl+Enter、提交/推送按钮、选项弹层、回滚与真实 Git 闭环。

use std::path::{Path, PathBuf};
use std::process::Output;

use gpui_kit::TestAppContext;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::vcs::FileStatus;

use crate::dock::test_harness::open_in_existing_rooted;
use crate::plugin::PanelName;

use super::*;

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
        std::env::temp_dir().join(format!("keyide-commit-panel-{}-{tag}", std::process::id()));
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
    std::fs::write(root.join("README.md"), "first line\n").expect("写 README");
    assert!(git(&root, &["add", "README.md"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    (base, root, config)
}

fn open_commit_panel(
    cx: &mut TestAppContext,
    root: &Path,
    config: &Path,
) -> gpui_kit::AnyWindowHandle {
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, root, config.to_path_buf(), &[]).expect("装入工作区");
    });
    cx.run_until_parked();
    let handle = open_in_existing_rooted(cx, DockPlacement::Left, &[PanelName("commit")]);
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("渲染提交面板");
    cx.run_until_parked();
    handle
}

fn render(handle: gpui_kit::AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("渲染");
}

#[gpui_kit::test]
fn commit_panel_renders_idea_tree_editor_legend_and_actions(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("layout");
    std::fs::write(root.join("README.md"), "first line\nchanged line\n").expect("改 README");
    std::fs::write(root.join("new.txt"), "untracked\n").expect("写未跟踪文件");
    let handle = open_commit_panel(cx, &root, &config);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(PANEL_ID).is_some(), "缺少提交面板根节点");
        for id in [
            "commit-changes-toolbar",
            "commit-refresh",
            "commit-show-diff",
            "commit-rollback",
            TREE_ID,
            "commit-tree-pane",
            "commit-compose-pane",
            "commit-status-toolbar",
            "commit-amend",
            MESSAGE_ID,
            COMMIT_BUTTON_ID,
            PUSH_BUTTON_ID,
            "commit-options-button",
        ] {
            assert!(window.try_find(id).is_some(), "缺少 IDEA 提交面板节点 {id}");
        }
        assert_eq!(
            window.find(("commit-list-row", 0usize)).label(),
            Some("更改")
        );
        assert!(window.try_find(("commit-list-checkbox", 0usize)).is_some());
        let mut rows = Vec::new();
        for index in 0..2usize {
            rows.push(
                window
                    .find(("commit-row", index))
                    .label()
                    .unwrap_or_default()
                    .to_string(),
            );
            assert!(window.try_find(("commit-checkbox", index)).is_some());
        }
        rows.sort();
        assert_eq!(rows, vec!["README.md", "new.txt"]);
        assert_eq!(
            window.find("commit-legend").label(),
            Some("1 已新增 1 已修改"),
            "图例按 IDEA CommitLegend 的 新增→修改 顺序显示已包含变更"
        );

        // 上方变更树 / 下方提交区按 IDEA 默认 0.6 : 0.4 分割。
        let top = window.find("commit-tree-pane").bounds();
        let bottom = window.find("commit-compose-pane").bounds();
        assert!(
            top.size.height > bottom.size.height,
            "变更树区应高于提交区：top={:?} bottom={:?}",
            top.size,
            bottom.size
        );
        let ratio = f32::from(top.size.height)
            / (f32::from(top.size.height) + f32::from(bottom.size.height));
        assert!(
            (0.52..=0.7).contains(&ratio),
            "IDEA 提交工具窗口默认分割比约 0.6，实测 {ratio}"
        );

        let commit_button = window.find(COMMIT_BUTTON_ID).bounds();
        assert!(
            (f32::from(commit_button.size.height) - 28.).abs() <= 1.5,
            "主提交按钮高度应取 IDEA Button 高度 28，实测 {}",
            f32::from(commit_button.size.height)
        );
        assert!(
            f32::from(commit_button.size.width) >= 71.,
            "主提交按钮最小宽度应不小于 72，实测 {}",
            f32::from(commit_button.size.width)
        );
        let message = window.find(MESSAGE_ID).bounds();
        assert!(f32::from(message.size.height) >= 90.);
    })
    .unwrap();

    // IDEA 文件状态色、差异行色与提交编辑区底色精确来自 IslandSchemeDark 令牌。
    cx.read(|cx| {
        let vcs = theme::vcs(cx);
        assert_eq!(hex(vcs.modified), 0x70AEFF);
        assert_eq!(hex(vcs.renamed), 0x70AEFF);
        assert_eq!(hex(vcs.added), 0x73BD79);
        assert_eq!(hex(vcs.deleted), 0x6F737A);
        assert_eq!(hex(vcs.untracked), 0xE88F89);
        assert_eq!(hex(vcs.conflicted), 0xDE6A66);
        assert_eq!(hex(vcs.added_lines), 0x549159);
        assert_eq!(hex(vcs.deleted_lines), 0x868A91);
        assert_eq!(hex(vcs.modified_lines), 0x375FAD);
        assert_eq!(hex(vcs.diff_separator_bg), 0x2B2D30);
        assert_eq!(hex(vcs.commit_editor_bg), 0x2B2D30);
    });

    std::fs::remove_dir_all(&base).ok();
}

fn hex(hsla: Hsla) -> u32 {
    let rgba = gpui_kit::Rgba::from(hsla);
    let channel = |value: f32| (value * 255.0).round() as u32;
    (channel(rgba.r) << 16) | (channel(rgba.g) << 8) | channel(rgba.b)
}

#[gpui_kit::test]
fn commit_panel_toggles_inclusion_commits_with_click_and_ctrl_enter(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("interactions");
    let readme = root.join("README.md");
    let new_file = root.join("new.txt");
    std::fs::write(&readme, "first line\nchanged line\n").expect("改 README");
    std::fs::write(&new_file, "untracked\n").expect("写未跟踪文件");
    let handle = open_commit_panel(cx, &root, &config);
    let runtime = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VCS 运行时"));
    let editor_session = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));

    // 找到 new.txt 所在行（Git 状态顺序按路径排序，这里按标签定位不依赖实现顺序）。
    let new_row = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            (0..2usize)
                .find(|index| {
                    window
                        .try_find(("commit-row", *index))
                        .and_then(|row| row.label().map(str::to_string))
                        .as_deref()
                        == Some("new.txt")
                })
                .expect("找到 new.txt 行")
        })
        .unwrap();

    // 变更列表根复选框：全不选 → 禁用主提交按钮 → 全选。
    cx.update_window(handle, |_, window, cx| {
        window.click(("commit-list-checkbox", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(!runtime.read(cx).is_included(&readme));
        assert!(!runtime.read(cx).is_included(&new_file));
    });
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("commit-legend").is_none(),
            "全不选时不显示图例"
        );
        window.click(COMMIT_BUTTON_ID, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.commit_serial(), 0, "无已包含变更时提交按钮应禁用");
        assert!(runtime.operation().is_none());
        assert!(runtime.operation_error().is_none());
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("commit-list-checkbox", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(runtime.read(cx).is_included(&readme));
        assert!(runtime.read(cx).is_included(&new_file));
    });

    // 变更列表根节点可折叠/展开。
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.click(("commit-list-toggle", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("commit-row", 0usize)).is_none(),
            "折叠后隐藏文件行"
        );
        window.click(("commit-list-toggle", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("commit-row", 0usize)).is_some(),
            "展开后恢复文件行"
        );
    })
    .unwrap();

    // 取消勾选 new.txt 后根复选框半选；再次点击根复选框回到全选。
    cx.update_window(handle, |_, window, cx| {
        window.click(("commit-checkbox", new_row), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(runtime.read(cx).is_included(&readme));
        assert!(!runtime.read(cx).is_included(&new_file));
    });
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("commit-legend").label(), Some("1 已修改"));
        window.click(("commit-list-checkbox", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(runtime.read(cx).is_included(&readme));
        assert!(runtime.read(cx).is_included(&new_file));
    });
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.click(("commit-checkbox", new_row), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(runtime.read(cx).is_included(&readme));
        assert!(!runtime.read(cx).is_included(&new_file));
    });
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("commit-legend").label(), Some("1 已修改"));
    })
    .unwrap();

    // 单击行选中文件并加载差异；双击在编辑器打开文件。
    let readme_row = (0..2usize)
        .find(|index| *index != new_row)
        .expect("README 行");
    cx.update_window(handle, |_, window, cx| {
        window.click(("commit-row", readme_row), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert_eq!(runtime.read(cx).selected(), Some(readme.as_path()));
        assert!(runtime.read(cx).diff_error().is_none());
    });
    cx.update_window(handle, |_, window, cx| {
        window.double_click(("commit-row", readme_row), cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(
            editor_session
                .read(cx)
                .tabs()
                .iter()
                .any(|tab| tab.path() == readme),
            "双击变更行应在编辑器打开源文件"
        );
    });

    // 输入提交消息并点击主「提交」按钮。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(MESSAGE_ID, cx);
        window.input("feat: idea commit", cx);
        window.render_frame(cx);
        assert!(window.try_find("commit-error").is_none());
        window.click(COMMIT_BUTTON_ID, cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
    cx.read(|cx| {
        let log = git(&root, &["log", "--format=%s", "-1"]);
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            "feat: idea commit"
        );
        let status = git(&root, &["status", "--porcelain"]);
        let status = String::from_utf8_lossy(&status.stdout);
        assert!(status.contains("?? new.txt"), "{status}");
        assert!(!status.contains("README.md"), "{status}");
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &crate::vcs::VcsStatus::Ready);
        assert_eq!(runtime.commit_serial(), 1);
        assert_eq!(
            runtime.last_commit().map(|commit| commit.summary.as_str()),
            Some("feat: idea commit")
        );
        assert_eq!(runtime.changes().len(), 1);
        assert_eq!(runtime.changes()[0].path, new_file);
        assert_eq!(runtime.changes()[0].status, FileStatus::Untracked);
    });

    // 提交成功后默认保留提交消息（IDEA CLEAR_INITIAL_COMMIT_MESSAGE=false），焦点回到
    // 消息编辑框；手动清空后按 Ctrl+Enter 走空消息校验。
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.click(("commit-list-checkbox", 0usize), cx);
        window.click(MESSAGE_ID, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(handle, "ctrl-a");
    cx.simulate_keystrokes(handle, "backspace");
    cx.simulate_keystrokes(handle, "ctrl-enter");
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("commit-error").label(),
            Some("请填写提交消息"),
            "清空消息后 Ctrl+Enter 应走空消息校验"
        );
    })
    .unwrap();
    cx.read(|cx| {
        let log = git(&root, &["log", "--format=%s", "-1"]);
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            "feat: idea commit"
        );
        assert_eq!(runtime.read(cx).commit_serial(), 1);
    });

    // 再改 README 后刷新，输入消息并用 Ctrl+Enter 提交。
    std::fs::write(&readme, "first line\nchanged line\nthird line\n").expect("再改 README");
    cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.refresh(cx)));
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(MESSAGE_ID, cx);
        window.input("fix: shortcut", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "ctrl-enter");
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
    cx.read(|cx| {
        let log = git(&root, &["log", "--format=%s", "-1"]);
        assert_eq!(String::from_utf8_lossy(&log.stdout).trim(), "fix: shortcut");
        assert_eq!(runtime.read(cx).commit_serial(), 2);
    });

    // 选项齿轮弹层包含 IDEA 的「修正提交」开关，并真实写回运行时。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("commit-options-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("commit-options-popup").is_some());
        window.click("commit-options-amend", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| assert!(runtime.read(cx).amend()));

    // 再次点击齿轮关闭弹层；重新打开后按 Esc 也可关闭。
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("commit-options-button", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("commit-options-popup").is_none(),
            "再次点击齿轮应关闭提交选项弹层"
        );
        window.click("commit-options-button", cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("commit-options-popup").is_some());
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "escape");
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("commit-options-popup").is_none(),
            "Esc 应关闭提交选项弹层"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn commit_panel_rollback_asks_for_confirmation_and_restores_file(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("rollback");
    let readme = root.join("README.md");
    std::fs::write(&readme, "dirty\n").expect("改 README");
    let handle = open_commit_panel(cx, &root, &config);
    let runtime = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VCS 运行时"));
    cx.read(|cx| {
        assert_eq!(runtime.read(cx).changes().len(), 1);
        assert!(runtime.read(cx).root_map().is_some());
        assert_eq!(runtime.read(cx).lists().len(), 1);
    });
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| {
            assert_eq!(runtime.toggle_included(&readme, cx), Some(false));
            assert_eq!(runtime.toggle_included(&readme, cx), Some(true));
        });
    });

    // 选中变更后回滚按钮可用；点击先弹出 IDEA 风格确认框。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("commit-row", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("commit-rollback", cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("dialog").is_some(),
            "回滚前应弹出确认对话框"
        );
    })
    .unwrap();

    // Esc 取消，文件保持未回滚。
    cx.simulate_keystrokes(handle, "escape");
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_none(), "Esc 应关闭回滚确认框");
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(runtime.read(cx).changes().len(), 1);
        assert_eq!(
            std::fs::read_to_string(&readme)
                .expect("读 README")
                .replace("\r\n", "\n"),
            "dirty\n"
        );
    });

    // 再次打开并确认回滚，恢复 HEAD 内容并清空变更列表。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("commit-rollback", cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_some());
        window.dispatch_action(
            Box::new(gpui_kit::component::dialog::Confirm { secondary: false }),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
    cx.read(|cx| {
        assert_eq!(
            std::fs::read_to_string(&readme)
                .expect("读 README")
                .replace("\r\n", "\n"),
            "first line\n"
        );
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &crate::vcs::VcsStatus::Ready);
        assert!(runtime.changes().is_empty());
        assert!(runtime.operation_error().is_none());
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn commit_panel_push_button_commits_and_surfaces_push_failure(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("push");
    let readme = root.join("README.md");
    std::fs::write(&readme, "first line\npushed line\n").expect("改 README");
    let handle = open_commit_panel(cx, &root, &config);
    let runtime = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VCS 运行时"));

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(MESSAGE_ID, cx);
        window.input("push from panel", cx);
        window.render_frame(cx);
        window.click(PUSH_BUTTON_ID, cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.status(), &crate::vcs::VcsStatus::Ready);
        assert_eq!(runtime.commit_serial(), 1);
        assert_eq!(
            runtime.last_commit().map(|commit| commit.summary.as_str()),
            Some("push from panel")
        );
        assert!(runtime.changes().is_empty());
        assert!(
            runtime
                .operation_error()
                .is_some_and(|error| error.contains("推送失败")),
            "提交成功但推送失败应保留错误：{:?}",
            runtime.operation_error()
        );
        let log = git(&root, &["log", "--format=%s", "-1"]);
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            "push from panel"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let error = window
            .find("commit-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            error.contains("推送失败"),
            "提交区应内联显示推送错误：{error}"
        );
    })
    .unwrap();

    // 继续编辑消息时清除上次操作错误。
    cx.update_window(handle, |_, window, cx| {
        window.click(MESSAGE_ID, cx);
        window.input("x", cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("commit-error").is_none(),
            "编辑提交消息后应清除上次操作错误"
        );
    })
    .unwrap();
    cx.read(|cx| assert!(runtime.read(cx).operation_error().is_none()));
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn commit_panel_shows_clean_repo_and_unversioned_empty_states(cx: &mut TestAppContext) {
    if has_git() {
        let (base, root, config) = create_repo("clean");
        let handle = open_commit_panel(cx, &root, &config);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find("commit-tree-empty").label(),
                Some("没有可提交的更改")
            );
            assert!(window.try_find("commit-row").is_none());
            assert!(window.try_find("commit-legend").is_none());
        })
        .unwrap();
        std::fs::remove_dir_all(&base).ok();
    }

    let base =
        std::env::temp_dir().join(format!("keyide-commit-panel-{}-plain", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建普通目录");
    let handle = open_commit_panel(cx, &root, &config);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("commit-empty-state").label(),
            Some("未检测到版本控制")
        );
        assert!(window.try_find("commit-changes-toolbar").is_none());
        assert!(window.try_find(COMMIT_BUTTON_ID).is_none());
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}
