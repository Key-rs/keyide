//! Editor > General > Appearance (`EditorAppearanceConfigurable`), including the bundled XML rows.

use std::collections::BTreeMap;

use crate::api::design::Settings;
use crate::api::kit::component::input::{InputEvent, InputState};
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, WeakEntity, Window, div, px,
};
use crate::settings::ui::SettingsView;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::{
    PageInitContext, SettingsPagesHost, raw_keys::RawKeySet, tr_bundle, tr_bundle_format, widgets,
};

const PAGE: &str = "editor.general.appearance";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.general.appearance");
const APP: SettingScope = SettingScope::Application;
const BUNDLE: &str = "messages.ApplicationBundle";
const IDE: &str = "messages.IdeBundle";
const UI: &str = "messages.UIBundle";
const WIDTH: f32 = 582.;
const HEIGHT: f32 = 968.;
const XML_HEIGHT: f32 = 109.;
const BLINK: &str = "blink_caret";
const WHITESPACE: &str = "show_whitespaces";
const TAG_TREE: &str = "tag_tree_highlighting";

struct Checkbox {
    field: &'static str,
    label: &'static str,
    default: bool,
    y: f32,
    parent: Option<&'static str>,
    bundle: &'static str,
}

impl Checkbox {
    const fn new(field: &'static str, label: &'static str, default: bool, y: f32) -> Self {
        Self {
            field,
            label,
            default,
            y,
            parent: None,
            bundle: BUNDLE,
        }
    }

    const fn under(mut self, parent: &'static str) -> Self {
        self.parent = Some(parent);
        self
    }

    const fn in_bundle(mut self, bundle: &'static str) -> Self {
        self.bundle = bundle;
        self
    }

    fn text(&self, cx: &App) -> SharedString {
        if self.field == TAG_TREE {
            return xml_text(
                cx,
                self.label,
                "Enable HTML/XML tag tree highlighting",
                "启用 HTML/XML 标记树高亮显示",
            );
        }
        tr_bundle(cx, self.bundle, self.label)
    }
}

const CHECKBOXES: &[Checkbox] = &[
    Checkbox::new(BLINK, "checkbox.caret.blinking.ms", true, 34.),
    // EditorSettingsExternalizable's unset system property is false for both flags.
    // The live reference has the NEW_USER migration applied, which enables them.
    Checkbox::new(
        "smooth_caret_blinking",
        "checkbox.smooth.caret.blinking",
        false,
        69.,
    )
    .under(BLINK),
    Checkbox::new("block_caret", "checkbox.use.block.caret", false, 98.),
    Checkbox::new(
        "full_line_height_caret",
        "checkbox.use.full.line.height.caret",
        false,
        127.,
    ),
    Checkbox::new(
        "smooth_caret_movement",
        "checkbox.use.animated.caret",
        false,
        162.,
    ),
    Checkbox::new("right_margin", "checkbox.right.margin", true, 245.),
    Checkbox::new(
        "show_line_numbers",
        "checkbox.show.line.numbers",
        true,
        280.,
    ),
    Checkbox::new(
        "show_method_separators",
        "checkbox.show.method.separators",
        false,
        314.,
    ),
    Checkbox::new(
        "show_indent_guides",
        "checkbox.show.indent.guides",
        true,
        343.,
    ),
    Checkbox::new(
        "highlight_selection_occurrences",
        "checkbox.highlight.selection.occurrences",
        true,
        421.,
    ),
    Checkbox::new(
        "rounded_corners",
        "checkbox.use.rounded.corners",
        true,
        450.,
    ),
    Checkbox::new(
        "hugging_highlighting",
        "checkbox.end.highlighting.at.text.end",
        true,
        479.,
    ),
    Checkbox::new(WHITESPACE, "checkbox.show.whitespaces", false, 508.),
    Checkbox::new(
        "leading_whitespaces",
        "checkbox.show.leading.whitespaces",
        true,
        537.,
    )
    .under(WHITESPACE),
    Checkbox::new(
        "inner_whitespaces",
        "checkbox.show.inner.whitespaces",
        true,
        566.,
    )
    .under(WHITESPACE),
    Checkbox::new(
        "trailing_whitespaces",
        "checkbox.show.trailing.whitespaces",
        true,
        595.,
    )
    .under(WHITESPACE),
    Checkbox::new(
        "selection_whitespaces",
        "checkbox.show.selection.whitespaces",
        true,
        624.,
    )
    .under(WHITESPACE),
    Checkbox::new(
        "render_documentation_comments",
        "checkbox.show.rendered.doc.comments",
        false,
        653.,
    )
    .in_bundle(IDE),
    Checkbox::new(
        "use_editor_font_for_inlays",
        "use.editor.font.for.inlays",
        false,
        682.,
    ),
    Checkbox::new(
        TAG_TREE,
        "settings.enable.html.xml.tag.tree.highlighting",
        true,
        711.,
    ),
    Checkbox::new(
        "show_intention_bulb",
        "checkbox.show.intention.bulb",
        true,
        877.,
    ),
    Checkbox::new(
        "show_intention_preview",
        "checkbox.show.intention.preview",
        true,
        906.,
    ),
    Checkbox::new(
        "code_lens_on_scrollbar_hover",
        "checkbox.show.editor.preview.popup",
        true,
        935.,
    )
    .in_bundle(IDE),
];

