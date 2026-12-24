//! Editor > Intentions: application preferences for registered stable action IDs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::editor_intentions::{EDITOR_INTENTION_EP, IntentionDescriptor};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use crate::api::design::{Settings, current_mono_font};
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::component::scroll::{Scrollbar, ScrollbarMode};
use crate::api::kit::component::{Icon, IconName};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div, px, relative,
};
use crate::settings::ui::SettingsPageChrome;
use crate::settings::ui::controls::{CheckState, checkbox_box_state};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, raw_keys::RawKeySet, widgets};

const PAGE: &str = "editor.intentions";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.intentions");
const DISABLED: &str = "ignored_actions";
const APP: SettingScope = SettingScope::Application;
const ROW: f32 = 24.;
const DESCRIPTION_HEIGHT: f32 = 135.;
const EXPAND: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="m5 6 3-3 3 3m-6 4 3 3 3-3" fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const COLLAPSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="m5 3 3 3 3-3m-6 10 3-3 3 3" fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const RIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8" viewBox="0 0 8 8"><path d="m2 1 3 3-3 3" fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

fn id(field: &str) -> String {
    format!("settings-editor-intentions-{field}")
}

#[derive(Clone)]
enum Node {
    Group(Vec<String>),
    Action(Rc<IntentionDescriptor>),
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Group(a), Self::Group(b)) => a == b,
            (Self::Action(a), Self::Action(b)) => a.id == b.id,
            _ => false,
        }
    }
}

impl Node {
    fn matches(&self, action: &IntentionDescriptor) -> bool {
        match self {
            Self::Group(path) => action.category_path.starts_with(path),
            Self::Action(item) => item.id == action.id,
        }
    }

    fn title(&self) -> &str {
        match self {
            Self::Group(path) => path.last().map_or("", String::as_str),
            Self::Action(action) => &action.family,
        }
    }

    fn element_suffix(&self) -> String {
        match self {
            Self::Group(path) => format!("group-{}", path.join("/")),
            Self::Action(action) => format!("action-{}", action.id),
        }
    }
}

#[derive(Default)]
struct Expansion {
    collapsed: bool,
    exceptions: BTreeSet<Vec<String>>,
}

impl Expansion {
    fn open(&self, path: &[String]) -> bool {
        self.collapsed == self.exceptions.contains(path)
    }

    fn toggle(&mut self, path: Vec<String>) {
        if !self.exceptions.remove(&path) {
            self.exceptions.insert(path);
        }
    }
}

type Catalog = Rc<[Rc<IntentionDescriptor>]>;

#[derive(Default)]
struct CatalogCache {
    revision: Option<u64>,
    items: Catalog,
}

struct IntentionsPage {
    application: Option<Application>,
    settings: Option<SettingsService>,
    keys: RawKeySet,
    registration_error: Option<String>,
    catalog: RefCell<CatalogCache>,
    // Only explicit changes. Unavailable IDs and changes made outside this page are preserved.
    edits: BTreeMap<String, bool>,
    filter: Entity<InputState>,
    _filter_subscription: Subscription,
    selection: Option<Node>,
    expansion: Expansion,
    filtered_expansion: Expansion,
    tree_focus: FocusHandle,
    tree_scroll: ScrollHandle,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let settings = init
            .application
            .as_ref()
            .map(|app| app.settings_service().clone())
            .or_else(|| init.settings.clone());
        let keys = RawKeySet::new(PREFIX).value(DISABLED, APP, json!([]), |value| {
            value
                .as_array()
                .is_some_and(|items| {
                    items
                        .iter()
                        .all(|item| item.as_str().is_some_and(|id| !id.trim().is_empty()))
                })
                .then_some(())
                .ok_or_else(|| "Expected a list of nonempty intention IDs".to_string())
        });
        let registration_error = keys.register(settings.as_ref()).err();
        let filter = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(
            &filter,
            |page: &mut IntentionsPage, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    page.filtered_expansion = Expansion::default();
                    cx.notify();
                }
            },
        );
        IntentionsPage {
            application: init.application.clone(),
            settings,
            keys,
            registration_error,
            catalog: RefCell::default(),
            edits: BTreeMap::new(),
            filter,
            _filter_subscription: subscription,
            selection: None,
            expansion: Expansion::default(),
            filtered_expansion: Expansion::default(),
            tree_focus: cx.focus_handle(),
            tree_scroll: ScrollHandle::new(),
        }
    })
}

