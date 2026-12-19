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

/// 对话框包装器模型（对应 IntelliJ `DialogWrapper`）：生命周期、校验、OK/Cancel、错误文本。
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
}

impl DialogWrapper {
    pub fn new(title: impl Into<String>, panel: DialogPanel) -> Self {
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
}
