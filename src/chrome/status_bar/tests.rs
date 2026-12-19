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
