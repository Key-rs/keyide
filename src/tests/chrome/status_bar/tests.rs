use super::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    Window, div, px, size,
};
use keyide_ui::runtime::TaskServiceGpuiExt as _;

struct Harness;

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1())
            .child(status_bar(
                cx,
                crate::workspace_runtime::host_window_id(window),
            ))
    }
}

#[gpui_kit::test]
fn active_task_shows_progress_and_cancel_button_cancels_it(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let handle = cx.update(|cx| {
        project
            .tasks()
            .spawn_gpui(cx, "慢任务", |cancel, progress| async move {
                progress.set_stage("处理中");
                progress.set_progress(1, Some(4));
                cancel.wait().await;
                Err::<(), keyide_platform::TaskError>(keyide_platform::TaskError::Cancelled)
            })
    });
    cx.run_until_parked();
    let handle_window: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(900.), px(300.)), |window, cx| {
            let view = cx.new(|_| Harness);
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(handle_window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("status-bar-tasks").is_some());
        let label = window
            .find("status-bar-tasks")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(label.contains("慢任务"), "任务区显示任务名：{label}");
        assert!(label.contains("处理中"), "任务区显示阶段：{label}");
        assert!(label.contains("1/4"), "任务区显示确定进度：{label}");
        window.click("status-bar-task-cancel", cx);
    })
    .expect("窗口更新");
    cx.run_until_parked();
    assert_eq!(
        handle.outcome(),
        Some(keyide_platform::TaskOutcome::Cancelled),
        "点击取消应取消活动任务"
    );
    cx.update_window(handle_window, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("status-bar-tasks").is_none(),
            "任务结束后状态栏任务区消失"
        );
    })
    .expect("窗口更新");
}

#[gpui_kit::test]
fn the_status_bar_fills_both_slots_at_the_measured_height(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(900.), px(300.)), |window, cx| {
            let view = cx.new(|_| Harness);
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let left = window.find("status-bar-left").bounds();
        let right = window.find("status-bar-cargo-check").bounds();
        let status_icon = window.find("status-bar-status-icon").bounds();
        assert_eq!(f32::from(status_icon.size.width), 16.);
        assert_eq!(f32::from(status_icon.size.height), 16.);
        // 状态栏高 32 贴窗口底（y=268..300），左右内容在条内垂直居中。
        let center = |bounds: gpui_kit::Bounds<gpui_kit::Pixels>| {
            f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.
        };
        assert!(center(left) > 283. && center(left) < 285., "左侧内容居中");
        assert!(center(right) > 283. && center(right) < 285., "右侧内容居中");
        assert!(f32::from(left.origin.y) >= 268.);
        assert!(f32::from(right.origin.y) >= 268.);
        assert_eq!(
            window.find("status-bar-cargo-check").label(),
            Some("Cargo Check")
        );
        assert_eq!(window.find("status-bar-left").label(), Some("keyide"));
        // 右侧齿轮+文字+预留 16px 槽位与右缘保持 20px 总留白（8 栏内距 + 12 item 右距）。
        assert!(
            (f32::from(right.origin.x + right.size.width) - (900. - 8.)).abs() <= 1.,
            "右侧 item 应贴状态栏右内距"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn status_bar_shows_editor_position_line_ending_encoding_and_indent(cx: &mut TestAppContext) {
    let base =
        std::env::temp_dir().join(format!("keyide-status-bar-editor-{}", std::process::id()));
    let root = base.join("project");
    let config = base.join("config");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).expect("建工程目录");
    let file = root.join("demo.txt");
    std::fs::write(&file, "    fn main() {}\r\nnext\r\n").expect("写测试文件");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(900.), px(300.)), |window, cx| {
            let view = cx.new(|_| Harness);
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(handle, |_, window, cx| {
        let editor = crate::workspace_session::editor(cx).expect("编辑器会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .vfs()
            .clone();
        editor.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件")
        });
        window.render_frame(cx);
        assert_eq!(window.find("status-bar-position").label(), Some("1:1"));
        assert_eq!(window.find("status-bar-line-ending").label(), Some("CRLF"));
        assert_eq!(window.find("status-bar-encoding").label(), Some("UTF-8"));
        assert_eq!(window.find("status-bar-indent").label(), Some("4 个空格"));
        assert!(window.try_find("status-bar-build").is_none());
        // 编辑器信息在右侧产品项之前；右端产品项仍贴状态栏右内距。
        let position = window.find("status-bar-position").bounds();
        let cargo = window.find("status-bar-cargo-check").bounds();
        assert!(
            position.right() <= cargo.origin.x,
            "编辑器信息应在产品项左侧"
        );
        assert!(
            (f32::from(cargo.origin.x + cargo.size.width) - (900. - 8.)).abs() <= 1.,
            "右端产品项仍贴状态栏右内距"
        );
    })
    .unwrap();
    let _ = std::fs::remove_dir_all(&base);
}

