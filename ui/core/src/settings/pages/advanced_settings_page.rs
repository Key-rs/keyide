//! Advanced Settings exposes only options backed by product runtime behavior.

use crate::api::design::{Settings, current_icon};
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::component::{Icon, IconName};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};
use crate::settings::schema::{
    ADVANCED_RECENT_FILES_KEY, ADVANCED_TOOL_WINDOW_DRAG_KEY, DEFAULT_RECENT_FILES_LIMIT,
    DEFAULT_TOOL_WINDOW_HEADER_DRAG, recent_files_limit_key, tool_window_header_drag_key,
};
use crate::settings::ui::controls;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPagesHost, tr_bundle};

const BUNDLE: &str = "messages.ApplicationBundle";
const SEARCH: &str = "search.advanced.settings";
const MODIFIED: &str = "checkbox.advanced.settings.modified";
const RESET: &str = "button.advanced.settings.reset";

pub(super) struct AdvancedSettingsPage {
    settings: Option<SettingsService>,
    search: Entity<InputState>,
    recent_limit: Entity<InputState>,
    header_drag: bool,
    baseline_limit: i32,
    baseline_drag: bool,
    modified_only: bool,
    _subscriptions: [Subscription; 2],
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<AdvancedSettingsPage> {
    OwnedPage::new(cx, |cx| {
        let settings = init.settings.clone();
        let (baseline_limit, baseline_drag) = read_values(settings.as_ref());
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr_bundle(cx, BUNDLE, SEARCH)));
        let recent_limit =
            cx.new(|cx| InputState::new(window, cx).default_value(baseline_limit.to_string()));
        let subscriptions = [&search, &recent_limit].map(|input| {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        });
        AdvancedSettingsPage {
            settings,
            search,
            recent_limit,
            header_drag: baseline_drag,
            baseline_limit,
            baseline_drag,
            modified_only: false,
            _subscriptions: subscriptions,
        }
    })
}

fn read_values(settings: Option<&SettingsService>) -> (i32, bool) {
    (
        settings
            .and_then(|service| service.get(&recent_files_limit_key()).ok())
            .unwrap_or(DEFAULT_RECENT_FILES_LIMIT),
        settings
            .and_then(|service| service.get(&tool_window_header_drag_key()).ok())
            .unwrap_or(DEFAULT_TOOL_WINDOW_HEADER_DRAG),
    )
}

impl AdvancedSettingsPage {
    fn parsed_limit(&self, cx: &App) -> Option<i32> {
        self.recent_limit
            .read(cx)
            .value()
            .parse::<i32>()
            .ok()
            .filter(|value| *value >= 0)
    }
}

