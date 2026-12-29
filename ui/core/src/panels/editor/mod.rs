//! 中心编辑区：真实多标签会话（P2）+ gpui-kit `Editor` 可编辑内容区。
//!
//! 标签条沿用 8c 的无损实测几何（带高 41、chip 高 28、圆角 3、首 chip 左 5/上 6），并按
//! `IslandsTabPainter` 的 `hOffset=4` 把相邻 chip 间距定为 8；chip 宽度随文件名动态计算。
//! 选中态按窗口焦点使用 `EditorTabs.underlined*`（激活）或 `inactiveUnderlined*`（非激活），
//! 未选中态无底无框，文字用 `ColorUtil.blendColorsInRgb` 变淡、图标 alpha = 0.75。
//! 右侧动作位干净时显示 `closeSmall_dark.svg`，脏时按 `CloseTab.DotIcon` 画蓝色圆点。

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Editor as KitEditor, EditorState, GutterStyle};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AvailableSpace, ClickEvent, Context, Entity, EventEmitter,
    FocusHandle, Focusable, Global, Hsla, Image, ImageFormat, InteractiveElement as _, IntoElement,
    KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement as _,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, anchored, canvas, deferred, div, font, img, point,
    px, relative, size,
};
use keyide_platform::commands::CommandPlace;
use keyide_platform::notifications::WORKSPACE_GROUP;

use crate::actions::carrier::populate_native_menu;
use crate::components::UiTone;
use crate::design::{
    Editor, blend_colors_in_rgb, current_editor, current_file_icon, current_header, current_icon,
    current_mono_font, current_settings,
};
use crate::editor::manager::EditorNotification;
use crate::editor::popups::{rename_popup, signature_help_popup};
use crate::editor::preferences::{self, EditorPreferences};
use crate::editor::session::EditorSession;
use crate::panels::PanelFacts;
use crate::runtime::debug::{BreakpointMarksChanged, DebugRuntime};

const RECOVERY_BANNER_PREFIX: &str = "recovered-draft-";

mod code_vision;
mod debugger_gutter;
mod find_bar;
mod guides;
mod inspection;
pub use find_bar::{
    FIND_BAR_ID, FIND_CASE_ID, FIND_CLEAR_ID, FIND_CLOSE_ID, FIND_COUNT_ID, FIND_NEXT_ID,
    FIND_PREV_ID, FIND_QUERY_FIELD_ID, FIND_QUERY_ID, FIND_REPLACE_ALL_ID, FIND_REPLACE_FIELD_ID,
    FIND_REPLACE_ID, FIND_REPLACE_ONE_ID, FIND_TOGGLE_REPLACE_ID, FIND_WORDS_ID,
};
pub use inspection::{
    INSPECTION_ERROR_ID, INSPECTION_HINT_ID, INSPECTION_INFO_ID, INSPECTION_MARK_ID,
    INSPECTION_NEXT_ID, INSPECTION_PREV_ID, INSPECTION_SUMMARY_ID, INSPECTION_WARNING_ID,
};

/// 标签条整带。
pub const STRIP_ID: &str = "editor-tab-strip";
/// 标签条下沿的 1px 线。
pub const STRIP_LINE_ID: &str = "editor-strip-bottom-line";
/// 内容包装层：gutter 分隔线横坐标相对它取。
pub const CONTENT_ID: &str = "editor-content";
/// gutter 与代码区之间的 1px 竖线。
pub const SEPARATOR_ID: &str = "editor-gutter-separator";
/// 没有打开标签时居中的快捷键提示块（`EditorEmptyTextPainter`）。
pub const EMPTY_HINT_ID: &str = "editor-empty-hint";
/// 标签条右侧“所有标签页”溢出菜单按钮（IDEA-SHELL-08）。
pub const OVERFLOW_TOGGLE_ID: &str = "editor-tab-overflow";
/// 标签溢出/右键菜单浮层。
pub const OVERFLOW_MENU_ID: &str = "editor-overflow-menu";
/// 编辑器通知横幅容器 id 前缀（`editor-banner-<notification.id>`）。
pub const BANNER_ID_PREFIX: &str = "editor-banner-";

/// 平台 `EditorEmptyTextPainter.heightRatio()`：首行基线落在内容区高度的 37.5%。
const EMPTY_HINT_HEIGHT_RATIO: f32 = 0.375;
/// `DefaultEditorEmptyTextProvider.appendEmptyText` 的六行文案（中文 IDEA 2026.3）。
pub const EMPTY_HINT_LINES: &[(&str, Option<&str>)] = &[
    ("随处搜索", Some("Shift Shift")),
    ("项目视图", Some("Alt+1")),
    ("转到文件", Some("Ctrl+Shift+N")),
    ("最近的文件", Some("Ctrl+E")),
    ("导航栏", Some("Alt+Home")),
    ("将文件拖放到此处以打开", None),
];

/// 描边/发丝线宽 1 像素（CONVENTIONS §11 的既有豁免档）。
const HAIRLINE: Pixels = px(1.);
const CHIP_BORDER: Pixels = px(1.);

// 编辑器标签关闭图标由图标主题提供（`expui/general/closeSmall`）。

/// 标签图标（字节 + 可选主题色；无颜色时按图标原色渲染）。
#[derive(Clone, Debug, PartialEq)]
pub struct EditorFileIcon {
    pub bytes: Arc<[u8]>,
    pub color: Option<Hsla>,
}

