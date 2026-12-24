//! Editor > Code Editing (`EditorCodeEditingConfigurable`). The Java provider's
//! SuppressWarnings option is persisted here; there is no Java inspection runtime.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::host::host_application;
use crate::api::kit::component::input::{Input, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, WeakEntity, Window, deferred, div, px,
};
use crate::settings::ui::{SettingsView, controls};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService, SettingsSubscription};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::{
    PageInitContext, SettingsPagesHost, raw_keys::RawKeySet, tr_bundle, tr_bundle_format, widgets,
};

const PAGE: &str = "editor.code-editing";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.code-editing");
const SCREEN_READERS: &str =
    keyide_platform::product_settings_key_prefix!("accessibility.support_screen_readers");
const APP: SettingScope = SettingScope::Application;
const BUNDLE: &str = "messages.ApplicationBundle";
const UI: &str = "messages.UIBundle";
const QUICK_DOC: &str = "show_quick_doc_on_hover";
const QUICK_DOC_KEY: &str =
    keyide_platform::product_settings_key_prefix!("editor.code-editing.show_quick_doc_on_hover");
const RENAME: &str = "rename_variables_inplace";
const NEXT_ERROR: &str = "next_error_action_goes_to_errors_first";
const TOOLTIP: &str = "tooltips_delay_ms";
const TOOLTIP_MIN: i32 = 1;
const TOOLTIP_MAX: i32 = 5000;
const WIDTH: f32 = 582.;
// Section spacing calibrated from Editor Tabs and Code Folding, not a Code Editing capture.
const INDENT: f32 = 24.;
const ROW_GAP: f32 = 12.;
const ROW: f32 = 17.;

type Values = BTreeMap<String, Value>;

const HIGHLIGHTS: [(&str, &str, &str, bool); 3] = [
    (
        "highlight_braces",
        "checkbox.highlight.matched.brace",
        "匹配大括号",
        true,
    ),
    (
        "highlight_scope",
        "checkbox.highlight.current.scope",
        "当前作用域",
        false,
    ),
    (
        "highlight_identifier_under_caret",
        "checkbox.highlight.usages.of.element.at.caret",
        "文本光标处元素的用法",
        true,
    ),
];
const RENAME_OPTIONS: [(&str, &str, &str); 2] = [
    (
        "preselect_rename",
        "checkbox.rename.local.variables.preselect",
        "预选择“重命名”重构的当前符号名称",
    ),
    (
        "show_inline_dialog",
        "checkbox.show.inline.dialog.on.local.variable.references",
        "为局部变量显示内联对话框",
    ),
];
const NUMBERS: [(&str, i32); 3] = [
    ("error_stripe_mark_min_height", 2),
    ("autoreparse_delay", 300),
    (TOOLTIP, 500),
];

fn keys() -> RawKeySet {
    let mut keys = RawKeySet::new(PREFIX)
        .bool(QUICK_DOC, APP, true)
        .bool(RENAME, APP, true)
        .bool(NEXT_ERROR, APP, true)
        .bool("suppress_warnings", APP, true);
    for (field, _, _, default) in HIGHLIGHTS {
        keys = keys.bool(field, APP, default);
    }
    for (field, _, _) in RENAME_OPTIONS {
        keys = keys.bool(field, APP, true);
    }
    for (field, default) in NUMBERS {
        keys = keys.push(field, APP, Value::from(default), |value| {
            value
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .map(|_| ())
                .ok_or_else(|| "Expected a 32-bit integer".to_owned())
        });
    }
    keys
}

fn load(keys: &RawKeySet, settings: Option<&SettingsService>) -> Values {
    let mut values = keys.load_all(settings);
    let tooltip = values.get_mut(TOOLTIP).expect("registered tooltip delay");
    // The persisted value can predate the input validation; IDEA clamps on read.
    let delay = tooltip.as_i64().expect("validated tooltip delay");
    *tooltip = Value::from(delay.clamp(i64::from(TOOLTIP_MIN), i64::from(TOOLTIP_MAX)));
    values
}

