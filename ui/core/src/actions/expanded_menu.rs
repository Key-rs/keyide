//! 汉堡按钮展开的顶部菜单（IntelliJ `ExpandableMenu` + `MainMenuBar` 的 IDEA 像素版）。
//!
//! 平台行为（`_ref/intellij-community` `ExpandableMenu.kt` / `MainMenuButton.kt` 与本机
//! IDEA 2026.3.1 实测截图 `.scratch/user-exp-native.png`）：
//! - 点 ☰（`ShowMode` 非合并态）→ 展开横向菜单条（从 logo 右缘 44 起），并把第一组
//!   （文件(F)）的弹出菜单自动打开；
//! - 菜单条宽度 = 12 组标题自然宽度，右侧为 60% header 底色遮罩；再右侧的右簇在遮罩下保留；
//! - 弹层宽度按产品实测基准和菜单内容测量；行高 26、分隔条 3、上下内边距 5、
//!   文本左缘 33（图标槽 16 起于 11、图标-文字间距 5）、快捷键/子菜单箭头右缘 16、
//!   12px 字号，多行标题按 26 行距换行；
//! - Up/Down/Left/Right/Enter/Esc 与悬停切换；点外部或遮罩关闭整条展开菜单。

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, FontWeight,
    HighlightStyle, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ObjectFit, ParentElement as _, Pixels, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, StyledText, Subscription,
    TextRun, UnderlineStyle, Window, anchored, deferred, div, font, img, point, px,
};

use super::carrier::real_action;
use super::kernel::{ActionId, action_catalog_provider};
use super::tree::{self, Node};
use crate::design::icons::current_icon_image;
use crate::design::{
    current_chrome, current_icon, current_ide_theme, current_title_bar, current_title_bar_gradient,
    current_ui_font, open_gradient_params,
};

/// 遮罩不透明度：`ExpandableMenu.ALPHA = (255 * 0.6).toInt()`，用 header 底色叠 60%。
const SHADOW_ALPHA: f32 = 0.6;

/// 弹出菜单几何（`.scratch/user-exp-native.png` 逐像素实测）。
const POPUP_WIDTH: f32 = 257.;
const SUBMENU_MIN_WIDTH: f32 = 152.;
const SHORTCUT_GAP: f32 = 12.;
const POPUP_TOP: f32 = 39.;
const HOME_POPUP_TOP: f32 = 40.;
const POPUP_PAD_Y: f32 = 5.;
const POPUP_PAD_X_LEFT: f32 = 11.;
const POPUP_PAD_X_RIGHT: f32 = 16.;
const ROW_HEIGHT: f32 = 26.;
const SEPARATOR_HEIGHT: f32 = 3.;
const ICON_SLOT: f32 = 16.;
const ICON_GAP: f32 = 5.;
const MENU_TEXT_SIZE: f32 = 12.;
/// 弹层离窗口边缘的最小留白（防裁剪；子菜单右侧/底部放不下时翻转/上移）。
const WINDOW_MARGIN: f32 = 8.;
/// `path` 中“该级子菜单已打开但没有任何可选/悬停行”的占位（例如子菜单子项全是
/// IDEA 一致的禁用 Stub 行时仍要展开子菜单）。
const NO_HOVER: usize = usize::MAX;

#[derive(Clone, Debug)]
struct RowItem {
    id: String,
    title: MenuLabel,
    shortcut: Option<SharedString>,
    icon: Option<SharedString>,
    enabled: bool,
    checked: bool,
}

#[derive(Clone, Debug)]
enum RowKind {
    Item(RowItem),
    Submenu {
        title: MenuLabel,
        icon: Option<SharedString>,
        enabled: bool,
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
    title: MenuLabel,
    rows: Vec<Row>,
    width: f32,
    measured_submenus: bool,
}

#[derive(Clone, Debug)]
struct MenuLabel {
    text: SharedString,
    mnemonic: Option<Range<usize>>,
}

impl MenuLabel {
    fn new(raw: SharedString) -> Self {
        let mut mnemonic = None;
        let text = if raw.contains(['_', '&']) {
            let mut text = String::with_capacity(raw.len());
            let mut iter = raw.chars().peekable();
            while let Some(c) = iter.next() {
                if matches!(c, '_' | '&') {
                    if iter.peek() == Some(&c) {
                        iter.next();
                    } else if let Some(next) = iter.next_if(|next| next.is_ascii_alphanumeric()) {
                        mnemonic.get_or_insert(text.len()..text.len() + next.len_utf8());
                        text.push(next);
                        continue;
                    }
                }
                text.push(c);
            }
            text.into()
        } else {
            raw
        };
        if mnemonic.is_none()
            && let Some(index) = text.rfind('(')
            && let Some(&[b'(', key, b')']) = text.as_bytes().get(index..index + 3)
            && key.is_ascii_alphabetic()
        {
            mnemonic = Some(index + 1..index + 2);
        }
        Self { text, mnemonic }
    }