/// 编辑器面板宿主：会话/断点/文件图标注入（组合根实现；缺失时显式降级）。
pub trait EditorPanelHost: 'static {
    fn session(&self, cx: &App) -> Option<Entity<EditorSession>>;
    fn breakpoints(&self, cx: &App) -> Vec<(std::path::PathBuf, Vec<u32>)>;
    fn observe_breakpoints(
        &self,
        cx: &mut Context<EditorPanel>,
        on_change: fn(&mut EditorPanel, &mut Context<EditorPanel>),
    );
    fn file_icon(&self, cx: &App, path: &std::path::Path) -> EditorFileIcon;
    /// 当前文件的编辑器通知横幅（`EditorNotificationProvider`，默认取通用通知源注册表）。
    fn notifications(&self, cx: &App, path: &Path) -> Vec<EditorNotification> {
        editor_notifications(cx, path)
    }
    /// 通知横幅动作按钮回调（例如“知道了”/“重新加载”）；默认空实现。
    fn on_notification_action(&self, _cx: &mut App, _notification_id: &str, _action: &str) {}
}

/// 编辑器通知来源：产品/插件可安装一个通知源给所有编辑器面板提供横幅。
pub trait EditorNotificationSource: 'static {
    fn collect(&self, cx: &App, path: &Path) -> Vec<EditorNotification>;
}

struct EditorNotificationSourceState(Option<Arc<dyn EditorNotificationSource>>);

impl Global for EditorNotificationSourceState {}

/// 安装通用编辑器通知源（覆盖已有）。
pub fn install_editor_notification_source(cx: &mut App, source: Arc<dyn EditorNotificationSource>) {
    cx.set_global(EditorNotificationSourceState(Some(source)));
}

/// 清除通用编辑器通知源。
pub fn clear_editor_notification_source(cx: &mut App) {
    cx.set_global(EditorNotificationSourceState(None));
}

/// 当前文件的通知横幅列表；未安装通知源时为空（不伪造数据）。
pub fn editor_notifications(cx: &App, path: &Path) -> Vec<EditorNotification> {
    cx.try_global::<EditorNotificationSourceState>()
        .and_then(|state| state.0.clone())
        .map(|source| source.collect(cx, path))
        .unwrap_or_default()
}

struct EditorPanelHostState(Option<std::sync::Arc<dyn EditorPanelHost>>);

impl Global for EditorPanelHostState {}

pub fn install_editor_panel_host(cx: &mut App, host: std::sync::Arc<dyn EditorPanelHost>) {
    cx.set_global(EditorPanelHostState(Some(host)));
}

fn editor_panel_host(cx: &App) -> std::sync::Arc<dyn EditorPanelHost> {
    cx.try_global::<EditorPanelHostState>()
        .and_then(|state| state.0.clone())
        .unwrap_or_else(|| std::sync::Arc::new(DefaultEditorPanelHost))
}

struct DefaultEditorPanelHost;

impl EditorPanelHost for DefaultEditorPanelHost {
    fn session(&self, _cx: &App) -> Option<Entity<EditorSession>> {
        None
    }

    fn breakpoints(&self, _cx: &App) -> Vec<(std::path::PathBuf, Vec<u32>)> {
        Vec::new()
    }

    fn observe_breakpoints(
        &self,
        _cx: &mut Context<EditorPanel>,
        _on_change: fn(&mut EditorPanel, &mut Context<EditorPanel>),
    ) {
    }

    fn file_icon(&self, cx: &App, path: &std::path::Path) -> EditorFileIcon {
        EditorFileIcon {
            bytes: current_file_icon(cx, path),
            color: None,
        }
    }
}

struct TabView {
    index: usize,
    id: u64,
    name: SharedString,
    dirty: bool,
    pinned: bool,
    preview: bool,
    icon: Arc<[u8]>,
    icon_color: Option<Hsla>,
    active: bool,
    editor: Entity<EditorState>,
}

pub struct EditorPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    host: std::sync::Arc<dyn EditorPanelHost>,
    session: Option<Entity<EditorSession>>,
    debug: Option<Entity<DebugRuntime>>,
    debugger_gutter: debugger_gutter::DebuggerGutter,
    last_active_tab: Option<u64>,
    preferred_mono_font: Option<SharedString>,
    visibility: (bool, bool, bool, bool),
    /// 标签溢出/右键菜单是否展开（IDEA-SHELL-08）。
    overflow_open: bool,
    overflow_origin: Point<Pixels>,
    /// 已关闭的编辑器通知横幅 id（仅当前面板生命周期内记忆）。
    dismissed_notifications: HashSet<String>,
    find_bar: find_bar::FindBarState,
    find_subscriptions: Vec<Subscription>,
    _observe: Option<Subscription>,
}

