//! 对话框面板（UIF-2）：`DialogPanel` / `DialogValidation` / 子面板 / 首选焦点。

use std::rc::Rc;

use gpui_kit::AnyElement;

use crate::components::forms::{DialogValidation, ValidationInfo};

/// 对话框内容面板（对应 IntelliJ `DialogPanel`/`DialogPanel` 回调集合）。
#[derive(Clone, Default)]
pub struct DialogPanel {
    validations: DialogValidation,
    apply: Option<Rc<dyn Fn()>>,
    reset: Option<Rc<dyn Fn()>>,
    is_modified: Option<Rc<dyn Fn() -> bool>>,
    preferred_focus: Option<String>,
    subpanels: Vec<DialogPanel>,
    content: Option<Rc<dyn Fn() -> AnyElement>>,
    help_topic: Option<String>,
}

impl DialogPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_validator(
        &mut self,
        validator: impl Fn() -> Option<ValidationInfo> + 'static,
    ) -> &mut Self {
        self.validations.register_validator(validator);
        self
    }

    pub fn register_apply_validator(
        &mut self,
        validator: impl Fn() -> Option<ValidationInfo> + 'static,
    ) -> &mut Self {
        self.validations.register_apply_validator(validator);
        self
    }

    pub fn with_apply(mut self, apply: impl Fn() + 'static) -> Self {
        self.apply = Some(Rc::new(apply));
        self
    }

    pub fn with_reset(mut self, reset: impl Fn() + 'static) -> Self {
        self.reset = Some(Rc::new(reset));
        self
    }

    pub fn with_is_modified(mut self, modified: impl Fn() -> bool + 'static) -> Self {
        self.is_modified = Some(Rc::new(modified));
        self
    }

    pub fn with_preferred_focus(mut self, id: impl Into<String>) -> Self {
        self.preferred_focus = Some(id.into());
        self
    }

    pub fn with_help_topic(mut self, topic: impl Into<String>) -> Self {
        self.help_topic = Some(topic.into());
        self
    }

    pub fn with_content(mut self, content: impl Fn() -> AnyElement + 'static) -> Self {
        self.content = Some(Rc::new(content));
        self
    }

    pub fn add_subpanel(&mut self, panel: DialogPanel) -> &mut Self {
        self.subpanels.push(panel);
        self
    }

    pub fn subpanels(&self) -> &[DialogPanel] {
        &self.subpanels
    }

    pub fn validate_input(&self) -> Option<ValidationInfo> {
        self.validations
            .validate_input()
            .or_else(|| self.subpanels.iter().find_map(DialogPanel::validate_input))
    }

    pub fn validate_apply(&self) -> Option<ValidationInfo> {
        self.validations
            .validate_apply()
            .or_else(|| self.subpanels.iter().find_map(DialogPanel::validate_apply))
    }

    pub fn apply(&self) -> Result<(), ValidationInfo> {
        if let Some(error) = self.validate_apply() {
            return Err(error);
        }
        if let Some(apply) = &self.apply {
            apply();
        }
        for panel in &self.subpanels {
            panel.apply()?;
        }
        Ok(())
    }

    pub fn reset(&self) {
        if let Some(reset) = &self.reset {
            reset();
        }
        for panel in &self.subpanels {
            panel.reset();
        }
    }

    pub fn is_modified(&self) -> bool {
        self.is_modified.as_ref().is_some_and(|check| check())
            || self.subpanels.iter().any(DialogPanel::is_modified)
    }

    pub fn preferred_focus(&self) -> Option<&str> {
        self.preferred_focus.as_deref()
    }

    pub fn help_topic(&self) -> Option<&str> {
        self.help_topic.as_deref()
    }

    pub fn has_content(&self) -> bool {
        self.content.is_some()
    }

    pub fn render_content(&self) -> Option<AnyElement> {
        self.content.as_ref().map(|content| content())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn panel_validates_applies_resets_and_tracks_modified() {
        let applied = Rc::new(Cell::new(0));
        let reset = Rc::new(Cell::new(0));
        let modified = Rc::new(Cell::new(true));
        let applied_clone = Rc::clone(&applied);
        let reset_clone = Rc::clone(&reset);
        let modified_clone = Rc::clone(&modified);
        let panel = DialogPanel::new()
            .with_apply(move || applied_clone.set(applied_clone.get() + 1))
            .with_reset(move || reset_clone.set(reset_clone.get() + 1))
            .with_is_modified(move || modified_clone.get())
            .with_preferred_focus("name-field")
            .with_help_topic("dialog.help");
        assert!(panel.is_modified());
        panel.reset();
        assert_eq!(reset.get(), 1);
        panel.apply().expect("校验通过");
        assert_eq!(applied.get(), 1);
        assert_eq!(panel.preferred_focus(), Some("name-field"));
        assert_eq!(panel.help_topic(), Some("dialog.help"));
    }

    #[test]
    fn panel_validators_and_subpanels_gate_apply() {
        let applied = Rc::new(Cell::new(0));
        let applied_clone = Rc::clone(&applied);
        let mut sub = DialogPanel::new().with_apply(move || {
            applied_clone.set(applied_clone.get() + 1);
        });
        sub.register_apply_validator(|| Some(ValidationInfo::new("子面板错误")));
        let mut panel = DialogPanel::new();
        panel.add_subpanel(sub);
        let error = panel.apply().expect_err("子面板校验失败");
        assert_eq!(error.message, "子面板错误");
        assert_eq!(applied.get(), 0);

        let mut panel = DialogPanel::new();
        panel.register_validator(|| Some(ValidationInfo::new("输入错误")));
        assert_eq!(
            panel.validate_input().map(|info| info.message),
            Some("输入错误".to_string())
        );
    }
}
