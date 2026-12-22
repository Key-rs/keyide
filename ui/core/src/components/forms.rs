//! 表单/UI DSL/校验（UIF-2）：`FormBuilder` / `UiDsl` / `ComponentValidator` /
//! `DialogValidation` / `ValidationInfo`。

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px, relative,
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

/// 表单行（label/description/error/control + 启用/可见联动）。
#[derive(Clone)]
pub struct FormRow {
    pub key: String,
    pub label: String,
    pub description: Option<String>,
    pub error: Option<String>,
    pub control: FormControl,
    pub visible: bool,
    pub enabled: bool,
    pub comment_above: bool,
    pub control_width: f32,
    pub validator: Option<ComponentValidatorFn>,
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
            visible: true,
            enabled: true,
            comment_above: true,
            control_width: 360.0,
            validator: None,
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

    /// 行级 enabledIf：为 false 时控件区禁用并降低不透明度。
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// 行级 visibleIf：为 false 时整行不渲染。
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn comment_above(mut self, above: bool) -> Self {
        self.comment_above = above;
        self
    }

    pub fn control_width(mut self, width: f32) -> Self {
        self.control_width = width.max(0.0);
        self
    }

    pub fn validator(
        mut self,
        validator: impl Fn(&str) -> Option<ValidationInfo> + 'static,
    ) -> Self {
        self.validator = Some(Rc::new(validator));
        self
    }

    /// 执行行校验：返回错误文案（校验器缺省视为通过）。
    pub fn validate(&self, value: &str) -> Option<String> {
        self.validator
            .as_ref()
            .and_then(|validator| validator(value))
            .map(|info| info.message)
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        if !self.visible {
            return div().into_any_element();
        }
        let label_color = if self.enabled {
            style.text
        } else {
            style.text_muted
        };
        let mut labels = div().flex().flex_col().gap_1().flex_1().min_w_0().child(
            div()
                .id(SharedString::from(format!("form-row-label-{}", self.key)))
                .text_size(px(style.font_size))
                .text_color(label_color.hsla())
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
        let control = div()
            .id(SharedString::from(format!("form-row-control-{}", self.key)))
            .w(px(self.control_width))
            .flex_none()
            .when(!self.enabled, |this| this.opacity(0.55))
            .child((self.control)(style));
        div()
            .id(SharedString::from(format!("form-row-{}", self.key)))
            .aria_label(self.label.clone())
            .test_support()
            .flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap_6()
            .child(labels)
            .child(control)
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

/// 字段联动规则（对应 `enabledIf` / `visibleIf`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormLinkRule {
    EnabledWhenTrue(String),
    EnabledWhenFalse(String),
    VisibleWhenTrue(String),
    VisibleWhenFalse(String),
}

/// 一条联动声明：目标行 key + 条件源 key + 规则。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormLinkage {
    pub target: String,
    pub source: String,
    pub rule: FormLinkRule,
}

impl FormLinkage {
    pub fn enabled_if(target: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            source: source.into(),
            rule: FormLinkRule::EnabledWhenTrue(String::new()),
        }
    }

    pub fn visible_if(target: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            source: source.into(),
            rule: FormLinkRule::VisibleWhenTrue(String::new()),
        }
    }

    pub fn hide_if(target: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            source: source.into(),
            rule: FormLinkRule::VisibleWhenFalse(String::new()),
        }
    }

    fn source_key(&self) -> String {
        self.source.clone()
    }

    fn apply(&self, target: &mut FormRow, source_value: bool) {
        match self.rule {
            FormLinkRule::EnabledWhenTrue(_) => target.enabled = source_value,
            FormLinkRule::EnabledWhenFalse(_) => target.enabled = !source_value,
            FormLinkRule::VisibleWhenTrue(_) => target.visible = source_value,
            FormLinkRule::VisibleWhenFalse(_) => target.visible = !source_value,
        }
    }
}

/// 表单构建器（对应 `FormBuilder`）：分组 + 行级联动 + 间距。
#[derive(Clone)]
pub struct FormBuilder {
    sections: Vec<FormSection>,
    links: Vec<FormLinkage>,
    spacing: f32,
}

