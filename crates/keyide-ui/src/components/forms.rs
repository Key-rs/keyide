//! 表单/UI DSL/校验（UIF-2）：`FormBuilder` / `UiDsl` / `ComponentValidator` /
//! `DialogValidation` / `ValidationInfo`。

use std::rc::Rc;

use gpui_kit::{
    AnyElement, FontWeight, IntoElement, ParentElement as _, Styled as _, div, px, relative,
};

use super::{UiComponentStyle, UiPanel};

pub use keyide_platform::ui::dialog::ValidationInfo;

type ComponentValidatorFn = Rc<dyn Fn(&str) -> Option<ValidationInfo>>;

/// 单组件校验器（对应 `ComponentValidator`）。
pub struct ComponentValidator {
    text: String,
    validator: Option<ComponentValidatorFn>,
    error: Option<ValidationInfo>,
}

impl Default for ComponentValidator {
    fn default() -> Self {
        Self::new()
    }
}

impl ComponentValidator {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            validator: None,
            error: None,
        }
    }

    pub fn with_validator(
        mut self,
        validator: impl Fn(&str) -> Option<ValidationInfo> + 'static,
    ) -> Self {
        self.validator = Some(Rc::new(validator));
        self
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn validate(&mut self) -> Option<ValidationInfo> {
        let result = self
            .validator
            .as_ref()
            .and_then(|validator| validator(&self.text));
        self.error = result.clone();
        result
    }

    pub fn error(&self) -> Option<&ValidationInfo> {
        self.error.as_ref()
    }

    pub fn clear_error(&mut self) {
        self.error = None;
    }
}

/// 对话框/面板校验集合（对应 `DialogValidation` / `DialogPanel` 校验回调）。
#[derive(Clone, Default)]
pub struct DialogValidation {
    input_validators: Vec<Rc<dyn Fn() -> Option<ValidationInfo>>>,
    apply_validators: Vec<Rc<dyn Fn() -> Option<ValidationInfo>>>,
}

impl DialogValidation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_validator(
        &mut self,
        validator: impl Fn() -> Option<ValidationInfo> + 'static,
    ) -> &mut Self {
        self.input_validators.push(Rc::new(validator));
        self
    }

    pub fn register_apply_validator(
        &mut self,
        validator: impl Fn() -> Option<ValidationInfo> + 'static,
    ) -> &mut Self {
        self.apply_validators.push(Rc::new(validator));
        self
    }

    pub fn validate_input(&self) -> Option<ValidationInfo> {
        self.input_validators
            .iter()
            .find_map(|validator| validator())
    }

    pub fn validate_apply(&self) -> Option<ValidationInfo> {
        self.input_validators
            .iter()
            .chain(self.apply_validators.iter())
            .find_map(|validator| validator())
    }

    pub fn is_valid_input(&self) -> bool {
        self.validate_input().is_none()
    }

    pub fn is_valid_apply(&self) -> bool {
        self.validate_apply().is_none()
    }
}

/// 表单控件构建闭包（按当前样式渲染控件）。
pub type FormControl = Rc<dyn Fn(&UiComponentStyle) -> AnyElement>;

/// 表单行（label/description/error/control）。
#[derive(Clone)]
pub struct FormRow {
    pub key: String,
    pub label: String,
    pub description: Option<String>,
    pub error: Option<String>,
    pub control: FormControl,
}

impl FormRow {
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        control: impl Fn(&UiComponentStyle) -> AnyElement + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            description: None,
            error: None,
            control: Rc::new(control),
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let mut labels = div().flex().flex_col().gap_1().flex_1().min_w_0().child(
            div()
                .text_size(px(13.0))
                .text_color(style.text.hsla())
                .child(self.label.clone()),
        );
        if let Some(description) = &self.description {
            labels = labels.child(
                div()
                    .text_size(px(style.small_font_size))
                    .line_height(relative(1.45))
                    .text_color(style.text_muted.hsla())
                    .child(description.clone()),
            );
        }
        if let Some(error) = &self.error {
            labels = labels.child(
                div()
                    .text_size(px(style.small_font_size))
                    .text_color(style.error.hsla())
                    .child(error.clone()),
            );
        }
        div()
            .flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap_6()
            .child(labels)
            .child(div().w(px(360.0)).flex_none().child((self.control)(style)))
            .into_any_element()
    }
}