    fn key(&self) -> Option<u8> {
        self.mnemonic
            .as_ref()
            .map(|r| self.text.as_bytes()[r.start].to_ascii_lowercase())
    }

    fn element(&self) -> StyledText {
        StyledText::new(self.text.clone()).with_highlights(self.mnemonic.iter().cloned().map(
            |range| {
                (
                    range,
                    HighlightStyle {
                        underline: Some(UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )
            },
        ))
    }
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
            checked,
            ..
        } => Row {
            kind: RowKind::Item(RowItem {
                id: id.as_str().to_string(),
                title: MenuLabel::new(title),
                shortcut,
                icon,
                enabled,
                checked,
            }),
        },
        Node::Submenu {
            title,
            icon,
            children,
            enabled,
            ..
        } => Row {
            kind: RowKind::Submenu {
                title: MenuLabel::new(title),
                icon,
                enabled,
                children: children.into_iter().map(row_from_node).collect(),
            },
        },
    }
}

fn node_id(node: &Node) -> Option<&str> {
    match node {
        Node::Item { id, .. } | Node::Submenu { id, .. } => Some(id.as_str()),
        Node::Separator => None,
    }
}

fn snapshot(home: bool, cx: &App) -> Vec<MenuSnapshot> {
    let catalog = action_catalog_provider(cx);
    tree::main_menu(cx)
        .into_iter()
        .filter_map(|node| {
            let Node::Submenu {
                id,
                title,
                mut children,
                ..
            } = node
            else {
                return None;
            };
            let layout = catalog.as_ref().map_or(Default::default(), |catalog| {
                catalog.main_menu_layout(&id, home)
            });
            if let Some(sections) = layout.sections {
                if sections.is_empty() {
                    return None;
                }
                let mut ordered = Vec::new();
                for section in sections {
                    ordered.push(Node::Separator);
                    ordered.extend(section.iter().filter_map(|&id| {
                        children
                            .iter()
                            .position(|node| node_id(node) == Some(id))
                            .map(|index| children.swap_remove(index))
                            .or_else(|| tree::main_menu_item(id, cx))
                    }));
                }
                children = tree::tidy_nodes(ordered);
            }
            let mut rows: Vec<Row> = children.into_iter().map(row_from_node).collect();
            if layout.show_current_window
                && let Some(brand) = crate::host::current_product_brand(cx)
            {
                rows.push(Row {
                    kind: RowKind::Separator,
                });
                rows.push(Row {
                    kind: RowKind::Item(RowItem {
                        id: String::new(),
                        title: MenuLabel::new(brand.home_title.into()),
                        shortcut: None,
                        icon: None,
                        enabled: false,
                        checked: true,
                    }),
                });
            }
            Some(MenuSnapshot {
                title: MenuLabel::new(title),
                rows,
                width: layout.width.unwrap_or(POPUP_WIDTH),
                measured_submenus: layout.width.is_some(),
            })
        })
        .collect()
}

fn lines_of(title: &str) -> usize {
    title.split('\n').count().max(1)
}

fn row_height(row: &Row) -> f32 {
    match &row.kind {
        RowKind::Separator => SEPARATOR_HEIGHT,
        RowKind::Item(item) => ROW_HEIGHT * lines_of(&item.title.text) as f32,
        RowKind::Submenu { title, .. } => ROW_HEIGHT * lines_of(&title.text) as f32,
    }
}

fn selectable(rows: &[Row], ix: usize) -> bool {
    match &rows.get(ix).map(|r| &r.kind) {
        Some(RowKind::Item(item)) => item.enabled,
        Some(RowKind::Submenu { enabled, .. }) => *enabled,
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

#[derive(Clone, Copy, Debug, PartialEq)]
struct PopupRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    max_h: f32,
}

/// 主弹层 + 已展开子菜单的矩形（窗口坐标）。`path` = 从主弹层到当前悬停行的行号路径：
/// `path.len() >= 2` 表示 `path[0]` 行的子菜单已打开并悬停 `path[1]`，依此类推支持任意层级。
fn popup_layout(
    rows: &[Row],
    path: &[usize],
    (root_x, root_top): (f32, f32),
    (window_w, window_h): (f32, f32),
    min_width: f32,
    measure: impl Fn(&[Row], f32) -> f32,
    scroll: &[ScrollHandle],
) -> Vec<PopupRect> {
    let mut out = Vec::new();
    let available_width = (window_w - 2. * WINDOW_MARGIN).max(0.);
    let root_width = measure(rows, min_width).min(available_width);
    let max_root_h = (window_h - root_top - WINDOW_MARGIN).max(0.);
    let root_x_clamped = root_x.clamp(
        WINDOW_MARGIN,
        (window_w - WINDOW_MARGIN - root_width).max(WINDOW_MARGIN),
    );
    let natural = natural_popup_height(rows);
    out.push(PopupRect {
        x: root_x_clamped,
        y: root_top,
        w: root_width,
        h: natural.min(max_root_h),
        max_h: max_root_h,
    });
    let mut cur_rows: &[Row] = rows;
    for depth in 1..path.len() {
        let Some(ix) = path.get(depth - 1).copied() else {
            break;
        };
        let Some(row) = cur_rows.get(ix) else {
            break;
        };
        let RowKind::Submenu { children, .. } = &row.kind else {
            break;
        };
        if children.is_empty() {
            break;
        }
        let parent = *out.last().expect("root popup rect pushed above");
        let w = measure(children, SUBMENU_MIN_WIDTH).min(available_width);
        // 右缘贴父弹层右侧；右侧越界则翻到父弹层左侧；仍越界则夹在窗口内。
        let mut nx = parent.x + parent.w - 2.;
        if nx + w > window_w - WINDOW_MARGIN {
            nx = parent.x - w + 2.;
        }
        let nx = nx
            .max(WINDOW_MARGIN)
            .min((window_w - WINDOW_MARGIN - w).max(WINDOW_MARGIN));
        let parent_scroll = scroll
            .get(depth - 1)
            .map_or(0., |handle| f32::from(handle.offset().y));
        let parent_row_top =
            (parent.y + 1. + POPUP_PAD_Y + row_offset(cur_rows, ix) + parent_scroll)
                .clamp(parent.y, parent.y + (parent.h - ROW_HEIGHT).max(0.));
        let nh = natural_popup_height(children).min((window_h - 2. * WINDOW_MARGIN).max(0.));
        let ny = parent_row_top
            .min(window_h - WINDOW_MARGIN - nh)
            .max(WINDOW_MARGIN);
        let max_h = (window_h - WINDOW_MARGIN - ny).max(0.);
        out.push(PopupRect {
            x: nx,
            y: ny,
            w,
            h: nh,
            max_h,
        });
        cur_rows = children;
    }
    out
}

fn popup_width(rows: &[Row], min_width: f32, family: &str, window: &Window) -> f32 {
    let mut run = TextRun {
        font: font(family.to_owned()),
        len: 0,
        color: gpui_kit::Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let mut measure = |text: SharedString| {
        run.len = text.len();
        f32::from(
            window
                .text_system()
                .shape_line(text, px(MENU_TEXT_SIZE), std::slice::from_ref(&run), None)
                .width,
        )
    };
    let mut width = min_width;
    for row in rows {
        let (title, trailing) = match &row.kind {
            RowKind::Item(item) => (
                &item.title,
                item.shortcut
                    .as_ref()
                    .map_or(0., |shortcut| SHORTCUT_GAP + measure(shortcut.clone())),
            ),
            RowKind::Submenu { title, .. } => (title, ICON_GAP + 14.),
            RowKind::Separator => continue,
        };
        let title_width = if title.text.contains('\n') {
            title
                .text
                .split('\n')
                .map(|line| measure(line.to_owned().into()))
                .fold(0., f32::max)
        } else {
            measure(title.text.clone())
        };
        width = width.max(
            (2. + POPUP_PAD_X_LEFT
                + ICON_SLOT
                + ICON_GAP
                + title_width
                + trailing
                + POPUP_PAD_X_RIGHT)
                .ceil(),
        );
    }
    width
}

fn natural_popup_height(rows: &[Row]) -> f32 {
    2. + 2. * POPUP_PAD_Y + rows.iter().map(row_height).sum::<f32>()
}

/// 当前 `path` 指向层级的行；`level = 0` 是主弹层，`level = 1` 是第一级子菜单。
fn rows_at_level<'a>(
    snapshot: &'a [MenuSnapshot],
    selected: Option<usize>,
    path: &[usize],
    level: usize,
) -> Option<&'a [Row]> {
    let menu = snapshot.get(selected?)?;
    let mut rows: &[Row] = &menu.rows;
    for depth in 0..level {
        let row = rows.get(*path.get(depth)?)?;
        match &row.kind {
            RowKind::Submenu { children, .. } if !children.is_empty() => rows = children,
            _ => return None,
        }
    }
    Some(rows)
}

fn row_element_id(level: usize, ix: usize) -> String {
    match level {
        0 => format!("keyide-menu-row-main-{ix}"),
        1 => format!("keyide-menu-row-sub-{ix}"),
        n => format!("keyide-menu-row-sub{n}-{ix}"),
    }
}

pub struct ExpandedMenu {
    variant: MenuBarVariant,
    expanded: bool,
    selected: Option<usize>,
    /// 悬停/键盘选中路径：`path[0]` 是主弹层行号，`path[1]` 是已打开子菜单的行号……
    path: Vec<usize>,
    snapshot: Vec<MenuSnapshot>,
    snapshot_home: bool,
    scroll: Vec<ScrollHandle>,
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
            path: Vec::new(),
            snapshot: Vec::new(),
            snapshot_home: false,
            scroll: Vec::new(),
            focus_handle: cx.focus_handle(),
            action_context: None,
            item_lefts: Rc::new(RefCell::new(Vec::new())),
            _subscription: None,
        })
    }

    /// 合并主菜单条实体（`TitleBarMode::Merged` 用）：常驻显示标题，弹层状态与展开态共用。
    pub fn new_merged(cx: &mut App) -> Entity<Self> {
        let home =
            crate::runtime::workspace::active_handle(cx).is_some_and(|handle| handle.is_home());
        let initial = if cx.try_global::<super::kernel::ActionRegistry>().is_some() {
            snapshot(home, cx)
        } else {
            Vec::new()
        };
        cx.new(move |cx| Self {
            variant: MenuBarVariant::Merged,
            expanded: true,
            selected: None,
            path: Vec::new(),
            snapshot: initial,
            snapshot_home: home,
            scroll: Vec::new(),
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
            if self.selected.is_none() && self.path.is_empty() {
                return;
            }
            self.selected = None;
            self.path.clear();
            self.scroll.clear();
            self.restore_focus(window, cx);
            cx.notify();
            return;
        }
        if !self.expanded && self.selected.is_none() {
            return;
        }
        self.expanded = false;
        self.selected = None;
        self.path.clear();
        self.scroll.clear();
        self.restore_focus(window, cx);
        cx.notify();
    }

    /// 关闭菜单时把焦点还给打开前的焦点元素；若打开时没有记录到焦点（或焦点已失效），
    /// 显式 `blur` 清掉已卸载弹层的 focus handle，避免后续标题栏/快捷键派发无接收者。
    fn restore_focus(&mut self, window: &mut Window, cx: &mut gpui_kit::App) {
        if self.focus_handle.contains_focused(window, cx) {
            if let Some(context) = self.action_context.take() {
                window.focus(&context, cx);
            } else {
                window.blur(cx);
            }
        } else {
            self.action_context = None;
        }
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
        if self.selected.is_none() || self.snapshot.is_empty() {
            self.snapshot_home = is_home(window, cx);
            self.snapshot = snapshot(self.snapshot_home, cx);
        }
        self.scroll.clear();
        if index >= self.snapshot.len() {
            self.close(window, cx);
            return;
        }
        if self.action_context.is_none() && self.selected.is_none() {
            self.action_context = window.focused(cx);
        }
        self.selected = Some(index);
        self.path.clear();
        self.focus_handle.focus(window, cx);
    }

    fn first_selectable(rows: &[Row]) -> Option<usize> {
        (0..rows.len()).find(|ix| selectable(rows, *ix))
    }

    /// 鼠标移入第 `level` 层第 `row_ix` 行：截断更深的子菜单；若该行是可展开子菜单，
    /// 自动展开并把路径推进到其首个可选子项。任意层级同一逻辑。
    fn hover_row(&mut self, level: usize, row_ix: usize, cx: &mut Context<Self>) {
        if self.path.len() < level {
            return;
        }
        let Some(rows) = rows_at_level(&self.snapshot, self.selected, &self.path, level) else {
            return;
        };
        let Some(row) = rows.get(row_ix) else {
            return;
        };
        let mut next: Vec<usize> = self.path[..level].to_vec();
        next.push(row_ix);
        if let RowKind::Submenu {
            children,
            enabled: true,
            ..
        } = &row.kind
            && !children.is_empty()
        {
            next.push(Self::first_selectable(children).unwrap_or(NO_HOVER));
        }
        if next != self.path {
            self.scroll.truncate(level + 1);
            self.path = next;
            cx.notify();
        }
    }

    /// 打开第 `level` 层第 `row_ix` 行的子菜单：路径推进到其首个可选子项。
    fn open_submenu_at(&mut self, level: usize, row_ix: usize, cx: &mut Context<Self>) -> bool {
        if self.path.len() < level {
            return false;
        }
        let Some(rows) = rows_at_level(&self.snapshot, self.selected, &self.path, level) else {
            return false;
        };
        let Some(RowKind::Submenu { children, .. }) = rows.get(row_ix).map(|r| &r.kind) else {
            return false;
        };
        if children.is_empty() {
            return false;
        }
        let first = Self::first_selectable(children).unwrap_or(NO_HOVER);
        if self.path.len() > level + 1 && self.path.get(level) == Some(&row_ix) {
            return true;
        }
        let mut next: Vec<usize> = self.path[..level.min(self.path.len())].to_vec();
        next.truncate(level);
        next.push(row_ix);
        next.push(first);
        if next != self.path {
            self.scroll.truncate(level + 1);
            self.path = next;
            cx.notify();
        }
        true
    }

    /// 激活第 `level` 层第 `row_ix` 行：启用动作派发并关闭全部层级；禁用行不关闭；
    /// 子菜单则展开（已展开时保持）。
    fn activate_row_at(
        &mut self,
        level: usize,
        row_ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.path.len() < level {
            return;
        }
        let Some(row) = rows_at_level(&self.snapshot, self.selected, &self.path, level)
            .and_then(|rows| rows.get(row_ix))
        else {
            return;
        };
        match &row.kind {
            RowKind::Separator => {}
            RowKind::Item(item) => {
                if item.enabled {
                    let id = item.id.clone();
                    self.dispatch_leaf(&id, window, cx);
                }
            }
            RowKind::Submenu { .. } => {
                self.open_submenu_at(level, row_ix, cx);
            }
        }
    }

    fn layout(&self, window: &Window, cx: &App) -> Vec<PopupRect> {
        let Some(sel) = self.selected else {
            return Vec::new();
        };
        let Some(menu) = self.snapshot.get(sel) else {
            return Vec::new();
        };
        let root_x = self
            .item_lefts
            .borrow()
            .get(sel)
            .copied()
            .map(f32::from)
            .or_else(|| {
                current_title_bar(cx)
                    .map(|bar| f32::from(bar.logo_inset + bar.logo_size + bar.header_gap))
            })
            .unwrap_or(44.);
        let viewport = window.viewport_size();
        let family = current_ui_font(cx);
        popup_layout(
            &menu.rows,
            &self.path,
            (root_x, popup_top(self.snapshot_home)),
            (f32::from(viewport.width), f32::from(viewport.height)),
            menu.width,
            |rows, min| {
                popup_width(
                    rows,
                    if menu.measured_submenus {
                        min
                    } else {
                        min.max(POPUP_WIDTH)
                    },
                    &family,
                    window,
                )
            },
            &self.scroll,
        )
    }

    fn on_mouse_down_out(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let x = f32::from(event.position.x);
        let y = f32::from(event.position.y);
        if self
            .layout(window, cx)
            .iter()
            .any(|r| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
        {
            return;
        }
        self.close(window, cx);
    }

    fn dispatch_leaf(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let action = real_action(&ActionId::new(id), cx);
        // GPUI captures the dispatch focus now, not when the deferred action runs.
        self.close(window, cx);
        window.dispatch_action(action, cx);
    }

    fn deepest_level(&self) -> usize {
        self.path.len().saturating_sub(1)
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let level = self.deepest_level();
        let Some(rows) = rows_at_level(&self.snapshot, self.selected, &self.path, level) else {
            return;
        };
        let current = self.path.get(level).copied().filter(|ix| *ix != NO_HOVER);
        let Some(next) = step_index(rows, current, delta) else {
            return;
        };
        let mut next_path: Vec<usize> = self.path[..level.min(self.path.len())].to_vec();
        next_path.truncate(level);
        next_path.push(next);
        if next_path != self.path {
            self.path = next_path;
            if let Some(scroll) = self.scroll.get(level) {
                scroll.scroll_to_item(next);
            }
            cx.notify();
        }
    }

    fn open_deepest_submenu(&mut self, cx: &mut Context<Self>) -> bool {
        let level = self.deepest_level();
        self.path
            .get(level)
            .copied()
            .filter(|ix| *ix != NO_HOVER)
            .is_some_and(|row_ix| self.open_submenu_at(level, row_ix, cx))
    }

    fn step_menu(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(selected) = self.selected.filter(|_| self.snapshot.len() > 1) else {
            return false;
        };
        let next = (selected as isize + delta).rem_euclid(self.snapshot.len() as isize) as usize;
        self.open(next, window, cx);
        self.move_selection(1, cx);
        cx.notify();
        true
    }

    fn activate_mnemonic(
        &mut self,
        key: u8,
        top: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if top {
            let Some(index) = self
                .snapshot
                .iter()
                .position(|menu| menu.title.key() == Some(key))
            else {
                return false;
            };
            self.open(index, window, cx);
            self.move_selection(1, cx);
            cx.notify();
            return true;
        }
        let level = self.deepest_level();
        let Some(rows) = rows_at_level(&self.snapshot, self.selected, &self.path, level) else {
            return false;
        };
        let mut matches = rows.iter().enumerate().filter(|(ix, row)| {
            selectable(rows, *ix)
                && match &row.kind {
                    RowKind::Item(item) => item.title.key() == Some(key),
                    RowKind::Submenu { title, .. } => title.key() == Some(key),
                    RowKind::Separator => false,
                }
        });
        let Some((ix, _)) = matches.next() else {
            return false;
        };
        if matches.next().is_none() {
            self.activate_row_at(level, ix, window, cx);
        } else {
            self.path.truncate(level);
            self.path.push(ix);
            if let Some(scroll) = self.scroll.get(level) {
                scroll.scroll_to_item(ix);
            }
            cx.notify();
        }
        true
    }

    /// Left/Esc：有子菜单先退一级（关闭最深的子菜单并回到父行），主弹层再退则关闭整条菜单。
    fn back_one_level(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.path.len() >= 2 {
            self.path.pop();
            self.scroll.truncate(self.path.len());
            cx.notify();
        } else {
            self.close(window, cx);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                self.back_one_level(window, cx);
                cx.stop_propagation();
            }
            "left" => {
                if self.path.len() >= 2 || !self.step_menu(-1, window, cx) {
                    self.back_one_level(window, cx);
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
                if !self.open_deepest_submenu(cx) && self.path.len() < 2 {
                    self.step_menu(1, window, cx);
                }
                cx.stop_propagation();
            }
            "enter" | "space" => {
                if !self.path.is_empty() {
                    let level = self.deepest_level();
                    if let Some(ix) = self.path.get(level).copied().filter(|ix| *ix != NO_HOVER) {
                        self.activate_row_at(level, ix, window, cx);
                    }
                }
                cx.stop_propagation();
            }
            key => {
                let modifiers = &event.keystroke.modifiers;
                if let [letter] = key.as_bytes()
                    && letter.is_ascii_alphanumeric()
                    && !modifiers.control
                    && !modifiers.platform
                    && self.activate_mnemonic(
                        letter.to_ascii_lowercase(),
                        modifiers.alt,
                        window,
                        cx,
                    )
                {
                    cx.stop_propagation();
                }
            }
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

fn is_home(window: &Window, cx: &App) -> bool {
    crate::runtime::workspace::handle_for_window(window, cx).is_some_and(|handle| handle.is_home())
}

fn popup_top(home: bool) -> f32 {
    if home { HOME_POPUP_TOP } else { POPUP_TOP }
}

fn icon_slot(key: Option<&str>, enabled: bool, cx: &App) -> impl IntoElement {
    div()
        .size(px(ICON_SLOT))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when_some(
            key.and_then(|key| current_icon_image(cx, key)),
            |slot, image| {
                slot.child(
                    img(image)
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .opacity(if enabled { 1. } else { 0.32 }),
                )
            },
        )
}

/// 菜单行的渲染结果（主弹层与任意层级子菜单共用同一套行渲染）。
/// `level = 0` 是主弹层，`level >= 1` 是第 level 级子菜单。
fn render_rows(
    rows: &[Row],
    level: usize,
    hover: Option<usize>,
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
                        .id(SharedString::from(format!(
                            "keyide-menu-sep-{level}-{sep_ix}"
                        )))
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
            kind => {
                let (title, icon, enabled, checked, shortcut, submenu) = match kind {
                    RowKind::Item(item) => (
                        &item.title,
                        item.icon.as_deref(),
                        item.enabled,
                        item.checked,
                        item.shortcut.clone(),
                        false,
                    ),
                    RowKind::Submenu {
                        title,
                        icon,
                        enabled,
                        ..
                    } => (title, icon.as_deref(), *enabled, false, None, true),
                    RowKind::Separator => unreachable!(),
                };
                let selected = hover == Some(ix) && enabled;
                let color = if enabled || checked {
                    s.text
                } else {
                    s.text_disabled
                };
                let trailing = if enabled {
                    s.menu_secondary
                } else {
                    s.text_disabled
                };
                let row_el = div()
                    .id(SharedString::from(row_element_id(level, ix)))
                    .aria_label(title.text.clone())
                    .test_support()
                    .relative()
                    .h(px(ROW_HEIGHT * lines_of(&title.text) as f32))
                    .w_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .pl(px(POPUP_PAD_X_LEFT))
                    .pr(px(if submenu {
                        POPUP_PAD_X_RIGHT - 4.
                    } else {
                        POPUP_PAD_X_RIGHT
                    }))
                    .gap(px(ICON_GAP))
                    .text_size(px(MENU_TEXT_SIZE))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(color)
                    .when(selected, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(4.))
                                .right(px(4.))
                                .top(px(1.))
                                .bottom(px(1.))
                                .rounded(px(5.))
                                .bg(s.row_selected_bg),
                        )
                    })
                    .child(icon_slot(
                        if checked { Some("checked") } else { icon },
                        enabled || checked,
                        cx,
                    ))
                    .child(render_title(title))
                    .when_some(shortcut, |el, shortcut| {
                        el.child(
                            div()
                                .ml(px(SHORTCUT_GAP - ICON_GAP))
                                .flex_none()
                                .text_color(trailing)
                                .whitespace_nowrap()
                                .child(shortcut),
                        )
                    })
                    .when(submenu, |el| {
                        el.child(
                            div().flex_none().child(
                                Icon::default()
                                    .data(current_icon(cx, "chevronRight").as_ref())
                                    .size(px(14.))
                                    .text_color(trailing),
                            ),
                        )
                    })
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            this.hover_row(level, ix, cx);
                        }
                    }))
                    .when(enabled, |el| {
                        el.cursor_pointer().on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.activate_row_at(level, ix, window, cx)
                            },
                        ))
                    });
                out.push(row_el.into_any_element());
            }
        }
    }
    out
}

