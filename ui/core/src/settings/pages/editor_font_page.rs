//! Application editor fonts, based on IDEA's AppEditorFontOptionsPanel.

use crate::api::design::{Settings, current_mono_font};
use crate::api::kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, TextAlign, WeakEntity, Window, deferred, div, px,
};
use crate::editor::preferences::{EditorFont, FONT_KEY, load_font};
use crate::settings::ui::{SettingsView, controls};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPagesHost, tr_bundle, widgets};

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.font");
const BUNDLE: &str = "messages.ApplicationBundle";
const UI: &str = "messages.UIBundle";
const FIELDS: [NumberField; 3] = [
    NumberField {
        id: "settings-editor-font-size",
        label: "editbox.font.size",
        min: 4.,
        max: 40.,
        step: 1.,
    },
    NumberField {
        id: "settings-editor-font-line-height",
        label: "editbox.line.spacing",
        min: 0.6,
        max: 3.,
        step: 0.1,
    },
    NumberField {
        id: "settings-editor-font-letter-spacing",
        label: "editbox.letter.spacing",
        min: -0.5,
        max: 1.,
        step: 0.01,
    },
];
const WEIGHTS: [(u16, &str); 9] = [
    (100, "Thin"),
    (200, "Extra light"),
    (300, "Light"),
    (400, "Regular"),
    (500, "Medium"),
    (600, "Semibold"),
    (700, "Bold"),
    (800, "Extra bold"),
    (900, "Black"),
];

#[derive(Clone, Copy)]
struct NumberField {
    id: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    step: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Family,
    Fallback,
    Regular,
    Bold,
}

impl Menu {
    fn position(self) -> (f32, f32, f32) {
        match self {
            Self::Family => (90., 28., 276.),
            Self::Regular => (105., 294., 276.),
            Self::Bold => (105., 334., 276.),
            Self::Fallback => (105., 400., 276.),
        }
    }
}

pub(super) struct EditorFontPage {
    defaults: EditorFont,
    baseline: EditorFont,
    draft: EditorFont,
    fields: [Entity<InputState>; 3],
    preview: Entity<EditorState>,
    settings: Option<SettingsService>,
    view: WeakEntity<SettingsView>,
    fonts: Vec<SharedString>,
    expanded: bool,
    menu: Option<Menu>,
    _subscriptions: [Subscription; 3],
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<EditorFontPage> {
    OwnedPage::new(cx, |cx| {
        let defaults = EditorFont::defaults(current_mono_font(cx));
        let settings = init.settings.clone();
        let baseline = settings
            .as_ref()
            .and_then(load_font)
            .unwrap_or_else(|| defaults.clone());
        let values = [
            baseline.size,
            baseline.line_spacing,
            baseline.letter_spacing,
        ];
        let fields = std::array::from_fn(|index| {
            cx.new(|cx| {
                InputState::new(window, cx).default_value(number_text(FIELDS[index], values[index]))
            })
        });
        let subscriptions = [&fields[0], &fields[1], &fields[2]].map(|input| {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        });
        let preview = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(false)
                .soft_wrap(false)
                .default_value("fn example(a: i32, b: i32) -> bool {\n    a + b != 0 && a >= b\n}\n\n// <- -> => !== ===\n// 0123456789 (){}[]")
        });
        EditorFontPage {
            defaults,
            draft: baseline.clone(),
            baseline,
            fields,
            preview,
            settings,
            view: init.view.clone(),
            fonts: Vec::new(),
            expanded: false,
            menu: None,
            _subscriptions: subscriptions,
        }
    })
}