struct QuickDocGate {
    blocked: Cell<bool>,
    saved: Cell<bool>,
    draft: Cell<Option<bool>>,
}

fn saved_bool(settings: &SettingsService, key: &str, default: bool) -> bool {
    settings
        .get_raw_in(key, APP)
        .ok()
        .flatten()
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

pub(super) struct CodeEditingPage {
    settings: Option<SettingsService>,
    keys: RawKeySet,
    register_error: Option<String>,
    baseline: Values,
    draft: Values,
    numbers: [Entity<InputState>; NUMBERS.len()],
    quick_doc: Rc<QuickDocGate>,
    menu_open: bool,
    view: WeakEntity<SettingsView>,
    _accessibility_subscription: Option<SettingsSubscription>,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<CodeEditingPage> {
    OwnedPage::new(cx, |cx| {
        let settings = init
            .application
            .as_ref()
            .map(|app| app.settings_service().clone())
            .or_else(|| init.settings.clone());
        let keys = keys();
        let register_error = keys.register(settings.as_ref()).err();
        let baseline = load(&keys, settings.as_ref());
        let numbers = NUMBERS.map(|(field, _)| {
            cx.new(|cx| InputState::new(window, cx).default_value(baseline[field].to_string()))
        });
        let quick_doc = Rc::new(QuickDocGate {
            blocked: Cell::new(
                settings
                    .as_ref()
                    .is_some_and(|settings| saved_bool(settings, SCREEN_READERS, false)),
            ),
            saved: Cell::new(
                baseline[QUICK_DOC]
                    .as_bool()
                    .expect("registered quick documentation"),
            ),
            draft: Cell::new(None),
        });
        let accessibility_subscription = settings.as_ref().map(|settings| {
            let service = settings.clone();
            let gate = Rc::clone(&quick_doc);
            settings.subscribe(move |event| {
                if event.scope != APP {
                    return;
                }
                match event.key.as_str() {
                    SCREEN_READERS => {
                        let blocked = saved_bool(&service, SCREEN_READERS, false);
                        if gate.blocked.replace(blocked) != blocked {
                            // IDEA restores the saved preference as the effective value changes.
                            gate.draft.set(None);
                        }
                    }
                    QUICK_DOC_KEY => {
                        let value = saved_bool(&service, QUICK_DOC_KEY, true);
                        gate.saved.set(value);
                        if gate.draft.get() == Some(value) {
                            gate.draft.set(None);
                        }
                    }
                    _ => {}
                }
            })
        });
        CodeEditingPage {
            settings,
            keys,
            register_error,
            draft: baseline.clone(),
            baseline,
            numbers,
            quick_doc,
            menu_open: false,
            view: init.view.clone(),
            _accessibility_subscription: accessibility_subscription,
        }
    })
}

impl CodeEditingPage {
    fn checked(&self, field: &str) -> bool {
        if field == QUICK_DOC {
            !self.quick_doc.blocked.get()
                && self
                    .quick_doc
                    .draft
                    .get()
                    .unwrap_or(self.quick_doc.saved.get())
        } else {
            self.draft[field].as_bool() == Some(true)
        }
    }

    fn choose_checkbox(&mut self, field: &'static str) {
        if field == QUICK_DOC {
            if !self.quick_doc.blocked.get() {
                let value = !self.checked(field);
                self.quick_doc
                    .draft
                    .set((self.quick_doc.saved.get() != value).then_some(value));
            }
        } else {
            self.set_choice(field, !self.checked(field));
        }
    }

    fn set_choice(&mut self, field: &str, value: bool) {
        *self.draft.get_mut(field).expect("registered choice") = Value::Bool(value);
    }

    fn number_values<'a>(
        &'a self,
        cx: &'a App,
    ) -> impl Iterator<Item = (&'static str, Option<i32>)> + 'a {
        NUMBERS
            .iter()
            .zip(&self.numbers)
            .map(|(&(field, _), input)| (field, input.read(cx).value().parse().ok()))
    }

    fn values_for_apply(&self, cx: &App) -> Values {
        let mut values = self.draft.clone();
        for (field, number) in self.number_values(cx) {
            if let Some(number) = number {
                *values.get_mut(field).expect("registered number") = Value::from(number);
            }
        }
        values
    }

    fn checkbox(
        &self,
        field: &'static str,
        label: SharedString,
        style: &Settings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let enabled = field != QUICK_DOC || !self.quick_doc.blocked.get();
        let toggle =
            move |page: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                page.choose_checkbox(field);
                cx.notify();
                cx.stop_propagation();
            };
        div()
            .id(elem_id(PAGE, &format!("{field}-row")))
            .h(px(ROW))
            .flex()
            .items_start()
            .self_start()
            .when(enabled, |row| {
                row.cursor_pointer().on_click(cx.listener(toggle))
            })
            .child(controls::checkbox_row(
                elem_id(PAGE, field),
                label,
                self.checked(field),
                enabled,
                style,
                cx.listener(toggle),
            ))
            .into_any_element()
    }

    fn rename_choice(
        &self,
        inplace: bool,
        label: SharedString,
        style: &Settings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let suffix = if inplace {
            "rename-inplace"
        } else {
            "rename-dialog"
        };
        let select =
            move |page: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                page.set_choice(RENAME, inplace);
                cx.notify();
                cx.stop_propagation();
            };
        div()
            .id(elem_id(PAGE, &format!("{suffix}-row")))
            .ml(px(INDENT))
            .h(px(ROW))
            .flex()
            .self_start()
            .items_start()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(select))
            .child(controls::radio_button(
                elem_id(PAGE, suffix),
                self.checked(RENAME) == inplace,
                true,
                style,
                cx.listener(select),
            ))
            .child(controls::label(label, style))
            .into_any_element()
    }

    fn quick_doc_comment(&self, chinese: bool, style: &Settings) -> AnyElement {
        let (before, link, after) = if chinese {
            (
                "鼠标悬停快速文档功能不支持屏幕阅读器。要将其关闭，请转到",
                "无障碍设置",
                "。",
            )
        } else {
            (
                "Quick documentation on mouse hover is not available with screen reader support. To turn it off, go to the ",
                "Accessibility settings",
                ".",
            )
        };
        let view = self.view.clone();
        div()
            .id(elem_id(PAGE, "quick-doc-sr-comment"))
            .test_support()
            .ml(px(INDENT))
            .flex()
            .flex_wrap()
            .text_size(px(widgets::SMALL_TEXT_SIZE))
            .line_height(px(widgets::SMALL_LINE_HEIGHT))
            .text_color(style.text_secondary)
            .child(div().min_w_0().child(before))
            .child(
                div()
                    .flex()
                    .child(
                        div()
                            .id(elem_id(PAGE, "quick-doc-sr-link"))
                            .test_support()
                            .aria_label(link)
                            .text_color(style.link)
                            .cursor_pointer()
                            .whitespace_nowrap()
                            .hover(|this| this.text_color(style.link_hover))
                            .child(link)
                            .on_click(move |_, _, cx| {
                                let _ = view.update(cx, |view, cx| {
                                    view.select_page("accessibility", true, cx)
                                });
                            }),
                    )
                    .child(after),
            )
            .into_any_element()
    }

    fn number_row(
        &self,
        index: usize,
        label: SharedString,
        unit: SharedString,
        style: &Settings,
    ) -> AnyElement {
        let field = NUMBERS[index].0;
        let input = Input::new(&self.numbers[index])
            .aria_label(label.clone())
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .rounded(px(4.))
            .bg(style.input_bg)
            .border_color(style.input_border)
            .text_color(style.text)
            .text_size(px(widgets::TEXT_SIZE));
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(widgets::CONTROL_HEIGHT))
            .child(controls::label(label, style))
            .child(
                div()
                    .id(elem_id(PAGE, field))
                    .test_support()
                    .w(px(44.))
                    .flex_none()
                    .child(Styled::h(input, px(widgets::CONTROL_HEIGHT))),
            )
            .child(controls::label(unit, style))
            .into_any_element()
    }

    fn next_error_row(&self, chinese: bool, style: &Settings, cx: &Context<Self>) -> AnyElement {
        let width = if chinese { 152. } else { 258. };
        let selected = self.checked(NEXT_ERROR);
        let label = |key, zh| source_text(cx, chinese, key, zh);
        let choices = [
            (
                true,
                "errors",
                label(
                    "combobox.next.error.action.goes.to.errors",
                    "转到高优先级问题",
                ),
            ),
            (
                false,
                "all",
                label(
                    "combobox.next.error.action.goes.to.all.problems",
                    "所有问题",
                ),
            ),
        ];
        let selected_label = choices[if selected { 0 } else { 1 }].2.clone();
        let menu = self.menu_open.then(|| {
            let page = cx.weak_entity();
            widgets::popup_menu(
                elem_id(PAGE, "next-error-menu"),
                choices
                    .into_iter()
                    .map(|(value, id, text)| widgets::MenuItem {
                        id: elem_id(PAGE, &format!("next-error-option-{id}")),
                        label: text.to_string(),
                        selected: value == selected,
                    })
                    .collect(),
                0.,
                // The field is near the bottom of the standard settings viewport.
                -(2. * widgets::ROW_HEIGHT + 11.),
                width,
                style,
                move |index, _, cx| {
                    let _ = page.update(cx, |page, cx| {
                        page.set_choice(NEXT_ERROR, index == 0);
                        page.menu_open = false;
                        cx.notify();
                    });
                },
            )
        });
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(widgets::CONTROL_HEIGHT))
            .child(controls::label(
                label(
                    "combobox.next.error.action.goes.to.label",
                    "“下一个错误”操作将作用于:",
                ),
                style,
            ))
            .child(
                div()
                    .relative()
                    .child(controls::combo_box(
                        elem_id(PAGE, NEXT_ERROR),
                        selected_label,
                        None,
                        width,
                        true,
                        style,
                        cx.listener(|page, _, _, cx| {
                            page.menu_open = !page.menu_open;
                            cx.notify();
                        }),
                    ))
                    .when_some(menu, |this, menu| {
                        this.child(deferred(menu).with_priority(1))
                    }),
            )
            .into_any_element()
    }
}

