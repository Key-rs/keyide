use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_platform::language::{LineColumn, TextRange};

use crate::design::{Settings, current_settings};

use super::controller::SearchController;

pub const SEARCH_QUERY_ID: &str = "search-in-files-query";
pub const SEARCH_REPLACE_ID: &str = "search-in-files-replace";
pub const SEARCH_FILTER_ID: &str = "search-in-files-filter";
pub const SEARCH_RUN_ID: &str = "search-in-files-run";
pub const SEARCH_TOGGLE_REPLACE_ID: &str = "search-toggle-replace";
pub const SEARCH_CASE_ID: &str = "search-in-files-case";
pub const SEARCH_WORD_ID: &str = "search-in-files-word";
pub const SEARCH_REPLACE_ALL_ID: &str = "search-replace-all";
pub const SEARCH_CONFIRM_REPLACE_ID: &str = "search-confirm-replace";
pub const SEARCH_CANCEL_REPLACE_ID: &str = "search-cancel-replace";
pub const SEARCH_UNDO_ID: &str = "search-undo-workspace";
pub const SEARCH_RESULTS_ID: &str = "search-in-files-results";
pub const SEARCH_EMPTY_ID: &str = "search-in-files-empty";

pub struct SearchPanel {
    facts: crate::panels::PanelFacts,
    focus_handle: FocusHandle,
    controller: Option<Entity<SearchController>>,
    _observe: Option<Subscription>,
}

impl SearchPanel {
    pub fn new(
        facts: crate::panels::PanelFacts,
        controller: Option<Entity<SearchController>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = controller
            .as_ref()
            .map(|controller| cx.observe(controller, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            controller,
            _observe: observe,
        }
    }
}

impl EventEmitter<PanelEvent> for SearchPanel {}

impl Focusable for SearchPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for SearchPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        crate::panels::is_panel_visible(cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for SearchPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for SearchPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_content(cx)
    }
}

impl SearchPanel {
    fn render_content(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(settings) = current_settings(cx) else {
            return div().size_full().into_any_element();
        };
        let Some(controller_entity) = self.controller.clone() else {
            return empty_state(
                settings.text,
                settings.text_muted,
                "在文件中查找和替换",
                "打开工程后，可在此搜索并替换整个工程的文件。",
            );
        };
        let (view, query_input, replace_input, filter_input) = {
            let controller = controller_entity.read(cx);
            (
                controller.view(),
                controller.query_input(),
                controller.replace_input(),
                controller.filter_input(),
            )
        };
        let Some(query_input) = query_input else {
            return empty_state(
                settings.text,
                settings.text_muted,
                "在文件中查找和替换",
                "打开工程后，可在此搜索并替换整个工程的文件。",
            );
        };
        let muted = settings.text_muted;
        let mut body = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(10.))
            .py(px(8.))
            .text_color(settings.text);

