//! 通用组件层（UIF-2）：薄封装 gpui-kit 控件，统一 token/焦点/键盘/无障碍/i18n/DPI。
//!
//! 不 fork/不重造底层控件；样式通过 [`UiComponentStyle`] 注入，产品把主题令牌映射进来。
//! 组件只做薄组合与统一语义，缺失能力优先补 gpui-kit，再按计划 §10.2 在 `gpui_ext` 兜底。

pub mod controls;
pub mod forms;
pub mod gallery;
pub mod models;

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px, relative,
};

use crate::design::{NamedColor, Settings, UITheme, UiColor, UiMetrics, UiUtil};

pub use controls::{
    KeymapRecordingState, UiCollapsibleRow, UiColorField, UiDetailsComponent, UiKeymapRecorder,
    UiPathField, UiSegmentedButton, UiSlider, UiSpinner, UiValidationState, normalize_keystroke,
    parse_hex_color,
};
pub use forms::{
    ComponentValidator, DialogValidation, FormBuilder, FormLinkRule, FormLinkage, FormRow,
    FormSection, UiDsl, ValidationInfo,
};
pub use gallery::{
    DiffMetrics, GalleryEntry, GalleryTheme, GalleryThemeKind, RgbaImage, diff_rgba,
};
pub use models::{
    UiColumn, UiListItem, UiListModel, UiRow, UiTableModel, UiTreeItem, UiTreeModel,
    UiTreeVisibleRow, UiVirtualWindow,
};

/// 组件统一样式（产品把设计令牌映射为颜色/尺寸）。
#[derive(Clone, Debug, PartialEq)]
pub struct UiComponentStyle {
    pub text: UiColor,
    pub text_muted: UiColor,
    pub background: UiColor,
    pub panel_background: UiColor,
    pub content_background: UiColor,
    pub input_background: UiColor,
    pub input_border: UiColor,
    pub border: UiColor,
    pub accent: UiColor,
    pub selected_background: UiColor,
    pub hover: UiColor,
    pub pressed: UiColor,
    pub error: UiColor,
    pub warning: UiColor,
    pub info: UiColor,
    pub radius: f32,
    pub font_size: f32,
    pub small_font_size: f32,
    pub control_height: f32,
    pub control_padding_x: f32,
}

impl Default for UiComponentStyle {
    fn default() -> Self {
        let color = |r: f32, g: f32, b: f32| UiColor::from_rgba(Rgba { r, g, b, a: 1.0 });
        Self {
            text: color(0.86, 0.87, 0.89),
            text_muted: color(0.56, 0.58, 0.62),
            background: color(0.16, 0.17, 0.19),
            panel_background: color(0.20, 0.21, 0.23),
            content_background: color(0.18, 0.19, 0.21),
            input_background: color(0.13, 0.14, 0.16),
            input_border: color(0.30, 0.31, 0.34),
            border: color(0.27, 0.28, 0.31),
            accent: color(0.22, 0.44, 0.88),
            selected_background: color(0.18, 0.24, 0.38),
            hover: color(0.24, 0.25, 0.28),
            pressed: color(0.28, 0.30, 0.34),
            error: color(0.85, 0.35, 0.35),
            warning: color(0.85, 0.65, 0.30),
            info: color(0.35, 0.62, 0.90),
            radius: 4.0,
            font_size: 13.0,
            small_font_size: 12.0,
            control_height: 24.0,
            control_padding_x: 8.0,
        }
    }
}

fn hsla(color: UiColor) -> Hsla {
    color.hsla()
}

/// 全局组件状态矩阵（IDEA-THM-04）：所有控件共用同一组可见语义状态。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiState {
    #[default]
    Default,
    Hover,
    Active,
    Focus,
    Disabled,
    Selected,
    Loading,
    Empty,
    Error,
}

impl UiState {
    pub const ALL: [UiState; 9] = [
        UiState::Default,
        UiState::Hover,
        UiState::Active,
        UiState::Focus,
        UiState::Disabled,
        UiState::Selected,
        UiState::Loading,
        UiState::Empty,
        UiState::Error,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UiState::Default => "default",
            UiState::Hover => "hover",
            UiState::Active => "active",
            UiState::Focus => "focus",
            UiState::Disabled => "disabled",
            UiState::Selected => "selected",
            UiState::Loading => "loading",
            UiState::Empty => "empty",
            UiState::Error => "error",
        }
    }
}

/// 解析后的状态令牌：背景/前景/描边/不透明度与交互语义。
#[derive(Clone, Debug, PartialEq)]
pub struct UiStateStyle {
    pub background: UiColor,
    pub foreground: UiColor,
    pub border: UiColor,
    pub opacity: f32,
    pub interactive: bool,
    pub shows_progress: bool,
}

