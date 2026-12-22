use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::notifications::{
    BUILD_GROUP, NotificationAction, NotificationGroupId, NotificationRequest, NotificationSeverity,
};

#[gpui_kit::test]
fn panel_renders_groups_actions_mute_and_clear(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let notice = application
        .notifications()
        .publish(
            NotificationRequest::new(BUILD_GROUP, "构建失败", "缺少编译器")
                .with_severity(NotificationSeverity::Error)
                .with_action(NotificationAction::new("retry", "重试")),
        )
        .expect("发布")
        .expect("未静音");
    cx.run_until_parked();
    let window =
        crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("notifications")]);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("notifications-status").is_some());
        let status_label = window
            .find("notifications-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert_eq!(status_label, "通知 · 活动 1 · 历史 1");
        assert!(window.try_find("notifications-group-build").is_some());
        assert!(
            window
                .try_find(format!("notifications-item-{}", notice.id.value()))
                .is_some()
        );
        window.click(
            format!("notifications-action-{}-retry", notice.id.value()),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("窗口更新");
    cx.run_until_parked();
    assert!(application.notifications().active().is_empty());
    let runtime = cx.update(|cx| crate::workspace_session::notifications(cx).expect("通知运行时"));
    cx.read(|cx| {
        let runtime = runtime.read(cx);
        assert_eq!(runtime.active_count(), 0);
        assert_eq!(
            runtime
                .last_action()
                .map(|action| action.action_id.as_str()),
            Some("retry")
        );
    });

    // 静音/取消静音按钮与清除历史按钮。
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("notifications-mute-build", cx);
        window.render_frame(cx);
    })
    .expect("窗口更新");
    cx.run_until_parked();
    let group = NotificationGroupId::new(BUILD_GROUP);
    assert!(application.notifications().is_muted(&group));
    assert_eq!(
        application
            .notifications()
            .publish(NotificationRequest::new(BUILD_GROUP, "静音", "不应出现")),
        Ok(None)
    );
    cx.update_window(window, |_, window, cx| {
        window.click("notifications-mute-build", cx);
        window.render_frame(cx);
    })
    .expect("窗口更新");
    cx.run_until_parked();
    assert!(!application.notifications().is_muted(&group));
    cx.update_window(window, |_, window, cx| {
        window.click("notifications-clear", cx);
        window.render_frame(cx);
    })
    .expect("窗口更新");
    cx.run_until_parked();
    assert!(application.notifications().history().is_empty());
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("notifications-empty", 0usize)).is_some());
    })
    .expect("窗口更新");
}
