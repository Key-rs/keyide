//! 差异（Diff）面板（P5 → INF-P1.4b）：IDEA Islands 风格 Diff/Merge 查看器。
//!
//! 对齐 IDEA `DiffRequestProcessor` + `SimpleDiffViewer`：
//! - 顶部 40px 圆角工具栏岛（上边距 2、左右 6、圆角 6、`Editor.SearchField` 底色/描边）：
//!   上一个/下一个差异（F7 / Shift+F7）、`N个差异` 状态、并排/统一分段切换、设置齿轮；
//! - 内容标题行（左/右来源与相对路径）；并排 / 统一视图（`uniform_list` 虚拟化）；
//! - 变更块整行底色、修改行内差异字节区间高亮、左 gutter 还原箭头（Ctrl+Alt+R）；
//! - 齿轮弹层：高亮显示单词、忽略空格（重新比较）；Esc/外部点击/再次点击关闭；
//! - 无选中/错误/内容一致空态与统一差异兜底展示。
//!
//! 颜色与几何全部来自 `theme::vcs` / `theme::editor` / `theme::settings`。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use keyide_platform::diff::{
    DiffCell, DiffLineKind, DiffResult, SideRowKind, TextDiffOptions, UnifiedDiff,
};
use keyide_ui::api::kit::component::ActiveTheme as _;
use keyide_ui::api::kit::component::dock::{BasePanel, Panel, PanelEvent};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    HighlightStyle, Hsla, Image, ImageFormat, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Render, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, Subscription, TestSupportExt as _,
    UniformListScrollHandle, Window, div, img, px, uniform_list,
};

use crate::vcs::{VcsRuntime, relative_display};
use keyide_ui::api::design::{
    ColorUtil, Editor, Settings, UiColor, Vcs, current_icon, current_ide_theme,
};
use keyide_ui::api::panels::PanelFacts;

/// 工具窗口图标统一走图标主题（`previousOccurence`/`nextOccurence`/`sideBySide`/`unified`/`settings`/`checked`/`arrowRight@14x14`）。
const HEADER_HEIGHT: f32 = 40.;
const HEADER_RADIUS: f32 = 6.;
const TOOLBAR_BUTTON: f32 = 24.;
const GUTTER_WIDTH: f32 = 64.;
const ARROW_SLOT: f32 = 20.;
const DIFF_FONT_SIZE: f32 = 13.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiffViewMode {
    SideBySide,
    Unified,
}

#[derive(Clone)]
struct RowData {
    kind: SideRowKind,
    left: Option<DiffCell>,
    right: Option<DiffCell>,
    change_index: Option<usize>,
    first_of_change: bool,
}

pub struct DiffPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<VcsRuntime>>,
    mode: DiffViewMode,
    highlight_words: bool,
    ignore_whitespace: bool,
    show_options: bool,
    selected_change: Option<usize>,
    result: Option<DiffResult>,
    last_selected_path: Option<PathBuf>,
    scroll_handle: UniformListScrollHandle,
    _observe: Option<Subscription>,
}

