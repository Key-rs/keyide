//! 汉堡按钮展开的顶部菜单（IntelliJ `ExpandableMenu` + `MainMenuBar` 的 IDEA 像素版）。
//!
//! 平台行为（`_ref/intellij-community` `ExpandableMenu.kt` / `MainMenuButton.kt` 与本机
//! IDEA 2026.3.1 实测截图 `.scratch/user-exp-native.png`）：
//! - 点 ☰（`ShowMode` 非合并态）→ 展开横向菜单条（从 logo 右缘 44 起），并把第一组
//!   （文件(F)）的弹出菜单自动打开；
//! - 菜单条宽度 = 12 组标题自然宽度，右侧为 60% header 底色遮罩；再右侧的右簇在遮罩下保留；
//! - 弹出菜单：257 宽（含 1px 边框）、行高 26、分隔条 3（1px 线居中）、上下内边距 5、
//!   文本左缘 33（图标槽 16 起于 11、图标-文字间距 5）、快捷键/子菜单箭头右缘 16、
//!   12px 字号；`修复 IDE\n使缓存失效…` 等两行标题按 26 行距换行；
//! - Up/Down/Left/Right/Enter/Esc 与悬停切换；点外部或遮罩关闭整条展开菜单。

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ObjectFit,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Window, anchored, deferred, div, img, point, px,
};

use super::carrier::real_action;
use super::kernel::{ActionId, Place};
use super::tree::{self, Node};
use crate::design::{
    current_chrome, current_icon, current_ide_theme, current_title_bar, current_title_bar_gradient,
    open_gradient_params,
};

/// 遮罩不透明度：`ExpandableMenu.ALPHA = (255 * 0.6).toInt()`，用 header 底色叠 60%。
const SHADOW_ALPHA: f32 = 0.6;

/// 弹出菜单几何（`.scratch/user-exp-native.png` 逐像素实测）。
const POPUP_WIDTH: f32 = 257.;
const POPUP_TOP: f32 = 39.;
const POPUP_PAD_Y: f32 = 5.;
const POPUP_PAD_X_LEFT: f32 = 11.;
const POPUP_PAD_X_RIGHT: f32 = 16.;
const ROW_HEIGHT: f32 = 26.;
const SEPARATOR_HEIGHT: f32 = 3.;
const ICON_SLOT: f32 = 16.;
const ICON_GAP: f32 = 5.;
const MENU_TEXT_SIZE: f32 = 12.;

#[derive(Clone, Debug)]
struct RowItem {
    id: String,
    title: String,
    shortcut: Option<String>,
    icon: Option<String>,
    enabled: bool,
}

#[derive(Clone, Debug)]
enum RowKind {
    Item(RowItem),
    Submenu {
        title: String,
        icon: Option<String>,
        children: Vec<Row>,
    },
    Separator,
}

#[derive(Clone, Debug)]
struct Row {
    kind: RowKind,
}

#[derive(Clone, Debug)]
struct MenuSnapshot {
    title: SharedString,
    rows: Vec<Row>,
}

fn row_from_node(node: Node) -> Row {
    match node {
        Node::Separator => Row {
            kind: RowKind::Separator,
        },
        Node::Item {
            id,
            title,
            icon,
            shortcut,
            enabled,
            ..
        } => Row {
            kind: RowKind::Item(RowItem {
                id: id.as_str().to_string(),
                title: title.to_string(),
                shortcut: shortcut.map(|s| s.to_string()),
                icon: icon.map(|s| s.to_string()),
                enabled,
            }),
        },
        Node::Submenu {
            title,
            icon,
            children,
            ..
        } => Row {
            kind: RowKind::Submenu {
                title: title.to_string(),
                icon: icon.map(|s| s.to_string()),
                children: children.into_iter().map(row_from_node).collect(),
            },
        },
    }
}

fn snapshot(cx: &App) -> Vec<MenuSnapshot> {
    tree::tree(Place::MainMenu, cx)
        .into_iter()
        .filter_map(|node| match node {
            Node::Submenu {
                title, children, ..
            } => Some(MenuSnapshot {
                title,
                rows: children.into_iter().map(row_from_node).collect(),
            }),
            _ => None,
        })
        .collect()
}

