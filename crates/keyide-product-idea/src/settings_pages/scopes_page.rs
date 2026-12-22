//! 设置窗口「作用域」页（`scopes`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `ScopeChooserConfigurable.java` / `ScopeConfigurable.java`（_ref）：
//! MasterDetails 布局——左侧 125px 列表（工具栏 + 带下拉清除/复制/另存为/溢出 ›，空态
//! 「未添加作用域。」），x381 分隔线，右侧详情区（空态「在此处选择作用域以查看或编辑其详细信息」）；
//! 添加弹层（本地/共享）→ 名称输入对话框（预定义名称/重复校验）；选中后可编辑名称/模式、
//! 通过 VCS 共享、复制、另存为相反作用域、上移/下移、删除。Apply 持久化 names/shared/patterns。
//! 布局对照 `.scratch/idea-ref/settings/scopes.png`（884×692）：左栏 x256..381、分隔线 x381、
//! 工具栏底线 y98、空态文字左 (264,277)/右 (503,352)。

use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.scopes";
const KEY_TITLES: [&str; 3] = ["names", "shared", "patterns"];
const PREDEFINED_NAMES: [&str; 4] = ["非项目文件", "测试", "Non-Project Files", "Tests"];
const TOOLBAR_DISABLED: u32 = 0x5A5A5A;

const ADD_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7.5 1V14M1 7.5H14" stroke="#000000" stroke-width="1" shape-rendering="crispEdges"/><path d="M15 12V16H11Z" fill="#000000"/></svg>"##;
const MINUS_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2 7.5H15" stroke="#000000" stroke-width="1" shape-rendering="crispEdges"/></svg>"##;
const COPY_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="5.5" y="2.5" width="8" height="8.5" rx="1.2" stroke="#000000" stroke-width="1"/><rect x="2.5" y="5.5" width="8" height="8.5" rx="1.2" stroke="#000000" stroke-width="1"/><path d="M4.5 8H8.5M4.5 10H8.5M4.5 12H7.5" stroke="#000000" stroke-width="1"/></svg>"##;
const SAVE_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M3 2.5H11L13.5 5V13.5H3V2.5Z" stroke="#000000" stroke-width="1"/><path d="M5.5 2.5V6H10.5V2.5" stroke="#000000" stroke-width="1"/><path d="M5.5 13.5V9.5H11V13.5" stroke="#000000" stroke-width="1"/></svg>"##;
const CHEVRON_RIGHT_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M6.5 4.2L10.3 8L6.5 11.8" stroke="#000000" stroke-width="1.4" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const HELP_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="7" cy="7" r="6.2" stroke="#000000" stroke-width="1"/><path d="M5.2 5.3C5.2 4.2 6 3.4 7.1 3.4C8.2 3.4 9 4.1 9 5.2C9 6 8.5 6.4 7.9 6.8C7.4 7.1 7.2 7.4 7.2 7.9V8.3" stroke="#000000" stroke-width="1.1" stroke-linecap="round"/><circle cx="7" cy="10.6" r="0.8" fill="#000000"/></svg>"##;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ScopeRow {
    name: String,
    pattern: String,
    shared: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ScopePopup {
    None,
    AddMenu,
    OverflowMenu,
    AddDialog {
        shared: bool,
        save_as: bool,
        pattern: String,
    },
}

/// 作用域页草稿状态。
pub(super) struct ScopesUiState {
    scopes: Vec<ScopeRow>,
    baseline: Vec<ScopeRow>,
    selected: Option<usize>,
    popup: ScopePopup,
    dialog_input: Entity<InputState>,
    name_input: Entity<InputState>,
    pattern_input: Entity<InputState>,
    dialog_error: Option<String>,
    loading_fields: bool,
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn disabled_toolbar_color() -> Hsla {
    Hsla::from(Rgba {
        r: f32::from(((TOOLBAR_DISABLED >> 16) & 0xFF) as u8) / 255.0,
        g: f32::from(((TOOLBAR_DISABLED >> 8) & 0xFF) as u8) / 255.0,
        b: f32::from((TOOLBAR_DISABLED & 0xFF) as u8) / 255.0,
        a: 1.0,
    })
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in KEY_TITLES {
        let default = Value::Array(Vec::new());
        let is_shared = key == "shared";
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default,
            move |value| match value {
                Value::Array(items) if is_shared && items.iter().all(|item| item.is_boolean()) => {
                    Ok(())
                }
                Value::Array(items) if !is_shared && items.iter().all(|item| item.is_string()) => {
                    Ok(())
                }
                _ => Err("作用域选项类型不符合定义".to_string()),
            },
        );
    }
}

