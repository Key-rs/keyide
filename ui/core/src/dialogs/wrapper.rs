//! 对话框生命周期与宿主（UIF-2）：`DialogWrapper` / `DialogWrapperPeer` / `DialogResult`。

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::{App, ParentElement as _, Styled as _, Window, div, px};

use keyide_platform::ui::dialog::{Modality, ValidationInfo};

use super::panel::DialogPanel;

/// 对话框结果（确定/取消）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogResult {
    Ok,
    Cancel,
}

impl DialogResult {
    pub fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }
}

/// 默认按钮（Enter 触发目标；对应 `DialogWrapper.getDefaultButton`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DefaultButton {
    #[default]
    Ok,
    Cancel,
    None,
}

/// 对话框首选尺寸（逻辑像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DialogWrapperSize {
    pub width: f32,
    pub height: f32,
}

impl DialogWrapperSize {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }
}

/// 对话框包装器模型（对应 IntelliJ `DialogWrapper`）：生命周期、校验、OK/Cancel、错误文本、
/// 默认按钮/Enter、Esc 开关、帮助主题、尺寸与焦点归还。
pub struct DialogWrapper {
    title: String,
    description: Option<String>,
    panel: DialogPanel,
    ok_text: String,
    cancel_text: String,
    modality: Modality,
    error_text: Option<String>,
    help_topic: Option<String>,
    initialized: bool,
    disposed: bool,
    result: Option<DialogResult>,
    default_button: DefaultButton,
    escape_closes: bool,
    help_enabled: bool,
    size: Option<DialogWrapperSize>,
    focused_component: Option<String>,
}

impl DialogWrapper {
    pub fn new(title: impl Into<String>, panel: DialogPanel) -> Self {
        let focused_component = panel.preferred_focus().map(str::to_string);
        Self {
            title: title.into(),
            description: None,
            help_topic: panel.help_topic().map(str::to_string),
            panel,
            ok_text: "OK".to_string(),
            cancel_text: "Cancel".to_string(),
            modality: Modality::Modal,
            error_text: None,
            initialized: false,
            disposed: false,
            result: None,
            default_button: DefaultButton::Ok,
            escape_closes: true,
            help_enabled: true,
            size: None,
            focused_component,
        }
    }

    pub fn with_default_button(mut self, default_button: DefaultButton) -> Self {
        self.default_button = default_button;
        self
    }

    pub fn with_escape_closes(mut self, escape_closes: bool) -> Self {
        self.escape_closes = escape_closes;
        self
    }

    pub fn with_help_enabled(mut self, help_enabled: bool) -> Self {
        self.help_enabled = help_enabled;
        self
    }

    pub fn with_size(mut self, width: f32, height: f32) -> Self {
        self.size = Some(DialogWrapperSize::new(width, height));
        self
    }

    pub fn with_focus(mut self, component_id: impl Into<String>) -> Self {
        self.focused_component = Some(component_id.into());
        self
    }

    pub fn default_button(&self) -> DefaultButton {
        self.default_button
    }

    pub fn escape_closes(&self) -> bool {
        self.escape_closes
    }

    pub fn help_enabled(&self) -> bool {
        self.help_enabled
    }

    pub fn size(&self) -> Option<DialogWrapperSize> {
        self.size
    }

    pub fn focused_component(&self) -> Option<&str> {
        self.focused_component.as_deref()
    }

    /// Enter 键处理：按默认按钮触发 OK/Cancel；`DefaultButton::None` 无动作。
    pub fn handle_enter(&mut self) -> Option<Result<DialogResult, ValidationInfo>> {
        match self.default_button {
            DefaultButton::Ok => Some(self.do_ok_action()),
            DefaultButton::Cancel => Some(Ok(self.do_cancel_action())),
            DefaultButton::None => None,
        }
    }

    /// Esc 键处理：`escape_closes=false` 时不关闭；已处置返回既有结果。
    pub fn handle_escape(&mut self) -> Option<DialogResult> {
        if self.disposed {
            return self.result;
        }
        if !self.escape_closes {
            return None;
        }
        Some(self.do_cancel_action())
    }