struct Choice {
    field: &'static str,
    label_prefix: &'static str,
    values: &'static [&'static str],
    x: f32,
    y: f32,
    width: f32,
}

const CHOICES: &[Choice] = &[
    Choice {
        field: "caret_easing",
        label_prefix: "settings.editor.animated.caret",
        values: &["snappy", "gliding"],
        x: 232.,
        y: 156.,
        width: 89.,
    },
    Choice {
        field: "line_numeration",
        label_prefix: "line.numeration.type",
        values: &["absolute", "relative", "hybrid"],
        x: 177.,
        y: 274.,
        width: 97.,
    },
];

#[derive(Clone, Copy)]
struct Number {
    field: &'static str,
    default: i64,
    min: i64,
    max: i64,
    step: i64,
    decimal: bool,
}

const BLINK_PERIOD: Number = Number {
    field: "blink_period_ms",
    default: 500,
    min: 10,
    max: 1500,
    step: 100,
    decimal: false,
};
const LEVELS: Number = Number {
    field: "tag_tree_highlighting_levels",
    default: 6,
    min: 1,
    max: 50,
    step: 1,
    decimal: false,
};
const OPACITY: Number = Number {
    field: "tag_tree_highlighting_opacity",
    default: 10,
    min: 0,
    max: 100,
    step: 5,
    decimal: true,
};
const NUMBERS: [Number; 3] = [BLINK_PERIOD, LEVELS, OPACITY];

impl Number {
    fn format(self, value: i64) -> String {
        if !self.decimal {
            return value.to_string();
        }
        let whole = value / 100;
        let fraction = value % 100;
        if fraction % 10 == 0 {
            format!("{whole}.{}", fraction / 10)
        } else {
            format!("{whole}.{fraction:02}")
        }
    }

    fn parse(self, text: &str) -> Option<i64> {
        if !self.decimal {
            return text.parse().ok();
        }
        let value = text.parse::<f64>().ok()?;
        if !value.is_finite() {
            return None;
        }
        // Match the IDEA model's integer percentage, rejecting values outside the
        // UI range before converting even when truncation would bring them in range.
        Some(if value < 0. {
            self.min - 1
        } else if value > 1. {
            self.max + 1
        } else {
            let percent = value * 100.;
            let nearest = percent.round();
            if (percent - nearest).abs() < 1e-12 {
                nearest as i64
            } else {
                percent as i64
            }
        })
    }

    fn contains(self, value: i64) -> bool {
        (self.min..=self.max).contains(&value)
    }
}

pub(super) struct EditorGeneralAppearancePage {
    application: Option<Application>,
    settings: Option<SettingsService>,
    view: WeakEntity<SettingsView>,
    keys: RawKeySet,
    register_error: Option<String>,
    baseline: BTreeMap<String, Value>,
    baseline_blink_text: String,
    draft: BTreeMap<String, Value>,
    inputs: [Entity<InputState>; NUMBERS.len()],
    _subscriptions: [Subscription; NUMBERS.len()],
    open_menu: Option<&'static str>,
    menu_focus: FocusHandle,
}

