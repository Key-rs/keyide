//! 通知气泡模型（UIF-6）：把平台通知投影为 gpui-kit 气泡（`Balloon`/`BalloonBuilder`）。

use gpui_kit::AnyElement;
use keyide_platform::notifications::{Notification, NotificationSeverity};

use crate::components::UiTone;
use crate::popups::{Balloon, BalloonBuilder};

/// 严重级别到提示色调的映射。
pub fn severity_tone(severity: NotificationSeverity) -> UiTone {
    match severity {
        NotificationSeverity::Info => UiTone::Info,
        NotificationSeverity::Success => UiTone::Success,
        NotificationSeverity::Warning => UiTone::Warning,
        NotificationSeverity::Error => UiTone::Error,
    }
}

/// 气泡通知（对应 IntelliJ `Notification` 的 balloon 呈现）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BalloonNotification {
    pub notification: Notification,
    pub tone: UiTone,
    pub sticky: bool,
}

impl BalloonNotification {
    pub fn new(notification: Notification, sticky: bool) -> Self {
        let tone = severity_tone(notification.severity);
        Self {
            notification,
            tone,
            sticky,
        }
    }

    pub fn id(&self) -> keyide_platform::notifications::NotificationId {
        self.notification.id
    }

    pub fn title(&self) -> &str {
        &self.notification.title
    }

    pub fn content(&self) -> &str {
        &self.notification.content
    }

    pub fn action_labels(&self) -> Vec<String> {
        self.notification
            .actions
            .iter()
            .map(|action| action.label.clone())
            .collect()
    }

    /// 构建 gpui-kit 气泡模型。
    pub fn to_balloon(&self) -> Balloon {
        let mut builder: BalloonBuilder = Balloon::builder(
            self.notification.title.clone(),
            self.notification.content.clone(),
        )
        .tone(self.tone);
        for action in &self.notification.actions {
            builder = builder.action(action.label.clone());
        }
        builder.build()
    }

    /// 渲染气泡元素（gpui-kit 组件）。
    pub fn render(&self) -> AnyElement {
        self.to_balloon().render()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::notifications::{NotificationAction, NotificationId, NotificationRequest};

    #[test]
    fn balloon_projects_severity_actions_and_renders() {
        let service = keyide_platform::notifications::NotificationService::new();
        let notice = service
            .publish(
                NotificationRequest::new(
                    keyide_platform::notifications::GENERAL_GROUP,
                    "标题",
                    "内容",
                )
                .with_severity(NotificationSeverity::Error)
                .with_action(NotificationAction::new("open", "打开")),
            )
            .expect("发布")
            .expect("未静音");
        let balloon = BalloonNotification::new(notice.clone(), true);
        assert_eq!(balloon.id(), notice.id);
        assert_eq!(balloon.tone, UiTone::Error);
        assert_eq!(balloon.title(), "标题");
        assert_eq!(balloon.content(), "内容");
        assert_eq!(balloon.action_labels(), vec!["打开".to_string()]);
        assert!(balloon.sticky);
        let model = balloon.to_balloon();
        assert_eq!(model.title, "标题");
        assert_eq!(model.content, "内容");
        assert_eq!(model.actions, vec!["打开".to_string()]);
        let _ = balloon.render();
        assert_eq!(severity_tone(NotificationSeverity::Info), UiTone::Info);
        assert_eq!(
            severity_tone(NotificationSeverity::Success),
            UiTone::Success
        );
        assert_eq!(
            severity_tone(NotificationSeverity::Warning),
            UiTone::Warning
        );
        let _ = NotificationId::value(notice.id);
    }
}