impl Default for FormBuilder {
    fn default() -> Self {
        Self {
            sections: Vec::new(),
            links: Vec::new(),
            spacing: 16.0,
        }
    }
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

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.0);
        self
    }

    pub fn link(mut self, link: FormLinkage) -> Self {
        self.links.push(link);
        self
    }

    pub fn links(&self) -> &[FormLinkage] {
        &self.links
    }

    /// 按源字段布尔值求值联动，返回应用后的新表单（不修改自身）。
    pub fn evaluate(&self, values: &std::collections::BTreeMap<String, bool>) -> Self {
        let mut evaluated = self.clone();
        for section in &mut evaluated.sections {
            for row in &mut section.rows {
                for link in &evaluated.links {
                    if link.target == row.key {
                        let source_value = values.get(&link.source_key()).copied().unwrap_or(false);
                        link.apply(row, source_value);
                    }
                }
            }
        }
        evaluated
    }

    /// 对已校验行收集首条错误（按 key → 文本）。
    pub fn validate_field(&self, key: &str, value: &str) -> Option<String> {
        self.sections
            .iter()
            .flat_map(|section| section.rows.iter())
            .find(|row| row.key == key)
            .and_then(|row| row.validate(value))
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let mut root = div().flex().flex_col().gap(px(self.spacing)).w_full();
        for section in &self.sections {
            root = root.child(section.render(style));
        }
        root.into_any_element()
    }
}