impl UiComponentStyle {
    /// 从当前设置窗口令牌构造组件样式（使用设计令牌 + DPI 度量，不硬编码颜色）。
    pub fn from_settings(settings: &Settings, metrics: &UiMetrics) -> Self {
        Self {
            text: UiColor::from(settings.text),
            text_muted: UiColor::from(settings.text_muted),
            background: UiColor::from(settings.content_bg),
            panel_background: UiColor::from(settings.sidebar_bg),
            content_background: UiColor::from(settings.content_bg),
            input_background: UiColor::from(settings.input_bg),
            input_border: UiColor::from(settings.input_border),
            border: UiColor::from(settings.border),
            accent: UiColor::from(settings.accent),
            selected_background: UiColor::from(settings.row_selected_bg),
            hover: UiColor::from(settings.row_hover_bg),
            pressed: UiColor::from(settings.row_selected_border),
            error: UiColor::from(settings.error),
            warning: UiColor::from(settings.link),
            info: UiColor::from(settings.link),
            radius: f32::from(settings.radius).max(0.0),
            font_size: metrics.font_size(13.0),
            small_font_size: metrics.font_size(12.0),
            control_height: metrics.scaled(24.0),
            control_padding_x: metrics.scaled(8.0),
        }
    }

    /// 从通用主题命名色令牌构造组件样式；缺省键由其它主题令牌派生，不引入字面量颜色。
    pub fn from_theme(theme: &UITheme, metrics: &UiMetrics) -> Self {
        let get = |name: NamedColor| UiUtil::named(theme, &name);
        let text = get(NamedColor::Text).unwrap_or_else(UiColor::transparent);
        let muted = get(NamedColor::TextMuted).unwrap_or(text);
        let background = get(NamedColor::Background).unwrap_or_else(UiColor::transparent);
        let panel = get(NamedColor::Panel).unwrap_or(background);
        let border = get(NamedColor::Border).unwrap_or(muted);
        let accent = get(NamedColor::Accent).unwrap_or(text);
        let error = get(NamedColor::Error).unwrap_or(accent);
        let hover = theme
            .color("named.hover")
            .unwrap_or_else(|| crate::design::color::ColorUtil::blend(panel, text, 0.08));
        let pressed = theme
            .color("named.pressed")
            .unwrap_or_else(|| crate::design::color::ColorUtil::blend(panel, text, 0.16));
        let selected = theme
            .color("named.selected")
            .unwrap_or_else(|| crate::design::color::ColorUtil::blend(panel, accent, 0.35));
        let input_background = theme
            .color("named.input")
            .unwrap_or_else(|| crate::design::color::ColorUtil::blend(panel, background, 0.5));
        Self {
            text,
            text_muted: muted,
            background,
            panel_background: panel,
            content_background: background,
            input_background,
            input_border: border,
            border,
            accent,
            selected_background: selected,
            hover,
            pressed,
            error,
            warning: get(NamedColor::Warning).unwrap_or(accent),
            info: get(NamedColor::Info).unwrap_or(accent),
            radius: metrics.scaled(4.0),
            font_size: metrics.font_size(13.0),
            small_font_size: metrics.font_size(12.0),
            control_height: metrics.scaled(24.0),
            control_padding_x: metrics.scaled(8.0),
        }
    }

    /// 按 DPI 度量缩放尺寸字段（颜色保持不变）。
    pub fn with_metrics(&self, metrics: &UiMetrics) -> Self {
        Self {
            radius: metrics.scaled(self.radius),
            font_size: metrics.font_size(self.font_size),
            small_font_size: metrics.font_size(self.small_font_size),
            control_height: metrics.scaled(self.control_height),
            control_padding_x: metrics.scaled(self.control_padding_x),
            ..self.clone()
        }
    }

    /// 把全局状态矩阵映射到颜色/不透明度（只使用组件样式令牌，不硬编码色值）。
    pub fn resolve_state(&self, state: UiState) -> UiStateStyle {
        let base = UiStateStyle {
            background: self.input_background,
            foreground: self.text,
            border: self.border,
            opacity: 1.0,
            interactive: true,
            shows_progress: false,
        };
        match state {
            UiState::Default => base,
            UiState::Hover => UiStateStyle {
                background: self.hover,
                ..base
            },
            UiState::Active => UiStateStyle {
                background: self.pressed,
                border: self.accent,
                ..base
            },
            UiState::Focus => UiStateStyle {
                border: self.accent,
                ..base
            },
            UiState::Disabled => UiStateStyle {
                background: self.panel_background,
                foreground: self.text_muted,
                opacity: 0.55,
                interactive: false,
                ..base
            },
            UiState::Selected => UiStateStyle {
                background: self.selected_background,
                border: self.accent,
                ..base
            },
            UiState::Loading => UiStateStyle {
                foreground: self.text_muted,
                opacity: 0.8,
                interactive: false,
                shows_progress: true,
                ..base
            },
            UiState::Empty => UiStateStyle {
                background: self.background,
                foreground: self.text_muted,
                interactive: false,
                ..base
            },
            UiState::Error => UiStateStyle {
                foreground: self.error,
                border: self.error,
                ..base
            },
        }
    }

