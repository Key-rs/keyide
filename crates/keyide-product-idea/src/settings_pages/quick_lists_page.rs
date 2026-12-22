//! 设置窗口「快速列表」页（`quick-lists`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `_ref/intellij-community` 的 `QuickListsPanel.java` / `QuickListsUi.java` /
//! `QuickListPanel.java` / `QuickListContent.kt` / `QuickListsManager.kt` / `QuickList.java` /
//! `ChooseActionsDialog.java` / `ListModelEditor.java` / `ListModelEditorBase.java`：
//! - 左侧 30% 列表盒（宽 177、高 540，1px #26282C 边框）：顶部 24px 工具栏（+ 添加 / − 移除），
//!   下方列表行高 24；空态居中显示「没有快速列表」；选中行 #33353B 圆角 4；
//! - 右侧空态：分隔 7px 后宽 412，描述文本左内边距 25、垂直居中；
//! - 选中条目后右侧表单：`显示名称:` / `描述:` 两个 28px 输入框（左列 87px，输入框到页右缘），
//!   下方 412×454 动作盒（与左侧同款边框 + 工具栏：添加操作 / 添加分隔符 / 移除 / 上移 / 下移），
//!   空态「无操作」，动作行高 24、显示真实 `ActionRegistry` 标题或 `-------------` 分隔符；
//! - 「添加操作」打开「将操作添加到快速列表」弹层：搜索框 + 按真实动作分组树选择的复选列表
//!   （支持分组展开/折叠、搜索过滤、多选确认），确认后按注册表顺序追加（分隔符可重复，动作去重）；
//! - Apply 按源码 `ensureNonEmptyNames` 语义：名称空且描述/动作非空的条目报
//!   「快速列表应具有非空名称」，完全空白的条目静默移除；持久化到
//!   `idea.settings.quick-lists.items`（Application 作用域，JSON 数组 `{name, description, actions}`）。
//!
//! 布局对照 `.scratch/idea-ref/settings/quick-lists.png`（884×692，Islands Dark）与实时
//! IDEA Community 添加条目后的表单布局（侧栏 286 时页面宽 562，比例换算出参考宽 596 的坐标）。

use std::collections::BTreeSet;

use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::actions::kernel::{ActionId, ActionRegistry, Group, Member};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, ReadGlobal as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.quick-lists";
const KEY_ITEMS: &str = "lists";
const SEPARATOR_ID: &str = "QuickList.$Separator$";
const SEPARATOR_LABEL: &str = "-------------";
const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const LEFT_PANEL_WIDTH: f32 = 177.;
const SPLITTER_GAP: f32 = 7.;
const RIGHT_PANEL_LEFT: f32 = LEFT_PANEL_WIDTH + SPLITTER_GAP;
const RIGHT_PANEL_WIDTH: f32 = PAGE_WIDTH - RIGHT_PANEL_LEFT;
const TOOLBAR_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 24.;
const FIELD_LEFT: f32 = RIGHT_PANEL_LEFT + 87.;
const FIELD_WIDTH: f32 = PAGE_WIDTH - FIELD_LEFT;
const ACTIONS_TOP: f32 = 86.;
const ACTIONS_HEIGHT: f32 = 454.;

const EMPTY_TEXT_TOP: f32 = 193.;
const EMPTY_ACTIONS_TEXT_TOP: f32 = 137.;

const EMPTY_TEXT: &str = "没有快速列表";
const EMPTY_ACTIONS_TEXT: &str = "无操作";
const DESCRIPTION_TEXT: &str =
    "快速列表允许您定义常用的操作组 (例如，重构或 VCS 操作)，并将键盘快捷键分配给此类组。";
const DIALOG_TITLE: &str = "将操作添加到快速列表";
const DIALOG_EMPTY_TEXT: &str = "无匹配操作";
const VALIDATION_EMPTY_NAME: &str = "快速列表应具有非空名称";

const MOVE_UP_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 13V2M3.5 6.5L8.5 2L12.5 6.5M2.5 13.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const MOVE_DOWN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 2V13M3.5 8.5L8.5 13L12.5 8.5M2.5 1.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const CHECK_SVG: &[u8] = br##"<svg width="12" height="12" viewBox="0 0 12 12" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.2 6.2L4.8 8.8L9.8 3.4" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const CHEVRON_RIGHT_SVG: &[u8] = br##"<svg width="7" height="8" viewBox="0 0 7 8" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2 1.2L5.2 4L2 6.8" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="7" viewBox="0 0 8 7" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1.2 2L4 5.2L6.8 2" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;

fn hsla(hex: u32) -> Hsla {
    Hsla::from(Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    })
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn slug(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct QuickListItem {
    name: String,
    description: String,
    actions: Vec<String>,
}

impl QuickListItem {
    fn empty() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            actions: Vec::new(),
        }
    }

    fn normalized(&self) -> Self {
        Self {
            name: self.name.trim().to_string(),
            description: self.description.trim().to_string(),
            actions: self.actions.clone(),
        }
    }

    fn is_empty(&self) -> bool {
        let normalized = self.normalized();
        normalized.name.is_empty()
            && normalized.description.is_empty()
            && normalized.actions.is_empty()
    }
}

fn parse_item(value: &Value) -> Option<QuickListItem> {
    let object = value.as_object()?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let description = object
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let actions = object
        .get("actions")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(QuickListItem {
        name,
        description,
        actions,
    })
}

