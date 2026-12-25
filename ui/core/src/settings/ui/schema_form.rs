//! 通用 SchemaForm 页面实现（SET-3）：复用 `SettingsOptionsModel` 的字段/选项、
//! 校验、重置、Apply 与搜索能力，由统一设置壳按 factory_key 渲染与持久化。

use std::cell::RefCell;
use std::collections::BTreeMap;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::settings_pages::{SettingsField, SettingsFieldKind};
use keyide_platform::ui::settings::{
    SettingsOptionControl, SettingsOptionDescriptor, SettingsOptionValue,
};

use crate::design::Settings;
use crate::settings::options::{OptionSearchHit, SettingsOptionsModel};
use crate::settings::ui::SettingsView;
use crate::settings::ui::controls;
use crate::settings::ui::factory::SCHEMA_FORM_FACTORY_KEY;
use crate::settings::ui::forms::{field_row, paragraph};
use crate::settings::ui::tree::{NodeKind, TreeNode};

/// 将配置页的 schema 字段转换为选项级描述符。
pub fn options_from_fields(
    fields: &[SettingsField],
    scope: SettingScope,
) -> Vec<SettingsOptionDescriptor> {
    fields
        .iter()
        .map(|field| {
            let (control, default) = match &field.kind {
                SettingsFieldKind::Text => (
                    SettingsOptionControl::Text,
                    SettingsOptionValue::Text(String::new()),
                ),
                SettingsFieldKind::Boolean => (
                    SettingsOptionControl::CheckBox,
                    SettingsOptionValue::Bool(false),
                ),
                SettingsFieldKind::Integer => (
                    SettingsOptionControl::Integer {
                        min: -1_000_000_000,
                        max: 1_000_000_000,
                    },
                    SettingsOptionValue::Int(0),
                ),
                SettingsFieldKind::Choice(choices) => {
                    let values: Vec<String> =
                        choices.iter().map(|choice| (*choice).to_string()).collect();
                    if values.is_empty() {
                        (
                            SettingsOptionControl::Text,
                            SettingsOptionValue::Text(String::new()),
                        )
                    } else {
                        (
                            SettingsOptionControl::ComboBox(values.clone()),
                            SettingsOptionValue::Text(values[0].clone()),
                        )
                    }
                }
            };
            SettingsOptionDescriptor::new(field.key.clone(), field.label.clone(), control, default)
                .with_description(field.description.clone())
                .with_scope(scope)
                .with_persist_key(field.key.clone())
        })
        .collect()
}

fn needs_input(control: &SettingsOptionControl) -> bool {
    matches!(
        control,
        SettingsOptionControl::Text
            | SettingsOptionControl::Password
            | SettingsOptionControl::Integer { .. }
            | SettingsOptionControl::Path
    )
}

struct SchemaFormPageState {
    model: SettingsOptionsModel,
    inputs: BTreeMap<String, Entity<InputState>>,
}

impl SchemaFormPageState {
    fn is_dirty(&self, cx: &App) -> bool {
        self.model.options().iter().any(|state| {
            let Some(input) = self.inputs.get(&state.descriptor.id) else {
                return state.is_dirty();
            };
            let text = input.read(cx).value();
            match &state.saved {
                SettingsOptionValue::Text(saved) => text.as_ref() != saved.as_str(),
                SettingsOptionValue::Int(saved) => text.trim().parse::<i64>() != Ok(*saved),
                SettingsOptionValue::Bool(_) => state.is_dirty(),
            }
        })
    }

    fn input_text(&self, id: &str, cx: &App) -> Option<String> {
        self.inputs
            .get(id)
            .map(|input| input.read(cx).value().to_string())
    }

    fn sync_inputs(&mut self, cx: &App) -> Result<(), (String, String)> {
        let mut updates = Vec::new();
        for state in self.model.options() {
            if !needs_input(&state.descriptor.control) {
                continue;
            }
            let Some(text) = self.input_text(&state.descriptor.id, cx) else {
                continue;
            };
            let value = match &state.descriptor.control {
                SettingsOptionControl::Integer { .. } => {
                    let trimmed = text.trim();
                    match trimmed.parse::<i64>() {
                        Ok(number) => SettingsOptionValue::Int(number),
                        Err(_) => {
                            return Err((
                                state.descriptor.id.clone(),
                                format!(
                                    "字段“{}”需要整数，当前为 {text:?}",
                                    state.descriptor.label
                                ),
                            ));
                        }
                    }
                }
                _ => SettingsOptionValue::Text(text),
            };
            updates.push((state.descriptor.id.clone(), value));
        }
        for (id, value) in updates {
            self.model
                .set_value(&id, value)
                .map_err(|message| (id.clone(), message))?;
        }
        Ok(())
    }