    /// 组合基础状态与 disabled/selected 布尔：disabled 优先，其次显式状态，最后 selected。
    pub fn resolve_component_state(
        &self,
        state: UiState,
        disabled: bool,
        selected: bool,
    ) -> UiStateStyle {
        let effective = if disabled || state == UiState::Disabled {
            UiState::Disabled
        } else if state != UiState::Default {
            state
        } else if selected {
            UiState::Selected
        } else {
            UiState::Default
        };
        self.resolve_state(effective)
    }
}

/// 点击回调（组件不绑定具体产品 Entity，由调用方注入）。
pub type UiClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// 值选择回调（下拉/分段选择/标签页）。
pub type UiValueHandler<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// 文本输入框（薄封装 gpui-kit `Input`）。
#[derive(Clone)]
pub struct UiTextField {
    pub input: Entity<InputState>,
    pub aria_label: String,
    pub style: UiComponentStyle,
}

impl UiTextField {
    pub fn new(
        input: Entity<InputState>,
        aria_label: impl Into<String>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            input,
            aria_label: aria_label.into(),
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        Input::new(&self.input)
            .aria_label(self.aria_label.clone())
            .focus_bordered(false)
            .w_full()
            .text_size(px(self.style.font_size))
            .bg(hsla(self.style.input_background))
            .border_color(hsla(self.style.input_border))
            .text_color(hsla(self.style.text))
            .rounded(px(self.style.radius + 2.0))
            .into_any_element()
    }
}

/// 搜索输入框（与文本输入框共用底层，统一搜索语义/无障碍标签）。
#[derive(Clone)]
pub struct SearchTextField {
    pub input: Entity<InputState>,
    pub placeholder: String,
    pub style: UiComponentStyle,
}

impl SearchTextField {
    pub fn new(
        input: Entity<InputState>,
        placeholder: impl Into<String>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            input,
            placeholder: placeholder.into(),
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        UiTextField::new(
            self.input.clone(),
            if self.placeholder.is_empty() {
                "Search".to_string()
            } else {
                self.placeholder.clone()
            },
            self.style.clone(),
        )
        .render()
    }
}

/// 按钮（薄封装：统一高度/圆角/边框/选中/禁用/状态矩阵/无障碍/测试 id）。
#[derive(Clone)]
pub struct UiButton {
    pub id: String,
    pub label: String,
    pub aria_label: Option<String>,
    pub test_support: bool,
    pub selected: bool,
    pub disabled: bool,
    pub state: UiState,
    pub style: UiComponentStyle,
    pub on_click: Option<UiClickHandler>,
}

impl UiButton {
    pub fn new(id: impl Into<String>, label: impl Into<String>, style: UiComponentStyle) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            aria_label: None,
            test_support: false,
            selected: false,
            disabled: false,
            state: UiState::Default,
            style,
            on_click: None,
        }
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn resolved_state_style(&self) -> UiStateStyle {
        self.style
            .resolve_component_state(self.state, self.disabled, self.selected)
    }

    pub fn aria_label(mut self, label: impl Into<String>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    pub fn test_support(mut self) -> Self {
        self.test_support = true;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let tokens = self.resolved_state_style();
        let hover = hsla(style.hover);
        let pressed = hsla(style.pressed);
        let mut element = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(
                self.aria_label
                    .clone()
                    .unwrap_or_else(|| self.label.clone()),
            )
            .h(px(style.control_height))
            .px(px(style.control_padding_x))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(tokens.border))
            .bg(hsla(tokens.background))
            .text_size(px(style.small_font_size))
            .text_color(hsla(tokens.foreground))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .when(tokens.shows_progress, |this| {
                this.child(div().size(px(6.0)).rounded(px(3.0)).bg(hsla(style.accent)))
            })
            .child(self.label.clone())
            .test_support();
        if tokens.interactive {
            element = element
                .cursor_pointer()
                .hover(move |this| this.bg(hover))
                .active(move |this| this.bg(pressed));
            if let Some(handler) = &self.on_click {
                let handler = Rc::clone(handler);
                element = element.on_click(move |event, window, cx| handler(event, window, cx));
            }
        }
        element.into_any_element()
    }
}

/// 复选/开关按钮（统一状态文案、边框、无障碍）。
#[derive(Clone)]
pub struct UiCheckBox {
    pub id: String,
    pub label: String,
    pub aria_label: Option<String>,
    pub checked: bool,
    pub disabled: bool,
    pub state: UiState,
    pub style: UiComponentStyle,
    pub on_toggle: Option<UiClickHandler>,
}

impl UiCheckBox {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        checked: bool,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            aria_label: None,
            checked,
            disabled: false,
            state: UiState::Default,
            style,
            on_toggle: None,
        }
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn resolved_state_style(&self) -> UiStateStyle {
        self.style
            .resolve_component_state(self.state, self.disabled, self.checked)
    }

    pub fn aria_label(mut self, label: impl Into<String>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let tokens = self.resolved_state_style();
        let hover = hsla(style.hover);
        let pressed = hsla(style.pressed);
        let mut element = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(
                self.aria_label
                    .clone()
                    .unwrap_or_else(|| self.label.clone()),
            )
            .test_support()
            .h(px(style.control_height))
            .px(px(style.control_padding_x + 2.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(tokens.border))
            .bg(hsla(tokens.background))
            .text_size(px(style.small_font_size))
            .text_color(hsla(tokens.foreground))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(self.label.clone());
        if tokens.interactive {
            element = element
                .cursor_pointer()
                .hover(move |this| this.bg(hover))
                .active(move |this| this.bg(pressed));
            if let Some(handler) = &self.on_toggle {
                let handler = Rc::clone(handler);
                element = element.on_click(move |event, window, cx| handler(event, window, cx));
            }
        }
        element.into_any_element()
    }
}

