//! 表单/设置页扩展控件（G-1）：`UiSpinner` / `UiSlider` / `UiSegmentedButton` /
//! `UiCollapsibleRow` / `UiDetailsComponent` / `UiPathField` / `UiColorField` /
//! `UiKeymapRecorder`。
//!
//! 所有控件只消费 [`UiComponentStyle`] 令牌与 [`UiState`] 状态矩阵，不硬编码颜色；
//! 交互回调由宿主注入，几何与状态可在无头测试中断言。

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px, relative,
};

use super::{UiButton, UiClickHandler, UiComponentStyle, UiState, UiValueHandler, hsla};
use crate::design::UiColor;

/// 输入校验态（帮助 tooltip / 警告 / 错误）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiValidationState {
    None,
    Warning(String),
    Error(String),
}

impl UiValidationState {
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Warning(message) | Self::Error(message) => Some(message),
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }

    pub fn state(&self) -> UiState {
        match self {
            Self::Error(_) => UiState::Error,
            _ => UiState::Default,
        }
    }
}

pub type UiIntHandler = Rc<dyn Fn(i64, &mut Window, &mut App)>;
pub type UiFloatHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// 数值步进器（带下限/上限/步长/禁用态）。
#[derive(Clone)]
pub struct UiSpinner {
    pub id: String,
    pub value: i64,
    pub min: i64,
    pub max: i64,
    pub step: i64,
    pub disabled: bool,
    pub state: UiState,
    pub aria_label: String,
    pub style: UiComponentStyle,
    pub on_change: Option<UiIntHandler>,
}

impl UiSpinner {
    pub fn new(
        id: impl Into<String>,
        value: i64,
        min: i64,
        max: i64,
        style: UiComponentStyle,
    ) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        Self {
            id: id.into(),
            value: value.clamp(min, max),
            min,
            max,
            step: 1,
            disabled: false,
            state: UiState::Default,
            aria_label: String::new(),
            style,
            on_change: None,
        }
    }

    pub fn step_size(mut self, step: i64) -> Self {
        self.step = step.abs().max(1);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn aria_label(mut self, label: impl Into<String>) -> Self {
        self.aria_label = label.into();
        self
    }

    pub fn on_change(mut self, handler: impl Fn(i64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn at_min(&self) -> bool {
        self.value <= self.min
    }

    pub fn at_max(&self) -> bool {
        self.value >= self.max
    }

    pub fn resolved_state_style(&self) -> super::UiStateStyle {
        self.style.resolve_state(if self.disabled {
            UiState::Disabled
        } else {
            self.state
        })
    }

    /// 按步长调整并夹取；禁用/到达边界时数值不变并返回 `None`。
    pub fn step(&mut self, delta: i64) -> Option<i64> {
        if self.disabled {
            return None;
        }
        let next = self.value.saturating_add(delta.saturating_mul(self.step));
        let clamped = next.clamp(self.min, self.max);
        if clamped == self.value {
            return None;
        }
        self.value = clamped;
        Some(clamped)
    }

    pub fn render(&self) -> AnyElement {
        let tokens = self.resolved_state_style();
        let style = &self.style;
        let value_id = format!("{}-value", self.id);
        let aria = if self.aria_label.is_empty() {
            format!("数值 {}", self.value)
        } else {
            format!("{}：{}", self.aria_label, self.value)
        };
        let mut element = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(aria)
            .test_support()
            .flex()
            .items_center()
            .gap(px(2.0))
            .h(px(style.control_height))
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(tokens.border))
            .bg(hsla(tokens.background))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity));
        let minus_handler = self.on_change.clone();
        let minus_step = -self.step;
        let mut minus = UiButton::new(format!("{}-minus", self.id), "−", style.clone())
            .aria_label("减小")
            .disabled(self.disabled || self.at_min());
        if let Some(handler) = minus_handler {
            let next = (self.value + minus_step).clamp(self.min, self.max);
            minus = minus.on_click(move |_, window, cx| handler(next, window, cx));
        }
        let plus_handler = self.on_change.clone();
        let plus_step = self.step;
        let mut plus = UiButton::new(format!("{}-plus", self.id), "+", style.clone())
            .aria_label("增大")
            .disabled(self.disabled || self.at_max());
        if let Some(handler) = plus_handler {
            let next = (self.value + plus_step).clamp(self.min, self.max);
            plus = plus.on_click(move |_, window, cx| handler(next, window, cx));
        }
        element = element
            .child(minus.render())
            .child(
                div()
                    .id(SharedString::from(value_id))
                    .px(px(style.control_padding_x))
                    .min_w(px(40.0))
                    .flex()
                    .justify_center()
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(tokens.foreground))
                    .child(self.value.to_string()),
            )
            .child(plus.render());
        element.into_any_element()
    }
}

