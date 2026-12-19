//! 中心编辑区：真实多标签会话（P2）+ gpui-kit `Editor` 可编辑内容区。
//!
//! 标签条沿用 8c 的无损实测几何（带高 41、chip 高 28、圆角 3、首 chip 左 5/上 6），并按
//! `IslandsTabPainter` 的 `hOffset=4` 把相邻 chip 间距定为 8；chip 宽度随文件名动态计算。
//! 选中态按窗口焦点使用 `EditorTabs.underlined*`（激活）或 `inactiveUnderlined*`（非激活），
//! 未选中态无底无框，文字用 `ColorUtil.blendColorsInRgb` 变淡、图标 alpha = 0.75。
//! 右侧动作位干净时显示 `closeSmall_dark.svg`，脏时按 `CloseTab.DotIcon` 画蓝色圆点。

use std::sync::Arc;

use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Editor as KitEditor, EditorState, GutterStyle};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    Global, Hsla, Image, ImageFormat, InteractiveElement as _, IntoElement, KeyDownEvent,
    KeyUpEvent, MouseButton, MouseUpEvent, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    img, px, relative,
};
use keyide_platform::commands::CommandPlace;

use crate::actions::carrier::populate_native_menu;
use crate::design::{
    Editor, blend_colors_in_rgb, current_editor, current_file_icon, current_header, current_icon,
};
use crate::editor::popups::{rename_popup, signature_help_popup};
use crate::editor::session::EditorSession;
use crate::panels::PanelFacts;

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
    name: SharedString,
    dirty: bool,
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
    last_active_tab: Option<u64>,
    _observe: Option<Subscription>,
}

impl EditorPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let host = editor_panel_host(cx);
        let session = host.session(cx);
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
                }
                cx.notify();
            })
        });
        let mut panel = Self {
            facts,
            focus_handle: cx.focus_handle(),
            host,
            session,
            last_active_tab,
            _observe: observe,
        };
        panel
            .host
            .observe_breakpoints(cx, |panel, cx| panel.sync_breakpoint_gutter(cx));
        if last_active_tab.is_some() {
            panel.sync_breakpoint_gutter(cx);
        }
        panel
    }

    fn sync_breakpoint_gutter(&mut self, cx: &mut Context<Self>) {
        let marks = self.host.breakpoints(cx);
        let color = cx.theme().danger;
        if let Some(session) = self.session.clone() {
            session.update(cx, |session, cx| {
                session.apply_breakpoint_marks(&marks, color, cx);
            });
        }
    }

    /// Esc 优先关闭编辑器 LSP 弹层（重命名 / 参数信息），否则交回编辑器处理。
    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let handled = session.update(cx, |session, cx| {
            if session.has_rename_prompt() {
                session.cancel_rename(window, cx);
                true
            } else if session.has_signature_help() {
                session.hide_signature_help(cx);
                true
            } else {
                false
            }
        });
        if handled {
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
        let kit = cx.theme().clone();
        let window_active = window.is_window_active();
        let (tabs, active_editor) = match &self.session {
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
                            name: SharedString::from(
                                state
                                    .map(|state| state.title.clone())
                                    .unwrap_or_else(|| tab.name().to_owned()),
                            ),
                            dirty: state.map_or_else(|| tab.is_dirty(), |state| state.modified),
                            icon: self.host.file_icon(cx, tab.path()).bytes,
                            icon_color: self.host.file_icon(cx, tab.path()).color,
                            active: state.is_some_and(|state| state.active),
                            editor: tab.editor().clone(),
                        }
                    })
                    .collect();
                let active_editor = session.active_tab().map(|tab| tab.editor().clone());
                (tabs, active_editor)
            }
            None => (Vec::new(), None),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .child(strip(
                &editor,
                header.panel_background,
                header.font_size,
                window_active,
                &tabs,
                self.session.clone(),
                cx,
            ))
            .child(content(
                &editor,
                &kit,
                active_editor,
                self.session.clone(),
                cx,
            ))
    }
}

