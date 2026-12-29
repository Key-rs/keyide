//! The Community inlay settings panel uses a split checkbox tree and selection details.
//! Inline LSP hints and declaration-level Code Vision have independent groups.

use std::collections::BTreeMap;

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use crate::api::kit::component::{Icon, IconName};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, FocusHandle, InteractiveElement as _, IntoElement as _,
    KeyDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, WeakEntity, Window, div, px, relative,
};
use crate::api::settings::ui::controls::{self, CheckState};
use crate::design::Settings;
use crate::settings::schema::{
    CODE_VISION_AUTHORS_KEY, CODE_VISION_USAGES_KEY, INLAY_HINTS_PREFIX, LSP_OTHER_HINTS_KEY,
    LSP_PARAMETER_HINTS_KEY, LSP_TYPE_HINTS_KEY,
};
use crate::settings::ui::{SettingsPageChrome, SettingsView};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState, show_message};
use super::raw_keys::RawKeySet;
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, tr_bundle, widgets};

const PAGE: &str = "editor.inlay-hints";
const LAST_VIEWED: &str = "last_viewed_kind";
const BUNDLE: &str = "messages.ApplicationBundle";
const APP_SCOPE: SettingScope = SettingScope::Application;

type Values = BTreeMap<String, Value>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Node {
    Lsp,
    Parameters,
    Types,
    Other,
    CodeVision,
    Usages,
    Authors,
}

impl Node {
    const ALL: [Self; 7] = [
        Self::Lsp,
        Self::Parameters,
        Self::Types,
        Self::Other,
        Self::CodeVision,
        Self::Usages,
        Self::Authors,
    ];

    fn children(self) -> &'static [Self] {
        match self {
            Self::Lsp => &[Self::Parameters, Self::Types, Self::Other],
            Self::CodeVision => &[Self::Usages, Self::Authors],
            _ => &[],
        }
    }

    fn parent(self) -> Option<Self> {
        match self {
            Self::Parameters | Self::Types | Self::Other => Some(Self::Lsp),
            Self::Usages | Self::Authors => Some(Self::CodeVision),
            _ => None,
        }
    }

    fn expansion_index(self) -> usize {
        usize::from(self == Self::CodeVision)
    }

    fn id(self) -> &'static str {
        match self {
            Self::Lsp => "lsp",
            Self::Parameters => "parameters",
            Self::Types => "types",
            Self::Other => "other",
            Self::CodeVision => "code-vision",
            Self::Usages => "usages",
            Self::Authors => "authors",
        }
    }

    fn field(self) -> Option<&'static str> {
        let key = match self {
            Self::Lsp | Self::CodeVision => return None,
            Self::Parameters => LSP_PARAMETER_HINTS_KEY,
            Self::Types => LSP_TYPE_HINTS_KEY,
            Self::Other => LSP_OTHER_HINTS_KEY,
            Self::Usages => CODE_VISION_USAGES_KEY,
            Self::Authors => CODE_VISION_AUTHORS_KEY,
        };
        Some(&key[INLAY_HINTS_PREFIX.len() + 1..])
    }

    fn label(self, cx: &App) -> SharedString {
        let (key, fallback) = match self {
            Self::Lsp => return "Language server hints".into(),
            Self::Parameters => ("settings.hints.group.parameters", "Parameter names"),
            Self::Types => ("settings.hints.group.types", "Types"),
            Self::Other => ("settings.hints.group.other", "Other"),
            Self::CodeVision => ("settings.hints.group.code.vision", "Code Vision"),
            Self::Usages => return vision_text(cx, "用法", "Usages"),
            Self::Authors => ("settings.hints.group.code.author", "Code author"),
        };
        bundle_text(cx, key, fallback)
    }

    fn description(self, cx: &App) -> SharedString {
        let (key, fallback) = match self {
            Self::Lsp => return "Show inline hints supplied by the active language server when it supports inlay hints.".into(),
            Self::Parameters => (
                "settings.hints.group.parameters.description",
                "Help you pass correct arguments by showing parameter names at call sites.",
            ),
            Self::Types => (
                "settings.hints.group.types.description",
                "Provide type information where it is not explicit.",
            ),
            Self::Other => return "Show language server hints that are not classified as parameter names or types.".into(),
            Self::CodeVision => ("settings.hints.new.group.code.vision.description", "Show information above declarations."),
            Self::Usages => return vision_text(cx, "显示符号引用次数。点击可查看并跳转到引用。", "Show symbol reference counts. Click to see and navigate to usages."),
            Self::Authors => return vision_text(cx, "根据版本控制记录显示声明中负责最多行的作者。", "Show the author with the most committed lines in a declaration, based on version control annotations."),
        };
        bundle_text(cx, key, fallback)
    }
}

fn vision_text(cx: &App, zh: &'static str, en: &'static str) -> SharedString {
    if crate::host::host_application(cx).is_none_or(|app| app.i18n().locale().starts_with("zh")) {
        zh.into()
    } else {
        en.into()
    }
}

