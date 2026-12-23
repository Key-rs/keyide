//! Editor > Code Completion > Popup (IDEA `CodeCompletionConfigurable`).

use std::collections::BTreeMap;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::component::{Icon, tooltip::Tooltip};
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, TextAlign, WeakEntity, Window, div, px,
};
use crate::settings::schema::{COMPLETION_AUTO_DEFAULT, COMPLETION_SORT_DEFAULT};
use crate::settings::ui::{SettingsView, controls};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::{
    PageInitContext, SettingsPagesHost, raw_keys::RawKeySet, tr, tr_bundle, tr_bundle_format,
    widgets,
};

const PAGE: &str = "editor.code.completion.popup";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.code.completion.popup");
const APP: SettingScope = SettingScope::Application;
const BUNDLE: &str = "messages.ApplicationBundle";
const IDE: &str = "messages.IdeBundle";
const UI: &str = "messages.UIBundle";
const CASE: &str = "case_sensitive";
const CASE_FIRST: &str = "first_letter";
const CASE_ALL: &str = "all";
const CASE_NONE: &str = "none";
const DOC: &str = "autopopup_javadoc_info";
const DOC_DELAY: &str = "javadoc_info_delay_ms";
const PARAM: &str = "autopopup_parameter_info";
const PARAM_DELAY: &str = "parameter_info_delay_ms";
const AUTO: &str = "show_suggestions_as_you_type";
const SORT: &str = "sort_suggestions_alphabetically";
const COMMAND: &str = "command_completion_enabled";
const WIDTH: f32 = 582.;
const MAX_DELAY: i64 = 5000;

pub(super) struct CompletionPopupPage {
    settings: Option<SettingsService>,
    keys: RawKeySet,
    register_error: Option<String>,
    baseline: BTreeMap<String, Value>,
    draft: BTreeMap<String, Value>,
    matching_when_enabled: &'static str,
    delays: [Entity<InputState>; 2],
    view: WeakEntity<SettingsView>,
    _subscriptions: [Subscription; 2],
}

fn delay_valid(value: i64) -> bool {
    (0..=MAX_DELAY).contains(&value)
}

fn keys() -> RawKeySet {
    let mut keys =
        RawKeySet::new(PREFIX).choice(CASE, APP, CASE_FIRST, &[CASE_FIRST, CASE_ALL, CASE_NONE]);
    for (field, default) in [
        ("autocomplete_on_basic_completion", true),
        ("autocomplete_on_smart_type_completion", true),
        (SORT, COMPLETION_SORT_DEFAULT),
        (AUTO, COMPLETION_AUTO_DEFAULT),
        ("select_autopopup_by_chars", false),
        (DOC, false),
        ("insert_parentheses_automatically", true),
        (COMMAND, true),
        ("command_completion_show_group", true),
        ("command_completion_read_only_files", true),
        ("html_auto_popup_tag_completion_on_typing", true),
        ("show_parameter_name_hints_on_completion", false),
        (PARAM, true),
        ("show_full_signatures_in_parameter_info", false),
    ] {
        keys = keys.bool(field, APP, default);
    }
    for (field, default) in [(DOC_DELAY, 500), (PARAM_DELAY, 1000)] {
        keys = keys.push(field, APP, Value::from(default), |value| {
            value
                .as_i64()
                .filter(|value| delay_valid(*value))
                .map(|_| ())
                .ok_or_else(|| format!("Expected an integer from 0 to {MAX_DELAY}"))
        });
    }
    keys
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<CompletionPopupPage> {
    OwnedPage::new(cx, |cx| {
        let settings = init.settings.clone();
        let keys = keys();
        let register_error = keys.register(settings.as_ref()).err();
        let baseline = keys.load_all(settings.as_ref());
        let matching_when_enabled = case_choice(&baseline);
        let delays = [DOC_DELAY, PARAM_DELAY].map(|field| {
            cx.new(|cx| InputState::new(window, cx).default_value(baseline[field].to_string()))
        });
        let subscriptions = [&delays[0], &delays[1]].map(|input| {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        });
        CompletionPopupPage {
            settings,
            keys,
            register_error,
            matching_when_enabled,
            delays,
            draft: baseline.clone(),
            baseline,
            view: init.view.clone(),
            _subscriptions: subscriptions,
        }
    })
}

fn case_choice(values: &BTreeMap<String, Value>) -> &'static str {
    if values[CASE].as_str() == Some(CASE_ALL) {
        CASE_ALL
    } else {
        CASE_FIRST
    }
}