/// 单选框（独立项；一组互斥由调用方状态管理）。
#[derive(Clone)]
pub struct UiRadio {
    pub id: String,
    pub label: String,
    pub selected: bool,
    pub disabled: bool,
    pub state: UiState,
    pub style: UiComponentStyle,
    pub on_select: Option<UiClickHandler>,
}

impl UiRadio {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        selected: bool,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selected,
            disabled: false,
            state: UiState::Default,
            style,
            on_select: None,
        }
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn resolved_state_style(&self) -> UiStateStyle {
        self.style
            .resolve_component_state(self.state, self.disabled, self.selected)
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let tokens = self.resolved_state_style();
        let hover = hsla(style.hover);
        let pressed = hsla(style.pressed);
        let mut element = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(self.label.clone())
            .test_support()
            .h(px(style.control_height))
            .px(px(style.control_padding_x))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(tokens.border))
            .bg(hsla(tokens.background))
            .text_size(px(style.small_font_size))
            .text_color(hsla(tokens.foreground))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(
                div()
                    .size(px(12.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(hsla(if self.selected {
                        style.accent
                    } else {
                        style.text_muted
                    }))
                    .when(self.selected, |this| this.bg(hsla(style.accent))),
            )
            .child(self.label.clone());
        if tokens.interactive {
            element = element
                .cursor_pointer()
                .hover(move |this| this.bg(hover))
                .active(move |this| this.bg(pressed));
            if let Some(handler) = &self.on_select {
                let handler = Rc::clone(handler);
                element = element.on_click(move |event, window, cx| handler(event, window, cx));
            }
        }
        element.into_any_element()
    }
}

/// 下拉/分段选择框（选项行 + 当前选中态；无选项时保持空态）。
#[derive(Clone)]
pub struct UiComboBox {
    pub id_prefix: String,
    pub options: Vec<String>,
    pub selected: Option<String>,
    pub style: UiComponentStyle,
    pub on_select: Option<UiValueHandler<String>>,
}

impl UiComboBox {
    pub fn new(
        id_prefix: impl Into<String>,
        options: impl IntoIterator<Item = impl Into<String>>,
        selected: Option<String>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id_prefix: id_prefix.into(),
            options: options.into_iter().map(Into::into).collect(),
            selected,
            style,
            on_select: None,
        }
    }

    pub fn on_select(mut self, handler: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let mut group = div().flex().items_center().gap_1().flex_wrap();
        for option in &self.options {
            let selected = self.selected.as_deref() == Some(option.as_str());
            let handler = self.on_select.clone();
            let option_value = option.clone();
            let mut button = UiButton::new(
                format!("{}-{}", self.id_prefix, option),
                option.clone(),
                self.style.clone(),
            )
            .aria_label(option.clone())
            .test_support()
            .selected(selected);
            if let Some(handler) = handler {
                button = button.on_click(move |_, window, cx| {
                    handler(option_value.clone(), window, cx);
                });
            }
            group = group.child(button.render());
        }
        group.into_any_element()
    }
}

/// 面板/卡片容器（对应 `JBPanel`/表单分组）。
pub struct UiPanel {
    pub title: Option<String>,
    pub description: Option<String>,
    pub footer: Option<String>,
    pub style: UiComponentStyle,
    pub children: Vec<AnyElement>,
}

impl UiPanel {
    pub fn new(style: UiComponentStyle) -> Self {
        Self {
            title: None,
            description: None,
            footer: None,
            style,
            children: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    pub fn render(self) -> AnyElement {
        let style = self.style;
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .p_4()
            .rounded(px(8.0))
            .bg(hsla(style.panel_background))
            .border_1()
            .border_color(hsla(style.border));
        if self.title.is_some() || self.description.is_some() {
            let mut header = div().flex().flex_col().gap_1();
            if let Some(title) = &self.title {
                header = header.child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hsla(style.text))
                        .child(title.clone()),
                );
            }
            if let Some(description) = &self.description {
                header = header.child(
                    div()
                        .text_size(px(style.small_font_size))
                        .line_height(relative(1.45))
                        .text_color(hsla(style.text_muted))
                        .child(description.clone()),
                );
            }
            panel = panel.child(header);
        }
        panel = panel.children(self.children);
        if let Some(footer) = &self.footer {
            panel = panel.child(
                div()
                    .text_size(px(style.small_font_size))
                    .line_height(relative(1.45))
                    .text_color(hsla(style.text_muted))
                    .child(footer.clone()),
            );
        }
        panel.into_any_element()
    }
}