fn lines_of(title: &str) -> usize {
    title.split('\n').count().max(1)
}

fn row_height(row: &Row) -> f32 {
    match &row.kind {
        RowKind::Separator => SEPARATOR_HEIGHT,
        RowKind::Item(item) => ROW_HEIGHT * lines_of(&item.title) as f32,
        RowKind::Submenu { title, .. } => ROW_HEIGHT * lines_of(title) as f32,
    }
}

fn selectable(rows: &[Row], ix: usize) -> bool {
    match &rows.get(ix).map(|r| &r.kind) {
        Some(RowKind::Item(item)) => item.enabled,
        Some(RowKind::Submenu { .. }) => true,
        _ => false,
    }
}

fn row_offset(rows: &[Row], target: usize) -> f32 {
    rows.iter().take(target).map(row_height).sum::<f32>()
}

/// 同一个菜单组件两种形态：`Overlay` = 点 ☰ 展开的临时菜单条；`Merged` = 直接嵌在标题栏里的
/// 合并主菜单条（常驻显示 12 组标题；点击标题弹菜单；点外/Esc 只关弹层不收起菜单条）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBarVariant {
    Overlay,
    Merged,
}

pub struct ExpandedMenu {
    variant: MenuBarVariant,
    expanded: bool,
    selected: Option<usize>,
    hover: Option<usize>,
    sub_open: Option<usize>,
    sub_hover: Option<usize>,
    in_submenu: bool,
    snapshot: Vec<MenuSnapshot>,
    focus_handle: FocusHandle,
    action_context: Option<FocusHandle>,
    /// 每个顶层菜单项在本帧布局里的左缘（窗口坐标），给弹出菜单的 `anchored().position` 用。
    item_lefts: Rc<RefCell<Vec<Pixels>>>,
    _subscription: Option<Subscription>,
}

