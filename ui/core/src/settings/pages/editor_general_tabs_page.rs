//! Editor > General > Editor Tabs (IDEA `EditorTabsConfigurable`, New UI).

use std::collections::BTreeMap;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};
use crate::settings::ui::controls;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::{
    PageInitContext, SettingsPagesHost, raw_keys::RawKeySet, tr_bundle, tr_bundle_format, widgets,
};
use gpui_kit::prelude::FluentBuilder as _;

const PAGE: &str = "editor.general.tabs";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.general.tabs");
const APPLICATION: SettingScope = SettingScope::Application;
const BUNDLE: &str = "messages.ApplicationBundle";
const UI: &str = "messages.UIBundle";
const WIDTH: f32 = 582.;
const HEIGHT: f32 = 950.;
const INDENT: f32 = 24.;
const ORDER_LINE: f32 = 461.;
const OPENING_LINE: f32 = ORDER_LINE + 107.;
const CLOSING_LINE: f32 = OPENING_LINE + 116.;
const MIN_LIMIT: i64 = 1;
const MAX_LIMIT: i64 = 100;

const PLACEMENT: &str = "editor_tab_placement";
const ONE_ROW: &str = "scroll_tab_layout_in_editor";
const SCROLL_TABS: &str = "hide_tabs_if_needed";
const SHOW_CLOSE: &str = "show_close_button";
const CLOSE_RIGHT: &str = "close_tab_button_on_the_right";
const SORT: &str = "sort_tabs_alphabetically";
const KEEP_SORTED: &str = "always_keep_tabs_alphabetically_sorted";
const LIMIT: &str = "editor_tab_limit";
const CLOSE_UNCHANGED: &str = "close_non_modified_files_first";
const ACTIVE_RIGHT: &str = "active_right_editor_on_close";
const ACTIVE_MRU: &str = "active_mru_editor_on_close";

struct Checkbox {
    id: &'static str,
    key: &'static str,
    label: &'static str,
    checked_by_default: bool,
    inverted: bool,
}

const PINNED: Checkbox = Checkbox {
    id: "pinned-separate-row",
    key: "show_pinned_tabs_in_a_separate_row",
    label: "checkbox.show.pinned.tabs.in.a.separate.row",
    checked_by_default: false,
    inverted: false,
};
const VISIBLE_TAB_CHECKS: [Checkbox; 5] = [
    Checkbox {
        id: "show-file-icon",
        key: "show_file_icon_in_tabs",
        label: "checkbox.show.file.icon.in.editor.tabs",
        checked_by_default: true,
        inverted: false,
    },
    Checkbox {
        id: "show-file-extension",
        key: "hide_known_extension_in_tabs",
        label: "checkbox.show.file.extension.in.editor.tabs",
        checked_by_default: true,
        inverted: true,
    },
    Checkbox {
        id: "show-directory",
        key: "show_directory_for_non_unique_filenames",
        label: "checkbox.show.directory.for.non.unique.files",
        checked_by_default: true,
        inverted: false,
    },
    Checkbox {
        id: "mark-modified",
        key: "mark_modified_tabs_with_asterisk",
        label: "checkbox.mark.modified.tabs",
        checked_by_default: false,
        inverted: false,
    },
    Checkbox {
        id: "show-tooltips",
        key: "show_tabs_tooltips",
        label: "checkbox.show.tabs.tooltips",
        checked_by_default: true,
        inverted: false,
    },
];
const SORT_TABS: Checkbox = Checkbox {
    id: "sort-alphabetically",
    key: SORT,
    label: "checkbox.sort.tabs.alphabetically",
    checked_by_default: false,
    inverted: false,
};
const OPEN_AT_END: Checkbox = Checkbox {
    id: "open-at-end",
    key: "open_tabs_at_the_end",
    label: "checkbox.open.new.tabs.at.the.end",
    checked_by_default: false,
    inverted: false,
};
const PREVIEW: Checkbox = Checkbox {
    id: "preview-tab",
    key: "open_in_preview_tab_if_possible",
    label: "checkbox.smart.tab.preview",
    checked_by_default: false,
    inverted: false,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Top,
    Left,
    Bottom,
    Right,
    None,
}

impl Position {
    const ALL: [Self; 5] = [Self::Top, Self::Left, Self::Bottom, Self::Right, Self::None];