/// 提示条（信息/警告/错误/成功）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiTone {
    Info,
    Success,
    Warning,
    Error,
}

/// 横幅提示条。
#[derive(Clone)]
pub struct UiBanner {
    pub message: String,
    pub tone: UiTone,
    pub style: UiComponentStyle,
}

impl UiBanner {
    pub fn new(message: impl Into<String>, tone: UiTone, style: UiComponentStyle) -> Self {
        Self {
            message: message.into(),
            tone,
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let color = match self.tone {
            UiTone::Info => style.info,
            UiTone::Success => style.accent,
            UiTone::Warning => style.warning,
            UiTone::Error => style.error,
        };
        div()
            .flex()
            .items_center()
            .w_full()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(color))
            .bg(hsla(style.panel_background))
            .text_size(px(style.small_font_size))
            .text_color(hsla(style.text))
            .child(self.message.clone())
            .into_any_element()
    }
}

/// 空态占位。
#[derive(Clone)]
pub struct UiEmptyState {
    pub title: String,
    pub description: Option<String>,
    pub style: UiComponentStyle,
}

impl UiEmptyState {
    pub fn new(title: impl Into<String>, style: UiComponentStyle) -> Self {
        Self {
            title: title.into(),
            description: None,
            style,
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let tokens = style.resolve_state(UiState::Empty);
        let mut element = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .p_6()
            .rounded(px(style.radius))
            .bg(hsla(tokens.background))
            .text_size(px(style.small_font_size))
            .text_color(hsla(tokens.foreground))
            .child(self.title.clone());
        if let Some(description) = &self.description {
            element = element.child(description.clone());
        }
        element.into_any_element()
    }
}

/// 进度显示（0..=1；loading/error 状态由状态矩阵着色）。
#[derive(Clone)]
pub struct UiProgress {
    pub value: f32,
    pub label: Option<String>,
    pub state: UiState,
    pub style: UiComponentStyle,
}

impl UiProgress {
    pub fn new(value: f32, style: UiComponentStyle) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            label: None,
            state: UiState::Loading,
            style,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let tokens = style.resolve_state(self.state);
        let fill = if self.state == UiState::Error {
            style.error
        } else {
            style.accent
        };
        let mut element = div().flex().flex_col().gap_1().w_full().child(
            div()
                .h(px(4.0))
                .w_full()
                .rounded(px(2.0))
                .bg(hsla(style.input_background))
                .child(
                    div()
                        .h_full()
                        .w(relative(self.value))
                        .rounded(px(2.0))
                        .bg(hsla(fill)),
                ),
        );
        if let Some(label) = &self.label {
            element = element.child(
                div()
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(tokens.foreground))
                    .child(label.clone()),
            );
        }
        element.into_any_element()
    }
}

/// 小徽标。
#[derive(Clone)]
pub struct UiBadge {
    pub label: String,
    pub tone: UiTone,
    pub style: UiComponentStyle,
}

impl UiBadge {
    pub fn new(label: impl Into<String>, tone: UiTone, style: UiComponentStyle) -> Self {
        Self {
            label: label.into(),
            tone,
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let color = match self.tone {
            UiTone::Info => style.info,
            UiTone::Success => style.accent,
            UiTone::Warning => style.warning,
            UiTone::Error => style.error,
        };
        div()
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(hsla(color))
            .text_size(px(style.small_font_size))
            .text_color(hsla(color))
            .child(self.label.clone())
            .into_any_element()
    }
}

/// 标签页条。
#[derive(Clone)]
pub struct UiTabs {
    pub id_prefix: String,
    pub tabs: Vec<String>,
    pub selected: usize,
    pub style: UiComponentStyle,
    pub on_select: Option<UiValueHandler<usize>>,
}

impl UiTabs {
    pub fn new(
        id_prefix: impl Into<String>,
        tabs: impl IntoIterator<Item = impl Into<String>>,
        selected: usize,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id_prefix: id_prefix.into(),
            tabs: tabs.into_iter().map(Into::into).collect(),
            selected,
            style,
            on_select: None,
        }
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let mut row = div().flex().items_center().gap_1();
        for (index, tab) in self.tabs.iter().enumerate() {
            let handler = self.on_select.clone();
            let mut button = UiButton::new(
                format!("{}-{index}", self.id_prefix),
                tab.clone(),
                self.style.clone(),
            )
            .selected(index == self.selected);
            if let Some(handler) = handler {
                button = button.on_click(move |_, window, cx| handler(index, window, cx));
            }
            row = row.child(button.render());
        }
        row.into_any_element()
    }
}

/// 简单表格（只读模型渲染；交互表头/排序按需扩展）。
#[derive(Clone)]
pub struct UiTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub style: UiComponentStyle,
}

