//! INF-P1.4c 本地历史窗口契约/集成测试：IDEA 风格布局令牌、历史/标签时间线、
//! 差异预览、内容过滤、标签创建、确认还原与单实例复用。

use std::path::{Path, PathBuf};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, TestAppContext};
use keyide_platform::local_history::{HistoryChangeKind, HistoryLabelKind};

use super::*;

fn temp_project(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-local-history-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建工程目录");
    (base, root, config)
}

fn render(handle: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("渲染窗口");
}

fn settle(handle: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.run_until_parked();
    render(handle, cx);
    cx.run_until_parked();
    render(handle, cx);
}

fn open_workspace(cx: &mut TestAppContext, root: &Path, config: &Path) -> AnyWindowHandle {
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, root, config.to_path_buf(), &[]).expect("装入工作区");
    });
    cx.run_until_parked();
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    render(handle, cx);
    handle
}

fn dialog_view(cx: &TestAppContext) -> Entity<LocalHistoryView> {
    cx.read(|cx| {
        let slot = cx
            .try_global::<LocalHistoryWindowSlot>()
            .expect("LocalHistoryWindowSlot 全局");
        let borrowed = slot.0.borrow();
        let (_, weak) = borrowed.as_ref().expect("本地历史窗口槽位");
        weak.upgrade().expect("本地历史视图仍存活")
    })
}