#[gpui_kit::test]
fn status_bar_renders_build_state_item_when_build_is_active(cx: &mut TestAppContext) {
    use keyide_platform::application::Application;
    use keyide_platform::ui::host::HostWindowId;
    use keyide_ui::chrome::status_bar::{
        StatusBarBuildInfo, StatusBarBuildState, StatusBarHost, StatusBarLeftContent,
        StatusBarTaskInfo, install_status_bar_host,
    };

    struct BuildHost;
    impl StatusBarHost for BuildHost {
        fn application(&self, _: &gpui_kit::App, _: HostWindowId) -> Option<Application> {
            None
        }
        fn project(
            &self,
            _: &gpui_kit::App,
            _: HostWindowId,
        ) -> Option<keyide_platform::application::Project> {
            None
        }
        fn left_content(&self, _: &gpui_kit::App, _: HostWindowId) -> StatusBarLeftContent {
            StatusBarLeftContent::default()
        }
        fn active_tasks(&self, _: &gpui_kit::App, _: HostWindowId) -> Vec<StatusBarTaskInfo> {
            Vec::new()
        }
        fn cancel_task(
            &self,
            _: &mut gpui_kit::App,
            _: HostWindowId,
            _: keyide_platform::tasks::TaskId,
        ) {
        }
        fn build_info(&self, _: &gpui_kit::App, _: HostWindowId) -> Option<StatusBarBuildInfo> {
            Some(StatusBarBuildInfo {
                state: StatusBarBuildState::Failed,
                label: StatusBarBuildState::Failed.label().to_string(),
            })
        }
    }

    cx.update(crate::app::init);
    cx.update(|cx| install_status_bar_host(cx, std::rc::Rc::new(BuildHost)));
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(900.), px(300.)), |window, cx| {
            let view = cx.new(|_| Harness);
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("status-bar-build").is_some());
        assert_eq!(window.find("status-bar-build").label(), Some("构建失败"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn status_bar_cursor_move_refreshes_position_live(cx: &mut TestAppContext) {
    use gpui_kit::component::input::Position;

    let base =
        std::env::temp_dir().join(format!("keyide-status-bar-cursor-{}", std::process::id()));
    let root = base.join("project");
    let config = base.join("config");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).expect("建工程目录");
    let file = root.join("demo.txt");
    std::fs::write(&file, "first\r\n    second line\r\n").expect("写测试文件");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(900.), px(300.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        let editor = crate::workspace_session::editor(cx).expect("编辑器会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .vfs()
            .clone();
        editor.update(cx, |session, cx| {
            session
                .open_file(&file, &vfs, window, cx)
                .expect("打开文件")
        });
        window.render_frame(cx);
        assert_eq!(window.find("status-bar-position").label(), Some("1:1"));
        assert_eq!(window.find("status-bar-line-ending").label(), Some("CRLF"));
        // 光标移动（无文本变更）→ 会话观察者通知 → Workspace 重绘 → 状态栏行:列实时刷新。
        let tab_editor = editor
            .read(cx)
            .active_tab()
            .expect("活动标签")
            .editor()
            .clone();
        tab_editor.update(cx, |state, cx| {
            state.set_cursor_position(
                Position {
                    line: 1,
                    character: 4,
                },
                window,
                cx,
            );
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("status-bar-position").label(),
            Some("2:5"),
            "移动到第 2 行第 5 列后状态栏实时刷新"
        );
        assert_eq!(window.find("status-bar-indent").label(), Some("4 个空格"));
    })
    .unwrap();
    let _ = std::fs::remove_dir_all(&base);
}

#[gpui_kit::test]
fn status_bar_items_dispatch_toolwindow_and_placeholder_actions(cx: &mut TestAppContext) {
    use gpui_kit::{
        FocusHandle, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
        Styled as _,
    };
    use keyide_platform::application::Application;
    use keyide_platform::ui::host::HostWindowId;
    use keyide_ui::actions::builtin::{FocusToolWindow, TitleBarPlaceholderAction};
    use keyide_ui::chrome::status_bar::{
        StatusBarBuildInfo, StatusBarBuildState, StatusBarEditorInfo, StatusBarHost,
        StatusBarLeftContent, StatusBarTaskInfo, install_status_bar_host, status_bar,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    struct PanelHost;
    impl StatusBarHost for PanelHost {
        fn application(&self, _: &gpui_kit::App, _: HostWindowId) -> Option<Application> {
            None
        }
        fn project(
            &self,
            _: &gpui_kit::App,
            _: HostWindowId,
        ) -> Option<keyide_platform::application::Project> {
            None
        }
        fn left_content(&self, _: &gpui_kit::App, _: HostWindowId) -> StatusBarLeftContent {
            StatusBarLeftContent {
                breadcrumb: Some(vec!["keyide".into(), "src".into(), "main.rs".into()]),
                label: None,
                icon: None,
            }
        }
        fn active_tasks(&self, _: &gpui_kit::App, _: HostWindowId) -> Vec<StatusBarTaskInfo> {
            Vec::new()
        }
        fn cancel_task(
            &self,
            _: &mut gpui_kit::App,
            _: HostWindowId,
            _: keyide_platform::tasks::TaskId,
        ) {
        }
        fn editor_info(&self, _: &gpui_kit::App, _: HostWindowId) -> Option<StatusBarEditorInfo> {
            Some(StatusBarEditorInfo {
                line: 3,
                column: 7,
                line_ending: "LF".into(),
                encoding: "UTF-8".into(),
                indent: "4 个空格".into(),
            })
        }
        fn build_info(&self, _: &gpui_kit::App, _: HostWindowId) -> Option<StatusBarBuildInfo> {
            Some(StatusBarBuildInfo {
                state: StatusBarBuildState::Failed,
                label: StatusBarBuildState::Failed.label().to_string(),
            })
        }
    }

    struct ActionHarness {
        focus: FocusHandle,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Render for ActionHarness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_col()
                .tab_group()
                .track_focus(&self.focus)
                .on_action(cx.listener(|this, action: &FocusToolWindow, _, cx| {
                    this.log.borrow_mut().push(format!("focus:{}", action.0.0));
                    cx.notify();
                }))
                .on_action(
                    cx.listener(|this, action: &TitleBarPlaceholderAction, _, cx| {
                        this.log
                            .borrow_mut()
                            .push(format!("placeholder:{}", action.0));
                        cx.notify();
                    }),
                )
                .child(div().flex_1())
                .child(status_bar(
                    cx,
                    crate::workspace_runtime::host_window_id(window),
                ))
        }
    }

    cx.update(crate::app::init);
    cx.update(|cx| install_status_bar_host(cx, Rc::new(PanelHost)));
    let focus = cx.update(|cx| cx.focus_handle());
    let log = Rc::new(RefCell::new(Vec::new()));
    let focus_for_window = focus.clone();
    let log_for_window = log.clone();
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(900.), px(300.)), move |_, _| ActionHarness {
            focus: focus_for_window,
            log: log_for_window,
        })
        .into();
    cx.update_window(handle, |_, window, cx| {
        focus.focus(window, cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status-bar-left").label(),
            Some("keyide > src > main.rs")
        );
        assert_eq!(window.find("status-bar-position").label(), Some("3:7"));
        window.hover("status-bar-build", cx);
        window.click("status-bar-left", cx);
        window.click("status-bar-build", cx);
        window.click("status-bar-position", cx);
        window.click("status-bar-encoding", cx);
        window.click("status-bar-cargo-check", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let entries = log.borrow().clone();
    assert!(
        entries.contains(&"focus:project".to_string()),
        "{entries:?}"
    );
    assert!(entries.contains(&"focus:build".to_string()), "{entries:?}");
    assert!(
        entries.contains(&"placeholder:转到行/列".to_string()),
        "{entries:?}"
    );
    assert!(
        entries.contains(&"placeholder:更改文件编码".to_string()),
        "{entries:?}"
    );
    assert!(
        entries.contains(&"placeholder:Cargo Check".to_string()),
        "{entries:?}"
    );
}