impl ExpandedMenu {
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self {
            variant: MenuBarVariant::Overlay,
            expanded: false,
            selected: None,
            hover: None,
            sub_open: None,
            sub_hover: None,
            in_submenu: false,
            snapshot: Vec::new(),
            focus_handle: cx.focus_handle(),
            action_context: None,
            item_lefts: Rc::new(RefCell::new(Vec::new())),
            _subscription: None,
        })
    }

    /// 合并主菜单条实体（`TitleBarMode::Merged` 用）：常驻显示标题，弹层状态与展开态共用。
    pub fn new_merged(cx: &mut App) -> Entity<Self> {
        let initial = if cx.try_global::<super::kernel::ActionRegistry>().is_some() {
            snapshot(cx)
        } else {
            Vec::new()
        };
        cx.new(move |cx| Self {
            variant: MenuBarVariant::Merged,
            expanded: true,
            selected: None,
            hover: None,
            sub_open: None,
            sub_hover: None,
            in_submenu: false,
            snapshot: initial,
            focus_handle: cx.focus_handle(),
            action_context: None,
            item_lefts: Rc::new(RefCell::new(Vec::new())),
            _subscription: None,
        })
    }

    pub fn is_merged(&self) -> bool {
        self.variant == MenuBarVariant::Merged
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// 点 ☰：未展开 → 打开并自动展开第一组菜单；已展开 → 收起。
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.expanded {
            self.close(window, cx);
        } else {
            self.expanded = true;
            self.open(0, window, cx);
            cx.notify();
        }
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.variant == MenuBarVariant::Merged {
            if self.selected.is_none() && self.hover.is_none() {
                return;
            }
            self.selected = None;
            self.hover = None;
            self.sub_open = None;
            self.sub_hover = None;
            self.in_submenu = false;
            if let Some(context) = self.action_context.take()
                && !self.focus_handle.contains_focused(window, cx)
            {
                window.focus(&context, cx);
            }
            cx.notify();
            return;
        }
        if !self.expanded && self.selected.is_none() {
            return;
        }
        self.expanded = false;
        self.selected = None;
        self.hover = None;
        self.sub_open = None;
        self.sub_hover = None;
        self.in_submenu = false;
        if let Some(context) = self.action_context.take()
            && !self.focus_handle.contains_focused(window, cx)
        {
            window.focus(&context, cx);
        }
        cx.notify();
    }

    fn toggle_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected == Some(index) {
            self.close(window, cx);
        } else if self.expanded {
            self.open(index, window, cx);
            cx.notify();
        }
    }

    fn hover_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.expanded && self.selected.is_some() && self.selected != Some(index) {
            self.open(index, window, cx);
            cx.notify();
        }
    }

    fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.variant == MenuBarVariant::Overlay || self.snapshot.is_empty() {
            self.snapshot = snapshot(cx);
        }
        if index >= self.snapshot.len() {
            self.close(window, cx);
            return;
        }
        if self.action_context.is_none() && self.selected.is_none() {
            self.action_context = window.focused(cx);
        }
        self.selected = Some(index);
        self.hover = None;
        self.sub_open = None;
        self.sub_hover = None;
        self.in_submenu = false;
        self.focus_handle.focus(window, cx);
    }

    fn set_hover(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.hover != Some(index) || self.sub_open.is_some() || self.in_submenu {
            self.hover = Some(index);
            self.sub_open = None;
            self.sub_hover = None;
            self.in_submenu = false;
            cx.notify();
        }
    }

    fn set_sub_hover(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.sub_hover != Some(index) {
            self.sub_hover = Some(index);
            self.in_submenu = true;
            cx.notify();
        }
    }

    fn open_submenu(&mut self, row_ix: usize, cx: &mut Context<Self>) -> bool {
        let Some(sel) = self.selected else {
            return false;
        };
        let Some(rows) = self.snapshot.get(sel).map(|m| &m.rows) else {
            return false;
        };
        let Some(RowKind::Submenu { children, .. }) = rows.get(row_ix).map(|r| &r.kind) else {
            return false;
        };
        if children.is_empty() {
            return false;
        }
        let first = (0..children.len()).find(|ix| selectable(children, *ix));
        self.hover = Some(row_ix);
        self.sub_open = Some(row_ix);
        self.sub_hover = first;
        self.in_submenu = first.is_some();
        cx.notify();
        true
    }

    fn activate_row(&mut self, row_ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sel) = self.selected else {
            return;
        };
        let Some(row) = self
            .snapshot
            .get(sel)
            .and_then(|m| m.rows.get(row_ix))
            .cloned()
        else {
            return;
        };
        match row.kind {
            RowKind::Separator => {}
            RowKind::Item(item) => {
                if !item.enabled {
                    return;
                }
                self.dispatch_leaf(&item.id, window, cx);
            }
            RowKind::Submenu { .. } => {
                if !self.open_submenu(row_ix, cx) {
                    self.hover = Some(row_ix);
                    cx.notify();
                }
            }
        }
    }

    fn popup_height(rows: &[Row], window_height: f32, top: f32) -> f32 {
        let natural = 2. + 2. * POPUP_PAD_Y + rows.iter().map(row_height).sum::<f32>();
        natural.min((window_height - top - 8.).max(120.))
    }

    /// 主弹层矩形（窗口坐标）：点外面才关闭，点弹层内的灰行/空白不关闭。
    fn popup_x(&self) -> f32 {
        self.selected
            .and_then(|sel| self.item_lefts.borrow().get(sel).copied())
            .map(f32::from)
            .unwrap_or(44.)
    }

    fn inside_popup(&self, x: f32, y: f32, window_height: f32) -> bool {
        let Some(sel) = self.selected else {
            return false;
        };
        let Some(rows) = self.snapshot.get(sel).map(|m| &m.rows) else {
            return false;
        };
        let px0 = self.popup_x();
        let h = Self::popup_height(rows, window_height, POPUP_TOP);
        if x >= px0 && x <= px0 + POPUP_WIDTH && y >= POPUP_TOP && y <= POPUP_TOP + h {
            return true;
        }
        if let Some(open_ix) = self.sub_open
            && let Some(Row {
                kind: RowKind::Submenu { children, .. },
                ..
            }) = rows.get(open_ix)
            && !children.is_empty()
        {
            let sx0 = px0 + POPUP_WIDTH - 2.;
            let sy0 = POPUP_TOP + 1. + POPUP_PAD_Y + row_offset(rows, open_ix);
            let sh = Self::popup_height(children, window_height, sy0);
            if x >= sx0 && x <= sx0 + POPUP_WIDTH && y >= sy0 && y <= sy0 + sh {
                return true;
            }
        }
        false
    }

    fn on_mouse_down_out(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wh = f32::from(window.viewport_size().height);
        let x = f32::from(event.position.x);
        let y = f32::from(event.position.y);
        if self.inside_popup(x, y, wh) {
            return;
        }
        self.close(window, cx);
    }

    fn activate_sub_row(&mut self, child_ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sel) = self.selected else {
            return;
        };
        let Some(open_ix) = self.sub_open else {
            return;
        };
        let Some(row) = self
            .snapshot
            .get(sel)
            .and_then(|m| m.rows.get(open_ix))
            .cloned()
        else {
            return;
        };
        let RowKind::Submenu { children, .. } = row.kind else {
            return;
        };
        let Some(child) = children.get(child_ix).cloned() else {
            return;
        };
        match child.kind {
            RowKind::Item(item) if item.enabled => {
                self.dispatch_leaf(&item.id, window, cx);
            }
            RowKind::Submenu { .. } => {
                self.sub_hover = Some(child_ix);
                cx.notify();
            }
            _ => {}
        }
    }

    fn dispatch_leaf(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let action = real_action(&ActionId::new(id), cx);
        window.dispatch_action(action, cx);
        self.close(window, cx);
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(sel) = self.selected else {
            return;
        };
        let Some(rows) = self.snapshot.get(sel).map(|m| &m.rows) else {
            return;
        };
        let len = rows.len();
        if len == 0 {
            return;
        }
        let current = if self.in_submenu {
            self.sub_hover
        } else {
            self.hover
        };
        if self.in_submenu {
            let Some(open_ix) = self.sub_open else {
                return;
            };
            let Some(RowKind::Submenu { children, .. }) = rows.get(open_ix).map(|r| &r.kind) else {
                return;
            };
            let next = step_index(children, current, delta);
            if next.is_some() {
                self.sub_hover = next;
                cx.notify();
            }
            return;
        }
        let next = step_index(rows, current, delta);
        if let Some(ix) = next {
            self.hover = Some(ix);
            self.sub_open = None;
            self.sub_hover = None;
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                if self.in_submenu {
                    self.in_submenu = false;
                    self.sub_open = None;
                    self.sub_hover = None;
                    cx.notify();
                } else {
                    self.close(window, cx);
                }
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
            "right" => {
                if !self.in_submenu
                    && let Some(ix) = self.hover
                {
                    self.open_submenu(ix, cx);
                }
                cx.stop_propagation();
            }
            "left" => {
                if self.in_submenu {
                    self.in_submenu = false;
                    self.sub_open = None;
                    self.sub_hover = None;
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "enter" => {
                if self.in_submenu {
                    if let Some(ix) = self.sub_hover {
                        self.activate_sub_row(ix, window, cx);
                    }
                } else if let Some(ix) = self.hover {
                    self.activate_row(ix, window, cx);
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}

fn step_index(rows: &[Row], current: Option<usize>, delta: isize) -> Option<usize> {
    let len = rows.len() as isize;
    if len == 0 {
        return None;
    }
    let start = match current {
        Some(ix) => ix as isize,
        None if delta >= 0 => -1,
        None => len,
    };
    let mut probe = start;
    for _ in 0..len {
        probe = (probe + delta).rem_euclid(len);
        let ix = probe as usize;
        if selectable(rows, ix) {
            return Some(ix);
        }
    }
    None
}

/// 菜单行的渲染结果（主弹层与子菜单共用）。
fn render_rows(
    rows: &[Row],
    hover: Option<usize>,
    enabled_scope: bool,
    cx: &mut Context<ExpandedMenu>,
) -> Vec<AnyElement> {
    let Some(theme) = current_ide_theme(cx) else {
        return Vec::new();
    };
    let s = theme.active.settings.clone();
    let mut out = Vec::with_capacity(rows.len());
    let mut sep_ix = 0usize;
    for (ix, row) in rows.iter().enumerate() {
        match &row.kind {
            RowKind::Separator => {
                out.push(
                    div()
                        .id(SharedString::from(format!("keyide-menu-sep-{sep_ix}")))
                        .test_support()
                        .h(px(SEPARATOR_HEIGHT))
                        .w_full()
                        .flex()
                        .items_center()
                        .child(div().h(px(1.)).w_full().bg(s.menu_border))
                        .into_any_element(),
                );
                sep_ix += 1;
            }
            RowKind::Item(item) => {
                let selected = enabled_scope && hover == Some(ix) && item.enabled;
                let text_color = if item.enabled {
                    s.text
                } else {
                    s.menu_secondary.opacity(0.78)
                };
                let icon_color = if item.enabled {
                    s.icon
                } else {
                    s.menu_secondary.opacity(0.72)
                };
                let icon_el: AnyElement = match &item.icon {
                    Some(key) if !key.is_empty() => {
                        let bytes = current_icon(cx, key);
                        Icon::default()
                            .data(bytes.as_ref())
                            .size(px(ICON_SLOT))
                            .text_color(icon_color)
                            .into_any_element()
                    }
                    _ => div().size(px(ICON_SLOT)).into_any_element(),
                };
                let title_el = render_title(&item.title, text_color);
                let row_el = div()
                    .id(SharedString::from(format!(
                        "keyide-menu-row-{}-{}",
                        if enabled_scope { "main" } else { "sub" },
                        ix
                    )))
                    .aria_label(item.title.clone())
                    .test_support()
                    .h(px(ROW_HEIGHT * lines_of(&item.title) as f32))
                    .w_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .pl(px(POPUP_PAD_X_LEFT))
                    .pr(px(POPUP_PAD_X_RIGHT))
                    .gap(px(ICON_GAP))
                    .text_size(px(MENU_TEXT_SIZE))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(text_color)
                    .whitespace_nowrap()
                    .when(selected, |this| this.bg(s.row_hover_bg))
                    .child(
                        div()
                            .size(px(ICON_SLOT))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon_el),
                    )
                    .child(title_el)
                    .when_some(item.shortcut.clone(), |this, shortcut| {
                        this.child(
                            div()
                                .ml_auto()
                                .flex_none()
                                .text_size(px(MENU_TEXT_SIZE))
                                .text_color(s.menu_secondary)
                                .child(shortcut),
                        )
                    });
                let row_el = if item.enabled {
                    let on_hover = cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            if enabled_scope {
                                this.set_hover(ix, cx);
                            } else {
                                this.set_sub_hover(ix, cx);
                            }
                        }
                    });
                    let on_click = cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if enabled_scope {
                            this.activate_row(ix, window, cx);
                        } else {
                            this.activate_sub_row(ix, window, cx);
                        }
                    });
                    row_el
                        .cursor_pointer()
                        .on_hover(on_hover)
                        .on_click(on_click)
                } else {
                    row_el
                };
                out.push(row_el.into_any_element());
            }
            RowKind::Submenu {
                title,
                icon,
                children,
                ..
            } => {
                let selected = enabled_scope && hover == Some(ix);
                let icon_el: AnyElement = match icon {
                    Some(key) if !key.is_empty() => {
                        let bytes = current_icon(cx, key);
                        Icon::default()
                            .data(bytes.as_ref())
                            .size(px(ICON_SLOT))
                            .text_color(s.icon)
                            .into_any_element()
                    }
                    _ => div().size(px(ICON_SLOT)).into_any_element(),
                };
                let arrow_bytes = current_icon(cx, "chevronRight");
                let arrow = Icon::default()
                    .data(arrow_bytes.as_ref())
                    .size(px(14.))
                    .text_color(s.menu_secondary);
                let dynamic = children.is_empty();
                let row_el = div()
                    .id(SharedString::from(format!(
                        "keyide-menu-row-{}-{}",
                        if enabled_scope { "main" } else { "sub" },
                        ix
                    )))
                    .aria_label(title.clone())
                    .test_support()
                    .h(px(ROW_HEIGHT * lines_of(title) as f32))
                    .w_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .pl(px(POPUP_PAD_X_LEFT))
                    .pr(px(POPUP_PAD_X_RIGHT))
                    .gap(px(ICON_GAP))
                    .text_size(px(MENU_TEXT_SIZE))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(s.text)
                    .whitespace_nowrap()
                    .when(selected, |this| this.bg(s.row_hover_bg))
                    .child(
                        div()
                            .size(px(ICON_SLOT))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon_el),
                    )
                    .child(render_title(title, s.text))
                    .child(div().ml_auto().flex_none().child(arrow));
                let row_el = if dynamic {
                    row_el.on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            if enabled_scope {
                                this.set_hover(ix, cx);
                            } else {
                                this.set_sub_hover(ix, cx);
                            }
                        }
                    }))
                } else {
                    let on_hover = cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            if enabled_scope {
                                this.set_hover(ix, cx);
                                this.open_submenu(ix, cx);
                            } else {
                                this.set_sub_hover(ix, cx);
                            }
                        }
                    });
                    let on_click = cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if enabled_scope {
                            this.activate_row(ix, window, cx);
                        } else if let Some(open_ix) = this.sub_open {
                            let _ = open_ix;
                            this.set_sub_hover(ix, cx);
                            window.prevent_default();
                        }
                    });
                    row_el
                        .cursor_pointer()
                        .on_hover(on_hover)
                        .on_click(on_click)
                };
                out.push(row_el.into_any_element());
            }
        }
    }
    out
}