/// 连续值滑块（0..=1 归一化位置）。
#[derive(Clone)]
pub struct UiSlider {
    pub id: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub disabled: bool,
    pub state: UiState,
    pub aria_label: String,
    pub style: UiComponentStyle,
    pub on_change: Option<UiFloatHandler>,
}

impl UiSlider {
    pub fn new(
        id: impl Into<String>,
        value: f32,
        min: f32,
        max: f32,
        style: UiComponentStyle,
    ) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        Self {
            id: id.into(),
            value: clamp_finite(value, min, max),
            min,
            max,
            disabled: false,
            state: UiState::Default,
            aria_label: String::new(),
            style,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn aria_label(mut self, label: impl Into<String>) -> Self {
        self.aria_label = label.into();
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn normalized(&self) -> f32 {
        if (self.max - self.min).abs() < f32::EPSILON {
            0.0
        } else {
            ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        }
    }

    pub fn set_value(&mut self, value: f32) -> Option<f32> {
        if self.disabled || !value.is_finite() {
            return None;
        }
        let next = clamp_finite(value, self.min, self.max);
        if (next - self.value).abs() < f32::EPSILON {
            return None;
        }
        self.value = next;
        Some(next)
    }

    pub fn resolved_state_style(&self) -> super::UiStateStyle {
        self.style.resolve_state(if self.disabled {
            UiState::Disabled
        } else {
            self.state
        })
    }

    pub fn render(&self) -> AnyElement {
        let tokens = self.resolved_state_style();
        let style = &self.style;
        let aria = if self.aria_label.is_empty() {
            format!("滑块 {:.0}%", self.normalized() * 100.0)
        } else {
            format!("{}：{:.0}%", self.aria_label, self.normalized() * 100.0)
        };
        let fill = if self.state == UiState::Error {
            style.error
        } else {
            style.accent
        };
        div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(aria)
            .test_support()
            .flex()
            .items_center()
            .w_full()
            .h(px(style.control_height))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(4.0))
                    .rounded(px(2.0))
                    .bg(hsla(style.input_background))
                    .border_1()
                    .border_color(hsla(tokens.border))
                    .child(
                        div()
                            .h_full()
                            .w(relative(self.normalized()))
                            .rounded(px(2.0))
                            .bg(hsla(fill)),
                    ),
            )
            .into_any_element()
    }
}

fn clamp_finite(value: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        min
    }
}

/// 分段按钮（互斥分段选择；对应 `SegmentedButton`）。
#[derive(Clone)]
pub struct UiSegmentedButton {
    pub id_prefix: String,
    pub options: Vec<String>,
    pub selected: Option<String>,
    pub disabled_options: Vec<String>,
    pub disabled: bool,
    pub state: UiState,
    pub style: UiComponentStyle,
    pub on_select: Option<UiValueHandler<String>>,
}