fn keys() -> RawKeySet {
    let mut keys = RawKeySet::new(PREFIX);
    for item in CHECKBOXES {
        keys = keys.bool(item.field, APP, item.default);
    }
    for choice in CHOICES {
        keys = keys.choice(choice.field, APP, choice.values[0], choice.values);
    }
    // IDEA clamps any saved integer on read; the editable field still validates its range.
    keys = keys.int(BLINK_PERIOD.field, APP, BLINK_PERIOD.default);
    for number in [LEVELS, OPACITY] {
        keys = keys.value(
            number.field,
            APP,
            Value::from(number.default),
            move |value| {
                value
                    .as_i64()
                    .filter(|value| number.contains(*value))
                    .map(|_| ())
                    .ok_or_else(|| {
                        format!("Expected an integer from {} to {}", number.min, number.max)
                    })
            },
        );
    }
    keys
}

fn load(keys: &RawKeySet, settings: Option<&SettingsService>) -> BTreeMap<String, Value> {
    let mut values = keys.load_all(settings);
    let period = values
        .get_mut(BLINK_PERIOD.field)
        .expect("registered blink period");
    *period = Value::from(
        period
            .as_i64()
            .unwrap()
            .clamp(BLINK_PERIOD.min, BLINK_PERIOD.max),
    );
    values
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<EditorGeneralAppearancePage> {
    OwnedPage::new(cx, |cx| {
        let settings = init.settings.clone();
        let keys = keys();
        let register_error = keys.register(settings.as_ref()).err();
        let baseline = load(&keys, settings.as_ref());
        let inputs = NUMBERS.map(|number| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(number.format(baseline[number.field].as_i64().unwrap()))
            })
        });
        let subscriptions = inputs.each_ref().map(|input| {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        });
        EditorGeneralAppearancePage {
            application: init.application.clone(),
            settings,
            view: init.view.clone(),
            keys,
            register_error,
            draft: baseline.clone(),
            baseline_blink_text: baseline[BLINK_PERIOD.field].to_string(),
            baseline,
            inputs,
            _subscriptions: subscriptions,
            open_menu: None,
            menu_focus: cx.focus_handle(),
        }
    })
}

fn id(field: &str) -> String {
    elem_id(PAGE, field)
}

fn xml_text(cx: &App, key: &str, english: &'static str, chinese: &'static str) -> SharedString {
    let localized = tr_bundle(cx, "messages.XmlBundle", key);
    if localized.as_ref() != key {
        localized
    } else if crate::api::host::host_application(cx)
        .is_some_and(|application| application.i18n().locale().starts_with("zh"))
    {
        chinese.into()
    } else {
        english.into()
    }
}

fn step_input(
    input: &Entity<InputState>,
    number: Number,
    direction: i64,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |input, cx| {
        if let Some(current) = number.parse(input.value().as_ref()) {
            let next = current
                .saturating_add(direction * number.step)
                .clamp(number.min, number.max);
            input.set_value(number.format(next), window, cx);
        }
    });
}

impl EditorGeneralAppearancePage {
    fn checked(&self, field: &str) -> bool {
        self.draft[field].as_bool() == Some(true)
    }

    fn values_for_apply(&self, cx: &App) -> BTreeMap<String, Value> {
        let mut values = self.draft.clone();
        for (number, input) in NUMBERS.into_iter().zip(&self.inputs) {
            if let Some(value) = number.parse(input.read(cx).value().as_ref()) {
                *values.get_mut(number.field).unwrap() = Value::from(value);
            }
        }
        values
    }

    fn checkbox(
        &self,
        item: &Checkbox,
        y: f32,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let enabled = item.parent.is_none_or(|parent| self.checked(parent));
        let x = if item.parent == Some(WHITESPACE) {
            48.
        } else {
            24.
        };
        let field = item.field;
        widgets::checkbox_row(
            id(field),
            item.text(cx),
            x,
            y,
            self.checked(field),
            enabled,
            style,
            cx.listener(move |page, _, _, cx| {
                let next = !page.checked(field);
                *page.draft.get_mut(field).unwrap() = Value::Bool(next);
                cx.notify();
            }),
        )
    }

