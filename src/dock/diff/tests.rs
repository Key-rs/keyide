//! INF-P1.4b Diff 面板契约/集成测试：CLion 布局几何与令牌、并排/统一视图、
//! 差异导航、还原、选项弹层与空态。

use std::path::{Path, PathBuf};
use std::process::Output;

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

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

fn create_repo(tag: &str, initial: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-diff-panel-{}-{tag}", std::process::id()));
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
    std::fs::write(root.join("README.md"), initial).expect("写 README");
    assert!(git(&root, &["add", "README.md"]).status.success());
    assert!(git(&root, &["commit", "-q", "-m", "init"]).status.success());
    (base, root, config)
}

fn open_diff_panel(
    cx: &mut TestAppContext,
    root: &Path,
    config: &Path,
) -> gpui_kit::AnyWindowHandle {
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, root, config.to_path_buf(), &[]).expect("装入工作区");
    });
    cx.run_until_parked();
    let handle = open_in_existing_rooted(cx, DockPlacement::Bottom, &[PanelName("diff")]);
    cx.run_until_parked();
    render(handle, cx);
    handle
}

fn render(handle: gpui_kit::AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("渲染");
}

fn select_file(
    handle: gpui_kit::AnyWindowHandle,
    cx: &mut TestAppContext,
    path: &Path,
) -> Entity<VcsRuntime> {
    let runtime = cx.update(|cx| crate::workspace_session::vcs(cx).expect("VCS 运行时"));
    cx.update(|cx| {
        runtime.update(cx, |runtime, cx| runtime.select_file(path, cx));
    });
    settle(handle, cx);
    runtime
}

fn settle(handle: gpui_kit::AnyWindowHandle, cx: &mut TestAppContext) {
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
}

fn hex(hsla: Hsla) -> u32 {
    let rgba = gpui_kit::Rgba::from(hsla);
    let channel = |value: f32| (value * 255.0).round() as u32;
    (channel(rgba.r) << 16) | (channel(rgba.g) << 8) | channel(rgba.b)
}