fn read_strings(settings: &SettingsService, key: &str) -> Option<Vec<String>> {
    match settings.get_raw(&storage_key(key)) {
        Ok(Value::Array(items)) => {
            let values: Vec<String> = items
                .into_iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text),
                    _ => None,
                })
                .collect();
            Some(values)
        }
        _ => None,
    }
}

fn read_bools(settings: &SettingsService, key: &str) -> Option<Vec<bool>> {
    match settings.get_raw(&storage_key(key)) {
        Ok(Value::Array(items)) => {
            let values: Vec<bool> = items
                .into_iter()
                .filter_map(|item| match item {
                    Value::Bool(flag) => Some(flag),
                    _ => None,
                })
                .collect();
            Some(values)
        }
        _ => None,
    }
}

fn load_scopes(settings: Option<&SettingsService>) -> Vec<ScopeRow> {
    let Some(settings) = settings else {
        return Vec::new();
    };
    let Some(names) = read_strings(settings, "names") else {
        return Vec::new();
    };
    let shared = read_bools(settings, "shared").unwrap_or_default();
    let patterns = read_strings(settings, "patterns").unwrap_or_default();
    if names.len() != shared.len() || names.len() != patterns.len() {
        return Vec::new();
    }
    names
        .into_iter()
        .zip(shared)
        .zip(patterns)
        .map(|((name, shared), pattern)| ScopeRow {
            name,
            pattern,
            shared,
        })
        .collect()
}

fn string_list(values: &[String]) -> Value {
    Value::Array(values.iter().cloned().map(Value::String).collect())
}

fn bool_list(values: &[bool]) -> Value {
    Value::Array(values.iter().map(|flag| Value::Bool(*flag)).collect())
}

fn validate_scope_name(
    name: &str,
    rows: &[ScopeRow],
    skip: Option<usize>,
) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("作用域名称不能为空。".to_string());
    }
    if PREDEFINED_NAMES.contains(&trimmed) {
        return Err("作用域名称等于预定义的作用域名称或更改列表名称。".to_string());
    }
    if rows
        .iter()
        .enumerate()
        .any(|(index, row)| Some(index) != skip && row.name.trim() == trimmed)
    {
        return Err(format!("作用域名称重复: {trimmed}"));
    }
    Ok(trimmed.to_string())
}

fn validate_scopes(rows: &[ScopeRow]) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        let trimmed = row.name.trim();
        if trimmed.is_empty() {
            return Err("作用域名称不能为空。".to_string());
        }
        if PREDEFINED_NAMES.contains(&trimmed) {
            return Err("作用域名称等于预定义的作用域名称或更改列表名称。".to_string());
        }
        if !seen.insert(trimmed.to_string()) {
            return Err(format!("作用域名称重复: {trimmed}"));
        }
    }
    Ok(())
}

