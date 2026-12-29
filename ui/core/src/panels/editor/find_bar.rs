//! 编辑器查找/替换浮条（IDEA `FindReplaceComponent` 对齐）：真实 gpui-kit search session 的
//! 自定义 UI。内置搜索条关闭（`EditorState::searchable(false)`），Ctrl+F / Ctrl+H 冒泡到面板，
//! 由这里用 `set_search_query` / `set_search_whole_word` / `next_search_match` /
//! `replace_current_search_match` / `replace_all_search_matches` 驱动同一套搜索内核与高亮。
//!
//! 几何与配色对照 2026-12-22 实时补采 `.scratch/idea-findbar.png` / `idea-findbar-mod.png` /
//! `idea-replacebar.png`（1379×992，编辑区 953×943）：
//! - 浮条相对编辑内容区四边内缩 6px，单行高 44（borders 1 + inner 42），替换模式高 78；
//! - 第一行：展开/收起替换 24×24 → 294×30 搜索框（内嵌 search 图标、清除 ×、Cc/W 选项）
//!   → `6/67` 或 `0 个结果` 计数 → 上一个/下一个 → 关闭；
//! - 替换行：同宽 294×28 输入框 + `替换` / `全部替换` 按钮（无命中禁用）。
//! - 命中同时上报到滚动条 overview ruler（颜色 #72D6D6，实拍命中区滚动条刻度）。
//!
//! 不伪造正则/选区/排除等 gpui-kit 搜索引擎未提供的选项；只画真实可用控件。

use gpui_kit::component::Icon;
use gpui_kit::component::input::{
    EditorState, Input, InputEvent, InputState, OverviewRulerDecoration,
    OverviewRulerDecorationCollection, OverviewRulerLane, Replace, Search,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Focusable as _, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};

use crate::design::{Editor, Settings, current_editor, current_icon};

use super::EditorPanel;

/// 查找/替换浮条容器 id。
pub const FIND_BAR_ID: &str = "editor-find-bar";
/// 展开/收起替换行按钮。
pub const FIND_TOGGLE_REPLACE_ID: &str = "editor-find-toggle-replace";
/// 搜索输入框外框（焦点蓝边画在这里）。
pub const FIND_QUERY_FIELD_ID: &str = "editor-find-query-field";
/// 搜索输入框。
pub const FIND_QUERY_ID: &str = "editor-find-query";
/// 清除搜索文本按钮。
pub const FIND_CLEAR_ID: &str = "editor-find-clear";
/// 区分大小写开关（IDEA 图标文字 `Cc`）。
pub const FIND_CASE_ID: &str = "editor-find-case";
/// 全字匹配开关（IDEA 图标文字 `W`）。
pub const FIND_WORDS_ID: &str = "editor-find-words";
/// 命中计数标签（`6/67` / `0 个结果`）。
pub const FIND_COUNT_ID: &str = "editor-find-count";
/// 上一个命中。
pub const FIND_PREV_ID: &str = "editor-find-previous";
/// 下一个命中。
pub const FIND_NEXT_ID: &str = "editor-find-next";
/// 关闭查找条。
pub const FIND_CLOSE_ID: &str = "editor-find-close";
/// 替换输入框外框。
pub const FIND_REPLACE_FIELD_ID: &str = "editor-find-replace-field";
/// 替换输入框。
pub const FIND_REPLACE_ID: &str = "editor-find-replace";
/// 替换当前命中。
pub const FIND_REPLACE_ONE_ID: &str = "editor-find-replace-one";
/// 替换全部命中。
pub const FIND_REPLACE_ALL_ID: &str = "editor-find-replace-all";

const FIELD_WIDTH: f32 = 294.;
const QUERY_FIELD_HEIGHT: f32 = 30.;
const REPLACE_FIELD_HEIGHT: f32 = 28.;
const FIND_ROW_HEIGHT: f32 = 42.;
const REPLACE_ROW_HEIGHT: f32 = 34.;
const BAR_INSET: f32 = 6.;
const BUTTON_SIZE: f32 = 24.;

/// 查找/替换浮条状态（输入框实体在首次打开时按需建，因为 `EditorPanel::new` 没有 Window）。
#[derive(Default)]
pub(super) struct FindBarState {
    pub visible: bool,
    pub replace_visible: bool,
    /// 与 gpui-kit `SearchSession::case_insensitive` 相反：默认不区分大小写。
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub query: Option<Entity<InputState>>,
    pub replace: Option<Entity<InputState>>,
    /// 当前挂载在活动编辑器上的 overview ruler 命中刻度集合 `(tab_id, collection)`。
    pub overview: Option<(u64, OverviewRulerDecorationCollection)>,
}