#[gpui_kit::test]
fn diff_panel_renders_clion_toolbar_island_side_by_side_rows_and_tokens(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("layout", "first line\nsecond line\n");
    let readme = root.join("README.md");
    std::fs::write(&readme, "first line\nchanged line\nsecond line\n").expect("改 README");
    let handle = open_diff_panel(cx, &root, &config);
    let runtime = select_file(handle, cx, &readme);

    cx.read(|cx| {
        let runtime = runtime.read(cx);
        let result = runtime.diff_result().expect("结构化 DiffResult");
        assert_eq!(
            result.left.source,
            keyide_platform::diff::VCS_REVISION_CONTENT_SOURCE
        );
        assert_eq!(
            result.right.source,
            keyide_platform::diff::WORKSPACE_CONTENT_SOURCE
        );
        assert_eq!(result.left.text, "first line\nsecond line\n");
        assert_eq!(result.right.text, "first line\nchanged line\nsecond line\n");
        assert_eq!(result.diff.change_count(), 1);
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for id in [
            "diff-panel",
            "diff-toolbar",
            "diff-header-wrap",
            "diff-prev",
            "diff-next",
            "diff-status",
            "diff-mode-side-by-side",
            "diff-mode-unified",
            "diff-options-button",
            "diff-content-titles",
            "diff-title-left",
            "diff-title-right",
            "diff-viewer-body",
        ] {
            assert!(window.try_find(id).is_some(), "缺少 CLion Diff 节点 {id}");
        }
        assert_eq!(window.find("diff-status").label(), Some("1个差异"));
        assert_eq!(
            window.find("diff-title-left").label(),
            Some("HEAD · README.md")
        );
        assert_eq!(
            window.find("diff-title-right").label(),
            Some("工作区 · README.md")
        );
        let toolbar = window.find("diff-toolbar").bounds();
        let wrap = window.find("diff-header-wrap").bounds();
        assert!(
            (f32::from(toolbar.size.height) - 40.).abs() <= 0.5,
            "CLion Diff 工具栏岛高 40，实测 {}",
            f32::from(toolbar.size.height)
        );
        assert!(
            (f32::from(wrap.size.height) - 42.).abs() <= 0.5,
            "工具栏岛上方 2px 边距，实测 {}",
            f32::from(wrap.size.height)
        );
        assert!(
            (f32::from(toolbar.origin.x) - f32::from(wrap.origin.x) - 6.).abs() <= 0.5,
            "工具栏岛左右 6px 内缩"
        );
        assert!(
            (f32::from(toolbar.origin.y) - f32::from(wrap.origin.y) - 2.).abs() <= 0.5,
            "工具栏岛顶部 2px 边距"
        );
        for id in ["diff-prev", "diff-next", "diff-options-button"] {
            let bounds = window.find(id).bounds();
            assert!(
                (f32::from(bounds.size.width) - 24.).abs() <= 0.5
                    && (f32::from(bounds.size.height) - 24.).abs() <= 0.5,
                "{id} 应为 24×24 工具栏按钮，实测 {:?}",
                bounds.size
            );
        }
        let titles = window.find("diff-content-titles").bounds();
        assert!(
            f32::from(titles.size.height) >= 24.,
            "内容标题行应含 6px 上下内边距，实测 {}",
            f32::from(titles.size.height)
        );
        let left_title = window.find("diff-title-left").bounds();
        let right_title = window.find("diff-title-right").bounds();
        let left_pane = window.find(("diff-left-pane", 0usize)).bounds();
        let right_pane = window.find(("diff-right-pane", 0usize)).bounds();
        assert!(
            (f32::from(left_title.origin.x) - f32::from(left_pane.origin.x)).abs() <= 0.5
                && (f32::from(right_title.origin.x) - f32::from(right_pane.origin.x)).abs() <= 0.5,
            "左右内容标题应与对应并排窗格对齐：titles={left_title:?}/{right_title:?} panes={left_pane:?}/{right_pane:?}"
        );
        let row = window.find(("diff-row", 0usize)).bounds();
        assert!(
            (f32::from(row.size.height) - 22.).abs() <= 0.5,
            "差异行高应取编辑区 line-pitch 22，实测 {}",
            f32::from(row.size.height)
        );
        let left_text = window.find(("diff-left-text", 0usize));
        assert_eq!(left_text.label(), Some("first line"));
        let right_text = window.find(("diff-right-text", 0usize));
        assert_eq!(right_text.label(), Some("first line"));
        let changed_row = window.find(("diff-row", 1usize));
        assert_eq!(changed_row.label(), Some("新增行 changed line"));
        assert_eq!(
            window.find(("diff-right-text", 1usize)).label(),
            Some("changed line")
        );
        assert_eq!(window.find(("diff-right-number", 1usize)).label(), Some("2"));
        assert!(window.try_find(("diff-left-text", 1usize)).is_none());
        let changed_row_bounds = changed_row.bounds();
        assert!(
            f32::from(changed_row_bounds.origin.y) > f32::from(row.origin.y),
            "变更行应位于首行之后"
        );
        assert!(window.try_find(("diff-revert", 0usize)).is_some());
        assert!(window.try_find(("diff-row", 2usize)).is_some());
        assert_eq!(
            window.find(("diff-left-text", 2usize)).label(),
            Some("second line")
        );
        assert_eq!(
            window.find(("diff-right-text", 2usize)).label(),
            Some("second line")
        );
    })
    .unwrap();

    cx.read(|cx| {
        let vcs = theme::vcs(cx);
        assert_eq!(hex(vcs.diff_header_bg), 0x212326);
        assert_eq!(hex(vcs.diff_header_border), 0x26282C);
        assert_eq!(hex(vcs.diff_content_bg), 0x2B2D30);
        assert_eq!(hex(vcs.diff_inserted_bg), 0x294436);
        assert_eq!(hex(vcs.diff_deleted_bg), 0x484A4A);
        assert_eq!(hex(vcs.diff_modified_bg), 0x385570);
        assert_eq!(hex(vcs.diff_conflict_bg), 0x45302B);
        assert_eq!(hex(vcs.modified), 0x70AEFF);
        assert_eq!(hex(vcs.added_lines), 0x549159);
        assert_eq!(hex(vcs.deleted_lines), 0x868A91);
        assert_eq!(hex(vcs.modified_lines), 0x375FAD);
        assert_eq!(hex(theme::editor(cx).code_text), 0xBCBEC4);
        assert_eq!(hex(theme::editor(cx).line_number_fg), 0x4B5059);
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn diff_panel_navigates_changes_with_keys_and_reverts_from_gutter_or_shortcut(
    cx: &mut TestAppContext,
) {
    if !has_git() {
        return;
    }
    let original = "alpha\nbeta\ngamma\ndelta\nepsilon\n";
    let (base, root, config) = create_repo("interactions", original);
    let readme = root.join("README.md");
    std::fs::write(&readme, "alpha\nBETA\ngamma\nDELTA\nepsilon\n").expect("两次修改");
    let handle = open_diff_panel(cx, &root, &config);
    let _runtime = select_file(handle, cx, &readme);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("2个差异"));
        assert!(window.try_find("diff-revert").is_none());
        assert!(window.try_find(("diff-revert", 0usize)).is_some());
        assert!(window.try_find(("diff-revert", 1usize)).is_some());
        // 点击顶部非交互区域让面板获得焦点，再按 F7 跳到下一个差异。
        window.click("diff-status", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "f7");
    render(handle, cx);
    cx.simulate_keystrokes(handle, "ctrl-alt-r");
    settle(handle, cx);
    cx.read(|_| {
        assert_eq!(
            std::fs::read_to_string(&readme)
                .expect("读 README")
                .replace("\r\n", "\n"),
            "alpha\nBETA\ngamma\ndelta\nepsilon\n",
            "Ctrl+Alt+R 应还原当前选中的第二个差异"
        );
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("1个差异"));
        assert!(window.try_find(("diff-revert", 0usize)).is_some());
        window.click(("diff-revert", 0usize), cx);
    })
    .unwrap();
    settle(handle, cx);
    cx.read(|_| {
        assert_eq!(
            std::fs::read_to_string(&readme)
                .expect("读 README")
                .replace("\r\n", "\n"),
            original,
            "点击 gutter 还原箭头应恢复第一个差异"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("diff-notice").label(),
            Some("在提交面板选择文件查看差异")
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn diff_panel_switches_modes_and_options_popup_with_whitespace_ignore(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("options", "alpha\nbeta\n");
    let readme = root.join("README.md");
    std::fs::write(&readme, "alpha  \nbeta\n").expect("只改行尾空白");
    let handle = open_diff_panel(cx, &root, &config);
    let _runtime = select_file(handle, cx, &readme);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("1个差异"));
        window.click("diff-options-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_some());
        window.click("diff-option-ignore-whitespace", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("diff-options-popup").is_some(),
            "切换选项后设置弹层保持打开"
        );
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("已忽略差异"));
        assert_eq!(
            window.find(("diff-row", 0usize)).label(),
            Some("上下文行 alpha → alpha  ")
        );
        window.click("diff-option-ignore-whitespace", cx);
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("1个差异"));
        window.click("diff-option-highlight-words", cx);
        window.render_frame(cx);
        // 多行修改切到统一视图：Modified 行拆为删除/新增两行。
        window.click("diff-mode-unified", cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("diff-unified-text", 0usize)).is_some());
        assert!(window.try_find(("diff-left-text", 0usize)).is_none());
        assert!(window.try_find("diff-title-left").is_none());
        window.click("diff-mode-side-by-side", cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("diff-left-text", 0usize)).is_some());
        assert!(window.try_find("diff-title-left").is_some());
        // 点击顶部工具栏外部区域会关闭弹层；重开后再次点击齿轮关闭、再开后 Esc 关闭。
        assert!(
            window.try_find("diff-options-popup").is_none(),
            "点击模式切换后设置弹层应已关闭"
        );
        window.click("diff-options-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_some());
        window.click("diff-options-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_none());
        window.click("diff-options-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_some());
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "escape");
    render(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_none());
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn diff_panel_navigates_with_toolbar_keys_and_scrolls_between_distant_changes(
    cx: &mut TestAppContext,
) {
    if !has_git() {
        return;
    }
    let mut original = String::new();
    for index in 0..140 {
        original.push_str(&format!("line {index}\n"));
    }
    let mut modified = String::new();
    for index in 0..140 {
        if index == 10 {
            modified.push_str("line 10 changed\n");
        } else if index == 120 {
            modified.push_str("line 120 changed\n");
        } else {
            modified.push_str(&format!("line {index}\n"));
        }
    }
    let (base, root, config) = create_repo("scroll", &original);
    let readme = root.join("README.md");
    std::fs::write(&readme, &modified).expect("改两处远端行");
    let handle = open_diff_panel(cx, &root, &config);
    let _runtime = select_file(handle, cx, &readme);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("2个差异"));
        assert!(
            window.try_find(("diff-row", 10usize)).is_some(),
            "打开文件后应滚动到第一个差异（第 10 行）"
        );
        assert!(
            window.try_find(("diff-row", 0usize)).is_none(),
            "首屏应已越过第一处差异之前的上下文"
        );
        assert!(
            window.try_find(("diff-row", 120usize)).is_none(),
            "远端差异初始不应在视口内渲染"
        );
        // 点击「下一个差异」滚动到第二处差异。
        window.click("diff-next", cx);
    })
    .unwrap();
    settle(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("diff-row", 120usize)).is_some(),
            "点击下一个差异后应滚动到第 120 行"
        );
        assert!(
            window.try_find(("diff-row", 10usize)).is_none(),
            "第一处差异应滚出视口"
        );
        assert_eq!(
            window.find(("diff-right-text", 120usize)).label(),
            Some("line 120 changed")
        );
        // 点击状态文字聚焦面板后，Shift+F7 返回上一个差异。
        window.click("diff-status", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "shift-f7");
    settle(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find(("diff-row", 10usize)).is_some(),
            "Shift+F7 应回到第一个差异并滚动到第 10 行"
        );
        assert!(
            window.try_find(("diff-row", 120usize)).is_none(),
            "回到第一个差异后远端差异应滚出视口"
        );
        // 再次用工具栏「上一个差异」在边界处保持不动。
        window.click("diff-prev", cx);
    })
    .unwrap();
    settle(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("diff-row", 10usize)).is_some());
        assert!(window.try_find(("diff-row", 120usize)).is_none());
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn diff_panel_reverts_selected_change_with_ignore_whitespace_enabled(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("revert-ignore", "alpha\nkeep\nbeta\n");
    let readme = root.join("README.md");
    std::fs::write(&readme, "alpha  \nkeep\nBETA\n").expect("改空白与 beta");
    let handle = open_diff_panel(cx, &root, &config);
    let _runtime = select_file(handle, cx, &readme);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("2个差异"));
        window.click("diff-options-button", cx);
        window.render_frame(cx);
        window.click("diff-option-ignore-whitespace", cx);
    })
    .unwrap();
    settle(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("1个差异"));
        assert!(window.try_find(("diff-revert", 0usize)).is_some());
        assert!(window.try_find(("diff-revert", 1usize)).is_none());
        // 弹层仍打开时点击 gutter 还原箭头：既执行还原又关闭弹层。
        window.click(("diff-revert", 0usize), cx);
    })
    .unwrap();
    settle(handle, cx);
    cx.read(|_| {
        assert_eq!(
            std::fs::read_to_string(&readme).expect("读 README"),
            "alpha  \nkeep\nbeta\n",
            "忽略空格模式下应还原 beta 对应差异，保留空白修改"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_none());
        assert_eq!(window.find("diff-status").label(), Some("已忽略差异"));
        window.click("diff-options-button", cx);
        window.render_frame(cx);
        window.click("diff-option-ignore-whitespace", cx);
    })
    .unwrap();
    settle(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-status").label(), Some("1个差异"));
        window.click(("diff-revert", 0usize), cx);
    })
    .unwrap();
    settle(handle, cx);
    cx.read(|_| {
        assert_eq!(
            std::fs::read_to_string(&readme).expect("读 README"),
            "alpha\nkeep\nbeta\n"
        );
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn diff_panel_shows_empty_side_titles_and_diff_error_state(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("titles", "tracked\n");
    let readme = root.join("README.md");
    let added = root.join("new.txt");
    std::fs::write(&added, "fresh\n").expect("写 new");
    assert!(git(&root, &["add", "new.txt"]).status.success());
    std::fs::remove_file(&readme).expect("删除 README");
    let handle = open_diff_panel(cx, &root, &config);
    let _runtime = select_file(handle, cx, &added);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("diff-title-left").label(), Some("空"));
        assert_eq!(
            window.find("diff-title-right").label(),
            Some("工作区 · new.txt")
        );
        assert_eq!(
            window.find(("diff-right-text", 0usize)).label(),
            Some("fresh")
        );
    })
    .unwrap();

    select_file(handle, cx, &readme);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("diff-title-left").label(),
            Some("HEAD · README.md")
        );
        assert_eq!(window.find("diff-title-right").label(), Some("空"));
        assert_eq!(
            window.find(("diff-left-text", 0usize)).label(),
            Some("tracked")
        );
    })
    .unwrap();

    // 移除 .git 后再次选中文件，git diff 失败应进入错误提示态。
    let git_dir = root.join(".git");
    let backup = root.join(".git-off");
    std::fs::rename(&git_dir, &backup).expect("移走 .git");
    let _runtime = select_file(handle, cx, &added);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let notice = window.find("diff-notice");
        assert!(
            notice.label().is_some_and(|label| label.contains("差异")
                || label.contains("失败")
                || label.contains("git")),
            "应将底层 git 失败显示为错误提示，实测 {:?}",
            notice.label()
        );
        assert_eq!(window.find("diff-status").label(), Some("没有差异"));
    })
    .unwrap();
    std::fs::rename(&backup, &git_dir).ok();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn diff_panel_closes_options_on_outside_click_and_toggles_options_in_place(
    cx: &mut TestAppContext,
) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("outside", "one two\n");
    let readme = root.join("README.md");
    std::fs::write(&readme, "one three\n").expect("改 README");
    let handle = open_diff_panel(cx, &root, &config);
    let _runtime = select_file(handle, cx, &readme);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("diff-options-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_some());
        // 点击弹层内部选项不关闭弹层。
        window.click("diff-option-highlight-words", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_some());
        window.click("diff-option-highlight-words", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_some());
        // 点击面板内容区外部关闭弹层。
        window.click("diff-content-titles", cx);
        window.render_frame(cx);
        assert!(window.try_find("diff-options-popup").is_none());
        // 修改行文本仍然渲染，行内高亮开关可反复切换。
        assert_eq!(
            window.find(("diff-right-text", 0usize)).label(),
            Some("one three")
        );
        assert_eq!(
            window.find(("diff-row", 0usize)).label(),
            Some("修改行 one two → one three")
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn diff_panel_shows_empty_state_and_clean_diff_views(cx: &mut TestAppContext) {
    if !has_git() {
        return;
    }
    let (base, root, config) = create_repo("empty", "one\ntwo\n");
    let readme = root.join("README.md");
    let handle = open_diff_panel(cx, &root, &config);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("diff-notice").label(),
            Some("在提交面板选择文件查看差异")
        );
        assert_eq!(window.find("diff-status").label(), Some("没有差异"));
    })
    .unwrap();

    let runtime = select_file(handle, cx, &readme);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("diff-status").label(),
            Some("没有差异"),
            "与 HEAD 一致的选中文件应显示没有差异"
        );
        assert_eq!(
            window.find(("diff-right-text", 0usize)).label(),
            Some("one")
        );
        assert_eq!(window.find(("diff-left-text", 1usize)).label(), Some("two"));
    })
    .unwrap();
    cx.read(|cx| {
        assert!(runtime.read(cx).operation_error().is_none());
    });
    std::fs::remove_dir_all(&base).ok();
}