impl ScopesUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let baseline = load_scopes(settings);
        let dialog_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
        let name_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
        let pattern_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
        Self {
            scopes: baseline.clone(),
            baseline,
            selected: None,
            popup: ScopePopup::None,
            dialog_input,
            name_input,
            pattern_input,
            dialog_error: None,
            loading_fields: false,
        }
    }

    fn effective_rows(&self, cx: &App) -> Vec<ScopeRow> {
        let mut rows = self.scopes.clone();
        if let Some(index) = self.selected
            && let Some(row) = rows.get_mut(index)
        {
            row.name = self.name_input.read(cx).value().to_string();
            row.pattern = self.pattern_input.read(cx).value().to_string();
        }
        rows
    }

    fn flush_fields(&mut self, cx: &App) {
        if let Some(index) = self.selected
            && let Some(row) = self.scopes.get_mut(index)
        {
            row.name = self.name_input.read(cx).value().to_string();
            row.pattern = self.pattern_input.read(cx).value().to_string();
        }
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.effective_rows(cx) != self.baseline
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![
            self.dialog_input.clone(),
            self.name_input.clone(),
            self.pattern_input.clone(),
        ]
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let rows = self.effective_rows(cx);
        if rows == self.baseline {
            return Vec::new();
        }
        vec![
            (
                storage_key("names"),
                SettingScope::Application,
                string_list(
                    &rows
                        .iter()
                        .map(|row| row.name.trim().to_string())
                        .collect::<Vec<_>>(),
                ),
            ),
            (
                storage_key("shared"),
                SettingScope::Application,
                bool_list(&rows.iter().map(|row| row.shared).collect::<Vec<_>>()),
            ),
            (
                storage_key("patterns"),
                SettingScope::Application,
                string_list(
                    &rows
                        .iter()
                        .map(|row| row.pattern.clone())
                        .collect::<Vec<_>>(),
                ),
            ),
        ]
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.flush_fields(cx);
        for row in &mut self.scopes {
            row.name = row.name.trim().to_string();
        }
        self.baseline = self.scopes.clone();
        self.popup = ScopePopup::None;
        self.dialog_error = None;
    }

    fn reload(&mut self, settings: Option<&SettingsService>, window: &mut Window, cx: &mut App) {
        let scopes = load_scopes(settings);
        self.scopes = scopes.clone();
        self.baseline = scopes;
        self.selected = None;
        self.popup = ScopePopup::None;
        self.dialog_error = None;
        self.loading_fields = true;
        for input in [&self.name_input, &self.pattern_input, &self.dialog_input] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.loading_fields = false;
    }

    fn create_unique_name(&self) -> String {
        let base = "未命名";
        if !self.scopes.iter().any(|row| row.name == base) {
            return base.to_string();
        }
        let mut index = 1usize;
        loop {
            let candidate = format!("{base}{index}");
            if !self.scopes.iter().any(|row| row.name == candidate) {
                return candidate;
            }
            index += 1;
        }
    }
}