impl DiffPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let runtime = keyide_ui::api::panels::panel_service::<Entity<VcsRuntime>>(cx);
        let mut panel = Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime: runtime.clone(),
            mode: DiffViewMode::SideBySide,
            highlight_words: true,
            ignore_whitespace: false,
            show_options: false,
            selected_change: None,
            result: None,
            last_selected_path: None,
            scroll_handle: UniformListScrollHandle::new(),
            _observe: None,
        };
        panel.sync_from_runtime(cx);
        panel._observe = runtime.map(|handle| {
            cx.observe(&handle, |this: &mut DiffPanel, _, cx| {
                this.sync_from_runtime(cx);
                cx.notify();
            })
        });
        panel
    }

    fn sync_from_runtime(&mut self, cx: &mut Context<Self>) {
        let Some(runtime) = self.runtime.as_ref() else {
            self.result = None;
            self.last_selected_path = None;
            self.selected_change = None;
            return;
        };
        let (selected, raw) = {
            let runtime = runtime.read(cx);
            (
                runtime.selected().map(Path::to_path_buf),
                runtime.diff_result().cloned(),
            )
        };
        let result = raw.map(|result| {
            if self.ignore_whitespace {
                result.recompare(&TextDiffOptions {
                    ignore_whitespace: true,
                })
            } else {
                result
            }
        });
        self.result = result;
        let count = self
            .result
            .as_ref()
            .map(|result| result.change_count())
            .unwrap_or(0);
        let selected_changed = selected != self.last_selected_path;
        self.last_selected_path = selected;
        if selected_changed {
            self.show_options = false;
            self.selected_change = (count > 0).then_some(0);
            if count > 0 {
                self.scroll_to_change(0);
            }
        } else {
            match self.selected_change {
                Some(_) if count == 0 => self.selected_change = None,
                Some(index) if index >= count => {
                    let last = count - 1;
                    self.selected_change = Some(last);
                    self.scroll_to_change(last);
                }
                None if count > 0 => {
                    self.selected_change = Some(0);
                    self.scroll_to_change(0);
                }
                _ => {}
            }
        }
    }

    fn scroll_to_change(&self, index: usize) {
        if let Some(result) = &self.result
            && let Some(rows) = result.diff.change_rows(index)
        {
            self.scroll_handle
                .scroll_to_item(rows.start, ScrollStrategy::Top);
        }
    }

    fn change_count(&self) -> usize {
        self.result
            .as_ref()
            .map(|result| result.change_count())
            .unwrap_or(0)
    }

    fn can_go_previous(&self) -> bool {
        self.change_count() > 0 && self.selected_change.unwrap_or(0) > 0
    }

    fn can_go_next(&self) -> bool {
        let count = self.change_count();
        count > 0 && self.selected_change.unwrap_or(0) + 1 < count
    }

    fn navigate(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.change_count();
        if count == 0 {
            return;
        }
        let current = self.selected_change.unwrap_or(0);
        let next = if forward {
            (current + 1).min(count - 1)
        } else {
            current.saturating_sub(1)
        };
        if self.selected_change == Some(next) {
            return;
        }
        self.selected_change = Some(next);
        self.scroll_to_change(next);
        cx.notify();
    }

    fn revert_selected(&mut self, cx: &mut Context<Self>) {
        let (Some(runtime), Some(index), Some(result)) = (
            self.runtime.clone(),
            self.selected_change,
            self.result.as_ref(),
        ) else {
            return;
        };
        if index >= result.change_count() {
            return;
        }
        revert_change_in_runtime(&runtime, index, self.ignore_whitespace, cx);
        cx.notify();
    }

    fn toggle_ignore_whitespace(&mut self, cx: &mut Context<Self>) {
        self.ignore_whitespace = !self.ignore_whitespace;
        if let Some(runtime) = self.runtime.as_ref() {
            let raw = runtime.read(cx).diff_result().cloned();
            self.result = raw.map(|result| {
                result.recompare(&TextDiffOptions {
                    ignore_whitespace: self.ignore_whitespace,
                })
            });
        }
        let count = self.change_count();
        self.selected_change = match self.selected_change {
            Some(_) if count == 0 => None,
            Some(index) => Some(index.min(count - 1)),
            None if count > 0 => Some(0),
            None => None,
        };
        if let Some(index) = self.selected_change {
            self.scroll_to_change(index);
        }
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "escape" && self.show_options {
            self.show_options = false;
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if keystroke.key == "f7" {
            self.navigate(!keystroke.modifiers.shift, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if keystroke.key == "r" && keystroke.modifiers.control && keystroke.modifiers.alt {
            self.revert_selected(cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    }

    fn status_text(&self) -> String {
        let Some(result) = &self.result else {
            return "没有差异".to_string();
        };
        let count = result.change_count();
        if count > 0 {
            format!("{count}个差异")
        } else if self.ignore_whitespace && result.left.text != result.right.text {
            "已忽略差异".to_string()
        } else {
            "没有差异".to_string()
        }
    }

    fn display_rows(&self) -> Vec<RowData> {
        let Some(result) = &self.result else {
            return Vec::new();
        };
        if self.mode == DiffViewMode::SideBySide {
            let mut first_rows = BTreeSet::new();
            for index in 0..result.change_count() {
                if let Some(rows) = result.diff.change_rows(index) {
                    first_rows.insert(rows.start);
                }
            }
            result
                .diff
                .rows()
                .iter()
                .enumerate()
                .map(|(index, row)| RowData {
                    kind: row.kind,
                    left: row.left.clone(),
                    right: row.right.clone(),
                    change_index: row.change_index,
                    first_of_change: first_rows.contains(&index),
                })
                .collect()
        } else {
            let mut rows = Vec::new();
            for row in result.diff.rows() {
                match row.kind {
                    SideRowKind::Equal => rows.push(RowData {
                        kind: SideRowKind::Equal,
                        left: row.right.clone().or_else(|| row.left.clone()),
                        right: None,
                        change_index: None,
                        first_of_change: false,
                    }),
                    SideRowKind::Inserted => rows.push(RowData {
                        kind: SideRowKind::Inserted,
                        left: row.right.clone(),
                        right: None,
                        change_index: row.change_index,
                        first_of_change: true,
                    }),
                    SideRowKind::Deleted => rows.push(RowData {
                        kind: SideRowKind::Deleted,
                        left: row.left.clone(),
                        right: None,
                        change_index: row.change_index,
                        first_of_change: true,
                    }),
                    SideRowKind::Modified => {
                        rows.push(RowData {
                            kind: SideRowKind::Modified,
                            left: row.left.clone(),
                            right: None,
                            change_index: row.change_index,
                            first_of_change: true,
                        });
                        rows.push(RowData {
                            kind: SideRowKind::Modified,
                            left: row.right.clone(),
                            right: None,
                            change_index: row.change_index,
                            first_of_change: false,
                        });
                    }
                }
            }
            let mut seen = BTreeSet::new();
            for row in &mut rows {
                if let Some(index) = row.change_index {
                    row.first_of_change = seen.insert(index);
                }
            }
            rows
        }
    }

    fn render_header(&self, vcs: &Vcs, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let can_prev = self.can_go_previous();
        let can_next = self.can_go_next();
        let prev = toolbar_button(
            "diff-prev",
            "上一个差异",
            &current_icon(cx, "previousOccurence"),
            can_prev,
            settings,
            cx.listener(|this: &mut DiffPanel, _: &ClickEvent, _, cx| {
                this.navigate(false, cx);
            }),
        );
        let next = toolbar_button(
            "diff-next",
            "下一个差异",
            &current_icon(cx, "nextOccurence"),
            can_next,
            settings,
            cx.listener(|this: &mut DiffPanel, _: &ClickEvent, _, cx| {
                this.navigate(true, cx);
            }),
        );

        let status_text = self.status_text();
        let status = div()
            .id("diff-status")
            .aria_label(status_text.clone())
            .test_support()
            .text_size(px(12.))
            .text_color(settings.text)
            .child(status_text);

        let side_by_side = mode_button(
            "diff-mode-side-by-side",
            "并排查看器",
            &current_icon(cx, "sideBySide"),
            self.mode == DiffViewMode::SideBySide,
            settings,
            cx.listener(|this: &mut DiffPanel, _: &ClickEvent, _, cx| {
                if this.mode != DiffViewMode::SideBySide {
                    this.mode = DiffViewMode::SideBySide;
                    cx.notify();
                }
            }),
        );
        let unified = mode_button(
            "diff-mode-unified",
            "统一查看器",
            &current_icon(cx, "unified"),
            self.mode == DiffViewMode::Unified,
            settings,
            cx.listener(|this: &mut DiffPanel, _: &ClickEvent, _, cx| {
                if this.mode != DiffViewMode::Unified {
                    this.mode = DiffViewMode::Unified;
                    cx.notify();
                }
            }),
        );
        let mode_toggle = div()
            .id("diff-mode-toggle")
            .test_support()
            .h(px(TOOLBAR_BUTTON))
            .flex()
            .items_center()
            .rounded(px(6.))
            .border_1()
            .border_color(settings.input_border)
            .overflow_hidden()
            .child(side_by_side)
            .child(unified);

        let show_options = self.show_options;
        let focus_handle = self.focus_handle.clone();
        let gear = div()
            .id("diff-options-button")
            .aria_label("设置")
            .test_support()
            .size(px(TOOLBAR_BUTTON))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |style| style.bg(settings.row_hover_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(
                cx.listener(move |this: &mut DiffPanel, _: &ClickEvent, window, cx| {
                    window.focus(&focus_handle, cx);
                    this.show_options = !this.show_options;
                    cx.notify();
                }),
            )
            .when(show_options, |this| this.bg(settings.row_hover_bg))
            .child(icon_image(&current_icon(cx, "settings"), 16.));

        div()
            .id("diff-header-wrap")
            .test_support()
            .flex_none()
            .pt(px(2.))
            .px(px(6.))
            .child(
                div()
                    .id("diff-toolbar")
                    .test_support()
                    .w_full()
                    .h(px(HEADER_HEIGHT))
                    .rounded(px(HEADER_RADIUS))
                    .border_1()
                    .border_color(vcs.diff_header_border)
                    .bg(vcs.diff_header_bg)
                    .px(px(1.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(prev)
                            .child(next),
                    )
                    .child(status)
                    .child(div().flex_1())
                    .child(mode_toggle)
                    .child(gear),
            )
            .into_any_element()
    }

    fn render_options_popup(&mut self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let highlight = self.highlight_words;
        let ignore = self.ignore_whitespace;
        let check_icon = current_icon(cx, "checked");
        let highlight_row = option_row(
            "diff-option-highlight-words",
            "高亮显示单词",
            highlight,
            &check_icon,
            settings,
            cx.listener(|this: &mut DiffPanel, _: &ClickEvent, _, cx| {
                this.highlight_words = !this.highlight_words;
                cx.notify();
            }),
        );
        let ignore_row = option_row(
            "diff-option-ignore-whitespace",
            "忽略空格",
            ignore,
            &check_icon,
            settings,
            cx.listener(|this: &mut DiffPanel, _: &ClickEvent, _, cx| {
                this.toggle_ignore_whitespace(cx);
            }),
        );
        div()
            .id("diff-options-popup")
            .aria_label("差异设置")
            .test_support()
            .occlude()
            .absolute()
            .top(px(46.))
            .right(px(8.))
            .w(px(220.))
            .p(px(4.))
            .rounded(px(8.))
            .bg(settings.menu_bg)
            .border_1()
            .border_color(settings.menu_border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(highlight_row)
            .child(ignore_row)
            .into_any_element()
    }

    fn render_titles(
        &self,
        result: &DiffResult,
        settings: &Settings,
        editor: &Editor,
        relative: &str,
        unified: bool,
    ) -> AnyElement {
        let left_title = if result.left.source == keyide_platform::diff::EMPTY_CONTENT_SOURCE {
            "空".to_string()
        } else {
            format!("HEAD · {relative}")
        };
        let right_title = if result.right.source == keyide_platform::diff::EMPTY_CONTENT_SOURCE {
            "空".to_string()
        } else {
            format!("工作区 · {relative}")
        };
        let title_text = |id: &'static str, text: String| {
            div()
                .id(id)
                .aria_label(text.clone())
                .test_support()
                .min_w(px(0.))
                .flex_1()
                .px(px(6.))
                .py(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.))
                .text_color(settings.text_muted)
                .child(text)
                .into_any_element()
        };
        let mut row = div()
            .id("diff-content-titles")
            .test_support()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(editor.gutter_separator);
        if unified {
            row = row.child(title_text("diff-title-right", right_title));
        } else {
            row = row
                .child(title_text("diff-title-left", left_title))
                .child(
                    div()
                        .w(px(1.))
                        .self_stretch()
                        .flex_none()
                        .bg(editor.gutter_separator),
                )
                .child(title_text("diff-title-right", right_title));
        }
        row.into_any_element()
    }
}

impl EventEmitter<PanelEvent> for DiffPanel {}

impl Focusable for DiffPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for DiffPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        keyide_ui::api::panels::is_panel_visible(cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for DiffPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for DiffPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().id("diff-panel").size_full().test_support();
        };
        let vcs = theme.active.vcs.clone();
        let editor = theme.active.editor.clone();
        let settings = theme.active.settings.clone();
        let mono_font = cx.theme().mono_font_family.clone();
        let (selected, root, diff_error, operation_error, unified_fallback) = match &self.runtime {
            Some(runtime) => {
                let runtime = runtime.read(cx);
                (
                    runtime.selected().map(Path::to_path_buf),
                    runtime.root().map(Path::to_path_buf),
                    runtime.diff_error().map(str::to_string),
                    runtime.operation_error().map(str::to_string),
                    runtime.diff().clone(),
                )
            }
            None => (None, None, None, None, UnifiedDiff::default()),
        };
        let relative = selected
            .as_deref()
            .map(|path| relative_display(root.as_deref(), path))
            .unwrap_or_default();

        let mut panel = div()
            .id("diff-panel")
            .aria_label(format!("差异 {}", self.status_text()))
            .test_support()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(vcs.diff_content_bg)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |this: &mut DiffPanel, _: &keyide_ui::api::kit::MouseDownEvent, window, cx| {
                        window.focus(&this.focus_handle, cx);
                        if this.show_options {
                            this.show_options = false;
                            cx.notify();
                        }
                    },
                ),
            )
            .on_mouse_down_out(cx.listener(|this: &mut DiffPanel, _, _, cx| {
                if this.show_options {
                    this.show_options = false;
                    cx.notify();
                }
            }))
            .child(self.render_header(&vcs, &settings, cx));

        if let Some(error) = operation_error {
            panel = panel.child(
                div()
                    .id("diff-operation-error")
                    .aria_label(error.clone())
                    .test_support()
                    .flex_none()
                    .px(px(12.))
                    .py(px(4.))
                    .text_size(px(12.))
                    .text_color(settings.error)
                    .child(error),
            );
        }

        let mut titles: Option<AnyElement> = None;
        let mut body: Option<AnyElement> = None;
        let rows: Vec<RowData>;
        if selected.is_none() {
            rows = Vec::new();
            body = Some(notice("在提交面板选择文件查看差异", settings.text_muted));
        } else if let Some(error) = diff_error {
            rows = Vec::new();
            body = Some(notice(&error, settings.error));
        } else if let Some(result) = self.result.as_ref() {
            let all_rows = self.display_rows();
            if all_rows.is_empty() {
                let message = if self.ignore_whitespace && result.left.text != result.right.text {
                    "已忽略差异"
                } else {
                    "内容相同"
                };
                rows = Vec::new();
                body = Some(notice(message, settings.text_muted));
            } else {
                titles = Some(self.render_titles(
                    result,
                    &settings,
                    &editor,
                    &relative,
                    self.mode == DiffViewMode::Unified,
                ));
                rows = all_rows;
            }
        } else if !unified_fallback.is_empty() {
            titles = Some(
                div()
                    .id("diff-content-titles")
                    .test_support()
                    .flex_none()
                    .w_full()
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(editor.gutter_separator)
                    .child(
                        div()
                            .id("diff-title-right")
                            .aria_label(relative.clone())
                            .test_support()
                            .min_w(px(0.))
                            .flex_1()
                            .px(px(6.))
                            .py(px(6.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(12.))
                            .text_color(settings.text_muted)
                            .child(relative.clone()),
                    )
                    .into_any_element(),
            );
            rows = fallback_rows(&unified_fallback);
            body = None;
        } else {
            rows = Vec::new();
            body = Some(notice(
                "没有可显示的差异（未跟踪或内容一致）",
                settings.text_muted,
            ));
        }

        if let Some(titles) = titles {
            panel = panel.child(titles);
        }
        if let Some(body) = body {
            panel = panel.child(
                div()
                    .id("diff-viewer-body")
                    .test_support()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .child(body),
            );
        }
        if !rows.is_empty() {
            let row_count = rows.len();
            let rows = Arc::new(rows);
            let unified = self.mode == DiffViewMode::Unified;
            let highlight_words = self.highlight_words;
            let ignore_whitespace = self.ignore_whitespace;
            let runtime = self.runtime.clone();
            let vcs_for_rows = vcs.clone();
            let editor_for_rows = editor.clone();
            let settings_for_rows = settings.clone();
            let mono_for_rows = mono_font.clone();
            panel = panel.child(
                div()
                    .id("diff-viewer-body")
                    .test_support()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .child(
                        uniform_list("diff-rows", row_count, move |range, _window, cx| {
                            let rows = rows.clone();
                            let revert_icon = current_icon(cx, "arrowRight@14x14");
                            range
                                .map(|row_index| {
                                    render_row(
                                        row_index,
                                        &rows[row_index],
                                        unified,
                                        highlight_words,
                                        ignore_whitespace,
                                        runtime.as_ref(),
                                        &vcs_for_rows,
                                        &editor_for_rows,
                                        &settings_for_rows,
                                        &mono_for_rows,
                                        &revert_icon,
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                        .track_scroll(&self.scroll_handle)
                        .w_full()
                        .flex_1()
                        .min_h(px(0.)),
                    ),
            );
        }
        if self.show_options {
            panel = panel.child(self.render_options_popup(&settings, cx));
        }
        panel
    }
}

fn icon_image(bytes: &[u8], size: f32) -> impl IntoElement {
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        bytes.to_vec(),
    )))
    .size(px(size))
}

/// 将当前 Diff 选项传入运行时执行单块还原（忽略空格时按重算后的块编号定位）。
fn revert_change_in_runtime(
    runtime: &Entity<VcsRuntime>,
    index: usize,
    ignore_whitespace: bool,
    cx: &mut App,
) {
    if ignore_whitespace {
        let options = TextDiffOptions {
            ignore_whitespace: true,
        };
        runtime.update(cx, |runtime, cx| {
            runtime.revert_change_with_options(index, &options, cx);
        });
    } else {
        runtime.update(cx, |runtime, cx| {
            runtime.revert_change(index, cx);
        });
    }
}

fn notice(message: &str, color: Hsla) -> AnyElement {
    div()
        .id("diff-notice")
        .aria_label(message.to_string())
        .test_support()
        .w_full()
        .py(px(12.))
        .px(px(12.))
        .text_size(px(13.))
        .text_color(color)
        .child(message.to_string())
        .into_any_element()
}

fn toolbar_button(
    id: &'static str,
    label: &str,
    icon: &[u8],
    enabled: bool,
    settings: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg = settings.row_hover_bg;
    let mut button = div()
        .id(id)
        .aria_label(label)
        .test_support()
        .size(px(TOOLBAR_BUTTON))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .child(icon_image(icon, 16.));
    if enabled {
        button = button
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(on_click);
    } else {
        button = button.opacity(0.4);
    }
    button.into_any_element()
}

fn mode_button(
    id: &'static str,
    label: &str,
    icon: &[u8],
    selected: bool,
    settings: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg = settings.row_hover_bg;
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .h_full()
        .w(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(selected, |this| this.bg(settings.menu_bg))
        .hover(move |style| style.bg(hover_bg))
        .on_click(on_click)
        .child(icon_image(icon, 16.))
        .into_any_element()
}

fn option_row(
    id: &'static str,
    label: &str,
    checked: bool,
    check_icon: &[u8],
    settings: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg = settings.row_hover_bg;
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .h(px(28.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_click(on_click)
        .child(
            div()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .when(checked, |this| this.child(icon_image(check_icon, 14.))),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(settings.text)
                .child(label.to_string()),
        )
        .into_any_element()
}

fn row_label(row: &RowData) -> String {
    let kind = match row.kind {
        SideRowKind::Equal => "上下文行",
        SideRowKind::Inserted => "新增行",
        SideRowKind::Deleted => "删除行",
        SideRowKind::Modified => "修改行",
    };
    match (&row.left, &row.right) {
        (Some(left), Some(right)) if left.text == right.text => format!("{kind} {}", left.text),
        (Some(left), Some(right)) => format!("{kind} {} → {}", left.text, right.text),
        (Some(cell), None) | (None, Some(cell)) => format!("{kind} {}", cell.text),
        (None, None) => kind.to_string(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaneSide {
    Left,
    Right,
    Unified,
}

impl PaneSide {
    fn gutter_id(self, row_index: usize) -> (&'static str, usize) {
        match self {
            Self::Left => ("diff-left-gutter", row_index),
            Self::Right => ("diff-right-gutter", row_index),
            Self::Unified => ("diff-unified-gutter", row_index),
        }
    }
    fn number_id(self, row_index: usize) -> (&'static str, usize) {
        match self {
            Self::Left => ("diff-left-number", row_index),
            Self::Right => ("diff-right-number", row_index),
            Self::Unified => ("diff-unified-number", row_index),
        }
    }
    fn text_id(self, row_index: usize) -> (&'static str, usize) {
        match self {
            Self::Left => ("diff-left-text", row_index),
            Self::Right => ("diff-right-text", row_index),
            Self::Unified => ("diff-unified-text", row_index),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn gutter_cell(
    row_index: usize,
    side: PaneSide,
    cell: Option<&DiffCell>,
    change_to_revert: Option<usize>,
    runtime: Option<&Entity<VcsRuntime>>,
    ignore_whitespace: bool,
    line_number_color: Hsla,
    stripe_color: Hsla,
    changed: bool,
    separator: Hsla,
    settings: &Settings,
    mono_font: &SharedString,
    revert_icon: &[u8],
) -> AnyElement {
    let number = cell
        .map(|cell| cell.line_number.to_string())
        .unwrap_or_default();
    let mut gutter = div()
        .id(side.gutter_id(row_index))
        .test_support()
        .w(px(GUTTER_WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .border_r_1()
        .border_color(separator);
    if changed {
        gutter = gutter.child(div().w(px(3.)).h_full().flex_none().bg(stripe_color));
    } else {
        gutter = gutter.child(div().w(px(3.)).h_full().flex_none());
    }
    let arrow_slot = div()
        .id(("diff-arrow-slot", row_index))
        .test_support()
        .w(px(ARROW_SLOT))
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .justify_center();
    let arrow_slot = if let (Some(index), Some(runtime)) = (change_to_revert, runtime) {
        let runtime = runtime.clone();
        arrow_slot.child(
            div()
                .id(("diff-revert", index))
                .aria_label("还原更改")
                .test_support()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(move |style| style.bg(settings.row_hover_bg))
                .on_click(move |_: &ClickEvent, _, cx| {
                    revert_change_in_runtime(&runtime, index, ignore_whitespace, cx);
                })
                .child(icon_image(revert_icon, 14.)),
        )
    } else {
        arrow_slot
    };
    gutter
        .child(arrow_slot)
        .child(
            div()
                .id(side.number_id(row_index))
                .aria_label(number.clone())
                .test_support()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .justify_end()
                .pr(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(mono_font.clone())
                .text_size(px(12.))
                .text_color(line_number_color)
                .child(number),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn code_cell(
    row_index: usize,
    side: PaneSide,
    cell: &DiffCell,
    highlight_words: bool,
    inner_bg: Hsla,
    code_text: Hsla,
    mono_font: &SharedString,
) -> AnyElement {
    let text = cell.text.clone();
    let content: AnyElement = if highlight_words
        && let Some(range) = cell.changed.as_ref()
        && !range.is_empty()
        && range.end <= text.len()
    {
        StyledText::new(SharedString::from(text.clone()))
            .with_highlights(vec![(
                range.clone(),
                HighlightStyle {
                    background_color: Some(inner_bg),
                    color: Some(code_text),
                    ..Default::default()
                },
            )])
            .into_any_element()
    } else {
        text.clone().into_any_element()
    };
    div()
        .id(side.text_id(row_index))
        .aria_label(text)
        .test_support()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .items_center()
        .pl(px(6.))
        .pr(px(8.))
        .overflow_hidden()
        .whitespace_nowrap()
        .font_family(mono_font.clone())
        .text_size(px(DIFF_FONT_SIZE))
        .text_color(code_text)
        .child(content)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_row(
    row_index: usize,
    row: &RowData,
    unified: bool,
    highlight_words: bool,
    ignore_whitespace: bool,
    runtime: Option<&Entity<VcsRuntime>>,
    vcs: &Vcs,
    editor: &Editor,
    settings: &Settings,
    mono_font: &SharedString,
    revert_icon: &[u8],
) -> AnyElement {
    let row_height = editor.line_pitch;
    let base_bg = vcs.diff_content_bg;
    let kind_bg = match row.kind {
        SideRowKind::Equal => base_bg,
        SideRowKind::Inserted => vcs.diff_inserted_bg,
        SideRowKind::Deleted => vcs.diff_deleted_bg,
        SideRowKind::Modified => vcs.diff_modified_bg,
    };
    let stripe_color = match row.kind {
        SideRowKind::Equal => base_bg,
        SideRowKind::Inserted => vcs.diff_inserted_bg,
        SideRowKind::Deleted => vcs.diff_deleted_bg,
        SideRowKind::Modified => vcs.diff_modified_bg,
    };
    let inner_bg =
        ColorUtil::blend(UiColor::new(kind_bg), UiColor::new(editor.code_text), 0.12).hsla();
    let code_text = editor.code_text;
    let line_number_color = if row.change_index.is_some() {
        editor.line_number_fg_current
    } else {
        editor.line_number_fg
    };
    let separator = editor.gutter_separator;
    let label = row_label(row);
    let revert = row.first_of_change.then_some(row.change_index).flatten();

    let mut row_div = div()
        .id(("diff-row", row_index))
        .aria_label(label)
        .test_support()
        .w_full()
        .h(row_height)
        .flex_none()
        .flex()
        .items_center()
        .bg(base_bg);

    if unified {
        let cell = row.left.as_ref().or(row.right.as_ref());
        let pane: AnyElement = match cell {
            Some(cell) => div()
                .id(("diff-unified-pane", row_index))
                .test_support()
                .size_full()
                .flex()
                .items_center()
                .bg(kind_bg)
                .child(gutter_cell(
                    row_index,
                    PaneSide::Unified,
                    Some(cell),
                    revert,
                    runtime,
                    ignore_whitespace,
                    line_number_color,
                    stripe_color,
                    row.kind != SideRowKind::Equal,
                    separator,
                    settings,
                    mono_font,
                    revert_icon,
                ))
                .child(code_cell(
                    row_index,
                    PaneSide::Unified,
                    cell,
                    highlight_words,
                    inner_bg,
                    code_text,
                    mono_font,
                ))
                .into_any_element(),
            None => div().size_full().into_any_element(),
        };
        row_div = row_div.child(pane);
        return row_div.into_any_element();
    }

    // 对齐 IDEA `isAlignedChangeColored`：纯插入/删除块在空白侧的填充行使用变更色的
    // 78% alpha（`ColorUtil.toAlpha(..., 200)`），整块仍保持同一变更色语义。
    let padding_bg = match row.kind {
        SideRowKind::Inserted | SideRowKind::Deleted => kind_bg.opacity(200.0 / 255.0),
        _ => base_bg,
    };
    let left_bg = match row.kind {
        SideRowKind::Deleted | SideRowKind::Modified => kind_bg,
        SideRowKind::Inserted => padding_bg,
        SideRowKind::Equal => base_bg,
    };
    let right_bg = match row.kind {
        SideRowKind::Inserted | SideRowKind::Modified => kind_bg,
        SideRowKind::Deleted => padding_bg,
        SideRowKind::Equal => base_bg,
    };
    let left_pane = match row.left.as_ref() {
        Some(cell) => div()
            .id(("diff-left-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .bg(left_bg)
            .child(gutter_cell(
                row_index,
                PaneSide::Left,
                Some(cell),
                revert,
                runtime,
                ignore_whitespace,
                line_number_color,
                stripe_color,
                row.kind != SideRowKind::Equal,
                separator,
                settings,
                mono_font,
                revert_icon,
            ))
            .child(code_cell(
                row_index,
                PaneSide::Left,
                cell,
                highlight_words,
                inner_bg,
                code_text,
                mono_font,
            )),
        None => div()
            .id(("diff-left-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .bg(left_bg)
            .child(gutter_cell(
                row_index,
                PaneSide::Left,
                None,
                revert,
                runtime,
                ignore_whitespace,
                line_number_color,
                stripe_color,
                row.kind != SideRowKind::Equal,
                separator,
                settings,
                mono_font,
                revert_icon,
            ))
            .child(div().flex_1()),
    };
    let right_pane = match row.right.as_ref() {
        Some(cell) => div()
            .id(("diff-right-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .bg(right_bg)
            .child(gutter_cell(
                row_index,
                PaneSide::Right,
                Some(cell),
                None,
                runtime,
                ignore_whitespace,
                line_number_color,
                stripe_color,
                row.kind != SideRowKind::Equal,
                separator,
                settings,
                mono_font,
                revert_icon,
            ))
            .child(code_cell(
                row_index,
                PaneSide::Right,
                cell,
                highlight_words,
                inner_bg,
                code_text,
                mono_font,
            )),
        None => div()
            .id(("diff-right-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .bg(right_bg)
            .child(gutter_cell(
                row_index,
                PaneSide::Right,
                None,
                None,
                runtime,
                ignore_whitespace,
                line_number_color,
                stripe_color,
                row.kind != SideRowKind::Equal,
                separator,
                settings,
                mono_font,
                revert_icon,
            ))
            .child(div().flex_1()),
    };
    row_div
        .child(left_pane)
        .child(div().w(px(1.)).h_full().flex_none().bg(separator))
        .child(right_pane)
        .into_any_element()
}

fn fallback_rows(diff: &UnifiedDiff) -> Vec<RowData> {
    let mut rows = Vec::new();
    for file in &diff.files {
        for hunk in &file.hunks {
            let mut old_line = hunk.old_start;
            let mut new_line = hunk.new_start;
            for line in &hunk.lines {
                match line.kind {
                    DiffLineKind::Context => {
                        rows.push(RowData {
                            kind: SideRowKind::Equal,
                            left: Some(DiffCell {
                                line_number: old_line,
                                text: line.text.clone(),
                                changed: None,
                            }),
                            right: Some(DiffCell {
                                line_number: new_line,
                                text: line.text.clone(),
                                changed: None,
                            }),
                            change_index: None,
                            first_of_change: false,
                        });
                        old_line += 1;
                        new_line += 1;
                    }
                    DiffLineKind::Added => {
                        rows.push(RowData {
                            kind: SideRowKind::Inserted,
                            left: None,
                            right: Some(DiffCell {
                                line_number: new_line,
                                text: line.text.clone(),
                                changed: None,
                            }),
                            change_index: None,
                            first_of_change: false,
                        });
                        new_line += 1;
                    }
                    DiffLineKind::Removed => {
                        rows.push(RowData {
                            kind: SideRowKind::Deleted,
                            left: Some(DiffCell {
                                line_number: old_line,
                                text: line.text.clone(),
                                changed: None,
                            }),
                            right: None,
                            change_index: None,
                            first_of_change: false,
                        });
                        old_line += 1;
                    }
                }
            }
        }
    }
    rows
}