fn render_title(title: &MenuLabel) -> impl IntoElement {
    let base = div().flex_1().min_w_0();
    if !title.text.contains('\n') {
        return base.truncate().child(title.element());
    }
    base.flex().flex_col().children(
        title
            .text
            .split('\n')
            .map(|line| div().h(px(ROW_HEIGHT)).truncate().child(line.to_owned())),
    )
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
        let home = is_home(window, cx);
        if home != self.snapshot_home {
            self.snapshot = snapshot(home, cx);
            self.snapshot_home = home;
            self.selected = None;
            self.path.clear();
            self.scroll.clear();
        }
        let params = if home {
            crate::design::home_gradient_params(&bar, height)
        } else {
            open_gradient_params(&bar, height)
        };
        let backdrop = img(Arc::new(current_title_bar_gradient(cx, params)))
            .absolute()
            .top_0()
            .left(-overlay_left)
            .w(params.left_width + params.right_width)
            .h(height)
            .object_fit(ObjectFit::Fill);
        let titles = self.snapshot.iter().map(|m| m.title.clone());
        let selected = self.selected;
        let item_lefts = self.item_lefts.clone();
        let family = current_ui_font(cx);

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
            .font_family(family.clone())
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
                    .id(SharedString::from(format!("keyide-main-menu-title-{ix}")))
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
                    .aria_label(title.text.clone())
                    .test_support()
                    .child(title.element())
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
        if let Some(menu) = selected.and_then(|sel| self.snapshot.get(sel)) {
            let layout = self.layout(window, cx);
            self.scroll.resize_with(layout.len(), ScrollHandle::new);
            let shadow = gpui_kit::Hsla::from(gpui_kit::rgb(0x000000));
            // 主弹层 + 每一级已展开子菜单：同一套行渲染/测量，按 path 逐层锚定。
            for (level, rect) in layout.iter().enumerate() {
                let Some(rows) = rows_at_level(&self.snapshot, selected, &self.path, level) else {
                    break;
                };
                let title = if level == 0 {
                    menu.title.text.clone()
                } else {
                    match rows_at_level(&self.snapshot, selected, &self.path, level - 1)
                        .and_then(|parent_rows| parent_rows.get(self.path[level - 1]))
                        .map(|row| &row.kind)
                    {
                        Some(RowKind::Submenu { title, .. }) => title.text.clone(),
                        _ => menu.title.text.clone(),
                    }
                };
                let hovered = self.path.get(level).copied().filter(|ix| *ix != NO_HOVER);
                let rendered = render_rows(rows, level, hovered, cx);
                let popup_id = match level {
                    0 => "keyide-menu-popup".to_string(),
                    1 => "keyide-menu-submenu-popup".to_string(),
                    n => format!("keyide-menu-submenu-popup-{n}"),
                };
                let popup = div()
                    .id(SharedString::from(popup_id))
                    .test_support()
                    .aria_label(title)
                    .w(px(rect.w))
                    .max_h(px(rect.max_h))
                    .font_family(family.clone())
                    .flex()
                    .flex_col()
                    .py(px(POPUP_PAD_Y))
                    .bg(s.menu_bg)
                    .border_1()
                    .border_color(s.menu_border)
                    .rounded(px(8.))
                    .shadow(vec![
                        gpui_kit::BoxShadow::new(px(0.), px(4.), shadow.opacity(0.24))
                            .blur_radius(px(14.)),
                    ])
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll[level])
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .children(rendered)
                    .into_any_element();
                popup_layers.push(
                    deferred(
                        anchored()
                            .position(point(px(rect.x), px(rect.y)))
                            .snap_to_window_with_margin(px(WINDOW_MARGIN))
                            .child(popup),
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
        self.path.first().copied().filter(|ix| *ix != NO_HOVER)
    }

    pub fn open_submenu_index(&self) -> Option<usize> {
        if self.path.len() >= 2 {
            Some(self.path[0])
        } else {
            None
        }
    }

    pub fn submenu_hovered_index(&self) -> Option<usize> {
        if self.path.len() >= 2 {
            self.path[1..].first().copied().filter(|ix| *ix != NO_HOVER)
        } else {
            None
        }
    }

    /// 已展开子菜单层数（0 = 只开主弹层，1 = 一级子菜单，2 = 三级菜单…）。
    pub fn open_submenu_depth(&self) -> usize {
        self.path.len().saturating_sub(1)
    }

    /// 当前悬停/选中路径（供多级子菜单测试逐层断言）。
    pub fn hover_path(&self) -> &[usize] {
        &self.path
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn menu_mnemonics_keep_utf8_offsets_and_literal_markers() {
        let en = MenuLabel::new("Find _Usages".into());
        assert_eq!(en.text.as_ref(), "Find Usages");
        assert_eq!(en.key(), Some(b'u'));
        let zh = MenuLabel::new("打开(_O)…".into());
        assert_eq!(zh.text.as_ref(), "打开(O)…");
        assert_eq!(&zh.text[zh.mnemonic.unwrap()], "O");
        let escaped = MenuLabel::new("A__B && C".into());
        assert_eq!(escaped.text.as_ref(), "A_B & C");
        assert_eq!(escaped.key(), None);
    }

    fn leaf(n: usize) -> Row {
        Row {
            kind: RowKind::Item(RowItem {
                id: format!("item-{n}"),
                title: MenuLabel::new(format!("项 {n}").into()),
                shortcut: None,
                icon: None,
                enabled: true,
                checked: false,
            }),
        }
    }

    fn submenu(children: Vec<Row>) -> Row {
        Row {
            kind: RowKind::Submenu {
                title: MenuLabel::new("子菜单".into()),
                icon: None,
                enabled: true,
                children,
            },
        }
    }

    #[test]
    fn root_popup_is_clamped_inside_window_and_long_menu_is_height_capped() {
        let rows: Vec<Row> = (0..40).map(leaf).collect();
        // 靠右且窗口较矮：x 夹到 ww - 8 - 257，高度被 39 顶边 + 8 底边距限制并保留滚动余量。
        let rects = popup_layout(
            &rows,
            &[],
            (1300., POPUP_TOP),
            (1384., 420.),
            POPUP_WIDTH,
            |_, _| POPUP_WIDTH,
            &[],
        );
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].x, 1384. - 8. - 257.);
        assert_eq!(rects[0].y, 39.);
        assert_eq!(rects[0].max_h, 420. - 39. - 8.);
        assert_eq!(rects[0].h, rects[0].max_h);
        assert!(rects[0].y + rects[0].h <= 420. - 8.);
    }

    #[test]
    fn nested_submenus_flip_left_and_shift_up_near_window_edges() {
        let mut rows: Vec<Row> = (0..18).map(leaf).collect();
        rows.push(submenu((0..8).map(leaf).collect()));
        let path = [18usize, 0];
        let ww = 800.;
        let wh = 560.;
        // root_x 在 500：右侧放不下 257 子菜单 → 翻到父弹层左侧；子菜单触发行靠下 → 上移夹在窗口内。
        let rects = popup_layout(
            &rows,
            &path,
            (500., POPUP_TOP),
            (ww, wh),
            POPUP_WIDTH,
            |_, _| POPUP_WIDTH,
            &[],
        );
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].x, 500.);
        assert_eq!(
            rects[1].x,
            500. - 257. + 2.,
            "二级子菜单右缘越界时翻到父弹层左侧"
        );
        for rect in &rects[1..] {
            assert!(rect.x >= 8., "子菜单不得越过左安全边距");
            assert!(rect.x + rect.w <= ww - 8., "子菜单不得越过右安全边距");
            assert!(rect.y >= 8., "子菜单不得越过顶安全边距");
            assert!(rect.y + rect.h <= wh - 8., "子菜单不得越过底安全边距");
        }
        // 触发子菜单的行靠下时，子菜单整体上移而不是被窗口底部截断；高度受限并保留滚动。
        let natural_child_h = natural_popup_height(&rects_children(&rows, 18));
        assert!(natural_child_h < wh - 8.);
        assert_eq!(rects[1].max_h, wh - 8. - rects[1].y);
        assert!(
            rects[1].y < 39. + 1. + 5. + row_offset(&rows, 18),
            "底部放不下时纵坐标应上移"
        );
        assert!(rects[1].y + rects[1].h <= wh - 8.);
    }

    fn rects_children(rows: &[Row], ix: usize) -> Vec<Row> {
        match &rows[ix].kind {
            RowKind::Submenu { children, .. } => children.clone(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn three_level_submenu_geometry_anchors_to_each_parent_popup() {
        let leaf_rows = (0..3).map(leaf).collect();
        let level2 = vec![submenu(leaf_rows), leaf(9)];
        let level1 = vec![leaf(0), submenu(level2)];
        let mut root = vec![leaf(1), leaf(2), submenu(level1)];
        root.push(leaf(3));
        // path = [2 (root 子菜单), 1 (level1 的子菜单), 0 (level2 子菜单首行 => 打开第三级)]
        let path = [2usize, 1, 0];
        let rects = popup_layout(
            &root,
            &path,
            (44., HOME_POPUP_TOP),
            (1384., 984.),
            289.,
            |rows, min| (rows.len() as f32 * 75.).max(min),
            &[],
        );
        assert_eq!(rects.len(), 3, "主弹层 + 两级子菜单共 3 个弹层");
        assert_eq!(rects[0].x, 44.);
        assert_eq!(rects[1].x, rects[0].x + rects[0].w - 2.);
        assert_eq!(rects[2].x, rects[1].x + rects[1].w - 2.);
        assert_ne!(rects[0].w, rects[1].w);
        assert_eq!(
            rects[1].y,
            40. + 1. + 5. + row_offset(&root, 2),
            "二级子菜单纵向对齐 root 第 2 行"
        );
        assert_eq!(
            rects[2].y,
            rects[1].y + 1. + 5. + row_offset(&rects_children(&root, 2), 1),
            "三级子菜单纵向对齐二级子菜单第 1 行"
        );
        assert_eq!(
            rects[2].h,
            natural_popup_height(&rects_children(&rects_children(&root, 2), 1))
        );
    }
}