/// 表单分组（标题/说明/行/页脚）。
#[derive(Clone)]
pub struct FormSection {
    pub title: String,
    pub description: Option<String>,
    pub paragraphs: Vec<String>,
    pub rows: Vec<FormRow>,
    pub footer: Option<String>,
}

impl FormSection {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            paragraphs: Vec::new(),
            rows: Vec::new(),
            footer: None,
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn paragraph(mut self, text: impl Into<String>) -> Self {
        self.paragraphs.push(text.into());
        self
    }

    pub fn row(mut self, row: FormRow) -> Self {
        self.rows.push(row);
        self
    }

    pub fn footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let mut panel = UiPanel::new(style.clone()).title(self.title.clone());
        if let Some(description) = &self.description {
            panel = panel.description(description.clone());
        }
        for paragraph in &self.paragraphs {
            panel = panel.child(
                div()
                    .text_size(px(style.small_font_size))
                    .line_height(relative(1.55))
                    .text_color(style.text_muted.hsla())
                    .child(paragraph.clone()),
            );
        }
        for row in &self.rows {
            panel = panel.child(row.render(style));
        }
        if let Some(footer) = &self.footer {
            panel = panel.footer(footer.clone());
        }
        panel.render()
    }
}

/// 表单构建器（对应 `FormBuilder`）。
#[derive(Clone, Default)]
pub struct FormBuilder {
    sections: Vec<FormSection>,
}

impl FormBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn section(mut self, section: FormSection) -> Self {
        self.sections.push(section);
        self
    }

    pub fn sections(&self) -> &[FormSection] {
        &self.sections
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let mut root = div().flex().flex_col().gap_4().w_full();
        for section in &self.sections {
            root = root.child(section.render(style));
        }
        root.into_any_element()
    }
}

/// 声明式 UI DSL 节点（Rust builder 等价 `panel`/`row`/`titledSeparator`/`collapsibleRow`/`grid`）。
enum DslEntry {
    Row {
        label: String,
        control: FormControl,
    },
    TitledSeparator(String),
    Collapsible {
        label: String,
        expanded: bool,
        child: Box<UiDsl>,
    },
    Grid {
        columns: usize,
        children: Vec<AnyElement>,
    },
}

/// 声明式 UI DSL（对应 Kotlin UI DSL 的核心布局原语）。
pub struct UiDsl {
    title: Option<String>,
    entries: Vec<DslEntry>,
}

impl Default for UiDsl {
    fn default() -> Self {
        Self::new()
    }
}

impl UiDsl {
    pub fn new() -> Self {
        Self {
            title: None,
            entries: Vec::new(),
        }
    }

