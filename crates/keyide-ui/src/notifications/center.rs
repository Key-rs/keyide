//! 通知中心模型（UIF-6）：消费平台 `NotificationService` 快照与事件流，
//! 提供分组历史、静音、动作、搜索过滤与 balloon 策略。
//!
//! 对应 IntelliJ `Notifications`/通知中心；不依赖具体产品页面，也不直接访问文件系统。

use std::collections::{BTreeMap, BTreeSet};

use keyide_platform::notifications::{
    Notification, NotificationActionInvocation, NotificationError, NotificationEvent,
    NotificationGroup, NotificationGroupId, NotificationId, NotificationRecord,
    NotificationService,
};
use keyide_platform::ui::notifications::{NotificationDisplayType, NotificationGroupDescriptor};

use super::balloon::{BalloonNotification, BalloonStack};

/// 通知中心按分组聚合的展示段。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationGroupSection {
    pub group: NotificationGroup,
    pub descriptor: Option<NotificationGroupDescriptor>,
    pub records: Vec<NotificationRecord>,
    pub muted: bool,
    pub active_count: usize,
}

/// 通用通知中心状态模型。
#[derive(Clone, Debug, Default)]
pub struct NotificationCenter {
    active: Vec<Notification>,
    history: Vec<NotificationRecord>,
    groups: Vec<NotificationGroup>,
    descriptors: BTreeMap<NotificationGroupId, NotificationGroupDescriptor>,
    muted: BTreeSet<NotificationGroupId>,
    balloons: Vec<BalloonNotification>,
    revision: u64,
    last_event: Option<NotificationEvent>,
}

impl NotificationCenter {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从平台服务快照构建通知中心状态。
    pub fn from_service(service: &NotificationService) -> Self {
        let mut center = Self::new();
        center.refresh(service);
        center
    }

    /// 刷新快照并重建 balloon 列表（活动、未静音且显示类型允许气泡）。
    pub fn refresh(&mut self, service: &NotificationService) {
        self.active = service.active();
        self.history = service.history();
        self.groups = service.groups();
        self.descriptors = service
            .group_descriptors()
            .into_iter()
            .map(|descriptor| (descriptor.id.clone(), descriptor))
            .collect();
        self.muted = service.muted_groups().into_iter().collect();
        self.balloons = self
            .active
            .iter()
            .filter(|notification| self.allows_balloon(&notification.group))
            .cloned()
            .map(|notification| {
                let sticky = self
                    .descriptors
                    .get(&notification.group)
                    .is_some_and(|descriptor| descriptor.display_type.is_sticky());
                BalloonNotification::new(notification, sticky)
            })
            .collect();
        self.revision = self.revision.wrapping_add(1);
    }

    /// 消费平台通知事件并刷新（与事件流订阅者语义一致，便于确定性测试）。
    pub fn apply_event(&mut self, event: &NotificationEvent, service: &NotificationService) {
        self.last_event = Some(event.clone());
        self.refresh(service);
    }