fn load_items(settings: Option<&SettingsService>) -> Vec<QuickListItem> {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_ITEMS)).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| entries.iter().filter_map(parse_item).collect())
        .unwrap_or_default()
}

fn serialize_items(items: &[QuickListItem]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| {
                let mut object = Map::new();
                object.insert("name".to_string(), Value::String(item.name.clone()));
                object.insert(
                    "description".to_string(),
                    Value::String(item.description.clone()),
                );
                object.insert(
                    "actions".to_string(),
                    Value::Array(
                        item.actions
                            .iter()
                            .map(|action| Value::String(action.clone()))
                            .collect(),
                    ),
                );
                Value::Object(object)
            })
            .collect(),
    )
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_ITEMS),
        owner,
        SettingScope::Application,
        Value::Array(Vec::new()),
        |value| {
            let Some(entries) = value.as_array() else {
                return Err("快速列表需要数组".to_string());
            };
            for (index, entry) in entries.iter().enumerate() {
                let Some(object) = entry.as_object() else {
                    return Err(format!("快速列表第 {} 项需要对象", index + 1));
                };
                for field in ["name", "description"] {
                    if let Some(field_value) = object.get(field)
                        && !field_value.is_string()
                    {
                        return Err(format!("快速列表第 {} 项的 {field} 需要字符串", index + 1));
                    }
                }
                let Some(actions) = object.get("actions").and_then(Value::as_array) else {
                    return Err(format!(
                        "快速列表第 {} 项的 actions 需要字符串数组",
                        index + 1
                    ));
                };
                if actions.iter().any(|action| !action.is_string()) {
                    return Err(format!(
                        "快速列表第 {} 项的 actions 条目必须为字符串",
                        index + 1
                    ));
                }
            }
            Ok(())
        },
    );
}

struct AddActionsDialogState {
    search_input: Entity<InputState>,
    selected_actions: BTreeSet<String>,
    expanded_groups: BTreeSet<String>,
}

/// 快速列表页草稿状态。
pub(super) struct QuickListsUiState {
    items: Vec<QuickListItem>,
    baseline_items: Vec<QuickListItem>,
    selected: Option<usize>,
    selected_action: Option<usize>,
    name_input: Entity<InputState>,
    description_input: Entity<InputState>,
    dialog: Option<AddActionsDialogState>,
    dialog_subscription: Option<Subscription>,
    list_scroll: keyide_ui::api::kit::ScrollHandle,
    actions_scroll: keyide_ui::api::kit::ScrollHandle,
    dialog_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl QuickListsUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let items = load_items(settings);
        let selected = if items.is_empty() { None } else { Some(0) };
        let (name, description) = selected
            .and_then(|index| items.get(index))
            .map(|item| (item.name.clone(), item.description.clone()))
            .unwrap_or_default();
        let name_input =
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(name)));
        let description_input =
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(description)));
        Self {
            baseline_items: items.clone(),
            items,
            selected,
            selected_action: None,
            name_input,
            description_input,
            dialog: None,
            dialog_subscription: None,
            list_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            actions_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            dialog_scroll: keyide_ui::api::kit::ScrollHandle::new(),
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.name_input.clone(), self.description_input.clone()]
    }

    fn effective_items(&self, cx: &App) -> Vec<QuickListItem> {
        let mut items = self.items.clone();
        if let Some(index) = self.selected
            && let Some(item) = items.get_mut(index)
        {
            item.name = self.name_input.read(cx).value().to_string();
            item.description = self.description_input.read(cx).value().to_string();
        }
        items
    }

    fn normalized_from(items: &[QuickListItem]) -> Vec<QuickListItem> {
        items
            .iter()
            .map(QuickListItem::normalized)
            .filter(|item| {
                !(item.name.is_empty() && item.description.is_empty() && item.actions.is_empty())
            })
            .collect()
    }

    fn validation_error_at(&self, cx: &App) -> Option<String> {
        for item in self.effective_items(cx) {
            let normalized = item.normalized();
            if normalized.name.is_empty()
                && !(normalized.description.is_empty() && normalized.actions.is_empty())
            {
                return Some(VALIDATION_EMPTY_NAME.to_string());
            }
        }
        None
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        let items = self.effective_items(cx);
        if items.len() != self.baseline_items.len() {
            return true;
        }
        items
            .iter()
            .zip(self.baseline_items.iter())
            .any(|(item, baseline)| item.normalized() != *baseline)
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let normalized = Self::normalized_from(&self.effective_items(cx));
        if normalized == self.baseline_items {
            return Vec::new();
        }
        vec![(
            storage_key(KEY_ITEMS),
            SettingScope::Application,
            serialize_items(&normalized),
        )]
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        let effective = self.effective_items(cx);
        let normalized = Self::normalized_from(&effective);
        let selected_item = self
            .selected
            .and_then(|index| effective.get(index).cloned());
        let mut new_selected = None;
        if let Some(selected_item) = selected_item
            && let Some(index) = normalized
                .iter()
                .position(|item| item == &selected_item.normalized())
        {
            new_selected = Some(index);
        }
        self.items = normalized.clone();
        self.baseline_items = normalized;
        self.selected = new_selected;
        self.selected_action = None;
    }

    fn sync_inputs_from_selected(&self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>) {
        let (name, description) = self
            .selected
            .and_then(|index| self.items.get(index))
            .map(|item| (item.name.clone(), item.description.clone()))
            .unwrap_or_default();
        self.name_input.update(cx, |input, cx| {
            input.set_value(name, window, cx);
        });
        self.description_input.update(cx, |input, cx| {
            input.set_value(description, window, cx);
        });
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let items = load_items(settings);
        self.selected = if items.is_empty() { None } else { Some(0) };
        self.selected_action = None;
        self.items = items.clone();
        self.baseline_items = items;
        self.dialog = None;
        self.dialog_subscription = None;
        self.sync_inputs_from_selected(window, cx);
    }
}