    fn combo(
        &self,
        choice: &'static Choice,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.draft[choice.field].as_str().unwrap();
        let label = tr_bundle(cx, BUNDLE, &format!("{}.{}", choice.label_prefix, selected));
        widgets::combo_at_compact(
            id(choice.field),
            label,
            choice.x,
            choice.y,
            choice.width,
            true,
            style,
            cx.listener(move |page, _, window, cx| {
                page.open_menu = (page.open_menu != Some(choice.field)).then_some(choice.field);
                window.focus(&page.menu_focus, cx);
                cx.notify();
            }),
        )
    }

    fn popup(
        &self,
        choice: &'static Choice,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.draft[choice.field].as_str().unwrap();
        let items = choice
            .values
            .iter()
            .map(|value| widgets::MenuItem {
                id: id(&format!("{}-option-{value}", choice.field)),
                label: tr_bundle(cx, BUNDLE, &format!("{}.{value}", choice.label_prefix))
                    .to_string(),
                selected: selected == *value,
            })
            .collect();
        let page = cx.weak_entity();
        widgets::popup_menu(
            id(&format!("{}-menu", choice.field)),
            items,
            choice.x - 7.,
            choice.y + 32.,
            choice.width + 14.,
            style,
            move |index, _, cx| {
                let _ = page.update(cx, |page, cx| {
                    *page.draft.get_mut(choice.field).unwrap() = Value::from(choice.values[index]);
                    page.open_menu = None;
                    cx.notify();
                });
            },
        )
    }

    fn blink_input(&self, style: &Settings) -> AnyElement {
        let enabled = self.checked(BLINK);
        let input = self.inputs[0].clone();
        let element = widgets::input_box(
            id(BLINK_PERIOD.field),
            &input,
            BLINK_PERIOD.field,
            0.,
            0.,
            55.,
            28.,
            enabled,
            style,
        );
        div()
            .absolute()
            .left(px(167.))
            .top(px(29.))
            .w(px(55.))
            .h(px(28.))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if !enabled {
                    return;
                }
                let direction = match event.keystroke.key.as_str() {
                    "up" => 1,
                    "down" => -1,
                    _ => return,
                };
                step_input(&input, BLINK_PERIOD, direction, window, cx);
                cx.stop_propagation();
            })
            .child(element)
            .into_any_element()
    }

    fn spinner(&self, index: usize, y: f32, style: &Settings) -> AnyElement {
        let number = NUMBERS[index];
        let input = &self.inputs[index];
        let up = input.clone();
        let down = input.clone();
        widgets::spinner_at(
            id(number.field),
            input,
            162.,
            y,
            82.,
            self.checked(TAG_TREE),
            style,
            move |window, cx| step_input(&up, number, 1, window, cx),
            move |window, cx| step_input(&down, number, -1, window, cx),
        )
    }

    fn reader_link(&self, style: &Settings, cx: &App) -> AnyElement {
        let comment = tr_bundle(cx, IDE, "checkbox.also.in.reader.mode");
        let (prefix, link) = comment
            .split_once("<a>")
            .and_then(|(prefix, link)| link.strip_suffix("</a>").map(|link| (prefix, link)))
            .unwrap_or(("Also in ", "Reader mode"));
        let view = self.view.clone();
        let link_color = style.link;
        let hover_color = style.link_hover;
        div()
            .absolute()
            .left(px(257.))
            .top(px(653.))
            .h(px(16.))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .text_size(px(12.))
            .line_height(px(15.))
            .child(
                div()
                    .id(id("reader-mode-prefix"))
                    .test_support()
                    .text_color(style.text_secondary)
                    .child(prefix.to_owned()),
            )
            .child(
                div()
                    .id(id("reader-mode-link"))
                    .test_support()
                    .aria_label(link.to_owned())
                    .cursor_pointer()
                    .text_color(link_color)
                    .hover(move |hover| hover.text_color(hover_color))
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.select_page("editor.reader-mode", true, cx)
                        });
                    })
                    .child(link.to_owned()),
            )
            .into_any_element()
    }
}