impl IntentionsPage {
    fn catalog(&self) -> Catalog {
        let mut cache = self.catalog.borrow_mut();
        if let Some(app) = &self.application {
            let extensions = app.extensions();
            let revision = extensions.revision();
            if cache.revision != Some(revision) {
                let entries = extensions.items(&EDITOR_INTENTION_EP);
                let mut ids = BTreeSet::new();
                let mut items: Vec<_> = entries
                    .iter()
                    .filter_map(|entry| {
                        let descriptor = &entry.value;
                        (!descriptor.id.trim().is_empty() && ids.insert(descriptor.id.as_str()))
                            .then(|| Rc::clone(descriptor))
                    })
                    .collect();
                items.sort_by(|a, b| {
                    a.category_path
                        .cmp(&b.category_path)
                        .then(a.family.cmp(&b.family))
                });
                cache.items = items.into();
                cache.revision = Some(revision);
            }
        }
        Rc::clone(&cache.items)
    }

    fn saved_value(&self) -> Value {
        self.keys
            .spec(DISABLED)
            .expect("intention preference schema")
            .load(self.settings.as_ref())
    }

    fn disabled(&self, saved: &BTreeSet<&str>, id: &str) -> bool {
        self.edits
            .get(id)
            .copied()
            .unwrap_or_else(|| saved.contains(id))
    }

    fn check_state(
        &self,
        saved: &BTreeSet<&str>,
        catalog: &[Rc<IntentionDescriptor>],
        node: &Node,
    ) -> CheckState {
        if let Node::Action(action) = node {
            return if self.disabled(saved, &action.id) {
                CheckState::Off
            } else {
                CheckState::On
            };
        }
        let mut on = false;
        let mut off = false;
        for action in catalog.iter().filter(|action| node.matches(action)) {
            if self.disabled(saved, &action.id) {
                off = true;
            } else {
                on = true;
            }
            if on && off {
                return CheckState::Partial;
            }
        }
        if on { CheckState::On } else { CheckState::Off }
    }

    fn toggle(&mut self, node: &Node) {
        let catalog = self.catalog();
        let value = self.saved_value();
        let saved = saved_ids(&value);
        // A mixed group can be enabled with one click; the next click disables all.
        let disabled = self.check_state(&saved, &catalog, node) == CheckState::On;
        for action in catalog.iter().filter(|action| node.matches(action)) {
            if saved.contains(action.id.as_str()) == disabled {
                self.edits.remove(&action.id);
            } else {
                self.edits.insert(action.id.clone(), disabled);
            }
        }
    }

    fn filtered(&self, cx: &App) -> bool {
        !self.filter.read(cx).value().trim().is_empty()
    }

    fn expansion_mut(&mut self, cx: &App) -> &mut Expansion {
        if self.filtered(cx) {
            &mut self.filtered_expansion
        } else {
            &mut self.expansion
        }
    }

