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

const PROJECT_MENU_WIDTH: Pixels = px(307.0);
const PROJECT_ROW_HEIGHT: Pixels = px(24.0);
const PROJECT_ROW_INSET: Pixels = px(7.0);
const PROJECT_TOP_PADDING: Pixels = px(7.0);
const PROJECT_BOTTOM_PADDING: Pixels = px(8.0);
const PROJECT_PANEL_X_OFFSET: Pixels = px(11.0);
const PROJECT_SUBMENU_WIDTH: Pixels = px(188.0);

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleBarProjectEntry {
    pub id: String,
    pub name: String,
    pub path_text: String,
    pub branch: Option<String>,
}

impl TitleBarProjectEntry {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        path_text: impl Into<String>,
        branch: Option<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            path_text: path_text.into(),
            branch,
        }
    }
}

/// 通用项目切换器菜单：当前 Home/工程窗口共用同一份模型。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitleBarProjectMenu {
    pub on_home: bool,
    pub open_projects: Vec<TitleBarProjectEntry>,
    pub recent_projects: Vec<TitleBarProjectEntry>,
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

/// 宿主未提供条目时的中性降级模型：只列当前值（打勾）；新建会话整组在无会话后端时
/// 是禁用态（不再渲染任何“尚未接入”占位条目）。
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
        TitleBarDropdownKind::NewChat | TitleBarDropdownKind::NewChatMenu => return Vec::new(),
    };
    vec![TitleBarDropdownItem::new(current_id, current_label).checked(true)]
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