impl UiSegmentedButton {
    pub fn new(
        id_prefix: impl Into<String>,
        options: impl IntoIterator<Item = impl Into<String>>,
        selected: Option<String>,
        style: UiComponentStyle,
    ) -> Self {
        let options: Vec<String> = options.into_iter().map(Into::into).collect();
        let selected = selected.filter(|value| options.contains(value));
        Self {
            id_prefix: id_prefix.into(),
            options,
            selected,
            disabled_options: Vec::new(),
            disabled: false,
            state: UiState::Default,
            style,
            on_select: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn disable_option(mut self, option: impl Into<String>) -> Self {
        self.disabled_options.push(option.into());
        self
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    pub fn select(&mut self, option: &str) -> bool {
        if self.disabled
            || self.disabled_options.iter().any(|item| item == option)
            || !self.options.iter().any(|item| item == option)
        {
            return false;
        }
        if self.selected.as_deref() == Some(option) {
            return false;
        }
        self.selected = Some(option.to_string());
        true
    }

    pub fn render(&self) -> AnyElement {
        let mut group = div().flex().items_center().gap_1().flex_wrap();
        for option in &self.options {
            let disabled = self.disabled || self.disabled_options.iter().any(|item| item == option);
            let mut button = UiButton::new(
                format!("{}-{}", self.id_prefix, option),
                option.clone(),
                self.style.clone(),
            )
            .aria_label(option.clone())
            .test_support()
            .selected(self.selected.as_deref() == Some(option.as_str()))
            .disabled(disabled)
            .state(self.state);
            if !disabled && let Some(handler) = &self.on_select {
                let handler = Rc::clone(handler);
                let value = option.clone();
                button = button.on_click(move |_, window, cx| handler(value.clone(), window, cx));
            }
            group = group.child(button.render());
        }
        group.into_any_element()
    }
}

/// 可折叠行（`CollapsibleRow`）：表头一直显示，展开时渲染内容。
pub struct UiCollapsibleRow {
    pub id: String,
    pub title: String,
    pub expanded: bool,
    pub disabled: bool,
    pub state: UiState,
    pub style: UiComponentStyle,
    pub content: Option<AnyElement>,
}

impl UiCollapsibleRow {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        expanded: bool,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            expanded,
            disabled: false,
            state: UiState::Default,
            style,
            content: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn toggle(&mut self) -> bool {
        if self.disabled {
            return false;
        }
        self.expanded = !self.expanded;
        true
    }

    pub fn render(&mut self) -> AnyElement {
        let tokens = self.style.resolve_state(if self.disabled {
            UiState::Disabled
        } else {
            self.state
        });
        let marker = if self.expanded { "▾" } else { "▸" };
        let mut row = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(format!("{} {} 折叠行", marker, self.title))
            .test_support()
            .flex()
            .flex_col()
            .w_full()
            .border_b_1()
            .border_color(hsla(self.style.border))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(self.style.control_height))
                    .text_size(px(self.style.small_font_size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hsla(tokens.foreground))
                    .child(format!("{marker} {}", self.title)),
            );
        if self.expanded
            && let Some(content) = self.content.take()
        {
            row = row.child(div().pl(px(14.0)).pb(px(4.0)).child(content));
        }
        row.into_any_element()
    }
}

/// 详情组件（`DetailsComponent`）：摘要/提示 + 可展开详情。
pub struct UiDetailsComponent {
    pub id: String,
    pub summary: String,
    pub hint: Option<String>,
    pub expanded: bool,
    pub style: UiComponentStyle,
    pub content: Option<AnyElement>,
}

impl UiDetailsComponent {
    pub fn new(id: impl Into<String>, summary: impl Into<String>, style: UiComponentStyle) -> Self {
        Self {
            id: id.into(),
            summary: summary.into(),
            hint: None,
            expanded: false,
            style,
            content: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn toggle(&mut self) {
        self.expanded = !self.expanded;
    }

    pub fn render(&mut self) -> AnyElement {
        let style = &self.style;
        let mut root = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(self.summary.clone())
            .test_support()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .text_size(px(style.small_font_size))
            .child(
                div()
                    .text_color(hsla(style.text))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.summary.clone()),
            );
        if self.expanded {
            if let Some(content) = self.content.take() {
                root = root.child(content);
            }
        } else if let Some(hint) = &self.hint {
            root = root.child(div().text_color(hsla(style.text_muted)).child(hint.clone()));
        }
        root.into_any_element()
    }
}

/// 路径选择器（文本框 + Browse 按钮；浏览对话框由宿主回调注入）。
#[derive(Clone)]
pub struct UiPathField {
    pub id: String,
    pub input: Entity<InputState>,
    pub label: String,
    pub placeholder: String,
    pub disabled: bool,
    pub error: Option<String>,
    pub style: UiComponentStyle,
    pub on_browse: Option<UiClickHandler>,
}

impl UiPathField {
    pub fn new(
        id: impl Into<String>,
        input: Entity<InputState>,
        label: impl Into<String>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id: id.into(),
            input,
            label: label.into(),
            placeholder: String::new(),
            disabled: false,
            error: None,
            style,
            on_browse: None,
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }

    pub fn on_browse(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_browse = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let error_state = self.error.is_some();
        let tokens = style.resolve_component_state(
            if error_state {
                UiState::Error
            } else {
                UiState::Default
            },
            self.disabled,
            false,
        );
        let border = if error_state {
            style.error
        } else {
            tokens.border
        };
        let mut row = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(self.label.clone())
            .test_support()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .w_full()
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(
                div().flex().items_center().gap(px(4.0)).child(
                    div().flex_1().min_w_0().child(
                        Input::new(&self.input)
                            .aria_label(self.label.clone())
                            .focus_bordered(false)
                            .w_full()
                            .text_size(px(style.font_size))
                            .bg(hsla(style.input_background))
                            .border_color(hsla(border))
                            .text_color(hsla(tokens.foreground))
                            .rounded(px(style.radius)),
                    ),
                ),
            );
        let mut browse = UiButton::new(format!("{}-browse", self.id), "浏览…", style.clone())
            .aria_label(format!("浏览 {}", self.label))
            .disabled(self.disabled);
        if let Some(handler) = &self.on_browse
            && !self.disabled
        {
            let handler = Rc::clone(handler);
            browse = browse.on_click(move |event, window, cx| handler(event, window, cx));
        }
        row = row.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(browse.render()),
        );
        if let Some(error) = &self.error {
            row = row.child(
                div()
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(style.error))
                    .child(error.clone()),
            );
        }
        row.into_any_element()
    }
}

/// 颜色选择器基础（色块 + 十六进制文本；解析 `#RRGGBB`）。
#[derive(Clone)]
pub struct UiColorField {
    pub id: String,
    pub label: String,
    pub value: UiColor,
    pub disabled: bool,
    pub state: UiState,
    pub style: UiComponentStyle,
}

impl UiColorField {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        value: UiColor,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value,
            disabled: false,
            state: UiState::Default,
            style,
        }
    }

    pub fn new_hex(
        id: impl Into<String>,
        label: impl Into<String>,
        hex: &str,
        style: UiComponentStyle,
    ) -> Option<Self> {
        parse_hex_color(hex).map(|value| Self::new(id, label, value, style))
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn hex(&self) -> String {
        let rgba = self.value.rgba();
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "#{:02X}{:02X}{:02X}",
            channel(rgba.r),
            channel(rgba.g),
            channel(rgba.b)
        )
    }

    pub fn set_hex(&mut self, hex: &str) -> bool {
        if self.disabled {
            return false;
        }
        let Some(parsed) = parse_hex_color(hex) else {
            return false;
        };
        self.value = parsed;
        true
    }

    pub fn resolved_state_style(&self) -> super::UiStateStyle {
        self.style.resolve_state(if self.disabled {
            UiState::Disabled
        } else {
            self.state
        })
    }

    pub fn render(&self) -> AnyElement {
        let tokens = self.resolved_state_style();
        let style = &self.style;
        div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(format!("{}：{}", self.label, self.hex()))
            .test_support()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(style.control_height))
            .px(px(style.control_padding_x))
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(tokens.border))
            .bg(hsla(style.input_background))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(
                div()
                    .size(px(14.0))
                    .flex_none()
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(hsla(style.border))
                    .bg(self.value.hsla()),
            )
            .child(
                div()
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(tokens.foreground))
                    .child(self.hex()),
            )
            .into_any_element()
    }
}