impl UiTable {
    pub fn new(
        columns: impl IntoIterator<Item = impl Into<String>>,
        rows: Vec<Vec<String>>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            columns: columns.into_iter().map(Into::into).collect(),
            rows,
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let mut table = div()
            .flex()
            .flex_col()
            .w_full()
            .text_size(px(style.small_font_size));
        if !self.columns.is_empty() {
            let mut header = div().flex().gap_3().px(px(6.0)).py(px(4.0));
            for column in &self.columns {
                header = header.child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hsla(style.text))
                        .child(column.clone()),
                );
            }
            table = table.child(header);
        }
        for row in &self.rows {
            let mut row_element = div()
                .flex()
                .gap_3()
                .px(px(6.0))
                .py(px(4.0))
                .border_t_1()
                .border_color(hsla(style.border));
            for cell in row {
                row_element = row_element.child(
                    div()
                        .flex_1()
                        .text_color(hsla(style.text))
                        .child(cell.clone()),
                );
            }
            table = table.child(row_element);
        }
        table.into_any_element()
    }
}

/// 简单列表（选中态 + 无障碍）。
#[derive(Clone)]
pub struct UiList {
    pub id_prefix: String,
    pub items: Vec<String>,
    pub selected: Option<usize>,
    pub style: UiComponentStyle,
    pub on_select: Option<UiValueHandler<usize>>,
}

impl UiList {
    pub fn new(
        id_prefix: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
        selected: Option<usize>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id_prefix: id_prefix.into(),
            items: items.into_iter().map(Into::into).collect(),
            selected,
            style,
            on_select: None,
        }
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let mut list = div().flex().flex_col().w_full();
        for (index, item) in self.items.iter().enumerate() {
            let style = &self.style;
            let selected = self.selected == Some(index);
            let tokens = style.resolve_component_state(UiState::Default, false, selected);
            let hover = hsla(style.hover);
            let pressed = hsla(style.pressed);
            let mut row = div()
                .id(SharedString::from(format!("{}-{index}", self.id_prefix)))
                .aria_label(item.clone())
                .test_support()
                .px(px(8.0))
                .h(px(style.control_height))
                .flex()
                .items_center()
                .rounded(px(style.radius))
                .text_size(px(style.small_font_size))
                .text_color(hsla(tokens.foreground))
                .bg(hsla(tokens.background))
                .hover(move |this| this.bg(hover))
                .active(move |this| this.bg(pressed))
                .child(item.clone());
            if let Some(handler) = &self.on_select {
                let handler = Rc::clone(handler);
                row = row.cursor_pointer().on_click(move |event, window, cx| {
                    let _ = event;
                    handler(index, window, cx);
                });
            }
            list = list.child(row);
        }
        list.into_any_element()
    }
}

/// 树节点（简单缩进模型）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiTreeNode {
    pub label: String,
    pub depth: usize,
    pub expanded: bool,
}

/// 简单树（只读/选择渲染）。
#[derive(Clone)]
pub struct UiTree {
    pub id_prefix: String,
    pub nodes: Vec<UiTreeNode>,
    pub selected: Option<usize>,
    pub style: UiComponentStyle,
}

impl UiTree {
    pub fn new(
        id_prefix: impl Into<String>,
        nodes: Vec<UiTreeNode>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id_prefix: id_prefix.into(),
            nodes,
            selected: None,
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        let mut tree = div().flex().flex_col().w_full();
        for (index, node) in self.nodes.iter().enumerate() {
            let style = &self.style;
            tree = tree.child(
                div()
                    .id(SharedString::from(format!("{}-{index}", self.id_prefix)))
                    .aria_label(node.label.clone())
                    .pl(px(8.0 + node.depth as f32 * 14.0))
                    .h(px(style.control_height))
                    .flex()
                    .items_center()
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(style.text))
                    .when(self.selected == Some(index), |this| {
                        this.bg(hsla(style.selected_background))
                    })
                    .child(node.label.clone()),
            );
        }
        tree.into_any_element()
    }
}

/// 滚动容器（薄封装 gpui-kit 滚动条/溢出语义）。
pub struct UiScrollPane {
    pub style: UiComponentStyle,
    pub child: Option<AnyElement>,
}

impl UiScrollPane {
    pub fn new(style: UiComponentStyle) -> Self {
        Self { style, child: None }
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.child = Some(child.into_any_element());
        self
    }

    pub fn render(self) -> AnyElement {
        let mut pane = div()
            .w_full()
            .h_full()
            .overflow_hidden()
            .bg(hsla(self.style.background));
        if let Some(child) = self.child {
            pane = pane.child(child);
        }
        pane.into_any_element()
    }
}

/// 工具提示（简单文本容器；悬停宿主可按需扩展）。
#[derive(Clone)]
pub struct UiTooltip {
    pub text: String,
    pub style: UiComponentStyle,
}

impl UiTooltip {
    pub fn new(text: impl Into<String>, style: UiComponentStyle) -> Self {
        Self {
            text: text.into(),
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(style.radius))
            .bg(hsla(style.panel_background))
            .border_1()
            .border_color(hsla(style.border))
            .text_size(px(style.small_font_size))
            .text_color(hsla(style.text))
            .child(self.text.clone())
            .into_any_element()
    }
}