impl CompletionPopupPage {
    fn enabled(&self, key: &str) -> bool {
        self.draft[key].as_bool() == Some(true)
    }

    fn match_case(&self) -> bool {
        self.draft[CASE].as_str() != Some(CASE_NONE)
    }

    fn set_case(&mut self, mode: &'static str) {
        if mode != CASE_NONE {
            self.matching_when_enabled = mode;
        }
        *self.draft.get_mut(CASE).expect("registered case field") = mode.into();
    }

    fn values_for_apply(&self, cx: &App) -> BTreeMap<String, Value> {
        let mut values = self.draft.clone();
        for (field, input) in [DOC_DELAY, PARAM_DELAY].into_iter().zip(&self.delays) {
            if let Ok(value) = input.read(cx).value().parse::<i64>() {
                *values.get_mut(field).expect("registered delay field") = Value::from(value);
            }
        }
        values
    }

    fn checkbox(
        &self,
        field: &'static str,
        label: crate::api::kit::SharedString,
        xy: (f32, f32),
        enabled: bool,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        widgets::checkbox_row(
            elem_id(PAGE, field),
            label,
            xy.0,
            xy.1,
            self.enabled(field),
            enabled,
            style,
            cx.listener(move |page, _, _, cx| {
                let next = !page.enabled(field);
                *page
                    .draft
                    .get_mut(field)
                    .expect("registered checkbox field") = Value::Bool(next);
                cx.notify();
            }),
        )
    }

    fn delay_input(
        &self,
        index: usize,
        id: &'static str,
        label: crate::api::kit::SharedString,
        xy: (f32, f32),
        enabled: bool,
        style: &Settings,
    ) -> AnyElement {
        let input = &self.delays[index];
        let step_input = input.clone();
        let editor = Input::new(input)
            .aria_label(label)
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!enabled)
            .w_full()
            .px(px(5.))
            .text_align(TextAlign::Right)
            .rounded(px(4.))
            .bg(style.input_bg)
            .border_color(if enabled {
                style.input_border
            } else {
                style.menu_border
            })
            .text_color(if enabled {
                style.text
            } else {
                style.text_disabled
            })
            .text_size(px(13.));
        div()
            .id(elem_id(PAGE, id))
            .test_support()
            .absolute()
            .left(px(xy.0))
            .top(px(xy.1))
            .w(px(44.))
            .h(px(28.))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if !enabled {
                    return;
                }
                let step = match event.keystroke.key.as_str() {
                    "up" => 100,
                    "down" => -100,
                    _ => return,
                };
                step_input.update(cx, |input, cx| {
                    if let Ok(value) = input.value().parse::<i64>() {
                        let next = value.saturating_add(step).clamp(0, MAX_DELAY);
                        input.set_value(next.to_string(), window, cx);
                    }
                });
                cx.stop_propagation();
            })
            .child(crate::api::kit::Styled::h(editor, px(28.)))
            .into_any_element()
    }
}