/// 解析 `#RRGGBB`（允许省略 `#`、大小写）；其它格式返回 `None`。
pub fn parse_hex_color(text: &str) -> Option<UiColor> {
    let raw = text.trim().trim_start_matches('#');
    if raw.len() != 6 || !raw.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let parse = |range: std::ops::Range<usize>| u8::from_str_radix(&raw[range], 16).ok();
    let r = parse(0..2)?;
    let g = parse(2..4)?;
    let b = parse(4..6)?;
    Some(UiColor::from_rgba(Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }))
}

/// 快捷键录制状态（对应键位页录制控件）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapRecordingState {
    Idle,
    Recording,
    Recorded(String),
    Invalid(String),
}

/// 键位录制控件（开始录制 → 按键归一化 → 提交/取消）。
#[derive(Clone, Debug, PartialEq)]
pub struct UiKeymapRecorder {
    pub id: String,
    pub label: String,
    pub state: KeymapRecordingState,
    pub disabled: bool,
    pub style: UiComponentStyle,
}

impl UiKeymapRecorder {
    pub fn new(id: impl Into<String>, label: impl Into<String>, style: UiComponentStyle) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            state: KeymapRecordingState::Idle,
            disabled: false,
            style,
        }
    }

    pub fn with_binding(mut self, binding: impl Into<String>) -> Self {
        self.state = KeymapRecordingState::Recorded(binding.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn is_recording(&self) -> bool {
        self.state == KeymapRecordingState::Recording
    }

    pub fn begin(&mut self) -> bool {
        if self.disabled {
            return false;
        }
        self.state = KeymapRecordingState::Recording;
        true
    }

    /// 录一次按键；成功归一化返回 `Some(chord)` 并退出录制态。
    pub fn record(&mut self, keystroke: &str) -> Option<String> {
        if self.disabled || self.state != KeymapRecordingState::Recording {
            return None;
        }
        match normalize_keystroke(keystroke) {
            Some(chord) => {
                self.state = KeymapRecordingState::Recorded(chord.clone());
                Some(chord)
            }
            None => {
                self.state = KeymapRecordingState::Invalid(keystroke.to_string());
                None
            }
        }
    }

    /// 取消录制：保留原绑定（若调用方之前有）或回到空闲。
    pub fn cancel(&mut self, previous: Option<&str>) {
        self.state = previous
            .map(|binding| KeymapRecordingState::Recorded(binding.to_string()))
            .unwrap_or(KeymapRecordingState::Idle);
    }

    pub fn binding(&self) -> Option<&str> {
        match &self.state {
            KeymapRecordingState::Recorded(chord) => Some(chord),
            _ => None,
        }
    }

    pub fn status_label(&self) -> String {
        match &self.state {
            KeymapRecordingState::Idle => "未设置".to_string(),
            KeymapRecordingState::Recording => "请按下快捷键…".to_string(),
            KeymapRecordingState::Recorded(chord) => chord.clone(),
            KeymapRecordingState::Invalid(raw) => format!("无效快捷键：{raw}"),
        }
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let error = matches!(self.state, KeymapRecordingState::Invalid(_));
        let tokens = style.resolve_component_state(
            if error {
                UiState::Error
            } else if self.is_recording() {
                UiState::Focus
            } else {
                UiState::Default
            },
            self.disabled,
            false,
        );
        div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(format!("{}：{}", self.label, self.status_label()))
            .test_support()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .h(px(style.control_height))
            .px(px(style.control_padding_x))
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(tokens.border))
            .bg(hsla(style.input_background))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(
                div()
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(tokens.foreground))
                    .child(self.status_label()),
            )
            .into_any_element()
    }
}