    fn id(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Left => "left",
            Self::Bottom => "bottom",
            Self::Right => "right",
            Self::None => "none",
        }
    }

    fn label(self, cx: &App) -> SharedString {
        let key = match self {
            Self::Top => "combobox.tab.placement.top",
            Self::Left => "combobox.tab.placement.left",
            Self::Bottom => "combobox.tab.placement.bottom",
            Self::Right => "combobox.tab.placement.right",
            Self::None => "combobox.tab.placement.none",
        };
        tr_bundle(cx, BUNDLE, key)
    }

    fn placement(values: &BTreeMap<String, Value>) -> Self {
        Self::ALL
            .into_iter()
            .find(|position| values[PLACEMENT].as_str() == Some(position.id()))
            .expect("registered tab placement")
    }

    fn close_button(values: &BTreeMap<String, Value>) -> Self {
        if !flag(values, SHOW_CLOSE) {
            Self::None
        } else if flag(values, CLOSE_RIGHT) {
            Self::Right
        } else {
            Self::Left
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activate {
    Left,
    Right,
    Recent,
}

impl Activate {
    fn load(values: &BTreeMap<String, Value>) -> Self {
        if flag(values, ACTIVE_MRU) {
            Self::Recent
        } else if flag(values, ACTIVE_RIGHT) {
            Self::Right
        } else {
            Self::Left
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Placement,
    CloseButton,
}

impl Menu {
    fn id(self) -> &'static str {
        match self {
            Self::Placement => "placement",
            Self::CloseButton => "close-button",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Placement => "combobox.editor.tab.placement",
            Self::CloseButton => "tabs.close.button.placement",
        }
    }

    fn geometry(self) -> (f32, f32, f32) {
        match self {
            Self::Placement => (158., 28., 110.),
            Self::CloseButton => (158., 392., 86.),
        }
    }

    fn options(self) -> &'static [Position] {
        match self {
            Self::Placement => &Position::ALL,
            Self::CloseButton => &[Position::Left, Position::Right, Position::None],
        }
    }
}

pub(super) struct EditorGeneralTabsPage {
    settings: Option<SettingsService>,
    keys: RawKeySet,
    register_error: Option<String>,
    baseline: BTreeMap<String, Value>,
    draft: BTreeMap<String, Value>,
    close_button: Position,
    activate: Activate,
    limit: Entity<InputState>,
    menu: Option<Menu>,
    _limit_changes: Subscription,
}

fn id(field: &str) -> String {
    elem_id(PAGE, field)
}

fn flag(values: &BTreeMap<String, Value>, field: &str) -> bool {
    values[field].as_bool().expect("registered boolean setting")
}

fn set(values: &mut BTreeMap<String, Value>, field: &str, value: impl Into<Value>) {
    *values.get_mut(field).expect("registered tab setting") = value.into();
}

fn valid_limit(value: i64) -> bool {
    (MIN_LIMIT..=MAX_LIMIT).contains(&value)
}

fn keys() -> RawKeySet {
    let mut keys = RawKeySet::new(PREFIX)
        .push(
            PLACEMENT,
            APPLICATION,
            Value::from(Position::Top.id()),
            |value| {
                Position::ALL
                    .iter()
                    .any(|position| value.as_str() == Some(position.id()))
                    .then_some(())
                    .ok_or_else(|| {
                        "Expected a tab placement: top, left, bottom, right or none".to_string()
                    })
            },
        )
        .push(LIMIT, APPLICATION, Value::from(30), |value| {
            value
                .as_i64()
                .filter(|value| valid_limit(*value))
                .map(|_| ())
                .ok_or_else(|| format!("Expected an integer from {MIN_LIMIT} to {MAX_LIMIT}"))
        });
    for (field, default) in [
        (ONE_ROW, true),
        (SCROLL_TABS, true),
        (SHOW_CLOSE, true),
        (CLOSE_RIGHT, true),
        (KEEP_SORTED, false),
        (CLOSE_UNCHANGED, false),
        (ACTIVE_RIGHT, false),
        (ACTIVE_MRU, false),
    ] {
        keys = keys.bool(field, APPLICATION, default);
    }
    for field in VISIBLE_TAB_CHECKS
        .into_iter()
        .chain([PINNED, SORT_TABS, OPEN_AT_END, PREVIEW])
    {
        keys = keys.bool(
            field.key,
            APPLICATION,
            field.checked_by_default ^ field.inverted,
        );
    }
    keys
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<EditorGeneralTabsPage> {
    OwnedPage::new(cx, |cx| {
        let settings = init.settings.clone();
        let keys = keys();
        let register_error = keys.register(settings.as_ref()).err();
        let baseline = keys.load_all(settings.as_ref());
        let limit =
            cx.new(|cx| InputState::new(window, cx).default_value(baseline[LIMIT].to_string()));
        let limit_changes = cx.subscribe(&limit, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        EditorGeneralTabsPage {
            settings,
            keys,
            register_error,
            close_button: Position::close_button(&baseline),
            activate: Activate::load(&baseline),
            limit,
            draft: baseline.clone(),
            baseline,
            menu: None,
            _limit_changes: limit_changes,
        }
    })
}

impl EditorGeneralTabsPage {
    fn limit_value(&self, cx: &App) -> Option<i64> {
        self.limit.read(cx).value().trim().parse().ok()
    }

    fn values_for_apply(&self, limit: i64) -> BTreeMap<String, Value> {
        let mut values = self.draft.clone();
        set(&mut values, LIMIT, limit);
        // The combo setter changes visibility without overwriting the side when selecting None.
        if self.close_button != Position::close_button(&self.baseline) {
            let visible = self.close_button != Position::None;
            set(&mut values, SHOW_CLOSE, visible);
            if visible {
                set(
                    &mut values,
                    CLOSE_RIGHT,
                    self.close_button == Position::Right,
                );
            }
        }
        if self.activate != Activate::load(&self.baseline) {
            set(&mut values, ACTIVE_RIGHT, self.activate == Activate::Right);
            set(&mut values, ACTIVE_MRU, self.activate == Activate::Recent);
        }
        if flag(&self.baseline, SORT) && !flag(&values, SORT) {
            set(&mut values, KEEP_SORTED, false);
        }
        values
    }

    fn checkbox(
        &self,
        field: &Checkbox,
        y: f32,
        enabled: bool,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = field.key;
        widgets::checkbox_row(
            id(field.id),
            tr_bundle(cx, BUNDLE, field.label),
            INDENT,
            y,
            flag(&self.draft, key) ^ field.inverted,
            enabled,
            style,
            cx.listener(move |page, _, _, cx| {
                let next = !flag(&page.draft, key);
                set(&mut page.draft, key, next);
                cx.notify();
            }),
        )
    }

    fn menu_value(&self, menu: Menu) -> Position {
        match menu {
            Menu::Placement => Position::placement(&self.draft),
            Menu::CloseButton => self.close_button,
        }
    }

    fn combo(
        &self,
        menu: Menu,
        enabled: bool,
        style: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (x, y, width) = menu.geometry();
        let label = format!("{}:", tr_bundle(cx, BUNDLE, menu.label()));
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(widgets::label_box(
                id(&format!("{}-label", menu.id())),
                label,
                INDENT,
                y,
                x - INDENT - 6.,
                widgets::CONTROL_HEIGHT,
                style,
                if enabled {
                    style.text
                } else {
                    style.text_disabled
                },
                widgets::TEXT_SIZE,
            ))
            .child(widgets::combo_at_compact(
                id(menu.id()),
                self.menu_value(menu).label(cx),
                x,
                y,
                width,
                enabled,
                style,
                cx.listener(move |page, _, _, cx| {
                    page.menu = if page.menu == Some(menu) {
                        None
                    } else {
                        Some(menu)
                    };
                    cx.notify();
                }),
            ))
            .into_any_element()
    }

    fn popup(&self, menu: Menu, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let (x, y, width) = menu.geometry();
        let selected = self.menu_value(menu);
        let options = menu.options();
        let items = options
            .iter()
            .map(|&position| widgets::MenuItem {
                id: id(&format!("{}-option-{}", menu.id(), position.id())),
                label: position.label(cx).to_string(),
                selected: position == selected,
            })
            .collect();
        let page = cx.entity().downgrade();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(widgets::popup_backdrop(
                id("menu-backdrop"),
                WIDTH,
                HEIGHT,
                cx.listener(|page, _, _, cx| {
                    page.menu = None;
                    cx.notify();
                }),
            ))
            .child(widgets::popup_menu(
                id(&format!("{}-menu", menu.id())),
                items,
                x,
                y + widgets::CONTROL_HEIGHT,
                width,
                style,
                move |index, _, cx| {
                    let _ = page.update(cx, |page, cx| {
                        let position = options[index];
                        match menu {
                            Menu::Placement => set(&mut page.draft, PLACEMENT, position.id()),
                            Menu::CloseButton => page.close_button = position,
                        }
                        page.menu = None;
                        cx.notify();
                    });
                },
            ))
            .into_any_element()
    }
}

fn radio_text(cx: &App, key: &str) -> SharedString {
    let label = tr_bundle(cx, BUNDLE, key);
    match label
        .strip_prefix("<html>")
        .and_then(|label| label.strip_suffix("</html>"))
    {
        Some(plain) => plain.to_owned().into(),
        None => label,
    }
}

fn heading(cx: &App, style: &Settings, field: &str, label: &str, line_y: f32) -> AnyElement {
    let label = tr_bundle(cx, BUNDLE, label);
    div()
        .id(id(field))
        .test_support()
        .aria_label(label.clone())
        .absolute()
        .left_0()
        .top(px(line_y - 8.))
        .w_full()
        .h(px(16.))
        .flex()
        .items_center()
        .child(controls::section_header(label, style))
        .into_any_element()
}

fn group_label(cx: &App, style: &Settings, field: &str, label: &str, y: f32) -> AnyElement {
    widgets::group_title(id(field), tr_bundle(cx, BUNDLE, label), INDENT, y, style)
}

impl OwnedPageState for EditorGeneralTabsPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.limit.clone()]
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.baseline != self.draft
            || self.close_button != Position::close_button(&self.baseline)
            || self.activate != Activate::load(&self.baseline)
            || self.limit_value(cx) != self.baseline[LIMIT].as_i64()
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        let limit = self
            .limit_value(cx)
            .ok_or_else(|| tr_bundle(cx, UI, "please.enter.a.number").to_string())?;
        if !valid_limit(limit) {
            return Err(tr_bundle_format(
                cx,
                UI,
                "please.enter.a.number.from.0.to.1",
                &[("0", &MIN_LIMIT.to_string()), ("1", &MAX_LIMIT.to_string())],
            )
            .to_string());
        }
        Ok(())
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        let limit = self
            .limit_value(cx)
            .expect("tab limit validated before applying");
        self.keys
            .build_updates(&self.values_for_apply(limit), &self.baseline)
    }

    fn mark_saved(&mut self, cx: &App) {
        if self.is_dirty(cx) {
            let limit = self
                .limit_value(cx)
                .expect("tab limit validated before applying");
            self.baseline = self.values_for_apply(limit);
            self.draft.clone_from(&self.baseline);
        }
        self.menu = None;
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.baseline = self.keys.load_all(self.settings.as_ref());
        self.draft.clone_from(&self.baseline);
        self.close_button = Position::close_button(&self.baseline);
        self.activate = Activate::load(&self.baseline);
        self.menu = None;
        self.limit.update(cx, |input, cx| {
            input.set_value(self.baseline[LIMIT].to_string(), window, cx);
        });
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let placement = Position::placement(&self.draft);
        let horizontal = matches!(placement, Position::Top | Position::Bottom);
        let visible = placement != Position::None;
        let one_row = flag(&self.draft, ONE_ROW);
        let limit_label = tr_bundle(cx, BUNDLE, "editbox.tab.limit");
        let limit = Input::new(&self.limit)
            .aria_label(limit_label.clone())
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .rounded(px(4.))
            .bg(style.input_bg)
            .border_color(style.input_border)
            .text_color(style.text)
            .text_size(px(13.));
        div()
            .id(id("page"))
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .children(
                [
                    ("appearance-header", "group.tab.appearance", 8.),
                    ("order-header", "group.tab.order", ORDER_LINE),
                    ("opening-header", "group.tab.opening.policy", OPENING_LINE),
                    ("closing-header", "group.tab.closing.policy", CLOSING_LINE),
                ]
                .map(|(field, label, y)| heading(cx, style, field, label, y)),
            )
            .child(self.combo(Menu::Placement, true, style, cx))
            .child(group_label(
                cx,
                style,
                "show-in-header",
                "button.group.title.show.tabs.in",
                68.,
            ))
            .children(
                [
                    (
                        "one-row",
                        "radio.one.row",
                        ONE_ROW,
                        true,
                        2.,
                        93.,
                        horizontal,
                    ),
                    (
                        "scroll-panel",
                        "radio.scroll.tabs.panel",
                        SCROLL_TABS,
                        true,
                        3.,
                        122.,
                        horizontal && one_row,
                    ),
                    (
                        "squeeze-tabs",
                        "radio.squeeze.tabs",
                        SCROLL_TABS,
                        false,
                        3.,
                        151.,
                        horizontal && one_row,
                    ),
                    (
                        "multiple-rows",
                        "radio.multiple.rows",
                        ONE_ROW,
                        false,
                        2.,
                        180.,
                        horizontal,
                    ),
                    (
                        "close-unchanged",
                        "radio.close.non.modified.files.first",
                        CLOSE_UNCHANGED,
                        true,
                        2.,
                        CLOSING_LINE + 85.,
                        true,
                    ),
                    (
                        "close-unused",
                        "radio.close.less.frequently.used.files",
                        CLOSE_UNCHANGED,
                        false,
                        2.,
                        CLOSING_LINE + 114.,
                        true,
                    ),
                ]
                .map(|(field, label, key, value, indent, y, enabled)| {
                    widgets::radio_row(
                        id(field),
                        tr_bundle(cx, BUNDLE, label),
                        indent * INDENT,
                        y,
                        flag(&self.draft, key) == value,
                        enabled,
                        style,
                        cx.listener(move |page, _, _, cx| {
                            set(&mut page.draft, key, value);
                            cx.notify();
                        }),
                    )
                }),
            )
            // The IDEA advanced setting that gates this checkbox is on by default.
            .child(self.checkbox(&PINNED, 209., horizontal, style, cx))
            .children(
                VISIBLE_TAB_CHECKS.iter().enumerate().map(|(i, field)| {
                    self.checkbox(field, 238. + 29. * i as f32, visible, style, cx)
                }),
            )
            .child(self.combo(Menu::CloseButton, visible, style, cx))
            .child(self.checkbox(&SORT_TABS, ORDER_LINE + 20., true, style, cx))
            .child(self.checkbox(&OPEN_AT_END, ORDER_LINE + 49., true, style, cx))
            .child(self.checkbox(&PREVIEW, OPENING_LINE + 20., true, style, cx))
            .child(widgets::comment_block(
                id("preview-tab-help"),
                tr_bundle(cx, BUNDLE, "checkbox.smart.tab.preview.inline.help"),
                2. * INDENT,
                OPENING_LINE + 43.,
                420.,
                30.,
                style,
            ))
            .child(
                div()
                    .absolute()
                    .left(px(INDENT))
                    .top(px(CLOSING_LINE + 20.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .id(id("tab-limit-label"))
                            .test_support()
                            .aria_label(limit_label.clone())
                            .min_w(px(53.))
                            .text_size(px(widgets::TEXT_SIZE))
                            .line_height(px(widgets::TEXT_LINE_HEIGHT))
                            .text_color(style.text)
                            .whitespace_nowrap()
                            .child(limit_label),
                    )
                    .child(
                        div()
                            .id(id("tab-limit"))
                            .test_support()
                            .w(px(44.))
                            .h(px(widgets::CONTROL_HEIGHT))
                            .child(crate::api::kit::Styled::h(
                                limit,
                                px(widgets::CONTROL_HEIGHT),
                            )),
                    ),
            )
            .child(group_label(
                cx,
                style,
                "exceed-limit-label",
                "label.when.number.of.opened.editors.exceeds.tab.limit",
                CLOSING_LINE + 60.,
            ))
            .child(group_label(
                cx,
                style,
                "activate-label",
                "label.when.closing.active.editor",
                CLOSING_LINE + 151.,
            ))
            .children(
                [
                    (
                        "activate-left",
                        "radio.activate.left.neighbouring.tab",
                        Activate::Left,
                    ),
                    (
                        "activate-right",
                        "radio.activate.right.neighbouring.tab",
                        Activate::Right,
                    ),
                    (
                        "activate-mru",
                        "radio.activate.most.recently.opened.tab",
                        Activate::Recent,
                    ),
                ]
                .into_iter()
                .enumerate()
                .map(|(index, (field, label, activate))| {
                    widgets::radio_row(
                        id(field),
                        radio_text(cx, label),
                        2. * INDENT,
                        CLOSING_LINE + 176. + 29. * index as f32,
                        self.activate == activate,
                        true,
                        style,
                        cx.listener(move |page, _, _, cx| {
                            page.activate = activate;
                            cx.notify();
                        }),
                    )
                }),
            )
            .when_some(self.menu, |this, menu| {
                this.child(self.popup(menu, style, cx))
            })
            .into_any_element()
    }
}