impl OwnedPageState for CompletionPopupPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.delays.to_vec()
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.draft != self.baseline
            || [DOC_DELAY, PARAM_DELAY]
                .into_iter()
                .zip(&self.delays)
                .any(|(field, input)| {
                    input.read(cx).value().parse::<i64>().ok() != self.baseline[field].as_i64()
                })
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        for input in &self.delays {
            let value = input
                .read(cx)
                .value()
                .parse::<i64>()
                .map_err(|_| tr_bundle(cx, UI, "please.enter.a.number").to_string())?;
            if !delay_valid(value) {
                return Err(tr_bundle_format(
                    cx,
                    UI,
                    "please.enter.a.number.from.0.to.1",
                    &[("0", "0"), ("1", &MAX_DELAY.to_string())],
                )
                .to_string());
            }
        }
        Ok(())
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        self.keys
            .build_updates(&self.values_for_apply(cx), &self.baseline)
    }

    fn mark_saved(&mut self, cx: &App) {
        if self.is_dirty(cx) {
            self.baseline = self.values_for_apply(cx);
            self.draft.clone_from(&self.baseline);
        }
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.baseline = self.keys.load_all(self.settings.as_ref());
        self.draft.clone_from(&self.baseline);
        self.matching_when_enabled = case_choice(&self.baseline);
        for (field, input) in [DOC_DELAY, PARAM_DELAY].into_iter().zip(&self.delays) {
            input.update(cx, |input, cx| {
                input.set_value(self.baseline[field].to_string(), window, cx)
            });
        }
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let match_case = self.match_case();
        let view = self.view.clone();
        let doc_on = self.enabled(DOC);
        let param_on = self.enabled(PARAM);
        let cmd_on = self.enabled(COMMAND);
        let unit = tr_bundle(cx, BUNDLE, "editbox.ms");
        let plain = |id: &str, text, x, y| {
            widgets::label_box(
                elem_id(PAGE, id),
                text,
                x,
                y,
                WIDTH - x,
                16.,
                style,
                style.text,
                13.,
            )
        };
        let case_checkbox = widgets::checkbox_row(
            elem_id(PAGE, "match-case"),
            tr_bundle(cx, BUNDLE, "completion.option.match.case"),
            0.,
            37.,
            match_case,
            true,
            style,
            cx.listener(move |page, _, _, cx| {
                page.set_case(if page.match_case() {
                    CASE_NONE
                } else {
                    page.matching_when_enabled
                });
                cx.notify();
            }),
        );
        let mut content = div()
            .id(elem_id(PAGE, "page"))
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(684.))
            .child(plain(
                "description",
                tr_bundle(cx, BUNDLE, "completion.description"),
                0.,
                0.,
            ))
            .child(case_checkbox);
        for (id, mode, label, x) in [
            (
                "first-letter",
                CASE_FIRST,
                "completion.option.first.letter.only",
                109.,
            ),
            (
                "all-letters",
                CASE_ALL,
                "completion.option.all.letters",
                235.,
            ),
        ] {
            content = content.child(widgets::radio_row(
                elem_id(PAGE, id),
                tr_bundle(cx, BUNDLE, label),
                x,
                37.,
                mode == self.matching_when_enabled,
                match_case,
                style,
                cx.listener(move |page, _, _, cx| {
                    page.set_case(mode);
                    cx.notify();
                }),
            ));
        }
        content = content.child(plain(
            "single-title",
            tr_bundle(cx, BUNDLE, "label.autocomplete.when.only.one.choice"),
            0.,
            66.,
        ));
        for (field, bundle, label, x, y, enabled) in [
            (
                "autocomplete_on_basic_completion",
                BUNDLE,
                "checkbox.autocomplete.basic",
                24.,
                91.,
                true,
            ),
            (
                "autocomplete_on_smart_type_completion",
                BUNDLE,
                "checkbox.autocomplete.smart.type",
                24.,
                120.,
                true,
            ),
            (
                SORT,
                BUNDLE,
                "completion.option.sort.suggestions.alphabetically",
                0.,
                149.,
                true,
            ),
            (AUTO, BUNDLE, "editbox.auto.complete", 0., 178., true),
            (
                "select_autopopup_by_chars",
                IDE,
                "ui.customization.select.auto.popup.by.chars.text",
                24.,
                207.,
                self.enabled(AUTO),
            ),
            (DOC, BUNDLE, "editbox.autopopup.javadoc.in", 0., 241., true),
            (
                "insert_parentheses_automatically",
                BUNDLE,
                "completion.option.insert.parentheses",
                0.,
                276.,
                true,
            ),
            (
                "show_parameter_name_hints_on_completion",
                BUNDLE,
                "editbox.complete.with.parameters",
                24.,
                597.,
                true,
            ),
            (PARAM, BUNDLE, "editbox.autopopup.in", 24., 631., true),
            (
                "show_full_signatures_in_parameter_info",
                BUNDLE,
                "checkbox.show.full.signatures",
                24.,
                666.,
                true,
            ),
        ] {
            content = content.child(self.checkbox(
                field,
                tr_bundle(cx, bundle, label),
                (x, y),
                enabled,
                style,
                cx,
            ));
        }
        for (field, label, x, y, enabled) in [
            (
                COMMAND,
                "settings.completion_popup.command_enabled",
                24.,
                383.,
                true,
            ),
            (
                "command_completion_show_group",
                "settings.completion_popup.command_group",
                48.,
                412.,
                cmd_on,
            ),
            (
                "command_completion_read_only_files",
                "settings.completion_popup.command_read_only",
                48.,
                441.,
                cmd_on,
            ),
            (
                "html_auto_popup_tag_completion_on_typing",
                "settings.completion_popup.html_auto",
                24.,
                519.,
                true,
            ),
        ] {
            content =
                content.child(self.checkbox(field, tr(cx, label), (x, y), enabled, style, cx));
        }
        let help = tr(cx, "settings.completion_popup.command_help");
        let excluded = tr(cx, "settings.completion_popup.excluded_classes");
        content
            .child(self.delay_input(
                0,
                DOC_DELAY,
                tr_bundle(cx, BUNDLE, "editbox.autopopup.javadoc.in"),
                (231., 236.),
                doc_on,
                style,
            ))
            .child(plain("documentation-unit", unit.clone(), 281., 242.))
            .child(self.delay_input(
                1,
                PARAM_DELAY,
                tr_bundle(cx, BUNDLE, "editbox.autopopup.in"),
                (255., 626.),
                param_on,
                style,
            ))
            .child(plain("parameter-unit", unit, 305., 632.))
            .child(
                div()
                    .id(elem_id(PAGE, "excluded-classes"))
                    .test_support()
                    .aria_label(excluded.clone())
                    .absolute()
                    .top(px(305.))
                    .left_0()
                    .text_size(px(13.))
                    .text_color(style.link)
                    .cursor_pointer()
                    .hover(|this| this.text_color(style.link_hover))
                    .child(excluded)
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.select_page("editor.general.import", true, cx)
                        });
                    }),
            )
            .child(
                div()
                    .id(elem_id(PAGE, "command-help"))
                    .test_support()
                    .aria_label(help.clone())
                    .absolute()
                    .top(px(384.))
                    .left(px(225.))
                    .size(px(14.))
                    .tooltip(move |window, cx| Tooltip::new(help.clone()).build(window, cx))
                    .child(
                        Icon::default()
                            .data(widgets::HELP_SVG)
                            .size(px(14.))
                            .text_color(style.icon),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(px(441.))
                    .left(px(356.))
                    .w(px(34.))
                    .h(px(16.))
                    .rounded_full()
                    .bg(widgets::hsla(0x533F8B))
                    .text_color(widgets::hsla(0xE2DBFC))
                    .text_size(px(11.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child("Beta"),
            )
            .children(
                [
                    (
                        "command-title",
                        tr(cx, "settings.completion_popup.command_title"),
                        354.,
                    ),
                    ("html-title", "HTML".into(), 490.),
                    (
                        "parameter-title",
                        tr_bundle(cx, BUNDLE, "title.parameter.info"),
                        568.,
                    ),
                ]
                .into_iter()
                .map(|(id, text, y)| {
                    div()
                        .id(elem_id(PAGE, id))
                        .test_support()
                        .absolute()
                        .top(px(y))
                        .left_0()
                        .w_full()
                        .h(px(18.))
                        .flex()
                        .items_center()
                        .child(controls::section_header(text, style))
                }),
            )
            .into_any_element()
    }
}
