//! 通用叶设置页（R3-03）：替代“此页面尚未实现”占位页。
//!
//! 每个 `NodeKind::Placeholder` 叶页由 [`super::spec::page_spec`] 提供真实选项
//! （复选框 / 单选组 / 文本 / 数字 / 路径），经 `SettingsService::register_raw` 注册
//! `idea.settings.<page_id>.<key>`（应用作用域），草稿改动进入统一 Apply/Reset/Cancel
//! 生命周期，并有类型/范围/必填校验。

use std::cell::RefCell;
use std::collections::HashMap;

use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::ui::settings::{
    SettingsOptionControl, SettingsOptionDescriptor, SettingsOptionValue,
};
use keyide_ui::design::Settings;
use keyide_ui::kit::component::input::InputState;
use keyide_ui::kit::prelude::FluentBuilder as _;
use keyide_ui::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px,
};
use keyide_ui::settings::options::{OptionSearchHit, SettingsOptionsModel};

use super::IdeaSettingsPages;
use super::spec::{self, OptionKind, OptionSpec, SectionSpec};

pub(super) const STORAGE_PREFIX: &str = "idea.settings";

type LeafUpdate = (String, SettingScope, Value);
type LeafUpdateResult = Result<Vec<LeafUpdate>, (String, String)>;

pub fn storage_key(page_id: &str, option_key: &str) -> String {
    format!("{STORAGE_PREFIX}.{page_id}.{option_key}")
}

fn default_value(kind: OptionKind) -> Value {
    match kind {
        OptionKind::Bool { default } => Value::Bool(default),
        OptionKind::Int { default, .. } => Value::from(default),
        OptionKind::Text { default, .. } | OptionKind::Path { default, .. } => {
            Value::String(default.to_string())
        }
        OptionKind::Choice { default, .. } => Value::String(default.to_string()),
    }
}

fn validate_value(kind: OptionKind, value: &Value) -> Result<(), String> {
    match kind {
        OptionKind::Bool { .. } => {
            if value.is_boolean() {
                Ok(())
            } else {
                Err("需要布尔值".to_string())
            }
        }
        OptionKind::Int { min, max, .. } => {
            let Some(n) = value.as_i64() else {
                return Err("需要整数".to_string());
            };
            if n < min || n > max {
                return Err(format!("需要 {min}–{max} 之间的整数"));
            }
            Ok(())
        }
        OptionKind::Text { required, .. } | OptionKind::Path { required, .. } => {
            let Some(text) = value.as_str() else {
                return Err("需要字符串".to_string());
            };
            if required && text.trim().is_empty() {
                return Err("不能为空".to_string());
            }
            Ok(())
        }
        OptionKind::Choice { choices, .. } => {
            let Some(text) = value.as_str() else {
                return Err("需要选项字符串".to_string());
            };
            if choices.contains(&text) {
                Ok(())
            } else {
                Err(format!("无效选项 {text:?}"))
            }
        }
    }
}

struct OptionDraft {
    spec: OptionSpec,
    initial: Value,
    value: Value,
    input: Option<Entity<InputState>>,
    initial_text: String,
}