impl EditorPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let host = editor_panel_host(cx);
        let session = host.session(cx);
        let preferred = current_mono_font(cx);
        let preferred_mono_font = cx
            .text_system()
            .all_font_names()
            .binary_search(&preferred)
            .is_ok()
            .then(|| SharedString::from(preferred));
        let debug = session
            .as_ref()
            .filter(|session| crate::runtime::workspace::editor(cx).as_ref() == Some(*session))
            .and_then(|_| crate::runtime::workspace::debug(cx));
        let last_active_tab = session
            .as_ref()
            .and_then(|handle| handle.read(cx).active_tab_id());
        let observe = session.as_ref().map(|handle| {
            cx.observe(handle, |this, _, cx| {
                let active = this
                    .session
                    .as_ref()
                    .and_then(|session| session.read(cx).active_tab_id());
                if active != this.last_active_tab {
                    this.last_active_tab = active;
                    this.sync_breakpoint_gutter(cx);
                    if active.is_none() {
                        this.reset_find_without_tabs(cx);
                    } else if this.find_bar.visible {
                        this.sync_find_query(cx);
                        this.refresh_find_overview(cx);
                    }
                }
                cx.notify();
            })
        });
        let mut panel = Self {
            facts,
            focus_handle: cx.focus_handle(),
            host,
            session,
            debug,
            debugger_gutter: Default::default(),
            last_active_tab,
            preferred_mono_font,
            visibility: (true, false, true, true),
            overflow_open: false,
            overflow_origin: Point::default(),
            dismissed_notifications: HashSet::new(),
            find_bar: find_bar::FindBarState::default(),
            find_subscriptions: Vec::new(),
            _observe: observe,
        };
        if let Some(debug) = &panel.debug {
            cx.subscribe(debug, |panel, _, _: &BreakpointMarksChanged, cx| {
                panel.sync_breakpoint_gutter(cx);
            })
            .detach();
        } else {
            panel
                .host
                .observe_breakpoints(cx, |panel, cx| panel.sync_breakpoint_gutter(cx));
        }
        if last_active_tab.is_some() {
            panel.sync_breakpoint_gutter(cx);
        }
        panel
    }

    fn sync_breakpoint_gutter(&mut self, cx: &mut Context<Self>) {
        let gutter_icons = preferences::current(cx).gutter_icons;
        let marks = if gutter_icons {
            self.debug.as_ref().map_or_else(
                || self.host.breakpoints(cx),
                |debug| debug.read(cx).breakpoints().grouped(),
            )
        } else {
            Vec::new()
        };
        let reserve_column = gutter_icons && self.debug.is_some();
        let color = cx.theme().danger;
        if let Some(session) = self.session.clone() {
            session.update(cx, |session, cx| {
                session.apply_breakpoint_marks(&marks, color, reserve_column, cx);
            });
        }
    }

    fn sync_visibility(
        &mut self,
        preferences: &EditorPreferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = (
            preferences.line_numbers,
            preferences.whitespace,
            preferences.indent_guides,
            preferences.gutter_icons,
        );
        if next == self.visibility {
            return;
        }
        let before = std::mem::replace(&mut self.visibility, next);
        if (before.0, before.1, before.2) != (next.0, next.1, next.2)
            && let Some(session) = &self.session
        {
            let tabs: Vec<_> = session
                .read(cx)
                .tabs()
                .iter()
                .map(|tab| tab.editor().clone())
                .collect();
            for editor in tabs {
                editor.update(cx, |editor, cx| {
                    if before.0 != next.0 {
                        editor.set_line_number(next.0, window, cx);
                    }
                    if before.1 != next.1 {
                        editor.set_show_whitespaces(next.1, window, cx);
                    }
                    if before.2 != next.2 {
                        editor.set_indent_guides(next.2, window, cx);
                    }
                });
            }
        }
        if before.3 != next.3 {
            self.sync_breakpoint_gutter(cx);
        }
    }

    /// Esc 优先关闭编辑器 LSP 弹层（重命名 / 参数信息），否则交回编辑器处理。
    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        if self.overflow_open {
            self.overflow_open = false;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let handled = if let Some(session) = self.session.clone() {
            session.update(cx, |session, cx| {
                if session.has_rename_prompt() {
                    session.cancel_rename(window, cx);
                    true
                } else if session.has_signature_help() {
                    session.hide_signature_help(cx);
                    true
                } else {
                    false
                }
            })
        } else {
            false
        };
        if handled {
            cx.stop_propagation();
            return;
        }
        if self.find_bar.visible {
            self.close_find(window, cx);
            cx.stop_propagation();
        }
    }

    /// 方向/翻页键移动光标后刷新文档高亮，并收起参数信息弹层。
    fn on_key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !matches!(
            event.keystroke.key.as_str(),
            "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown"
        ) {
            return;
        }
        if let Some(session) = self.session.clone() {
            session.update(cx, |session, cx| {
                session.on_editor_caret_navigated(true, cx);
            });
        }
    }
}

impl EventEmitter<PanelEvent> for EditorPanel {}