    pub fn active(&self) -> &[Notification] {
        &self.active
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn history(&self) -> &[NotificationRecord] {
        &self.history
    }

    pub fn groups(&self) -> &[NotificationGroup] {
        &self.groups
    }

    pub fn muted_groups(&self) -> Vec<NotificationGroupId> {
        self.muted.iter().cloned().collect()
    }

    pub fn is_muted(&self, group: &NotificationGroupId) -> bool {
        self.muted.contains(group)
    }

    pub fn descriptor(&self, group: &NotificationGroupId) -> Option<&NotificationGroupDescriptor> {
        self.descriptors.get(group)
    }

    pub fn display_type(&self, group: &NotificationGroupId) -> NotificationDisplayType {
        self.descriptors
            .get(group)
            .map_or(NotificationDisplayType::Balloon, |descriptor| {
                descriptor.display_type
            })
    }

    pub fn allows_balloon(&self, group: &NotificationGroupId) -> bool {
        !self.is_muted(group) && self.display_type(group).allows_balloon()
    }

    /// 当前应展示的气泡通知（最新在前）。
    pub fn balloons(&self) -> &[BalloonNotification] {
        &self.balloons
    }

    pub fn balloon_count(&self) -> usize {
        self.balloons.len()
    }

    /// 当前气泡按上限堆叠（最新在前；仅当前可见气泡）。
    pub fn balloon_stack(&self, max_visible: usize) -> BalloonStack {
        let mut stack = BalloonStack::new(max_visible);
        for balloon in self.balloons.iter().rev() {
            let _ = stack.push(balloon.clone());
        }
        stack
    }

    /// 关闭全部 UI 气泡（不改服务端历史/活动）；返回关闭数量。
    pub fn close_all_balloons(&mut self) -> usize {
        let count = self.balloons.len();
        self.balloons.clear();
        count
    }

    pub fn is_history_empty(&self) -> bool {
        self.history.is_empty()
    }

    /// 仅关闭 UI 气泡，不改变服务端活动/历史状态。
    pub fn close_balloon(&mut self, id: NotificationId) -> bool {
        let before = self.balloons.len();
        self.balloons
            .retain(|balloon| balloon.notification.id != id);
        self.balloons.len() != before
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn last_event(&self) -> Option<&NotificationEvent> {
        self.last_event.as_ref()
    }

    /// 分组历史段：按描述符权重升序（无描述符按服务分组顺序），包含静音与活动计数。
    pub fn group_sections(&self) -> Vec<NotificationGroupSection> {
        let mut sections: Vec<NotificationGroupSection> = self
            .groups
            .iter()
            .map(|group| {
                let records: Vec<NotificationRecord> = self
                    .history
                    .iter()
                    .filter(|record| record.notification.group == group.id)
                    .cloned()
                    .collect();
                let active_count = records.iter().filter(|record| !record.dismissed).count();
                NotificationGroupSection {
                    group: group.clone(),
                    descriptor: self.descriptors.get(&group.id).cloned(),
                    records,
                    muted: self.muted.contains(&group.id),
                    active_count,
                }
            })
            .collect();
        sections.sort_by(|a, b| {
            let a_weight = a.descriptor.as_ref().map_or(i32::MAX, |d| d.weight);
            let b_weight = b.descriptor.as_ref().map_or(i32::MAX, |d| d.weight);
            a_weight
                .cmp(&b_weight)
                .then_with(|| a.group.id.as_str().cmp(b.group.id.as_str()))
        });
        sections
    }

    /// 历史搜索过滤：按标题/内容/分组名/分组 id/动作标签做大小写不敏感匹配。
    pub fn filter_history(&self, query: &str) -> Vec<NotificationRecord> {
        let tokens: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if tokens.is_empty() {
            return self.history.clone();
        }
        self.history
            .iter()
            .filter(|record| {
                let notification = &record.notification;
                let group_name = self
                    .groups
                    .iter()
                    .find(|group| group.id == notification.group)
                    .map(|group| group.display_name.as_str())
                    .unwrap_or("");
                let actions = notification
                    .actions
                    .iter()
                    .map(|action| action.label.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let haystack = format!(
                    "{} {} {} {} {}",
                    notification.title,
                    notification.content,
                    notification.group.as_str(),
                    group_name,
                    actions
                )
                .to_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .cloned()
            .collect()
    }

    pub fn dismiss(&mut self, service: &NotificationService, id: NotificationId) -> bool {
        let changed = service.dismiss(id);
        if changed {
            self.refresh(service);
        }
        changed
    }

    pub fn dismiss_all(&mut self, service: &NotificationService) -> usize {
        let count = service.dismiss_all();
        if count > 0 {
            self.refresh(service);
        }
        count
    }

    pub fn clear_history(&mut self, service: &NotificationService) -> usize {
        let removed = service.clear_history();
        if removed > 0 {
            self.refresh(service);
        }
        removed
    }

    pub fn set_group_muted(
        &mut self,
        service: &NotificationService,
        group: &NotificationGroupId,
        muted: bool,
    ) -> Result<bool, NotificationError> {
        let changed = service.set_group_muted(group, muted)?;
        if changed {
            self.refresh(service);
        }
        Ok(changed)
    }

    pub fn invoke_action(
        &mut self,
        service: &NotificationService,
        id: NotificationId,
        action_id: &str,
    ) -> Result<NotificationActionInvocation, NotificationError> {
        let invocation = service.invoke_action(id, action_id)?;
        self.refresh(service);
        Ok(invocation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::notifications::{
        GENERAL_GROUP, NotificationAction, NotificationActionHandler, NotificationRequest,
        NotificationSeverity, WORKSPACE_GROUP,
    };
    use keyide_platform::ui::notifications::{
        NotificationGroupDescriptor, builtin_group_descriptors,
    };
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn service_with_descriptors() -> NotificationService {
        let service = NotificationService::new();
        for descriptor in builtin_group_descriptors() {
            service
                .register_group_descriptor(descriptor)
                .expect("内置描述符");
        }
        service
            .register_group_descriptor(
                NotificationGroupDescriptor::new("log.group", "日志组")
                    .with_display_type(NotificationDisplayType::LogOnly)
                    .with_weight(1),
            )
            .expect("日志描述符");
        service
            .register_group_descriptor(
                NotificationGroupDescriptor::new("sticky.group", "粘性组")
                    .with_display_type(NotificationDisplayType::StickyBalloon)
                    .with_weight(2),
            )
            .expect("粘性描述符");
        service
    }

    #[test]
    fn center_builds_balloons_sections_and_filters_history() {
        let service = service_with_descriptors();
        let first = service
            .publish(
                NotificationRequest::new(GENERAL_GROUP, "构建完成", "产物已生成")
                    .with_severity(NotificationSeverity::Success)
                    .with_action(NotificationAction::new("open", "打开目录")),
            )
            .expect("发布")
            .expect("未静音");
        let log = service
            .publish(NotificationRequest::new(
                "log.group",
                "日志条目",
                "只写历史",
            ))
            .expect("发布")
            .expect("未静音");
        let sticky = service
            .publish(
                NotificationRequest::new("sticky.group", "需要处理", "粘性提示")
                    .with_severity(NotificationSeverity::Warning),
            )
            .expect("发布")
            .expect("未静音");
        let center = NotificationCenter::from_service(&service);
        assert_eq!(center.active_count(), 3);
        assert_eq!(center.history().len(), 3);
        // LogOnly 不产生 balloon；普通/粘性产生 balloon（最新在前）。
        let balloon_ids: Vec<_> = center
            .balloons()
            .iter()
            .map(|balloon| balloon.id())
            .collect();
        assert_eq!(balloon_ids, vec![sticky.id, first.id]);
        assert!(center.balloons()[0].sticky);
        assert!(!center.balloons()[1].sticky);
        assert!(
            center
                .descriptor(&NotificationGroupId::new("log.group"))
                .is_some()
        );
        assert_eq!(
            center.display_type(&NotificationGroupId::new("sticky.group")),
            NotificationDisplayType::StickyBalloon
        );

        let sections = center.group_sections();
        assert_eq!(sections[0].group.id.as_str(), GENERAL_GROUP);
        let log_section = sections
            .iter()
            .find(|section| section.group.id.as_str() == "log.group")
            .expect("日志组段");
        assert_eq!(log_section.records.len(), 1);
        assert_eq!(log_section.active_count, 1);
        assert_eq!(
            log_section
                .descriptor
                .as_ref()
                .map(|descriptor| descriptor.display_type),
            Some(NotificationDisplayType::LogOnly)
        );

        assert_eq!(center.filter_history("打开目录").len(), 1);
        assert_eq!(center.filter_history("日志组").len(), 1);
        assert_eq!(center.filter_history("粘性 提示").len(), 1);
        assert_eq!(center.filter_history("   ").len(), 3);
        assert!(center.filter_history("不存在").is_empty());
        assert!(log.id.value() > 0);
    }

    #[test]
    fn center_tracks_events_mute_actions_dismiss_and_history_clear() {
        let service = service_with_descriptors();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_for_handler = Arc::clone(&calls);
        service
            .register_action_handler(
                NotificationActionHandler::new("ack", move |_| {
                    calls_for_handler.fetch_add(1, Ordering::SeqCst);
                })
                .for_group("sticky.group"),
            )
            .expect("注册动作");
        let mut center = NotificationCenter::from_service(&service);

        let notice = service
            .publish(
                NotificationRequest::new("sticky.group", "处理", "请确认")
                    .with_action(NotificationAction::new("ack", "确认")),
            )
            .expect("发布")
            .expect("未静音");
        center.apply_event(&NotificationEvent::Published(notice.clone()), &service);
        assert!(matches!(
            center.last_event(),
            Some(NotificationEvent::Published(_))
        ));
        assert_eq!(center.balloon_count(), 1);
        assert_eq!(center.revision(), 2);

        // 关闭 UI 气泡不影响服务端活动通知。
        assert!(center.close_balloon(notice.id));
        assert!(!center.close_balloon(notice.id));
        assert_eq!(service.active_count(), 1);

        // 重新同步后气泡恢复；静音分组隐藏气泡并阻止新通知。
        center.refresh(&service);
        assert_eq!(center.balloon_count(), 1);
        let group = NotificationGroupId::new("sticky.group");
        assert!(
            center
                .set_group_muted(&service, &group, true)
                .expect("静音")
        );
        assert!(center.is_muted(&group));
        assert_eq!(center.balloon_count(), 0);
        assert!(
            service
                .publish(NotificationRequest::new("sticky.group", "静音", "不发布"))
                .expect("发布")
                .is_none()
        );
        center
            .set_group_muted(&service, &group, false)
            .expect("取消静音");
        assert_eq!(center.balloon_count(), 1);

        // 动作调用会关闭通知并触发处理器。
        let invocation = center
            .invoke_action(&service, notice.id, "ack")
            .expect("调用动作");
        assert_eq!(invocation.action_id, "ack");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(center.active_count(), 0);
        assert_eq!(center.balloon_count(), 0);
        assert!(center.history().iter().any(|record| record.dismissed));

        // 再发布两条，验证 dismiss/dismiss_all/clear_history。
        let a = service
            .publish(NotificationRequest::new(GENERAL_GROUP, "A", "一"))
            .expect("发布")
            .expect("未静音");
        let b = service
            .publish(NotificationRequest::new(WORKSPACE_GROUP, "B", "二"))
            .expect("发布")
            .expect("未静音");
        center.refresh(&service);
        assert_eq!(center.active_count(), 2);
        assert!(center.dismiss(&service, a.id));
        assert_eq!(center.active_count(), 1);
        assert_eq!(center.dismiss_all(&service), 1);
        assert_eq!(center.active_count(), 0);
        assert_eq!(center.balloon_count(), 0);
        let cleared = center.clear_history(&service);
        assert_eq!(cleared, 3);
        assert!(center.history().is_empty());
        let _ = b;
    }
}
