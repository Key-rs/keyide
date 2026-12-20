//! 标题栏下拉弹层（IDEA-SHELL-01）：工程/分支/配置/运行配置/主页/新建会话选项共用
//! 一个锚定弹层组件。样式取当前主题 `Settings` 菜单令牌，渲染在 `deferred(anchored)`
//! 层；支持键盘上下/回车/Esc、鼠标外部点击关闭，选中后通过事件交宿主路由。

use gpui_kit::base::{A11yDisabledExt as _, TestSupportExt as _};
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, EventEmitter, FocusHandle, FontWeight, KeyDownEvent,
    MouseDownEvent, Pixels, Point, Render, SharedString, Window, anchored, deferred, div, point,
    px,
};
use gpui_kit::{
    InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _,
};

use crate::design::{
    TitleBarContent, current_icon, current_ide_theme, current_title_bar_content, current_ui_font,
};

const MENU_WIDTH: Pixels = px(260.0);
const ITEM_HEIGHT: Pixels = px(24.0);
const MENU_RADIUS: Pixels = px(8.0);
const MENU_PADDING: Pixels = px(4.0);
const ITEM_GAP: Pixels = px(2.0);

/// 标题栏可展开的下拉弹层种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleBarDropdownKind {
    Project,
    Branch,
    Home,
    Profile,
    RunConfig,
    NewChat,
    NewChatMenu,
}

impl TitleBarDropdownKind {
    /// 动作/持久化使用的稳定键。
    pub fn key(self) -> &'static str {
        match self {
            TitleBarDropdownKind::Project => "project",
            TitleBarDropdownKind::Branch => "branch",
            TitleBarDropdownKind::Home => "home",
            TitleBarDropdownKind::Profile => "profile",
            TitleBarDropdownKind::RunConfig => "run-config",
            TitleBarDropdownKind::NewChat => "new-chat",
            TitleBarDropdownKind::NewChatMenu => "new-chat-menu",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "project" => Some(TitleBarDropdownKind::Project),
            "branch" => Some(TitleBarDropdownKind::Branch),
            "home" => Some(TitleBarDropdownKind::Home),
            "profile" => Some(TitleBarDropdownKind::Profile),
            "run-config" => Some(TitleBarDropdownKind::RunConfig),
            "new-chat" => Some(TitleBarDropdownKind::NewChat),
            "new-chat-menu" => Some(TitleBarDropdownKind::NewChatMenu),
            _ => None,
        }
    }

    /// 弹层可访问名称。
    pub fn aria_label(self) -> &'static str {
        match self {
            TitleBarDropdownKind::Project => "工程菜单",
            TitleBarDropdownKind::Branch => "分支菜单",
            TitleBarDropdownKind::Home => "主页菜单",
            TitleBarDropdownKind::Profile => "配置菜单",
            TitleBarDropdownKind::RunConfig => "运行配置菜单",
            TitleBarDropdownKind::NewChat => "新建会话菜单",
            TitleBarDropdownKind::NewChatMenu => "新建会话选项菜单",
        }
    }

    /// 未接入下拉内容时的占位提示文案。
    fn placeholder_label(self) -> &'static str {
        match self {
            TitleBarDropdownKind::Project => "打开最近工程…",
            TitleBarDropdownKind::Branch => "创建新分支…",
            TitleBarDropdownKind::Home => "主页操作…",
            TitleBarDropdownKind::Profile => "管理配置…",
            TitleBarDropdownKind::RunConfig => "编辑运行配置…",
            TitleBarDropdownKind::NewChat => "新建会话",
            TitleBarDropdownKind::NewChatMenu => "其他会话选项…",
        }
    }
}

/// 标题栏下拉弹层条目（中性 DTO）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleBarDropdownItem {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
    pub checked: bool,
    pub disabled: bool,
    /// 禁用/占用的可见原因（排在条目右侧的次要说明）。
    pub hint: Option<String>,
}

impl TitleBarDropdownItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: None,
            checked: false,
            disabled: false,
            hint: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// 宿主未提供条目时的中性占位模型：当前值打勾 + 一个禁用占位项并写明原因。