/// 标签条：41 高（40 行带底 + 1 行下沿线），chip 横排。
fn strip(
    editor: &Editor,
    panel_bg: Hsla,
    font_size: Pixels,
    window_active: bool,
    tabs: &[TabView],
    session: Option<Entity<EditorSession>>,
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
                cx,
            )
        })
        .collect();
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
}

fn chip(
    editor: &Editor,
    panel_bg: Hsla,
    font_size: Pixels,
    window_active: bool,
    tab: &TabView,
    session: Option<Entity<EditorSession>>,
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
    let icon = if let Some(color) = tab.icon_color {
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
    };

    let index = tab.index;
    let session_for_chip = session.clone();
    let editor_for_chip = tab.editor.clone();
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
        });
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
    el.child(icon)
        .child(
            div()
                .text_size(font_size)
                .text_color(foreground)
                .whitespace_nowrap()
                .child(tab.name.clone()),
        )
        .child(tab_action(editor, tab, session, cx))
}

fn tab_action(
    editor: &Editor,
    tab: &TabView,
    session: Option<Entity<EditorSession>>,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let index = tab.index;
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
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let Some(session) = session.clone() else {
                return;
            };
            if !dirty {
                session.update(cx, |session, cx| session.close_tab(index, cx));
                return;
            }
            let session_for_dialog = session.clone();
            window.open_alert_dialog(cx, move |alert, _, _| {
                let session = session_for_dialog.clone();
                alert
                    .title("关闭文件")
                    .description("文件有未保存的更改。关闭后这些更改会丢失。")
                    .confirm()
                    .ok_text("不保存并关闭")
                    .ok_variant(ButtonVariant::Danger)
                    .cancel_text("取消")
                    .on_ok(move |_, _, cx| {
                        session.update(cx, |session, cx| session.close_tab(index, cx));
                        true
                    })
            });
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

fn content(
    editor: &Editor,
    kit: &gpui_kit::component::Theme,
    active_editor: Option<Entity<EditorState>>,
    session: Option<Entity<EditorSession>>,
    cx: &mut Context<EditorPanel>,
) -> impl IntoElement {
    let mut container = div()
        .id(CONTENT_ID)
        .relative()
        .flex_1()
        .w_full()
        .overflow_hidden()
        .test_support();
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
        let menu_state = state.clone();
        let builder = KitEditor::new(&state)
            .bordered(false)
            .appearance(false)
            .line_height(editor.line_pitch)
            .gutter_style(
                GutterStyle::default()
                    .with_gap(editor.gutter_gap)
                    .with_line_number_color(editor.line_number_fg)
                    .with_active_line_number_color(editor.line_number_fg_current)
                    .with_line_number_font_family(kit.mono_font_family.clone())
                    .with_line_number_font_size(kit.mono_font_size),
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
        container = container.child(builder).child(separator(editor));
        if let Some(popup) = rename_popup {
            container = container.child(popup);
        }
        if let Some(popup) = signature_popup {
            container = container.child(popup);
        }
    } else {
        container = container.child(empty_hint(editor));
    }
    container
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

/// gutter 右缘分隔竖线：画在内容区 x = gutter_width 列，顶到底。
fn separator(editor: &Editor) -> impl IntoElement {
    div()
        .id(SEPARATOR_ID)
        .absolute()
        .left(editor.gutter_width)
        .top_0()
        .bottom_0()
        .w(HAIRLINE)
        .bg(editor.gutter_separator)
        .test_support()
}

/// 通用编辑区中心面板描述（不绑定语言/产品）。
pub fn editor_contribution() -> keyide_platform::tool_windows::ToolWindowDescriptor {
    keyide_platform::tool_windows::ToolWindowDescriptor::new(
        "editor",
        "编辑区",
        keyide_platform::tool_windows::ToolWindowAnchor::Center,
        0,
    )
    .with_hint("编辑器占位：拖拽标签可以把它拆成两栏。")
    .with_closable(false)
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