    /// 帮助按钮：返回帮助主题（未启用/无主题返回 `None`）。
    pub fn do_help(&self) -> Option<&str> {
        if self.help_enabled {
            self.help_topic.as_deref()
        } else {
            None
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_ok_text(mut self, text: impl Into<String>) -> Self {
        self.ok_text = text.into();
        self
    }

    pub fn with_cancel_text(mut self, text: impl Into<String>) -> Self {
        self.cancel_text = text.into();
        self
    }

    pub fn with_modality(mut self, modality: Modality) -> Self {
        self.modality = modality;
        self
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    pub fn panel(&self) -> &DialogPanel {
        &self.panel
    }

    pub fn modality(&self) -> Modality {
        self.modality
    }

    pub fn help_topic(&self) -> Option<&str> {
        self.help_topic.as_deref()
    }

    pub fn error_text(&self) -> Option<&str> {
        self.error_text.as_deref()
    }

    pub fn result(&self) -> Option<DialogResult> {
        self.result
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    pub fn init(&mut self) {
        if !self.initialized {
            self.initialized = true;
            self.error_text = None;
            if self.focused_component.is_none() {
                self.focused_component = self.panel.preferred_focus().map(str::to_string);
            }
        }
    }

    pub fn do_validate(&mut self) -> Result<(), ValidationInfo> {
        match self.panel.validate_input() {
            Some(error) => {
                self.error_text = Some(error.message.clone());
                Err(error)
            }
            None => {
                self.error_text = None;
                Ok(())
            }
        }
    }

    pub fn do_ok_action(&mut self) -> Result<DialogResult, ValidationInfo> {
        if self.disposed {
            return Ok(DialogResult::Cancel);
        }
        self.do_validate()?;
        if let Err(error) = self.panel.apply() {
            self.error_text = Some(error.message.clone());
            return Err(error);
        }
        self.error_text = None;
        self.result = Some(DialogResult::Ok);
        self.disposed = true;
        Ok(DialogResult::Ok)
    }

    pub fn do_cancel_action(&mut self) -> DialogResult {
        if self.disposed {
            return self.result.unwrap_or(DialogResult::Cancel);
        }
        self.result = Some(DialogResult::Cancel);
        self.disposed = true;
        DialogResult::Cancel
    }

    pub fn reset(&mut self) {
        self.error_text = None;
        self.panel.reset();
    }

    pub fn is_modified(&self) -> bool {
        self.panel.is_modified()
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

type DialogResultHandler = Box<dyn FnOnce(DialogResult, &mut Window, &mut App)>;

/// gpui-kit 宿主实现（对应 `DialogWrapperPeer`）：用 AlertDialog 呈现模型与校验结果。
pub struct DialogWrapperPeer;

impl DialogWrapperPeer {
    pub fn show(
        window: &mut Window,
        cx: &mut App,
        wrapper: DialogWrapper,
        on_result: impl FnOnce(DialogResult, &mut Window, &mut App) + 'static,
    ) -> DialogId {
        let wrapper = Rc::new(RefCell::new(wrapper));
        wrapper.borrow_mut().init();
        let title = wrapper.borrow().title.clone();
        let description = wrapper.borrow().description.clone();
        let ok_text = wrapper.borrow().ok_text.clone();
        let cancel_text = wrapper.borrow().cancel_text.clone();
        let has_content = wrapper.borrow().panel.has_content();
        let handler: Rc<RefCell<Option<DialogResultHandler>>> =
            Rc::new(RefCell::new(Some(Box::new(on_result))));

        let ok_wrapper = Rc::clone(&wrapper);
        let cancel_wrapper = Rc::clone(&wrapper);
        let content_wrapper = Rc::clone(&wrapper);
        let ok_handler = Rc::clone(&handler);
        let cancel_handler = Rc::clone(&handler);

        window.open_alert_dialog(cx, move |alert, _, _| {
            let mut alert = alert
                .title(title.clone())
                .ok_text(ok_text.clone())
                .cancel_text(cancel_text.clone())
                .show_cancel(true)
                .confirm();
            if let Some(description) = &description {
                alert = alert.description(description.clone());
            }
            if has_content {
                let content_wrapper = Rc::clone(&content_wrapper);
                alert = alert.content(move |content, _, _| {
                    let wrapper = content_wrapper.borrow();
                    let mut body = div().flex().flex_col().gap_2().w_full();
                    if let Some(error) = &wrapper.error_text {
                        body = body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gpui_kit::Hsla::from(gpui_kit::Rgba {
                                    r: 0.95,
                                    g: 0.40,
                                    b: 0.40,
                                    a: 1.0,
                                }))
                                .child(error.clone()),
                        );
                    }
                    if let Some(rendered) = wrapper.panel.render_content() {
                        body = body.child(rendered);
                    }
                    content.child(body)
                });
            }
            alert
                .on_ok({
                    let ok_wrapper = Rc::clone(&ok_wrapper);
                    let ok_handler = Rc::clone(&ok_handler);
                    move |_, window, cx| {
                        let result = ok_wrapper.borrow_mut().do_ok_action();
                        match result {
                            Ok(result) => {
                                if let Some(handler) = ok_handler.borrow_mut().take() {
                                    handler(result, window, cx);
                                }
                                true
                            }
                            Err(_) => {
                                cx.refresh_windows();
                                false
                            }
                        }
                    }
                })
                .on_cancel({
                    let cancel_wrapper = Rc::clone(&cancel_wrapper);
                    let cancel_handler = Rc::clone(&cancel_handler);
                    move |_, window, cx| {
                        let result = cancel_wrapper.borrow_mut().do_cancel_action();
                        if let Some(handler) = cancel_handler.borrow_mut().take() {
                            handler(result, window, cx);
                        }
                        true
                    }
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::forms::ValidationInfo;
    use std::cell::Cell;

    #[test]
    fn wrapper_validates_applies_and_disposes() {
        let applied = Rc::new(Cell::new(false));
        let applied_clone = Rc::clone(&applied);
        let panel = DialogPanel::new()
            .with_apply(move || applied_clone.set(true))
            .with_is_modified(|| true);
        let mut wrapper = DialogWrapper::new("测试对话框", panel)
            .with_ok_text("确定")
            .with_cancel_text("取消")
            .with_modality(Modality::Modal);
        wrapper.init();
        assert_eq!(wrapper.title(), "测试对话框");
        assert!(wrapper.is_modified());
        assert_eq!(wrapper.do_ok_action(), Ok(DialogResult::Ok));
        assert!(applied.get());
        assert!(wrapper.is_disposed());
        assert_eq!(wrapper.result(), Some(DialogResult::Ok));
    }

    #[test]
    fn wrapper_reports_validation_error_and_cancel() {
        let mut panel = DialogPanel::new();
        panel.register_validator(|| Some(ValidationInfo::new("名称不能为空")));
        let mut wrapper = DialogWrapper::new("校验", panel);
        let error = wrapper.do_ok_action().expect_err("校验失败");
        assert_eq!(error.message, "名称不能为空");
        assert_eq!(wrapper.error_text(), Some("名称不能为空"));
        assert!(!wrapper.is_disposed());
        assert_eq!(wrapper.do_cancel_action(), DialogResult::Cancel);
        assert!(wrapper.is_disposed());
        assert_eq!(wrapper.result(), Some(DialogResult::Cancel));
    }

    #[test]
    fn wrapper_default_button_enter_escape_help_size_and_focus_lifecycle() {
        let mut panel = DialogPanel::new()
            .with_preferred_focus("name-field")
            .with_help_topic("dialog.help");
        panel.register_validator(|| None);
        let mut wrapper = DialogWrapper::new("高级对话框", panel)
            .with_default_button(DefaultButton::Ok)
            .with_size(480.0, 320.0)
            .with_focus("first-field");
        wrapper.init();
        assert_eq!(wrapper.default_button(), DefaultButton::Ok);
        assert_eq!(wrapper.focused_component(), Some("first-field"));
        assert_eq!(wrapper.size(), Some(DialogWrapperSize::new(480.0, 320.0)));
        assert!(wrapper.escape_closes());
        assert_eq!(wrapper.do_help(), Some("dialog.help"));

        // Enter 触发默认 OK 并处置
        assert_eq!(wrapper.handle_enter(), Some(Ok(DialogResult::Ok)));
        assert!(wrapper.is_disposed());
        assert_eq!(wrapper.handle_escape(), Some(DialogResult::Ok));
        // 已处置后再次 Enter 仍不重复触发 OK（既有契约返回 Cancel）
        assert_eq!(wrapper.handle_enter(), Some(Ok(DialogResult::Cancel)));

        // 默认按钮 Cancel
        let mut cancel_wrapper = DialogWrapper::new("取消默认", DialogPanel::new())
            .with_default_button(DefaultButton::Cancel)
            .with_escape_closes(false)
            .with_help_enabled(false);
        cancel_wrapper.init();
        assert_eq!(cancel_wrapper.handle_escape(), None);
        assert!(!cancel_wrapper.is_disposed());
        assert_eq!(cancel_wrapper.do_help(), None);
        assert_eq!(
            cancel_wrapper.handle_enter(),
            Some(Ok(DialogResult::Cancel))
        );
        assert!(cancel_wrapper.is_disposed());

        // 默认按钮 None 且 Esc 不关闭
        let mut inert = DialogWrapper::new("无默认按钮", DialogPanel::new())
            .with_default_button(DefaultButton::None)
            .with_escape_closes(false);
        inert.init();
        assert!(inert.handle_enter().is_none());
        assert!(inert.handle_escape().is_none());
        assert!(!inert.is_disposed());
        assert_eq!(inert.focused_component(), None);

        // 校验失败：Enter 返回错误，不处置，焦点保留；reset 清错误
        let mut invalid_panel = DialogPanel::new();
        invalid_panel.register_validator(|| Some(ValidationInfo::new("必填")));
        let mut invalid = DialogWrapper::new("校验", invalid_panel);
        invalid.init();
        let error = invalid.handle_enter().expect("有 Enter 动作").unwrap_err();
        assert_eq!(error.message, "必填");
        assert_eq!(invalid.error_text(), Some("必填"));
        assert!(!invalid.is_disposed());
        invalid.reset();
        assert_eq!(invalid.error_text(), None);
        assert_eq!(invalid.focused_component(), None);
        invalid.dispose();
        assert!(invalid.is_disposed());
    }
}