/// 归一化按键串（`ctrl+shift+k` → `Ctrl+Shift+K`）；无主键返回 `None`。
pub fn normalize_keystroke(raw: &str) -> Option<String> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut meta = false;
    let mut key: Option<String> = None;
    for part in raw
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "meta" | "cmd" | "command" | "win" => meta = true,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(match part.to_ascii_lowercase().as_str() {
                    "enter" | "return" => "Enter".to_string(),
                    "esc" | "escape" => "Escape".to_string(),
                    "space" => "Space".to_string(),
                    "tab" => "Tab".to_string(),
                    "backspace" => "Backspace".to_string(),
                    "delete" | "del" => "Delete".to_string(),
                    "up" => "Up".to_string(),
                    "down" => "Down".to_string(),
                    "left" => "Left".to_string(),
                    "right" => "Right".to_string(),
                    "home" => "Home".to_string(),
                    "end" => "End".to_string(),
                    "pageup" => "PageUp".to_string(),
                    "pagedown" => "PageDown".to_string(),
                    other if other.chars().count() == 1 => other.to_ascii_uppercase(),
                    other if other.starts_with('f') && other.len() <= 3 => {
                        let digits = &other[1..];
                        if digits.chars().all(|ch| ch.is_ascii_digit()) {
                            format!("F{digits}")
                        } else {
                            return None;
                        }
                    }
                    _ => return None,
                });
            }
        }
    }
    let key = key?;
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    if meta {
        parts.push("Meta".to_string());
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// 把颜色写到当前渲染元素的无障碍/调试标签（测试辅助）。
pub fn color_hex(color: UiColor) -> String {
    let rgba = color.rgba();
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        channel(rgba.r),
        channel(rgba.g),
        channel(rgba.b)
    )
}

