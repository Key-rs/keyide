//! 通知气泡模型（UIF-6）：把平台通知投影为 gpui-kit 气泡（`Balloon`/`BalloonBuilder`）。

use gpui_kit::AnyElement;
use keyide_platform::notifications::{Notification, NotificationId, NotificationSeverity};

use crate::components::UiTone;
use crate::popups::{Balloon, BalloonBuilder};

/// 通知气泡堆叠（最新在前，超过 `max_visible` 时淘汰最旧气泡；同 id 去重更新）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BalloonStack {
    pub max_visible: usize,
    balloons: Vec<BalloonNotification>,
}

impl BalloonStack {
    pub fn new(max_visible: usize) -> Self {
        Self {
            max_visible: max_visible.max(1),
            balloons: Vec::new(),
        }
    }

    /// 压入气泡（最新在前）；返回因超过上限被淘汰的气泡 id。
    pub fn push(&mut self, balloon: BalloonNotification) -> Option<NotificationId> {
        let id = balloon.id();
        self.balloons.retain(|existing| existing.id() != id);
        self.balloons.insert(0, balloon);
        if self.balloons.len() > self.max_visible {
            self.balloons.pop().map(|evicted| evicted.id())
        } else {
            None
        }
    }

    pub fn dismiss(&mut self, id: NotificationId) -> bool {
        let before = self.balloons.len();
        self.balloons.retain(|balloon| balloon.id() != id);
        self.balloons.len() != before
    }

    pub fn close_all(&mut self) -> usize {
        let count = self.balloons.len();
        self.balloons.clear();
        count
    }

    pub fn visible(&self) -> &[BalloonNotification] {
        &self.balloons
    }

    pub fn len(&self) -> usize {
        self.balloons.len()
    }

    pub fn is_empty(&self) -> bool {
        self.balloons.is_empty()
    }

    pub fn position_of(&self, id: NotificationId) -> Option<usize> {
        self.balloons.iter().position(|balloon| balloon.id() == id)
    }
}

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
        // 气泡堆叠：最新在前、同 id 更新去重、超过上限淘汰最旧
        let service2 = keyide_platform::notifications::NotificationService::new();
        let first = service2
            .publish(keyide_platform::notifications::NotificationRequest::new(
                keyide_platform::notifications::GENERAL_GROUP,
                "一",
                "内容",
            ))
            .unwrap()
            .unwrap();
        let second = service2
            .publish(keyide_platform::notifications::NotificationRequest::new(
                keyide_platform::notifications::GENERAL_GROUP,
                "二",
                "内容",
            ))
            .unwrap()
            .unwrap();
        let third = service2
            .publish(keyide_platform::notifications::NotificationRequest::new(
                keyide_platform::notifications::GENERAL_GROUP,
                "三",
                "内容",
            ))
            .unwrap()
            .unwrap();
        let mut stack = BalloonStack::new(2);
        assert!(stack.is_empty());
        assert_eq!(
            stack.push(BalloonNotification::new(first.clone(), false)),
            None
        );
        assert_eq!(
            stack.push(BalloonNotification::new(second.clone(), false)),
            None
        );
        assert_eq!(stack.visible()[0].id(), second.id, "最新在前");
        assert_eq!(stack.position_of(first.id), Some(1));
        // 同 id 重推更新内容不增加数量
        assert_eq!(
            stack.push(BalloonNotification::new(second.clone(), true)),
            None
        );
        assert_eq!(stack.len(), 2);
        assert!(stack.visible()[0].sticky);
        // 超上限淘汰最旧
        assert_eq!(
            stack.push(BalloonNotification::new(third.clone(), false)),
            Some(first.id)
        );
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.position_of(third.id), Some(0));
        assert_eq!(stack.position_of(first.id), None);
        assert!(stack.dismiss(second.id));
        assert!(!stack.dismiss(second.id));
        assert_eq!(stack.close_all(), 1);
        assert!(stack.is_empty());
        assert_eq!(BalloonStack::new(0).max_visible, 1);
    }
}