impl EditorFontPage {
    fn values(&self, cx: &App) -> Result<EditorFont, usize> {
        let mut values = [0.; 3];
        for (index, (input, field)) in self.fields.iter().zip(FIELDS).enumerate() {
            values[index] = input
                .read(cx)
                .value()
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|n| (field.min..=field.max).contains(n))
                .ok_or(index)?;
        }
        let mut font = self.draft.clone();
        [font.size, font.line_spacing, font.letter_spacing] = values;
        Ok(font)
    }

    fn set_values(&mut self, values: EditorFont, window: &mut Window, cx: &mut Context<Self>) {
        for ((input, field), value) in self.fields.iter().zip(FIELDS).zip([
            values.size,
            values.line_spacing,
            values.letter_spacing,
        ]) {
            input.update(cx, |input, cx| {
                input.set_value(number_text(field, value), window, cx)
            });
        }
        self.draft = values;
        self.menu = None;
        cx.notify();
    }

    fn toggle_menu(&mut self, name: Menu, cx: &mut Context<Self>) {
        if self.menu == Some(name) {
            self.menu = None;
        } else {
            if self.fonts.is_empty() && matches!(name, Menu::Family | Menu::Fallback) {
                let mut families = cx.text_system().all_font_names();
                families.push(self.defaults.family.clone());
                families.sort_unstable();
                families.dedup();
                self.fonts = families.into_iter().map(Into::into).collect();
            }
            self.menu = Some(name);
        }
        cx.notify();
    }

    fn choice(
        &self,
        menu: Menu,
        id: &'static str,
        label: impl Into<SharedString>,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (x, bottom, width) = menu.position();
        div()
            .absolute()
            .left(px(x))
            .top(px(bottom - 28.))
            .child(controls::combo_box(
                id,
                label,
                None,
                width,
                true,
                style,
                cx.listener(move |page, _, _, cx| page.toggle_menu(menu, cx)),
            ))
            .into_any_element()
    }

    fn popup(&self, menu: Menu, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let (x, y, width) = menu.position();
        let mut choices: Vec<(SharedString, Option<u16>)> = Vec::new();
        match menu {
            Menu::Family | Menu::Fallback => {
                if menu == Menu::Fallback {
                    choices.push((tr_bundle(cx, BUNDLE, "settings.editor.font.none"), None));
                }
                choices.extend(
                    self.fonts
                        .iter()
                        .filter(|family| {
                            menu == Menu::Family || family.as_ref() != self.draft.family
                        })
                        .map(|family| (family.clone(), None)),
                );
            }
            Menu::Regular | Menu::Bold => {
                let text = cx.text_system();
                let mut font = self.draft.font(false);
                let mut seen = std::collections::HashSet::new();
                // Start with the normal or bold face even if other supported weights resolve to it.
                let preferred = if menu == Menu::Bold { 700 } else { 400 };
                for (weight, label) in WEIGHTS
                    .iter()
                    .filter(|(weight, _)| *weight == preferred)
                    .chain(WEIGHTS.iter())
                {
                    font.weight = crate::api::kit::FontWeight(f32::from(*weight));
                    if seen.insert(text.resolve_font(&font)) {
                        choices.push(((*label).into(), Some(*weight)));
                    }
                }
                choices.sort_by_key(|(_, weight)| *weight);
            }
        }
        let pick_none = menu == Menu::Fallback;
        div()
            .id("settings-editor-font-menu")
            .test_support()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .max_h(px(230.))
            .overflow_y_scroll()
            .occlude()
            .p(px(4.))
            .rounded(px(4.))
            .border_1()
            .border_color(style.menu_border)
            .bg(style.menu_bg)
            .children(
                choices
                    .into_iter()
                    .enumerate()
                    .map(|(index, (label, weight))| {
                        let text = label.clone();
                        div()
                            .id(("settings-editor-font-option", index))
                            .test_support()
                            .aria_label(label.clone())
                            .h(px(24.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(style.text)
                            .hover(|item| item.bg(style.row_hover_bg))
                            .cursor_pointer()
                            .child(label)
                            .on_click(cx.listener(move |page, _, _, cx| {
                                match menu {
                                    Menu::Family => {
                                        if text.as_ref() == page.draft.fallback {
                                            page.draft.fallback.clear();
                                        }
                                        if text.as_ref() != page.draft.family {
                                            page.draft.regular_weight = 400;
                                            page.draft.bold_weight = 700;
                                        }
                                        page.draft.family = text.to_string();
                                    }
                                    Menu::Fallback => {
                                        page.draft.fallback = if pick_none && index == 0 {
                                            String::new()
                                        } else {
                                            text.to_string()
                                        }
                                    }
                                    Menu::Regular => {
                                        page.draft.regular_weight = weight.unwrap_or(400)
                                    }
                                    Menu::Bold => page.draft.bold_weight = weight.unwrap_or(700),
                                }
                                page.menu = None;
                                cx.notify();
                            }))
                    }),
            )
            .into_any_element()
    }
}

fn number_text(field: NumberField, value: f32) -> String {
    let mut text = value.to_string();
    let minimum_digits = if field.step < 0.1 { 2 } else { 1 };
    let digits = text
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    if digits < minimum_digits {
        if digits == 0 {
            text.push('.');
        }
        text.extend(std::iter::repeat_n('0', minimum_digits - digits));
    }
    text
}

fn font_sample(font: &EditorFont, bold: bool, text: &'static str, style: &Settings) -> AnyElement {
    let row = font.style(
        div()
            .flex()
            .flex_none()
            .px(px(8.))
            .whitespace_nowrap()
            .text_color(style.text),
        bold,
    );
    if font.letter_spacing == 0. {
        return row.child(text).into_any_element();
    }
    let spacing = px(font.size * font.letter_spacing);
    row.children(
        text.chars()
            .map(|letter| div().flex_none().mr(spacing).child(letter.to_string())),
    )
    .into_any_element()
}

fn input_at(
    field: NumberField,
    state: &Entity<InputState>,
    xy: (f32, f32),
    style: &Settings,
    cx: &App,
) -> AnyElement {
    let label = tr_bundle(cx, BUNDLE, field.label);
    let step_state = state.clone();
    let input = Input::new(state)
        .aria_label(label)
        .cleanable(false)
        .focus_bordered(false)
        .w_full()
        .px(px(5.))
        .rounded(px(4.))
        .text_align(TextAlign::Right)
        .bg(style.input_bg)
        .border_color(style.input_border)
        .text_color(style.text)
        .text_size(px(13.));
    div()
        .id(field.id)
        .test_support()
        .absolute()
        .left(px(xy.0))
        .top(px(xy.1))
        .w(px(if field.step < 0.1 { 64. } else { 48. }))
        .h(px(28.))
        .child(crate::api::kit::Styled::h(input, px(28.)))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let step = match event.keystroke.key.as_str() {
                "up" => field.step,
                "down" => -field.step,
                _ => return,
            };
            step_state.update(cx, |input, cx| {
                if let Ok(value) = input.value().trim().parse::<f32>()
                    && value.is_finite()
                {
                    let next = ((value + step).clamp(field.min, field.max) * 100.).round() / 100.;
                    input.set_value(number_text(field, next), window, cx);
                }
            });
            cx.stop_propagation();
        })
        .into_any_element()
}