fn bundle_text(cx: &App, key: &str, fallback: &'static str) -> SharedString {
    let text = tr_bundle(cx, BUNDLE, key);
    if text.as_ref() == key {
        fallback.into()
    } else {
        text
    }
}

fn load(keys: &RawKeySet, settings: Option<&SettingsService>) -> Values {
    keys.specs()
        .map(|spec| {
            let value = settings
                .and_then(|settings| settings.get_raw_in(&spec.key, spec.scope).ok().flatten())
                .unwrap_or_else(|| spec.default.clone());
            (spec.field.clone(), value)
        })
        .collect()
}

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let settings = init
            .application
            .as_ref()
            .map(|app| app.settings_service().clone())
            .or_else(|| init.settings.clone());
        let keys = Node::ALL
            .into_iter()
            .filter_map(Node::field)
            .fold(RawKeySet::new(INLAY_HINTS_PREFIX), |keys, field| {
                keys.bool(field, APP_SCOPE, true)
            });
        let view_keys = RawKeySet::new(INLAY_HINTS_PREFIX).choice(
            LAST_VIEWED,
            APP_SCOPE,
            "",
            &["", "parameters", "types", "other", "usages", "authors"],
        );
        let register_error = keys
            .register(settings.as_ref())
            .and_then(|()| view_keys.register(settings.as_ref()))
            .err();
        let last_viewed_key = view_keys.key_of(LAST_VIEWED);
        let selected = settings
            .as_ref()
            .and_then(|settings| {
                settings
                    .get_raw_in(&last_viewed_key, APP_SCOPE)
                    .ok()
                    .flatten()
            })
            .and_then(|value| {
                Node::ALL
                    .into_iter()
                    .find(|node| node.field().is_some() && Some(node.id()) == value.as_str())
            });
        let saved = load(&keys, settings.as_ref());
        let mut expanded = [false; 2];
        if let Some(parent) = selected.and_then(Node::parent) {
            expanded[parent.expansion_index()] = true;
        }
        InlayHintsPage {
            keys,
            draft: saved.clone(),
            saved,
            settings,
            register_error,
            last_viewed_key,
            selected,
            expanded,
            focus: cx.focus_handle(),
            view: init.view.clone(),
        }
    })
}

struct InlayHintsPage {
    keys: RawKeySet,
    draft: Values,
    saved: Values,
    settings: Option<SettingsService>,
    register_error: Option<String>,
    last_viewed_key: String,
    selected: Option<Node>,
    expanded: [bool; 2],
    focus: FocusHandle,
    view: WeakEntity<SettingsView>,
}

impl InlayHintsPage {
    fn check_state(&self, node: Node) -> CheckState {
        let checked = |field: &str| self.draft[field] == Value::Bool(true);
        if let Some(field) = node.field() {
            return if checked(field) {
                CheckState::On
            } else {
                CheckState::Off
            };
        }
        let enabled = node
            .children()
            .iter()
            .copied()
            .filter_map(Node::field)
            .filter(|field| checked(field))
            .count();
        match enabled {
            0 => CheckState::Off,
            n if n == node.children().len() => CheckState::On,
            _ => CheckState::Partial,
        }
    }

    fn toggle(&mut self, node: Node, cx: &mut Context<Self>) {
        let value = Value::Bool(self.check_state(node) != CheckState::On);
        if let Some(field) = node.field() {
            *self.draft.get_mut(field).expect("registered hint kind") = value;
        } else {
            for field in node.children().iter().filter_map(|child| child.field()) {
                *self.draft.get_mut(field).expect("registered hint kind") = value.clone();
            }
        }
        cx.notify();
    }

    fn select(&mut self, node: Node, cx: &mut Context<Self>) {
        if self.selected == Some(node) {
            return;
        }
        let previous_id = self
            .selected
            .filter(|node| node.field().is_some())
            .map(Node::id);
        self.selected = Some(node);
        let new_id = node.field().map(|_| node.id());
        if previous_id != new_id
            && let Some(settings) = &self.settings
            && let Err(error) = settings.set_raw(
                &self.last_viewed_key,
                APP_SCOPE,
                Value::String(new_id.unwrap_or_default().to_owned()),
            )
        {
            show_message(&self.view, &error.to_string(), cx);
        }
        cx.notify();
    }

    fn is_expanded(&self, group: Node) -> bool {
        self.expanded[group.expansion_index()]
    }

