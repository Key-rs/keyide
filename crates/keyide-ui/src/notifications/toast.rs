//! 通知发布辅助：统一写入平台 `NotificationService`，再按通知组显示类型决定是否弹 gpui-kit 气泡。

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification as ToastNotification;
use gpui_kit::{App, Window};
use keyide_platform::notifications::{
    Notification as PlatformNotification, NotificationRequest, NotificationSeverity,
};

/// 统一入队通知并推 gpui-kit toast；静音分组只入服务策略（被抑制），不弹气泡。
pub fn push_request(
    window: &mut Window,
    cx: &mut App,
    request: NotificationRequest,
    toast: ToastNotification,
) -> Option<PlatformNotification> {
    let application = crate::host::host_application(cx);
    let service = application
        .as_ref()
        .map(|application| (*application.notifications()).clone());
    let logs = application
        .as_ref()
        .map(|application| (*application.logs()).clone());
    match service {
        Some(service) => match service.publish(request) {
            Ok(Some(notification)) => {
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

pub fn warning(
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

pub fn warning_with_dedupe(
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

pub fn info(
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