        let query = div()
            .id(SEARCH_QUERY_ID)
            .test_support()
            .flex_1()
            .min_w_0()
            .child(Input::new(&query_input).aria_label("在文件中查找").w_full());
        let run_button = panel_button(
            SEARCH_RUN_ID,
            "搜索",
            !view.busy,
            &settings,
            false,
            controller_entity.clone(),
            |controller, _window, cx| controller.search_now(cx),
        );
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(query)
                .child(run_button),
        );

        let mut options = div().flex().items_center().gap(px(4.));
        options = options
            .child(option_chip(
                SEARCH_CASE_ID,
                "Cc",
                "区分大小写",
                view.case_sensitive,
                &settings,
                controller_entity.clone(),
                |controller, cx| controller.toggle_case_sensitive(cx),
            ))
            .child(option_chip(
                SEARCH_WORD_ID,
                "W",
                "全字匹配",
                view.whole_word,
                &settings,
                controller_entity.clone(),
                |controller, cx| controller.toggle_whole_word(cx),
            ))
            .child(panel_button(
                SEARCH_TOGGLE_REPLACE_ID,
                if view.replace_visible {
                    "隐藏替换"
                } else {
                    "替换"
                },
                true,
                &settings,
                view.replace_visible,
                controller_entity.clone(),
                |controller, window, cx| controller.toggle_replace_visible(window, cx),
            ));
        body = body.child(options);

        if view.replace_visible {
            if let Some(replace_input) = replace_input {
                let replace = div()
                    .id(SEARCH_REPLACE_ID)
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&replace_input).aria_label("替换为").w_full());
                let can_replace = !view.busy
                    && view
                        .results
                        .as_ref()
                        .is_some_and(|response| response.match_count > 0 && !response.truncated);
                let replace_all = panel_button(
                    SEARCH_REPLACE_ALL_ID,
                    "全部替换",
                    can_replace,
                    &settings,
                    false,
                    controller_entity.clone(),
                    |controller, _window, cx| controller.request_replace(cx),
                );
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(replace)
                        .child(replace_all),
                );
            }
            if view.confirming {
                let files = view.results.as_ref().map_or(0, |result| result.files.len());
                let matches = view.results.as_ref().map_or(0, |result| result.match_count);
                body = body.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(4.))
                        .border(px(1.))
                        .border_color(settings.accent)
                        .child(
                            div()
                                .text_size(px(12.))
                                .child(format!("将替换 {files} 个文件中的 {matches} 处，继续吗？")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(panel_button(
                                    SEARCH_CONFIRM_REPLACE_ID,
                                    "确认替换",
                                    true,
                                    &settings,
                                    true,
                                    controller_entity.clone(),
                                    |controller, _window, cx| controller.confirm_replace(cx),
                                ))
                                .child(panel_button(
                                    SEARCH_CANCEL_REPLACE_ID,
                                    "取消",
                                    true,
                                    &settings,
                                    false,
                                    controller_entity.clone(),
                                    |controller, _window, cx| controller.cancel_replace(cx),
                                )),
                        ),
                );
            }
        }

        if let Some(filter_input) = filter_input {
            body = body.child(
                div()
                    .id(SEARCH_FILTER_ID)
                    .test_support()
                    .w_full()
                    .child(Input::new(&filter_input).aria_label("文件筛选").w_full()),
            );
        }

        let status_text = if let Some(error) = &view.error {
            error.clone()
        } else if view.busy {
            "正在搜索…".to_owned()
        } else if let Some(results) = &view.results {
            if results.cancelled {
                "搜索已取消".to_owned()
            } else if results.match_count == 0 {
                String::new()
            } else {
                let mut text = format!(
                    "{} 个文件 · {} 处匹配",
                    results.files.len(),
                    results.match_count
                );
                if results.truncated {
                    text.push_str(" · 已截断");
                }
                if results.skipped_files > 0 {
                    text.push_str(&format!(" · 跳过 {}", results.skipped_files));
                }
                text
            }
        } else if !view.has_project {
            "当前没有打开的工程".to_owned()
        } else if view.notice.is_some() {
            String::new()
        } else {
            "输入内容开始搜索".to_owned()
        };
        let mut status_row = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .w_full()
            .min_w_0();
        if !status_text.is_empty() {
            let color = if view.error.is_some() {
                cx.theme().danger
            } else {
                muted
            };
            status_row = status_row.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(color)
                    .child(status_text),
            );
        }
        if let Some(notice) = &view.notice {
            status_row = status_row.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(settings.link)
                    .child(notice.clone()),
            );
        }
        if view.can_undo {
            status_row = status_row.child(panel_button(
                SEARCH_UNDO_ID,
                "撤销工作区修改",
                !view.busy,
                &settings,
                false,
                controller_entity.clone(),
                |controller, _window, cx| controller.undo_last_change(cx),
            ));
        }
        body = body.child(status_row);

        if let Some(results) = &view.results {
            if results.files.is_empty() {
                body = body.child(
                    div()
                        .id(SEARCH_EMPTY_ID)
                        .flex_1()
                        .px(px(4.))
                        .text_size(px(12.))
                        .text_color(muted)
                        .child("没有匹配结果"),
                );
            } else {
                let root = view.root.as_deref();
                let rows = results
                    .files
                    .iter()
                    .enumerate()
                    .flat_map(|(file_index, file)| {
                        let relative = root
                            .and_then(|root| file.path.strip_prefix(root).ok())
                            .unwrap_or(&file.path)
                            .to_string_lossy()
                            .replace('\\', "/");
                        let mut items = Vec::new();
                        items.push(
                            div()
                                .id(("search-result-file", file_index))
                                .aria_label(format!("{}，{} 处", relative, file.matches.len()))
                                .test_support()
                                .h(px(24.))
                                .px(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .text_color(settings.link)
                                .child(div().flex_1().min_w_0().truncate().child(relative.clone()))
                                .child(
                                    div()
                                        .flex_none()
                                        .text_color(muted)
                                        .child(format!("{}", file.matches.len())),
                                )
                                .into_any_element(),
                        );
                        for (match_index, matched) in file.matches.iter().enumerate() {
                            let path = file.path.clone();
                            let range = TextRange::new(
                                LineColumn::new(matched.line, matched.start_column),
                                LineColumn::new(matched.line, matched.end_column),
                            );
                            let controller = controller_entity.clone();
                            let preview = &matched.preview;
                            let start = matched.highlight_start.min(preview.len());
                            let end = matched.highlight_end.min(preview.len()).max(start);
                            let before = preview[..start].to_owned();
                            let hit = preview[start..end].to_owned();
                            let after = preview[end..].to_owned();
                            let selected = settings.row_selected_bg;
                            items.push(
                                div()
                                    .id(("search-result-match", file_index * 100_000 + match_index))
                                    .aria_label(format!("{}:{}", relative, matched.line + 1))
                                    .test_support()
                                    .h(px(24.))
                                    .px(px(10.))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .cursor_pointer()
                                    .hover({
                                        let hover = settings.row_hover_bg;
                                        move |style| style.bg(hover)
                                    })
                                    .on_click(move |_: &ClickEvent, window, cx| {
                                        controller.update(cx, |controller, cx| {
                                            controller.activate_result(&path, range, window, cx);
                                        });
                                        cx.stop_propagation();
                                    })
                                    .child(
                                        div()
                                            .flex_none()
                                            .w(px(34.))
                                            .text_size(px(11.))
                                            .text_color(muted)
                                            .child(format!("{}", matched.line + 1)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .text_size(px(12.))
                                            .flex()
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .whitespace_nowrap()
                                                    .text_color(settings.text)
                                                    .child(before),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .whitespace_nowrap()
                                                    .bg(selected)
                                                    .child(hit),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .whitespace_nowrap()
                                                    .text_color(settings.text)
                                                    .child(after),
                                            ),
                                    )
                                    .into_any_element(),
                            );
                        }
                        items
                    })
                    .collect::<Vec<_>>();
                body = body.child(
                    div()
                        .id(SEARCH_RESULTS_ID)
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .children(rows),
                );
            }
        } else {
            body = body.child(div().flex_1());
        }

        body.into_any_element()
    }
}