pub fn default_title_bar_dropdown_items(
    kind: TitleBarDropdownKind,
    content: &TitleBarContent,
    project_name: &str,
) -> Vec<TitleBarDropdownItem> {
    let (current_id, current_label) = match kind {
        TitleBarDropdownKind::Project => ("current-project", project_name.to_string()),
        TitleBarDropdownKind::Branch => ("current-branch", content.default_branch.to_string()),
        TitleBarDropdownKind::Home => ("current-home", content.default_project_name.to_string()),
        TitleBarDropdownKind::Profile => ("current-profile", content.default_profile.to_string()),
        TitleBarDropdownKind::RunConfig => (
            "current-run-config",
            content.default_run_configuration.to_string(),
        ),
        TitleBarDropdownKind::NewChat | TitleBarDropdownKind::NewChatMenu => {
            return vec![
                TitleBarDropdownItem::new("placeholder", kind.placeholder_label())
                    .disabled(true)
                    .hint("尚未接入（占位）"),
            ];
        }
    };
    vec![
        TitleBarDropdownItem::new(current_id, current_label).checked(true),
        TitleBarDropdownItem::new("placeholder", kind.placeholder_label())
            .disabled(true)
            .hint("尚未接入（占位）"),
    ]
}

/// 下拉弹层选中/关闭事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TitleBarDropdownEvent {
    Selected {
        kind: TitleBarDropdownKind,
        id: String,
    },
    Closed,
}

struct OpenDropdown {
    kind: TitleBarDropdownKind,
    origin: Point<Pixels>,
    items: Vec<TitleBarDropdownItem>,
    selected: Option<usize>,
}

/// 标题栏下拉弹层实体：由 Workspace 持有并订阅事件路由到宿主。
pub struct TitleBarDropdown {
    focus_handle: FocusHandle,
    open: Option<OpenDropdown>,
    previous_focus: Option<FocusHandle>,
}

impl TitleBarDropdown {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            open: None,
            previous_focus: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn kind(&self) -> Option<TitleBarDropdownKind> {
        self.open.as_ref().map(|open| open.kind)
    }

    pub fn items(&self) -> &[TitleBarDropdownItem] {
        self.open
            .as_ref()
            .map(|open| open.items.as_slice())
            .unwrap_or(&[])
    }

    /// 当前键盘/悬停选中项下标。
    pub fn selected_index(&self) -> Option<usize> {
        self.open.as_ref().and_then(|open| open.selected)
    }

    /// 打开弹层：锚点在标题栏下缘（`anchor_x` 为触发控件左缘/点击点）。
    pub fn open(
        &mut self,
        kind: TitleBarDropdownKind,
        anchor_x: Pixels,
        items: Vec<TitleBarDropdownItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chrome_height = current_ide_theme(cx)
            .map(|theme| theme.active.chrome.title_bar_height)
            .unwrap_or(px(40.));
        let origin = point(anchor_x.max(px(8.)), chrome_height + px(2.));
        let selected = items.iter().position(|item| !item.disabled);
        if self.open.is_none() {
            self.previous_focus = window.focused(cx);
        }
        self.open = Some(OpenDropdown {
            kind,
            origin,
            items,
            selected,
        });
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.take().is_none() {
            return;
        }
        if let Some(previous) = self.previous_focus.take() {
            window.focus(&previous, cx);
        }
        cx.emit(TitleBarDropdownEvent::Closed);
        cx.notify();
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_ref() else {
            return;
        };
        let Some(item) = open.items.get(index).cloned() else {
            return;
        };
        if item.disabled {
            return;
        }
        let kind = open.kind;
        self.open = None;
        if let Some(previous) = self.previous_focus.take() {
            window.focus(&previous, cx);
        }
        cx.emit(TitleBarDropdownEvent::Selected { kind, id: item.id });
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let len = open.items.len() as isize;
        if len == 0 {
            return;
        }
        let current = open
            .selected
            .or_else(|| open.items.iter().position(|item| !item.disabled))
            .unwrap_or(0) as isize;
        for step in 1..=len {
            let index = (current + delta * step).rem_euclid(len) as usize;
            if !open.items[index].disabled {
                open.selected = Some(index);
                cx.notify();
                return;
            }
        }
    }