impl Focusable for EditorPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for EditorPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for EditorPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn title_bar(&self, _: &App) -> bool {
        // 编辑区顶不带面板头：IDEA 的编辑区第一带就是标签条本身。
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for EditorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(header) = current_header(cx) else {
            return div().size_full();
        };
        let Some(editor) = current_editor(cx) else {
            return div().size_full();
        };
        let Some(settings) = current_settings(cx) else {
            return div().size_full();
        };
        let kit = cx.theme().clone();
        let preferences = preferences::current(cx);
        self.sync_visibility(&preferences, window, cx);
        if let Some(session) = &self.session {
            session.update(cx, |session, cx| {
                session.sync_code_vision(
                    preferences.code_vision_usages,
                    preferences.code_vision_authors,
                    cx,
                );
            });
        }
        let window_active = window.is_window_active();
        let (mut tabs, active_editor, active_path, recovered_tab) = match &self.session {
            Some(handle) => {
                let session = handle.read(cx);
                let container = session.tabbed_container();
                let tabs: Vec<TabView> = session
                    .tabs()
                    .iter()
                    .enumerate()
                    .map(|(index, tab)| {
                        let state = container.tabs.get(index);
                        TabView {
                            index,
                            id: tab.id(),
                            name: SharedString::from(
                                state
                                    .map(|state| state.title.clone())
                                    .unwrap_or_else(|| tab.name().to_owned()),
                            ),
                            dirty: state.map_or_else(|| tab.is_dirty(), |state| state.modified),
                            pinned: state.is_some_and(|state| state.pinned),
                            preview: state.is_some_and(|state| state.preview),
                            icon: self.host.file_icon(cx, tab.path()).bytes,
                            icon_color: self.host.file_icon(cx, tab.path()).color,
                            active: state.is_some_and(|state| state.active),
                            editor: tab.editor().clone(),
                        }
                    })
                    .collect();
                let active_tab = session.active_tab();
                let active_editor = active_tab.map(|tab| tab.editor().clone());
                let active_path = active_tab.map(|tab| tab.path().to_path_buf());
                let recovered_tab = active_tab.and_then(|tab| {
                    let document = tab.document();
                    (document.was_recovered() && document.is_dirty())
                        .then(|| (tab.id(), document.recovery_conflicts_with_disk()))
                });
                (tabs, active_editor, active_path, recovered_tab)
            }
            None => (Vec::new(), None, None, None),
        };
        if preferences.sort_tabs {
            tabs.sort_by_cached_key(|tab| tab.name.to_lowercase());
        }
        let recovery_banner = recovered_tab.map(|(id, conflict)| {
            EditorNotification::new(
                format!("{RECOVERY_BANNER_PREFIX}{id}"),
                "已恢复未保存的更改",
                if conflict {
                    "原文件已改变或无法读取，未覆盖磁盘上的内容。可以另存恢复副本。"
                } else {
                    "这些更改尚未写入原文件。请检查后保存，或另存为副本。"
                },
                UiTone::Warning,
            )
            .action("另存恢复副本")
        });
        let notifications: Vec<EditorNotification> = recovery_banner
            .into_iter()
            .chain(
                active_path
                    .as_deref()
                    .map(|path| self.host.notifications(cx, path))
                    .unwrap_or_default(),
            )
            .filter(|notification| !self.dismissed_notifications.contains(&notification.id))
            .collect();
        let banners: Vec<AnyElement> = notifications
            .iter()
            .map(|notification| notification_banner(notification, &kit, self.host.clone(), cx))
            .collect();
        let panel = cx.entity();
        let overflow_menu = self
            .overflow_open
            .then(|| overflow_menu(&editor, &tabs, self.overflow_origin, &panel, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_action(cx.listener(Self::on_search_action))
            .on_action(cx.listener(Self::on_replace_action))
            .child(strip(
                &editor,
                header.panel_background,
                header.font_size,
                window_active,
                &tabs,
                self.session.clone(),
                &panel,
                &preferences,
                cx,
            ))
            .children(banners)
            .child(content(
                &editor,
                &kit,
                &settings,
                active_editor,
                self.session.clone(),
                &self.find_bar,
                &preferences,
                self.preferred_mono_font.as_ref(),
                self.debug.as_ref().map(|_| &self.debugger_gutter),
                window,
                cx,
            ))
            .when_some(overflow_menu, |this, menu| this.child(menu))
    }
}

fn prompt_for_recovered_copy(
    panel: &Entity<EditorPanel>,
    tab_id: u64,
    window: &mut Window,
    cx: &mut App,
) {
    panel.update(cx, |panel, cx| {
        let Some(session) = panel.session.clone() else {
            return;
        };
        let Some(tab) = session
            .read(cx)
            .tabs()
            .iter()
            .find(|tab| tab.id() == tab_id)
        else {
            return;
        };
        let path = tab.path().to_path_buf();
        let Some(directory) = path.ancestors().skip(1).find(|dir| dir.is_dir()) else {
            crate::notifications::warning(window, cx, WORKSPACE_GROUP, "没有可用的保存目录");
            return;
        };
        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("untitled");
        let mut name = format!("{stem}.recovered");
        if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
            name.push('.');
            name.push_str(extension);
        }
        let receiver = cx.prompt_for_new_path(directory, Some(&name));
        cx.spawn_in(window, async move |panel, cx| {
            let Ok(selection) = receiver.await else {
                return;
            };
            let _ = panel.update_in(cx, |_, window, cx| {
                match selection {
                    Ok(Some(path)) => match session.read(cx).save_recovered_copy(tab_id, &path) {
                        Ok(()) => crate::notifications::info(
                            window,
                            cx,
                            WORKSPACE_GROUP,
                            format!("已保存恢复副本：{}", path.display()),
                        ),
                        Err(error) => crate::notifications::warning(
                            window,
                            cx,
                            WORKSPACE_GROUP,
                            format!("无法保存恢复副本：{error}"),
                        ),
                    },
                    Ok(None) => None,
                    Err(error) => crate::notifications::warning(
                        window,
                        cx,
                        WORKSPACE_GROUP,
                        format!("无法打开保存对话框：{error}"),
                    ),
                };
            });
        })
        .detach();
    });
}

fn tone_color(theme: &gpui_kit::component::Theme, tone: UiTone) -> Hsla {
    match tone {
        UiTone::Info => theme.info,
        UiTone::Success => theme.success,
        UiTone::Warning => theme.warning,
        UiTone::Error => theme.danger,
    }
}

/// 编辑器通知横幅：图标 + 标题/消息 + 动作按钮 + 关闭按钮（IDEA-SHELL-08）。
fn notification_banner(
    notification: &EditorNotification,
    kit: &gpui_kit::component::Theme,
    host: Arc<dyn EditorPanelHost>,
    cx: &Context<EditorPanel>,
) -> AnyElement {
    let Some(settings) = current_settings(cx) else {
        return div().into_any_element();
    };
    let accent = tone_color(kit, notification.tone);
    let tone_label = match notification.tone {
        UiTone::Info => "信息",
        UiTone::Success => "成功",
        UiTone::Warning => "警告",
        UiTone::Error => "错误",
    };
    let panel = cx.entity();
    let id = notification.id.clone();
    let close_id = SharedString::from(format!("editor-banner-close-{}", notification.id));
    let banner_id = SharedString::from(format!("{BANNER_ID_PREFIX}{}", notification.id));
    let aria = format!(
        "{tone_label}：{} {}",
        notification.title, notification.message
    );
    let mut row = div()
        .id(banner_id)
        .aria_label(aria)
        .test_support()
        .w_full()
        .min_h(px(34.))
        .px(px(12.))
        .py(px(6.))
        .flex()
        .items_center()
        .gap(px(8.))
        .bg(settings.sidebar_bg)
        .border_b(px(1.))
        .border_color(settings.border)
        .child(
            Icon::default()
                .data(&current_icon(cx, "notifications@20x20"))
                .size(px(16.))
                .text_color(accent),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(settings.text)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(SharedString::from(notification.title.clone()))
                .child(
                    div()
                        .text_color(settings.text_muted)
                        .child(SharedString::from(notification.message.clone())),
                ),
        );
    for (action_index, action) in notification.actions.iter().enumerate() {
        let action_label = action.clone();
        let host_for_action = host.clone();
        let id_for_action = notification.id.clone();
        let panel_for_action = panel.clone();
        row = row.child(
            div()
                .id(SharedString::from(format!(
                    "editor-banner-action-{}-{}",
                    notification.id, action_index
                )))
                .aria_label(action.clone())
                .test_support()
                .h(px(22.))
                .px(px(8.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .text_size(px(12.))
                .text_color(settings.link)
                .cursor_pointer()
                .hover({
                    let hover = settings.row_hover_bg;
                    move |style| style.bg(hover)
                })
                .on_click(move |_: &ClickEvent, window, cx| {
                    if let Some(tab) = id_for_action
                        .strip_prefix(RECOVERY_BANNER_PREFIX)
                        .and_then(|id| id.parse().ok())
                    {
                        prompt_for_recovered_copy(&panel_for_action, tab, window, cx);
                    } else {
                        host_for_action.on_notification_action(cx, &id_for_action, &action_label);
                    }
                    cx.stop_propagation();
                })
                .child(SharedString::from(action.clone())),
        );
    }
    row = row.child(
        div()
            .id(close_id)
            .aria_label("关闭通知")
            .test_support()
            .size(px(22.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover({
                let hover = settings.row_hover_bg;
                move |style| style.bg(hover)
            })
            .on_click(move |_: &ClickEvent, _window, cx| {
                panel.update(cx, |panel, cx| {
                    panel.dismissed_notifications.insert(id.clone());
                    cx.notify();
                });
                cx.stop_propagation();
            })
            .child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    current_icon(cx, "closeSmall").to_vec(),
                )))
                .w(px(14.))
                .h(px(14.)),
            ),
    );
    row.into_any_element()
}