fn empty_state(
    foreground: Hsla,
    muted: Hsla,
    title: &'static str,
    hint: &'static str,
) -> gpui_kit::AnyElement {
    div()
        .size_full()
        .px(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .child(div().text_size(px(13.)).text_color(foreground).child(title))
        .child(div().text_size(px(12.)).text_color(muted).child(hint))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn panel_button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    settings: &Settings,
    active: bool,
    controller: Entity<SearchController>,
    on_click: impl Fn(&mut SearchController, &mut Window, &mut Context<SearchController>) + 'static,
) -> gpui_kit::AnyElement {
    let hover = settings.row_hover_bg;
    let selected = settings.row_selected_bg;
    let foreground = if active {
        settings.link
    } else if enabled {
        settings.text
    } else {
        settings.text_disabled
    };
    let callback = std::rc::Rc::new(on_click);
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .h(px(24.))
        .px(px(8.))
        .flex_none()
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(foreground)
        .when(active, |this| this.bg(selected))
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(move |_: &ClickEvent, window, cx| {
                    controller.update(cx, |controller, cx| callback(controller, window, cx));
                    cx.stop_propagation();
                })
        })
        .when(!enabled, |this| this.opacity(0.5))
        .child(label)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn option_chip(
    id: &'static str,
    label: &'static str,
    aria: &'static str,
    active: bool,
    settings: &Settings,
    controller: Entity<SearchController>,
    on_click: fn(&mut SearchController, &mut Context<SearchController>),
) -> gpui_kit::AnyElement {
    let hover = settings.row_hover_bg;
    let selected = settings.row_selected_bg;
    let foreground = if active {
        settings.link
    } else {
        settings.text_muted
    };
    div()
        .id(id)
        .aria_label(aria)
        .test_support()
        .h(px(22.))
        .min_w(px(24.))
        .px(px(5.))
        .flex_none()
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(foreground)
        .when(active, |this| this.bg(selected))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(move |_: &ClickEvent, _, cx| {
            controller.update(cx, on_click);
            cx.stop_propagation();
        })
        .child(label)
        .into_any_element()
}
