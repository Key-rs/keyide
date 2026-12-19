//! 通知中心面板（INF-P0.5c）：按分组展示通知历史/活动项、动作、关闭与分组静音。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
};

use crate::notifications::NotificationRuntime;
use crate::plugin::PanelFacts;
use crate::theme;
use keyide_platform::notifications::{NotificationRecord, NotificationSeverity};

pub struct NotificationsPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<NotificationRuntime>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    _observe: Option<Subscription>,
}

impl NotificationsPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::notifications(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let observe = runtime
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime,
            handle,
            _observe: observe,
        }
    }

    fn button(
        id: String,
        label: impl Into<SharedString>,
        color: gpui_kit::Hsla,
        font_size: gpui_kit::Pixels,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .test_support()
            .cursor_pointer()
            .text_size(font_size)
            .text_color(color)
            .child(label.into())
            .on_click(on_click)
            .into_any_element()
    }
}

impl EventEmitter<PanelEvent> for NotificationsPanel {}

impl Focusable for NotificationsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for NotificationsPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        crate::dock::tool_windows::is_visible_in(self.handle.as_ref(), cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for NotificationsPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

fn severity_label(severity: NotificationSeverity) -> &'static str {
    match severity {
        NotificationSeverity::Info => "信息",
        NotificationSeverity::Success => "完成",
        NotificationSeverity::Warning => "警告",
        NotificationSeverity::Error => "错误",
    }
}