pub(super) fn watch_inputs(
    state: &ScopesUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    for input in [&state.name_input, &state.pattern_input] {
        subscriptions.push(cx.subscribe(input, |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
    }
    subscriptions.push(
        cx.subscribe(&state.dialog_input, |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }),
    );
    subscriptions
}

impl IdeaSettingsPages {
    pub(super) fn scopes_init(
        window: &mut Window,
        cx: &mut Context<Self>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> ScopesUiState {
        let _ = application;
        ScopesUiState::new(window, cx, settings)
    }

    fn scopes_load_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self
            .scopes_ui
            .selected
            .and_then(|index| self.scopes_ui.scopes.get(index))
            .cloned();
        self.scopes_ui.loading_fields = true;
        let (name, pattern) = selected
            .map(|row| (row.name, row.pattern))
            .unwrap_or_default();
        self.scopes_ui
            .name_input
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.scopes_ui
            .pattern_input
            .update(cx, |input, cx| input.set_value(pattern, window, cx));
        self.scopes_ui.loading_fields = false;
    }

    fn scopes_select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.scopes_ui.scopes.len() {
            return;
        }
        self.scopes_ui.flush_fields(cx);
        self.scopes_ui.selected = Some(index);
        self.scopes_ui.popup = ScopePopup::None;
        self.scopes_load_fields(window, cx);
        cx.notify();
    }

    fn scopes_toggle_add_menu(&mut self, cx: &mut Context<Self>) {
        self.scopes_ui.popup = if self.scopes_ui.popup == ScopePopup::AddMenu {
            ScopePopup::None
        } else {
            ScopePopup::AddMenu
        };
        self.scopes_ui.dialog_error = None;
        cx.notify();
    }

    fn scopes_open_add_dialog(
        &mut self,
        shared: bool,
        save_as: bool,
        pattern: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_name = self.scopes_ui.create_unique_name();
        self.scopes_ui
            .dialog_input
            .update(cx, |input, cx| input.set_value(default_name, window, cx));
        self.scopes_ui.popup = ScopePopup::AddDialog {
            shared,
            save_as,
            pattern,
        };
        self.scopes_ui.dialog_error = None;
        cx.notify();
    }

    fn scopes_cancel_dialog(&mut self, cx: &mut Context<Self>) {
        self.scopes_ui.popup = ScopePopup::None;
        self.scopes_ui.dialog_error = None;
        cx.notify();
    }

    fn scopes_confirm_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ScopePopup::AddDialog {
            shared,
            save_as,
            pattern,
        } = self.scopes_ui.popup.clone()
        else {
            return;
        };
        let raw = self.scopes_ui.dialog_input.read(cx).value().to_string();
        let _ = save_as;
        let name = match validate_scope_name(&raw, &self.scopes_ui.scopes, None) {
            Ok(name) => name,
            Err(error) => {
                self.scopes_ui.dialog_error = Some(error);
                cx.notify();
                return;
            }
        };
        self.scopes_ui.flush_fields(cx);
        self.scopes_ui.scopes.push(ScopeRow {
            name,
            pattern,
            shared,
        });
        let index = self.scopes_ui.scopes.len() - 1;
        self.scopes_ui.selected = Some(index);
        self.scopes_ui.popup = ScopePopup::None;
        self.scopes_ui.dialog_error = None;
        self.scopes_load_fields(window, cx);
        cx.notify();
    }

    fn scopes_toggle_shared(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.scopes_ui.selected
            && let Some(row) = self.scopes_ui.scopes.get_mut(index)
        {
            row.shared = !row.shared;
            cx.notify();
        }
    }

    fn scopes_show_shared_help(&mut self, cx: &mut Context<Self>) {
        self.view_message(
            "共享配置存储在 .idea 目录中，其他团队成员可以通过 VCS 使用。",
            cx,
        );
    }

    fn scopes_remove_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.scopes_ui.selected else {
            return;
        };
        if index >= self.scopes_ui.scopes.len() {
            return;
        }
        self.scopes_ui.flush_fields(cx);
        self.scopes_ui.scopes.remove(index);
        self.scopes_ui.selected = if self.scopes_ui.scopes.is_empty() {
            None
        } else {
            Some(index.min(self.scopes_ui.scopes.len() - 1))
        };
        self.scopes_ui.popup = ScopePopup::None;
        self.scopes_load_fields(window, cx);
        cx.notify();
    }

    fn scopes_copy_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.scopes_ui.selected else {
            return;
        };
        self.scopes_ui.flush_fields(cx);
        let Some(source) = self.scopes_ui.scopes.get(index).cloned() else {
            return;
        };
        let name = self.scopes_ui.create_unique_name();
        let insert_at = index + 1;
        self.scopes_ui.scopes.insert(
            insert_at,
            ScopeRow {
                name,
                pattern: source.pattern,
                shared: source.shared,
            },
        );
        self.scopes_ui.selected = Some(insert_at);
        self.scopes_ui.popup = ScopePopup::None;
        self.scopes_load_fields(window, cx);
        cx.notify();
    }

    fn scopes_save_as_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.scopes_ui.selected else {
            return;
        };
        self.scopes_ui.flush_fields(cx);
        let Some(source) = self.scopes_ui.scopes.get(index).cloned() else {
            return;
        };
        self.scopes_open_add_dialog(!source.shared, true, source.pattern, window, cx);
    }

    fn scopes_toggle_overflow(&mut self, cx: &mut Context<Self>) {
        self.scopes_ui.popup = if self.scopes_ui.popup == ScopePopup::OverflowMenu {
            ScopePopup::None
        } else {
            ScopePopup::OverflowMenu
        };
        cx.notify();
    }

    fn scopes_move_selected(&mut self, delta: i32, cx: &mut Context<Self>) {
        let Some(index) = self.scopes_ui.selected else {
            return;
        };
        let target = if delta < 0 {
            if index == 0 {
                return;
            }
            index - 1
        } else {
            if index + 1 >= self.scopes_ui.scopes.len() {
                return;
            }
            index + 1
        };
        self.scopes_ui.flush_fields(cx);
        self.scopes_ui.scopes.swap(index, target);
        self.scopes_ui.selected = Some(target);
        self.scopes_ui.popup = ScopePopup::None;
        cx.notify();
    }

    pub(super) fn scopes_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.scopes_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn scopes_value(&self, key: &str, cx: &App) -> Option<String> {
        let rows = self.scopes_ui.effective_rows(cx);
        Some(match key {
            "names" => rows
                .iter()
                .map(|row| row.name.clone())
                .collect::<Vec<_>>()
                .join(";"),
            "shared" => rows
                .iter()
                .map(|row| row.shared.to_string())
                .collect::<Vec<_>>()
                .join(";"),
            "patterns" => rows
                .iter()
                .map(|row| row.pattern.clone())
                .collect::<Vec<_>>()
                .join(";"),
            _ => return None,
        })
    }

    pub fn scopes_is_dirty(&self, cx: &App) -> bool {
        self.scopes_ui.is_dirty(cx)
    }

    pub fn scopes_selected(&self) -> Option<usize> {
        self.scopes_ui.selected
    }

    pub fn scopes_popup(&self) -> &'static str {
        match self.scopes_ui.popup {
            ScopePopup::None => "none",
            ScopePopup::AddMenu => "add_menu",
            ScopePopup::OverflowMenu => "overflow_menu",
            ScopePopup::AddDialog { .. } => "add_dialog",
        }
    }

    pub fn scopes_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "dialog" => Some(self.scopes_ui.dialog_input.clone()),
            "name" => Some(self.scopes_ui.name_input.clone()),
            "pattern" => Some(self.scopes_ui.pattern_input.clone()),
            _ => None,
        }
    }

    pub(super) fn scopes_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.scopes_ui.build_updates(cx)
    }

    pub(super) fn validate_scopes(&self, cx: &App) -> Result<(), String> {
        validate_scopes(&self.scopes_ui.effective_rows(cx))
    }

    pub(super) fn scopes_mark_saved(&mut self, cx: &App) {
        self.scopes_ui.mark_saved(cx);
    }

    pub(super) fn scopes_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.scopes_ui;
        let total = state.scopes.len();
        let selected = state.selected;
        let can_delete = selected.is_some();
        let can_copy = selected.is_some();
        let can_save_as = selected.is_some();
        let can_up = selected.is_some_and(|index| index > 0);
        let can_down = selected.is_some_and(|index| index + 1 < total);

        let toolbar_button =
            |id: &'static str,
             aria: &'static str,
             icon: &'static [u8],
             left: f32,
             width: f32,
             enabled: bool,
             always_light: bool,
             s: &Settings,
             cx: &mut Context<Self>,
             action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                div()
                    .id(id)
                    .aria_label(aria)
                    .test_support()
                    .absolute()
                    .left(px(left))
                    .top(px(-2.))
                    .w(px(width))
                    .h(px(24.))
                    .rounded(px(3.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(enabled, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                action(this, window, cx)
                            }))
                    })
                    .child(
                        keyide_ui::api::kit::component::Icon::default()
                            .data(icon)
                            .size(px(16.))
                            .text_color(if enabled || always_light {
                                s.icon
                            } else {
                                disabled_toolbar_color()
                            }),
                    )
            };

        // 左栏 125px（页面视觉原点 x256,y76）
        let mut left_pane = div()
            .id("settings-scopes-left")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(125.))
            .h(px(565.))
            .child(
                div()
                    .id("settings-scopes-toolbar")
                    .test_support()
                    .relative()
                    .w(px(125.))
                    .h(px(23.))
                    .border_b_1()
                    .border_color(s.border)
                    .child(toolbar_button(
                        "settings-scopes-add",
                        "添加作用域",
                        ADD_SVG,
                        1.,
                        24.,
                        true,
                        false,
                        s,
                        cx,
                        |this, _, cx| this.scopes_toggle_add_menu(cx),
                    ))
                    .child(toolbar_button(
                        "settings-scopes-remove",
                        "删除作用域",
                        MINUS_SVG,
                        26.,
                        24.,
                        can_delete,
                        false,
                        s,
                        cx,
                        |this, window, cx| this.scopes_remove_selected(window, cx),
                    ))
                    .child(toolbar_button(
                        "settings-scopes-copy",
                        "复制配置",
                        COPY_SVG,
                        52.,
                        24.,
                        can_copy,
                        false,
                        s,
                        cx,
                        |this, window, cx| this.scopes_copy_selected(window, cx),
                    ))
                    .child(toolbar_button(
                        "settings-scopes-save-as",
                        "另存为",
                        SAVE_SVG,
                        78.,
                        24.,
                        can_save_as,
                        false,
                        s,
                        cx,
                        |this, window, cx| this.scopes_save_as_selected(window, cx),
                    ))
                    .child(toolbar_button(
                        "settings-scopes-overflow",
                        "更多操作",
                        CHEVRON_RIGHT_SVG,
                        105.,
                        20.,
                        true,
                        true,
                        s,
                        cx,
                        |this, _, cx| this.scopes_toggle_overflow(cx),
                    )),
            );
        if total == 0 {
            left_pane = left_pane.child(
                div()
                    .id("settings-scopes-empty-left")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(199.))
                    .w(px(125.))
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text_secondary)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_center()
                            .child("未添加作用域。"),
                    ),
            );
        } else {
            let mut rows = div()
                .absolute()
                .left(px(0.))
                .top(px(23.))
                .w(px(125.))
                .flex()
                .flex_col();
            for (index, row) in state.scopes.iter().enumerate() {
                let is_selected = selected == Some(index);
                let display_name = if is_selected {
                    state.name_input.read(cx).value().to_string()
                } else {
                    row.name.clone()
                };
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!("settings-scopes-row-{index}")))
                        .test_support()
                        .h(px(24.))
                        .w_full()
                        .flex()
                        .items_center()
                        .pl(px(6.))
                        .pr(px(4.))
                        .when(is_selected, |this| this.bg(s.row_selected_bg))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.scopes_select(index, window, cx);
                        }))
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child(display_name),
                        ),
                );
            }
            left_pane = left_pane.child(rows);
        }

        // 分隔线与右栏 502px
        let divider = div()
            .id("settings-scopes-divider")
            .test_support()
            .absolute()
            .left(px(125.))
            .top(px(0.))
            .w(px(1.))
            .h(px(565.))
            .bg(s.border);

        let mut right_pane = div()
            .id("settings-scopes-right")
            .test_support()
            .absolute()
            .left(px(126.))
            .top(px(0.))
            .w(px(502.))
            .h(px(565.))
            .relative();
        if total == 0 {
            right_pane = right_pane.child(
                div()
                    .id("settings-scopes-empty-right")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .top(px(274.))
                    .flex()
                    .justify_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child("在此处选择作用域以查看或编辑其详细信息"),
            );
        } else if let Some(index) = selected {
            let row = state.scopes.get(index);
            let shared = row.is_some_and(|row| row.shared);
            let weak_shared = cx.weak_entity();
            let name_input = Input::new(&state.name_input)
                .aria_label("作用域名称")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let name_input = keyide_ui::api::kit::Styled::h(name_input, px(28.));
            let pattern_input = Input::new(&state.pattern_input)
                .aria_label("作用域模式")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let pattern_input = keyide_ui::api::kit::Styled::h(pattern_input, px(28.));
            right_pane = right_pane.child(
                div()
                    .absolute()
                    .left(px(24.))
                    .top(px(14.))
                    .right(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(controls::checkbox_box(
                                "settings-scopes-shared",
                                shared,
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let _ = weak_shared
                                        .update(cx, |this, cx| this.scopes_toggle_shared(cx));
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .text_color(s.text)
                                    .child("通过 VCS 共享"),
                            )
                            .child(
                                div()
                                    .id("settings-scopes-shared-help")
                                    .aria_label("共享作用域说明")
                                    .test_support()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.scopes_show_shared_help(cx)
                                    }))
                                    .child(
                                        keyide_ui::api::kit::component::Icon::default()
                                            .data(HELP_SVG)
                                            .size(px(14.))
                                            .text_color(s.text_secondary),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .w(px(72.))
                                    .flex_none()
                                    .text_size(px(13.))
                                    .text_color(s.text)
                                    .child("名称:"),
                            )
                            .child(div().flex_1().child(name_input)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .w(px(72.))
                                    .flex_none()
                                    .text_size(px(13.))
                                    .text_color(s.text)
                                    .child("模式(&P):"),
                            )
                            .child(div().flex_1().child(pattern_input)),
                    ),
            );
        }

        // 弹层：添加菜单 / 溢出菜单 / 添加对话框
        let overlay: Option<AnyElement> = match &state.popup {
            ScopePopup::AddMenu => Some(
                div()
                    .id("settings-scopes-add-menu")
                    .test_support()
                    .absolute()
                    .left(px(2.))
                    .top(px(23.))
                    .w(px(120.))
                    .p(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .occlude()
                    .child(
                        div()
                            .id("settings-scopes-add-local")
                            .aria_label("本地")
                            .test_support()
                            .h(px(26.))
                            .px(px(8.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .text_size(px(13.))
                            .text_color(s.text)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.scopes_open_add_dialog(
                                    false,
                                    false,
                                    String::new(),
                                    window,
                                    cx,
                                );
                            }))
                            .child("本地"),
                    )
                    .child(
                        div()
                            .id("settings-scopes-add-shared")
                            .aria_label("共享")
                            .test_support()
                            .h(px(26.))
                            .px(px(8.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .text_size(px(13.))
                            .text_color(s.text)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.scopes_open_add_dialog(true, false, String::new(), window, cx);
                            }))
                            .child("共享"),
                    )
                    .into_any_element(),
            ),
            ScopePopup::OverflowMenu => {
                let item =
                    |id: &'static str,
                     label: &'static str,
                     enabled: bool,
                     s: &Settings,
                     cx: &mut Context<Self>,
                     action: fn(&mut Self, &mut Context<Self>)| {
                        div()
                            .id(id)
                            .aria_label(label)
                            .test_support()
                            .h(px(26.))
                            .px(px(8.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .text_size(px(13.))
                            .text_color(if enabled { s.text } else { s.text_disabled })
                            .when(enabled, |this| {
                                this.cursor_pointer()
                                    .hover(|style| style.bg(s.row_hover_bg))
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        action(this, cx)
                                    }))
                            })
                            .child(label)
                    };
                Some(
                    div()
                        .id("settings-scopes-overflow-menu")
                        .test_support()
                        .absolute()
                        .left(px(20.))
                        .top(px(23.))
                        .w(px(120.))
                        .p(px(4.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(s.menu_border)
                        .bg(s.menu_bg)
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .occlude()
                        .child(item(
                            "settings-scopes-move-up",
                            "上移",
                            can_up,
                            s,
                            cx,
                            |this, cx| this.scopes_move_selected(-1, cx),
                        ))
                        .child(item(
                            "settings-scopes-move-down",
                            "下移",
                            can_down,
                            s,
                            cx,
                            |this, cx| this.scopes_move_selected(1, cx),
                        ))
                        .into_any_element(),
                )
            }
            ScopePopup::AddDialog {
                shared, save_as, ..
            } => {
                let title = if *save_as {
                    if *shared {
                        "保存为共享作用域"
                    } else {
                        "保存为局部作用域"
                    }
                } else {
                    "添加新作用域"
                };
                let input = Input::new(&state.dialog_input)
                    .aria_label("名称")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                let input = keyide_ui::api::kit::Styled::h(input, px(28.));
                let mut dialog = div()
                    .id("settings-scopes-dialog")
                    .test_support()
                    .absolute()
                    .left(px(160.))
                    .top(px(120.))
                    .w(px(340.))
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
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .w(px(48.))
                                    .flex_none()
                                    .text_size(px(13.))
                                    .text_color(s.text)
                                    .child("名称:"),
                            )
                            .child(div().flex_1().child(input)),
                    );
                if let Some(error) = &state.dialog_error {
                    dialog = dialog.child(
                        div()
                            .id("settings-scopes-dialog-error")
                            .aria_label(error.clone())
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(15.))
                            .text_color(s.error)
                            .child(error.clone()),
                    );
                }
                dialog = dialog.child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-scopes-dialog-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.scopes_cancel_dialog(cx)
                            }),
                        ))
                        .child(controls::outline_button(
                            "settings-scopes-dialog-confirm",
                            "确定",
                            72.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.scopes_confirm_dialog(window, cx)
                            }),
                        )),
                );
                Some(dialog.into_any_element())
            }
            ScopePopup::None => None,
        };

        let mut page = div()
            .id("settings-scopes-page")
            .test_support()
            .relative()
            .left(px(-16.))
            .top(px(-9.))
            .w(px(596.))
            .h(px(4.))
            .child(left_pane)
            .child(divider)
            .child(right_pane);
        if let Some(overlay) = overlay {
            page = page.child(overlay);
        }
        page.into_any_element()
    }
}