    fn on_mouse_down_out(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close(window, cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                self.close(window, cx);
                cx.stop_propagation();
            }
            "down" => {
                self.move_selection(1, cx);
                cx.stop_propagation();
            }
            "up" => {
                self.move_selection(-1, cx);
                cx.stop_propagation();
            }
            "enter" | "space" => {
                if let Some(index) = self.selected_index() {
                    self.activate(index, window, cx);
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}

impl EventEmitter<TitleBarDropdownEvent> for TitleBarDropdown {}

fn render_item(
    item: &TitleBarDropdownItem,
    index: usize,
    selected: bool,
    cx: &mut Context<TitleBarDropdown>,
) -> AnyElement {
    let Some(theme) = current_ide_theme(cx) else {
        return div().into_any_element();
    };
    let s = theme.active.settings.clone();
    let fg = if item.disabled { s.text_muted } else { s.text };
    let secondary = s.menu_secondary;
    let check: AnyElement = if item.checked {
        Icon::default()
            .data(&current_icon(cx, "checked"))
            .size(px(16.))
            .text_color(fg)
            .into_any_element()
    } else {
        div().size(px(16.)).into_any_element()
    };
    let trailing: Option<AnyElement> = if let Some(shortcut) = &item.shortcut {
        Some(
            div()
                .flex_none()
                .text_size(px(12.))
                .text_color(secondary)
                .child(SharedString::from(shortcut.clone()))
                .into_any_element(),
        )
    } else {
        item.hint.as_ref().map(|hint| {
            div()
                .flex_none()
                .text_size(px(11.))
                .text_color(secondary)
                .child(SharedString::from(hint.clone()))
                .into_any_element()
        })
    };
    let item_id = SharedString::from(format!("titlebar-dropdown-item-{}", item.id));
    let aria = match (&item.hint, item.disabled) {
        (Some(hint), true) => format!("{}（{}）", item.label, hint),
        _ => item.label.clone(),
    };
    let item_id_for_hover = index;
    div()
        .id(item_id)
        .aria_label(aria)
        .test_support()
        .h(ITEM_HEIGHT)
        .mx(px(4.))
        .px(px(8.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::NORMAL)
        .text_color(fg)
        .when(!item.disabled, |this| this.cursor_pointer())
        .when(!item.disabled, |this| {
            this.hover(|style| style.bg(s.row_hover_bg))
        })
        .when(selected && !item.disabled, |this| {
            this.bg(s.row_selected_bg)
        })
        .when(item.disabled, |this| this.opacity(0.6))
        .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
            if *hovered
                && let Some(open) = this.open.as_mut()
                && !open.items[item_id_for_hover].disabled
                && open.selected != Some(item_id_for_hover)
            {
                open.selected = Some(item_id_for_hover);
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.activate(index, window, cx);
        }))
        .child(
            div()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(check),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(SharedString::from(item.label.clone())),
        )
        .when_some(trailing, |this, trailing| this.child(trailing))
        .a11y_disabled(item.disabled)
        .into_any_element()
}

impl Render for TitleBarDropdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(open) = self.open.as_ref() else {
            return div().into_any_element();
        };
        let Some(theme) = current_ide_theme(cx) else {
            return div().into_any_element();
        };
        let s = theme.active.settings.clone();
        let origin = open.origin;
        let kind = open.kind;
        let selected = open.selected;
        let items: Vec<TitleBarDropdownItem> = open.items.clone();
        let rows: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(index, item)| render_item(item, index, selected == Some(index), cx))
            .collect();
        let panel = div()
            .id("titlebar-dropdown")
            .aria_label(kind.aria_label())
            .test_support()
            .occlude()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down_out(cx.listener(Self::on_mouse_down_out))
            .w(MENU_WIDTH)
            .py(MENU_PADDING)
            .flex()
            .flex_col()
            .gap(ITEM_GAP)
            .font_family(current_ui_font(cx))
            .rounded(MENU_RADIUS)
            .bg(s.menu_bg)
            .border_1()
            .border_color(s.menu_border)
            .children(rows);
        deferred(
            anchored()
                .position(origin)
                .snap_to_window_with_margin(px(8.))
                .child(panel),
        )
        .into_any_element()
    }
}

impl std::fmt::Debug for TitleBarDropdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TitleBarDropdown")
            .field("open", &self.open.as_ref().map(|open| open.kind))
            .finish()
    }
}

/// 当前标题栏内容快照的薄包装，供默认条目模型使用。
pub fn fallback_dropdown_items(
    kind: TitleBarDropdownKind,
    project_name: &str,
    cx: &App,
) -> Vec<TitleBarDropdownItem> {
    default_title_bar_dropdown_items(kind, &current_title_bar_content(cx), project_name)
}
