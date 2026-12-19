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
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, Image,
    ImageFormat, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseUpEvent, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    img, px, relative,
};
use keyide_platform::vfs::FileType;

use crate::dock::tree;
use crate::editor_session::EditorSession;
use crate::plugin::PanelFacts;
use crate::theme::{self, Editor};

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
/// `DefaultEditorEmptyTextProvider.appendEmptyText` 的六行文案（中文 CLion 2026.3）。
const EMPTY_HINT_LINES: &[(&str, Option<&str>)] = &[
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

struct TabView {
    index: usize,
    name: SharedString,
    dirty: bool,
    file_type: FileType,
    active: bool,
    editor: Entity<EditorState>,
}

pub struct EditorPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    session: Option<Entity<EditorSession>>,
    debug: Option<Entity<crate::debug::DebugRuntime>>,
    last_active_tab: Option<u64>,
    _observe: Option<Subscription>,
    _observe_debug: Option<Subscription>,
}

impl EditorPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let session = crate::workspace_session::editor(cx);
        let debug = crate::workspace_session::debug(cx);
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
        let observe_debug = debug.as_ref().map(|handle| {
            cx.observe(handle, |this, _, cx| {
                this.sync_breakpoint_gutter(cx);
                cx.notify();
            })
        });
        let mut panel = Self {
            facts,
            focus_handle: cx.focus_handle(),
            session,
            debug,
            last_active_tab,
            _observe: observe,
            _observe_debug: observe_debug,
        };
        if last_active_tab.is_some() {
            panel.sync_breakpoint_gutter(cx);
        }
        panel
    }

    fn sync_breakpoint_gutter(&mut self, cx: &mut Context<Self>) {
        let marks = self
            .debug
            .as_ref()
            .map(|debug| debug.read(cx).breakpoints().grouped())
            .unwrap_or_default();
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
        // 编辑区顶不带面板头：CLion 的编辑区第一带就是标签条本身。
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for EditorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = theme::header(cx).clone();
        let kit = cx.theme().clone();
        let editor = theme::editor(cx).clone();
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
                            file_type: crate::language::file_types(cx).file_type(tab.path()),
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
        theme::blend_colors_in_rgb(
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
    let icon_bytes = tree::file_type_icon_for(cx, &tab.file_type);
    let icon = if tab.file_type.id() == "rust" {
        let mut color = tree::art(tree::RUST_FILE_COLOR);
        color.a *= icon_alpha;
        Icon::default()
            .data(&icon_bytes)
            .with_size(editor.chip_icon_size)
            .text_color(color)
            .into_any_element()
    } else {
        img(Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            icon_bytes.to_vec(),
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
                    theme::icons::icon(cx, "closeSmall").to_vec(),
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
            let rename = rename.map(|view| {
                crate::dock::editor_popups::rename_popup(state.clone(), session.clone(), view)
            });
            let signature = signature
                .map(|view| crate::dock::editor_popups::signature_help_popup(state.clone(), view));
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
                crate::action::carrier::populate_native_menu(
                    menu,
                    crate::action::Place::EditorPopup,
                    cx,
                )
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

#[cfg(test)]
mod breakpoint_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::test_harness::open;
    use crate::plugin::PanelName;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext as _, Rgba, TestAppContext};
    use keyide_platform::language::LanguageService;

    fn temp_file(tag: &str, name: &str, text: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let root =
            std::env::temp_dir().join(format!("keyide-editor-panel-{}-{tag}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        let file = root.join(name);
        std::fs::write(&file, text).expect("写测试文件");
        (root, file)
    }

    #[gpui_kit::test]
    fn the_editor_panel_takes_the_token_strip_band(cx: &mut TestAppContext) {
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let want = f32::from(crate::theme::editor(cx).tab_strip_height);
            let band = f32::from(window.find(STRIP_ID).bounds().size.height);
            assert_eq!(band, want, "标签条带高该读令牌，而不是复用面板头那档");
            assert!(
                window.try_find(crate::dock::skin::HEADER_ID).is_none(),
                "编辑区还挂着皮肤层的面板头带"
            );
            assert!(
                window.find(CONTENT_ID).bounds().size.height > px(0.),
                "没有标签时内容区仍占满剩余空间"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_empty_editor_shows_the_six_centered_shortcut_hints(cx: &mut TestAppContext) {
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let content = window.find(CONTENT_ID).bounds();
            let hint = window.find(EMPTY_HINT_ID).bounds();
            let tokens = crate::theme::editor(cx).clone();
            assert_eq!(f32::from(hint.size.width), f32::from(content.size.width));
            let mut first_x: Option<f32> = None;
            let mut first_y: Option<f32> = None;
            for index in 0..EMPTY_HINT_LINES.len() {
                let line = window.find(("editor-empty-hint-line", index)).bounds();
                assert_eq!(
                    f32::from(line.size.height),
                    f32::from(tokens.empty_hint_line_pitch)
                );
                if let (Some(x), Some(y)) = (first_x, first_y) {
                    assert_eq!(f32::from(line.origin.x), x, "提示行左边应对齐");
                    let want_y = y + f32::from(tokens.empty_hint_line_pitch) * index as f32;
                    assert!(
                        (f32::from(line.origin.y) - want_y).abs() <= 0.5,
                        "第 {index} 行行距应为 {}",
                        f32::from(tokens.empty_hint_line_pitch)
                    );
                } else {
                    first_x = Some(f32::from(line.origin.x));
                    first_y = Some(f32::from(line.origin.y));
                }
            }
            assert!(
                window.try_find(EMPTY_HINT_ID).is_some(),
                "没有标签时显示空编辑区提示"
            );
        })
        .unwrap();

        let (root, file) = temp_file("empty-hint-hidden", "main.rs", "fn main() {}\n");
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
            });
            window.render_frame(cx);
            assert!(
                window.try_find(EMPTY_HINT_ID).is_none(),
                "打开文件后应隐藏空编辑区提示"
            );
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn a_single_tab_lands_on_the_measured_chip_geometry(cx: &mut TestAppContext) {
        let (root, file) = temp_file("single-chip", "main.rs", "fn main() {}\n");
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("WorkspaceSession 应已装配");
            let project = crate::kernel::project(cx).expect("内核应已装配");
            let vfs = project.vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
            });
            window.render_frame(cx);
            let tokens = crate::theme::editor(cx).clone();
            let band = window.find(STRIP_ID).bounds();
            let chip = window.find(("editor-tab-chip", 0usize)).bounds();
            let action = window.find(("editor-tab-action", 0usize)).bounds();
            assert_eq!(f32::from(chip.size.height), f32::from(tokens.chip_height));
            assert_eq!(
                f32::from(chip.origin.x - band.origin.x),
                f32::from(tokens.chip_left)
            );
            assert_eq!(
                f32::from(chip.origin.y - band.origin.y),
                f32::from(tokens.chip_margin)
            );
            assert_eq!(
                f32::from(action.size.width),
                f32::from(tokens.tab_action_size)
            );
            // 动态宽：至少容纳图标/间距/动作位，不沿用旧的固定 94。
            let min_width = f32::from(tokens.chip_icon_offset)
                + f32::from(tokens.chip_icon_size)
                + f32::from(tokens.tab_action_gap) * 2.0
                + f32::from(tokens.tab_action_size)
                + f32::from(tokens.tab_action_trailing);
            assert!(f32::from(chip.size.width) > min_width);
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn multiple_tabs_sit_side_by_side_with_the_token_gap(cx: &mut TestAppContext) {
        let (root, a) = temp_file("multi-chip", "a.txt", "alpha\n");
        let b = root.join("b.md");
        std::fs::write(&b, "# beta\n").expect("写 b");
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session.open_file(&a, &vfs, window, cx).expect("打开 a");
                session.open_file(&b, &vfs, window, cx).expect("打开 b");
            });
            window.render_frame(cx);
            let tokens = crate::theme::editor(cx).clone();
            let first = window.find(("editor-tab-chip", 0usize)).bounds();
            let second = window.find(("editor-tab-chip", 1usize)).bounds();
            let gap = second.origin.x - first.origin.x - first.size.width;
            assert!((f32::from(gap) - f32::from(tokens.tab_gap)).abs() <= 0.5);
            assert_eq!(first.origin.y, second.origin.y);
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn the_gutter_separator_marks_the_token_column(cx: &mut TestAppContext) {
        let (root, file) = temp_file("separator", "demo.txt", "hello\nworld\n");
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
            });
            window.render_frame(cx);
            let want = f32::from(crate::theme::editor(cx).gutter_width);
            let content = window.find(CONTENT_ID).bounds();
            let line = window.find(SEPARATOR_ID).bounds();
            assert_eq!(f32::from(line.origin.x - content.origin.x), want);
            assert_eq!(f32::from(line.size.width), 1.0);
            assert_eq!(f32::from(line.size.height), f32::from(content.size.height));
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn the_editor_line_pitch_comes_from_the_token(cx: &mut TestAppContext) {
        let (root, file) = temp_file("pitch", "demo.txt", "one\ntwo\n");
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
            });
            window.render_frame(cx);
            let state = session
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .clone();
            assert_eq!(
                state.read(cx).line_height().map(f32::from),
                Some(22.0),
                "行距必须落在实测 22 上"
            );
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn editing_a_tab_marks_it_dirty_without_losing_the_document(cx: &mut TestAppContext) {
        let (root, file) = temp_file("dirty-state", "dirty.txt", "orig\n");
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
            });
            window.render_frame(cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            window.input("dirty ", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            window.render_frame(cx);
            let tab = session.read(cx).active_tab().expect("活动标签");
            assert!(tab.is_dirty(), "输入后 Document 必须变脏");
            assert_eq!(tab.document().text(), "dirty orig\n");
            assert!(window.try_find(("editor-tab-action", 0usize)).is_some());
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn clicking_close_on_a_clean_tab_closes_it(cx: &mut TestAppContext) {
        let (root, file) = temp_file("clean-close", "clean.txt", "clean\n");
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
            });
            window.render_frame(cx);
            window.click(("editor-tab-action", 0usize), cx);
            window.render_frame(cx);
            assert!(session.read(cx).tabs().is_empty());
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn the_editor_surface_is_injected_into_the_highlight_theme(cx: &mut TestAppContext) {
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let tokens = crate::theme::editor(cx);
            let style = &gpui_kit::component::Theme::global(cx).highlight_theme.style;
            assert_eq!(
                Rgba::from(style.editor_active_line.expect("光标行色未注入")),
                Rgba::from(tokens.caret_row_bg)
            );
            assert_eq!(
                Rgba::from(style.editor_background.expect("编辑区底色未注入")),
                Rgba::from(gpui_kit::Hsla::transparent_black())
            );
            assert_eq!(
                Rgba::from(style.editor_foreground.expect("代码前景未注入")),
                Rgba::from(tokens.code_text)
            );
            assert_eq!(
                Rgba::from(style.editor_gutter_background.expect("行号区底色未注入")),
                Rgba::from(gpui_kit::Hsla::transparent_black())
            );
            let settings = crate::theme::settings(cx);
            let theme = gpui_kit::component::Theme::global(cx);
            assert_eq!(
                Rgba::from(theme.popover),
                Rgba::from(settings.menu_bg),
                "补全/悬停弹层底色必须对齐 CLion Popup.background"
            );
            assert_eq!(
                Rgba::from(theme.border),
                Rgba::from(settings.menu_border),
                "弹层描边必须对齐 CLion Popup.borderColor"
            );
            assert_eq!(
                Rgba::from(theme.list_active),
                Rgba::from(settings.row_selected_bg),
                "弹层选中行必须对齐 blue-50"
            );
            assert_eq!(
                Rgba::from(theme.blue),
                Rgba::from(settings.link),
                "补全匹配高亮应使用 CLion text-link"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn parameter_info_popup_renders_clion_style_tokens_and_escape_closes(cx: &mut TestAppContext) {
        use gpui_kit::Focusable as _;
        use keyide_platform::language::{
            LanguageCapabilities, LanguageFuture, LineColumn, ParameterInformation, SignatureHelp,
            SignatureInformation,
        };

        struct SignatureService;
        impl LanguageService for SignatureService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    signature_help: true,
                    ..Default::default()
                }
            }
            fn signature_help(
                &self,
                _path: &std::path::Path,
                _position: LineColumn,
            ) -> LanguageFuture<Option<SignatureHelp>> {
                Box::pin(async move {
                    Ok(Some(SignatureHelp {
                        signatures: vec![
                            SignatureInformation {
                                label: "fn add(left: i32, right: i32) -> i32".into(),
                                documentation: Some("两数相加".into()),
                                parameters: vec![
                                    ParameterInformation {
                                        label: "left: i32".into(),
                                        documentation: None,
                                    },
                                    ParameterInformation {
                                        label: "right: i32".into(),
                                        documentation: None,
                                    },
                                ],
                            },
                            SignatureInformation {
                                label: "fn add(a: f64, b: f64) -> f64".into(),
                                documentation: None,
                                parameters: Vec::new(),
                            },
                        ],
                        active_signature: Some(0),
                        active_parameter: Some(1),
                    }))
                })
            }
        }

        let (root, file) = temp_file("signature-popup", "main.rs", "fn main() { add(1, 2); }\n");
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
                assert!(session.attach_language_service_for_test(
                    &file,
                    "rust",
                    Arc::new(SignatureService),
                ));
                let editor = session.active_tab().unwrap().editor().clone();
                let offset = "fn main() { add(1, ".len();
                editor.update(cx, |state, cx| state.set_selected_range(offset..offset, cx));
                session.request_signature_help(cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let popup = window.find("signature-help-popup");
            assert!(
                popup
                    .label()
                    .is_some_and(|text| text.contains("add(left: i32")),
                "参数弹层 ARIA 标签应包含签名文本"
            );
            assert_eq!(
                window.find("signature-help-signature").label(),
                Some("fn add(left: i32, right: i32) -> i32")
            );
            assert_eq!(
                window.find("signature-help-documentation").label(),
                Some("两数相加")
            );
            assert_eq!(window.find("signature-help-count").label(), Some("1/2"));
            let bounds = popup.bounds();
            assert!(f32::from(bounds.size.width) <= 520. + 2.);
            assert!(f32::from(bounds.size.width) >= 200. - 2.);
            let editor = crate::workspace_session::editor(cx)
                .unwrap()
                .read(cx)
                .active_tab()
                .unwrap()
                .editor()
                .clone();
            let focus = editor.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        })
        .unwrap();
        cx.simulate_keystrokes(handle, "escape");
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("signature-help-popup").is_none(),
                "Esc 应关闭参数信息弹层"
            );
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn rename_popup_applies_via_button_and_escape_cancels(cx: &mut TestAppContext) {
        use gpui_kit::Focusable as _;
        use keyide_platform::language::{
            FileEdit, LanguageCapabilities, LanguageFuture, LineColumn, TextEdit, TextRange,
            WorkspaceEdit,
        };
        use std::sync::Mutex;

        struct RenameService {
            edit: WorkspaceEdit,
            calls: std::sync::Arc<Mutex<Vec<String>>>,
        }
        impl LanguageService for RenameService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    rename: true,
                    rename_prepare: true,
                    ..Default::default()
                }
            }
            fn prepare_rename(
                &self,
                _path: &std::path::Path,
                _position: LineColumn,
            ) -> LanguageFuture<Option<TextRange>> {
                Box::pin(async move {
                    Ok(Some(TextRange::new(
                        LineColumn::new(0, 3),
                        LineColumn::new(0, 11),
                    )))
                })
            }
            fn rename(
                &self,
                _path: &std::path::Path,
                _position: LineColumn,
                new_name: &str,
            ) -> LanguageFuture<WorkspaceEdit> {
                self.calls.lock().unwrap().push(new_name.to_string());
                let edit = self.edit.clone();
                Box::pin(async move { Ok(edit) })
            }
        }

        let (root, file) = temp_file("rename-popup", "main.rs", "fn old_name() {}\n");
        let edit = WorkspaceEdit {
            changes: vec![FileEdit {
                path: file.clone(),
                edits: vec![TextEdit {
                    range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 11)),
                    new_text: "renamed".into(),
                }],
            }],
        };
        let calls = std::sync::Arc::new(Mutex::new(Vec::new()));
        let service: Arc<dyn LanguageService> = Arc::new(RenameService {
            edit,
            calls: std::sync::Arc::clone(&calls),
        });
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let vfs = crate::kernel::project(cx).expect("项目").vfs().clone();
            session.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开文件");
                assert!(session.attach_language_service_for_test(&file, "rust", service.clone()));
                let editor = session.active_tab().unwrap().editor().clone();
                editor.update(cx, |state, cx| state.set_selected_range(5..5, cx));
                assert!(session.begin_rename(window, cx));
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let popup = window.find("rename-popup");
            assert_eq!(popup.label(), Some("重命名符号 old_name"));
            assert!(window.try_find("rename-apply").is_some());
            assert!(window.try_find("rename-cancel").is_some());
            let bounds = popup.bounds();
            assert!(
                (f32::from(bounds.size.width) - 320.).abs() <= 2.,
                "重命名弹层应使用钉死的 CLion 弹层宽度，实测 {}",
                f32::from(bounds.size.width)
            );
            let content = window.find(CONTENT_ID).bounds();
            assert!(bounds.origin.x >= content.origin.x);
            assert!(bounds.origin.x + bounds.size.width <= content.origin.x + content.size.width);
            let session = crate::workspace_session::editor(cx).unwrap();
            let input = session.read(cx).rename_prompt_view().unwrap().input;
            input.update(cx, |input, cx| input.set_value("renamed", window, cx));
            window.click("rename-apply", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("rename-popup").is_none());
            let session = crate::workspace_session::editor(cx).unwrap();
            assert_eq!(
                session.read(cx).active_tab().unwrap().text(),
                "fn renamed() {}\n"
            );
        })
        .unwrap();
        assert_eq!(calls.lock().unwrap().as_slice(), ["renamed"]);

        // 再次打开弹层，Esc 取消且不改文本。
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).unwrap();
            session.update(cx, |session, cx| {
                let editor = session.active_tab().unwrap().editor().clone();
                editor.update(cx, |state, cx| state.set_selected_range(5..5, cx));
                assert!(session.begin_rename(window, cx));
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("rename-popup").is_some());
            let popup_input = crate::workspace_session::editor(cx)
                .unwrap()
                .read(cx)
                .rename_prompt_view()
                .unwrap()
                .input;
            let focus = popup_input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        })
        .unwrap();
        cx.simulate_keystrokes(handle, "escape");
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("rename-popup").is_none(),
                "Esc 应关闭重命名弹层"
            );
            let session = crate::workspace_session::editor(cx).unwrap();
            assert!(!session.read(cx).has_rename_prompt());
        })
        .unwrap();

        // 第三次打开弹层，在输入框内按 Enter 触发订阅确认。
        cx.update_window(handle, |_, window, cx| {
            let session = crate::workspace_session::editor(cx).unwrap();
            session.update(cx, |session, cx| {
                let editor = session.active_tab().unwrap().editor().clone();
                editor.update(cx, |state, cx| state.set_selected_range(5..5, cx));
                assert!(session.begin_rename(window, cx));
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let session = crate::workspace_session::editor(cx).unwrap();
            let input = session.read(cx).rename_prompt_view().unwrap().input;
            input.update(cx, |input, cx| input.set_value("via_enter", window, cx));
            let focus = input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        })
        .unwrap();
        cx.simulate_keystrokes(handle, "enter");
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("rename-popup").is_none(),
                "Enter 应确认并关闭重命名弹层"
            );
            let session = crate::workspace_session::editor(cx).unwrap();
            assert!(session.read(cx).rename_prompt_view().is_none());
        })
        .unwrap();
        assert_eq!(calls.lock().unwrap().as_slice(), ["renamed", "via_enter"]);
        std::fs::remove_dir_all(root).ok();
    }
}