    fn row(
        &self,
        row: &Row,
        selected: bool,
        check: CheckState,
        style: &Settings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let node = &row.node;
        let group = matches!(node, Node::Group(_));
        let suffix = node.element_suffix();
        let row_node = node.clone();
        let check_node = node.clone();
        let title = node.title().to_owned();
        let arrow = div().w(px(19.)).h_full().flex_none().flex().items_center();
        let arrow = if let Node::Group(path) = node {
            let path = path.clone();
            arrow
                .id(id(&format!("fold-{suffix}")))
                .test_support()
                .cursor_pointer()
                .on_click(cx.listener(move |page, _, window, cx| {
                    cx.stop_propagation();
                    window.focus(&page.tree_focus, cx);
                    page.expansion_mut(cx).toggle(path.clone());
                    page.selection = Some(Node::Group(path.clone()));
                    cx.notify();
                }))
                .child(
                    Icon::default()
                        .data(if row.open {
                            widgets::CHEVRON_8_SVG
                        } else {
                            RIGHT
                        })
                        .size(px(8.))
                        .text_color(style.text_secondary),
                )
                .into_any_element()
        } else {
            arrow.into_any_element()
        };
        div()
            .id(id(&suffix))
            .aria_label(title.clone())
            .test_support()
            .flex()
            .items_center()
            .h(px(ROW))
            .flex_none()
            .w_full()
            .pl(px(4. + 19. * row.depth as f32))
            .rounded(px(4.))
            .when(selected, |row| row.bg(style.menu_border))
            .when(!selected, |row| row.hover(|row| row.bg(style.row_hover_bg)))
            .on_click(cx.listener(
                move |page, event: &crate::api::kit::ClickEvent, window, cx| {
                    window.focus(&page.tree_focus, cx);
                    if event.click_count() == 2 {
                        match &row_node {
                            Node::Group(path) => page.expansion_mut(cx).toggle(path.clone()),
                            Node::Action(_) => page.toggle(&row_node),
                        }
                    }
                    page.selection = Some(row_node.clone());
                    cx.notify();
                },
            ))
            .child(arrow)
            .child(checkbox_box_state(
                id(&format!("check-{suffix}")),
                check,
                self.registration_error.is_none(),
                style,
                cx.listener(move |page, _, window, cx| {
                    cx.stop_propagation();
                    window.focus(&page.tree_focus, cx);
                    page.toggle(&check_node);
                    page.selection = Some(check_node.clone());
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .ml(px(9.))
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .whitespace_nowrap()
                    .text_color(style.text)
                    .when(group, |label| label.font_weight(FontWeight::BOLD))
                    .child(title),
            )
            .into_any_element()
    }
}

fn saved_ids(value: &Value) -> BTreeSet<&str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

struct Row {
    node: Node,
    depth: usize,
    open: bool,
}

fn matches_query(action: &IntentionDescriptor, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let family = action.family.to_lowercase();
    let category = action.category_path.join(" ").to_lowercase();
    let description = action
        .description
        .as_deref()
        .unwrap_or_default()
        .to_lowercase();
    query.split('"').enumerate().all(|(index, part)| {
        let hit = |word: &str| {
            family.contains(word) || category.contains(word) || description.contains(word)
        };
        if index % 2 == 0 {
            part.split_whitespace().all(hit)
        } else {
            hit(part)
        }
    })
}

fn visible_rows(
    catalog: &[Rc<IntentionDescriptor>],
    query: &str,
    expansion: &Expansion,
) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut previous_path: &[String] = &[];
    for action in catalog.iter().filter(|action| matches_query(action, query)) {
        let path = &action.category_path;
        let mut hidden = false;
        for depth in 0..path.len() {
            let group = &path[..=depth];
            let open = expansion.open(group);
            if !previous_path.starts_with(group) {
                rows.push(Row {
                    node: Node::Group(group.to_vec()),
                    depth,
                    open,
                });
            }
            if !open {
                hidden = true;
                break;
            }
        }
        if !hidden {
            rows.push(Row {
                node: Node::Action(Rc::clone(action)),
                depth: path.len(),
                open: false,
            });
        }
        previous_path = path;
    }
    rows
}

impl OwnedPageState for IntentionsPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CUSTOM_CHROME: bool = true;

    fn chrome(&self, _: &Settings, _: &mut Context<Self>) -> SettingsPageChrome {
        SettingsPageChrome {
            toolbar: None,
            owns_scrolling: true,
        }
    }

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.filter.clone()]
    }

    fn is_dirty(&self, _: &App) -> bool {
        if self.edits.is_empty() {
            return false;
        }
        let value = self.saved_value();
        let saved = saved_ids(&value);
        self.edits
            .iter()
            .any(|(id, disabled)| saved.contains(id.as_str()) != *disabled)
    }

    fn validate(&self, _: &App) -> Result<(), String> {
        self.registration_error.clone().map_or(Ok(()), Err)
    }

    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        if self.edits.is_empty() {
            return Vec::new();
        }
        let baseline = self.saved_value();
        let mut disabled = saved_ids(&baseline);
        let mut changed = false;
        for (id, checked_off) in &self.edits {
            changed |= if *checked_off {
                disabled.insert(id)
            } else {
                disabled.remove(id.as_str())
            };
        }
        if !changed {
            return Vec::new();
        }
        self.keys.build_updates(
            &BTreeMap::from([(DISABLED.to_owned(), json!(disabled))]),
            &BTreeMap::from([(DISABLED.to_owned(), baseline)]),
        )
    }

    fn mark_saved(&mut self, _: &App) {
        self.edits.clear();
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.edits.clear();
        self.selection = None;
        self.expansion = Expansion::default();
        self.filtered_expansion = Expansion::default();
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let catalog = self.catalog();
        let query = self.filter.read(cx).value().trim().to_lowercase();
        let expansion = if query.is_empty() {
            &self.expansion
        } else {
            &self.filtered_expansion
        };
        let rows = visible_rows(&catalog, &query, expansion);
        let selected = self
            .selection
            .as_ref()
            .and_then(|selection| rows.iter().position(|row| row.node == *selection))
            .unwrap_or(0);
        let current = rows.get(selected).map(|row| &row.node);
        let chinese = self
            .application
            .as_ref()
            .is_none_or(|app| app.i18n().locale().starts_with("zh"));
        let details = render_details(current, catalog.is_empty(), chinese, style, cx);
        let value = self.saved_value();
        let saved = saved_ids(&value);
        let rendered_rows: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                self.row(
                    row,
                    selected == index,
                    self.check_state(&saved, &catalog, &row.node),
                    style,
                    cx,
                )
            })
            .collect();
        let has_groups = rows.iter().any(|row| matches!(row.node, Node::Group(_)));
        let tree = div()
            .id(id("tree"))
            .test_support()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .border_1()
            .border_color(style.border)
            .overflow_hidden()
            .track_focus(&self.tree_focus)
            .on_key_down(cx.listener(move |page, event: &KeyDownEvent, _, cx| {
                let Some(row) = rows.get(selected) else {
                    return;
                };
                match event.keystroke.key.as_str() {
                    "space" if page.registration_error.is_none() => {
                        page.toggle(&row.node);
                        page.selection = Some(row.node.clone());
                    }
                    "up" if selected > 0 => page.selection = Some(rows[selected - 1].node.clone()),
                    "down" if selected + 1 < rows.len() => {
                        page.selection = Some(rows[selected + 1].node.clone())
                    }
                    "left" | "right" => {
                        let Node::Group(path) = &row.node else {
                            return;
                        };
                        if row.open != (event.keystroke.key == "right") {
                            page.expansion_mut(cx).toggle(path.clone());
                            page.selection = Some(row.node.clone());
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                div()
                    .id(id("tree-scroll"))
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&self.tree_scroll)
                    .px(px(1.))
                    .pt(px(4.))
                    .child(div().flex().flex_col().w_full().children(rendered_rows)),
            )
            .child(Scrollbar::vertical(&self.tree_scroll).mode(ScrollbarMode::Always))
            .child(Scrollbar::horizontal(&self.tree_scroll).mode(ScrollbarMode::Always));
        let search_label = if chinese { "搜索" } else { "Search" };
        div()
            .id(id("page"))
            .test_support()
            .flex()
            .flex_1()
            .min_h_0()
            .mx(px(10.))
            .mt(px(9.))
            .mb(px(10.))
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .h(px(34.))
                            .pl(px(69.))
                            .pr(px(3.))
                            .pt(px(1.))
                            .children(
                                [
                                    (
                                        false,
                                        "expand",
                                        if chinese {
                                            "全部展开"
                                        } else {
                                            "Expand All"
                                        },
                                        EXPAND,
                                        8.,
                                    ),
                                    (
                                        true,
                                        "collapse",
                                        if chinese {
                                            "全部收起"
                                        } else {
                                            "Collapse All"
                                        },
                                        COLLAPSE,
                                        34.,
                                    ),
                                ]
                                .into_iter()
                                .map(
                                    |(collapsed, name, label, icon, x)| {
                                        widgets::icon_button(
                                            id(name),
                                            label,
                                            icon,
                                            x,
                                            3.,
                                            24.,
                                            24.,
                                            16.,
                                            has_groups,
                                            style,
                                            cx.listener(move |page, _, _, cx| {
                                                *page.expansion_mut(cx) = Expansion {
                                                    collapsed,
                                                    ..Expansion::default()
                                                };
                                                cx.notify();
                                            }),
                                        )
                                    },
                                ),
                            )
                            .child(
                                div()
                                    .id(id("search"))
                                    .test_support()
                                    .w_full()
                                    .h(px(28.))
                                    .child(
                                        Input::new(&self.filter)
                                            .aria_label(search_label.to_owned())
                                            .cleanable(false)
                                            .focus_bordered(false)
                                            .w_full()
                                            .h(px(28.))
                                            .bg(style.input_bg)
                                            .border_color(style.input_border)
                                            .text_color(style.text)
                                            .text_size(px(13.))
                                            .rounded(px(4.))
                                            .prefix(
                                                Icon::new(IconName::Search)
                                                    .size(px(16.))
                                                    .text_color(style.icon),
                                            ),
                                    ),
                            ),
                    )
                    .child(tree),
            )
            .child(details)
            .into_any_element()
    }
}

