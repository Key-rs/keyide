//! 产品通知运行时与 UI 入口（INF-P0.5c）。
//!
//! 平台 `NotificationService` 负责分组/去重/历史/静音；本模块用 GPUI 实体消费事件流供通知
//! 中心面板渲染，并把产品警告/提示统一写入服务后再推到 gpui-kit toast（静音分组不弹 toast）。

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification as ToastNotification;
use gpui_kit::{App, Context, Entity, Task, Window};
use keyide_platform::notifications::{
    Notification as PlatformNotification, NotificationActionInvocation, NotificationError,
    NotificationEvent, NotificationGroup, NotificationGroupId, NotificationRecord,
    NotificationRequest, NotificationService, NotificationSeverity,
};

use crate::kernel;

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
    pub fn new(cx: &mut Context<Self>) -> Self {
        let service = kernel::application(cx)
            .map(|application| (*application.notifications()).clone())
            .unwrap_or_default();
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

    #[allow(dead_code)] // 通知中心/诊断查询入口
    pub fn service(&self) -> &NotificationService {
        &self.service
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

    pub fn dismiss(
        &mut self,
        id: keyide_platform::notifications::NotificationId,
        cx: &mut Context<Self>,
    ) -> bool {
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
        id: keyide_platform::notifications::NotificationId,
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
                window.push_notification(toast, cx);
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
    use keyide_platform::notifications::{LANGUAGE_GROUP, WORKSPACE_GROUP};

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