impl OwnedPageState for EditorFontPage {
    const PAGE_ID: &'static str = "editor.font";
    const KEY_PREFIX: &'static str = PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(596.);

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.fields.to_vec()
    }
    fn is_dirty(&self, cx: &App) -> bool {
        self.values(cx).as_ref() != Ok(&self.baseline)
    }
    fn validate(&self, cx: &App) -> Result<(), String> {
        self.values(cx).map(|_| ()).map_err(|index| {
            let label = tr_bundle(cx, BUNDLE, FIELDS[index].label);
            format!(
                "{label} {} ({}–{})",
                tr_bundle(cx, UI, "please.enter.a.number"),
                FIELDS[index].min,
                FIELDS[index].max
            )
        })
    }
    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let Ok(value) = self.values(cx) else {
            return Vec::new();
        };
        if value == self.baseline {
            return Vec::new();
        }
        let raw = if value == self.defaults {
            Value::Null
        } else {
            json!(value)
        };
        vec![(FONT_KEY.into(), SettingScope::Application, raw)]
    }
    fn mark_saved(&mut self, cx: &App) {
        if let Ok(value) = self.values(cx) {
            self.baseline = value;
        }
        self.menu = None;
    }
    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.baseline = self
            .settings
            .as_ref()
            .and_then(load_font)
            .unwrap_or_else(|| self.defaults.clone());
        self.set_values(self.baseline.clone(), window, cx);
    }
    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let preview_font = self.values(cx).unwrap_or_else(|_| self.baseline.clone());
        let view = self.view.clone();
        let restored = tr_bundle(cx, BUNDLE, "settings.editor.font.restored.defaults");
        let defaults_selected = self.values(cx).as_ref() == Ok(&self.defaults);
        let label =
            |id, text, x, y| widgets::label_box(id, text, x, y, 196., 16., style, style.text, 13.);
        let mut root = div()
            .id("settings-editor-font-page")
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.));
        root = root
            .child(label(
                "settings-editor-font-family-label",
                tr_bundle(cx, BUNDLE, "primary.font"),
                0.,
                6.,
            ))
            .child(self.choice(
                Menu::Family,
                "settings-editor-font-family",
                self.draft.family.clone(),
                style,
                cx,
            ))
            .child(label(
                "settings-editor-font-size-label",
                tr_bundle(cx, BUNDLE, FIELDS[0].label),
                0.,
                45.,
            ))
            .child(label(
                "settings-editor-font-line-height-label",
                tr_bundle(cx, BUNDLE, FIELDS[1].label),
                148.,
                45.,
            ))
            .child(label(
                "settings-editor-font-letter-spacing-label",
                tr_bundle(cx, BUNDLE, FIELDS[2].label),
                0.,
                84.,
            ));
        for ((field, state), xy) in
            FIELDS
                .into_iter()
                .zip(&self.fields)
                .zip([(90., 39.), (224., 39.), (90., 78.)])
        {
            root = root.child(input_at(field, state, xy, style, cx));
        }
        root = root.child(widgets::checkbox_row(
            "settings-editor-font-ligatures",
            tr_bundle(cx, BUNDLE, "use.ligatures"),
            0.,
            125.,
            self.draft.ligatures,
            true,
            style,
            cx.listener(|page, _, _, cx| {
                page.draft.ligatures = !page.draft.ligatures;
                cx.notify();
            }),
        ));
        let reader = tr_bundle(cx, BUNDLE, "comment.use.ligatures.with.reader.mode");
        let (before, link, after) = reader
            .split_once("<a>")
            .and_then(|(before, tail)| {
                tail.split_once("</a>")
                    .map(|(link, after)| (before, link, after))
            })
            .unwrap_or(("", reader.as_ref(), ""));
        root = root
            .child(
                div()
                    .absolute()
                    .top(px(162.))
                    .flex()
                    .text_size(px(12.))
                    .text_color(style.text_secondary)
                    .child(before.to_owned())
                    .child(
                        div()
                            .id("settings-editor-font-reader-mode")
                            .test_support()
                            .text_color(style.link)
                            .cursor_pointer()
                            .child(link.to_owned())
                            .on_click(move |_, window, cx| {
                                let _ = view.update(cx, |view, cx| {
                                    view.follow_link("editor.reader-mode", window, cx)
                                });
                            }),
                    )
                    .child(after.to_owned()),
            )
            .when(!defaults_selected, |root| {
                root.child(
                    div()
                        .id("settings-editor-font-restore")
                        .test_support()
                        .absolute()
                        .top(px(190.))
                        .text_size(px(13.))
                        .child(restored)
                        .text_color(style.link)
                        .cursor_pointer()
                        .on_click(cx.listener(|page, _, window, cx| {
                            page.set_values(page.defaults.clone(), window, cx)
                        })),
                )
            })
            .child(
                div()
                    .id("settings-editor-font-typography")
                    .test_support()
                    .absolute()
                    .top(px(235.))
                    .w(px(366.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(13.))
                    .text_color(style.text)
                    .child(format!(
                        "{} {}",
                        if self.expanded { "⌄" } else { "›" },
                        tr_bundle(cx, BUNDLE, "settings.editor.font.typography.settings")
                    ))
                    .child(div().flex_1().h(px(1.)).bg(style.menu_border))
                    .cursor_pointer()
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.expanded = !page.expanded;
                        page.menu = None;
                        cx.notify();
                    })),
            );
        if self.expanded {
            let name = |value| {
                WEIGHTS
                    .iter()
                    .find(|(weight, _)| *weight == value)
                    .map_or("Regular", |(_, name)| *name)
            };
            let fallback = if self.draft.fallback.is_empty() {
                tr_bundle(cx, BUNDLE, "settings.editor.font.none")
            } else {
                self.draft.fallback.clone().into()
            };
            root = root
                .child(label(
                    "settings-editor-font-main-label",
                    tr_bundle(cx, BUNDLE, "settings.editor.font.main.weight"),
                    24.,
                    272.,
                ))
                .child(self.choice(
                    Menu::Regular,
                    "settings-editor-font-main-weight",
                    name(self.draft.regular_weight),
                    style,
                    cx,
                ))
                .child(label(
                    "settings-editor-font-bold-label",
                    tr_bundle(cx, BUNDLE, "settings.editor.font.bold.weight"),
                    24.,
                    312.,
                ))
                .child(self.choice(
                    Menu::Bold,
                    "settings-editor-font-bold-weight",
                    name(self.draft.bold_weight),
                    style,
                    cx,
                ))
                .child(label(
                    "settings-editor-font-fallback-label",
                    tr_bundle(cx, BUNDLE, "secondary.font"),
                    24.,
                    378.,
                ))
                .child(self.choice(
                    Menu::Fallback,
                    "settings-editor-font-fallback-family",
                    fallback,
                    style,
                    cx,
                ));
        }
        let alphabet = "abcdefghijklmnopqrstuvwxyz";
        let symbols = "0O 1Il  !=  ->  []{}";
        root = root.child(
            div()
                .id("settings-editor-font-preview")
                .test_support()
                .absolute()
                .left(px(393.))
                .right_0()
                .top_0()
                .bottom_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .border_l_1()
                .border_color(style.menu_border)
                .child(font_sample(&preview_font, false, alphabet, style))
                .child(font_sample(&preview_font, false, symbols, style))
                .child(font_sample(&preview_font, true, alphabet, style))
                .child(font_sample(&preview_font, true, symbols, style))
                .child(div().flex_1().min_h_0().child(preview_font.style(
                    Editor::new(&self.preview).bordered(false).size_full(),
                    false,
                )))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(4.))
                        .text_size(px(12.))
                        .text_color(style.text_muted)
                        .child(tr_bundle(cx, BUNDLE, "settings.editor.font.preview.hint")),
                ),
        );
        if let Some(menu) = self.menu {
            root = root
                .child(
                    deferred(widgets::popup_backdrop(
                        "settings-editor-font-menu-backdrop",
                        596.,
                        540.,
                        cx.listener(|page, _, _, cx| {
                            page.menu = None;
                            cx.notify();
                        }),
                    ))
                    .with_priority(1),
                )
                .child(deferred(self.popup(menu, style, cx)).with_priority(2));
        }
        root.into_any_element()
    }
}