fn open_dialog(
    scope: LocalHistoryScope,
    main: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> (AnyWindowHandle, Entity<LocalHistoryView>) {
    cx.update_window(main, |_, window, cx| open(scope, window, cx))
        .expect("打开本地历史");
    cx.run_until_parked();
    let handle = cx
        .windows()
        .into_iter()
        .find(|handle| *handle != main)
        .expect("应打开本地历史窗口");
    settle(handle, cx);
    (handle, dialog_view(cx))
}

fn set_filter(
    dialog: AnyWindowHandle,
    view: &Entity<LocalHistoryView>,
    text: &str,
    cx: &mut TestAppContext,
) {
    cx.update_window(dialog, |_, window, cx| {
        view.update(cx, |view, cx| {
            view.filter
                .update(cx, |input, cx| input.set_value(text, window, cx));
            view.refresh(cx);
            cx.notify();
        });
    })
    .expect("设置过滤词");
    settle(dialog, cx);
}

fn hex(hsla: Hsla) -> u32 {
    let rgba = gpui_kit::Rgba::from(hsla);
    let channel = |value: f32| (value * 255.0).round() as u32;
    (channel(rgba.r) << 16) | (channel(rgba.g) << 8) | channel(rgba.b)
}

#[gpui_kit::test]
fn local_history_dialog_file_scope_renders_idea_layout_diff_preview_and_filters(
    cx: &mut TestAppContext,
) {
    let (base, root, config) = temp_project("layout");
    let readme = root.join("README.md");
    std::fs::write(&readme, "one\n").expect("写 README");
    let main = open_workspace(cx, &root, &config);
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    project
        .vfs()
        .write_text(&readme, "two\n")
        .expect("修改 README");
    // 有活动编辑器标签时，File 菜单动作应打开该文件历史。
    let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
    let vfs = project.vfs().clone();
    cx.update_window(main, |_, window, cx| {
        editor.update(cx, |session, cx| {
            session
                .open_file(&readme, &vfs, window, cx)
                .expect("打开 README");
        });
        window.render_frame(cx);
        window.dispatch_action(
            Box::new(crate::workspace_actions::ShowLocalHistoryAction),
            cx,
        );
    })
    .expect("派发本地历史动作");
    cx.run_until_parked();
    let dialog = cx
        .windows()
        .into_iter()
        .find(|handle| *handle != main)
        .expect("动作应打开本地历史窗口");
    settle(dialog, cx);
    let view = dialog_view(cx);

    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        for id in [
            "local-history-root",
            "local-history-window-title",
            "local-history-sidebar",
            "local-history-toolbar",
            "local-history-revert",
            "local-history-put-label",
            "local-history-list",
            "local-history-diff-pane",
            "local-history-diff-status",
            "local-history-diff-titles",
            "local-history-diff-title-left",
            "local-history-diff-title-right",
        ] {
            assert!(window.try_find(id).is_some(), "缺少本地历史节点 {id}");
        }
        assert_eq!(
            window.find("local-history-window-title").label(),
            Some("本地历史记录 - README.md")
        );
        let root_bounds = window.find("local-history-root").bounds();
        assert!(
            (f32::from(root_bounds.size.width) - 1000.).abs() <= 2.,
            "窗口默认宽 1000，实测 {}",
            f32::from(root_bounds.size.width)
        );
        assert!(
            (f32::from(root_bounds.size.height) - 680.).abs() <= 2.,
            "窗口默认高 680，实测 {}",
            f32::from(root_bounds.size.height)
        );
        let sidebar = window.find("local-history-sidebar").bounds();
        let ratio = f32::from(sidebar.size.width) / f32::from(root_bounds.size.width);
        assert!(
            (0.26..=0.34).contains(&ratio),
            "IDEA 历史对话左侧版本列表约占 30%，实测 {ratio}"
        );
        assert!(
            (f32::from(window.find("local-history-toolbar").bounds().size.height) - 36.).abs()
                <= 0.5
        );
        // 默认选中最新修改版本：与当前工作区一致。
        assert_eq!(
            window.find(("local-history-row", 0usize)).label(),
            Some(
                format!(
                    "{} 修改 · README.md",
                    format_timestamp(view.read(cx).rows[0].timestamp_ms())
                )
                .as_str()
            )
        );
        assert_eq!(
            window.find(("local-history-row", 1usize)).label(),
            Some(
                format!(
                    "{} 初始版本 · README.md",
                    format_timestamp(view.read(cx).rows[1].timestamp_ms())
                )
                .as_str()
            )
        );
        assert!(
            (f32::from(
                window
                    .find(("local-history-row", 0usize))
                    .bounds()
                    .size
                    .height
            ) - 48.)
                .abs()
                <= 0.5
        );
        assert_eq!(
            window.find("local-history-diff-status").label(),
            Some("没有差异")
        );
        let left_title = window
            .find("local-history-diff-title-left")
            .label()
            .expect("左标题")
            .to_string();
        let right_title = window
            .find("local-history-diff-title-right")
            .label()
            .expect("右标题")
            .to_string();
        assert!(left_title.ends_with(" · README.md"), "{left_title}");
        assert_eq!(right_title, "当前 · README.md");
        // 切到初始版本：显示 one → two 的并排差异。
        window.click(("local-history-row", 1usize), cx);
    })
    .expect("选择初始版本");
    settle(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("local-history-diff-status").label(),
            Some("1个差异")
        );
        assert_eq!(
            window.find(("local-history-left-text", 0usize)).label(),
            Some("one")
        );
        assert_eq!(
            window.find(("local-history-right-text", 0usize)).label(),
            Some("two")
        );
        assert_eq!(
            window.find(("local-history-left-number", 0usize)).label(),
            Some("1")
        );
        assert_eq!(
            window.find(("local-history-right-number", 0usize)).label(),
            Some("1")
        );
        assert!(
            (f32::from(
                window
                    .find(("local-history-diff-row", 0usize))
                    .bounds()
                    .size
                    .height
            ) - 22.)
                .abs()
                <= 0.5,
            "历史差异行高应取 editor.line_pitch 22"
        );
        assert!(
            window
                .try_find(("local-history-left-pane", 0usize))
                .is_some()
        );
        assert!(
            window
                .try_find(("local-history-right-pane", 0usize))
                .is_some()
        );
    })
    .expect("检查差异行");

    // 内容过滤：命中 Initial 版本，再过滤为空态，最后恢复。
    set_filter(dialog, &view, "初始", cx);
    assert_eq!(
        cx.read(|cx| view.read(cx).rows.len()),
        1,
        "过滤后应只剩初始版本行"
    );
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("local-history-row", 1usize)).is_none());
        assert!(
            window
                .find(("local-history-row", 0usize))
                .label()
                .is_some_and(|label| label.contains("初始版本"))
        );
    })
    .expect("检查过滤");
    set_filter(dialog, &view, "no-such-content", cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("local-history-empty").label(),
            Some("没有匹配的历史记录")
        );
    })
    .expect("检查空过滤态");
    set_filter(dialog, &view, "", cx);

    // 精确锁 IDEA 主题令牌。
    cx.read(|cx| {
        let vcs = theme::vcs(cx);
        assert_eq!(hex(vcs.diff_header_bg), 0x212326);
        assert_eq!(hex(vcs.diff_header_border), 0x26282C);
        assert_eq!(hex(vcs.diff_content_bg), 0x2B2D30);
        assert_eq!(hex(vcs.diff_inserted_bg), 0x294436);
        assert_eq!(hex(vcs.diff_deleted_bg), 0x484A4A);
        assert_eq!(hex(vcs.diff_modified_bg), 0x385570);
        assert_eq!(f32::from(theme::editor(cx).line_pitch), 22.);
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn local_history_dialog_reverts_selected_revision_after_confirmation_reloads_document(
    cx: &mut TestAppContext,
) {
    let (base, root, config) = temp_project("revert");
    let readme = root.join("README.md");
    std::fs::write(&readme, "one\n").expect("写 README");
    let main = open_workspace(cx, &root, &config);
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    project
        .vfs()
        .write_text(&readme, "two\n")
        .expect("修改 README");
    let document = project.documents().open(&readme).expect("打开 README 文档");
    assert_eq!(document.borrow().text(), "two\n");
    let (dialog, view) = open_dialog(LocalHistoryScope::File(readme.clone()), main, cx);
    assert_eq!(cx.read(|cx| view.read(cx).rows.len()), 2);

    // 选择初始版本（one）并点击还原，先验证 Esc 取消。
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        window.click(("local-history-row", 1usize), cx);
        window.render_frame(cx);
        window.click("local-history-revert", cx);
    })
    .expect("请求还原");
    cx.run_until_parked();
    render(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("dialog").is_some(),
            "还原前应弹出确认对话框"
        );
    })
    .expect("检查确认框");
    cx.simulate_keystrokes(dialog, "escape");
    cx.run_until_parked();
    render(dialog, cx);
    assert_eq!(
        std::fs::read_to_string(&readme).expect("读 README"),
        "two\n",
        "Esc 取消不应写盘"
    );
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_none(), "Esc 应关闭确认框");
    })
    .expect("确认取消");

    // 再次还原并确认：写盘、重载打开文档、追加新的历史快照。
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        window.click("local-history-revert", cx);
    })
    .expect("再次请求还原");
    cx.run_until_parked();
    render(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_some());
        window.dispatch_action(
            Box::new(gpui_kit::component::dialog::Confirm { secondary: false }),
            cx,
        );
    })
    .expect("确认还原");
    settle(dialog, cx);
    cx.read(|_| {
        assert_eq!(
            std::fs::read_to_string(&readme).expect("读 README"),
            "one\n",
            "确认后应恢复历史版本内容"
        );
    });
    assert_eq!(document.borrow().text(), "one\n", "已打开文档应随还原重载");
    settle(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).rows.len(), 3, "还原写盘应记录新的历史版本");
        assert!(
            window
                .find(("local-history-row", 0usize))
                .label()
                .is_some_and(|label| label.contains("修改 · README.md"))
        );
        assert!(
            window
                .find("local-history-message")
                .label()
                .is_some_and(|label| label.contains("还原")),
            "应显示还原成功消息"
        );
        assert_eq!(
            window.find("local-history-diff-status").label(),
            Some("没有差异")
        );
    })
    .expect("检查还原后状态");
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn local_history_dialog_project_scope_lists_recent_revisions_labels_put_label_and_reuses_window(
    cx: &mut TestAppContext,
) {
    let (base, root, config) = temp_project("project");
    let a = root.join("a.txt");
    let b = root.join("b.txt");
    std::fs::write(&a, "a1\n").expect("写 a");
    std::fs::write(&b, "b1\n").expect("写 b");
    let main = open_workspace(cx, &root, &config);
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let service = project.local_history();
    service.record_snapshot_at(&a, "a2\n", HistoryChangeKind::Modified, 1_000);
    service.put_label_at(
        "里程碑",
        HistoryLabelKind::User,
        Some(0x2A4371),
        4_102_444_800_000,
    );

    // 无活动编辑器时 File 菜单动作打开工程最近更改时间线。
    cx.update_window(main, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(
            Box::new(crate::workspace_actions::ShowLocalHistoryAction),
            cx,
        );
    })
    .expect("派发本地历史动作");
    cx.run_until_parked();
    let dialog = cx
        .windows()
        .into_iter()
        .find(|handle| *handle != main)
        .expect("动作应打开本地历史窗口");
    settle(dialog, cx);
    let view = dialog_view(cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("local-history-window-title").label(),
            Some("本地历史记录 - 最近更改 - project")
        );
        assert_eq!(view.read(cx).scope, LocalHistoryScope::Project);
        let first = window
            .find(("local-history-row", 0usize))
            .label()
            .expect("时间线首行")
            .to_string();
        assert!(
            first.contains("2100-01-01 00:00:00") && first.contains("标签 · 里程碑"),
            "最新标签应排在最前并显示时间：{first}"
        );
        // 标签行选中时右侧显示标签详情，还原按钮不触发对话框。
        window.click(("local-history-row", 0usize), cx);
    })
    .expect("选择标签行");
    settle(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("local-history-diff-notice").label(),
            Some("标签：里程碑 · 2100-01-01 00:00:00")
        );
        window.click("local-history-revert", cx);
    })
    .expect("点击禁用还原");
    cx.run_until_parked();
    render(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("dialog").is_none(),
            "标签行没有可还原版本，不应弹出确认框"
        );
    })
    .expect("检查标签行");

    // 找到 a.txt 的修改版本行并查看与工作区的差异。
    let rows = cx.read(|cx| view.read(cx).rows.len());
    let a_index = cx
        .update_window(dialog, |_, window, cx| {
            window.render_frame(cx);
            (0..rows)
                .find(|index| {
                    window
                        .find(("local-history-row", *index))
                        .label()
                        .is_some_and(|label| label.contains("修改 · a.txt"))
                })
                .expect("应存在 a.txt 修改行")
        })
        .expect("查找 a.txt 行");
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        window.click(("local-history-row", a_index), cx);
    })
    .expect("选择 a.txt 修改行");
    settle(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("local-history-diff-status").label(),
            Some("1个差异")
        );
        assert_eq!(
            window.find("local-history-diff-title-right").label(),
            Some("当前 · a.txt")
        );
        assert_eq!(
            window.find(("local-history-left-text", 0usize)).label(),
            Some("a2")
        );
        assert_eq!(
            window.find(("local-history-right-text", 0usize)).label(),
            Some("a1")
        );
    })
    .expect("检查项目历史差异");

    // 通过工具栏创建用户标签，列表时间线立即出现标签行。
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        window.click("local-history-put-label", cx);
    })
    .expect("打开标签输入");
    render(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("local-history-label-prompt").is_some());
        view.update(cx, |view, cx| {
            view.label_input
                .update(cx, |input, cx| input.set_value("v1", window, cx));
            cx.notify();
        });
    })
    .expect("输入标签名");
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        window.click("local-history-label-confirm", cx);
    })
    .expect("确认标签");
    settle(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("local-history-label-prompt").is_none());
        assert_eq!(
            window.find("local-history-message").label(),
            Some("已创建标签 v1")
        );
        assert!(
            (0..view.read(cx).rows.len()).any(|index| {
                window
                    .find(("local-history-row", index))
                    .label()
                    .is_some_and(|label| label.contains("标签 · v1"))
            }),
            "新标签应出现在时间线"
        );
    })
    .expect("检查新标签");
    assert!(service.labels().iter().any(|label| label.name == "v1"));

    // 标签输入态按 Esc 只取消输入，不关闭本地历史窗口。
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        window.click("local-history-put-label", cx);
    })
    .expect("再次打开标签输入");
    render(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("local-history-label-prompt").is_some());
    })
    .expect("检查标签输入");
    cx.simulate_keystrokes(dialog, "escape");
    cx.run_until_parked();
    render(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("local-history-label-prompt").is_none(),
            "Esc 应取消标签输入"
        );
        assert!(
            window.try_find("local-history-root").is_some(),
            "Esc 取消标签输入不应关闭本地历史窗口"
        );
    })
    .expect("检查 Esc 取消标签");

    // 再次打开另一文件：单实例复用同一窗口并切到文件历史。
    cx.update_window(main, |_, window, cx| {
        open(LocalHistoryScope::File(b.clone()), window, cx);
    })
    .expect("复用窗口打开 b.txt");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2, "本地历史窗口应保持单实例");
    settle(dialog, cx);
    cx.update_window(dialog, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("local-history-window-title").label(),
            Some("本地历史记录 - b.txt")
        );
        assert_eq!(view.read(cx).scope, LocalHistoryScope::File(b.clone()));
        assert_eq!(view.read(cx).rows.len(), 1);
        assert!(
            window
                .find(("local-history-row", 0usize))
                .label()
                .is_some_and(|label| label.contains("初始版本 · b.txt"))
        );
    })
    .expect("检查复用后的窗口");

    // File > 本地历史记录(H) 按 IDEA 结构是 popup 子菜单组；其子动作
    // 「显示项目历史记录」为 Live，在命令面板可见可用。
    cx.read(|cx| {
        let presentation = crate::action::present(
            crate::action::ActionId::new("LocalHistory.ShowProjectHistory"),
            crate::action::Place::ActionSearch,
            cx,
        );
        assert!(
            presentation.visible,
            "LocalHistory.ShowProjectHistory 应进入命令面板"
        );
        assert!(
            presentation.enabled,
            "LocalHistory.ShowProjectHistory 应为 Live 动作"
        );
    });
    std::fs::remove_dir_all(&base).ok();
}
