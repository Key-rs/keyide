//! Editor > General > Postfix Completion (`PostfixTemplatesConfigurable`).

use std::collections::BTreeMap;

use crate::api::design::{Settings, current_mono_font};
use crate::api::host::host_application;
use crate::api::kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, TextAlign,
    Window, div, px,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPagesHost, raw_keys::RawKeySet, widgets};
use gpui_kit::prelude::FluentBuilder as _;

const PAGE: &str = "editor.code.postfix";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.code.postfix");
const APP: SettingScope = SettingScope::Application;
const ENABLED: &str = "enabled";
const SEPARATE_GROUP: &str = "show_as_separate_group";
const AUTOPOPUP: &str = "templates_completion_enabled";
const SHORTCUT: &str = "shortcut";
const DISABLED_TEMPLATES: &str = "disabled_templates";
const TAB: i64 = 9;
const SHORTCUTS: [(i64, &str, &str, &str); 3] = [
    (TAB, "tab", "Tab", "Tab"),
    (32, "space", "Space", "空格"),
    (10, "enter", "Enter", "Enter"),
];
const COMBO_X: f32 = 141.;
const COMBO_WIDTH: f32 = 86.;

type Values = BTreeMap<String, Value>;

pub(super) struct PostfixPage {
    settings: Option<SettingsService>,
    keys: RawKeySet,
    register_error: Option<String>,
    baseline: Values,
    draft: Values,
    menu_open: bool,
}

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<PostfixPage> {
    OwnedPage::new(cx, |_| {
        let settings = init.settings.clone();
        let keys = RawKeySet::new(PREFIX)
            .bool(ENABLED, APP, true)
            .bool(SEPARATE_GROUP, APP, true)
            // IDEA does not show this setting in production; preserve its stored value.
            .bool(AUTOPOPUP, APP, true)
            .int(SHORTCUT, APP, TAB)
            .value(
                DISABLED_TEMPLATES,
                APP,
                json!({}),
                validate_disabled_templates,
            );
        let register_error = keys.register(settings.as_ref()).err();
        let baseline = keys.load_all(settings.as_ref());
        PostfixPage {
            settings,
            keys,
            register_error,
            draft: draft_from(&baseline),
            baseline,
            menu_open: false,
        }
    })
}

fn validate_disabled_templates(value: &Value) -> Result<(), String> {
    value
        .as_object()
        .filter(|providers| {
            providers.values().all(|templates| {
                templates
                    .as_array()
                    .is_some_and(|ids| ids.iter().all(Value::is_string))
            })
        })
        .map(|_| ())
        .ok_or_else(|| "Expected an object mapping provider IDs to lists of template IDs".into())
}

fn draft_from(baseline: &Values) -> Values {
    let mut draft = baseline.clone();
    let shortcut = baseline[SHORTCUT].as_i64();
    if !SHORTCUTS.iter().any(|&(code, ..)| Some(code) == shortcut) {
        // As in IDEA, the combo falls back to Tab and Apply replaces the unknown code.
        draft.insert(SHORTCUT.into(), TAB.into());
    }
    // No provider is installed. Do not drop a provider's saved preferences just because
    // the tree currently has no rows to edit.
    draft
}

fn source_text(cx: &App, key: &str, en: &str, zh: &str) -> SharedString {
    let i18n = host_application(cx).map(|app| app.i18n());
    if let Some(text) = i18n
        .as_ref()
        .and_then(|i18n| i18n.text_in_bundle(Some("messages.CodeInsightBundle"), key))
    {
        return text.into();
    }
    if i18n.is_some_and(|i18n| !i18n.locale().starts_with("zh")) {
        en.into()
    } else {
        zh.into()
    }
}

fn shortcut_label(cx: &App, name: &str, en: &str, zh: &str) -> SharedString {
    source_text(cx, &format!("template.shortcut.{name}"), en, zh)
}

impl PostfixPage {
    fn checked(&self, field: &str) -> bool {
        self.draft[field].as_bool() == Some(true)
    }

    fn checkbox(
        &self,
        field: &'static str,
        label: SharedString,
        at: (f32, f32),
        enabled: bool,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        widgets::checkbox_row(
            elem_id(PAGE, field),
            label,
            at.0,
            at.1,
            self.checked(field),
            enabled,
            style,
            cx.listener(move |page, _, _, cx| {
                let next = !page.checked(field);
                *page.draft.get_mut(field).expect("registered checkbox") = next.into();
                page.menu_open = false;
                cx.notify();
            }),
        )
    }
}