pub(super) fn watch_inputs(
    state: &QuickListsUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    for input in [&state.name_input, &state.description_input] {
        subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.quick_lists_sync_fields(cx);
                cx.notify();
            }
        }));
    }
    subscriptions
}

fn action_title(registry: &ActionRegistry, id: &str) -> String {
    registry
        .entry(ActionId::new(id.to_string()))
        .map(|entry| entry.text.to_string())
        .unwrap_or_else(|| id.to_string())
}

fn collect_action_ids_from_group(group: &Group, ids: &mut Vec<String>) {
    for member in &group.children {
        match member {
            Member::Action(action) => ids.push(action.as_str().to_string()),
            Member::Group(child) => collect_action_ids_from_group(child, ids),
            Member::Separator => {}
        }
    }
}

/// 注册表动作展示顺序：先按分组树 DFS，再追加未归组的条目。
fn ordered_action_ids(registry: &ActionRegistry) -> Vec<String> {
    let mut ids = Vec::new();
    for group in registry.groups() {
        collect_action_ids_from_group(group, &mut ids);
    }
    let grouped: BTreeSet<String> = ids.iter().cloned().collect();
    for (id, _entry) in registry.entries() {
        if !grouped.contains(id.as_str()) {
            ids.push(id.as_str().to_string());
        }
    }
    ids
}

#[derive(Clone, Debug)]
enum PickerRow {
    Group {
        id: String,
        title: String,
        depth: usize,
        expanded: bool,
    },
    Action {
        id: String,
        title: String,
        depth: usize,
    },
}

fn group_title_matches(title: &str, id: &str, query: &str) -> bool {
    title.to_lowercase().contains(query) || id.to_lowercase().contains(query)
}

#[allow(clippy::too_many_arguments)]
fn collect_picker_group(
    registry: &ActionRegistry,
    group: &Group,
    depth: usize,
    query: &str,
    include_all: bool,
    expanded_groups: &BTreeSet<String>,
    seen_actions: &mut BTreeSet<String>,
    rows: &mut Vec<PickerRow>,
) -> bool {
    let group_id = group.id.as_str().to_string();
    let group_title = group.title.to_string();
    let group_matches = query.is_empty() || group_title_matches(&group_title, &group_id, query);
    let include_descendants_all = include_all || group_matches;

    let mut child_rows = Vec::new();
    let mut any_child_matched = false;
    for member in &group.children {
        match member {
            Member::Action(action) => {
                let id = action.as_str().to_string();
                let title = action_title(registry, &id);
                let matched = query.is_empty()
                    || include_descendants_all
                    || title.to_lowercase().contains(query)
                    || id.to_lowercase().contains(query);
                if matched && seen_actions.insert(id.clone()) {
                    child_rows.push(PickerRow::Action {
                        id,
                        title,
                        depth: depth + 1,
                    });
                    any_child_matched = true;
                }
            }
            Member::Group(child) => {
                let before = child_rows.len();
                let matched = collect_picker_group(
                    registry,
                    child,
                    depth + 1,
                    query,
                    include_descendants_all,
                    expanded_groups,
                    seen_actions,
                    &mut child_rows,
                );
                if matched || child_rows.len() > before {
                    any_child_matched = true;
                }
            }
            Member::Separator => {}
        }
    }

    let has_any = group_matches || any_child_matched;
    if !has_any {
        return false;
    }
    let expanded = !query.is_empty() || expanded_groups.contains(&group_id);
    rows.push(PickerRow::Group {
        id: group_id.clone(),
        title: group_title,
        depth,
        expanded,
    });
    if expanded {
        rows.extend(child_rows);
    }
    true
}

fn build_picker_rows(
    registry: &ActionRegistry,
    query: &str,
    expanded_groups: &BTreeSet<String>,
) -> Vec<PickerRow> {
    let query = query.trim().to_lowercase();
    let mut rows = Vec::new();
    let mut seen_actions = BTreeSet::new();
    for group in registry.groups() {
        collect_picker_group(
            registry,
            group,
            0,
            &query,
            false,
            expanded_groups,
            &mut seen_actions,
            &mut rows,
        );
    }
    let mut ungrouped = Vec::new();
    for (id, entry) in registry.entries() {
        let id_string = id.as_str().to_string();
        if seen_actions.contains(&id_string) {
            continue;
        }
        let title = entry.text.to_string();
        if query.is_empty()
            || title.to_lowercase().contains(&query)
            || id_string.to_lowercase().contains(&query)
        {
            ungrouped.push(PickerRow::Action {
                id: id_string,
                title,
                depth: 1,
            });
        }
    }
    if !ungrouped.is_empty() {
        rows.push(PickerRow::Group {
            id: "other".to_string(),
            title: "其他操作".to_string(),
            depth: 0,
            expanded: true,
        });
        rows.extend(ungrouped);
    }
    rows
}

impl IdeaSettingsPages {
    pub(super) fn quick_lists_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> QuickListsUiState {
        QuickListsUiState::new(settings, window, cx)
    }

