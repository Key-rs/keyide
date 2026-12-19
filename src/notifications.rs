//! 产品通知运行时与 UI 入口（INF-P0.5c）。
//!
//! 平台 `NotificationService` 负责分组/去重/历史/静音；本模块用 GPUI 实体消费事件流供通知
//! 中心面板渲染，并把产品警告/提示统一写入服务后再推到 gpui-kit toast（静音分组不弹 toast）。

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification as ToastNotification;
use gpui_kit::{App, Entity, Window};
use keyide_platform::notifications::{
    Notification as PlatformNotification, NotificationRequest, NotificationSeverity,
};

use crate::kernel;

pub use keyide_ui::notifications::NotificationRuntime;

/// 统一入队通知并推 gpui-kit toast；静音分组只入服务策略（被抑制），不弹气泡。
pub(crate) fn push_request(
    window: &mut Window,
    cx: &mut App,
    request: NotificationRequest,
    toast: ToastNotification,
) -> Option<PlatformNotification> {
    let service = kernel::application(cx).map(|application| (*application.notifications()).clone());
    let logs = kernel::application(cx).map(|application| (*application.logs()).clone());
    match service {
        Some(service) => match service.publish(request) {
            Ok(Some(notification)) => {
                // UIF-6：按通知组显示类型决定是否弹气泡（LogOnly/None/ToolWindow 只入历史）。
                let show_balloon = service
                    .group_descriptor(&notification.group)
                    .is_none_or(|descriptor| descriptor.display_type.allows_balloon());
                if show_balloon {
                    window.push_notification(toast, cx);
                }
                Some(notification)
            }
            Ok(None) => None,
            Err(error) => {
                if let Some(logs) = logs {
                    let _ = logs.warn_with_fields(
                        "notifications",
                        "发布通知失败",
                        [("error", error.to_string())],
                    );
                }
                window.push_notification(toast, cx);
                None
            }
        },
        None => {
            window.push_notification(toast, cx);
            None
        }
    }
}

pub(crate) fn warning(
    window: &mut Window,
    cx: &mut App,
    group: &str,
    message: impl Into<String>,
) -> Option<PlatformNotification> {
    let message = message.into();
    let request = NotificationRequest::new(group, "警告", message.clone())
        .with_severity(NotificationSeverity::Warning);
    push_request(window, cx, request, ToastNotification::warning(message))
}

pub(crate) fn warning_with_dedupe(
    window: &mut Window,
    cx: &mut App,
    group: &str,
    dedupe_key: &str,
    message: impl Into<String>,
) -> Option<PlatformNotification> {
    let message = message.into();
    let request = NotificationRequest::new(group, "警告", message.clone())
        .with_severity(NotificationSeverity::Warning)
        .with_dedupe_key(dedupe_key);
    push_request(window, cx, request, ToastNotification::warning(message))
}

pub(crate) fn info(
    window: &mut Window,
    cx: &mut App,
    group: &str,
    message: impl Into<String>,
) -> Option<PlatformNotification> {
    let message = message.into();
    let request = NotificationRequest::new(group, "提示", message.clone())
        .with_severity(NotificationSeverity::Info);
    push_request(window, cx, request, ToastNotification::info(message))
}

#[allow(dead_code)] // 通知中心/动作测试与插件可复用的实体入口
pub(crate) fn runtime(cx: &App) -> Option<Entity<NotificationRuntime>> {
    crate::workspace_session::notifications(cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, Styled as _, TestAppContext, Window, div,
        px, size,
    };
    use keyide_platform::notifications::{LANGUAGE_GROUP, NotificationGroupId, WORKSPACE_GROUP};

    struct Harness;

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    #[gpui_kit::test]
    fn helper_publishes_notifications_and_respects_muted_groups(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let application = cx.update(|cx| crate::kernel::application(cx).expect("应用").clone());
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