    fn visible(&self) -> impl Iterator<Item = Node> + '_ {
        Node::ALL
            .into_iter()
            .filter(|node| node.parent().is_none_or(|group| self.is_expanded(group)))
    }

    fn change_expansion(&mut self, group: Node, expanded: bool, cx: &mut Context<Self>) {
        self.expanded[group.expansion_index()] = expanded;
        if !expanded && self.selected.and_then(Node::parent) == Some(group) {
            self.select(group, cx);
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let selected = self.selected.unwrap_or(Node::Lsp);
        match event.keystroke.key.as_str() {
            "space" if self.selected.is_some() => self.toggle(selected, cx),
            "left" => {
                if let Some(group) = selected.parent() {
                    self.select(group, cx);
                } else {
                    self.change_expansion(selected, false, cx);
                }
            }
            "right" if !selected.children().is_empty() => {
                if self.is_expanded(selected) {
                    self.select(selected.children()[0], cx);
                } else {
                    self.change_expansion(selected, true, cx);
                }
            }
            "up" | "down" if self.selected.is_none() => self.select(Node::Lsp, cx),
            "up" | "down" => {
                let target = if event.keystroke.key == "up" {
                    self.visible().take_while(|node| *node != selected).last()
                } else {
                    self.visible().skip_while(|node| *node != selected).nth(1)
                };
                if let Some(target) = target {
                    self.select(target, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn row(&self, node: Node, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let root = node.parent().is_none();
        let expanded = self.is_expanded(node);
        let selected = self.selected == Some(node);
        let text = node.label(cx);
        let chevron = div()
            .size(px(16.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center();
        let chevron = if root {
            chevron
                .id(elem_id(PAGE, &format!("{}-chevron", node.id())))
                .test_support()
                .aria_label(if expanded { "Collapse" } else { "Expand" })
                .cursor_pointer()
                .on_click(cx.listener(move |page, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    page.focus.focus(window, cx);
                    page.change_expansion(node, !page.is_expanded(node), cx);
                }))
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size(px(12.))
                    .text_color(s.icon),
                )
                .into_any_element()
        } else {
            chevron.into_any_element()
        };
        div()
            .id(elem_id(PAGE, &format!("row-{}", node.id())))
            .test_support()
            .aria_label(text.clone())
            .flex()
            .items_center()
            .flex_none()
            .h(px(widgets::ROW_HEIGHT))
            .pl(px(if root { 11. } else { 29. }))
            .gap(px(8.))
            .cursor_pointer()
            .when(selected, |this| this.bg(s.row_selected_bg))
            .when(!selected, |this| {
                this.hover(|style| style.bg(s.row_hover_bg))
            })
            .on_click(cx.listener(move |page, _: &ClickEvent, window, cx| {
                page.focus.focus(window, cx);
                page.select(node, cx);
            }))
            .child(chevron)
            .child(controls::checkbox_box_state(
                elem_id(PAGE, &format!("{}-checkbox", node.id())),
                self.check_state(node),
                true,
                s,
                cx.listener(move |page, _, window, cx| {
                    cx.stop_propagation();
                    page.focus.focus(window, cx);
                    page.toggle(node, cx);
                }),
            ))
            .child(text)
            .into_any_element()
    }
}

impl OwnedPageState for InlayHintsPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = INLAY_HINTS_PREFIX;
    const CUSTOM_CHROME: bool = true;

    fn chrome(&self, _: &Settings, _: &mut Context<Self>) -> SettingsPageChrome {
        SettingsPageChrome {
            toolbar: None,
            owns_scrolling: true,
        }
    }

    fn is_dirty(&self, _: &App) -> bool {
        self.draft != self.saved
    }

    fn validate(&self, _: &App) -> Result<(), String> {
        self.register_error.clone().map_or(Ok(()), Err)
    }

    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        self.keys.build_updates(&self.draft, &self.saved)
    }

    fn mark_saved(&mut self, _: &App) {
        self.saved.clone_from(&self.draft);
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.saved = load(&self.keys, self.settings.as_ref());
        self.draft.clone_from(&self.saved);
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let tree = div()
            .id(elem_id(PAGE, "tree-box"))
            .test_support()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|page, event, _, cx| page.key_down(event, cx)))
            .w(relative(0.445))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .overflow_y_scroll()
            .pt(px(4.))
            .border_1()
            .border_color(s.border)
            .children(self.visible().map(|node| self.row(node, s, cx)));
        div()
            .id(elem_id(PAGE, "page"))
            .test_support()
            .flex()
            .flex_1()
            .min_h_0()
            .mx(px(16.))
            .mt(px(9.))
            .mb(px(16.))
            .text_size(px(widgets::TEXT_SIZE))
            .line_height(px(widgets::TEXT_LINE_HEIGHT))
            .text_color(s.text)
            .child(tree)
            .child(
                div()
                    .id(elem_id(PAGE, "right-panel"))
                    .test_support()
                    .min_w_0()
                    .flex_1()
                    .pl(px(10.))
                    .when_some(self.selected, |this, node| {
                        let description = node.description(cx);
                        this.child(
                            div()
                                .id(elem_id(PAGE, "description"))
                                .test_support()
                                .aria_label(description.clone())
                                .child(description),
                        )
                    }),
            )
            .into_any_element()
    }
}