    fn sync_inputs_from_model(&self, window: &mut Window, cx: &mut Context<SettingsView>) {
        for state in self.model.options() {
            let Some(input) = self.inputs.get(&state.descriptor.id) else {
                continue;
            };
            let text = state.value.display_text();
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }
}

/// 单行渲染快照（避免渲染期间持有模型借用）。
#[derive(Clone)]
pub struct SchemaFormRowSnapshot {
    pub id: String,
    pub label: String,
    pub description: String,
    pub control: SettingsOptionControl,
    pub value_text: String,
    pub value_bool: bool,
    pub enabled: bool,
    pub error: Option<String>,
    pub input: Option<Entity<InputState>>,
}

/// 一页 SchemaForm 渲染快照。
#[derive(Clone)]
pub struct SchemaFormSnapshot {
    pub page_id: String,
    pub rows: Vec<SchemaFormRowSnapshot>,
    pub error: Option<String>,
}

fn page_descriptors(node: &TreeNode) -> Vec<SettingsOptionDescriptor> {
    if !node.options.is_empty() {
        node.options.clone()
    } else {
        options_from_fields(
            &node.fields,
            node.scope.unwrap_or(SettingScope::Application),
        )
    }
}

fn build_page_state(
    page_id: &str,
    descriptors: Vec<SettingsOptionDescriptor>,
    service: Option<&SettingsService>,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> SchemaFormPageState {
    let mut model = SettingsOptionsModel::new(page_id.to_string(), descriptors);
    if let Some(service) = service {
        let _ = model.register_schema(service);
        model.load_from(service);
    }
    let mut inputs = BTreeMap::new();
    for state in model.options() {
        if needs_input(&state.descriptor.control) {
            let initial = state.value.display_text();
            let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
            inputs.insert(state.descriptor.id.clone(), input);
        }
    }
    SchemaFormPageState { model, inputs }
}

fn preserve_page_draft(
    mut new_state: SchemaFormPageState,
    old_state: SchemaFormPageState,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> SchemaFormPageState {
    let SchemaFormPageState {
        model: old_model,
        inputs: mut old_inputs,
    } = old_state;
    let option_ids: Vec<String> = new_state
        .model
        .options()
        .iter()
        .map(|state| state.descriptor.id.clone())
        .collect();
    for id in option_ids {
        let Some(old_option) = old_model.option(&id).cloned() else {
            continue;
        };
        let old_input_text = old_inputs
            .get(&id)
            .map(|input| input.read(cx).value().to_string());
        let draft_text = old_input_text
            .filter(|text| old_option.is_dirty() || *text != old_option.value.display_text());
        let Some(control) = new_state
            .model
            .option(&id)
            .map(|state| state.descriptor.control.clone())
        else {
            continue;
        };
        if needs_input(&control) {
            if let Some(draft_text) = &draft_text {
                let value = match &control {
                    SettingsOptionControl::Integer { .. } => draft_text
                        .trim()
                        .parse::<i64>()
                        .ok()
                        .map(SettingsOptionValue::Int),
                    _ => Some(SettingsOptionValue::Text(draft_text.clone())),
                };
                if let Some(value) = value {
                    let _ = new_state.model.set_value(&id, value);
                }
            }
            let desired =
                draft_text.unwrap_or_else(|| new_state.model.value_text(&id).unwrap_or_default());
            if let Some(old_input) = old_inputs.remove(&id) {
                old_input.update(cx, |input, cx| input.set_value(desired, window, cx));
                new_state.inputs.insert(id, old_input);
            } else if let Some(input) = new_state.inputs.get(&id) {
                input.update(cx, |input, cx| input.set_value(desired, window, cx));
            }
        } else {
            old_inputs.remove(&id);
            if old_option.is_dirty() {
                let _ = new_state.model.set_value(&id, old_option.value.clone());
            }
        }
    }
    new_state
}

/// 所有 SchemaForm 页面状态登记表。
#[derive(Default)]
pub struct SchemaFormRegistry {
    pages: RefCell<BTreeMap<String, SchemaFormPageState>>,
}

impl SchemaFormRegistry {
    pub fn new(
        tree: &[TreeNode],
        service: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Self {
        let mut pages = BTreeMap::new();
        fn visit(
            nodes: &[TreeNode],
            service: Option<&SettingsService>,
            window: &mut Window,
            cx: &mut Context<SettingsView>,
            pages: &mut BTreeMap<String, SchemaFormPageState>,
        ) {
            for node in nodes {
                if node.kind == NodeKind::Page
                    && node.factory_key.as_deref() == Some(SCHEMA_FORM_FACTORY_KEY)
                {
                    let descriptors = page_descriptors(node);
                    pages.insert(
                        node.id.clone(),
                        build_page_state(&node.id, descriptors, service, window, cx),
                    );
                }
                visit(&node.children, service, window, cx, pages);
            }
        }
        visit(tree, service, window, cx, &mut pages);
        Self {
            pages: RefCell::new(pages),
        }
    }

    /// 目录刷新后重新装配 SchemaForm 页面：移除撤回页面、新增页面、字段变化页面重建并保留
    /// 已有草稿（同 id 字段的输入文本/布尔/选项值），未变化页面保持原状态。
    pub fn sync(
        &self,
        tree: &[TreeNode],
        service: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        fn collect(nodes: &[TreeNode], out: &mut BTreeMap<String, TreeNode>) {
            for node in nodes {
                if node.kind == NodeKind::Page
                    && node.factory_key.as_deref() == Some(SCHEMA_FORM_FACTORY_KEY)
                {
                    out.insert(node.id.clone(), node.clone());
                }
                collect(&node.children, out);
            }
        }
        let mut schema_nodes = BTreeMap::new();
        collect(tree, &mut schema_nodes);
        let mut pages = self.pages.borrow_mut();
        pages.retain(|page_id, _| schema_nodes.contains_key(page_id));
        for (page_id, node) in schema_nodes {
            let descriptors = page_descriptors(&node);
            let unchanged = pages.get(&page_id).is_some_and(|page| {
                page.model.options().len() == descriptors.len()
                    && page
                        .model
                        .options()
                        .iter()
                        .zip(&descriptors)
                        .all(|(state, descriptor)| state.descriptor == *descriptor)
            });
            if unchanged {
                continue;
            }
            let old = pages.remove(&page_id);
            let state = build_page_state(&page_id, descriptors, service, window, cx);
            let state = match old {
                Some(old) => preserve_page_draft(state, old, window, cx),
                None => state,
            };
            pages.insert(page_id, state);
        }
    }

    pub fn inputs(&self) -> Vec<Entity<InputState>> {
        self.pages
            .borrow()
            .values()
            .flat_map(|page| page.inputs.values().cloned())
            .collect()
    }

    pub fn input(&self, page_id: &str, option_id: &str) -> Option<Entity<InputState>> {
        self.pages
            .borrow()
            .get(page_id)?
            .inputs
            .get(option_id)
            .cloned()
    }

    pub fn has_page(&self, page_id: &str) -> bool {
        self.pages.borrow().contains_key(page_id)
    }

    pub fn snapshot(&self, page_id: &str) -> Option<SchemaFormSnapshot> {
        let pages = self.pages.borrow();
        let page = pages.get(page_id)?;
        let rows = page
            .model
            .options()
            .iter()
            .filter(|state| state.descriptor.visible)
            .map(|state| SchemaFormRowSnapshot {
                id: state.descriptor.id.clone(),
                label: state.descriptor.label.clone(),
                description: state.descriptor.description.clone(),
                control: state.descriptor.control.clone(),
                value_text: state.value.display_text(),
                value_bool: state.value.as_bool().unwrap_or(false),
                enabled: page.model.is_enabled(&state.descriptor.id),
                error: state.error.clone(),
                input: page.inputs.get(&state.descriptor.id).cloned(),
            })
            .collect();
        let error = page.model.errors().values().next().cloned();
        Some(SchemaFormSnapshot {
            page_id: page_id.to_string(),
            rows,
            error,
        })
    }

    pub fn toggle_bool(&self, page_id: &str, option_id: &str) {
        let mut pages = self.pages.borrow_mut();
        let Some(page) = pages.get_mut(page_id) else {
            return;
        };
        let current = page
            .model
            .value(option_id)
            .and_then(SettingsOptionValue::as_bool)
            .unwrap_or(false);
        let _ = page
            .model
            .set_value(option_id, SettingsOptionValue::Bool(!current));
    }

    pub fn cycle_choice(&self, page_id: &str, option_id: &str) {
        let mut pages = self.pages.borrow_mut();
        let Some(page) = pages.get_mut(page_id) else {
            return;
        };
        let Some(state) = page.model.option(option_id) else {
            return;
        };
        let choices = match &state.descriptor.control {
            SettingsOptionControl::RadioGroup(choices)
            | SettingsOptionControl::ComboBox(choices) => choices.clone(),
            _ => return,
        };
        if choices.is_empty() {
            return;
        }
        let current = state.value.as_text().unwrap_or_default().to_string();
        let next = choices
            .iter()
            .position(|choice| choice == &current)
            .map(|index| (index + 1) % choices.len())
            .unwrap_or(0);
        let _ = page
            .model
            .set_value(option_id, SettingsOptionValue::Text(choices[next].clone()));
    }

    pub fn reset_page(&self, page_id: &str, window: &mut Window, cx: &mut Context<SettingsView>) {
        let mut pages = self.pages.borrow_mut();
        let Some(page) = pages.get_mut(page_id) else {
            return;
        };
        page.model.reset();
        page.sync_inputs_from_model(window, cx);
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        self.pages.borrow().values().any(|page| page.is_dirty(cx))
    }

    pub fn page_dirty(&self, page_id: &str, cx: &App) -> bool {
        self.pages
            .borrow()
            .get(page_id)
            .is_some_and(|page| page.is_dirty(cx))
    }

    pub fn validate(&self, cx: &App) -> Result<(), (String, String)> {
        let mut pages = self.pages.borrow_mut();
        for (page_id, page) in pages.iter_mut() {
            if let Err((_, message)) = page.sync_inputs(cx) {
                return Err((page_id.clone(), message));
            }
            if let Err((_, message)) = page.model.validate() {
                return Err((page_id.clone(), message));
            }
        }
        Ok(())
    }

    pub fn apply(
        &self,
        cx: &App,
        service: &SettingsService,
    ) -> Result<Vec<String>, (String, String)> {
        let mut pages = self.pages.borrow_mut();
        let mut applied_pages = Vec::new();
        for (page_id, page) in pages.iter_mut() {
            if let Err((_, message)) = page.sync_inputs(cx) {
                return Err((page_id.clone(), message));
            }
            match page.model.apply(service) {
                Ok(applied) if !applied.is_empty() => applied_pages.push(page_id.clone()),
                Ok(_) => {}
                Err((_, message)) => return Err((page_id.clone(), message)),
            }
        }
        Ok(applied_pages)
    }

    pub fn mark_saved(&self) {
        for page in self.pages.borrow_mut().values_mut() {
            page.model.mark_saved();
        }
    }

    pub fn discard_page(&self, page_id: &str, window: &mut Window, cx: &mut Context<SettingsView>) {
        let mut pages = self.pages.borrow_mut();
        let Some(page) = pages.get_mut(page_id) else {
            return;
        };
        page.model.restore_saved();
        page.sync_inputs_from_model(window, cx);
    }

    pub fn consume_events(
        &self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        service: &SettingsService,
        events: &[keyide_platform::settings::SettingsChanged],
    ) {
        let mut reloaded_ids = Vec::new();
        {
            let mut pages = self.pages.borrow_mut();
            for (page_id, page) in pages.iter_mut() {
                if page.is_dirty(cx) {
                    continue;
                }
                let touched = events.iter().any(|event| {
                    page.model.options().iter().any(|state| {
                        page.model.storage_key(&state.descriptor.id).as_deref()
                            == Some(event.key.as_str())
                    })
                });
                if touched {
                    page.model.reload(service);
                    reloaded_ids.push(page_id.clone());
                }
            }
        }
        if !reloaded_ids.is_empty() {
            let pages = self.pages.borrow();
            for page_id in reloaded_ids {
                if let Some(page) = pages.get(&page_id) {
                    page.sync_inputs_from_model(window, cx);
                }
            }
        }
    }

    pub fn search(&self, page_id: &str, query: &str) -> Vec<OptionSearchHit> {
        self.pages
            .borrow()
            .get(page_id)
            .map(|page| page.model.search(query))
            .unwrap_or_default()
    }
}

impl SettingsView {
    /// 当前 SchemaForm 页面输入框（测试/宿主驱动）。
    pub fn schema_form_input(&self, page_id: &str, option_id: &str) -> Option<Entity<InputState>> {
        self.schema_forms.input(page_id, option_id)
    }

    pub fn schema_form_option_search(&self, page_id: &str, query: &str) -> Vec<OptionSearchHit> {
        self.schema_forms.search(page_id, query)
    }

    pub(crate) fn render_schema_form(
        &mut self,
        node: &TreeNode,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(snapshot) = self.schema_forms.snapshot(&node.id) else {
            panic!("SchemaForm 页面缺少状态: {}", node.id);
        };
        let mut body = div()
            .id(gpui_kit::SharedString::from(format!(
                "settings-schema-form-{}",
                snapshot.page_id
            )))
            .test_support()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .max_w(px(760.))
            .pt(px(2.));
        for row in snapshot.rows {
            let page_id = snapshot.page_id.clone();
            let option_id = row.id.clone();
            let control = match &row.control {
                SettingsOptionControl::CheckBox => {
                    let listener_page = page_id.clone();
                    let listener_option = option_id.clone();
                    let checkbox = controls::checkbox_row(
                        format!("settings-schema-{page_id}-{option_id}"),
                        row.label.clone(),
                        row.value_bool,
                        row.enabled,
                        s,
                        cx.listener(move |this, _: &gpui_kit::ClickEvent, _, cx| {
                            this.schema_forms
                                .toggle_bool(&listener_page, &listener_option);
                            cx.notify();
                        }),
                    );
                    if row.description.is_empty() {
                        checkbox
                    } else {
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(checkbox)
                            .child(paragraph(s, &row.description))
                            .into_any_element()
                    }
                }
                SettingsOptionControl::RadioGroup(_) | SettingsOptionControl::ComboBox(_) => {
                    let listener_page = page_id.clone();
                    let listener_option = option_id.clone();
                    let combo = controls::combo_box(
                        format!("settings-schema-{page_id}-{option_id}"),
                        row.value_text.clone(),
                        None,
                        260.,
                        row.enabled,
                        s,
                        cx.listener(move |this, _: &gpui_kit::ClickEvent, _, cx| {
                            this.schema_forms
                                .cycle_choice(&listener_page, &listener_option);
                            cx.notify();
                        }),
                    );
                    let description =
                        (!row.description.is_empty()).then_some(row.description.as_str());
                    field_row(s, &row.label, description, combo)
                }
                SettingsOptionControl::Text
                | SettingsOptionControl::Password
                | SettingsOptionControl::Integer { .. }
                | SettingsOptionControl::Path => {
                    let input = row.input.as_ref().map(|input| {
                        Input::new(input)
                            .focus_bordered(false)
                            .w_full()
                            .text_size(px(13.))
                            .bg(s.input_bg)
                            .border_color(s.input_border)
                            .text_color(s.text)
                            .rounded(px(6.))
                            .into_any_element()
                    });
                    let control = input.unwrap_or_else(|| div().into_any_element());
                    let description =
                        (!row.description.is_empty()).then_some(row.description.as_str());
                    field_row(s, &row.label, description, control)
                }
            };
            let mut row_el = div()
                .id(gpui_kit::SharedString::from(format!(
                    "settings-schema-row-{page_id}-{option_id}"
                )))
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .child(control);
            if let Some(error) = row.error {
                row_el = row_el.child(
                    div()
                        .id(gpui_kit::SharedString::from(format!(
                            "settings-schema-row-error-{page_id}-{option_id}"
                        )))
                        .test_support()
                        .text_size(px(12.))
                        .text_color(s.error)
                        .child(error),
                );
            }
            body = body.child(row_el);
        }
        if let Some(error) = snapshot.error {
            body = body.child(
                div()
                    .id(gpui_kit::SharedString::from(format!(
                        "settings-schema-error-{}",
                        snapshot.page_id
                    )))
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.error)
                    .child(error),
            );
        }
        let reset_page = snapshot.page_id.clone();
        let reset = controls::outline_button(
            format!("settings-schema-reset-{}", snapshot.page_id),
            "重置",
            64.,
            true,
            s,
            cx.listener(move |this, _: &gpui_kit::ClickEvent, window, cx| {
                this.schema_forms.reset_page(&reset_page, window, cx);
                cx.notify();
            }),
        );
        body.child(reset).into_any_element()
    }
}
