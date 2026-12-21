//! 声明式设置表单 + 草稿生命周期（新页面公共框架）。
//!
//! - `FormPageSpec` 声明字段 raw key（`RawKeySet`）、行/控件几何、启用/可见条件与自定义槽位；
//! - `FormState` 维护 draft/baseline、输入框文本、校验、稀疏 Apply 更新、mark_saved 与 reset；
//! - `FormPageModule` 实现 `SettingsPageModule`，把表单接入统一页面注册表；
//! - 渲染统一走 `widgets` 组件层（不要求页面手写 hsla/label_box/menu/dialog 样板）。
//!
//! 纯模型（`FormState`/`Cond`/`RawKeySet`）不依赖 gpui，可直接单元测试；真实持久化仍走
//! `SettingsService` 事务与 schema 校验。

// 框架 API 供后续新页面使用；当前示范页只覆盖其中一部分。
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::design::Settings;
use keyide_ui::kit::component::input::{InputEvent, InputState};
use keyide_ui::kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Subscription, TestSupportExt as _, WeakEntity,
    Window, div, px,
};

use super::IdeaSettingsPages;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets;

/// 页面元素 id 前缀：`editor.reader-mode` → `settings-editor-reader-mode-*`。
pub(super) fn page_slug(page_id: &str) -> String {
    page_id.replace('.', "-")
}

pub(super) fn elem_id(page_id: &str, suffix: &str) -> String {
    format!("settings-{}-{suffix}", page_slug(page_id))
}

/// 条件下拉/复选框等控件的启用/可见表达式。
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Cond {
    BoolIs { field: &'static str, value: bool },
    ValueEq { field: &'static str, value: Value },
    All(Vec<Cond>),
}

impl Cond {
    pub(super) fn bool_is(field: &'static str, value: bool) -> Self {
        Self::BoolIs { field, value }
    }

    pub(super) fn value_eq(field: &'static str, value: Value) -> Self {
        Self::ValueEq { field, value }
    }

    pub(super) fn and(self, other: Self) -> Self {
        match self {
            Self::All(mut conditions) => {
                conditions.push(other);
                Self::All(conditions)
            }
            first => Self::All(vec![first, other]),
        }
    }

    pub(super) fn eval(&self, values: &BTreeMap<String, Value>) -> bool {
        match self {
            Self::BoolIs { field, value } => {
                values.get(*field).and_then(Value::as_bool) == Some(*value)
            }
            Self::ValueEq { field, value } => values.get(*field) == Some(value),
            Self::All(conditions) => conditions.iter().all(|cond| cond.eval(values)),
        }
    }
}

/// 下拉菜单选项：`key` 用于元素 id，`label` 用于显示，`value` 为真实持久化值。
#[derive(Clone)]
pub(super) struct ChoiceOption {
    pub key: String,
    pub label: String,
    pub value: Value,
}

impl ChoiceOption {
    pub(super) fn new(key: impl Into<String>, label: impl Into<String>, value: Value) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value,
        }
    }

    pub(super) fn string(key: &str, label: &str, value: &str) -> Self {
        Self::new(key, label, Value::String(value.to_string()))
    }
}

#[derive(Clone)]
pub(super) enum ControlKind {
    Combo {
        options: Vec<ChoiceOption>,
    },
    IntInput {
        min: i64,
        max: i64,
        step: i64,
        unit: Option<&'static str>,
    },
    TextInput {
        placeholder: Option<&'static str>,
    },
}

impl ControlKind {
    fn input_kind(&self) -> Option<InputKind> {
        match self {
            Self::Combo { .. } => None,
            Self::IntInput { min, max, step, .. } => Some(InputKind::Int {
                min: *min,
                max: *max,
                step: *step,
            }),
            Self::TextInput { .. } => Some(InputKind::Text),
        }
    }
}

#[derive(Clone)]
pub(super) struct ControlSpec {
    pub field: &'static str,
    pub kind: ControlKind,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub enabled_if: Option<Cond>,
    pub visible_if: Option<Cond>,
}