impl FindBarState {
    pub(super) fn bottom(&self) -> Pixels {
        if self.visible {
            px(BAR_INSET
                + FIND_ROW_HEIGHT
                + 2.
                + if self.replace_visible {
                    REPLACE_ROW_HEIGHT
                } else {
                    0.
                })
        } else {
            px(0.)
        }
    }
}

impl EditorPanel {
    pub(super) fn active_editor_state(&self, cx: &App) -> Option<Entity<EditorState>> {
        let session = self.session.as_ref()?.read(cx);
        session.active_tab().map(|tab| tab.editor().clone())
    }

    fn ensure_find_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_bar.query.is_some() {
            return;
        }
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("查找"));
        let replace = cx.new(|cx| InputState::new(window, cx).placeholder("替换"));
        let query_subscription = cx.subscribe_in(
            &query,
            window,
            |panel: &mut EditorPanel, _, event, window, cx| match event {
                InputEvent::Change => panel.on_find_query_changed(cx),
                InputEvent::PressEnter { shift, .. } => {
                    let _ = window;
                    panel.find_step(if *shift { -1 } else { 1 }, cx);
                }
                _ => {}
            },
        );
        let replace_subscription = cx.subscribe_in(
            &replace,
            window,
            |panel: &mut EditorPanel, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    panel.replace_find_current(window, cx);
                }
            },
        );
        self.find_bar.query = Some(query);
        self.find_bar.replace = Some(replace);
        self.find_subscriptions = vec![query_subscription, replace_subscription];
    }

    /// 打开查找（`replace=false`）或替换（`replace=true`）。已打开时只切到对应模式并重新聚焦搜索框。
    pub(super) fn open_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_find_inputs(window, cx);
        let was_visible = self.find_bar.visible;
        self.find_bar.visible = true;
        if replace || !was_visible {
            self.find_bar.replace_visible = replace;
        }
        if !was_visible {
            let selected = self
                .active_editor_state(cx)
                .map(|editor| editor.read(cx).selected_text().to_string())
                .unwrap_or_default();
            if !selected.is_empty()
                && let Some(query) = self.find_bar.query.clone()
            {
                query.update(cx, |input, cx| input.set_value(selected, window, cx));
            }
        }
        if let Some(query) = self.find_bar.query.clone() {
            query.update(cx, |input, cx| {
                input.select_all(window, cx);
                input.focus(window, cx);
            });
        }
        self.sync_find_query(cx);
        self.refresh_find_overview(cx);
        cx.notify();
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_bar.visible {
            return;
        }
        self.find_bar.visible = false;
        self.find_bar.replace_visible = false;
        if let Some((_, collection)) = self.find_bar.overview.take() {
            collection.dispose(cx);
        }
        if let Some(editor) = self.active_editor_state(cx) {
            editor.update(cx, |state, cx| {
                state.close_search(cx);
                state.focus(window, cx);
            });
        }
        cx.notify();
    }

    /// 所有标签都关闭时收起查找条并释放 overview ruler，避免重新打开文件时意外弹出。
    pub(super) fn reset_find_without_tabs(&mut self, cx: &mut Context<Self>) {
        if !self.find_bar.visible {
            return;
        }
        self.find_bar.visible = false;
        self.find_bar.replace_visible = false;
        if let Some((_, collection)) = self.find_bar.overview.take() {
            collection.dispose(cx);
        }
    }

    pub(super) fn on_search_action(
        &mut self,
        _: &Search,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_find(false, window, cx);
    }

    pub(super) fn on_replace_action(
        &mut self,
        _: &Replace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_find(true, window, cx);
    }

    pub(super) fn on_find_query_changed(&mut self, cx: &mut Context<Self>) {
        if !self.find_bar.visible {
            return;
        }
        self.sync_find_query(cx);
        self.refresh_find_overview(cx);
        cx.notify();
    }

    pub(super) fn sync_find_query(&mut self, cx: &mut App) {
        let query = self
            .find_bar
            .query
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        let case_insensitive = !self.find_bar.case_sensitive;
        let whole_words = self.find_bar.whole_words;
        if let Some(editor) = self.active_editor_state(cx) {
            editor.update(cx, |state, cx| {
                state.set_search_query(query, case_insensitive, cx);
                state.set_search_whole_word(whole_words, cx);
            });
        }
    }

    /// 在命中间移动；`delta > 0` 下一个，否则上一个。空查询/无命中时保持原位。
    pub(super) fn find_step(&mut self, delta: i32, cx: &mut Context<Self>) {
        if !self.find_bar.visible {
            return;
        }
        if let Some(editor) = self.active_editor_state(cx) {
            editor.update(cx, |state, cx| {
                if delta >= 0 {
                    let _ = state.next_search_match(cx);
                } else {
                    let _ = state.previous_search_match(cx);
                }
            });
        }
        self.refresh_find_overview(cx);
        cx.notify();
    }

    pub(super) fn replace_find_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_bar.visible || !self.find_bar.replace_visible {
            return;
        }
        let replacement = self
            .find_bar
            .replace
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        if let Some(editor) = self.active_editor_state(cx) {
            editor.update(cx, |state, cx| {
                let _ = state.replace_current_search_match(&replacement, window, cx);
            });
        }
        self.refresh_find_overview(cx);
        cx.notify();
    }

    pub(super) fn replace_find_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_bar.visible || !self.find_bar.replace_visible {
            return;
        }
        let replacement = self
            .find_bar
            .replace
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        if let Some(editor) = self.active_editor_state(cx) {
            editor.update(cx, |state, cx| {
                let _ = state.replace_all_search_matches(&replacement, window, cx);
            });
        }
        self.refresh_find_overview(cx);
        cx.notify();
    }

    pub(super) fn toggle_find_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_bar.visible {
            return;
        }
        self.find_bar.replace_visible = !self.find_bar.replace_visible;
        if let Some(query) = self.find_bar.query.clone() {
            query.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    pub(super) fn toggle_find_case(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_bar.case_sensitive = !self.find_bar.case_sensitive;
        self.sync_find_query(cx);
        self.refresh_find_overview(cx);
        if let Some(query) = self.find_bar.query.clone() {
            query.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    pub(super) fn toggle_find_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_bar.whole_words = !self.find_bar.whole_words;
        self.sync_find_query(cx);
        self.refresh_find_overview(cx);
        if let Some(query) = self.find_bar.query.clone() {
            query.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    pub(super) fn clear_find_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(query) = self.find_bar.query.clone() {
            query.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
        }
        self.sync_find_query(cx);
        self.refresh_find_overview(cx);
        cx.notify();
    }

    /// 把当前搜索命中同步到活动标签的 overview ruler；切换标签或关闭查找时重建/释放。
    pub(super) fn refresh_find_overview(&mut self, cx: &mut Context<Self>) {
        if !self.find_bar.visible {
            if let Some((_, collection)) = self.find_bar.overview.take() {
                collection.dispose(cx);
            }
            return;
        }
        let Some(editor) = self.active_editor_state(cx) else {
            return;
        };
        let Some(tab_id) = self
            .session
            .as_ref()
            .and_then(|session| session.read(cx).active_tab_id())
        else {
            return;
        };
        let Some(mark_color) = current_editor(cx).map(|editor| editor.find_match_mark) else {
            return;
        };
        let decorations: Vec<OverviewRulerDecoration> = {
            let state = editor.read(cx);
            let matcher = &state.search_session().matcher;
            if matcher.is_empty() {
                Vec::new()
            } else {
                matcher
                    .matched_ranges()
                    .iter()
                    .cloned()
                    .map(|range| {
                        OverviewRulerDecoration::new(range)
                            .with_lane(OverviewRulerLane::Center)
                            .with_color(mark_color)
                    })
                    .collect()
            }
        };
        if let Some((existing_tab, _)) = &self.find_bar.overview
            && *existing_tab != tab_id
            && let Some((_, collection)) = self.find_bar.overview.take()
        {
            collection.dispose(cx);
        }
        if let Some((_, collection)) = &self.find_bar.overview {
            collection.set(decorations, cx);
        } else {
            let collection = editor.update(cx, |state, cx| {
                state.create_overview_ruler_decorations_collection(decorations, cx)
            });
            self.find_bar.overview = Some((tab_id, collection));
        }
    }
}

fn icon_element(key: &str, color: Hsla, cx: &App) -> AnyElement {
    Icon::default()
        .data(&current_icon(cx, key))
        .size(px(16.))
        .text_color(color)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn bar_icon_button(
    panel: &Entity<EditorPanel>,
    id: &'static str,
    aria: &'static str,
    icon_key: &'static str,
    enabled: bool,
    settings: &Settings,
    color: Hsla,
    cx: &App,
    on_click: impl Fn(&mut EditorPanel, &mut Window, &mut Context<EditorPanel>) + 'static,
) -> AnyElement {
    let panel = panel.clone();
    div()
        .id(id)
        .aria_label(aria)
        .test_support()
        .size(px(BUTTON_SIZE))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| {
            let hover = settings.row_hover_bg;
            this.cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(move |_: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    panel.update(cx, |panel, cx| on_click(panel, window, cx));
                })
        })
        .when(!enabled, |this| this.opacity(0.4))
        .child(icon_element(icon_key, color, cx))
        .into_any_element()
}

fn option_toggle(
    panel: &Entity<EditorPanel>,
    id: &'static str,
    aria: &'static str,
    label: &'static str,
    active: bool,
    settings: &Settings,
) -> AnyElement {
    let panel = panel.clone();
    let foreground = if active {
        settings.link
    } else {
        settings.text_muted
    };
    let hover = settings.row_hover_bg;
    let selected_bg = settings.row_selected_bg;
    div()
        .id(id)
        .aria_label(aria)
        .test_support()
        .h(px(22.))
        .min_w(px(22.))
        .px(px(3.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(foreground)
        .when(active, |this| this.bg(selected_bg))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(move |_: &ClickEvent, window, cx| {
            cx.stop_propagation();
            panel.update(cx, |panel, cx| match id {
                FIND_CASE_ID => panel.toggle_find_case(window, cx),
                FIND_WORDS_ID => panel.toggle_find_words(window, cx),
                _ => {}
            });
        })
        .child(label)
        .into_any_element()
}

fn replace_button(
    panel: &Entity<EditorPanel>,
    id: &'static str,
    label: &'static str,
    enabled: bool,
    settings: &Settings,
) -> AnyElement {
    let panel = panel.clone();
    let hover = settings.row_hover_bg;
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .h(px(BUTTON_SIZE))
        .px(px(8.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(settings.text)
        .border(px(1.))
        .border_color(settings.menu_border)
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(move |_: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    panel.update(cx, |panel, cx| match id {
                        FIND_REPLACE_ONE_ID => panel.replace_find_current(window, cx),
                        FIND_REPLACE_ALL_ID => panel.replace_find_all(window, cx),
                        _ => {}
                    });
                })
        })
        .when(!enabled, |this| this.opacity(0.45))
        .child(label)
        .into_any_element()
}

/// 绘制查找/替换浮条：绝对定位在 `editor-content` 内，四边内缩 6px。
pub(super) fn render_find_bar(
    panel: &Entity<EditorPanel>,
    find: &FindBarState,
    editor: &Editor,
    settings: &Settings,
    active: Option<&Entity<EditorState>>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    if !find.visible {
        return div().into_any_element();
    }
    let (Some(query_input), Some(replace_input)) = (&find.query, &find.replace) else {
        return div().into_any_element();
    };
    let session = active.map(|editor| editor.read(cx).search_session().clone());
    let (count_label, has_matches) = match &session {
        Some(session) if !session.matcher.is_empty() => (
            format!(
                "{}/{}",
                session.matcher.current_match_index() + 1,
                session.matcher.len()
            ),
            true,
        ),
        _ => ("0 个结果".to_string(), false),
    };
    let query_value = query_input.read(cx).value();
    let query_focused = query_input.read(cx).focus_handle(cx).is_focused(window);
    let replace_focused = replace_input.read(cx).focus_handle(cx).is_focused(window);
    let muted = settings.text_muted;

    let toggle_icon = if find.replace_visible {
        "chevronDown"
    } else {
        "chevronRight"
    };
    let toggle = bar_icon_button(
        panel,
        FIND_TOGGLE_REPLACE_ID,
        if find.replace_visible {
            "隐藏替换"
        } else {
            "显示替换"
        },
        toggle_icon,
        true,
        settings,
        muted,
        cx,
        |panel, window, cx| panel.toggle_find_replace(window, cx),
    );

    let clear_button = (!query_value.is_empty()).then(|| {
        let panel = panel.clone();
        let hover = settings.row_hover_bg;
        div()
            .id(FIND_CLEAR_ID)
            .aria_label("清除查找")
            .test_support()
            .size(px(18.))
            .rounded(px(3.))
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(move |_: &ClickEvent, window, cx| {
                cx.stop_propagation();
                panel.update(cx, |panel, cx| panel.clear_find_query(window, cx));
            })
            .child(icon_element("closeSmall", muted, cx))
    });
    let query_input_el = Input::new(query_input)
        .aria_label("查找")
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .overflow_hidden()
        .flex_1()
        .min_w_0()
        .h_full()
        .px(px(0.))
        .py(px(0.))
        .text_size(px(13.))
        .text_color(editor.code_text);
    let focus_query = query_input.clone();
    let query_field = div()
        .id(FIND_QUERY_FIELD_ID)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            focus_query.update(cx, |input, cx| input.focus(window, cx));
            cx.stop_propagation();
        })
        .test_support()
        .w(px(FIELD_WIDTH))
        .h(px(QUERY_FIELD_HEIGHT))
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.))
        .pl(px(6.))
        .pr(px(4.))
        .rounded(px(4.))
        .bg(editor.find_bar_bg)
        .border(px(1.))
        .border_color(if query_focused {
            settings.accent
        } else {
            settings.menu_border
        })
        .child(icon_element("search@20x20", muted, cx))
        .child(query_input_el)
        .when_some(clear_button, |this, clear| this.child(clear))
        .child(option_toggle(
            panel,
            FIND_CASE_ID,
            "区分大小写",
            "Cc",
            find.case_sensitive,
            settings,
        ))
        .child(option_toggle(
            panel,
            FIND_WORDS_ID,
            "全字匹配",
            "W",
            find.whole_words,
            settings,
        ));

    let prev = bar_icon_button(
        panel,
        FIND_PREV_ID,
        "上一个匹配",
        "previousOccurence",
        has_matches,
        settings,
        muted,
        cx,
        |panel, _, cx| panel.find_step(-1, cx),
    );
    let next = bar_icon_button(
        panel,
        FIND_NEXT_ID,
        "下一个匹配",
        "nextOccurence",
        has_matches,
        settings,
        muted,
        cx,
        |panel, _, cx| panel.find_step(1, cx),
    );
    let close = bar_icon_button(
        panel,
        FIND_CLOSE_ID,
        "关闭查找",
        "closeSmall",
        true,
        settings,
        muted,
        cx,
        |panel, window, cx| panel.close_find(window, cx),
    );

    let mut bar = div()
        .id(FIND_BAR_ID)
        .aria_label("查找和替换")
        .test_support()
        .absolute()
        .top(px(BAR_INSET))
        .left(px(BAR_INSET))
        .right(px(BAR_INSET))
        .flex()
        .flex_col()
        .bg(editor.find_bar_bg)
        .border(px(1.))
        .border_color(editor.find_bar_border)
        .rounded(px(6.))
        .text_color(editor.code_text)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    let query_row = div()
        .h(px(FIND_ROW_HEIGHT))
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .pl(px(8.))
        .pr(px(8.))
        .child(toggle)
        .child(query_field)
        .child(
            div()
                .id(FIND_COUNT_ID)
                .aria_label(count_label.clone())
                .test_support()
                .min_w(px(46.))
                .text_size(px(12.))
                .text_color(muted)
                .child(count_label),
        )
        .child(prev)
        .child(next)
        .child(div().flex_1())
        .child(close);
    bar = bar.child(query_row);

    if find.replace_visible {
        let replace_input_el = Input::new(replace_input)
            .aria_label("替换")
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .overflow_hidden()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(0.))
            .py(px(0.))
            .text_size(px(13.))
            .text_color(editor.code_text);
        let focus_replace = replace_input.clone();
        let replace_field = div()
            .id(FIND_REPLACE_FIELD_ID)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                focus_replace.update(cx, |input, cx| input.focus(window, cx));
                cx.stop_propagation();
            })
            .test_support()
            .w(px(FIELD_WIDTH))
            .h(px(REPLACE_FIELD_HEIGHT))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.))
            .pl(px(6.))
            .pr(px(4.))
            .rounded(px(4.))
            .bg(editor.find_bar_bg)
            .border(px(1.))
            .border_color(if replace_focused {
                settings.accent
            } else {
                settings.menu_border
            })
            .child(icon_element("search@20x20", muted, cx))
            .child(replace_input_el);
        let replace_row = div()
            .h(px(REPLACE_ROW_HEIGHT))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .pl(px(8.) + px(BUTTON_SIZE) + px(6.))
            .pr(px(8.))
            .child(replace_field)
            .child(replace_button(
                panel,
                FIND_REPLACE_ONE_ID,
                "替换",
                has_matches,
                settings,
            ))
            .child(replace_button(
                panel,
                FIND_REPLACE_ALL_ID,
                "全部替换",
                has_matches,
                settings,
            ));
        bar = bar.child(replace_row);
    }
    bar.into_any_element()
}
