//! 标准消息框（UIF-2）：`Messages` / `AlertSpec`。
//!
//! `present_alert` 负责平台 `DialogRequest` 的 gpui-kit AlertDialog 呈现（旧 `DialogRuntime`
//! 消费者迁移到此处）；`confirm` 通过 `DialogWrapper`/`DialogWrapperPeer` 走通用对话框模型。

use gpui_kit::component::dialog::DialogId;
use std::rc::Rc;

use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, WindowExt as _};
use gpui_kit::{App, Styled as _, Window};

use keyide_platform::dialogs::{DialogIcon, DialogRequest};

use super::panel::DialogPanel;
use super::wrapper::{DialogResult, DialogWrapper, DialogWrapperPeer};

type AlertCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// 标准消息框规格（由平台 `DialogRequest` 或调用点构造）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertSpec {
    pub title: String,
    pub description: String,
    pub ok_label: Option<String>,
    pub cancel_label: Option<String>,
    pub destructive: bool,
    pub icon: DialogIcon,
    pub show_cancel: bool,
}

impl From<&DialogRequest> for AlertSpec {
    fn from(request: &DialogRequest) -> Self {
        Self {
            title: request.title.clone(),
            description: request.description.clone(),
            ok_label: request.confirm_label.clone(),
            cancel_label: request.cancel_label.clone(),
            destructive: request.destructive,
            icon: request.icon,
            show_cancel: request.shows_cancel(),
        }
    }
}

/// 标准消息框入口。
pub struct Messages;

impl Messages {
    /// 用 gpui-kit AlertDialog 呈现标准消息框；返回 DialogId。
    pub fn present_alert(
        window: &mut Window,
        cx: &mut App,
        spec: AlertSpec,
        on_ok: impl Fn(&mut Window, &mut App) + 'static,
        on_cancel: impl Fn(&mut Window, &mut App) + 'static,
    ) -> DialogId {
        let on_ok: AlertCallback = Rc::new(on_ok);
        let on_cancel: AlertCallback = Rc::new(on_cancel);
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let mut alert = alert
                .title(spec.title.clone())
                .description(spec.description.clone());
            if let Some(label) = &spec.ok_label {
                alert = alert.ok_text(label.clone());
            } else {
                alert = alert.ok_text("OK");
            }
            if spec.destructive {
                alert = alert.ok_variant(ButtonVariant::Danger);
            }
            if let Some(label) = &spec.cancel_label {
                alert = alert.confirm().cancel_text(label.clone());
            } else if spec.show_cancel {
                alert = alert.confirm();
            } else {
                alert = alert.show_cancel(false);
            }
            if spec.icon != DialogIcon::None {
                let color = match spec.icon {
                    DialogIcon::Info => cx.theme().info,
                    DialogIcon::Warning => cx.theme().warning,
                    DialogIcon::Error => cx.theme().danger,
                    DialogIcon::None => cx.theme().foreground,
                };
                alert = alert.icon(Icon::new(IconName::CircleAlert).text_color(color));
            }
            let ok_callback = Rc::clone(&on_ok);
            let cancel_callback = Rc::clone(&on_cancel);
            alert
                .on_ok(move |_, window, cx| {
                    ok_callback(window, cx);
                    true
                })
                .on_cancel(move |_, window, cx| {
                    cancel_callback(window, cx);
                    true
                })
        })
    }

    /// 标准确认框（经 `DialogWrapper` 模型 + `DialogWrapperPeer` 宿主）。
    pub fn confirm(
        window: &mut Window,
        cx: &mut App,
        title: impl Into<String>,
        message: impl Into<String>,
        ok_label: impl Into<String>,
        cancel_label: impl Into<String>,
        on_result: impl FnOnce(DialogResult, &mut Window, &mut App) + 'static,
    ) -> DialogId {
        let wrapper = DialogWrapper::new(title, DialogPanel::new())
            .with_description(message)
            .with_ok_text(ok_label)
            .with_cancel_text(cancel_label);
        DialogWrapperPeer::show(window, cx, wrapper, on_result)
    }
}