impl OptionDraft {
    fn new(
        page_id: &str,
        spec: OptionSpec,
        persisted: Option<Value>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        let default = default_value(spec.kind);
        let initial = persisted
            .filter(|value| validate_value(spec.kind, value).is_ok())
            .unwrap_or_else(|| default.clone());
        let (value, initial_text, input) = match spec.kind {
            OptionKind::Bool { .. } | OptionKind::Choice { .. } => {
                (initial.clone(), String::new(), None)
            }
            OptionKind::Int { .. } | OptionKind::Text { .. } | OptionKind::Path { .. } => {
                let text = Self::default_text_from_value(&initial);
                let placeholder = match spec.kind {
                    OptionKind::Int { .. } => spec.label.to_string(),
                    OptionKind::Text { placeholder, .. } | OptionKind::Path { placeholder, .. } => {
                        placeholder.to_string()
                    }
                    _ => String::new(),
                };
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(placeholder)
                        .default_value(SharedString::from(text.clone()))
                });
                let _ = page_id;
                (initial.clone(), text, Some(input))
            }
        };
        Self {
            spec,
            initial,
            value,
            input,
            initial_text,
        }
    }

    fn default_text_from_value(value: &Value) -> String {
        match value {
            Value::String(text) => text.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => String::new(),
        }
    }

    fn input_text(&self, cx: &App) -> String {
        self.input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn current_value(&self, cx: &App) -> Result<Value, String> {
        match self.spec.kind {
            OptionKind::Bool { .. } | OptionKind::Choice { .. } => Ok(self.value.clone()),
            OptionKind::Int { min, max, .. } => {
                let text = self.input_text(cx);
                let trimmed = text.trim();
                let value = trimmed
                    .parse::<i64>()
                    .map_err(|_| format!("“{}”需要整数，当前为 {text:?}", self.spec.label))?;
                if value < min || value > max {
                    return Err(format!(
                        "“{}”需要在 {min}–{max} 之间，当前为 {value}",
                        self.spec.label
                    ));
                }
                Ok(Value::from(value))
            }
            OptionKind::Text { required, .. } | OptionKind::Path { required, .. } => {
                let text = self.input_text(cx);
                if required && text.trim().is_empty() {
                    return Err(format!("“{}”不能为空", self.spec.label));
                }
                Ok(Value::String(text))
            }
        }
    }

    fn dirty_value(&self, cx: &App) -> Result<Option<Value>, String> {
        match self.spec.kind {
            OptionKind::Bool { .. } | OptionKind::Choice { .. } => {
                Ok((self.value != self.initial).then(|| self.value.clone()))
            }
            OptionKind::Int { .. } | OptionKind::Text { .. } | OptionKind::Path { .. } => {
                if self.input_text(cx) == self.initial_text {
                    return Ok(None);
                }
                Ok(Some(self.current_value(cx)?))
            }
        }
    }

    fn mark_saved(&mut self, cx: &App) {
        if let Ok(value) = self.current_value(cx) {
            if self.input.is_some() {
                self.initial_text = self.input_text(cx);
            }
            self.initial = value;
        }
    }

    fn reset(&mut self, window: &mut Window, cx: &mut App) {
        self.value = self.initial.clone();
        if let Some(input) = &self.input {
            let text = Self::default_text_from_value(&self.initial);
            self.initial_text = text.clone();
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    fn reload(&mut self, persisted: Option<Value>, window: &mut Window, cx: &mut App) {
        let default = default_value(self.spec.kind);
        self.initial = persisted
            .filter(|value| validate_value(self.spec.kind, value).is_ok())
            .unwrap_or(default);
        self.reset(window, cx);
    }
}

/// 把产品选项规格映射为选项级模型描述（schema/校验/持久化 key 由 `SettingsOptionsModel` 注册）。
fn option_descriptor(page_id: &str, spec: &OptionSpec) -> SettingsOptionDescriptor {
    let key = storage_key(page_id, spec.key);
    let (control, default) = match spec.kind {
        OptionKind::Bool { default } => (
            SettingsOptionControl::CheckBox,
            SettingsOptionValue::Bool(default),
        ),
        OptionKind::Int { default, min, max } => (
            SettingsOptionControl::Integer { min, max },
            SettingsOptionValue::Int(default),
        ),
        OptionKind::Text { default, .. } => (
            SettingsOptionControl::Text,
            SettingsOptionValue::Text(default.to_string()),
        ),
        OptionKind::Path { default, .. } => (
            SettingsOptionControl::Path,
            SettingsOptionValue::Text(default.to_string()),
        ),
        OptionKind::Choice { default, choices } => (
            SettingsOptionControl::RadioGroup(
                choices.iter().map(|choice| (*choice).to_string()).collect(),
            ),
            SettingsOptionValue::Text(default.to_string()),
        ),
    };
    SettingsOptionDescriptor::new(spec.key, spec.label, control, default)
        .with_description(spec.help)
        .with_help(spec.help)
        .with_scope(SettingScope::Application)
        .with_persist_key(key)
}

struct GenericPageDraft {
    path: String,
    sections: Vec<SectionSpec>,
    drafts: Vec<OptionDraft>,
    /// 选项级模型（G-2 真实消费者）：持有同一批选项的描述/schema/脏态/校验。
    option_model: RefCell<SettingsOptionsModel>,
}

impl GenericPageDraft {
    fn is_dirty(&self, cx: &App) -> bool {
        self.drafts
            .iter()
            .any(|draft| matches!(draft.dirty_value(cx), Ok(Some(_)) | Err(_)))
    }

    fn first_error(&self, cx: &App) -> Option<String> {
        self.drafts
            .iter()
            .find_map(|draft| draft.dirty_value(cx).err())
    }
}

/// 全部通用叶页草稿（按页 id 存储）。
#[derive(Default)]
pub struct GenericPagesDraft {
    pages: HashMap<String, GenericPageDraft>,
}

impl GenericPagesDraft {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        application: Option<&Application>,
        project: Option<&Project>,
        settings: Option<&SettingsService>,
    ) -> Self {
        let Some(settings) = settings else {
            return Self::default();
        };
        let tree = crate::settings_catalog::build_tree(application);
        let mut leaves: Vec<(String, String, String, String)> = Vec::new();
        fn walk(
            nodes: &[keyide_ui::settings::ui::tree::TreeNode],
            parent: &str,
            root: &str,
            out: &mut Vec<(String, String, String, String)>,
        ) {
            for node in nodes {
                let root = if root.is_empty() {
                    node.title.clone()
                } else {
                    root.to_string()
                };
                if node.has_children() {
                    walk(&node.children, &node.title, &root, out);
                } else if node.kind == keyide_ui::settings::ui::tree::NodeKind::Placeholder
                    && node.id != "accessibility"
                    && node.id != "menus-toolbars"
                {
                    out.push((
                        node.id.clone(),
                        node.title.clone(),
                        parent.to_string(),
                        root,
                    ));
                }
            }
        }
        walk(&tree, "", "", &mut leaves);
        let _ = project;
        let mut pages = HashMap::new();
        for (page_id, title, parent, root) in leaves {
            let sections = spec::page_spec(&page_id, &title, &parent, &root);
            let descriptors: Vec<SettingsOptionDescriptor> = sections
                .iter()
                .flat_map(|section| section.options.iter())
                .map(|option| option_descriptor(&page_id, option))
                .collect();
            let mut option_model = SettingsOptionsModel::new(page_id.clone(), descriptors);
            // 重复打开设置窗时 schema 已注册；模型注册对 DuplicateKey 幂等。
            let _ = option_model.register_schema(settings);
            option_model.load_from(settings);
            let mut drafts = Vec::new();
            for section in &sections {
                for option in &section.options {
                    let key = storage_key(&page_id, option.key);
                    let persisted = settings.get_raw(&key).ok().filter(|value| !value.is_null());
                    let draft = OptionDraft::new(&page_id, *option, persisted, window, cx);
                    drafts.push(draft);
                }
            }
            pages.insert(
                page_id,
                GenericPageDraft {
                    path: if parent.is_empty() {
                        format!("{root} › {title}")
                    } else {
                        format!("{root} › {parent} › {title}")
                    },
                    sections: sections.clone(),
                    drafts,
                    option_model: RefCell::new(option_model),
                },
            );
        }
        Self { pages }
    }

    pub fn page_ids(&self) -> Vec<&str> {
        self.pages.keys().map(String::as_str).collect()
    }

    fn page(&self, page_id: &str) -> Option<&GenericPageDraft> {
        self.pages.get(page_id)
    }

    pub fn page_option_count(&self, page_id: &str) -> usize {
        self.page(page_id).map_or(0, |page| page.drafts.len())
    }

    pub fn page_section_count(&self, page_id: &str) -> usize {
        self.page(page_id).map_or(0, |page| page.sections.len())
    }

    pub fn option_keys(&self, page_id: &str) -> Vec<&'static str> {
        self.page(page_id)
            .map(|page| page.drafts.iter().map(|draft| draft.spec.key).collect())
            .unwrap_or_default()
    }

    /// 某页的选项级模型（只读借用；测试/宿主选项搜索与状态查询使用）。
    pub fn option_model(&self, page_id: &str) -> Option<std::cell::Ref<'_, SettingsOptionsModel>> {
        self.page(page_id).map(|page| page.option_model.borrow())
    }

    /// 对全部通用页执行选项级搜索（标签/描述/帮助/关键词/当前值）。
    pub fn option_search(&self, query: &str) -> Vec<OptionSearchHit> {
        let mut hits = Vec::new();
        for page in self.pages.values() {
            hits.extend(page.option_model.borrow().search(query));
        }
        hits.sort_by(|a, b| {
            a.page_id
                .cmp(&b.page_id)
                .then_with(|| a.option_id.cmp(&b.option_id))
        });
        hits
    }

    pub fn choice_value(&self, page_id: &str, key: &str) -> Option<&str> {
        self.page(page_id)?
            .drafts
            .iter()
            .find(|draft| draft.spec.key == key)?
            .value
            .as_str()
    }

    pub fn has_page(&self, page_id: &str) -> bool {
        self.pages.contains_key(page_id)
    }

    pub fn inputs(&self) -> Vec<Entity<InputState>> {
        self.pages
            .values()
            .flat_map(|page| page.drafts.iter())
            .filter_map(|draft| draft.input.clone())
            .collect()
    }

    pub fn input_for(&self, page_id: &str, key: &str) -> Option<Entity<InputState>> {
        self.pages
            .get(page_id)?
            .drafts
            .iter()
            .find(|draft| draft.spec.key == key)?
            .input
            .clone()
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        self.pages.values().any(|page| page.is_dirty(cx))
    }

    pub fn page_dirty(&self, page_id: &str, cx: &App) -> bool {
        self.pages
            .get(page_id)
            .is_some_and(|page| page.is_dirty(cx))
    }

    pub fn page_for_key(&self, key: &str) -> Option<&str> {
        self.pages.iter().find_map(|(id, page)| {
            page.drafts
                .iter()
                .any(|draft| key == storage_key(id, draft.spec.key))
                .then_some(id.as_str())
        })
    }

    pub fn build_updates(&self, cx: &App) -> LeafUpdateResult {
        let mut updates = Vec::new();
        for (page_id, page) in &self.pages {
            for draft in &page.drafts {
                let value = draft
                    .dirty_value(cx)
                    .map_err(|message| (page_id.clone(), message))?;
                if let Some(value) = value {
                    if let Some(parsed) = SettingsOptionValue::from_json(&value) {
                        let _ = page
                            .option_model
                            .borrow_mut()
                            .set_value(draft.spec.key, parsed);
                    }
                    updates.push((
                        storage_key(page_id, draft.spec.key),
                        SettingScope::Application,
                        value,
                    ));
                }
            }
        }
        Ok(updates)
    }

    fn first_error(&self, cx: &App) -> Option<(String, String)> {
        for (page_id, page) in &self.pages {
            if let Some(message) = page.first_error(cx) {
                return Some((page_id.clone(), message));
            }
        }
        None
    }

    pub fn mark_saved(&mut self, cx: &App) {
        for page in self.pages.values_mut() {
            for draft in &mut page.drafts {
                draft.mark_saved(cx);
            }
            page.option_model.get_mut().mark_saved();
        }
    }

    pub fn toggle_bool(&mut self, page_id: &str, index: usize) -> bool {
        let Some(page) = self.pages.get_mut(page_id) else {
            return false;
        };
        let update = {
            let Some(draft) = page.drafts.get_mut(index) else {
                return false;
            };
            if let OptionKind::Bool { .. } = draft.spec.kind
                && let Value::Bool(value) = &mut draft.value
            {
                *value = !*value;
                Some((draft.spec.key, *value))
            } else {
                None
            }
        };
        let Some((key, next)) = update else {
            return false;
        };
        let _ = page
            .option_model
            .borrow_mut()
            .set_value(key, SettingsOptionValue::Bool(next));
        true
    }

    pub fn set_choice(&mut self, page_id: &str, index: usize, choice: &str) -> bool {
        let Some(page) = self.pages.get_mut(page_id) else {
            return false;
        };
        let update = {
            let Some(draft) = page.drafts.get_mut(index) else {
                return false;
            };
            if let OptionKind::Choice { choices, .. } = draft.spec.kind
                && choices.contains(&choice)
            {
                draft.value = Value::String(choice.to_string());
                Some((draft.spec.key, choice.to_string()))
            } else {
                None
            }
        };
        let Some((key, choice)) = update else {
            return false;
        };
        let _ = page
            .option_model
            .borrow_mut()
            .set_value(key, SettingsOptionValue::Text(choice));
        true
    }

    pub fn reload_page(
        &mut self,
        page_id: &str,
        window: &mut Window,
        cx: &mut App,
        settings: Option<&SettingsService>,
    ) {
        let Some(page) = self.pages.get_mut(page_id) else {
            return;
        };
        for draft in &mut page.drafts {
            let persisted = settings
                .and_then(|service| service.get_raw(&storage_key(page_id, draft.spec.key)).ok())
                .filter(|value| !value.is_null());
            draft.reload(persisted, window, cx);
        }
        if let Some(settings) = settings {
            page.option_model.borrow_mut().load_from(settings);
        }
    }

    pub fn reload_if_clean(
        &mut self,
        page_id: &str,
        window: &mut Window,
        cx: &mut App,
        settings: Option<&SettingsService>,
    ) {
        if self.page_dirty(page_id, cx) {
            return;
        }
        self.reload_page(page_id, window, cx, settings);
    }

    pub fn consume_events(
        &mut self,
        window: &mut Window,
        cx: &mut App,
        settings: Option<&SettingsService>,
        events: &[keyide_platform::settings::SettingsChanged],
    ) {
        let mut touched: Vec<String> = Vec::new();
        for event in events {
            if let Some(page_id) = self.page_for_key(&event.key).map(str::to_string)
                && !touched.contains(&page_id)
            {
                touched.push(page_id);
            }
        }
        for page_id in touched {
            self.reload_if_clean(&page_id, window, cx, settings);
        }
    }
}