impl OwnedPageState for AdvancedSettingsPage {
    const PAGE_ID: &'static str = "advanced-settings";
    const KEY_PREFIX: &'static str = "advanced-settings";

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.search.clone(), self.recent_limit.clone()]
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.parsed_limit(cx) != Some(self.baseline_limit) || self.header_drag != self.baseline_drag
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        self.parsed_limit(cx)
            .map(|_| ())
            .ok_or_else(|| tr_bundle(cx, "messages.UIBundle", "please.enter.a.number").to_string())
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if let Some(limit) = self
            .parsed_limit(cx)
            .filter(|limit| *limit != self.baseline_limit)
        {
            updates.push((
                ADVANCED_RECENT_FILES_KEY.into(),
                SettingScope::Application,
                json!(limit),
            ));
        }
        if self.header_drag != self.baseline_drag {
            updates.push((
                ADVANCED_TOOL_WINDOW_DRAG_KEY.into(),
                SettingScope::Application,
                json!(self.header_drag),
            ));
        }
        updates
    }

    fn mark_saved(&mut self, cx: &App) {
        self.baseline_limit = self.parsed_limit(cx).unwrap_or(self.baseline_limit);
        self.baseline_drag = self.header_drag;
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.baseline_limit, self.baseline_drag) = read_values(self.settings.as_ref());
        self.header_drag = self.baseline_drag;
        self.recent_limit.update(cx, |input, cx| {
            input.set_value(self.baseline_limit.to_string(), window, cx)
        });
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let limit_title = tr_bundle(cx, BUNDLE, "advanced.setting.ide.max.recent.files");
        let limit_group = tr_bundle(cx, BUNDLE, "group.advanced.settings.ide");
        let drag_title = tr_bundle(cx, BUNDLE, "advanced.setting.ide.tool.window.header.dnd");
        let drag_group = tr_bundle(cx, BUNDLE, "group.advanced.settings.tool.windows");
        let limit_changed = self.parsed_limit(cx) != Some(DEFAULT_RECENT_FILES_LIMIT);
        let drag_changed = self.header_drag != DEFAULT_TOOL_WINDOW_HEADER_DRAG;
        let query = self.search.read(cx).value().to_lowercase();
        let limit_match =
            setting_matches(&query, &limit_group, &limit_title, "ide.max.recent.files");
        let drag_match = setting_matches(
            &query,
            &drag_group,
            &drag_title,
            "ide.tool.window.header.dnd",
        );
        let search = Input::new(&self.search)
            .aria_label(tr_bundle(cx, BUNDLE, SEARCH))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(13.))
            .text_color(s.text)
            .prefix(Icon::new(IconName::Search).size(px(16.)).text_color(s.icon));
        let toolbar = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .id("settings-advanced-search")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .child(crate::api::kit::Styled::h(search, px(28.))),
            )
            .child(check_row(
                "settings-advanced-modified-only",
                tr_bundle(cx, BUNDLE, MODIFIED),
                self.modified_only,
                s,
                toggler(cx, |state| state.modified_only = !state.modified_only),
            ));
        let mut groups = Vec::new();
        if let Some(show_id) = limit_match.filter(|_| !self.modified_only || limit_changed) {
            let number = Input::new(&self.recent_limit)
                .cleanable(false)
                .focus_bordered(false)
                .aria_label(limit_title.clone())
                .w(px(68.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .rounded(px(4.))
                .text_size(px(13.))
                .text_color(s.text);
            let row = div()
                .id("settings-advanced-recent-files")
                .test_support()
                .pl(px(24.))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(controls::label(format!("{limit_title}:"), s))
                        .child(
                            div()
                                .id("settings-advanced-number-input")
                                .test_support()
                                .child(crate::api::kit::Styled::h(number, px(28.))),
                        )
                        .when(limit_changed, |row| {
                            row.child(reset_button(
                                "settings-advanced-reset-recent-files",
                                s,
                                cx,
                                |state, _, window, cx| {
                                    state.recent_limit.update(cx, |input, cx| {
                                        input.set_value(
                                            DEFAULT_RECENT_FILES_LIMIT.to_string(),
                                            window,
                                            cx,
                                        )
                                    });
                                    cx.notify();
                                },
                            ))
                        }),
                )
                .when(show_id, |row| {
                    row.child(controls::secondary_text(
                        "settings-advanced-recent-id",
                        "ide.max.recent.files",
                        s,
                    ))
                });
            groups.push((limit_group, row.into_any_element()));
        }
        if let Some(show_id) = drag_match.filter(|_| !self.modified_only || drag_changed) {
            let row = div()
                .pl(px(24.))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(check_row(
                            "settings-advanced-tool-window-drag",
                            drag_title,
                            self.header_drag,
                            s,
                            toggler(cx, |state| state.header_drag = !state.header_drag),
                        ))
                        .when(drag_changed, |row| {
                            row.child(reset_button(
                                "settings-advanced-reset-tool-window-drag",
                                s,
                                cx,
                                |state, _, _, cx| {
                                    state.header_drag = DEFAULT_TOOL_WINDOW_HEADER_DRAG;
                                    cx.notify();
                                },
                            ))
                        }),
                )
                .when(show_id, |row| {
                    row.child(div().pl(px(24.)).child(controls::secondary_text(
                        "settings-advanced-drag-id",
                        "ide.tool.window.header.dnd",
                        s,
                    )))
                });
            groups.push((drag_group, row.into_any_element()));
        }
        groups.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
        div()
            .id("settings-advanced-settings-page")
            .test_support()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(toolbar)
            .when(groups.is_empty(), |page| {
                page.child(
                    div()
                        .id("settings-advanced-nothing-found")
                        .test_support()
                        .text_center()
                        .text_size(px(13.))
                        .text_color(s.text_secondary)
                        .child(tr_bundle(
                            cx,
                            BUNDLE,
                            "search.advanced.settings.nothing.found",
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(36.))
                    .children(groups.into_iter().map(|(name, row)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(controls::section_header(name, s))
                            .child(row)
                    })),
            )
            .into_any_element()
    }
}

/// `Some(true)` means the setting matched by ID alone and should show its ID.
fn setting_matches(query: &str, group: &str, title: &str, id: &str) -> Option<bool> {
    let group = group.to_lowercase();
    let title = title.to_lowercase();
    let matches = |text: &str| {
        query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .all(|word| text.contains(word))
    };
    if matches(&group) || matches(&title) {
        Some(false)
    } else if query == id
        || query
            .split_whitespace()
            .all(|word| id.split('.').any(|segment| segment == word))
    {
        Some(true)
    } else {
        None
    }
}

fn toggler(
    cx: &Context<AdvancedSettingsPage>,
    toggle: impl Fn(&mut AdvancedSettingsPage) + Clone + 'static,
) -> impl Fn(&crate::api::kit::ClickEvent, &mut Window, &mut App) + Clone + 'static {
    let weak = cx.weak_entity();
    move |_, _, cx| {
        let _ = weak.update(cx, |state, cx| {
            toggle(state);
            cx.notify();
        });
    }
}

fn check_row(
    id: &'static str,
    label: SharedString,
    checked: bool,
    s: &Settings,
    on_toggle: impl Fn(&crate::api::kit::ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .child(controls::checkbox_box(
            id,
            checked,
            true,
            s,
            on_toggle.clone(),
        ))
        .child(
            div()
                .id(format!("{id}-label"))
                .cursor_pointer()
                .on_click(on_toggle)
                .child(controls::label(label, s)),
        )
        .into_any_element()
}

fn reset_button(
    id: &'static str,
    s: &Settings,
    cx: &mut Context<AdvancedSettingsPage>,
    reset: impl Fn(
        &mut AdvancedSettingsPage,
        &crate::api::kit::ClickEvent,
        &mut Window,
        &mut Context<AdvancedSettingsPage>,
    ) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .aria_label(tr_bundle(cx, BUNDLE, RESET))
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .cursor_pointer()
        .hover(|style| style.bg(s.row_hover_bg))
        .on_click(cx.listener(reset))
        .child(
            Icon::default()
                .data(&current_icon(cx, "revert"))
                .size(px(12.))
                .text_color(s.icon),
        )
        .into_any_element()
}