impl OwnedPageState for PostfixPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;

    fn is_dirty(&self, _cx: &App) -> bool {
        self.draft != self.baseline
    }

    fn validate(&self, _cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        self.keys.validate_all(&self.draft)
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.keys.build_updates(&self.draft, &self.baseline)
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.baseline.clone_from(&self.draft);
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.baseline = self.keys.load_all(self.settings.as_ref());
        self.draft = draft_from(&self.baseline);
        self.menu_open = false;
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let enabled = self.checked(ENABLED);
        let selected = self.draft[SHORTCUT].as_i64();
        let (_, name, en, zh) = SHORTCUTS
            .iter()
            .copied()
            .find(|&(code, ..)| Some(code) == selected)
            .expect("draft shortcut is a combo option");
        let enabled_label = source_text(
            cx,
            "postfix.completion.option.enabled",
            "Enable postfix completion",
            "启用后缀补全",
        );
        let group_label = source_text(
            cx,
            "postfix.completion.option.group.enabled",
            "Show postfix completions as command completions",
            "将后缀补全显示为命令补全",
        );
        let shortcut_title = source_text(
            cx,
            "postfix.completion.expand",
            "Expand templates with",
            "展开带以下后缀的模板",
        );
        let shortcut_value = shortcut_label(cx, name, en, zh);
        let mono_font = current_mono_font(cx);
        div()
            .id(elem_id(PAGE, "page"))
            .test_support()
            .relative()
            .w_full()
            .h(px(540.))
            .text_size(px(13.))
            .text_color(style.text)
            .child(self.checkbox(ENABLED, enabled_label, (4., 6.), true, style, cx))
            .child(self.checkbox(SEPARATE_GROUP, group_label, (28., 35.), enabled, style, cx))
            .child(widgets::label_box(
                elem_id(PAGE, "shortcut-label"),
                shortcut_title,
                4.,
                70.,
                COMBO_X - 4.,
                16.,
                style,
                style.text,
                13.,
            ))
            .child(widgets::combo_at(
                elem_id(PAGE, SHORTCUT),
                shortcut_value,
                None,
                COMBO_X,
                64.,
                COMBO_WIDTH,
                enabled,
                style,
                cx.listener(|page, _, _, cx| {
                    page.menu_open = !page.menu_open;
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .absolute()
                    .top(px(98.))
                    .left(px(4.))
                    .right(px(0.))
                    .h(px(442.))
                    .flex()
                    .gap(px(20.))
                    // There is no postfix provider in KeyIDE. This is an empty list,
                    // not a catalogue of templates imported from another editor.
                    .child(
                        div()
                            .id(elem_id(PAGE, "tree"))
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .border_1()
                            .border_color(style.border),
                    )
                    .child(details(style, &mono_font, cx)),
            )
            .when(self.menu_open, |root| {
                let items = SHORTCUTS
                    .into_iter()
                    .map(|(code, name, en, zh)| widgets::MenuItem {
                        id: elem_id(PAGE, &format!("shortcut-{name}")),
                        label: shortcut_label(cx, name, en, zh).to_string(),
                        selected: Some(code) == selected,
                    })
                    .collect();
                let pick = cx.listener(|page, index: &usize, _, cx| {
                    *page.draft.get_mut(SHORTCUT).expect("registered shortcut") =
                        SHORTCUTS[*index].0.into();
                    page.menu_open = false;
                    cx.notify();
                });
                root.child(
                    div()
                        .id(elem_id(PAGE, "shortcut-dismiss"))
                        .test_support()
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .size_full()
                        .occlude()
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.menu_open = false;
                            cx.notify();
                        })),
                )
                .child(widgets::popup_menu(
                    elem_id(PAGE, "shortcut-menu"),
                    items,
                    COMBO_X,
                    93.,
                    COMBO_WIDTH,
                    style,
                    move |index, window, cx| pick(&index, window, cx),
                ))
            })
            .into_any_element()
    }
}

fn details(style: &Settings, mono_font: &str, cx: &App) -> AnyElement {
    let empty = source_text(
        cx,
        "settings.postfix.empty",
        "No postfix templates are available.",
        "没有可用的后缀模板。",
    );
    let before = source_text(cx, "border.title.before", "Before:", "之前:");
    let after = source_text(cx, "border.title.after", "After:", "之后:");
    let before_text = source_text(
        cx,
        "templates.postfix.settings.category.before",
        "Sample code for the selected\ntemplate will be shown here.\nA flashing rectangle shows where\nthe template can be used.",
        "所选模板的示例代码\n将显示在这里。\n闪烁的矩形显示了\n该模板可以使用的位置。",
    );
    let after_text = source_text(
        cx,
        "templates.postfix.settings.category.after",
        "The result of the Postfix completion\nwill be shown here.",
        "后缀补全的结果\n将显示在这里。",
    );
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .id(elem_id(PAGE, "empty"))
                .test_support()
                .aria_label(empty.clone())
                .h(px(115.))
                .flex_none()
                .pt(px(7.))
                .line_height(px(17.))
                .border_b_1()
                .border_color(style.border)
                .child(empty),
        )
        .child(preview("before", before, &before_text, style, mono_font))
        .child(preview("after", after, &after_text, style, mono_font))
        .into_any_element()
}

fn preview(
    field: &str,
    title: SharedString,
    text: &str,
    style: &Settings,
    mono_font: &str,
) -> AnyElement {
    let text = text.replace("<spot>", "").replace("</spot>", "");
    div()
        .mt(px(17.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().h(px(16.)).line_height(px(16.)).child(title))
        .child(
            div()
                .id(elem_id(PAGE, field))
                .test_support()
                .aria_label(text.clone())
                .h(px(128.))
                .border_1()
                .border_color(style.border)
                .overflow_hidden()
                .overflow_y_scroll()
                .font_family(mono_font.to_string())
                .children(text.lines().enumerate().map(|(index, line)| {
                    div()
                        .flex()
                        .line_height(px(22.))
                        .child(
                            div()
                                .w(px(27.))
                                .flex_none()
                                .pr(px(8.))
                                .border_r_1()
                                .border_color(style.border)
                                .text_align(TextAlign::Right)
                                .text_color(style.text_secondary)
                                .child((index + 1).to_string()),
                        )
                        .child(div().min_w_0().pl(px(3.)).child(line.to_string()))
                })),
        )
        .into_any_element()
}