impl Render for NotificationsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let warning_color = cx.theme().warning;
        let error_color = cx.theme().danger;
        let success_color = cx.theme().success;
        let info_color = cx.theme().info;

        let Some(runtime_handle) = self.runtime.clone() else {
            return div()
                .size_full()
                .p(tree.insets.left)
                .text_size(font_size)
                .text_color(tree.path_foreground)
                .child("通知服务未装配");
        };
        let (active_count, history, groups, muted) = {
            let runtime = runtime_handle.read(cx);
            // UIF-6：通知中心数据由通用 `NotificationCenter` 投影（含分组描述符/静音快照）。
            let center = runtime.center();
            (
                center.active_count(),
                center.history().to_vec(),
                center.groups().to_vec(),
                center.muted_groups(),
            )
        };

        let status = format!("通知 · 活动 {active_count} · 历史 {}", history.len());
        let mut header = div()
            .id("notifications-status")
            .aria_label(status.clone())
            .test_support()
            .h(tree.row_height)
            .flex_none()
            .px(tree.insets.left)
            .flex()
            .items_center()
            .justify_between()
            .text_size(font_size)
            .text_color(tree.foreground)
            .child(status);
        let mut header_actions: Vec<AnyElement> = Vec::new();
        if !history.is_empty() {
            let runtime = runtime_handle.clone();
            header_actions.push(Self::button(
                "notifications-clear".to_string(),
                "清除历史",
                tree.path_foreground,
                font_size,
                move |_, _, cx| {
                    runtime.update(cx, |runtime, cx| {
                        runtime.clear_history(cx);
                    });
                },
            ));
        }
        if active_count > 0 {
            let runtime = runtime_handle.clone();
            header_actions.push(Self::button(
                "notifications-dismiss-all".to_string(),
                "全部关闭",
                tree.path_foreground,
                font_size,
                move |_, _, cx| {
                    runtime.update(cx, |runtime, cx| {
                        runtime.dismiss_all(cx);
                    });
                },
            ));
        }
        if !header_actions.is_empty() {
            header = header.child(
                div()
                    .flex()
                    .items_center()
                    .gap(gpui_kit::px(10.))
                    .children(header_actions),
            );
        }

        let mut children: Vec<AnyElement> = vec![header.into_any_element()];
        if history.is_empty() {
            children.push(
                div()
                    .id(("notifications-empty", 0usize))
                    .test_support()
                    .px(tree.insets.left)
                    .py(tree.insets.top)
                    .text_size(font_size)
                    .text_color(tree.path_foreground)
                    .child("暂无通知")
                    .into_any_element(),
            );
        } else {
            for group in &groups {
                let records: Vec<NotificationRecord> = history
                    .iter()
                    .filter(|record| record.notification.group == group.id)
                    .cloned()
                    .collect();
                if records.is_empty() {
                    continue;
                }
                let is_muted = muted.contains(&group.id);
                let group_label = format!("{} · {}", group.display_name, records.len());
                let group_id = group.id.clone();
                let runtime_for_mute = runtime_handle.clone();
                let mute_button = Self::button(
                    format!("notifications-mute-{}", group.id.as_str()),
                    if is_muted { "取消静音" } else { "静音" },
                    if is_muted {
                        warning_color
                    } else {
                        tree.path_foreground
                    },
                    font_size,
                    move |_, _, cx| {
                        let next = !is_muted;
                        let group = group_id.clone();
                        runtime_for_mute.update(cx, |runtime, cx| {
                            let _ = runtime.set_group_muted(&group, next, cx);
                        });
                    },
                );
                children.push(
                    div()
                        .id(format!("notifications-group-{}", group.id.as_str()))
                        .aria_label(group_label.clone())
                        .test_support()
                        .flex_none()
                        .px(tree.insets.left)
                        .h(tree.row_height)
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(font_size)
                        .text_color(tree.foreground)
                        .child(group_label)
                        .child(mute_button)
                        .into_any_element(),
                );

                for record in records {
                    let notification = &record.notification;
                    let notification_id = notification.id;
                    let color = match notification.severity {
                        NotificationSeverity::Info => info_color,
                        NotificationSeverity::Success => success_color,
                        NotificationSeverity::Warning => warning_color,
                        NotificationSeverity::Error => error_color,
                    };
                    let mut content = format!(
                        "{} · {}{}{}",
                        severity_label(notification.severity),
                        notification.title,
                        if notification.occurrences > 1 {
                            format!(" ×{}", notification.occurrences)
                        } else {
                            String::new()
                        },
                        if record.dismissed {
                            "（已关闭）"
                        } else {
                            ""
                        }
                    );
                    if !notification.content.trim().is_empty() {
                        content.push_str(&format!(" — {}", notification.content));
                    }
                    let item_aria = content.clone();
                    let mut item = div()
                        .id(format!("notifications-item-{}", notification_id.value()))
                        .aria_label(item_aria)
                        .test_support()
                        .flex_none()
                        .px(tree.insets.left)
                        .py(gpui_kit::px(3.))
                        .flex()
                        .flex_col()
                        .gap(gpui_kit::px(2.))
                        .text_size(font_size)
                        .text_color(if record.dismissed {
                            tree.path_foreground
                        } else {
                            tree.foreground
                        })
                        .child(format!("[{}] {}", notification.group, content));

                    let mut actions: Vec<AnyElement> = Vec::new();
                    if !record.dismissed {
                        for action in &notification.actions {
                            let runtime = runtime_handle.clone();
                            let action_id = action.id.clone();
                            actions.push(Self::button(
                                format!(
                                    "notifications-action-{}-{}",
                                    notification_id.value(),
                                    action.id
                                ),
                                action.label.clone(),
                                color,
                                font_size,
                                move |_, _, cx| {
                                    let action_id = action_id.clone();
                                    runtime.update(cx, |runtime, cx| {
                                        let _ =
                                            runtime.invoke_action(notification_id, &action_id, cx);
                                    });
                                },
                            ));
                        }
                        let runtime = runtime_handle.clone();
                        actions.push(Self::button(
                            format!("notifications-dismiss-{}", notification_id.value()),
                            "关闭",
                            tree.path_foreground,
                            font_size,
                            move |_, _, cx| {
                                runtime.update(cx, |runtime, cx| {
                                    runtime.dismiss(notification_id, cx);
                                });
                            },
                        ));
                    }
                    if !actions.is_empty() {
                        item = item.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(gpui_kit::px(10.))
                                .children(actions),
                        );
                    }
                    children.push(item.into_any_element());
                }
            }
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(children)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::notifications::{
        BUILD_GROUP, NotificationAction, NotificationGroupId, NotificationRequest,
        NotificationSeverity,
    };

    #[gpui_kit::test]
    fn panel_renders_groups_actions_mute_and_clear(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let application = cx.update(|cx| crate::kernel::application(cx).expect("应用").clone());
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
        let window = crate::dock::test_harness::open_existing(
            cx,
            &[crate::plugin::PanelName("notifications")],
        );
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
        let runtime =
            cx.update(|cx| crate::workspace_session::notifications(cx).expect("通知运行时"));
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
}
