//! 竖条溢出“更多”弹层（IDEA-SHELL-05）：当竖条格子超出可用高度时，尾部面板收入
//! 弹层列表；选中项直接派发 `FocusToolWindow` 打开对应工具窗。

use gpui_kit::base::{A11yDisabledExt as _, TestSupportExt as _};
use gpui_kit::component::Icon;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FocusHandle, FontWeight, KeyDownEvent, MouseDownEvent, Pixels,
    Point, Render, SharedString, Window, anchored, deferred, div, px,
};
use gpui_kit::{
    InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _,
};

use crate::actions::builtin::FocusToolWindow;
use crate::design::{current_icon, current_ide_theme, current_ui_font};
use crate::panels::PanelName;

const MENU_WIDTH: Pixels = px(220.0);
const ITEM_HEIGHT: Pixels = px(24.0);
const MENU_RADIUS: Pixels = px(8.0);
const MENU_PADDING: Pixels = px(4.0);
const ITEM_GAP: Pixels = px(2.0);

/// 溢出的竖条面板条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailMoreItem {
    pub name: PanelName,
    pub title: String,
    pub shown: bool,
    pub disabled: bool,
    pub hint: Option<String>,
}

impl RailMoreItem {
    pub fn new(name: PanelName, title: impl Into<String>) -> Self {
        Self {
            name,
            title: title.into(),
            shown: false,
            disabled: false,
            hint: None,
        }
    }

    pub fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }

    pub fn disabled(mut self, disabled: bool, hint: impl Into<String>) -> Self {
        self.disabled = disabled;
        self.hint = disabled.then(|| hint.into());
        self
    }
}

/// 竖条溢出弹层事件（条目选择通过动作直接派发，事件仅用于宿主观察）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RailMoreEvent {
    Closed,
}

struct OpenRailMore {
    placement: DockPlacement,
    origin: Point<Pixels>,
    items: Vec<RailMoreItem>,
    selected: Option<usize>,
}

/// 竖条“更多”弹层实体：由 Workspace 持有并渲染在竖条列之后。
pub struct RailMoreMenu {
    focus_handle: FocusHandle,
    open: Option<OpenRailMore>,
    previous_focus: Option<FocusHandle>,
}

impl RailMoreMenu {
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

    pub fn placement(&self) -> Option<DockPlacement> {
        self.open.as_ref().map(|open| open.placement)
    }

    pub fn items(&self) -> &[RailMoreItem] {
        self.open
            .as_ref()
            .map(|open| open.items.as_slice())
            .unwrap_or(&[])
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.open.as_ref().and_then(|open| open.selected)
    }

    /// 打开弹层：`anchor` 为窗口坐标锚点（靠近触发按钮，自动夹取到窗口内）。
    pub fn open(
        &mut self,
        placement: DockPlacement,
        anchor: Point<Pixels>,
        items: Vec<RailMoreItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = items.iter().position(|item| !item.disabled);
        if self.open.is_none() {
            self.previous_focus = window.focused(cx);
        }
        self.open = Some(OpenRailMore {
            placement,
            origin: anchor,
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
        cx.emit(RailMoreEvent::Closed);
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
        if let Some(previous) = self.previous_focus.take() {
            window.focus(&previous, cx);
        }
        self.open = None;
        window.dispatch_action(Box::new(FocusToolWindow(item.name)), cx);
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

impl gpui_kit::EventEmitter<RailMoreEvent> for RailMoreMenu {}

fn render_item(
    item: &RailMoreItem,
    index: usize,
    selected: bool,
    cx: &mut Context<RailMoreMenu>,
) -> AnyElement {
    let Some(theme) = current_ide_theme(cx) else {
        return div().into_any_element();
    };
    let s = theme.active.settings.clone();
    let fg = if item.disabled { s.text_muted } else { s.text };
    let check: AnyElement = if item.shown {
        Icon::default()
            .data(&current_icon(cx, "checked"))
            .size(px(16.))
            .text_color(fg)
            .into_any_element()
    } else {
        div().size(px(16.)).into_any_element()
    };
    let hint = item.hint.as_ref().map(|hint| {
        div()
            .flex_none()
            .text_size(px(11.))
            .text_color(s.menu_secondary)
            .child(SharedString::from(hint.clone()))
    });
    let aria = match (&item.hint, item.disabled) {
        (Some(hint), true) => format!("{}（{}）", item.title, hint),
        _ => item.title.clone(),
    };
    div()
        .id(SharedString::from(format!(
            "rail-more-item-{}",
            item.name.0
        )))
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
                && !open.items[index].disabled
                && open.selected != Some(index)
            {
                open.selected = Some(index);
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
                .child(SharedString::from(item.title.clone())),
        )
        .when_some(hint, |this, hint| this.child(hint))
        .a11y_disabled(item.disabled)
        .into_any_element()
}

impl Render for RailMoreMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(open) = self.open.as_ref() else {
            return div().into_any_element();
        };
        let Some(theme) = current_ide_theme(cx) else {
            return div().into_any_element();
        };
        let s = theme.active.settings.clone();
        let origin = open.origin;
        let placement = open.placement;
        let selected = open.selected;
        let items = open.items.clone();
        let rows: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(index, item)| render_item(item, index, selected == Some(index), cx))
            .collect();
        let label = match placement {
            DockPlacement::Left => "左侧竖条更多工具窗口",
            DockPlacement::Right => "右侧竖条更多工具窗口",
            DockPlacement::Bottom => "底部竖条更多工具窗口",
            DockPlacement::Center => "更多工具窗口",
        };
        let panel = div()
            .id("rail-more-menu")
            .aria_label(label)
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

impl std::fmt::Debug for RailMoreMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RailMoreMenu")
            .field("open", &self.open.as_ref().map(|open| open.placement))
            .finish()
    }
}