/// Toast 提示（统一 tone/样式）。
#[derive(Clone)]
pub struct UiToast {
    pub message: String,
    pub tone: UiTone,
    pub style: UiComponentStyle,
}

impl UiToast {
    pub fn new(message: impl Into<String>, tone: UiTone, style: UiComponentStyle) -> Self {
        Self {
            message: message.into(),
            tone,
            style,
        }
    }

    pub fn render(&self) -> AnyElement {
        UiBanner::new(self.message.clone(), self.tone, self.style.clone()).render()
    }
}

/// 分隔条（水平/垂直）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiOrientation {
    Horizontal,
    Vertical,
}

/// 分隔条。
#[derive(Clone)]
pub struct UiSplitter {
    pub orientation: UiOrientation,
    pub style: UiComponentStyle,
}

impl UiSplitter {
    pub fn new(orientation: UiOrientation, style: UiComponentStyle) -> Self {
        Self { orientation, style }
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        match self.orientation {
            UiOrientation::Horizontal => div()
                .w_full()
                .h(px(1.0))
                .bg(hsla(style.border))
                .into_any_element(),
            UiOrientation::Vertical => div()
                .h_full()
                .w(px(1.0))
                .bg(hsla(style.border))
                .into_any_element(),
        }
    }
}

/// 图标按钮（图标名 + 无障碍标签；图标渲染由产品 icon registry 提供）。
#[derive(Clone)]
pub struct UiIconButton {
    pub id: String,
    pub icon: String,
    pub aria_label: String,
    pub disabled: bool,
    pub state: UiState,
    pub style: UiComponentStyle,
    pub on_click: Option<UiClickHandler>,
}

impl UiIconButton {
    pub fn new(
        id: impl Into<String>,
        icon: impl Into<String>,
        aria_label: impl Into<String>,
        style: UiComponentStyle,
    ) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            aria_label: aria_label.into(),
            disabled: false,
            state: UiState::Default,
            style,
            on_click: None,
        }
    }

    pub fn state(mut self, state: UiState) -> Self {
        self.state = state;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn resolved_state_style(&self) -> UiStateStyle {
        self.style
            .resolve_component_state(self.state, self.disabled, false)
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn render(&self) -> AnyElement {
        let style = &self.style;
        let tokens = self.resolved_state_style();
        let hover = hsla(style.hover);
        let pressed = hsla(style.pressed);
        let mut element = div()
            .id(SharedString::from(self.id.clone()))
            .aria_label(self.aria_label.clone())
            .test_support()
            .size(px(style.control_height))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(style.radius))
            .text_size(px(style.small_font_size))
            .text_color(hsla(tokens.foreground))
            .bg(hsla(tokens.background))
            .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
            .child(if tokens.shows_progress {
                "…".to_string()
            } else {
                self.icon.clone()
            });
        if tokens.interactive {
            element = element
                .cursor_pointer()
                .hover(move |this| this.bg(hover))
                .active(move |this| this.bg(pressed));
            if let Some(handler) = &self.on_click {
                let handler = Rc::clone(handler);
                element = element.on_click(move |event, window, cx| handler(event, window, cx));
            }
        }
        element.into_any_element()
    }
}

/// 分段按钮（主操作 + 下拉箭头语义）。
#[derive(Clone)]
pub struct UiSplitButton {
    pub primary: UiButton,
    pub secondary_label: String,
}

impl UiSplitButton {
    pub fn new(primary: UiButton, secondary_label: impl Into<String>) -> Self {
        Self {
            primary,
            secondary_label: secondary_label.into(),
        }
    }