fn render_title(title: &str, color: gpui_kit::Hsla) -> AnyElement {
    if !title.contains('\n') {
        return div()
            .flex_1()
            .min_w_0()
            .child(title.to_string())
            .into_any_element();
    }
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .text_color(color)
        .children(title.split('\n').map(|line| {
            div()
                .h(px(ROW_HEIGHT))
                .flex()
                .items_center()
                .whitespace_nowrap()
                .child(line.to_string())
        }))
        .into_any_element()
}

impl Render for ExpandedMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let merged = self.variant == MenuBarVariant::Merged;
        if !merged && !self.expanded {
            return div().size_full().into_any_element();
        }
        let Some(bar) = current_title_bar(cx) else {
            return div().size_full().into_any_element();
        };
        let Some(chrome) = current_chrome(cx) else {
            return div().size_full().into_any_element();
        };
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full().into_any_element();
        };
        let s = theme.active.settings.clone();
        let height = chrome.title_bar_height;
        let overlay_left = bar.logo_inset + bar.logo_size + bar.header_gap;
        let params = open_gradient_params(&bar, height);
        let backdrop = img(Arc::new(current_title_bar_gradient(cx, params)))
            .absolute()
            .top_0()
            .left(-overlay_left)
            .w(bar.open_gradient_left + bar.gradient_width)
            .h(height)
            .object_fit(ObjectFit::Fill);
        let titles: Vec<SharedString> = self.snapshot.iter().map(|m| m.title.clone()).collect();
        let selected = self.selected;
        let item_lefts = self.item_lefts.clone();
        let window_height = f32::from(window.viewport_size().height);

        let menu_strip = div()
            .id(if merged {
                "keyide-merged-menu-items"
            } else {
                "keyide-expanded-menu"
            })
            .test_support()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h_full()
            .when(!merged, |this| {
                this.overflow_hidden()
                    .pr(bar.menu_panel_extra)
                    .border_r(bar.separator_width)
                    .border_color(bar.background)
                    .bg(bar.background)
                    .child(backdrop)
            })
            .children(titles.into_iter().enumerate().map(|(ix, title)| {
                let lefts = item_lefts.clone();
                let is_selected = selected == Some(ix);
                div()
                    .id(ix)
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(bar.button_size)
                    .px(bar.menu_item_padding_x)
                    .rounded(bar.button_radius)
                    .hover(|style| style.bg(bar.hover))
                    .when(is_selected, |this| this.bg(bar.hover))
                    .text_size(bar.menu_font_size)
                    .text_color(bar.foreground)
                    .whitespace_nowrap()
                    .child(title)
                    .child(
                        gpui_kit::canvas(
                            move |bounds, _, _| {
                                let mut lefts = lefts.borrow_mut();
                                if lefts.len() <= ix {
                                    lefts.resize(ix + 1, px(0.));
                                }
                                lefts[ix] = bounds.origin.x;
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                        if *hovered {
                            this.hover_menu(ix, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.toggle_menu(ix, window, cx);
                        }),
                    )
            }));

        let mut popup_layers: Vec<AnyElement> = Vec::new();
        if let Some(sel) = selected
            && let Some(menu) = self.snapshot.get(sel).cloned()
        {
            let popup_x = self
                .item_lefts
                .borrow()
                .get(sel)
                .copied()
                .map(f32::from)
                .unwrap_or(f32::from(overlay_left));
            let max_h = (window_height - POPUP_TOP - 8.).max(120.);
            let rows = render_rows(&menu.rows, self.hover, true, cx);
            let popup = div()
                .id("keyide-menu-popup")
                .test_support()
                .aria_label(menu.title.clone())
                .w(px(POPUP_WIDTH))
                .max_h(px(max_h))
                .flex()
                .flex_col()
                .py(px(POPUP_PAD_Y))
                .bg(s.menu_bg)
                .border_1()
                .border_color(s.menu_border)
                .rounded(px(8.))
                .overflow_y_scroll()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .children(rows)
                .into_any_element();
            popup_layers.push(
                deferred(
                    anchored()
                        .position(point(px(popup_x), px(POPUP_TOP)))
                        .snap_to_window_with_margin(px(8.))
                        .child(popup),
                )
                .into_any_element(),
            );

            // 第二级子菜单：右缘贴主弹层右侧，纵向对齐触发行的内容顶部。
            if let Some(open_ix) = self.sub_open
                && let Some(Row {
                    kind:
                        RowKind::Submenu {
                            children,
                            title: sub_title,
                            ..
                        },
                }) = menu.rows.get(open_ix).cloned()
                && !children.is_empty()
            {
                let sub_x = popup_x + POPUP_WIDTH - 2.;
                let sub_y = POPUP_TOP + 1. + POPUP_PAD_Y + row_offset(&menu.rows, open_ix);
                let sub_max_h = (window_height - sub_y - 8.).max(120.);
                let sub_rows = render_rows(&children, self.sub_hover, false, cx);
                let sub_popup = div()
                    .id("keyide-menu-submenu-popup")
                    .test_support()
                    .aria_label(sub_title)
                    .w(px(POPUP_WIDTH))
                    .max_h(px(sub_max_h))
                    .flex()
                    .flex_col()
                    .py(px(POPUP_PAD_Y))
                    .bg(s.menu_bg)
                    .border_1()
                    .border_color(s.menu_border)
                    .rounded(px(8.))
                    .overflow_y_scroll()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .children(sub_rows)
                    .into_any_element();
                popup_layers.push(
                    deferred(
                        anchored()
                            .position(point(px(sub_x), px(sub_y)))
                            .snap_to_window_with_margin(px(8.))
                            .child(sub_popup),
                    )
                    .into_any_element(),
                );
            }
        }

        if merged {
            return div()
                .id("keyide-merged-menu")
                .test_support()
                .relative()
                .flex()
                .items_center()
                .h_full()
                .track_focus(&self.focus_handle)
                .on_key_down(cx.listener(Self::on_key_down))
                .on_mouse_down_out(cx.listener(Self::on_mouse_down_out))
                .child(menu_strip)
                .children(popup_layers)
                .into_any_element();
        }
        div()
            .id("keyide-expanded-overlay")
            .test_support()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down_out(cx.listener(Self::on_mouse_down_out))
            .flex()
            .size_full()
            .child(menu_strip)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .bg(bar.background.opacity(SHADOW_ALPHA))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.close(window, cx);
                        }),
                    ),
            )
            .children(popup_layers)
            .into_any_element()
    }
}

impl ExpandedMenu {
    pub fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    pub fn hovered_index(&self) -> Option<usize> {
        self.hover
    }

    pub fn open_submenu_index(&self) -> Option<usize> {
        self.sub_open
    }

    pub fn submenu_hovered_index(&self) -> Option<usize> {
        self.sub_hover
    }
}