/// 标签条：41 高（40 行带底 + 1 行下沿线），chip 横排。
#[allow(clippy::too_many_arguments)]
fn strip(
    editor: &Editor,
    panel_bg: Hsla,
    font_size: Pixels,
    window_active: bool,
    tabs: &[TabView],
    session: Option<Entity<EditorSession>>,
    panel: &Entity<EditorPanel>,
    preferences: &EditorPreferences,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let chips: Vec<_> = tabs
        .iter()
        .map(|tab| {
            chip(
                editor,
                panel_bg,
                font_size,
                window_active,
                tab,
                session.clone(),
                panel.clone(),
                preferences,
                cx,
            )
        })
        .collect();
    let overflow = (!tabs.is_empty()).then(|| {
        let panel = panel.clone();
        div()
            .id(OVERFLOW_TOGGLE_ID)
            .aria_label("所有打开的标签页")
            .test_support()
            .absolute()
            .right(px(8.))
            .top(px(6.))
            .w(px(26.))
            .h(px(26.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover({
                let hover = editor.chip_hover;
                move |style| style.bg(hover)
            })
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    let origin = point(event.position.x - px(280.), event.position.y + px(4.));
                    panel.update(cx, |panel, cx| {
                        panel.overflow_open = true;
                        panel.overflow_origin = origin;
                        cx.notify();
                    });
                },
            )
            .child(
                Icon::default()
                    .data(&current_icon(cx, "moreVertical"))
                    .size(px(16.))
                    .text_color(editor.chip_foreground),
            )
    });
    div()
        .id(STRIP_ID)
        .relative()
        .w_full()
        .h(editor.tab_strip_height)
        .pb(HAIRLINE)
        .overflow_hidden()
        .test_support()
        .child(
            div()
                .id(STRIP_LINE_ID)
                .absolute()
                .left_0()
                .bottom_0()
                .w_full()
                .h(HAIRLINE)
                .bg(editor.under_tabs_border)
                .test_support(),
        )
        .child(
            div()
                .absolute()
                .left(editor.chip_left)
                .top(editor.chip_margin)
                .h(editor.chip_height)
                .flex()
                .flex_row()
                .items_start()
                .gap(editor.tab_gap)
                .children(chips),
        )
        .when_some(overflow, |this, overflow| this.child(overflow))
}

#[allow(clippy::too_many_arguments)]
fn chip(
    editor: &Editor,
    panel_bg: Hsla,
    font_size: Pixels,
    window_active: bool,
    tab: &TabView,
    session: Option<Entity<EditorSession>>,
    panel: Entity<EditorPanel>,
    preferences: &EditorPreferences,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let selected = tab.active;
    let foreground = if selected {
        editor.chip_foreground
    } else {
        blend_colors_in_rgb(
            panel_bg,
            editor.chip_foreground,
            editor.tab_unselected_blend,
        )
    };
    let icon_alpha = if selected {
        1.0
    } else {
        editor.tab_unselected_alpha
    };
    let icon = preferences.show_tab_icon.then(|| {
        if let Some(color) = tab.icon_color {
            let mut color = color;
            color.a *= icon_alpha;
            Icon::default()
                .data(&tab.icon)
                .with_size(editor.chip_icon_size)
                .text_color(color)
                .into_any_element()
        } else {
            img(Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                tab.icon.to_vec(),
            )))
            .w(editor.chip_icon_size)
            .h(editor.chip_icon_size)
            .opacity(icon_alpha)
            .into_any_element()
        }
    });

    let index = tab.index;
    let session_for_chip = session.clone();
    let editor_for_chip = tab.editor.clone();
    let panel_for_right_click = panel;
    let mut el = div()
        .id(("editor-tab-chip", index))
        .h(editor.chip_height)
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .border(CHIP_BORDER)
        // 边框 1 计入盒内，padding 取 icon 落点减边框，图标/文字外边线与 8c 实测对齐。
        .pl(editor.chip_icon_offset - CHIP_BORDER)
        .pr(editor.tab_action_trailing)
        .gap(editor.tab_action_gap)
        .rounded(editor.chip_radius)
        .test_support()
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let Some(session) = session_for_chip.clone() else {
                return;
            };
            session.update(cx, |session, cx| session.set_active(index, cx));
            editor_for_chip.update(cx, |state, cx| state.focus(window, cx));
        })
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                panel_for_right_click.update(cx, |panel, cx| {
                    panel.overflow_open = true;
                    panel.overflow_origin = point(event.position.x, event.position.y + px(4.));
                    cx.notify();
                });
            },
        );
    if selected {
        let (bg, border) = if window_active {
            (editor.chip_bg_active, editor.chip_border_active)
        } else {
            (editor.chip_bg_inactive, editor.chip_border_inactive)
        };
        el = el.bg(bg).border_color(border);
    } else {
        let hover = editor.chip_hover;
        el = el
            .border_color(Hsla {
                a: 0.0,
                ..editor.chip_foreground
            })
            .hover(move |style| style.bg(hover));
    }
    let action = (preferences.show_tab_close || tab.dirty).then(|| {
        tab_action(editor, tab, session, preferences.show_tab_close, cx).into_any_element()
    });
    let (left, right) = if preferences.tab_close_on_right {
        (None, action)
    } else {
        (action, None)
    };
    el.when_some(left, |el, action| el.child(action))
        .when_some(icon, |el, icon| el.child(icon))
        .child(
            div()
                .text_size(font_size)
                .text_color(foreground)
                .whitespace_nowrap()
                .when(tab.preview, |this| this.italic())
                .child(tab.name.clone()),
        )
        .when(tab.pinned, |this| {
            this.child(
                div()
                    .id(("editor-tab-pin", index))
                    .aria_label("已固定标签")
                    .test_support()
                    .w(px(12.))
                    .h(px(12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::default()
                            .data(&current_icon(cx, "pin"))
                            .size(px(12.))
                            .text_color(foreground),
                    ),
            )
        })
        .when(tab.preview, |this| {
            this.child(
                div()
                    .id(("editor-tab-preview", index))
                    .aria_label("预览标签")
                    .test_support()
                    .text_size(px(10.))
                    .text_color(foreground)
                    .whitespace_nowrap()
                    .child("预览"),
            )
        })
        .when_some(right, |el, action| el.child(action))
}