impl ControlSpec {
    pub(super) fn combo(
        field: &'static str,
        options: Vec<ChoiceOption>,
        x: f32,
        y: f32,
        width: f32,
    ) -> Self {
        Self {
            field,
            kind: ControlKind::Combo { options },
            x,
            y,
            width,
            enabled_if: None,
            visible_if: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn int_input(
        field: &'static str,
        min: i64,
        max: i64,
        step: i64,
        unit: Option<&'static str>,
        x: f32,
        y: f32,
        width: f32,
    ) -> Self {
        Self {
            field,
            kind: ControlKind::IntInput {
                min,
                max,
                step,
                unit,
            },
            x,
            y,
            width,
            enabled_if: None,
            visible_if: None,
        }
    }

    pub(super) fn text_input(
        field: &'static str,
        placeholder: Option<&'static str>,
        x: f32,
        y: f32,
        width: f32,
    ) -> Self {
        Self {
            field,
            kind: ControlKind::TextInput { placeholder },
            x,
            y,
            width,
            enabled_if: None,
            visible_if: None,
        }
    }

    pub(super) fn enabled_if(mut self, cond: Cond) -> Self {
        self.enabled_if = Some(cond);
        self
    }

    pub(super) fn visible_if(mut self, cond: Cond) -> Self {
        self.visible_if = Some(cond);
        self
    }
}

#[derive(Clone)]
pub(super) struct LabelSpec {
    pub text: &'static str,
    pub x: f32,
    pub y: f32,
}

pub(super) type CustomRenderer =
    Rc<dyn Fn(&FormView, &Settings, &mut Context<IdeaSettingsPages>) -> AnyElement>;

#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
pub(super) enum RowKind {
    Checkbox {
        field: &'static str,
        label: &'static str,
    },
    Radio {
        id: &'static str,
        field: &'static str,
        value: bool,
        label: &'static str,
    },
    Control {
        label: Option<LabelSpec>,
        control: ControlSpec,
    },
    GroupTitle {
        id: &'static str,
        text: &'static str,
    },
    Comment {
        id: &'static str,
        text: &'static str,
        width: f32,
        height: f32,
    },
    Custom {
        id: &'static str,
        width: f32,
        height: f32,
        render: CustomRenderer,
    },
}

/// 一行声明：`x/y` 为复选框/单选槽位（或标题/注释/自定义槽位）位置。
#[derive(Clone)]
pub(super) struct FormRow {
    pub kind: RowKind,
    pub x: f32,
    pub y: f32,
    pub right_comment: Option<(&'static str, f32)>,
    pub trailing: Option<ControlSpec>,
    pub enabled_if: Option<Cond>,
    pub visible_if: Option<Cond>,
}

impl FormRow {
    fn new(kind: RowKind, x: f32, y: f32) -> Self {
        Self {
            kind,
            x,
            y,
            right_comment: None,
            trailing: None,
            enabled_if: None,
            visible_if: None,
        }
    }

    pub(super) fn checkbox(field: &'static str, label: &'static str, x: f32, y: f32) -> Self {
        Self::new(RowKind::Checkbox { field, label }, x, y)
    }

    pub(super) fn radio(
        id: &'static str,
        field: &'static str,
        value: bool,
        label: &'static str,
        x: f32,
        y: f32,
    ) -> Self {
        Self::new(
            RowKind::Radio {
                id,
                field,
                value,
                label,
            },
            x,
            y,
        )
    }

    pub(super) fn control(control: ControlSpec) -> Self {
        let (x, y) = (control.x, control.y);
        Self::new(
            RowKind::Control {
                label: None,
                control,
            },
            x,
            y,
        )
    }

    pub(super) fn labeled_control(
        label: &'static str,
        label_x: f32,
        label_y: f32,
        control: ControlSpec,
    ) -> Self {
        let (x, y) = (control.x, control.y);
        Self::new(
            RowKind::Control {
                label: Some(LabelSpec {
                    text: label,
                    x: label_x,
                    y: label_y,
                }),
                control,
            },
            x,
            y,
        )
    }

    pub(super) fn group_title(id: &'static str, text: &'static str, x: f32, y: f32) -> Self {
        Self::new(RowKind::GroupTitle { id, text }, x, y)
    }

    pub(super) fn comment(
        id: &'static str,
        text: &'static str,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) -> Self {
        Self::new(
            RowKind::Comment {
                id,
                text,
                width,
                height,
            },
            x,
            y,
        )
    }

    pub(super) fn custom(
        id: &'static str,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        render: impl Fn(&FormView, &Settings, &mut Context<IdeaSettingsPages>) -> AnyElement + 'static,
    ) -> Self {
        Self::new(
            RowKind::Custom {
                id,
                width,
                height,
                render: Rc::new(render),
            },
            x,
            y,
        )
    }

    pub(super) fn right_comment(mut self, text: &'static str, x: f32) -> Self {
        self.right_comment = Some((text, x));
        self
    }

    pub(super) fn trailing(mut self, control: ControlSpec) -> Self {
        self.trailing = Some(control);
        self
    }

    pub(super) fn enabled_if(mut self, cond: Cond) -> Self {
        self.enabled_if = Some(cond);
        self
    }

    pub(super) fn visible_if(mut self, cond: Cond) -> Self {
        self.visible_if = Some(cond);
        self
    }
}

/// 一页声明式表单规格：页面 id、固定像素尺寸、raw 键集合与行布局。
pub(super) struct FormPageSpec {
    pub page_id: &'static str,
    pub prefix: &'static str,
    pub width: f32,
    pub height: f32,
    pub keys: RawKeySet,
    pub rows: Vec<FormRow>,
}

impl FormPageSpec {
    pub(super) fn new(
        page_id: &'static str,
        prefix: &'static str,
        width: f32,
        height: f32,
    ) -> Self {
        Self {
            page_id,
            prefix,
            width,
            height,
            keys: RawKeySet::new(prefix),
            rows: Vec::new(),
        }
    }

    pub(super) fn with_keys(mut self, keys: RawKeySet) -> Self {
        self.keys = keys;
        self
    }

    pub(super) fn row(mut self, row: FormRow) -> Self {
        self.rows.push(row);
        self
    }

    pub(super) fn rows(mut self, rows: impl IntoIterator<Item = FormRow>) -> Self {
        self.rows.extend(rows);
        self
    }

    pub(super) fn root_id(&self) -> String {
        elem_id(self.page_id, "page")
    }

    pub(super) fn element_id(&self, suffix: &str) -> String {
        elem_id(self.page_id, suffix)
    }

    fn input_controls(&self) -> Vec<(&'static str, ControlKind)> {
        let mut controls: Vec<(&'static str, ControlKind)> = Vec::new();
        let mut push = |control: &ControlSpec| {
            if control.kind.input_kind().is_some()
                && !controls.iter().any(|(field, _)| *field == control.field)
            {
                controls.push((control.field, control.kind.clone()));
            }
        };
        for row in &self.rows {
            if let RowKind::Control { control, .. } = &row.kind {
                push(control);
            }
            if let Some(trailing) = &row.trailing {
                push(trailing);
            }
        }
        controls
    }

    /// 当前可见且找到指定字段的控件（用于展开菜单）。
    fn find_control(
        &self,
        field: &str,
        values: &BTreeMap<String, Value>,
    ) -> Option<(&ControlSpec, bool, bool)> {
        for row in &self.rows {
            let row_visible = cond_eval(&row.visible_if, values);
            let row_enabled = cond_eval(&row.enabled_if, values);
            let candidates: Vec<&ControlSpec> = match &row.kind {
                RowKind::Control { control, .. } => vec![control],
                _ => Vec::new(),
            };
            for control in candidates {
                if control.field == field {
                    let visible = row_visible && cond_eval(&control.visible_if, values);
                    let enabled = row_enabled && cond_eval(&control.enabled_if, values);
                    return Some((control, visible, enabled));
                }
            }
            if let Some(trailing) = &row.trailing
                && trailing.field == field
            {
                let visible = row_visible && cond_eval(&trailing.visible_if, values);
                let enabled = row_enabled && cond_eval(&trailing.enabled_if, values);
                return Some((trailing, visible, enabled));
            }
        }
        None
    }
}

fn cond_eval(cond: &Option<Cond>, values: &BTreeMap<String, Value>) -> bool {
    cond.as_ref().is_none_or(|cond| cond.eval(values))
}

#[derive(Clone, Debug)]
enum InputKind {
    Int { min: i64, max: i64, step: i64 },
    Text,
}

impl InputKind {
    fn format(&self, value: Option<&Value>) -> String {
        match self {
            Self::Int { .. } => value
                .and_then(Value::as_i64)
                .map(|value| value.to_string())
                .unwrap_or_default(),
            Self::Text => value
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_default(),
        }
    }
}

fn parse_input_text(kind: &InputKind, text: &str) -> Result<Value, ()> {
    match kind {
        InputKind::Int { .. } => text.parse::<i64>().map(Value::from).map_err(|_| ()),
        InputKind::Text => Ok(Value::String(text.to_string())),
    }
}

/// 表单草稿状态（纯模型，无 gpui 依赖）：值、基线、输入框文本、打开的下拉菜单。
#[derive(Clone)]
pub(super) struct FormState {
    values: BTreeMap<String, Value>,
    baseline: BTreeMap<String, Value>,
    input_text: BTreeMap<String, String>,
    input_kinds: Vec<(String, InputKind)>,
    open_menu: Option<String>,
}

impl FormState {
    pub(super) fn new(spec: &FormPageSpec, loaded: BTreeMap<String, Value>) -> Self {
        let input_kinds: Vec<(String, InputKind)> = spec
            .input_controls()
            .into_iter()
            .filter_map(|(field, kind)| kind.input_kind().map(|kind| (field.to_string(), kind)))
            .collect();
        let mut input_text = BTreeMap::new();
        for (field, kind) in &input_kinds {
            input_text.insert(field.clone(), kind.format(loaded.get(field)));
        }
        Self {
            values: loaded.clone(),
            baseline: loaded,
            input_text,
            input_kinds,
            open_menu: None,
        }
    }

    fn input_kind(&self, field: &str) -> Option<&InputKind> {
        self.input_kinds
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, kind)| kind)
    }

    pub(super) fn value(&self, field: &str) -> Option<&Value> {
        self.values.get(field)
    }

    pub(super) fn effective_value(&self, field: &str) -> Option<Value> {
        if let Some(kind) = self.input_kind(field) {
            let text = self.input_text.get(field).map(String::as_str).unwrap_or("");
            return parse_input_text(kind, text).ok();
        }
        self.values.get(field).cloned()
    }

    pub(super) fn effective_values(&self) -> BTreeMap<String, Value> {
        let mut values = self.values.clone();
        for (field, kind) in &self.input_kinds {
            let text = self.input_text.get(field).map(String::as_str).unwrap_or("");
            if let Ok(parsed) = parse_input_text(kind, text) {
                values.insert(field.clone(), parsed);
            }
        }
        values
    }

    pub(super) fn is_dirty(&self) -> bool {
        for (field, kind) in &self.input_kinds {
            let text = self.input_text.get(field).map(String::as_str).unwrap_or("");
            if parse_input_text(kind, text).is_err() {
                return true;
            }
        }
        self.effective_values() != self.baseline
    }

    pub(super) fn validate(&self, spec: &FormPageSpec) -> Result<(), String> {
        for (field, kind) in &self.input_kinds {
            let text = self.input_text.get(field).map(String::as_str).unwrap_or("");
            let parsed = parse_input_text(kind, text).map_err(|_| match kind {
                InputKind::Int { .. } => "请输入数字".to_string(),
                InputKind::Text => "需要字符串".to_string(),
            })?;
            if let InputKind::Int { min, max, .. } = kind
                && let Some(value) = parsed.as_i64()
                && (value < *min || value > *max)
            {
                return Err(format!("请输入 {min} 到 {max} 的数字"));
            }
        }
        spec.keys.validate_all(&self.effective_values())
    }

    pub(super) fn build_updates(&self, spec: &FormPageSpec) -> Vec<(String, SettingScope, Value)> {
        spec.keys
            .build_updates(&self.effective_values(), &self.baseline)
    }

    pub(super) fn mark_saved(&mut self, _spec: &FormPageSpec) {
        let current = self.effective_values();
        self.values = current.clone();
        self.baseline = current;
        self.open_menu = None;
    }

    pub(super) fn reset(&mut self, spec: &FormPageSpec, loaded: BTreeMap<String, Value>) {
        self.values = loaded.clone();
        self.baseline = loaded.clone();
        for (field, kind) in &self.input_kinds {
            self.input_text
                .insert(field.clone(), kind.format(loaded.get(field)));
        }
        let _ = spec;
        self.open_menu = None;
    }

    fn toggle_bool(&mut self, field: &str) {
        let current = self
            .effective_value(field)
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        self.values.insert(field.to_string(), Value::Bool(!current));
        self.open_menu = None;
    }

    fn set_bool(&mut self, field: &str, value: bool) {
        self.values.insert(field.to_string(), Value::Bool(value));
        self.open_menu = None;
    }

    fn set_value(&mut self, field: &str, value: Value) {
        self.values.insert(field.to_string(), value);
        self.open_menu = None;
    }

    fn set_input_text(&mut self, field: &str, text: String) {
        self.input_text.insert(field.to_string(), text);
        if let Some(kind) = self.input_kind(field).cloned() {
            let current = self.input_text.get(field).cloned().unwrap_or_default();
            if let Ok(parsed) = parse_input_text(&kind, &current) {
                self.values.insert(field.to_string(), parsed);
            }
        }
    }

    fn toggle_menu(&mut self, field: &str) {
        if self.open_menu.as_deref() == Some(field) {
            self.open_menu = None;
        } else {
            self.open_menu = Some(field.to_string());
        }
    }

    fn set_open_menu(&mut self, field: Option<&str>) {
        self.open_menu = field.map(str::to_string);
    }

    fn open_menu(&self) -> Option<&str> {
        self.open_menu.as_deref()
    }

    fn display_value(&self, field: &str) -> Option<String> {
        if let Some(text) = self.input_text.get(field) {
            return Some(text.clone());
        }
        self.values.get(field).map(|value| match value {
            Value::Bool(flag) => flag.to_string(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    }
}

/// 传入自定义内容槽位的只读视图。
#[derive(Clone)]
pub(super) struct FormView {
    pub values: BTreeMap<String, Value>,
}

impl FormView {
    pub(super) fn value(&self, field: &str) -> Option<&Value> {
        self.values.get(field)
    }

    pub(super) fn bool_value(&self, field: &str) -> bool {
        self.values
            .get(field)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub(super) fn string_value(&self, field: &str) -> Option<&str> {
        self.values.get(field).and_then(Value::as_str)
    }

    pub(super) fn enabled(&self, cond: &Option<Cond>) -> bool {
        cond_eval(cond, &self.values)
    }
}

/// 把表单规格渲染为页面根元素（绝对定位 596×540 等由规格指定）。
pub(super) fn render_form_page(
    spec: &FormPageSpec,
    state: &Rc<RefCell<FormState>>,
    inputs: &BTreeMap<String, Entity<InputState>>,
    s: &Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let effective = state.borrow().effective_values();
    let weak_pages = cx.weak_entity();
    let mut elements: Vec<AnyElement> = Vec::new();

    for row in &spec.rows {
        if !cond_eval(&row.visible_if, &effective) {
            continue;
        }
        let row_enabled = cond_eval(&row.enabled_if, &effective);
        match &row.kind {
            RowKind::Checkbox { field, label } => {
                let id = spec.element_id(field);
                let checked = effective
                    .get(*field)
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let state = Rc::clone(state);
                let weak = weak_pages.clone();
                let field = *field;
                elements.push(widgets::checkbox_row(
                    id,
                    *label,
                    row.x,
                    row.y,
                    checked,
                    row_enabled,
                    s,
                    move |_: &keyide_ui::kit::ClickEvent, _, cx| {
                        state.borrow_mut().toggle_bool(field);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    },
                ));
                if let Some((text, x)) = row.right_comment {
                    elements.push(widgets::secondary_label(
                        spec.element_id(&format!("{field}-right-comment")),
                        text,
                        x,
                        row.y,
                        320.,
                        16.,
                        s,
                    ));
                }
            }
            RowKind::Radio {
                id,
                field,
                value,
                label,
            } => {
                let selected = effective
                    .get(*field)
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    == *value;
                let state = Rc::clone(state);
                let weak = weak_pages.clone();
                let field = *field;
                let value = *value;
                elements.push(widgets::radio_row(
                    spec.element_id(id),
                    *label,
                    row.x,
                    row.y,
                    selected,
                    row_enabled,
                    s,
                    move |_: &keyide_ui::kit::ClickEvent, _, cx| {
                        state.borrow_mut().set_bool(field, value);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    },
                ));
                if let Some((text, x)) = row.right_comment {
                    elements.push(widgets::secondary_label(
                        spec.element_id(&format!("{id}-right-comment")),
                        text,
                        x,
                        row.y,
                        320.,
                        16.,
                        s,
                    ));
                }
            }
            RowKind::Control { label, control } => {
                let control_enabled = row_enabled && cond_eval(&control.enabled_if, &effective);
                if let Some(label) = label {
                    let label_enabled = control_enabled;
                    elements.push(widgets::label_box(
                        spec.element_id(&format!("{}-label", control.field)),
                        label.text,
                        label.x,
                        label.y,
                        420.,
                        16.,
                        s,
                        if label_enabled {
                            s.text
                        } else {
                            s.text_disabled
                        },
                        13.,
                    ));
                }
                elements.extend(render_control(
                    spec,
                    control,
                    control_enabled,
                    &effective,
                    state,
                    inputs,
                    &weak_pages,
                    s,
                    cx,
                ));
            }
            RowKind::GroupTitle { id, text } => {
                elements.push(widgets::group_title(
                    spec.element_id(id),
                    *text,
                    row.x,
                    row.y,
                    s,
                ));
            }
            RowKind::Comment {
                id,
                text,
                width,
                height,
            } => {
                elements.push(widgets::secondary_label(
                    spec.element_id(id),
                    *text,
                    row.x,
                    row.y,
                    *width,
                    *height,
                    s,
                ));
            }
            RowKind::Custom {
                id,
                width,
                height,
                render,
            } => {
                let element = render(
                    &FormView {
                        values: effective.clone(),
                    },
                    s,
                    cx,
                );
                elements.push(
                    div()
                        .id(SharedString::from(spec.element_id(id)))
                        .test_support()
                        .absolute()
                        .left(px(row.x))
                        .top(px(row.y))
                        .w(px(*width))
                        .h(px(*height))
                        .child(element)
                        .into_any_element(),
                );
            }
        }
        if let Some(trailing) = &row.trailing {
            let enabled = row_enabled && cond_eval(&trailing.enabled_if, &effective);
            elements.extend(render_control(
                spec,
                trailing,
                enabled,
                &effective,
                state,
                inputs,
                &weak_pages,
                s,
                cx,
            ));
        }
    }

    // 展开的下拉菜单：根部遮罩 + 菜单（最后绘制，覆盖页面内容）。
    if let Some(field) = state.borrow().open_menu().map(str::to_string)
        && let Some((control, visible, enabled)) = spec.find_control(&field, &effective)
        && visible
        && enabled
        && let ControlKind::Combo { options } = &control.kind
    {
        let state_for_backdrop = Rc::clone(state);
        let weak_for_backdrop = weak_pages.clone();
        elements.push(widgets::popup_backdrop(
            spec.element_id("menu-backdrop"),
            spec.width,
            spec.height,
            move |_: &keyide_ui::kit::ClickEvent, _, cx| {
                state_for_backdrop.borrow_mut().set_open_menu(None);
                let _ = weak_for_backdrop.update(cx, |_, cx| cx.notify());
            },
        ));
        let current = effective.get(control.field);
        let items: Vec<widgets::MenuItem> = options
            .iter()
            .map(|option| widgets::MenuItem {
                id: spec.element_id(&format!("{}-option-{}", control.field, option.key)),
                label: option.label.clone(),
                selected: current == Some(&option.value),
            })
            .collect();
        let on_pick_options = options.clone();
        let state_for_pick = Rc::clone(state);
        let weak_for_pick = weak_pages.clone();
        let field_static = control.field;
        elements.push(widgets::popup_menu(
            spec.element_id(&format!("{}-menu", control.field)),
            items,
            control.x,
            control.y + widgets::CONTROL_HEIGHT + 4.,
            control.width,
            s,
            move |index: usize, _window, cx| {
                if let Some(option) = on_pick_options.get(index) {
                    state_for_pick
                        .borrow_mut()
                        .set_value(field_static, option.value.clone());
                    let _ = weak_for_pick.update(cx, |_, cx| cx.notify());
                }
            },
        ));
    }

    let mut page = div()
        .id(SharedString::from(spec.root_id()))
        .test_support()
        .relative()
        .w(px(spec.width))
        .h(px(spec.height));
    for element in elements {
        page = page.child(element);
    }
    page.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_control(
    spec: &FormPageSpec,
    control: &ControlSpec,
    enabled: bool,
    effective: &BTreeMap<String, Value>,
    state: &Rc<RefCell<FormState>>,
    inputs: &BTreeMap<String, Entity<InputState>>,
    weak_pages: &WeakEntity<IdeaSettingsPages>,
    s: &Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<AnyElement> {
    if !cond_eval(&control.visible_if, effective) {
        return Vec::new();
    }
    let id = spec.element_id(control.field);
    match &control.kind {
        ControlKind::Combo { options } => {
            let current = effective.get(control.field);
            let label = options
                .iter()
                .find(|option| Some(&option.value) == current)
                .map(|option| option.label.clone())
                .unwrap_or_default();
            let state = Rc::clone(state);
            let weak = weak_pages.clone();
            let field = control.field;
            vec![widgets::combo_at(
                id,
                label,
                None,
                control.x,
                control.y,
                control.width,
                enabled,
                s,
                move |_: &keyide_ui::kit::ClickEvent, _, cx| {
                    state.borrow_mut().toggle_menu(field);
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
            )]
        }
        ControlKind::IntInput { .. } | ControlKind::TextInput { .. } => {
            let _ = cx;
            let Some(input) = inputs.get(control.field) else {
                return Vec::new();
            };
            let mut result = vec![widgets::input_box(
                id,
                input,
                control.field,
                control.x,
                control.y,
                control.width,
                widgets::CONTROL_HEIGHT,
                enabled,
                s,
            )];
            if let ControlKind::IntInput {
                unit: Some(unit), ..
            } = &control.kind
            {
                result.push(widgets::label_box(
                    spec.element_id(&format!("{}-unit", control.field)),
                    *unit,
                    control.x + control.width + 4.,
                    control.y,
                    120.,
                    widgets::CONTROL_HEIGHT,
                    s,
                    if enabled { s.text } else { s.text_disabled },
                    13.,
                ));
            }
            result
        }
    }
}

/// 表单页面模块：注册进 `IdeaSettingsPages` 的 `modules`，生命周期由壳统一分发。
pub(super) struct FormPageModule {
    spec: FormPageSpec,
    state: Rc<RefCell<FormState>>,
    inputs: BTreeMap<String, Entity<InputState>>,
    settings: Option<SettingsService>,
    register_error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl FormPageModule {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        init: PageInitContext,
        spec: FormPageSpec,
    ) -> Self {
        let register_error = spec.keys.register(init.settings.as_ref()).err();
        let loaded = spec.keys.load_all(init.settings.as_ref());
        let state = Rc::new(RefCell::new(FormState::new(&spec, loaded)));
        let mut inputs: BTreeMap<String, Entity<InputState>> = BTreeMap::new();
        let mut subscriptions = Vec::new();
        for (field, kind) in spec.input_controls() {
            let initial = state
                .borrow()
                .input_text
                .get(field)
                .cloned()
                .unwrap_or_default();
            let placeholder = match &kind {
                ControlKind::TextInput { placeholder } => *placeholder,
                _ => None,
            };
            let input = cx.new(|cx| {
                let input = InputState::new(window, cx).default_value(SharedString::from(initial));
                match placeholder {
                    Some(text) => input.placeholder(SharedString::from(text)),
                    None => input,
                }
            });
            let state_for_input = Rc::clone(&state);
            let input_for_change = input.clone();
            subscriptions.push(
                cx.subscribe(&input, move |_this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let text = input_for_change.read(cx).value().to_string();
                        state_for_input.borrow_mut().set_input_text(field, text);
                        cx.notify();
                    }
                }),
            );
            inputs.insert(field.to_string(), input);
        }
        Self {
            spec,
            state,
            inputs,
            settings: init.settings,
            register_error,
            _subscriptions: subscriptions,
        }
    }

    fn sync_from_inputs(&self, cx: &App) {
        let mut state = self.state.borrow_mut();
        for (field, input) in &self.inputs {
            let text = input.read(cx).value().to_string();
            state.set_input_text(field, text);
        }
    }
}

impl SettingsPageModule for FormPageModule {
    fn page_id(&self) -> &'static str {
        self.spec.page_id
    }

    fn factory_key(&self) -> &'static str {
        self.spec.page_id
    }

    fn key_prefix(&self) -> &'static str {
        self.spec.prefix
    }

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.inputs.values().cloned().collect()
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.sync_from_inputs(cx);
        self.state.borrow().is_dirty()
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        self.sync_from_inputs(cx);
        self.state.borrow().validate(&self.spec)
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.sync_from_inputs(cx);
        self.state.borrow().build_updates(&self.spec)
    }

    fn mark_saved(&mut self, cx: &App) {
        self.sync_from_inputs(cx);
        self.state.borrow_mut().mark_saved(&self.spec);
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>) {
        let loaded = self.spec.keys.load_all(self.settings.as_ref());
        self.state.borrow_mut().reset(&self.spec, loaded);
        for (field, input) in &self.inputs {
            let text = self
                .state
                .borrow()
                .input_text
                .get(field)
                .cloned()
                .unwrap_or_default();
            input.update(cx, |input, cx| {
                input.set_value(SharedString::from(text), window, cx);
            });
        }
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<IdeaSettingsPages>) -> AnyElement {
        render_form_page(&self.spec, &self.state, &self.inputs, style, cx)
    }

    fn debug_value(&self, field: &str) -> Option<String> {
        self.state.borrow().display_value(field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::serde_json::json;

    fn sample_spec() -> FormPageSpec {
        let keys = RawKeySet::new("idea.settings.form-test")
            .bool("enabled", SettingScope::Project, true)
            .int("count", SettingScope::Project, 5)
            .choice("mode", SettingScope::Project, "auto", &["auto", "manual"])
            .string("label", SettingScope::Project, "alpha");
        let mut spec = FormPageSpec::new("editor.form-test", "idea.settings.form-test", 596., 540.)
            .with_keys(keys);
        spec = spec
            .row(FormRow::checkbox("enabled", "启用", 24., 0.))
            .row(FormRow::labeled_control(
                "数量:",
                24.,
                29.,
                ControlSpec::int_input("count", 1, 20, 1, Some("次"), 120., 29., 55.)
                    .enabled_if(Cond::bool_is("enabled", true)),
            ))
            .row(FormRow::control(ControlSpec::combo(
                "mode",
                vec![
                    ChoiceOption::string("auto", "自动", "auto"),
                    ChoiceOption::string("manual", "手动", "manual"),
                ],
                24.,
                64.,
                120.,
            )))
            .row(
                FormRow::labeled_control(
                    "名称:",
                    24.,
                    100.,
                    ControlSpec::text_input("label", Some("名称"), 120., 100., 160.),
                )
                .visible_if(Cond::value_eq("mode", json!("manual"))),
            );
        // 保留一个隐藏行（visible_if=false）验证可见性条件不影响草稿/持久化。
        spec
    }

    fn loaded() -> BTreeMap<String, Value> {
        BTreeMap::from([
            ("enabled".to_string(), json!(true)),
            ("count".to_string(), json!(5)),
            ("mode".to_string(), json!("auto")),
            ("label".to_string(), json!("alpha")),
        ])
    }

    #[test]
    fn draft_tracks_dirty_apply_diff_validate_mark_saved_and_reset() {
        let spec = sample_spec();
        let mut state = FormState::new(&spec, loaded());
        assert!(!state.is_dirty());
        assert!(state.validate(&spec).is_ok());
        assert!(state.build_updates(&spec).is_empty());

        // bool 切换 + 数字输入：dirty，只写变化键；输入框文本镜像参与校验/Apply。
        state.toggle_bool("enabled");
        state.set_input_text("count", "7".to_string());
        assert!(state.is_dirty());
        assert!(state.validate(&spec).is_ok());
        assert_eq!(
            state.build_updates(&spec),
            vec![
                (
                    "idea.settings.form-test.enabled".to_string(),
                    SettingScope::Project,
                    json!(false),
                ),
                (
                    "idea.settings.form-test.count".to_string(),
                    SettingScope::Project,
                    json!(7),
                ),
            ]
        );
        state.mark_saved(&spec);
        assert!(!state.is_dirty());
        assert!(state.build_updates(&spec).is_empty());
        assert_eq!(state.display_value("count").as_deref(), Some("7"));

        // 非法数字/越界/非法枚举校验阻止 Apply；草稿保留。
        state.set_input_text("count", "abc".to_string());
        assert!(state.is_dirty());
        assert_eq!(state.validate(&spec).unwrap_err(), "请输入数字");
        state.set_input_text("count", "21".to_string());
        assert_eq!(state.validate(&spec).unwrap_err(), "请输入 1 到 20 的数字");
        state.set_input_text("count", "7".to_string());
        state.set_value("mode", json!("manual"));
        state.set_input_text("label", "beta".to_string());
        assert!(state.validate(&spec).is_ok());
        assert_eq!(state.build_updates(&spec).len(), 2);

        // reset 恢复已保存基线、输入框文本、关闭菜单。
        state.mark_saved(&spec);
        state.set_input_text("count", "9".to_string());
        state.toggle_menu("mode");
        assert_eq!(state.open_menu(), Some("mode"));
        state.reset(&spec, loaded());
        assert!(!state.is_dirty());
        assert_eq!(state.display_value("count").as_deref(), Some("5"));
        assert_eq!(state.display_value("label").as_deref(), Some("alpha"));
        assert_eq!(state.open_menu(), None);

        // schema 校验：非法存储/草稿值被拒绝。
        state.set_value("mode", json!("bogus"));
        assert!(state.validate(&spec).unwrap_err().contains("无效的取值"));
    }

    #[test]
    fn conditions_and_visibility_eval() {
        let values = BTreeMap::from([
            ("enabled".to_string(), json!(true)),
            ("mode".to_string(), json!("auto")),
        ]);
        let cond = Cond::bool_is("enabled", true).and(Cond::value_eq("mode", json!("auto")));
        assert!(cond.eval(&values));
        assert!(!Cond::bool_is("enabled", false).eval(&values));
        assert!(!cond_eval(
            &Some(Cond::value_eq("mode", json!("manual"))),
            &values
        ));
        assert!(cond_eval(&None, &values));
        let spec_sample = sample_spec();
        assert!(spec_sample.rows.iter().all(|row| match &row.kind {
            RowKind::Checkbox { field, .. } => *field == "enabled",
            RowKind::Control { control, .. } => {
                ["count", "mode", "label"].contains(&control.field)
            }
            _ => false,
        }));
        assert!(
            spec_sample.rows[3].visible_if.is_some(),
            "隐藏行应保留 visible_if 条件"
        );
    }
}