impl OwnedPageState for EditorGeneralAppearancePage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.inputs.to_vec()
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.draft != self.baseline
            || NUMBERS
                .into_iter()
                .zip(&self.inputs)
                .any(|(number, input)| {
                    let text = input.read(cx).value();
                    if number.field == BLINK_PERIOD.field {
                        text.as_ref() != self.baseline_blink_text.as_str()
                    } else {
                        number.parse(text.as_ref()) != self.baseline[number.field].as_i64()
                    }
                })
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        for (number, input) in NUMBERS.into_iter().zip(&self.inputs) {
            let value = number
                .parse(input.read(cx).value().as_ref())
                .ok_or_else(|| tr_bundle(cx, UI, "please.enter.a.number").to_string())?;
            if !number.contains(value) {
                let (min, max) = if number.decimal {
                    ("0".to_owned(), "1".to_owned())
                } else {
                    (number.min.to_string(), number.max.to_string())
                };
                return Err(tr_bundle_format(
                    cx,
                    UI,
                    "please.enter.a.number.from.0.to.1",
                    &[("0", &min), ("1", &max)],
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
            self.baseline_blink_text = self.inputs[0].read(cx).value().to_string();
            self.draft.clone_from(&self.baseline);
        }
        self.open_menu = None;
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.baseline = load(&self.keys, self.settings.as_ref());
        self.baseline_blink_text = self.baseline[BLINK_PERIOD.field].to_string();
        self.draft.clone_from(&self.baseline);
        self.open_menu = None;
        for (number, input) in NUMBERS.into_iter().zip(&self.inputs) {
            input.update(cx, |input, cx| {
                input.set_value(
                    number.format(self.baseline[number.field].as_i64().unwrap()),
                    window,
                    cx,
                )
            });
        }
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let show_xml = super::product_data::xml_appearance_plugin(cx).is_some_and(|plugin| {
            self.application
                .as_ref()
                .is_none_or(|app| app.is_plugin_enabled(plugin).unwrap_or(true))
        });
        let shift = if show_xml { 0. } else { XML_HEIGHT };
        let height = HEIGHT - shift;
        let mut page = div()
            .id(id("page"))
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(height))
            .track_focus(&self.menu_focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && page.open_menu.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        for (field, key, y) in [
            ("caret", "title.caret", 1.),
            ("code-structure", "title.code.structure", 217.),
            ("presentation", "title.presentation", 393.),
            ("code-assistance", "title.code.assistance", 849. - shift),
        ] {
            page = page.child(
                div()
                    .id(id(field))
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(y))
                    .w_full()
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(style.text)
                    .child(tr_bundle(cx, IDE, key))
                    .child(div().flex_1().h(px(1.)).bg(style.menu_border)),
            );
        }
        for item in CHECKBOXES {
            if item.field == TAG_TREE && !show_xml {
                continue;
            }
            let y = if item.y >= 877. {
                item.y - shift
            } else {
                item.y
            };
            page = page.child(self.checkbox(item, y, style, cx));
        }
        page = page
            .child(self.blink_input(style))
            .child(self.reader_link(style, cx));
        if show_xml {
            let label_color = if self.checked(TAG_TREE) {
                style.text
            } else {
                style.text_disabled
            };
            for (index, y, key, english, chinese) in [
                (
                    1,
                    740.,
                    "settings.levels.to.highlight",
                    "Levels to highlight:",
                    "要高亮显示的级别:",
                ),
                (2, 780., "settings.opacity", "Opacity:", "透明度:"),
            ] {
                page = page
                    .child(widgets::label_box(
                        id(&format!("{}-label", NUMBERS[index].field)),
                        xml_text(cx, key, english, chinese),
                        48.,
                        y,
                        114.,
                        28.,
                        style,
                        label_color,
                        13.,
                    ))
                    .child(self.spinner(index, y, style));
            }
        }
        if self.open_menu.is_some() {
            page = page.child(widgets::popup_backdrop(
                id("menu-backdrop"),
                WIDTH,
                height,
                cx.listener(|page, _, _, cx| {
                    page.open_menu = None;
                    cx.notify();
                }),
            ));
        }
        for choice in CHOICES {
            if self.open_menu == Some(choice.field) {
                page = page.child(
                    div()
                        .absolute()
                        .left(px(choice.x - 1.))
                        .top(px(choice.y - 1.))
                        .w(px(choice.width + 2.))
                        .h(px(30.))
                        .rounded(px(5.))
                        .border_2()
                        .border_color(style.link),
                );
            }
            page = page.child(self.combo(choice, style, cx));
        }
        if let Some(choice) = CHOICES
            .iter()
            .find(|choice| Some(choice.field) == self.open_menu)
        {
            page = page.child(self.popup(choice, style, cx));
        }
        page.into_any_element()
    }
}