impl OwnedPageState for CodeEditingPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.numbers.to_vec()
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.quick_doc.draft.get().is_some()
            || self.draft != self.baseline
            || self
                .number_values(cx)
                .any(|(field, value)| value.map(i64::from) != self.baseline[field].as_i64())
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        for (field, value) in self.number_values(cx) {
            let value =
                value.ok_or_else(|| tr_bundle(cx, UI, "please.enter.a.number").to_string())?;
            if field == TOOLTIP && !(TOOLTIP_MIN..=TOOLTIP_MAX).contains(&value) {
                return Err(tr_bundle_format(
                    cx,
                    UI,
                    "please.enter.a.number.from.0.to.1",
                    &[
                        ("0", &TOOLTIP_MIN.to_string()),
                        ("1", &TOOLTIP_MAX.to_string()),
                    ],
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
        let mut updates = self
            .keys
            .build_updates(&self.values_for_apply(cx), &self.baseline);
        if let Some(value) = self.quick_doc.draft.get() {
            updates.push((QUICK_DOC_KEY.to_owned(), APP, Value::Bool(value)));
        }
        updates
    }

    fn mark_saved(&mut self, cx: &App) {
        if self.is_dirty(cx) {
            self.baseline = self.values_for_apply(cx);
            self.draft.clone_from(&self.baseline);
            self.quick_doc.draft.set(None);
        }
        self.menu_open = false;
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.baseline = load(&self.keys, self.settings.as_ref());
        self.draft.clone_from(&self.baseline);
        self.quick_doc
            .saved
            .set(self.baseline[QUICK_DOC] == Value::Bool(true));
        self.quick_doc.draft.set(None);
        self.menu_open = false;
        for (&(field, _), input) in NUMBERS.iter().zip(&self.numbers) {
            input.update(cx, |input, cx| {
                input.set_value(self.baseline[field].to_string(), window, cx)
            });
        }
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let chinese = host_application(cx).is_none_or(|app| app.i18n().locale().starts_with("zh"));
        let label = |key, zh| source_text(cx, chinese, key, zh);
        let quick_doc = self.checkbox(
            QUICK_DOC,
            label(
                "editor.options.quick.doc.on.mouse.hover",
                "悬停时显示快速文档",
            ),
            style,
            cx,
        );
        let comment = self
            .quick_doc
            .blocked
            .get()
            .then(|| self.quick_doc_comment(chinese, style));
        let ms = label("editor.options.ms", "毫秒");
        let java_label = if chinese {
            "使用 @SuppressWarnings 禁止"
        } else {
            "Suppress with @SuppressWarnings"
        };
        let refactorings = [
            div()
                .h(px(13.))
                .child(controls::label(
                    label("radiogroup.rename.local.variables", "指定重构选项:"),
                    style,
                ))
                .into_any_element(),
            self.rename_choice(
                true,
                label("radiobutton.rename.local.variables.inplace", "在编辑器中"),
                style,
                cx,
            ),
            div()
                .pb(px(8.))
                .child(self.rename_choice(
                    false,
                    label(
                        "radiobutton.rename.local.variables.in.dialog",
                        "在模式对话框中",
                    ),
                    style,
                    cx,
                ))
                .into_any_element(),
        ]
        .into_iter()
        .chain(
            RENAME_OPTIONS.map(|(field, key, zh)| self.checkbox(field, label(key, zh), style, cx)),
        );
        div()
            .id(elem_id(PAGE, "page"))
            .test_support()
            .relative()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(section(
                label("group.brace.highlighting", "移动文本光标时高亮显示"),
                HIGHLIGHTS
                    .map(|(field, key, zh, _)| self.checkbox(field, label(key, zh), style, cx)),
                style,
            ))
            .child(section(
                label("group.quick.documentation", "快速文档"),
                std::iter::once(quick_doc).chain(comment),
                style,
            ))
            .child(section(
                label("group.refactorings", "重构"),
                refactorings,
                style,
            ))
            .child(section(
                label("group.error.highlighting", "错误高亮显示"),
                [
                    self.number_row(
                        0,
                        label(
                            "editbox.error.stripe.mark.min.height",
                            "错误条纹标记最小高度:",
                        ),
                        label("editbox.error.stripe.mark.min.height.pixels.suffix", "像素"),
                        style,
                    ),
                    self.number_row(
                        1,
                        label("editbox.autoreparse.delay", "自动重新解析延迟:"),
                        ms.clone(),
                        style,
                    ),
                    self.next_error_row(chinese, style, cx),
                    self.checkbox("suppress_warnings", java_label.into(), style, cx),
                ],
                style,
            ))
            .child(section(
                label("group.editor.tooltips", "编辑器工具提示"),
                [self.number_row(
                    2,
                    label("editor.options.tooltip.delay", "工具提示延迟:"),
                    ms,
                    style,
                )],
                style,
            ))
            .when(self.menu_open, |root| {
                root.child(
                    div()
                        .id(elem_id(PAGE, "menu-backdrop"))
                        .test_support()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .occlude()
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.menu_open = false;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }
}

fn source_text(cx: &App, chinese: bool, key: &str, zh: &'static str) -> SharedString {
    if chinese {
        zh.into()
    } else {
        tr_bundle(cx, BUNDLE, key)
    }
}

fn section(
    title: SharedString,
    rows: impl IntoIterator<Item = AnyElement>,
    style: &Settings,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .child(
            div()
                .h(px(ROW))
                .flex()
                .items_center()
                .child(controls::section_header(title, style)),
        )
        .child(
            div()
                .pl(px(INDENT))
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(rows),
        )
        .into_any_element()
}