enum DropdownBody {
    Items(Vec<TitleBarDropdownItem>),
    Project(TitleBarProjectMenu),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProjectActionIcon {
    Add,
    Open,
    Clone,
    Home,
    Text,
    Markdown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ProjectRow {
    Action {
        id: &'static str,
        label: SharedString,
        icon: ProjectActionIcon,
        submenu: bool,
    },
    Separator,
    Home,
    Header(SharedString),
    Project(TitleBarProjectEntry),
}

impl ProjectRow {
    fn is_selectable(&self) -> bool {
        !matches!(self, Self::Separator | Self::Header(_))
    }

    fn has_submenu(&self) -> bool {
        matches!(self, Self::Action { submenu: true, .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum NewSubmenuRow {
    Action {
        id: &'static str,
        label: SharedString,
        icon: ProjectActionIcon,
    },
    Separator,
}

impl NewSubmenuRow {
    fn is_selectable(&self) -> bool {
        matches!(self, Self::Action { .. })
    }
}

struct OpenDropdown {
    kind: TitleBarDropdownKind,
    origin: Point<Pixels>,
    body: DropdownBody,
    selected: Option<usize>,
    submenu_open: bool,
    submenu_selected: Option<usize>,
}

/// 标题栏下拉弹层实体：由 Workspace 持有并订阅事件路由到宿主。
pub struct TitleBarDropdown {
    focus_handle: FocusHandle,
    open: Option<OpenDropdown>,
    previous_focus: Option<FocusHandle>,
}

fn dropdown_text(cx: &App, bundle: &str, key: &str, fallback: &str) -> SharedString {
    let Some(application) = crate::host::host_application(cx) else {
        return fallback.to_string().into();
    };
    application
        .i18n()
        .text_in_bundle(Some(bundle), key)
        .map(|text| strip_mnemonics(&text))
        .unwrap_or_else(|| fallback.to_string())
        .into()
}

fn project_text(cx: &App, key: &str, fallback: &str) -> SharedString {
    crate::host::host_application(cx)
        .and_then(|application| application.i18n().text(key))
        .unwrap_or_else(|| fallback.to_string())
        .into()
}

fn strip_mnemonics(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn project_rows(menu: &TitleBarProjectMenu, cx: &App) -> Vec<ProjectRow> {
    let mut rows = Vec::new();
    if menu.on_home {
        rows.push(ProjectRow::Action {
            id: "new-submenu",
            label: dropdown_text(
                cx,
                "messages.NonModalWelcomeScreenBundle",
                "group.NonModalWelcomeScreen.LeftTabActions.New.text",
                "New…",
            ),
            icon: ProjectActionIcon::Add,
            submenu: true,
        });
    } else {
        rows.push(ProjectRow::Action {
            id: "new-project",
            label: dropdown_text(
                cx,
                "messages.ActionsBundle",
                "action.NewProject.ProjectWidgetPopup.text",
                "New Project…",
            ),
            icon: ProjectActionIcon::Add,
            submenu: false,
        });
    }
    rows.push(ProjectRow::Action {
        id: "open",
        label: dropdown_text(
            cx,
            "messages.ActionsBundle",
            "action.OpenFile.text",
            "Open…",
        ),
        icon: ProjectActionIcon::Open,
        submenu: false,
    });
    rows.push(ProjectRow::Action {
        id: "clone",
        label: dropdown_text(
            cx,
            "messages.ActionsBundle",
            "Vcs.VcsClone.Tabbed.Welcome.NonModal.text",
            "Clone Repository",
        ),
        icon: ProjectActionIcon::Clone,
        submenu: false,
    });
    rows.push(ProjectRow::Separator);
    rows.push(ProjectRow::Home);
    if !menu.open_projects.is_empty() {
        rows.push(ProjectRow::Separator);
        rows.push(ProjectRow::Header(project_text(
            cx,
            "keyide.project.open_projects",
            "Open Projects",
        )));
        rows.extend(menu.open_projects.iter().cloned().map(ProjectRow::Project));
    }
    if !menu.recent_projects.is_empty() {
        rows.push(ProjectRow::Separator);
        rows.push(ProjectRow::Header(dropdown_text(
            cx,
            "messages.IdeBundle",
            "welcome.screen.recent.projects.accessible.name",
            "Recent Projects",
        )));
        rows.extend(
            menu.recent_projects
                .iter()
                .cloned()
                .map(ProjectRow::Project),
        );
    }
    rows
}

fn new_submenu_rows(cx: &App) -> [NewSubmenuRow; 4] {
    [
        NewSubmenuRow::Action {
            id: "new-project",
            label: dropdown_text(
                cx,
                "messages.ActionsBundle",
                "action.NewProject.ProjectWidgetPopup.text",
                "New Project…",
            ),
            icon: ProjectActionIcon::Add,
        },
        NewSubmenuRow::Separator,
        NewSubmenuRow::Action {
            id: "new-file",
            label: dropdown_text(
                cx,
                "messages.NonModalWelcomeScreenBundle",
                "action.welcome.screen.left.tab.new.empty.text",
                "File",
            ),
            icon: ProjectActionIcon::Text,
        },
        NewSubmenuRow::Action {
            id: "new-markdown",
            label: dropdown_text(
                cx,
                "messages.NonModalWelcomeScreenBundle",
                "action.WelcomeMarkdownNewFile.text",
                "Markdown File",
            ),
            icon: ProjectActionIcon::Markdown,
        },
    ]
}

fn first_selectable<T: Clone>(
    rows: impl IntoIterator<Item = T>,
    selectable: impl Fn(&T) -> bool,
) -> Option<usize> {
    rows.into_iter().position(|row| selectable(&row))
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
        match self.open.as_ref().map(|open| &open.body) {
            Some(DropdownBody::Items(items)) => items.as_slice(),
            _ => &[],
        }
    }

    /// 当前键盘/悬停选中项下标。
    pub fn selected_index(&self) -> Option<usize> {
        self.open.as_ref().and_then(|open| open.selected)
    }

    pub fn submenu_open(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.submenu_open)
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
            body: DropdownBody::Items(items),
            selected,
            submenu_open: false,
            submenu_selected: None,
        });
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// 打开通用项目切换器：Home 与工程窗口共用同一形态，锚点与 IDEA 的
    /// ProjectWidget 弹层一致（标题栏下缘、项目 pill 左移 11px）。
    pub fn open_project(
        &mut self,
        kind: TitleBarDropdownKind,
        menu: TitleBarProjectMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(theme) = current_ide_theme(cx) else {
            return;
        };
        let bar = &theme.active.title_bar;
        let combo_left = bar.logo_inset
            + bar.logo_size
            + bar.header_gap
            + bar.button_size
            + bar.toolbar_inset_left;
        let origin = point(
            (combo_left - PROJECT_PANEL_X_OFFSET).max(px(8.)),
            theme.active.chrome.title_bar_height,
        );
        let rows = project_rows(&menu, cx);
        let selected = first_selectable(rows, ProjectRow::is_selectable);
        if self.open.is_none() {
            self.previous_focus = window.focused(cx);
        }
        self.open = Some(OpenDropdown {
            kind,
            origin,
            body: DropdownBody::Project(menu),
            selected,
            submenu_open: false,
            submenu_selected: None,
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
        let DropdownBody::Items(items) = &open.body else {
            return;
        };
        let Some(item) = items.get(index).cloned() else {
            return;
        };
        if item.disabled {
            return;
        }
        let kind = open.kind;
        self.finish_selection(kind, item.id, window, cx);
    }

    fn finish_selection(
        &mut self,
        kind: TitleBarDropdownKind,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open = None;
        if let Some(previous) = self.previous_focus.take() {
            window.focus(&previous, cx);
        }
        cx.emit(TitleBarDropdownEvent::Selected { kind, id });
        cx.notify();
    }

    fn activate_project_row(
        &mut self,
        row_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let DropdownBody::Project(menu) = &open.body else {
            return;
        };
        let rows = project_rows(menu, cx);
        let Some(row) = rows.get(row_index) else {
            return;
        };
        if row.has_submenu() {
            open.selected = Some(row_index);
            open.submenu_open = true;
            open.submenu_selected =
                first_selectable(new_submenu_rows(cx), |row| row.is_selectable());
            cx.notify();
            return;
        }
        let (kind, id) = match row {
            ProjectRow::Action { id, .. } => (open.kind, (*id).to_string()),
            ProjectRow::Home => (open.kind, "goto-home".to_string()),
            ProjectRow::Project(entry) => (open.kind, entry.id.clone()),
            ProjectRow::Separator | ProjectRow::Header(_) => return,
        };
        self.finish_selection(kind, id, window, cx);
    }

    fn activate_submenu_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_ref() else {
            return;
        };
        let rows = new_submenu_rows(cx);
        let Some(NewSubmenuRow::Action { id, .. }) = rows.get(index) else {
            return;
        };
        let kind = open.kind;
        let id = (*id).to_string();
        self.finish_selection(kind, id, window, cx);
    }

    fn open_submenu(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let DropdownBody::Project(menu) = &open.body else {
            return;
        };
        let rows = project_rows(menu, cx);
        if !rows
            .get(open.selected.unwrap_or(usize::MAX))
            .is_some_and(ProjectRow::has_submenu)
        {
            return;
        }
        open.submenu_open = true;
        open.submenu_selected = first_selectable(new_submenu_rows(cx), |row| row.is_selectable());
        cx.notify();
    }

    fn activate_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_ref() else {
            return;
        };
        match &open.body {
            DropdownBody::Items(_) => {
                if let Some(index) = open.selected {
                    self.activate(index, window, cx);
                }
            }
            DropdownBody::Project(_) => {
                if open.submenu_open {
                    if let Some(index) = open.submenu_selected {
                        self.activate_submenu_row(index, window, cx);
                    }
                } else if let Some(index) = open.selected {
                    self.activate_project_row(index, window, cx);
                }
            }
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        match &open.body {
            DropdownBody::Items(items) => {
                let len = items.len() as isize;
                if len == 0 {
                    return;
                }
                let current = open
                    .selected
                    .or_else(|| items.iter().position(|item| !item.disabled))
                    .unwrap_or(0) as isize;
                for step in 1..=len {
                    let index = (current + delta * step).rem_euclid(len) as usize;
                    if !items[index].disabled {
                        open.selected = Some(index);
                        cx.notify();
                        return;
                    }
                }
            }
            DropdownBody::Project(menu) => {
                if open.submenu_open {
                    let rows = new_submenu_rows(cx);
                    let len = rows.len() as isize;
                    if len == 0 {
                        return;
                    }
                    let current = open.submenu_selected.unwrap_or(0) as isize;
                    for step in 1..=len {
                        let index = (current + delta * step).rem_euclid(len) as usize;
                        if rows[index].is_selectable() {
                            open.submenu_selected = Some(index);
                            cx.notify();
                            return;
                        }
                    }
                } else {
                    let rows = project_rows(menu, cx);
                    let len = rows.len() as isize;
                    if len == 0 {
                        return;
                    }
                    let current = open.selected.unwrap_or(0) as isize;
                    for step in 1..=len {
                        let index = (current + delta * step).rem_euclid(len) as usize;
                        if rows[index].is_selectable() {
                            open.selected = Some(index);
                            open.submenu_open = rows[index].has_submenu();
                            open.submenu_selected = rows[index]
                                .has_submenu()
                                .then(|| {
                                    first_selectable(new_submenu_rows(cx), |row| {
                                        row.is_selectable()
                                    })
                                })
                                .flatten();
                            cx.notify();
                            return;
                        }
                    }
                }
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
                if self.open.as_ref().is_some_and(|open| open.submenu_open) {
                    if let Some(open) = self.open.as_mut() {
                        open.submenu_open = false;
                        open.submenu_selected = None;
                    }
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
                self.open_submenu(cx);
                cx.stop_propagation();
            }
            "left" => {
                if let Some(open) = self.open.as_mut()
                    && open.submenu_open
                {
                    open.submenu_open = false;
                    open.submenu_selected = None;
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "enter" | "space" => {
                self.activate_selected(window, cx);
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
                && let DropdownBody::Items(items) = &open.body
                && !items[item_id_for_hover].disabled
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

const MENU_ADD_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M7.5 1C7.77614 1 8 1.22386 8 1.5V7H13.5C13.7761 7 14 7.22386 14 7.5C14 7.77614 13.7761 8 13.5 8H8V13.5C8 13.7761 7.77614 14 7.5 14C7.22386 14 7 13.7761 7 13.5V8H1.5C1.22386 8 1 7.77614 1 7.5C1 7.22386 1.22386 7 1.5 7H7V1.5C7 1.22386 7.22386 1 7.5 1Z" fill="#6C707E"/></svg>"##;
const MENU_OPEN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.15132 4.35836L8.29689 4.5H8.5H13C13.8284 4.5 14.5 5.17157 14.5 6V12.1333C14.5 12.919 13.9104 13.5 13.25 13.5H2.75C2.08955 13.5 1.5 12.919 1.5 12.1333V3.86667C1.5 3.08099 2.08955 2.5 2.75 2.5H6.03823C6.16847 2.5 6.29357 2.55082 6.38691 2.64164L8.15132 4.35836Z" stroke="#6C707E"/></svg>"##;

fn project_icon(icon: ProjectActionIcon, color: gpui_kit::Hsla, cx: &App) -> AnyElement {
    let data = match icon {
        ProjectActionIcon::Add => MENU_ADD_SVG.to_vec().into(),
        ProjectActionIcon::Open => MENU_OPEN_SVG.to_vec().into(),
        ProjectActionIcon::Clone => current_icon(cx, "gitBranch"),
        ProjectActionIcon::Home => current_icon(cx, "home"),
        ProjectActionIcon::Text => current_icon(cx, "text"),
        ProjectActionIcon::Markdown => current_icon(cx, "markdown"),
    };
    Icon::default()
        .data(data.as_ref())
        .size(px(16.))
        .text_color(color)
        .into_any_element()
}

fn project_avatar(entry: &TitleBarProjectEntry, bar: &crate::design::TitleBar) -> AnyElement {
    let initial = entry
        .name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect::<String>())
        .unwrap_or_default();
    div()
        .flex_none()
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(bar.avatar_radius)
        .overflow_hidden()
        .bg(gpui_kit::linear_gradient(
            45.,
            gpui_kit::linear_color_stop(bar.avatar_end, 0.),
            gpui_kit::linear_color_stop(bar.avatar_start, 1.),
        ))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(bar.avatar_foreground)
        .child(initial)
        .into_any_element()
}

fn render_project_panel(
    rows: &[ProjectRow],
    selected: Option<usize>,
    submenu_open: bool,
    submenu_selected: Option<usize>,
    focus: &FocusHandle,
    cx: &mut Context<TitleBarDropdown>,
) -> AnyElement {
    let Some(theme) = current_ide_theme(cx) else {
        return div().into_any_element();
    };
    let s = theme.active.settings.clone();
    let bar = theme.active.title_bar.clone();
    let home_title: SharedString = crate::host::host_application(cx)
        .and_then(|application| {
            application
                .i18n()
                .text_in_bundle(Some("messages.KeyideBundle"), "keyide.home.title")
        })
        .unwrap_or_else(|| "Home".to_string())
        .into();
    let mut children: Vec<AnyElement> = Vec::new();
    let mut after_separator = false;
    for (index, row) in rows.iter().enumerate() {
        match row {
            ProjectRow::Separator => {
                children.push(
                    div()
                        .flex_none()
                        .w_full()
                        .h(px(1.))
                        .mt(px(if after_separator { 9. } else { 4. }))
                        .mb(px(if after_separator { 7. } else { 8. }))
                        .bg(s.menu_border)
                        .into_any_element(),
                );
                after_separator = true;
            }
            ProjectRow::Header(label) => {
                children.push(
                    div()
                        .h(px(20.))
                        .pb(px(3.))
                        .pl(px(8.))
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(s.menu_secondary)
                        .child(label.clone())
                        .into_any_element(),
                );
            }
            ProjectRow::Action {
                id,
                label,
                icon,
                submenu,
            } => {
                let is_selected = selected == Some(index);
                let icon_color = if is_selected { s.text } else { s.icon };
                let has_submenu = *submenu;
                let label = label.clone();
                let icon = *icon;
                let row = div()
                    .id(SharedString::from(format!("titlebar-project-menu-{id}")))
                    .aria_label(label.clone())
                    .test_support()
                    .h(PROJECT_ROW_HEIGHT)
                    .w_full()
                    .pl(px(8.))
                    .pr(px(0.))
                    .rounded(px(4.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(s.text)
                    .when(is_selected, |row| row.bg(s.row_selected_bg))
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if let Some(open) = this.open.as_mut()
                            && *hovered
                        {
                            open.selected = Some(index);
                            if has_submenu {
                                open.submenu_open = true;
                                open.submenu_selected =
                                    first_selectable(new_submenu_rows(cx), |row| {
                                        row.is_selectable()
                                    });
                            } else {
                                open.submenu_open = false;
                                open.submenu_selected = None;
                            }
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.activate_project_row(index, window, cx);
                    }))
                    .child(project_icon(icon, icon_color, cx))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .when(has_submenu, |row| {
                        row.child(
                            Icon::default()
                                .data(current_icon(cx, "chevronRight").as_ref())
                                .size(px(16.))
                                .text_color(icon_color),
                        )
                    });
                children.push(row.into_any_element());
            }
            ProjectRow::Home => {
                let is_selected = selected == Some(index);
                let row = div()
                    .id("titlebar-project-menu-home")
                    .aria_label(home_title.clone())
                    .test_support()
                    .h(PROJECT_ROW_HEIGHT)
                    .w_full()
                    .px(px(8.))
                    .rounded(px(4.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(s.text)
                    .when(is_selected, |row| row.bg(s.row_selected_bg))
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if let Some(open) = this.open.as_mut()
                            && *hovered
                        {
                            open.selected = Some(index);
                            open.submenu_open = false;
                            open.submenu_selected = None;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.activate_project_row(index, window, cx);
                    }))
                    .child(project_icon(
                        ProjectActionIcon::Home,
                        if is_selected { s.text } else { s.icon },
                        cx,
                    ))
                    .child(home_title.clone());
                children.push(row.into_any_element());
            }
            ProjectRow::Project(entry) => {
                let is_selected = selected == Some(index);
                let name = SharedString::from(entry.name.clone());
                let path_text = SharedString::from(entry.path_text.clone());
                let branch = entry.branch.clone().map(SharedString::from);
                let avatar = project_avatar(entry, &bar);
                let row = div()
                    .id(SharedString::from(format!(
                        "titlebar-project-entry-{index}"
                    )))
                    .test_support()
                    .aria_label(format!("{} {}", entry.name, entry.path_text))
                    .w_full()
                    .pt(px(6.))
                    .pb(px(6.))
                    .px(px(8.))
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap(px(8.))
                    .cursor_pointer()
                    .when(is_selected, |row| row.bg(s.row_selected_bg))
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if let Some(open) = this.open.as_mut()
                            && *hovered
                        {
                            open.selected = Some(index);
                            open.submenu_open = false;
                            open.submenu_selected = None;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.activate_project_row(index, window, cx);
                    }))
                    .child(avatar)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .h(px(20.))
                                    .line_height(px(20.))
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(s.text)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .mt(px(1.))
                                    .h(px(16.))
                                    .line_height(px(16.))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_size(px(10.5))
                                    .text_color(s.menu_secondary)
                                    .child(path_text),
                            )
                            .when_some(branch, |column, branch| {
                                column.child(
                                    div()
                                        .relative()
                                        .top(px(1.))
                                        .h(px(20.))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .text_size(px(11.))
                                        .line_height(px(20.))
                                        .text_color(s.menu_secondary)
                                        .child(project_icon(
                                            ProjectActionIcon::Clone,
                                            s.menu_secondary,
                                            cx,
                                        ))
                                        .child(div().truncate().child(branch)),
                                )
                            }),
                    );
                children.push(row.into_any_element());
            }
        }
    }
    let submenu = submenu_open.then(|| {
        let rows: Vec<AnyElement> = new_submenu_rows(cx)
            .into_iter()
            .enumerate()
            .map(|(index, row)| match row {
                NewSubmenuRow::Separator => div()
                    .w_full()
                    .h(px(1.))
                    .my(px(4.))
                    .bg(s.menu_border)
                    .into_any_element(),
                NewSubmenuRow::Action { id, label, icon } => {
                    let is_selected = submenu_selected == Some(index);
                    let row = div()
                        .id(SharedString::from(format!("titlebar-project-submenu-{id}")))
                        .aria_label(label.clone())
                        .test_support()
                        .h(PROJECT_ROW_HEIGHT)
                        .w_full()
                        .px(px(8.))
                        .rounded(px(4.))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .text_size(px(12.))
                        .text_color(s.text)
                        .when(is_selected, |row| row.bg(s.row_selected_bg))
                        .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                            if let Some(open) = this.open.as_mut()
                                && *hovered
                            {
                                open.submenu_selected = Some(index);
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.activate_submenu_row(index, window, cx);
                        }))
                        .child(project_icon(
                            icon,
                            if is_selected { s.text } else { s.icon },
                            cx,
                        ))
                        .child(label);
                    row.into_any_element()
                }
            })
            .collect();
        div()
            .id("titlebar-project-submenu")
            .test_support()
            .aria_label("New")
            .occlude()
            .flex_none()
            .w(PROJECT_SUBMENU_WIDTH)
            .py(px(7.))
            .px(PROJECT_ROW_INSET)
            .flex()
            .flex_col()
            .rounded(px(8.))
            .bg(s.menu_bg)
            .border_1()
            .border_color(s.menu_border)
            .children(rows)
    });
    let panel = div()
        .id("titlebar-dropdown")
        .aria_label("项目切换菜单")
        .test_support()
        .relative()
        .occlude()
        .track_focus(focus)
        .on_key_down(cx.listener(TitleBarDropdown::on_key_down))
        .w(PROJECT_MENU_WIDTH)
        .pt(PROJECT_TOP_PADDING)
        .pb(PROJECT_BOTTOM_PADDING)
        .px(PROJECT_ROW_INSET)
        .flex()
        .flex_col()
        .font_family(current_ui_font(cx))
        .rounded(MENU_RADIUS)
        .bg(s.menu_bg)
        .border_1()
        .border_color(s.menu_border)
        .shadow(vec![
            gpui_kit::BoxShadow::new(
                px(0.),
                px(4.),
                gpui_kit::Hsla::from(gpui_kit::rgb(0x000000)).opacity(0.28),
            )
            .blur_radius(px(12.)),
            gpui_kit::BoxShadow::new(
                px(0.),
                px(1.),
                gpui_kit::Hsla::from(gpui_kit::rgb(0x000000)).opacity(0.36),
            )
            .blur_radius(px(3.)),
        ])
        .children(children);
    div()
        .id("titlebar-project-surface")
        .test_support()
        .flex()
        .items_start()
        .on_mouse_down_out(cx.listener(TitleBarDropdown::on_mouse_down_out))
        .child(panel)
        .when_some(submenu, |surface, submenu| {
            surface.child(submenu.mt(px(8.)))
        })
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
        let project = match &open.body {
            DropdownBody::Project(menu) => Some((
                project_rows(menu, cx),
                selected,
                open.submenu_open,
                open.submenu_selected,
            )),
            DropdownBody::Items(_) => None,
        };
        let items: Vec<TitleBarDropdownItem> = match &open.body {
            DropdownBody::Items(items) => items.clone(),
            DropdownBody::Project(_) => Vec::new(),
        };
        let panel = if let Some((rows, selected, submenu_open, submenu_selected)) = project {
            render_project_panel(
                &rows,
                selected,
                submenu_open,
                submenu_selected,
                &self.focus_handle,
                cx,
            )
        } else {
            let rows: Vec<AnyElement> = items
                .iter()
                .enumerate()
                .map(|(index, item)| render_item(item, index, selected == Some(index), cx))
                .collect();
            div()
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
                .children(rows)
                .into_any_element()
        };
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