    pub fn panel(title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            entries: Vec::new(),
        }
    }

    pub fn row(
        mut self,
        label: impl Into<String>,
        control: impl Fn(&UiComponentStyle) -> AnyElement + 'static,
    ) -> Self {
        self.entries.push(DslEntry::Row {
            label: label.into(),
            control: Rc::new(control),
        });
        self
    }

    pub fn titled_separator(mut self, label: impl Into<String>) -> Self {
        self.entries.push(DslEntry::TitledSeparator(label.into()));
        self
    }

    pub fn collapsible_row(
        mut self,
        label: impl Into<String>,
        expanded: bool,
        child: UiDsl,
    ) -> Self {
        self.entries.push(DslEntry::Collapsible {
            label: label.into(),
            expanded,
            child: Box::new(child),
        });
        self
    }

    pub fn grid(mut self, columns: usize, children: Vec<AnyElement>) -> Self {
        self.entries.push(DslEntry::Grid {
            columns: columns.max(1),
            children,
        });
        self
    }

    pub fn cell(mut self, cell: impl IntoElement) -> Self {
        let existing = self
            .entries
            .iter()
            .position(|entry| matches!(entry, DslEntry::Grid { .. }));
        if let Some(index) = existing
            && let DslEntry::Grid { children, .. } = &mut self.entries[index]
        {
            children.push(cell.into_any_element());
        } else {
            self.entries.push(DslEntry::Grid {
                columns: 1,
                children: vec![cell.into_any_element()],
            });
        }
        self
    }

    pub fn render(self, style: &UiComponentStyle) -> AnyElement {
        let mut content = div().flex().flex_col().gap_3().w_full();
        for entry in self.entries {
            match entry {
                DslEntry::Row { label, control } => {
                    content = content
                        .child(FormRow::new("", label, move |style| control(style)).render(style));
                }
                DslEntry::TitledSeparator(label) => {
                    content = content.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(style.small_font_size))
                            .text_color(style.text_muted.hsla())
                            .child(label)
                            .child(div().flex_1().h(px(1.0)).bg(style.border.hsla())),
                    );
                }
                DslEntry::Collapsible {
                    label,
                    expanded,
                    child,
                } => {
                    let mut section = div().flex().flex_col().gap_2().w_full().child(
                        div()
                            .text_size(px(style.small_font_size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(style.text.hsla())
                            .child(label),
                    );
                    if expanded {
                        section = section.child(child.render(style));
                    }
                    content = content.child(section);
                }
                DslEntry::Grid { columns, children } => {
                    let mut grid = div().flex().flex_wrap().gap_2().w_full();
                    let width = 100.0 / columns as f32;
                    for child in children {
                        grid = grid.child(div().w(relative(width / 100.0)).child(child));
                    }
                    content = content.child(grid);
                }
            }
        }
        match self.title {
            Some(title) => UiPanel::new(style.clone())
                .title(title)
                .child(content)
                .render(),
            None => content.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn component_validator_tracks_text_and_error() {
        let mut validator = ComponentValidator::new().with_validator(|text| {
            if text.trim().is_empty() {
                Some(ValidationInfo::new("不能为空"))
            } else {
                None
            }
        });
        assert!(validator.validate().is_some());
        assert!(validator.error().is_some());
        validator.set_text("abc");
        assert!(validator.validate().is_none());
        assert!(validator.error().is_none());
    }

    #[test]
    fn dialog_validation_runs_input_and_apply_validators() {
        let mut validation = DialogValidation::new();
        validation.register_validator(|| None);
        validation.register_apply_validator(|| Some(ValidationInfo::new("应用失败")));
        assert!(validation.is_valid_input());
        assert!(!validation.is_valid_apply());
        assert_eq!(
            validation.validate_apply().map(|info| info.message),
            Some("应用失败".to_string())
        );
    }

    #[test]
    fn form_builder_and_dsl_render_without_panicking() {
        let style = UiComponentStyle::default();
        let section = FormSection::new("分组")
            .description("说明")
            .row(FormRow::new("key", "标签", |_| {
                div().child("控件").into_any_element()
            }))
            .footer("页脚");
        let form = FormBuilder::new().section(section);
        assert_eq!(form.sections().len(), 1);
        let _ = form.render(&style);

        let dsl = UiDsl::panel("DSL")
            .row("行", |_| div().child("值").into_any_element())
            .titled_separator("分隔")
            .collapsible_row(
                "折叠",
                true,
                UiDsl::new().row("子行", |_| div().into_any_element()),
            )
            .grid(2, vec![div().into_any_element()])
            .cell(div().child("格"));
        let _ = dsl.render(&style);
        let _ = Rc::new(Cell::new(0));
    }
}