/// 便于渲染函数接收任意 `Hsla` 的转换（与组件样式同源）。
pub fn hsla_of(color: UiColor) -> Hsla {
    color.hsla()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> UiComponentStyle {
        UiComponentStyle::default()
    }

    #[test]
    fn spinner_clamps_steps_and_respects_disabled_and_bounds() {
        let mut spinner = UiSpinner::new("count", 5, 0, 10, style()).step_size(2);
        assert_eq!(spinner.step(1), Some(7));
        assert_eq!(spinner.step(2), Some(10));
        assert_eq!(spinner.step(1), None);
        assert!(spinner.at_max());
        assert_eq!(spinner.step(-10), Some(0));
        assert_eq!(spinner.step(-1), None);
        assert!(spinner.at_min());
        let _ = spinner.render();

        let mut disabled = UiSpinner::new("d", 4, 0, 10, style()).disabled(true);
        assert_eq!(disabled.step(1), None);
        assert_eq!(disabled.value, 4);
        assert!(!disabled.resolved_state_style().interactive);
        let _ = disabled.render();

        // 反向边界输入自动纠正
        let inverted = UiSpinner::new("inv", 100, 10, 0, style());
        assert_eq!(inverted.value, 10);
        assert_eq!(inverted.min, 0);
        assert_eq!(inverted.max, 10);
    }

    #[test]
    fn slider_normalizes_clamps_and_handles_non_finite() {
        let mut slider = UiSlider::new("opacity", 50.0, 0.0, 100.0, style());
        assert!((slider.normalized() - 0.5).abs() < 0.001);
        assert_eq!(slider.set_value(120.0), Some(100.0));
        assert_eq!(slider.set_value(100.0), None);
        assert_eq!(slider.set_value(f32::NAN), None);
        assert_eq!(slider.set_value(-5.0), Some(0.0));
        assert_eq!(slider.set_value(0.0), None);
        let _ = slider.render();

        let mut disabled = UiSlider::new("d", 25.0, 0.0, 100.0, style()).disabled(true);
        assert_eq!(disabled.set_value(75.0), None);
        assert_eq!(disabled.value, 25.0);
        let _ = disabled.render();
        let flat = UiSlider::new("flat", 3.0, 3.0, 3.0, style());
        assert_eq!(flat.normalized(), 0.0);
    }

    #[test]
    fn segmented_button_selects_only_enabled_options() {
        let mut segmented =
            UiSegmentedButton::new("seg", ["左", "中", "右"], Some("中".to_string()), style())
                .disable_option("右");
        assert!(!segmented.select("右"));
        assert!(!segmented.select("不存在"));
        assert!(!segmented.select("中"), "重复选择不产生状态变化");
        assert!(segmented.select("左"));
        assert_eq!(segmented.selected.as_deref(), Some("左"));
        let _ = segmented.render();

        let mut all_disabled =
            UiSegmentedButton::new("seg2", ["A", "B"], None, style()).disabled(true);
        assert!(!all_disabled.select("A"));
        let _ = all_disabled.render();
    }

    #[test]
    fn collapsible_row_and_details_toggle_without_breaking_disabled() {
        let mut row =
            UiCollapsibleRow::new("adv", "高级", false, style()).content(div().child("详情"));
        let _ = row.render();
        assert!(row.toggle());
        assert!(row.expanded);
        let _ = row.render();
        let mut disabled = UiCollapsibleRow::new("d", "禁用", false, style()).disabled(true);
        assert!(!disabled.toggle());
        let _ = disabled.render();

        let mut details = UiDetailsComponent::new("det", "详情摘要", style())
            .hint("展开查看更多")
            .content(div().child("完整内容"));
        assert!(!details.expanded);
        let _ = details.render();
        details.toggle();
        assert!(details.expanded);
        let _ = details.render();
    }

    #[test]
    fn color_field_parses_formats_and_renders_hex() {
        let mut field = UiColorField::new_hex("accent", "强调色", "#3871E1", style()).unwrap();
        assert_eq!(field.hex(), "#3871E1");
        assert!(UiColorField::new_hex("bad", "坏", "#12345", style()).is_none());
        assert!(UiColorField::new_hex("bad2", "坏", "zzzzzz", style()).is_none());
        assert_eq!(
            parse_hex_color("00ff7f").map(color_hex).as_deref(),
            Some("#00FF7F")
        );
        assert!(field.set_hex("#2A4371"));
        assert_eq!(field.hex(), "#2A4371");
        assert!(!field.set_hex("nope"));
        assert_eq!(field.hex(), "#2A4371");
        let _ = field.render();
        let mut disabled = field.disabled(true);
        assert!(!disabled.set_hex("#FFFFFF"));
        let _ = disabled.state(UiState::Error).render();
    }

    #[test]
    fn keymap_recorder_normalizes_chords_validates_and_cancels() {
        let mut recorder = UiKeymapRecorder::new("shortcut", "快捷键", style());
        assert!(!recorder.is_recording());
        assert_eq!(recorder.record("ctrl+k"), None, "未开始录制不接收按键");
        assert!(recorder.begin());
        assert!(recorder.is_recording());
        assert_eq!(recorder.status_label(), "请按下快捷键…");
        let _ = recorder.render();
        // 无主键视为无效，保持录制失败态
        assert_eq!(recorder.record("ctrl+shift"), None);
        assert!(matches!(recorder.state, KeymapRecordingState::Invalid(_)));
        assert!(recorder.begin());
        assert_eq!(
            recorder.record("shift+ctrl+k").as_deref(),
            Some("Ctrl+Shift+K")
        );
        assert_eq!(recorder.binding(), Some("Ctrl+Shift+K"));
        let _ = recorder.render();
        recorder.begin();
        recorder.cancel(Some("Ctrl+Alt+L"));
        assert_eq!(recorder.binding(), Some("Ctrl+Alt+L"));
        recorder.begin();
        recorder.cancel(None);
        assert_eq!(recorder.status_label(), "未设置");

        let mut disabled = UiKeymapRecorder::new("d", "禁用", style()).disabled(true);
        assert!(!disabled.begin());
        assert_eq!(
            normalize_keystroke("alt+ctrl+enter").as_deref(),
            Some("Ctrl+Alt+Enter")
        );
        assert_eq!(normalize_keystroke("ctrl+k+j"), None);
        assert_eq!(normalize_keystroke("ctrl+f12").as_deref(), Some("Ctrl+F12"));
        assert_eq!(normalize_keystroke("ctrl+"), None);
        assert!(normalize_keystroke("").is_none());
    }

    #[test]
    fn validation_state_maps_to_error_state_and_help_message() {
        let none = UiValidationState::None;
        assert_eq!(none.message(), None);
        assert!(!none.is_error());
        assert_eq!(none.state(), UiState::Default);
        let warning = UiValidationState::Warning("端口范围".to_string());
        assert_eq!(warning.message(), Some("端口范围"));
        assert!(!warning.is_error());
        let error = UiValidationState::Error("无效端口".to_string());
        assert_eq!(error.message(), Some("无效端口"));
        assert!(error.is_error());
        assert_eq!(error.state(), UiState::Error);
        assert_eq!(hsla_of(UiColor::transparent()).a, 0.0);
    }
}
