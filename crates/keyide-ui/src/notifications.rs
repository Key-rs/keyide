//! 通用 GPUI 通知运行时适配器（INF-P0.5c 起步，P1.5c 迁入 `keyide-ui`）。
//!
//! 运行时只读平台 [`NotificationService`](keyide_platform::notifications::NotificationService)：
//! 订阅事件流、缓存活动/历史/分组/静音快照，供产品通知中心面板与测试读取。

pub mod balloon;
pub mod center;
pub mod group_manager;
pub mod toast;

pub use balloon::{BalloonNotification, BalloonStack, severity_tone};
pub use center::{NotificationCenter, NotificationGroupSection};
pub use group_manager::{NotificationGroupRegistry, apply_application_groups};
pub use toast::{info, push_request, warning, warning_with_dedupe};

use gpui_kit::{Context, Task};
use keyide_platform::notifications::{
    Notification as PlatformNotification, NotificationActionInvocation, NotificationError,
    NotificationEvent, NotificationGroup, NotificationGroupId, NotificationId, NotificationRecord,
    NotificationService,
};

pub struct NotificationRuntime {
    service: NotificationService,
    active: Vec<PlatformNotification>,
    history: Vec<NotificationRecord>,
    groups: Vec<NotificationGroup>,
    muted: Vec<NotificationGroupId>,
    last_action: Option<NotificationActionInvocation>,
    revision: u64,
    _events_task: Option<Task<()>>,
}

impl NotificationRuntime {
    pub fn new(service: NotificationService, cx: &mut Context<Self>) -> Self {
        let mut events = service.event_stream();
        let events_task = cx.spawn(async move |weak, cx| {
            while let Some(event) = events.next().await {
                if weak
                    .update(cx, |runtime, cx| runtime.on_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut runtime = Self {
            service,
            active: Vec::new(),
            history: Vec::new(),
            groups: Vec::new(),
            muted: Vec::new(),
            last_action: None,
            revision: 0,
            _events_task: Some(events_task),
        };
        runtime.sync();
        runtime
    }

    fn sync(&mut self) {
        self.active = self.service.active();
        self.history = self.service.history();
        self.groups = self.service.groups();
        self.muted = self.service.muted_groups();
        self.revision = self.revision.wrapping_add(1);
    }

    fn on_event(&mut self, event: NotificationEvent, cx: &mut Context<Self>) {
        if let NotificationEvent::ActionInvoked {
            notification,
            action,
        } = event
        {
            self.last_action = Some(NotificationActionInvocation {
                notification_id: notification.id,
                action_id: action.id,
                label: action.label,
            });
        }
        self.sync();
        cx.notify();
    }

    #[allow(dead_code)] // 通知中心/测试查询入口
    pub fn service(&self) -> &NotificationService {
        &self.service
    }

    /// UIF-6：从当前服务快照构建通用通知中心模型（分组描述符/balloon 策略/历史）。
    pub fn center(&self) -> NotificationCenter {
        NotificationCenter::from_service(&self.service)
    }

    #[allow(dead_code)] // 通知中心/测试查询入口
    pub fn active(&self) -> &[PlatformNotification] {
        &self.active
    }

    pub fn history(&self) -> &[NotificationRecord] {
        &self.history
    }

    pub fn groups(&self) -> &[NotificationGroup] {
        &self.groups
    }

    pub fn muted_groups(&self) -> &[NotificationGroupId] {
        &self.muted
    }

    #[allow(dead_code)] // 通知中心/测试查询入口
    pub fn is_muted(&self, group: &NotificationGroupId) -> bool {
        self.muted.contains(group)
    }

    #[allow(dead_code)] // 通知/诊断查询入口
    pub fn last_action(&self) -> Option<&NotificationActionInvocation> {
        self.last_action.as_ref()
    }

    #[allow(dead_code)] // 通知中心刷新/测试查询入口
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn dismiss(&mut self, id: NotificationId, cx: &mut Context<Self>) -> bool {
        let changed = self.service.dismiss(id);
        if changed {
            self.sync();
            cx.notify();
        }
        changed
    }

    pub fn dismiss_all(&mut self, cx: &mut Context<Self>) -> usize {
        let count = self.service.dismiss_all();
        if count > 0 {
            self.sync();
            cx.notify();
        }
        count
    }

    pub fn clear_history(&mut self, cx: &mut Context<Self>) -> usize {
        let removed = self.service.clear_history();
        if removed > 0 {
            self.sync();
            cx.notify();
        }
        removed
    }

    pub fn set_group_muted(
        &mut self,
        group: &NotificationGroupId,
        muted: bool,
        cx: &mut Context<Self>,
    ) -> Result<bool, NotificationError> {
        let changed = self.service.set_group_muted(group, muted)?;
        if changed {
            self.sync();
            cx.notify();
        }
        Ok(changed)
    }

    pub fn invoke_action(
        &mut self,
        id: NotificationId,
        action_id: &str,
        cx: &mut Context<Self>,
    ) -> Result<NotificationActionInvocation, NotificationError> {
        let invocation = self.service.invoke_action(id, action_id)?;
        self.last_action = Some(invocation.clone());
        self.sync();
        cx.notify();
        Ok(invocation)
    }
}