/// 标签溢出/右键菜单：列出全部标签，支持激活、固定切换、预览切换。
fn overflow_menu(
    editor: &Editor,
    tabs: &[TabView],
    origin: Point<Pixels>,
    panel: &Entity<EditorPanel>,
    cx: &gpui_kit::App,
) -> AnyElement {
    let Some(settings) = current_settings(cx) else {
        return div().into_any_element();
    };
    let mut rows: Vec<AnyElement> = Vec::with_capacity(tabs.len());
    for tab in tabs {
        let index = tab.index;
        let fg = if tab.active {
            settings.text
        } else {
            settings.text_muted
        };
        let pin_label = if tab.pinned {
            "取消固定"
        } else {
            "固定标签"
        };
        let preview_label = if tab.preview {
            "取消预览"
        } else {
            "设为预览"
        };
        let panel_for_row = panel.clone();
        let panel_for_pin = panel.clone();
        let panel_for_preview = panel.clone();
        let row = div()
            .id(SharedString::from(format!("editor-overflow-tab-{index}")))
            .aria_label(tab.name.clone())
            .test_support()
            .h(px(24.))
            .mx(px(4.))
            .px(px(8.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(fg)
            .cursor_pointer()
            .when(tab.active, |this| this.bg(settings.row_selected_bg))
            .hover({
                let hover = settings.row_hover_bg;
                move |style| style.bg(hover)
            })
            .on_click(move |_: &ClickEvent, window, cx| {
                cx.stop_propagation();
                panel_for_row.update(cx, |panel, cx| {
                    if let Some(session) = panel.session.clone() {
                        session.update(cx, |session, cx| session.set_active(index, cx));
                        if let Some(tab) = panel.session.as_ref().and_then(|session| {
                            session
                                .read(cx)
                                .active_tab()
                                .map(|tab| tab.editor().clone())
                        }) {
                            tab.update(cx, |state, cx| state.focus(window, cx));
                        }
                    }
                    panel.overflow_open = false;
                    cx.notify();
                });
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(tab.preview, |this| this.italic())
                    .child(tab.name.clone()),
            )
            .when(tab.pinned, |this| {
                this.child(
                    Icon::default()
                        .data(&current_icon(cx, "pin"))
                        .size(px(12.))
                        .text_color(settings.link),
                )
            })
            .child(
                div()
                    .id(SharedString::from(format!("editor-overflow-pin-{index}")))
                    .aria_label(pin_label)
                    .test_support()
                    .size(px(20.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover({
                        let hover = settings.row_hover_bg;
                        move |style| style.bg(hover)
                    })
                    .on_click(move |_: &ClickEvent, _window, cx| {
                        cx.stop_propagation();
                        panel_for_pin.update(cx, |panel, cx| {
                            if let Some(session) = panel.session.clone() {
                                session
                                    .update(cx, |session, cx| session.toggle_tab_pinned(index, cx));
                            }
                            cx.notify();
                        });
                    })
                    .child(
                        Icon::default()
                            .data(&current_icon(cx, "pin"))
                            .size(px(12.))
                            .text_color(if tab.pinned {
                                settings.link
                            } else {
                                settings.icon
                            }),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!(
                        "editor-overflow-preview-{index}"
                    )))
                    .aria_label(preview_label)
                    .test_support()
                    .h(px(20.))
                    .px(px(4.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .text_color(if tab.preview {
                        settings.link
                    } else {
                        settings.text_muted
                    })
                    .cursor_pointer()
                    .hover({
                        let hover = settings.row_hover_bg;
                        move |style| style.bg(hover)
                    })
                    .on_click(move |_: &ClickEvent, _window, cx| {
                        cx.stop_propagation();
                        panel_for_preview.update(cx, |panel, cx| {
                            if let Some(session) = panel.session.clone() {
                                session.update(cx, |session, cx| {
                                    session.toggle_tab_preview(index, cx)
                                });
                            }
                            cx.notify();
                        });
                    })
                    .child("预览"),
            );
        rows.push(row.into_any_element());
    }
    let panel_for_outside = panel.clone();
    let menu = div()
        .id(OVERFLOW_MENU_ID)
        .aria_label("所有打开的标签页")
        .test_support()
        .occlude()
        .on_mouse_down_out(move |_: &MouseDownEvent, _window, cx| {
            panel_for_outside.update(cx, |panel, cx| {
                if panel.overflow_open {
                    panel.overflow_open = false;
                    cx.notify();
                }
            });
        })
        .w(px(280.))
        .py(px(4.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .rounded(px(8.))
        .bg(settings.menu_bg)
        .border_1()
        .border_color(settings.menu_border)
        .child(
            div()
                .px(px(12.))
                .py(px(4.))
                .text_size(px(11.))
                .text_color(settings.text_muted)
                .child(format!(
                    "打开的标签页（{}）· 固定 {} · 行高 {}",
                    tabs.len(),
                    editor.chip_height,
                    editor.line_pitch
                )),
        )
        .children(rows);
    deferred(
        anchored()
            .position(origin)
            .snap_to_window_with_margin(px(8.))
            .child(menu),
    )
    .into_any_element()
}

fn tab_action(
    editor: &Editor,
    tab: &TabView,
    session: Option<Entity<EditorSession>>,
    close_enabled: bool,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let index = tab.index;
    let id = tab.id;
    let dirty = tab.dirty;
    let action = div()
        .id(("editor-tab-action", index))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(editor.tab_action_size)
        .h(editor.tab_action_size)
        .test_support()
        .when(close_enabled, |action| {
            action.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                let Some(session) = session.clone() else {
                    return;
                };
                let Some((index, tab)) = session
                    .read(cx)
                    .tabs()
                    .iter()
                    .enumerate()
                    .find(|(_, tab)| tab.id() == id)
                else {
                    return;
                };
                if !tab.is_dirty() {
                    session.update(cx, |session, cx| session.close_tab(index, cx));
                    return;
                }
                let description = format!("“{}”有未保存的更改。关闭后这些更改会丢失。", tab.name());
                window.open_alert_dialog(cx, move |alert, _, _| {
                    let session = session.clone();
                    alert
                        .title("关闭文件")
                        .description(description.clone())
                        .confirm()
                        .ok_text("不保存并关闭")
                        .ok_variant(ButtonVariant::Danger)
                        .cancel_text("取消")
                        .on_ok(move |_, window, cx| {
                            if let Err(message) = session
                                .update(cx, |session, cx| session.discard_and_close_tab(id, cx))
                            {
                                crate::notifications::warning(window, cx, WORKSPACE_GROUP, message);
                            }
                            true
                        })
                });
            })
        });
    if dirty {
        action
            .child(
                div()
                    .w(editor.dirty_dot_size)
                    .h(editor.dirty_dot_size)
                    .rounded(editor.dirty_dot_size / 2.0)
                    .bg(editor.dirty_marker),
            )
            .into_any_element()
    } else {
        action
            .child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    current_icon(cx, "closeSmall").to_vec(),
                )))
                .w(editor.tab_action_size)
                .h(editor.tab_action_size),
            )
            .into_any_element()
    }
}

#[allow(clippy::too_many_arguments)]
fn content(
    editor: &Editor,
    kit: &gpui_kit::component::Theme,
    settings: &crate::design::Settings,
    active_editor: Option<Entity<EditorState>>,
    session: Option<Entity<EditorSession>>,
    find_bar: &find_bar::FindBarState,
    preferences: &EditorPreferences,
    preferred_mono_font: Option<&SharedString>,
    debugger_gutter: Option<&debugger_gutter::DebuggerGutter>,
    window: &Window,
    cx: &mut Context<EditorPanel>,
) -> impl IntoElement {
    let mut container = div()
        .id(CONTENT_ID)
        .relative()
        .flex_1()
        .w_full()
        .overflow_hidden();
    if let Some(session) = session.clone() {
        container = container.on_mouse_up(
            MouseButton::Left,
            move |_: &MouseUpEvent, _window, cx: &mut App| {
                session.update(cx, |session, cx| {
                    session.on_editor_caret_navigated(true, cx);
                });
            },
        );
    }
    let (rename_popup, signature_popup) =
        if let (Some(state), Some(session)) = (&active_editor, &session) {
            let (rename, signature) = {
                let session = session.read(cx);
                (session.rename_prompt_view(), session.signature_help_view())
            };
            let rename = rename.map(|view| rename_popup(state.clone(), session.clone(), view));
            let signature = signature.map(|view| signature_help_popup(state.clone(), view));
            (rename, signature)
        } else {
            (None, None)
        };
    if let Some(state) = active_editor {
        if let (Some(gutter), Some(session)) = (debugger_gutter, &session) {
            container = gutter.install(container, &state, session);
        }
        // The debugger's 6px decoration strip and toolkit's 4px gap occupy
        // part of the existing gutter; enabling it must not shift the code.
        let gutter_gap = if debugger_gutter.is_some() && preferences.gutter_icons {
            editor.gutter_gap - px(10.)
        } else {
            editor.gutter_gap
        };
        let (code_font, code_size, code_pitch) = match preferences.font.as_deref() {
            Some(custom) => (custom.font.clone(), px(custom.size), px(custom.pitch)),
            None => (
                font(preferred_mono_font.unwrap_or(&kit.mono_font_family).clone()),
                kit.mono_font_size,
                editor.line_pitch,
            ),
        };
        let menu_state = state.clone();
        let builder = KitEditor::new(&state)
            .bordered(false)
            .appearance(false)
            .font(code_font.clone())
            .text_size(code_size)
            .line_height(code_pitch)
            .gutter_style(
                GutterStyle::default()
                    .with_gap(gutter_gap)
                    .with_line_number_color(editor.line_number_fg)
                    .with_active_line_number_color(editor.line_number_fg_current)
                    .with_line_number_font_family(code_font.family.clone())
                    .with_line_number_font_size(code_size),
            )
            .context_menu(move |menu, _, cx| {
                use gpui_kit::base::input::InputContextMenuCapabilities;
                use gpui_kit::component::input::default_context_menu;
                let has_selection = menu_state
                    .read(cx)
                    .selected_text()
                    .as_str()
                    .is_some_and(|slice| !slice.is_empty());
                let capabilities = InputContextMenuCapabilities::new()
                    .code_editor(true)
                    .selection(has_selection)
                    .go_to_definition(true)
                    .code_actions(true);
                let menu = default_context_menu(menu, capabilities);
                populate_native_menu(menu, CommandPlace::EditorPopup, cx)
            })
            .size_full();
        container = container
            .child(builder)
            .when(preferences.line_numbers, |container| {
                container.child(separator(&state, editor.gutter_separator))
            });
        if let Some(session) = &session {
            let lines = session.read(cx).code_vision_lines();
            if let Some(vision) = code_vision::render(&state, session, lines, settings, cx) {
                container = container.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .top(find_bar.bottom())
                        .child(vision),
                );
            }
            let columns = session.read(cx).guide_columns(preferences.right_margin);
            if let Some(guides) = guides::render(
                &state,
                columns,
                &code_font,
                code_size,
                editor.gutter_separator,
            ) {
                container = container.child(guides);
            }
            if let Some(inspection) = inspection::render(
                session,
                &state,
                kit,
                settings,
                find_bar.bottom() + px(4.),
                cx,
            ) {
                container = container.child(inspection.rail).child(inspection.summary);
            }
        }
        if let Some(popup) = rename_popup {
            container = container.child(popup);
        }
        if let Some(popup) = signature_popup {
            container = container.child(popup);
        }
        if find_bar.visible {
            let panel = cx.entity();
            container = container.child(find_bar::render_find_bar(
                &panel,
                find_bar,
                editor,
                settings,
                Some(&state),
                window,
                cx,
            ));
        }
    } else {
        container = container.child(empty_hint(editor));
    }
    container.test_support()
}

/// 空编辑区提示：动作/快捷键双色文本，水平居中，首行基线取内容高度的 37.5%。
fn empty_hint(editor: &Editor) -> impl IntoElement {
    let rows: Vec<_> = EMPTY_HINT_LINES
        .iter()
        .enumerate()
        .map(|(index, (label, shortcut))| {
            let mut row = div()
                .id(("editor-empty-hint-line", index))
                .test_support()
                .h(editor.empty_hint_line_pitch)
                .flex()
                .items_center()
                .whitespace_nowrap()
                .text_size(editor.empty_hint_font_size)
                .line_height(editor.empty_hint_line_pitch)
                .text_color(editor.empty_hint_label_foreground)
                .child(*label);
            if let Some(shortcut) = shortcut {
                row = row.child(div().w(editor.empty_hint_gap)).child(
                    div()
                        .text_color(editor.empty_hint_shortcut_foreground)
                        .child(*shortcut),
                );
            }
            row
        })
        .collect();
    div()
        .id(EMPTY_HINT_ID)
        .aria_label("空编辑区提示")
        .test_support()
        .absolute()
        .top(relative(EMPTY_HINT_HEIGHT_RATIO))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .relative()
                .top(px(-f32::from(editor.empty_hint_baseline_lift)))
                .children(rows),
        )
}