impl IdeaSettingsPages {
    pub fn generic_pages(&self) -> &GenericPagesDraft {
        &self.leaf_pages
    }

    pub(super) fn toggle_generic_bool(
        &mut self,
        page_id: &str,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        if self.leaf_pages.toggle_bool(page_id, index) {
            cx.notify();
        }
    }

    pub(super) fn choose_generic_choice(
        &mut self,
        page_id: &str,
        index: usize,
        choice: String,
        cx: &mut Context<Self>,
    ) {
        if self.leaf_pages.set_choice(page_id, index, &choice) {
            cx.notify();
        }
    }

    pub(super) fn reset_generic_page(
        &mut self,
        page_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.leaf_pages
            .reload_page(page_id, window, cx, settings.as_ref());
        let _ = self.view.update(cx, |view, cx| {
            view.set_message(Some(format!("“{page_id}”已恢复为已保存的值")), false);
            cx.notify();
        });
        cx.notify();
    }

    pub(super) fn generic_page(
        &self,
        page_id: &str,
        node: &keyide_ui::settings::ui::tree::TreeNode,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use keyide_ui::components::{FormBuilder, FormRow, FormSection, UiCheckBox, UiTextField};

        let page = self.leaf_pages.page(page_id)?;
        let style = crate::theme::ui_component_style(cx);
        let s_owned = s.clone();
        let weak = cx.weak_entity();
        let mut builders = Vec::new();
        let mut option_index = 0usize;
        for section in &page.sections {
            let mut form_section = FormSection::new(section.title.to_string())
                .description(section.description.to_string());
            for draft in page
                .drafts
                .iter()
                .skip(option_index)
                .take(section.options.len())
            {
                let index = option_index;
                option_index += 1;
                let spec = draft.spec;
                let key = spec.key.to_string();
                let label = spec.label.to_string();
                let help = spec.help.to_string();
                let page_owned = page_id.to_string();
                let page_for_reset = page_id.to_string();
                let weak_for_control = weak.clone();
                let label_for_aria = label.clone();
                let key_for_aria = key.clone();
                let control_kind = spec.kind;
                let input = draft.input.clone();
                let selected_value = match &draft.value {
                    Value::Bool(b) => b.to_string(),
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                let weak = weak.clone();
                let page_id_owned = page_owned.clone();
                let option_key = key.clone();
                let row_id = key.clone();
                let row_label = label.clone();
                let radio_theme = s_owned.clone();
                let mut row = FormRow::new(row_id, row_label, move |style| match control_kind {
                    OptionKind::Bool { .. } => {
                        let checked = selected_value == "true";
                        let state_label = if checked { "已启用" } else { "未启用" };
                        let page_click = page_id_owned.clone();
                        let weak_click = weak_for_control.clone();
                        UiCheckBox::new(
                            format!("settings-generic-{page_click}-bool-{option_key}"),
                            state_label,
                            checked,
                            style.clone(),
                        )
                        .aria_label(format!("{label_for_aria}：{state_label}"))
                        .on_toggle(move |_: &ClickEvent, _window, cx| {
                            let _ = weak_click.update(cx, |this, cx| {
                                this.toggle_generic_bool(&page_click, index, cx);
                            });
                        })
                        .render()
                    }
                    OptionKind::Choice { choices, .. } => {
                        let mut column = div()
                            .id(SharedString::from(format!(
                                "settings-generic-{page_id_owned}-choice-{option_key}"
                            )))
                            .test_support()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full();
                        for choice in choices {
                            let selected = *choice == selected_value;
                            let choice_id = format!(
                                "settings-generic-{page_id_owned}-choice-{option_key}-{choice}"
                            );
                            let page_click = page_id_owned.clone();
                            let weak_click = weak.clone();
                            let choice_click = choice.to_string();
                            column = column.child(generic_radio_row(
                                &radio_theme,
                                choice_id,
                                choice.to_string(),
                                selected,
                                move |_: &ClickEvent, _window, cx| {
                                    let _ = weak_click.update(cx, |this, cx| {
                                        this.choose_generic_choice(
                                            &page_click,
                                            index,
                                            choice_click.clone(),
                                            cx,
                                        );
                                    });
                                },
                            ));
                        }
                        column.into_any_element()
                    }
                    OptionKind::Int { .. } | OptionKind::Text { .. } | OptionKind::Path { .. } => {
                        if let Some(input) = input.clone() {
                            div()
                                .id(SharedString::from(format!(
                                    "settings-generic-{page_id_owned}-input-{option_key}"
                                )))
                                .test_support()
                                .w_full()
                                .child(
                                    UiTextField::new(
                                        input,
                                        format!("{label_for_aria}（{key_for_aria}）"),
                                        style.clone(),
                                    )
                                    .render(),
                                )
                                .into_any_element()
                        } else {
                            div().child("（缺少输入控件）").into_any_element()
                        }
                    }
                });
                row = row.description(help);
                form_section = form_section.row(row);
                let _ = page_for_reset;
            }
            builders.push(form_section);
        }
        let mut form_builder = FormBuilder::new();
        for section in builders {
            form_builder = form_builder.section(section);
        }
        let page_id_click = page_id.to_string();
        let path = page.path.clone();
        let path_for_label = path.clone();
        let title_for_label = node.title.clone();
        let description_for_label = node.description.clone();
        let page = div()
            .id(SharedString::from(format!(
                "settings-generic-page-{}",
                node.id
            )))
            .test_support()
            .aria_label(node.title.clone())
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .max_w(px(760.))
            .child(
                div()
                    .id("settings-generic-path")
                    .aria_label(path_for_label)
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.text_muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(path),
            )
            .child(
                div()
                    .id("settings-generic-title")
                    .aria_label(title_for_label)
                    .test_support()
                    .text_size(px(14.))
                    .font_weight(keyide_ui::kit::FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(node.title.clone()),
            )
            .child(
                div()
                    .id("settings-generic-description")
                    .aria_label(description_for_label)
                    .test_support()
                    .text_size(px(13.))
                    .line_height(keyide_ui::kit::relative(1.55))
                    .text_color(s.text)
                    .child(node.description.clone()),
            )
            .child(form_builder.render(&style))
            .child(
                div().flex().justify_end().child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-generic-reset-{page_id}"
                        )))
                        .aria_label("恢复默认")
                        .test_support()
                        .h(px(28.))
                        .px_3()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(s.border)
                        .bg(s.sidebar_bg)
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .text_color(s.text)
                        .cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.reset_generic_page(&page_id_click, window, cx);
                        }))
                        .child("恢复已保存的值"),
                ),
            );
        Some(page.into_any_element())
    }

    pub(super) fn validate_generic_pages(&self, cx: &App) -> Result<(), (String, String)> {
        if let Some((page_id, message)) = self.leaf_pages.first_error(cx) {
            return Err((page_id, message));
        }
        Ok(())
    }
}

fn generic_radio_row(
    s: &Settings,
    id: String,
    label: String,
    selected: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .aria_label(label.clone())
        .test_support()
        .h(px(26.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .rounded(px(6.))
        .when(selected, |this| this.bg(s.row_selected_bg))
        .when(!selected, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(s.row_hover_bg))
        })
        .on_click(listener)
        .child(
            div()
                .size(px(14.))
                .rounded(px(7.))
                .border_1()
                .border_color(if selected { s.accent } else { s.input_border })
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(7.)).rounded(px(3.5)).bg(if selected {
                    s.accent
                } else {
                    Hsla::transparent_black()
                })),
        )
        .child(div().text_size(px(12.)).text_color(s.text).child(label))
        .into_any_element()
}