    fn quick_lists_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn quick_lists_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.quick_lists_settings();
        self.quick_lists_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn quick_lists_validate(&self, cx: &App) -> Result<(), String> {
        match self.quick_lists_ui.validation_error_at(cx) {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(super) fn quick_lists_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.quick_lists_ui.build_updates(cx)
    }

    pub(super) fn quick_lists_mark_saved(&mut self, cx: &App) {
        self.quick_lists_ui.mark_saved(cx);
    }

    pub(super) fn quick_lists_dirty(&self, cx: &App) -> bool {
        self.quick_lists_ui.is_dirty(cx)
    }

    pub(crate) fn quick_lists_sync_fields(&mut self, cx: &App) {
        let Some(index) = self.quick_lists_ui.selected else {
            return;
        };
        let name = self.quick_lists_ui.name_input.read(cx).value().to_string();
        let description = self
            .quick_lists_ui
            .description_input
            .read(cx)
            .value()
            .to_string();
        if let Some(item) = self.quick_lists_ui.items.get_mut(index) {
            item.name = name;
            item.description = description;
        }
    }

    pub fn quick_lists_is_dirty(&self, cx: &App) -> bool {
        self.quick_lists_ui.is_dirty(cx)
    }

    pub fn quick_lists_len(&self) -> usize {
        self.quick_lists_ui.items.len()
    }

    pub fn quick_lists_item(
        &self,
        index: usize,
        cx: &App,
    ) -> Option<(String, String, Vec<String>)> {
        self.quick_lists_ui
            .effective_items(cx)
            .get(index)
            .map(|item| {
                (
                    item.name.clone(),
                    item.description.clone(),
                    item.actions.clone(),
                )
            })
    }

    pub fn quick_lists_selected(&self) -> Option<usize> {
        self.quick_lists_ui.selected
    }

    pub fn quick_lists_selected_action(&self) -> Option<usize> {
        self.quick_lists_ui.selected_action
    }

    pub fn quick_lists_dialog_open(&self) -> bool {
        self.quick_lists_ui.dialog.is_some()
    }

    pub fn quick_lists_dialog_selected(&self) -> usize {
        self.quick_lists_ui
            .dialog
            .as_ref()
            .map(|dialog| dialog.selected_actions.len())
            .unwrap_or(0)
    }

    pub fn quick_lists_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "name" => Some(self.quick_lists_ui.name_input.clone()),
            "description" => Some(self.quick_lists_ui.description_input.clone()),
            "dialog_search" => self
                .quick_lists_ui
                .dialog
                .as_ref()
                .map(|dialog| dialog.search_input.clone()),
            _ => None,
        }
    }

    fn quick_lists_select_item(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.quick_lists_ui.items.len() {
            return;
        }
        self.quick_lists_sync_fields(cx);
        self.quick_lists_ui.selected = Some(index);
        self.quick_lists_ui.selected_action = None;
        self.quick_lists_ui.sync_inputs_from_selected(window, cx);
        cx.notify();
    }

    fn quick_lists_add_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(last_index) = self.quick_lists_ui.items.len().checked_sub(1)
            && self.quick_lists_ui.items[last_index].is_empty()
        {
            self.quick_lists_select_item(last_index, window, cx);
            return;
        }
        self.quick_lists_sync_fields(cx);
        self.quick_lists_ui.items.push(QuickListItem::empty());
        let index = self.quick_lists_ui.items.len() - 1;
        self.quick_lists_ui.selected = Some(index);
        self.quick_lists_ui.selected_action = None;
        self.quick_lists_ui.sync_inputs_from_selected(window, cx);
        cx.notify();
    }

    fn quick_lists_remove_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.quick_lists_ui.selected else {
            return;
        };
        if index >= self.quick_lists_ui.items.len() {
            return;
        }
        self.quick_lists_ui.items.remove(index);
        self.quick_lists_ui.selected_action = None;
        self.quick_lists_ui.selected = if self.quick_lists_ui.items.is_empty() {
            None
        } else {
            Some(index.min(self.quick_lists_ui.items.len() - 1))
        };
        self.quick_lists_ui.sync_inputs_from_selected(window, cx);
        cx.notify();
    }

    fn quick_lists_add_action_id(&mut self, action_id: String) -> Option<usize> {
        let item_index = self.quick_lists_ui.selected?;
        let item = self.quick_lists_ui.items.get_mut(item_index)?;
        if action_id != SEPARATOR_ID && item.actions.contains(&action_id) {
            return item.actions.iter().position(|entry| entry == &action_id);
        }
        item.actions.push(action_id);
        let index = item.actions.len() - 1;
        self.quick_lists_ui.selected_action = Some(index);
        Some(index)
    }

    fn quick_lists_add_separator(&mut self, cx: &mut Context<Self>) {
        if self.quick_lists_ui.selected.is_none() {
            return;
        }
        let _ = self.quick_lists_add_action_id(SEPARATOR_ID.to_string());
        cx.notify();
    }

    fn quick_lists_remove_selected_action(&mut self, cx: &mut Context<Self>) {
        let Some(item_index) = self.quick_lists_ui.selected else {
            return;
        };
        let Some(action_index) = self.quick_lists_ui.selected_action else {
            return;
        };
        let Some(item) = self.quick_lists_ui.items.get_mut(item_index) else {
            return;
        };
        if action_index >= item.actions.len() {
            return;
        }
        item.actions.remove(action_index);
        let len = item.actions.len();
        self.quick_lists_ui.selected_action = if len == 0 {
            None
        } else {
            Some(action_index.min(len - 1))
        };
        cx.notify();
    }

    fn quick_lists_move_action(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(item_index) = self.quick_lists_ui.selected else {
            return;
        };
        let Some(action_index) = self.quick_lists_ui.selected_action else {
            return;
        };
        let Some(item) = self.quick_lists_ui.items.get_mut(item_index) else {
            return;
        };
        let target = action_index as isize + delta;
        if target < 0 || target as usize >= item.actions.len() {
            return;
        }
        let target = target as usize;
        item.actions.swap(action_index, target);
        self.quick_lists_ui.selected_action = Some(target);
        cx.notify();
    }

    fn quick_lists_open_actions_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_lists_ui.selected.is_none() || self.quick_lists_ui.dialog.is_some() {
            return;
        }
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(SharedString::from("搜索操作")));
        let subscription = cx.subscribe(&search_input, |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.quick_lists_ui.dialog = Some(AddActionsDialogState {
            search_input,
            selected_actions: BTreeSet::new(),
            expanded_groups: BTreeSet::new(),
        });
        self.quick_lists_ui.dialog_subscription = Some(subscription);
        cx.notify();
    }

    fn quick_lists_cancel_actions_dialog(&mut self, cx: &mut Context<Self>) {
        self.quick_lists_ui.dialog = None;
        self.quick_lists_ui.dialog_subscription = None;
        cx.notify();
    }

    fn quick_lists_toggle_dialog_group(&mut self, group_id: String, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.quick_lists_ui.dialog
            && !dialog.expanded_groups.remove(&group_id)
        {
            dialog.expanded_groups.insert(group_id);
        }
        cx.notify();
    }

    fn quick_lists_toggle_dialog_action(&mut self, action_id: String, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.quick_lists_ui.dialog
            && !dialog.selected_actions.remove(&action_id)
        {
            dialog.selected_actions.insert(action_id);
        }
        cx.notify();
    }

    fn quick_lists_confirm_actions_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.quick_lists_ui.dialog.take() else {
            return;
        };
        self.quick_lists_ui.dialog_subscription = None;
        if self.quick_lists_ui.selected.is_some() {
            let registry = ActionRegistry::global(cx);
            let selected = dialog.selected_actions;
            for action_id in ordered_action_ids(registry) {
                if selected.contains(&action_id) {
                    let _ = self.quick_lists_add_action_id(action_id);
                }
            }
        }
        cx.notify();
    }

    fn quick_lists_icon_button(
        id: &'static str,
        aria: &'static str,
        left: f32,
        enabled: bool,
        s: &Settings,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        icon: AnyElement,
    ) -> AnyElement {
        div()
            .id(id)
            .aria_label(aria)
            .test_support()
            .absolute()
            .left(px(left))
            .top(px(0.))
            .size(px(24.))
            .rounded(px(3.))
            .flex()
            .items_center()
            .justify_center()
            .when(enabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(on_click)
            })
            .child(icon)
            .into_any_element()
    }

    fn quick_lists_toolbar_icon(
        svg: &'static [u8],
        width: f32,
        height: f32,
        color: Hsla,
    ) -> AnyElement {
        div()
            .w(px(width))
            .h(px(height))
            .flex()
            .items_center()
            .justify_center()
            .child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(svg)
                    .size(px(width.max(height)))
                    .text_color(color),
            )
            .into_any_element()
    }

    fn quick_lists_plus_icon(color: Hsla) -> AnyElement {
        div()
            .relative()
            .size(px(13.))
            .child(
                div()
                    .absolute()
                    .left(px(6.))
                    .top(px(0.))
                    .w(px(1.))
                    .h(px(13.))
                    .bg(color),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(6.))
                    .w(px(13.))
                    .h(px(1.))
                    .bg(color),
            )
            .into_any_element()
    }

    fn quick_lists_minus_icon(color: Hsla) -> AnyElement {
        div()
            .relative()
            .size(px(13.))
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(6.))
                    .w(px(13.))
                    .h(px(1.))
                    .bg(color),
            )
            .into_any_element()
    }

    fn quick_lists_separator_icon(color: Hsla) -> AnyElement {
        let dash = |left: f32| {
            div()
                .absolute()
                .left(px(left))
                .top(px(6.))
                .w(px(3.))
                .h(px(1.))
                .bg(color)
        };
        div()
            .relative()
            .size(px(13.))
            .child(dash(0.))
            .child(dash(5.))
            .child(dash(10.))
            .into_any_element()
    }

    fn quick_lists_dialog_checkbox(checked: bool, s: &Settings) -> AnyElement {
        if checked {
            div()
                .size(px(16.))
                .flex_none()
                .rounded(px(2.))
                .bg(s.checkbox_checked)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    keyide_ui::api::kit::component::Icon::default()
                        .data(CHECK_SVG)
                        .size(px(12.))
                        .text_color(Hsla::white()),
                )
                .into_any_element()
        } else {
            div()
                .size(px(16.))
                .flex_none()
                .rounded(px(2.))
                .bg(s.control_bg)
                .border_1()
                .border_color(s.control_border)
                .into_any_element()
        }
    }

    pub(super) fn quick_lists_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.quick_lists_ui;
        let selected = state.selected;
        let selected_item = selected.and_then(|index| state.items.get(index));
        let remove_enabled = selected.is_some() && !state.items.is_empty();

        // ---------- 左栏：工具栏 + 快速列表 ----------
        let add_button = {
            let weak = cx.weak_entity();
            Self::quick_lists_icon_button(
                "settings-quick-lists-add",
                "添加快速列表",
                1.,
                true,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.quick_lists_add_item(window, cx);
                    });
                },
                Self::quick_lists_plus_icon(s.icon),
            )
        };
        let remove_button = {
            let weak = cx.weak_entity();
            Self::quick_lists_icon_button(
                "settings-quick-lists-remove",
                "移除快速列表",
                27.,
                remove_enabled,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.quick_lists_remove_item(window, cx);
                    });
                },
                Self::quick_lists_minus_icon(if remove_enabled {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let toolbar = div()
            .id("settings-quick-lists-toolbar")
            .test_support()
            .relative()
            .w_full()
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .child(add_button)
            .child(remove_button);

        let list_body = if state.items.is_empty() {
            div()
                .id("settings-quick-lists-list")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .top(px(EMPTY_TEXT_TOP - 1. - TOOLBAR_HEIGHT))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("settings-quick-lists-empty")
                                .test_support()
                                .relative()
                                .left(px(1.))
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text_secondary)
                                .child(EMPTY_TEXT),
                        ),
                )
        } else {
            let mut rows = div().flex().flex_col().w_full();
            for (index, item) in state.items.iter().enumerate() {
                let is_selected = selected == Some(index);
                let display_name = if is_selected {
                    state.name_input.read(cx).value().to_string()
                } else {
                    item.name.clone()
                };
                let weak = cx.weak_entity();
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-quick-lists-item-{index}"
                        )))
                        .aria_label(display_name.clone())
                        .test_support()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .flex_none()
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .pr(px(8.))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .when(is_selected, |this| this.bg(s.menu_border))
                        .when(!is_selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(move |_: &ClickEvent, window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.quick_lists_select_item(index, window, cx);
                            });
                        })
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(display_name),
                        ),
                );
            }
            div()
                .id("settings-quick-lists-list")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    div()
                        .id("settings-quick-lists-scroll")
                        .test_support()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&state.list_scroll)
                        .pt(px(4.))
                        .pb(px(4.))
                        .pl(px(8.))
                        .pr(px(8.))
                        .child(rows),
                )
                .child(
                    keyide_ui::api::kit::component::scroll::Scrollbar::vertical(&state.list_scroll)
                        .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                        .styles(|styles| {
                            styles
                                .track(|track| track.bg(Hsla::transparent_black()).width(px(9.)))
                                .thumb(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                                .thumb_hover(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                                .thumb_active(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                        }),
                )
        };

        let left_panel = div()
            .id("settings-quick-lists-panel")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(LEFT_PANEL_WIDTH))
            .h(px(PAGE_HEIGHT))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(toolbar)
            .child(list_body);

        // ---------- 右栏：空态描述 / 条目编辑表单 ----------
        let right_panel: AnyElement = if let Some(item) = selected_item {
            let can_remove_action = state
                .selected_action
                .is_some_and(|index| index < item.actions.len());
            let can_up_action = state
                .selected_action
                .is_some_and(|index| index > 0 && index < item.actions.len());
            let can_down_action = state
                .selected_action
                .is_some_and(|index| index + 1 < item.actions.len());

            let name_input = Input::new(&state.name_input)
                .aria_label("显示名称")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let description_input = Input::new(&state.description_input)
                .aria_label("描述")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));

            let mut action_rows = div().flex().flex_col().w_full();
            for (index, action_id) in item.actions.iter().enumerate() {
                let is_selected = state.selected_action == Some(index);
                let label = if action_id == SEPARATOR_ID {
                    SEPARATOR_LABEL.to_string()
                } else {
                    action_title(ActionRegistry::global(cx), action_id)
                };
                let weak = cx.weak_entity();
                action_rows = action_rows.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-quick-lists-action-{index}"
                        )))
                        .aria_label(label.clone())
                        .test_support()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .flex_none()
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .pr(px(8.))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .when(is_selected, |this| this.bg(s.menu_border))
                        .when(!is_selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.quick_lists_ui.selected_action = Some(index);
                                cx.notify();
                            });
                        })
                        .child(div().overflow_hidden().whitespace_nowrap().child(label)),
                );
            }

            let actions_content: AnyElement = if item.actions.is_empty() {
                div()
                    .id("settings-quick-lists-empty-actions")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .top(px(EMPTY_ACTIONS_TEXT_TOP))
                    .flex()
                    .justify_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text_secondary)
                    .child(EMPTY_ACTIONS_TEXT)
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .relative()
                    .child(
                        div()
                            .id("settings-quick-lists-actions-scroll")
                            .test_support()
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&state.actions_scroll)
                            .pt(px(4.))
                            .pb(px(4.))
                            .pl(px(8.))
                            .pr(px(8.))
                            .child(action_rows),
                    )
                    .child(
                        keyide_ui::api::kit::component::scroll::Scrollbar::vertical(
                            &state.actions_scroll,
                        )
                        .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                        .styles(|styles| {
                            styles
                                .track(|track| track.bg(Hsla::transparent_black()).width(px(9.)))
                                .thumb(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                                .thumb_hover(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                                .thumb_active(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                        }),
                    )
                    .into_any_element()
            };

            let action_button_plus = {
                let weak = cx.weak_entity();
                Self::quick_lists_icon_button(
                    "settings-quick-lists-add-actions",
                    "添加操作",
                    1.,
                    true,
                    s,
                    move |_: &ClickEvent, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.quick_lists_open_actions_dialog(window, cx);
                        });
                    },
                    Self::quick_lists_plus_icon(s.icon),
                )
            };
            let action_button_separator = {
                let weak = cx.weak_entity();
                Self::quick_lists_icon_button(
                    "settings-quick-lists-add-separator",
                    "添加分隔符",
                    27.,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.quick_lists_add_separator(cx));
                    },
                    Self::quick_lists_separator_icon(s.icon),
                )
            };
            let action_button_remove = {
                let weak = cx.weak_entity();
                Self::quick_lists_icon_button(
                    "settings-quick-lists-remove-action",
                    "移除操作",
                    53.,
                    can_remove_action,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ =
                            weak.update(cx, |this, cx| this.quick_lists_remove_selected_action(cx));
                    },
                    Self::quick_lists_minus_icon(if can_remove_action {
                        s.icon
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    }),
                )
            };
            let action_button_up = {
                let weak = cx.weak_entity();
                Self::quick_lists_icon_button(
                    "settings-quick-lists-move-action-up",
                    "上移操作",
                    79.,
                    can_up_action,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.quick_lists_move_action(-1, cx));
                    },
                    Self::quick_lists_toolbar_icon(
                        MOVE_UP_SVG,
                        16.,
                        16.,
                        if can_up_action {
                            s.icon
                        } else {
                            hsla(TOOLBAR_DISABLED)
                        },
                    ),
                )
            };
            let action_button_down = {
                let weak = cx.weak_entity();
                Self::quick_lists_icon_button(
                    "settings-quick-lists-move-action-down",
                    "下移操作",
                    105.,
                    can_down_action,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.quick_lists_move_action(1, cx));
                    },
                    Self::quick_lists_toolbar_icon(
                        MOVE_DOWN_SVG,
                        16.,
                        16.,
                        if can_down_action {
                            s.icon
                        } else {
                            hsla(TOOLBAR_DISABLED)
                        },
                    ),
                )
            };
            let actions_toolbar = div()
                .relative()
                .h(px(TOOLBAR_HEIGHT))
                .w_full()
                .flex_none()
                .border_b_1()
                .border_color(s.border)
                .child(action_button_plus)
                .child(action_button_separator)
                .child(action_button_remove)
                .child(action_button_up)
                .child(action_button_down);

            let actions_box = div()
                .id("settings-quick-lists-actions-box")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(ACTIONS_TOP))
                .w(px(RIGHT_PANEL_WIDTH))
                .h(px(ACTIONS_HEIGHT))
                .border_1()
                .border_color(s.border)
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(actions_toolbar)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(actions_content),
                );

            let field_left = FIELD_LEFT - RIGHT_PANEL_LEFT;
            div()
                .id("settings-quick-lists-right")
                .test_support()
                .absolute()
                .left(px(RIGHT_PANEL_LEFT))
                .top(px(0.))
                .w(px(RIGHT_PANEL_WIDTH))
                .h(px(PAGE_HEIGHT))
                .child(
                    div()
                        .id("settings-quick-lists-name-label")
                        .test_support()
                        .absolute()
                        .left(px(1.))
                        .top(px(6.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child("显示名称:"),
                )
                .child(
                    div()
                        .id("settings-quick-lists-description-label")
                        .test_support()
                        .absolute()
                        .left(px(1.))
                        .top(px(46.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child("描述:"),
                )
                .child(
                    div()
                        .id("settings-quick-lists-name")
                        .test_support()
                        .absolute()
                        .left(px(field_left))
                        .top(px(6.))
                        .w(px(FIELD_WIDTH))
                        .h(px(28.))
                        .child(keyide_ui::api::kit::Styled::h(name_input, px(28.))),
                )
                .child(
                    div()
                        .id("settings-quick-lists-description")
                        .test_support()
                        .absolute()
                        .left(px(field_left))
                        .top(px(46.))
                        .w(px(FIELD_WIDTH))
                        .h(px(28.))
                        .child(keyide_ui::api::kit::Styled::h(description_input, px(28.))),
                )
                .child(actions_box)
                .into_any_element()
        } else {
            div()
                .id("settings-quick-lists-right")
                .test_support()
                .absolute()
                .left(px(RIGHT_PANEL_LEFT))
                .top(px(0.))
                .w(px(RIGHT_PANEL_WIDTH))
                .h(px(PAGE_HEIGHT))
                .flex()
                .items_center()
                .child(
                    div()
                        .id("settings-quick-lists-description-empty")
                        .test_support()
                        .w_full()
                        .h(px(PAGE_HEIGHT))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .pl(px(26.))
                        .pr(px(24.))
                        .text_size(px(13.))
                        .line_height(px(17.))
                        .text_color(s.text)
                        .child(
                            div()
                                .id("settings-quick-lists-description-text")
                                .test_support()
                                .w_full()
                                .child(DESCRIPTION_TEXT),
                        ),
                )
                .into_any_element()
        };

        // ---------- 「将操作添加到快速列表」弹层 ----------
        let dialog_overlay: Option<AnyElement> = state.dialog.as_ref().map(|dialog| {
            let registry = ActionRegistry::global(cx);
            let query = dialog.search_input.read(cx).value().to_string();
            let rows = build_picker_rows(registry, &query, &dialog.expanded_groups);
            let mut list = div().flex().flex_col().w_full();
            if rows.is_empty() {
                list = list.child(
                    div()
                        .id("settings-quick-lists-dialog-empty")
                        .test_support()
                        .h(px(80.))
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.))
                        .text_color(s.text_secondary)
                        .child(DIALOG_EMPTY_TEXT),
                );
            }
            for row in rows {
                match row {
                    PickerRow::Group {
                        id,
                        title,
                        depth,
                        expanded,
                    } => {
                        let weak = cx.weak_entity();
                        let group_id = id.clone();
                        let chevron = if expanded {
                            CHEVRON_DOWN_SVG
                        } else {
                            CHEVRON_RIGHT_SVG
                        };
                        list = list.child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-quick-lists-dialog-group-{}",
                                    slug(&id)
                                )))
                                .aria_label(title.clone())
                                .test_support()
                                .h(px(ROW_HEIGHT))
                                .w_full()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .pl(px(4. + depth as f32 * 14.))
                                .cursor_pointer()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .hover(|style| style.bg(s.row_hover_bg))
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.quick_lists_toggle_dialog_group(group_id.clone(), cx);
                                    });
                                })
                                .child(
                                    keyide_ui::api::kit::component::Icon::default()
                                        .data(chevron)
                                        .size(px(8.))
                                        .text_color(s.text_secondary),
                                )
                                .child(title),
                        );
                    }
                    PickerRow::Action { id, title, depth } => {
                        let checked = dialog.selected_actions.contains(&id);
                        let weak = cx.weak_entity();
                        let action_id = id.clone();
                        list = list.child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-quick-lists-dialog-action-{}",
                                    slug(&id)
                                )))
                                .aria_label(title.clone())
                                .test_support()
                                .h(px(ROW_HEIGHT))
                                .w_full()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .pl(px(8. + depth as f32 * 14.))
                                .pr(px(8.))
                                .cursor_pointer()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .hover(|style| style.bg(s.row_hover_bg))
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.quick_lists_toggle_dialog_action(
                                            action_id.clone(),
                                            cx,
                                        );
                                    });
                                })
                                .child(Self::quick_lists_dialog_checkbox(checked, s))
                                .child(div().overflow_hidden().whitespace_nowrap().child(title)),
                        );
                    }
                }
            }

            let search_input = Input::new(&dialog.search_input)
                .aria_label("搜索操作")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let weak_cancel = cx.weak_entity();
            let weak_ok = cx.weak_entity();
            let dialog_panel = div()
                .id("settings-quick-lists-dialog")
                .test_support()
                .absolute()
                .left(px((PAGE_WIDTH - 420.) / 2.))
                .top(px(36.))
                .w(px(420.))
                .h(px(448.))
                .p(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .flex()
                .flex_col()
                .gap(px(8.))
                .occlude()
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(DIALOG_TITLE),
                )
                .child(
                    div()
                        .id("settings-quick-lists-dialog-search")
                        .test_support()
                        .w_full()
                        .h(px(28.))
                        .child(keyide_ui::api::kit::Styled::h(search_input, px(28.))),
                )
                .child(
                    div()
                        .id("settings-quick-lists-dialog-list")
                        .test_support()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(s.border)
                        .bg(s.content_bg)
                        .overflow_hidden()
                        .child(
                            div()
                                .id("settings-quick-lists-dialog-scroll")
                                .test_support()
                                .relative()
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&state.dialog_scroll)
                                .pt(px(4.))
                                .pb(px(4.))
                                .child(list),
                        )
                        .child(
                            keyide_ui::api::kit::component::scroll::Scrollbar::vertical(
                                &state.dialog_scroll,
                            )
                            .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                            .styles(|styles| {
                                styles
                                    .track(|track| {
                                        track.bg(Hsla::transparent_black()).width(px(9.))
                                    })
                                    .thumb(|thumb| {
                                        thumb
                                            .bg(s.scrollbar_thumb)
                                            .width(px(7.))
                                            .inset(px(2.))
                                            .radius(px(3.5))
                                    })
                                    .thumb_hover(|thumb| {
                                        thumb
                                            .bg(s.scrollbar_thumb)
                                            .width(px(7.))
                                            .inset(px(2.))
                                            .radius(px(3.5))
                                    })
                                    .thumb_active(|thumb| {
                                        thumb
                                            .bg(s.scrollbar_thumb)
                                            .width(px(7.))
                                            .inset(px(2.))
                                            .radius(px(3.5))
                                    })
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-quick-lists-dialog-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_cancel.update(cx, |this, cx| {
                                    this.quick_lists_cancel_actions_dialog(cx)
                                });
                            },
                        ))
                        .child(controls::outline_button(
                            "settings-quick-lists-dialog-ok",
                            "确定",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_ok.update(cx, |this, cx| {
                                    this.quick_lists_confirm_actions_dialog(cx)
                                });
                            },
                        )),
                );

            div()
                .id("settings-quick-lists-dialog-layer")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .child(
                    div()
                        .id("settings-quick-lists-dialog-backdrop")
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size_full()
                        .occlude(),
                )
                .child(dialog_panel)
                .into_any_element()
        });

        let mut page = div()
            .id("settings-quick-lists-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(left_panel)
            .child(right_panel);
        if let Some(dialog) = dialog_overlay {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}