/// Gutter 跟随当前帧的文字原点，而不是在字体、折叠栏或行号位数变化后停在旧列。
fn separator(editor: &Entity<EditorState>, color: Hsla) -> impl IntoElement {
    let editor = editor.clone();
    canvas(
        move |bounds, window, cx| {
            let state = editor.read(cx);
            let left = state.input_bounds().left() + state.line_number_width() - px(3.);
            if left < bounds.left() || left + HAIRLINE > bounds.right() {
                return None;
            }
            let mut line = div()
                .id(SEPARATOR_ID)
                .test_support()
                .w(HAIRLINE)
                .h(bounds.size.height)
                .bg(color)
                .into_any_element();
            line.layout_as_root(
                size(
                    AvailableSpace::Definite(HAIRLINE),
                    AvailableSpace::Definite(bounds.size.height),
                ),
                window,
                cx,
            );
            line.prepaint_at(point(left, bounds.top()), window, cx);
            Some(line)
        },
        |_, line, window, cx| {
            if let Some(mut line) = line {
                line.paint(window, cx);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// 通用编辑区中心面板描述（不绑定语言/产品）。
pub fn editor_contribution() -> keyide_platform::tool_windows::ToolWindowDescriptor {
    keyide_platform::tool_windows::ToolWindowDescriptor::new(
        "editor",
        "编辑区",
        keyide_platform::tool_windows::ToolWindowAnchor::Center,
        0,
    )
    .with_hint("编辑文件")
    .with_closable(false)
}

/// 核心框架插件：通过统一 Plugin 通道描述核心能力并贡献核心编辑区。
pub struct CorePlugin;

impl keyide_platform::plugin::Plugin for CorePlugin {
    fn descriptor(&self) -> keyide_platform::plugin::PluginDescriptor {
        keyide_platform::plugin::PluginDescriptor::new(
            "core",
            "Core Language Pack",
            env!("CARGO_PKG_VERSION"),
        )
    }

    fn contribute(&self, host: &mut keyide_platform::plugin::PluginHost<'_>) {
        keyide_platform::tool_windows::contribute(host, editor_contribution());
    }
}

/// 编辑区面板工厂。
pub fn editor_factory(facts: PanelFacts) -> crate::panels::PanelFactory {
    std::sync::Arc::new(move |_, cx| {
        gpui_kit::component::dock::panel_handle(cx.new(move |cx| EditorPanel::new(facts, cx)))
    })
}

/// 安装通用面板工厂解析器兜底：编辑区走 [`editor_factory`]，其余走通用默认工厂。
pub fn install_factory_resolver(cx: &mut App) {
    crate::tool_windows::registry::install_panel_factory_resolver(
        cx,
        std::rc::Rc::new(|name, facts| (name == "editor").then(|| editor_factory(facts))),
    );
}