fn render_details(
    node: Option<&Node>,
    catalog_empty: bool,
    chinese: bool,
    style: &Settings,
    cx: &App,
) -> AnyElement {
    let mut details = div()
        .id(id("details"))
        .test_support()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .text_size(px(13.))
        .line_height(px(17.))
        .text_color(style.text);
    let (description, examples) = match node {
        Some(Node::Group(path)) => {
            let name = path.last().map_or("", String::as_str);
            (
                if chinese {
                    format!(
                        "您已选择{name}意图组。\n点击复选框，即可启用或禁用此组中的所有意图。\n要显示特定意图的详细信息，请在组内选择该意图。"
                    )
                } else {
                    format!(
                        "You have selected the {name} intention group.\nUse the checkbox to enable or disable all intentions in this group.\nSelect an intention in the group to see its details."
                    )
                },
                None,
            )
        }
        Some(Node::Action(action)) => (
            action.description.clone().unwrap_or_default(),
            action.examples.as_ref(),
        ),
        None => {
            let (state, title, hint) = match (catalog_empty, chinese) {
                (true, true) => (
                    "no-providers",
                    "没有可配置的意图",
                    "当前没有提供者注册可在此处配置的编辑器意图。",
                ),
                (true, false) => (
                    "no-providers",
                    "No configurable intentions are available",
                    "No providers have registered editor intentions that can be configured here.",
                ),
                (false, true) => (
                    "no-results",
                    "没有匹配的意图",
                    "更改或清除搜索条件以查看可用的意图。",
                ),
                (false, false) => (
                    "no-results",
                    "No intentions match your search",
                    "Change or clear the search to see available intentions.",
                ),
            };
            return details
                .child(
                    div()
                        .id(id(state))
                        .test_support()
                        .aria_label(title)
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(div().text_color(style.text_secondary).child(hint)),
                )
                .into_any_element();
        }
    };
    if !description.is_empty() || examples.is_some() {
        let description = SharedString::from(description);
        details = details.child(
            div()
                .id(id("description"))
                .aria_label(description.clone())
                .test_support()
                .when(examples.is_some(), |pane| {
                    pane.flex_none().h(px(DESCRIPTION_HEIGHT))
                })
                .when(examples.is_none(), |pane| pane.flex_1().min_h_0())
                .overflow_y_scroll()
                .child(description),
        );
    }
    if let Some(examples) = examples {
        let font = current_mono_font(cx);
        details = details
            .child(div().h(px(1.)).flex_none().bg(style.border))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(preview(
                        "before",
                        if chinese { "之前:" } else { "Before:" },
                        &examples.before,
                        &font,
                        Some(0.49),
                        style,
                    ))
                    .child(preview(
                        "after",
                        if chinese { "之后:" } else { "After:" },
                        &examples.after,
                        &font,
                        None,
                        style,
                    )),
            );
    }
    details.into_any_element()
}

fn preview(
    field: &str,
    heading: &str,
    code: &str,
    font: &str,
    height_share: Option<f32>,
    style: &Settings,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .when_some(height_share, |pane, share| {
            pane.flex_none().h(relative(share))
        })
        .min_h_0()
        .pt(px(13.))
        .gap(px(7.))
        .child(heading.to_owned())
        .child(
            div()
                .id(id(field))
                .aria_label(code.to_owned())
                .test_support()
                .flex_1()
                .min_h(px(0.))
                .border_1()
                .border_color(style.border)
                .overflow_scroll()
                .font_family(font.to_owned())
                .children(code.lines().enumerate().map(|(index, line)| {
                    div()
                        .flex()
                        .h(px(22.))
                        .line_height(px(22.))
                        .whitespace_nowrap()
                        .child(
                            div()
                                .w(px(28.))
                                .flex_none()
                                .pl(px(7.))
                                .border_r_1()
                                .border_color(style.border)
                                .text_color(style.text_secondary)
                                .child((index + 1).to_string()),
                        )
                        .child(div().pl(px(3.)).child(line.to_owned()))
                })),
        )
        .into_any_element()
}
