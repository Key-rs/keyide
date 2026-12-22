//! 通知运行时薄出口（F-8.2 起通知发布辅助位于 `keyide_ui::api::notifications`）。

#[allow(unused_imports)]
pub use keyide_ui::api::notifications::NotificationRuntime;
pub use keyide_ui::api::notifications::{info, warning, warning_with_dedupe};

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, Styled as _, TestAppContext, Window, div,
        px, size,
    };
    use keyide_platform::notifications::{
        LANGUAGE_GROUP, NotificationGroupId, NotificationSeverity, WORKSPACE_GROUP,
    };
    use keyide_ui::api::host::host_application;

    struct Harness;

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    #[gpui_kit::test]
    fn helper_publishes_notifications_and_respects_muted_groups(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let application = cx.update(|cx| host_application(cx).expect("应用"));
        let window: gpui_kit::AnyWindowHandle = cx
            .open_window(size(px(400.), px(300.)), |window, cx| {
                let view = cx.new(|_| Harness);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        cx.update_window(window, |_, window, cx| {
            let first = warning(window, cx, LANGUAGE_GROUP, "语言服务不可用").expect("发布通知");
            assert_eq!(first.severity, NotificationSeverity::Warning);
            assert_eq!(first.content, "语言服务不可用");
            assert_eq!(application.notifications().active_count(), 1);

            let deduped =
                warning_with_dedupe(window, cx, LANGUAGE_GROUP, "language.start", "再次不可用")
                    .expect("去重发布");
            // 上面第一次没有 dedupe_key，新增一条；随后带相同键重复发布才合并。
            assert_eq!(application.notifications().active_count(), 2);
            let updated =
                warning_with_dedupe(window, cx, LANGUAGE_GROUP, "language.start", "启动失败")
                    .expect("去重更新");
            assert_eq!(updated.id, deduped.id);
            assert_eq!(updated.occurrences, 2);
            assert_eq!(updated.revision, 2);

            let info = info(window, cx, WORKSPACE_GROUP, "占位功能尚未接入").expect("信息通知");
            assert_eq!(info.severity, NotificationSeverity::Info);

            let group = NotificationGroupId::new(LANGUAGE_GROUP);
            application
                .notifications()
                .mute_group(&group)
                .expect("静音");
            assert!(
                warning(window, cx, LANGUAGE_GROUP, "静音后不应发布").is_none(),
                "静音分组不应创建新通知"
            );
        })
        .expect("窗口更新");
    }
}