/// 声明式 UI DSL 节点（Rust builder 等价 `panel`/`row`/`column`/`titledSeparator`/`collapsibleRow`/`grid`）。
enum DslEntry {
    Row {
        label: String,
        comment: Option<String>,
        enabled: bool,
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
    Rows {
        columns: usize,
        children: Vec<UiDsl>,
    },
    Column {
        label: Option<String>,
        child: Box<UiDsl>,
    },
}

/// 声明式 UI DSL（对应 Kotlin UI DSL 的核心布局原语）。
pub struct UiDsl {
    title: Option<String>,
    entries: Vec<DslEntry>,
    spacing: f32,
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
            spacing: 12.0,
        }
    }

    pub fn panel(title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            entries: Vec::new(),
            spacing: 12.0,
        }
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.0);
        self
    }

    pub fn row(
        mut self,
        label: impl Into<String>,
        control: impl Fn(&UiComponentStyle) -> AnyElement + 'static,
    ) -> Self {
        self.entries.push(DslEntry::Row {
            label: label.into(),
            comment: None,
            enabled: true,
            control: Rc::new(control),
        });
        self
    }

    pub fn row_with_comment(
        mut self,
        label: impl Into<String>,
        comment: impl Into<String>,
        control: impl Fn(&UiComponentStyle) -> AnyElement + 'static,
    ) -> Self {
        self.entries.push(DslEntry::Row {
            label: label.into(),
            comment: Some(comment.into()),
            enabled: true,
            control: Rc::new(control),
        });
        self
    }

    /// 禁用行（enabledIf=false 的静态等价）；仍渲染但降低控件不透明度。
    pub fn disabled_row(
        mut self,
        label: impl Into<String>,
        control: impl Fn(&UiComponentStyle) -> AnyElement + 'static,
    ) -> Self {
        self.entries.push(DslEntry::Row {
            label: label.into(),
            comment: None,
            enabled: false,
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

    /// 列布局：可选标题 + 子 DSL 纵向堆叠。
    pub fn column(mut self, label: Option<&str>, child: UiDsl) -> Self {
        self.entries.push(DslEntry::Column {
            label: label.map(str::to_string),
            child: Box::new(child),
        });
        self
    }

    /// 多列区间（`rowsRange`/columns）：子 DSL 按 `columns` 列等宽网格排列。
    pub fn rows_range(mut self, columns: usize, children: Vec<UiDsl>) -> Self {
        self.entries.push(DslEntry::Rows {
            columns: columns.max(1),
            children,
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
        let mut content = div().flex().flex_col().gap(px(self.spacing)).w_full();
        for entry in self.entries {
            match entry {
                DslEntry::Row {
                    label,
                    comment,
                    enabled,
                    control,
                } => {
                    let row = FormRow::new("", label, move |style| control(style)).enabled(enabled);
                    let row = if let Some(comment) = comment {
                        row.description(comment)
                    } else {
                        row
                    };
                    content = content.child(row.render(style));
                }
                DslEntry::Column { label, child } => {
                    let mut column = div()
                        .id(SharedString::from(label.clone().unwrap_or_default()))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .w_full();
                    if let Some(label) = label {
                        column = column.child(
                            div()
                                .text_size(px(style.small_font_size))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(style.text.hsla())
                                .child(label),
                        );
                    }
                    content = content.child(column.child(child.render(style)));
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
                DslEntry::Rows { columns, children } => {
                    let mut grid = div().flex().flex_wrap().gap_2().w_full();
                    let width = 100.0 / columns as f32;
                    for child in children {
                        grid =
                            grid.child(div().w(relative(width / 100.0)).child(child.render(style)));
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
        assert_eq!(Rc::new(Cell::new(0)).get(), 0);
    }

    #[test]
    fn form_linkage_evaluates_enabled_and_visible_rules_without_mutating_source() {
        use std::collections::BTreeMap;
        let style = UiComponentStyle::default();
        let builder = FormBuilder::new()
            .section(
                FormSection::new("分组")
                    .row(FormRow::new("proxy", "代理", |_| {
                        div().into_any_element()
                    }))
                    .row(
                        FormRow::new("host", "主机", |_| div().into_any_element()).validator(
                            |value| {
                                value
                                    .trim()
                                    .is_empty()
                                    .then(|| ValidationInfo::new("主机不能为空"))
                            },
                        ),
                    )
                    .row(FormRow::new("port", "端口", |_| div().into_any_element())),
            )
            .link(FormLinkage::enabled_if("host", "proxy"))
            .link(FormLinkage::enabled_if("port", "proxy"))
            .link(FormLinkage::visible_if("port", "proxy"))
            .spacing(20.0);
        assert_eq!(builder.links().len(), 3);
        let mut values = BTreeMap::new();
        values.insert("proxy".to_string(), false);
        let off = builder.evaluate(&values);
        let rows = &off.sections()[0].rows;
        assert!(rows[0].enabled && rows[0].visible);
        assert!(!rows[1].enabled);
        assert!(!rows[2].visible);
        assert_eq!(
            off.validate_field("host", " "),
            Some("主机不能为空".to_string())
        );
        assert_eq!(off.validate_field("host", "localhost"), None);
        let _ = off.render(&style);
        // evaluate 不改变原构建器
        assert!(builder.sections()[0].rows[1].enabled);
        assert!(builder.sections()[0].rows[2].visible);
        values.insert("proxy".to_string(), true);
        let on = builder.evaluate(&values);
        assert!(on.sections()[0].rows[2].visible);

        let hidden = FormRow::new("h", "隐藏", |_| div().into_any_element()).visible(false);
        let _ = hidden.render(&style);
        let disabled = FormRow::new("d", "禁用", |_| div().into_any_element())
            .enabled(false)
            .comment_above(false)
            .control_width(120.0)
            .error("错误");
        assert_eq!(disabled.control_width, 120.0);
        let _ = disabled.render(&style);
    }

    #[test]
    fn ui_dsl_supports_column_comment_disabled_rows_and_rows_range() {
        let style = UiComponentStyle::default();
        let dsl = UiDsl::panel("DSL G-1")
            .spacing(8.0)
            .row_with_comment("带注释", "说明文字", |_| {
                div().child("控件").into_any_element()
            })
            .disabled_row("禁用行", |_| div().child("只读").into_any_element())
            .column(
                Some("列分组"),
                UiDsl::new().row("子项", |_| div().child("值").into_any_element()),
            )
            .rows_range(
                2,
                vec![
                    UiDsl::new().row("左", |_| div().into_any_element()),
                    UiDsl::new().row("右", |_| div().into_any_element()),
                ],
            );
        let _ = dsl.render(&style);
    }
}
