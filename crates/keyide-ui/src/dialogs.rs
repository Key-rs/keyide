//! 通用对话框宿主（INF-P1.5c）：消费平台 [`DialogService`] 的排队请求，在本窗口用
//! gpui-kit `AlertDialog` 呈现，并把确认/取消写回服务。
//!
//! 产品只需把 [`DialogRuntime`] 作为根视图的子元素挂上（零尺寸、绝对定位、不改布局）；
//! 任意调用点经平台服务打开请求即可，不直接依赖 gpui-kit 对话框 API。

use std::rc::Rc;

use gpui_kit::component::dialog::DialogId as KitDialogId;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, WindowExt as _};
use gpui_kit::{
    App, Context, InteractiveElement as _, IntoElement, Render, Styled as _, Task, Window, div, px,
};
use keyide_platform::dialogs::{
    DialogIcon, DialogId, DialogInstance, DialogOutcome, DialogRequest, DialogResponse,
    DialogService,
};

/// 对话框响应后的产品侧回调：在 GPUI 应用上下文内执行（可更新产品 Entity/Global）。
pub type DialogOutcomeHandler = Rc<dyn Fn(&DialogOutcome, &mut App)>;

pub struct DialogRuntime {
    service: DialogService,
    outcome_handler: Option<DialogOutcomeHandler>,
    pending: Vec<DialogInstance>,
    presented: Option<DialogId>,
    kit_dialog: Option<KitDialogId>,
    revision: u64,
    _events_task: Option<Task<()>>,
}

impl DialogRuntime {
    pub fn new(
        service: DialogService,
        outcome_handler: Option<DialogOutcomeHandler>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut events = service.event_stream();
        let events_task = cx.spawn(async move |weak, cx| {
            while events.next().await.is_some() {
                if weak
                    .update(cx, |runtime, cx| {
                        runtime.sync();
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut runtime = Self {
            service,
            outcome_handler,
            pending: Vec::new(),
            presented: None,
            kit_dialog: None,
            revision: 0,
            _events_task: Some(events_task),
        };
        runtime.sync();
        runtime
    }

    fn sync(&mut self) {
        self.pending = self.service.active();
        if self
            .presented
            .is_some_and(|id| !self.pending.iter().any(|entry| entry.id == id))
        {
            self.presented = None;
            self.kit_dialog = None;
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn service(&self) -> &DialogService {
        &self.service
    }

    pub fn pending(&self) -> &[DialogInstance] {
        &self.pending
    }

    pub fn presented(&self) -> Option<DialogId> {
        self.presented
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn kit_dialog_id(&self) -> Option<KitDialogId> {
        self.kit_dialog
    }
}

impl Render for DialogRuntime {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(instance) = self.pending.first().cloned()
            && self.presented != Some(instance.id)
        {
            self.presented = Some(instance.id);
            let service = self.service.clone();
            let handler = self.outcome_handler.clone();
            let id = instance.id;
            let request = instance.request.clone();
            let weak = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let kit_id = present_alert(service, handler, window, cx, id, request);
                let _ = weak.update(cx, |runtime, _| {
                    runtime.kit_dialog = Some(kit_id);
                    runtime.revision = runtime.revision.wrapping_add(1);
                });
            });
        }
        div()
            .id("keyide-dialog-runtime")
            .absolute()
            .top_0()
            .left_0()
            .size(px(0.))
    }
}

fn present_alert(
    service: DialogService,
    outcome_handler: Option<DialogOutcomeHandler>,
    window: &mut Window,
    cx: &mut App,
    id: DialogId,
    request: DialogRequest,
) -> KitDialogId {
    let cancel_response = if request.shows_cancel() {
        DialogResponse::Cancelled
    } else {
        DialogResponse::Dismissed
    };
    window.open_alert_dialog(cx, move |alert, _, cx| {
        let mut alert = alert
            .title(request.title.clone())
            .description(request.description.clone());
        if let Some(label) = &request.confirm_label {
            alert = alert.ok_text(label.clone());
        } else {
            alert = alert.ok_text("OK");
        }
        if request.destructive {
            alert = alert.ok_variant(gpui_kit::component::button::ButtonVariant::Danger);
        }
        if let Some(label) = &request.cancel_label {
            alert = alert.confirm().cancel_text(label.clone());
        } else {
            alert = alert.show_cancel(false);
        }
        if request.icon != DialogIcon::None {
            let color = match request.icon {
                DialogIcon::Info => cx.theme().info,
                DialogIcon::Warning => cx.theme().warning,
                DialogIcon::Error => cx.theme().danger,
                DialogIcon::None => cx.theme().foreground,
            };
            alert = alert.icon(Icon::new(IconName::CircleAlert).text_color(color));
        }
        let ok_service = service.clone();
        let cancel_service = service.clone();
        let ok_handler = outcome_handler.clone();
        let cancel_handler = outcome_handler.clone();
        alert
            .on_ok(move |_, _, cx| {
                if let Ok(outcome) = ok_service.respond(id, DialogResponse::Confirmed)
                    && let Some(handler) = &ok_handler
                {
                    handler(&outcome, cx);
                }
                true
            })
            .on_cancel(move |_, _, cx| {
                if let Ok(outcome) = cancel_service.respond(id, cancel_response)
                    && let Some(handler) = &cancel_handler
                {
                    handler(&outcome, cx);
                }
                true
            })
    })
}