    pub fn render(&self) -> AnyElement {
        let style = self.primary.style.clone();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(self.primary.render())
            .child(
                UiButton::new(
                    format!("{}-more", self.primary.id),
                    self.secondary_label.clone(),
                    style,
                )
                .render(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_defaults_have_positive_metrics() {
        let style = UiComponentStyle::default();
        assert!(style.radius > 0.0);
        assert!(style.control_height > 0.0);
        assert_ne!(style.text, style.background);
    }

    #[test]
    fn state_matrix_maps_all_nine_states_to_component_tokens() {
        let style = UiComponentStyle::default();
        assert_eq!(UiState::ALL.len(), 9);
        let labels: Vec<_> = UiState::ALL.iter().map(|state| state.label()).collect();
        assert_eq!(
            labels,
            [
                "default", "hover", "active", "focus", "disabled", "selected", "loading", "empty",
                "error"
            ]
        );
        let default = style.resolve_state(UiState::Default);
        assert_eq!(default.background, style.input_background);
        assert_eq!(default.border, style.border);
        assert!(default.interactive);
        assert_eq!(default.opacity, 1.0);

        let hover = style.resolve_state(UiState::Hover);
        assert_eq!(hover.background, style.hover);
        let active = style.resolve_state(UiState::Active);
        assert_eq!(active.background, style.pressed);
        assert_eq!(active.border, style.accent);
        let focus = style.resolve_state(UiState::Focus);
        assert_eq!(focus.border, style.accent);
        assert!(focus.interactive);

        let disabled = style.resolve_state(UiState::Disabled);
        assert!(!disabled.interactive);
        assert!(disabled.opacity < 1.0);
        assert_eq!(disabled.foreground, style.text_muted);

        let selected = style.resolve_state(UiState::Selected);
        assert_eq!(selected.background, style.selected_background);
        assert_eq!(selected.border, style.accent);

        let loading = style.resolve_state(UiState::Loading);
        assert!(loading.shows_progress);
        assert!(!loading.interactive);
        let empty = style.resolve_state(UiState::Empty);
        assert_eq!(empty.foreground, style.text_muted);
        assert!(!empty.interactive);
        let error = style.resolve_state(UiState::Error);
        assert_eq!(error.foreground, style.error);
        assert_eq!(error.border, style.error);

        assert!(
            !style
                .resolve_component_state(UiState::Hover, true, true)
                .interactive
        );
        assert_eq!(
            style
                .resolve_component_state(UiState::Default, false, true)
                .background,
            style.selected_background
        );
        assert_eq!(
            style
                .resolve_component_state(UiState::Focus, false, true)
                .border,
            style.accent
        );
    }

    #[test]
    fn component_state_builders_cover_all_states_headless() {
        let style = UiComponentStyle::default();
        for state in UiState::ALL {
            let button = UiButton::new(
                format!("state-button-{}", state.label()),
                "按钮",
                style.clone(),
            )
            .state(state);
            let _ = button.render();
            let checkbox = UiCheckBox::new(
                format!("state-check-{}", state.label()),
                "勾选",
                true,
                style.clone(),
            )
            .state(state);
            let _ = checkbox.render();
            let radio = UiRadio::new(
                format!("state-radio-{}", state.label()),
                "单选",
                true,
                style.clone(),
            )
            .state(state);
            let _ = radio.render();
            let icon = UiIconButton::new(
                format!("state-icon-{}", state.label()),
                "x",
                "图标",
                style.clone(),
            )
            .state(state);
            let _ = icon.render();
            let progress = UiProgress::new(0.5, style.clone()).state(state);
            let _ = progress.render();
        }
        let disabled = UiButton::new("disabled-probe", "禁用", style.clone()).disabled(true);
        assert!(!disabled.resolved_state_style().interactive);
        let selected = UiButton::new("selected-probe", "选中", style.clone()).selected(true);
        assert_eq!(
            selected.resolved_state_style().background,
            style.selected_background
        );
        let loading = UiButton::new("loading-probe", "加载中", style).state(UiState::Loading);
        assert!(loading.resolved_state_style().shows_progress);
    }

    #[test]
    fn components_build_headless_without_panicking() {
        let style = UiComponentStyle::default();
        let clicked = Rc::new(std::cell::Cell::new(0));
        let clicked_clone = Rc::clone(&clicked);
        let button = UiButton::new("probe-button", "确定", style.clone())
            .aria_label("确认按钮")
            .test_support()
            .on_click(move |_, _, _| clicked_clone.set(clicked_clone.get() + 1));
        let _ = button.render();
        let checkbox = UiCheckBox::new("probe-check", "已启用", true, style.clone())
            .aria_label("开关：已启用");
        let _ = checkbox.render();
        let radio = UiRadio::new("probe-radio", "选项", true, style.clone());
        let _ = radio.render();
        let combo = UiComboBox::new(
            "probe-choice",
            ["一", "二"],
            Some("二".to_string()),
            style.clone(),
        );
        let _ = combo.render();
        let banner = UiBanner::new("提示", UiTone::Info, style.clone());
        let _ = banner.render();
        let empty = UiEmptyState::new("暂无数据", style.clone()).description("说明");
        let _ = empty.render();
        let progress = UiProgress::new(0.5, style.clone()).label("50%");
        let _ = progress.render();
        let badge = UiBadge::new("新", UiTone::Info, style.clone());
        let _ = badge.render();
        let tabs = UiTabs::new("probe-tabs", ["A", "B"], 1, style.clone());
        let _ = tabs.render();
        let table = UiTable::new(["列"], vec![vec!["值".to_string()]], style.clone());
        let _ = table.render();
        let list = UiList::new("probe-list", ["行"], Some(0), style.clone());
        let _ = list.render();
        let tree = UiTree::new(
            "probe-tree",
            vec![UiTreeNode {
                label: "节点".into(),
                depth: 0,
                expanded: true,
            }],
            style.clone(),
        );
        let _ = tree.render();
        let _ = UiScrollPane::new(style.clone()).render();
        let _ = UiTooltip::new("提示", style.clone()).render();
        let _ = UiToast::new("已保存", UiTone::Success, style.clone()).render();
        let _ = UiSplitter::new(UiOrientation::Horizontal, style.clone()).render();
        let _ = UiIconButton::new("probe-icon", "x", "关闭", style.clone()).render();
        let _ = UiSplitButton::new(UiButton::new("probe-split", "运行", style), "▾").render();
    }
}
