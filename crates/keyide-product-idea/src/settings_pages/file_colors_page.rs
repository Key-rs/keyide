//! 设置窗口「文件颜色」页（`file-colors`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `FileColorsConfigurable.kt` / `FileColorsModel.java` / `FileColorManagerImpl.java`（_ref）：
//! 顶部三复选框（启用文件颜色 / 在编辑器标签页中使用 / 在项目视图中使用，后两项依赖启用）；
//! 596×444 边框表格：工具栏（+ 带下拉、−、↑、↓）、三列表头（作用域/颜色/通过 VCS 共享 + 帮助）、
//! 行（作用域、带颜色底色与下拉箭头的颜色单元格、VCS 复选框）；默认两行 非项目文件=黄色、
//! 测试=绿色；表格下方两行说明与「管理作用域(&M)…」链接。
//! 布局对照 `.scratch/idea-ref/settings/file-colors.png`（884×692）：三复选框 y85；
//! 表格 (272,114) 596×444；工具栏分隔 y139；表头列分隔 x471/x669；行高 28；说明 y567/582；
//! 链接墨迹 (273,612)-(375,623)。颜色值取 ManyIslandsDark `FileColor.*`。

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

const PREFIX: &str = "idea.settings.file-colors";
const KEY_TITLES: [&str; 7] = [
    "enabled",
    "use_in_editor_tabs",
    "use_in_project_view",
    "local_scopes",
    "local_colors",
    "shared_scopes",
    "shared_colors",
];

/// 作用域 id 与中文展示名（NonProjectFilesScope/TestsScope presentableName，来自中文语言包）。
const SCOPES: [(&str, &str); 2] = [("Non-Project Files", "非项目文件"), ("Tests", "测试")];

/// 颜色调色板（顺序按中文展示名排序，对应 IDEA `FileColorManagerImpl.getColorNames()`；
/// 暗色值取 ManyIslandsDark `FileColor.*`）。
const COLORS: [(&str, &str, &str); 7] = [
    ("Orange", "橙色", "#45322B"),
    ("Gray", "灰色", "#35363B"),
    ("Rose", "玫瑰色", "#472B2B"),
    ("Violet", "紫色", "#3B3147"),
    ("Green", "绿色", "#1C261C"),
    ("Blue", "蓝色", "#1D3D3B"),
    ("Yellow", "黄色", "#291F1C"),
];
const CUSTOM_COLOR_NAME: &str = "自定义";

const TOOLBAR_DISABLED: u32 = 0x5A5A5A;

const ADD_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7.5 1V14M1 7.5H14" stroke="#000000" stroke-width="1" shape-rendering="crispEdges"/><path d="M15 12V16H11Z" fill="#000000"/></svg>"##;
const REMOVE_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2 7.5H15" stroke="#000000" stroke-width="1" shape-rendering="crispEdges"/></svg>"##;
const MOVE_UP_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 13V2M3.5 6.5L8.5 2L12.5 6.5M2.5 13.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const MOVE_DOWN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 2V13M3.5 8.5L8.5 13L12.5 8.5M2.5 1.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const HELP_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="7" cy="7" r="6.2" stroke="#000000" stroke-width="1"/><path d="M5.2 5.3C5.2 4.2 6 3.4 7.1 3.4C8.2 3.4 9 4.1 9 5.2C9 6 8.5 6.4 7.9 6.8C7.4 7.1 7.2 7.4 7.2 7.9V8.3" stroke="#000000" stroke-width="1.1" stroke-linecap="round"/><circle cx="7" cy="10.6" r="0.8" fill="#000000"/></svg>"##;

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileColorRow {
    scope: String,
    color: String,
}

impl FileColorRow {
    fn new(scope: &str, color: &str) -> Self {
        Self {
            scope: scope.to_string(),
            color: color.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PopupKind {
    None,
    AddScope,
    AddColor,
    RowColor(usize),
    CustomColor,
}

/// 文件颜色页草稿状态。
pub(super) struct FileColorsUiState {
    enabled: bool,
    use_in_editor_tabs: bool,
    use_in_project_view: bool,
    baseline_enabled: bool,
    baseline_tabs: bool,
    baseline_project_view: bool,
    local: Vec<FileColorRow>,
    shared: Vec<FileColorRow>,
    baseline_local: Vec<FileColorRow>,
    baseline_shared: Vec<FileColorRow>,
    selected: Option<usize>,
    popup: PopupKind,
    pending_scope: Option<(String, &'static str)>,
    custom_color: String,
    custom_input: Entity<InputState>,
    custom_error: Option<String>,
}

#[derive(Clone)]
struct Snapshot {
    enabled: bool,
    use_in_editor_tabs: bool,
    use_in_project_view: bool,
    local: Vec<FileColorRow>,
    shared: Vec<FileColorRow>,
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn scope_label(scope: &str) -> &str {
    SCOPES
        .iter()
        .find(|(id, _)| *id == scope)
        .map(|(_, label)| *label)
        .unwrap_or(scope)
}

fn color_name(id: &str) -> &str {
    COLORS
        .iter()
        .find(|(cid, _, _)| *cid == id)
        .map(|(_, name, _)| *name)
        .unwrap_or(CUSTOM_COLOR_NAME)
}

fn parse_hex_color(raw: &str) -> Option<Hsla> {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Hsla::from(Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }))
}

fn color_hsla(id: &str) -> Hsla {
    COLORS
        .iter()
        .find(|(cid, _, _)| *cid == id)
        .and_then(|(_, _, hex)| parse_hex_color(hex))
        .or_else(|| parse_hex_color(id))
        .unwrap_or_else(|| parse_hex_color("#191A1C").unwrap_or_else(Hsla::black))
}

fn disabled_toolbar_color() -> Hsla {
    Hsla::from(Rgba {
        r: f32::from(((TOOLBAR_DISABLED >> 16) & 0xFF) as u8) / 255.0,
        g: f32::from(((TOOLBAR_DISABLED >> 8) & 0xFF) as u8) / 255.0,
        b: f32::from((TOOLBAR_DISABLED & 0xFF) as u8) / 255.0,
        a: 1.0,
    })
}

fn string_list(values: &[String]) -> Value {
    Value::Array(values.iter().cloned().map(Value::String).collect())
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let defaults = default_snapshot();
    for key in KEY_TITLES {
        let (default, is_bool) = match key {
            "enabled" => (Value::Bool(defaults.enabled), true),
            "use_in_editor_tabs" => (Value::Bool(defaults.use_in_editor_tabs), true),
            "use_in_project_view" => (Value::Bool(defaults.use_in_project_view), true),
            "local_scopes" => (
                string_list(
                    &defaults
                        .local
                        .iter()
                        .map(|r| r.scope.clone())
                        .collect::<Vec<_>>(),
                ),
                false,
            ),
            "local_colors" => (
                string_list(
                    &defaults
                        .local
                        .iter()
                        .map(|r| r.color.clone())
                        .collect::<Vec<_>>(),
                ),
                false,
            ),
            "shared_scopes" => (Value::Array(Vec::new()), false),
            "shared_colors" => (Value::Array(Vec::new()), false),
            _ => (Value::Null, false),
        };
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default,
            move |value| match value {
                Value::Bool(_) if is_bool => Ok(()),
                Value::Array(items) if !is_bool && items.iter().all(|item| item.is_string()) => {
                    Ok(())
                }
                _ => Err("文件颜色选项类型不符合定义".to_string()),
            },
        );
    }
}

fn default_snapshot() -> Snapshot {
    // 参考实拍（system-settings.file-colors 对应 file-colors.png）：启用文件颜色未勾选，
    // 编辑器标签页/项目视图两项保持默认勾选并呈禁用态。
    Snapshot {
        enabled: false,
        use_in_editor_tabs: true,
        use_in_project_view: true,
        local: vec![
            FileColorRow::new("Non-Project Files", "Yellow"),
            FileColorRow::new("Tests", "Green"),
        ],
        shared: Vec::new(),
    }
}

fn read_string_list(settings: &SettingsService, key: &str) -> Option<Vec<String>> {
    match settings.get_raw(&storage_key(key)) {
        Ok(Value::Array(items)) => Some(
            items
                .into_iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text),
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    }
}

fn load_snapshot(settings: Option<&SettingsService>) -> Snapshot {
    let mut snapshot = default_snapshot();
    let Some(settings) = settings else {
        return snapshot;
    };
    if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key("enabled")) {
        snapshot.enabled = value;
    }
    if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key("use_in_editor_tabs")) {
        snapshot.use_in_editor_tabs = value;
    }
    if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key("use_in_project_view")) {
        snapshot.use_in_project_view = value;
    }
    let rows_from = |scopes_key: &str, colors_key: &str| -> Option<Vec<FileColorRow>> {
        let scopes = read_string_list(settings, scopes_key)?;
        let colors = read_string_list(settings, colors_key)?;
        if scopes.len() != colors.len() {
            return None;
        }
        Some(
            scopes
                .into_iter()
                .zip(colors)
                .map(|(scope, color)| FileColorRow { scope, color })
                .collect(),
        )
    };
    if let Some(local) = rows_from("local_scopes", "local_colors") {
        snapshot.local = local;
    }
    if let Some(shared) = rows_from("shared_scopes", "shared_colors") {
        snapshot.shared = shared;
    }
    snapshot
}

impl FileColorsUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let baseline = load_snapshot(settings);
        let custom_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
        Self {
            enabled: baseline.enabled,
            use_in_editor_tabs: baseline.use_in_editor_tabs,
            use_in_project_view: baseline.use_in_project_view,
            baseline_enabled: baseline.enabled,
            baseline_tabs: baseline.use_in_editor_tabs,
            baseline_project_view: baseline.use_in_project_view,
            local: baseline.local.clone(),
            shared: baseline.shared.clone(),
            baseline_local: baseline.local,
            baseline_shared: baseline.shared,
            selected: None,
            popup: PopupKind::None,
            pending_scope: None,
            custom_color: String::new(),
            custom_input,
            custom_error: None,
        }
    }

    fn total_rows(&self) -> usize {
        self.local.len() + self.shared.len()
    }

    fn row(&self, index: usize) -> Option<&FileColorRow> {
        if index < self.local.len() {
            self.local.get(index)
        } else {
            self.shared.get(index - self.local.len())
        }
    }

    fn row_mut(&mut self, index: usize) -> Option<&mut FileColorRow> {
        if index < self.local.len() {
            self.local.get_mut(index)
        } else {
            self.shared.get_mut(index - self.local.len())
        }
    }

    fn canonical_snapshot(&self) -> Snapshot {
        Snapshot {
            enabled: self.enabled,
            use_in_editor_tabs: self.use_in_editor_tabs,
            use_in_project_view: self.use_in_project_view,
            local: self.local.clone(),
            shared: self.shared.clone(),
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.enabled != self.baseline_enabled
            || self.use_in_editor_tabs != self.baseline_tabs
            || self.use_in_project_view != self.baseline_project_view
            || self.local != self.baseline_local
            || self.shared != self.baseline_shared
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.custom_input.clone()]
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        let mut push_bool = |key: &str, value: bool, baseline: bool| {
            if value != baseline {
                updates.push((
                    storage_key(key),
                    SettingScope::Application,
                    Value::Bool(value),
                ));
            }
        };
        push_bool("enabled", self.enabled, self.baseline_enabled);
        push_bool(
            "use_in_editor_tabs",
            self.use_in_editor_tabs,
            self.baseline_tabs,
        );
        push_bool(
            "use_in_project_view",
            self.use_in_project_view,
            self.baseline_project_view,
        );
        let mut push_rows = |scopes_key: &str,
                             colors_key: &str,
                             rows: &[FileColorRow],
                             baseline: &[FileColorRow]| {
            if rows != baseline {
                updates.push((
                    storage_key(scopes_key),
                    SettingScope::Application,
                    string_list(&rows.iter().map(|r| r.scope.clone()).collect::<Vec<_>>()),
                ));
                updates.push((
                    storage_key(colors_key),
                    SettingScope::Application,
                    string_list(&rows.iter().map(|r| r.color.clone()).collect::<Vec<_>>()),
                ));
            }
        };
        push_rows(
            "local_scopes",
            "local_colors",
            &self.local,
            &self.baseline_local,
        );
        push_rows(
            "shared_scopes",
            "shared_colors",
            &self.shared,
            &self.baseline_shared,
        );
        updates
    }

    pub(super) fn mark_saved(&mut self) {
        let snapshot = self.canonical_snapshot();
        self.baseline_enabled = snapshot.enabled;
        self.baseline_tabs = snapshot.use_in_editor_tabs;
        self.baseline_project_view = snapshot.use_in_project_view;
        self.baseline_local = snapshot.local;
        self.baseline_shared = snapshot.shared;
        self.popup = PopupKind::None;
        self.custom_error = None;
    }

    fn reload(&mut self, settings: Option<&SettingsService>, window: &mut Window, cx: &mut App) {
        let snapshot = load_snapshot(settings);
        self.enabled = snapshot.enabled;
        self.use_in_editor_tabs = snapshot.use_in_editor_tabs;
        self.use_in_project_view = snapshot.use_in_project_view;
        self.baseline_enabled = snapshot.enabled;
        self.baseline_tabs = snapshot.use_in_editor_tabs;
        self.baseline_project_view = snapshot.use_in_project_view;
        self.local = snapshot.local.clone();
        self.shared = snapshot.shared.clone();
        self.baseline_local = snapshot.local;
        self.baseline_shared = snapshot.shared;
        self.selected = None;
        self.popup = PopupKind::None;
        self.pending_scope = None;
        self.custom_error = None;
        self.custom_input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn can_move_up(&self, index: usize) -> bool {
        if index < self.local.len() {
            index > 0
        } else {
            index > self.local.len()
        }
    }

    fn can_move_down(&self, index: usize) -> bool {
        if index < self.local.len() {
            index + 1 < self.local.len()
        } else {
            index + 1 < self.total_rows()
        }
    }

    fn add_or_update_local(&mut self, scope: &str, color: &str) {
        if let Some(pos) = self.local.iter().position(|row| row.scope == scope) {
            self.local[pos].color = color.to_string();
            self.selected = Some(pos);
        } else {
            self.local.insert(0, FileColorRow::new(scope, color));
            self.selected = Some(0);
        }
    }
}

pub(super) fn watch_inputs(
    state: &FileColorsUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    vec![
        cx.subscribe(&state.custom_input, |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }),
    ]
}

impl IdeaSettingsPages {
    pub(super) fn file_colors_init(
        window: &mut Window,
        cx: &mut Context<Self>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> FileColorsUiState {
        let _ = application;
        FileColorsUiState::new(window, cx, settings)
    }

    fn file_colors_toggle_enabled(&mut self, cx: &mut Context<Self>) {
        self.file_colors_ui.enabled = !self.file_colors_ui.enabled;
        cx.notify();
    }

    fn file_colors_toggle_tabs(&mut self, cx: &mut Context<Self>) {
        if self.file_colors_ui.enabled {
            self.file_colors_ui.use_in_editor_tabs = !self.file_colors_ui.use_in_editor_tabs;
            cx.notify();
        }
    }

    fn file_colors_toggle_project_view(&mut self, cx: &mut Context<Self>) {
        if self.file_colors_ui.enabled {
            self.file_colors_ui.use_in_project_view = !self.file_colors_ui.use_in_project_view;
            cx.notify();
        }
    }

    fn file_colors_select_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.file_colors_ui.total_rows() {
            self.file_colors_ui.selected = Some(index);
            self.file_colors_ui.popup = PopupKind::None;
            cx.notify();
        }
    }

    fn file_colors_toggle_vcs(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.file_colors_ui.total_rows() {
            return;
        }
        let state = &mut self.file_colors_ui;
        if index < state.local.len() {
            let row = state.local.remove(index);
            if let Some(pos) = state.shared.iter().position(|r| r.scope == row.scope) {
                state.shared[pos].color = row.color;
                state.selected = Some(state.local.len() + pos);
            } else {
                state.shared.insert(0, row);
                state.selected = Some(state.local.len());
            }
        } else {
            let shared_index = index - state.local.len();
            let row = state.shared.remove(shared_index);
            if let Some(pos) = state.local.iter().position(|r| r.scope == row.scope) {
                state.local[pos].color = row.color;
                state.selected = Some(pos);
            } else {
                state.local.push(row);
                state.selected = Some(state.local.len() - 1);
            }
        }
        state.popup = PopupKind::None;
        cx.notify();
    }

    fn file_colors_remove_selected(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.file_colors_ui.selected else {
            return;
        };
        let state = &mut self.file_colors_ui;
        if index < state.local.len() {
            state.local.remove(index);
        } else if index - state.local.len() < state.shared.len() {
            state.shared.remove(index - state.local.len());
        }
        state.selected = None;
        state.popup = PopupKind::None;
        cx.notify();
    }

    fn file_colors_move_selected(&mut self, delta: i32, cx: &mut Context<Self>) {
        let Some(index) = self.file_colors_ui.selected else {
            return;
        };
        let state = &mut self.file_colors_ui;
        let target = if delta < 0 {
            if !state.can_move_up(index) {
                return;
            }
            index - 1
        } else {
            if !state.can_move_down(index) {
                return;
            }
            index + 1
        };
        if index < state.local.len() && target < state.local.len() {
            state.local.swap(index, target);
        } else if index >= state.local.len() && target >= state.local.len() {
            state
                .shared
                .swap(index - state.local.len(), target - state.local.len());
        } else {
            return;
        }
        state.selected = Some(target);
        state.popup = PopupKind::None;
        cx.notify();
    }

    fn file_colors_open_add_popup(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.file_colors_ui;
        state.popup = if state.popup == PopupKind::AddScope {
            PopupKind::None
        } else {
            PopupKind::AddScope
        };
        state.pending_scope = None;
        cx.notify();
    }

    fn file_colors_add_scope_chosen(&mut self, scope: &str, cx: &mut Context<Self>) {
        self.file_colors_ui.pending_scope = Some((scope.to_string(), "Yellow"));
        self.file_colors_ui.popup = PopupKind::AddColor;
        cx.notify();
    }

    fn file_colors_add_color_chosen(&mut self, color: &str, cx: &mut Context<Self>) {
        let Some((scope, _)) = self.file_colors_ui.pending_scope.clone() else {
            return;
        };
        if color == CUSTOM_COLOR_NAME {
            self.file_colors_ui.custom_color = String::new();
            self.file_colors_ui.custom_error = None;
            self.file_colors_ui.popup = PopupKind::CustomColor;
            cx.notify();
            return;
        }
        self.file_colors_ui.add_or_update_local(&scope, color);
        self.file_colors_ui.popup = PopupKind::None;
        self.file_colors_ui.pending_scope = None;
        cx.notify();
    }

    fn file_colors_open_row_color(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.file_colors_ui.total_rows() {
            return;
        }
        let state = &mut self.file_colors_ui;
        state.selected = Some(index);
        state.popup = if state.popup == PopupKind::RowColor(index) {
            PopupKind::None
        } else {
            PopupKind::RowColor(index)
        };
        cx.notify();
    }

    fn file_colors_row_color_chosen(&mut self, index: usize, color: &str, cx: &mut Context<Self>) {
        if color == CUSTOM_COLOR_NAME {
            self.file_colors_ui.custom_color = String::new();
            self.file_colors_ui.custom_error = None;
            self.file_colors_ui.selected = Some(index);
            self.file_colors_ui.popup = PopupKind::CustomColor;
            cx.notify();
            return;
        }
        if let Some(row) = self.file_colors_ui.row_mut(index) {
            row.color = color.to_string();
        }
        self.file_colors_ui.selected = Some(index);
        self.file_colors_ui.popup = PopupKind::None;
        cx.notify();
    }

    fn file_colors_cancel_popup(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.file_colors_ui;
        state.popup = PopupKind::None;
        state.pending_scope = None;
        state.custom_error = None;
        cx.notify();
    }

    fn file_colors_confirm_custom(&mut self, cx: &mut Context<Self>) {
        let raw = self
            .file_colors_ui
            .custom_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let trimmed = raw.trim_start_matches('#');
        if parse_hex_color(&raw).is_none() {
            self.file_colors_ui.custom_error =
                Some("请输入有效的十六进制颜色（例如 #3574F0）。".to_string());
            cx.notify();
            return;
        }
        let hex = format!("#{}", trimmed.to_ascii_uppercase());
        match self.file_colors_ui.popup {
            PopupKind::CustomColor if self.file_colors_ui.pending_scope.is_some() => {
                if let Some((scope, _)) = self.file_colors_ui.pending_scope.clone() {
                    self.file_colors_ui.add_or_update_local(&scope, &hex);
                }
                self.file_colors_ui.pending_scope = None;
            }
            PopupKind::CustomColor => {
                if let Some(index) = self.file_colors_ui.selected
                    && let Some(row) = self.file_colors_ui.row_mut(index)
                {
                    row.color = hex;
                }
            }
            _ => {}
        }
        self.file_colors_ui.popup = PopupKind::None;
        self.file_colors_ui.custom_error = None;
        cx.notify();
    }

    fn file_colors_show_vcs_help(&mut self, cx: &mut Context<Self>) {
        self.view_message(
            "共享配置存储在 .idea 目录中，其他团队成员可以通过 VCS 使用。",
            cx,
        );
    }

    fn file_colors_manage_scopes(&mut self, cx: &mut Context<Self>) {
        let view = self.view.clone();
        cx.defer(move |cx| {
            let _ = view.update(cx, |view, cx| {
                view.select_page("scopes", true, cx);
            });
        });
    }

    pub(super) fn file_colors_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.file_colors_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn file_colors_value(&self, key: &str) -> Option<String> {
        let state = &self.file_colors_ui;
        Some(match key {
            "enabled" => state.enabled.to_string(),
            "use_in_editor_tabs" => state.use_in_editor_tabs.to_string(),
            "use_in_project_view" => state.use_in_project_view.to_string(),
            "local" => state
                .local
                .iter()
                .map(|r| format!("{}={}", r.scope, r.color))
                .collect::<Vec<_>>()
                .join(";"),
            "shared" => state
                .shared
                .iter()
                .map(|r| format!("{}={}", r.scope, r.color))
                .collect::<Vec<_>>()
                .join(";"),
            _ => return None,
        })
    }

    pub fn file_colors_is_dirty(&self) -> bool {
        self.file_colors_ui.is_dirty()
    }

    pub fn file_colors_selected(&self) -> Option<usize> {
        self.file_colors_ui.selected
    }

    pub fn file_colors_popup(&self) -> &'static str {
        match self.file_colors_ui.popup {
            PopupKind::None => "none",
            PopupKind::AddScope => "add_scope",
            PopupKind::AddColor => "add_color",
            PopupKind::RowColor(_) => "row_color",
            PopupKind::CustomColor => "custom_color",
        }
    }

    pub fn file_colors_custom_input(&self) -> Entity<InputState> {
        self.file_colors_ui.custom_input.clone()
    }

    pub(super) fn file_colors_updates(&self) -> Vec<(String, SettingScope, Value)> {
        self.file_colors_ui.build_updates()
    }

    pub(super) fn file_colors_mark_saved(&mut self) {
        self.file_colors_ui.mark_saved();
    }

    pub(super) fn file_colors_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.file_colors_ui;
        let enabled = state.enabled;
        let total_rows = state.total_rows();
        let selected = state.selected;
        let can_remove = selected.is_some();
        let can_up = selected.is_some_and(|index| state.can_move_up(index));
        let can_down = selected.is_some_and(|index| state.can_move_down(index));

        // 1) 顶部三复选框（流式布局，中文标签较长时后续项右移避免重叠）
        let weak_enable = cx.weak_entity();
        let weak_tabs = cx.weak_entity();
        let weak_view = cx.weak_entity();
        let top_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(controls::checkbox_box(
                        "settings-file-colors-enabled",
                        enabled,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_enable
                                .update(cx, |this, cx| this.file_colors_toggle_enabled(cx));
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .whitespace_nowrap()
                            .child("启用文件颜色(&F)"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(controls::checkbox_box(
                        "settings-file-colors-use-tabs",
                        state.use_in_editor_tabs,
                        enabled,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ =
                                weak_tabs.update(cx, |this, cx| this.file_colors_toggle_tabs(cx));
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(if enabled { s.text } else { s.text_disabled })
                            .whitespace_nowrap()
                            .child("在编辑器标签页中使用(&T)"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(controls::checkbox_box(
                        "settings-file-colors-use-project-view",
                        state.use_in_project_view,
                        enabled,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_view
                                .update(cx, |this, cx| this.file_colors_toggle_project_view(cx));
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(if enabled { s.text } else { s.text_disabled })
                            .whitespace_nowrap()
                            .child("在项目视图中使用(&P)"),
                    ),
            );

        // 2) 工具栏按钮
        let toolbar_btn =
            |id: &'static str,
             aria: &'static str,
             icon: &'static [u8],
             left: f32,
             btn_enabled: bool,
             color_enabled: Hsla,
             s: &Settings,
             cx: &mut Context<Self>,
             action: fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>)| {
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
                    .when(btn_enabled, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                action(this, event, window, cx)
                            }))
                    })
                    .child(
                        keyide_ui::api::kit::component::Icon::default()
                            .data(icon)
                            .size(px(16.))
                            .text_color(if btn_enabled {
                                color_enabled
                            } else {
                                disabled_toolbar_color()
                            }),
                    )
            };
        let toolbar = div()
            .relative()
            .h(px(25.))
            .w_full()
            .border_b_1()
            .border_color(s.border)
            .child(toolbar_btn(
                "settings-file-colors-add",
                "添加颜色",
                ADD_SVG,
                1.,
                true,
                s.icon,
                s,
                cx,
                |this, _, _, cx| this.file_colors_open_add_popup(cx),
            ))
            .child(toolbar_btn(
                "settings-file-colors-remove",
                "移除颜色",
                REMOVE_SVG,
                26.,
                can_remove,
                s.icon,
                s,
                cx,
                |this, _, _, cx| this.file_colors_remove_selected(cx),
            ))
            .child(toolbar_btn(
                "settings-file-colors-up",
                "上移",
                MOVE_UP_SVG,
                52.,
                can_up,
                s.icon,
                s,
                cx,
                |this, _, _, cx| this.file_colors_move_selected(-1, cx),
            ))
            .child(toolbar_btn(
                "settings-file-colors-down",
                "下移",
                MOVE_DOWN_SVG,
                78.,
                can_down,
                s.icon,
                s,
                cx,
                |this, _, _, cx| this.file_colors_move_selected(1, cx),
            ));

        // 3) 表头
        let header_label = |text: &'static str, left: f32| {
            div()
                .absolute()
                .left(px(left))
                .top(px(0.))
                .h(px(24.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .child(text)
        };
        let header =
            div()
                .relative()
                .h(px(25.))
                .w_full()
                .border_b_1()
                .border_color(s.border)
                .child(
                    div()
                        .absolute()
                        .left(px(198.))
                        .top(px(0.))
                        .w(px(1.))
                        .h(px(24.))
                        .bg(s.border),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(396.))
                        .top(px(0.))
                        .w(px(1.))
                        .h(px(24.))
                        .bg(s.border),
                )
                .child(header_label("作用域", 3.))
                .child(header_label("颜色", 201.))
                .child(header_label("通过 VCS 共享", 399.))
                .child(
                    div()
                        .id("settings-file-colors-vcs-help")
                        .aria_label("通过 VCS 共享说明")
                        .test_support()
                        .absolute()
                        .left(px(514.))
                        .top(px(5.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.file_colors_show_vcs_help(cx)
                        }))
                        .child(
                            keyide_ui::api::kit::component::Icon::default()
                                .data(HELP_SVG)
                                .size(px(14.))
                                .text_color(s.text_secondary),
                        ),
                );

        // 4) 行
        let mut rows_el = div().flex().flex_col().w_full();
        if total_rows == 0 {
            rows_el = rows_el.child(
                div()
                    .id("settings-file-colors-empty")
                    .test_support()
                    .pt(px(230.))
                    .w_full()
                    .flex()
                    .justify_center()
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(s.text_secondary)
                    .child("未添加颜色"),
            );
        }
        for index in 0..total_rows {
            let Some(row) = state.row(index) else {
                continue;
            };
            let row_scope = row.scope.clone();
            let row_color = row.color.clone();
            let is_shared = index >= state.local.len();
            let is_selected = selected == Some(index);
            let weak_vcs = cx.weak_entity();
            let swatch = color_hsla(&row_color);
            let row_el = div()
                .id(SharedString::from(format!(
                    "settings-file-colors-row-{index}"
                )))
                .test_support()
                .relative()
                .flex()
                .w_full()
                .h(px(28.))
                .when(is_selected, |this| this.bg(s.row_selected_bg))
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-file-colors-scope-{index}"
                        )))
                        .aria_label(scope_label(&row_scope))
                        .test_support()
                        .w(px(198.))
                        .h_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .pl(px(3.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.file_colors_select_row(index, cx);
                        }))
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child(scope_label(&row_scope).to_string()),
                        ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-file-colors-color-{index}"
                        )))
                        .aria_label(color_name(&row_color))
                        .test_support()
                        .w(px(198.))
                        .h_full()
                        .flex_none()
                        .relative()
                        .flex()
                        .items_center()
                        .pl(px(2.))
                        .bg(swatch)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.file_colors_open_row_color(index, cx);
                        }))
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child(color_name(&row_color).to_string()),
                        )
                        .child(
                            div().absolute().right(px(5.)).top(px(8.)).child(
                                keyide_ui::api::kit::component::Icon::new(
                                    keyide_ui::api::kit::component::IconName::ChevronDown,
                                )
                                .size(px(12.))
                                .text_color(s.text_muted),
                            ),
                        ),
                )
                .child(
                    div()
                        .w(px(198.))
                        .h_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .pl(px(5.))
                        .child(controls::checkbox_box(
                            SharedString::from(format!("settings-file-colors-vcs-{index}")),
                            is_shared,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_vcs
                                    .update(cx, |this, cx| this.file_colors_toggle_vcs(index, cx));
                            },
                        )),
                );
            rows_el = rows_el.child(row_el);
        }

        let table = div()
            .id("settings-file-colors-table")
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(444.))
            .flex_none()
            .border_1()
            .border_color(s.border)
            .bg(s.content_bg)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(toolbar)
            .child(header)
            .child(rows_el);

        // 5) 弹层：添加作用域/颜色、行颜色、自定义颜色
        let popup_overlay: Option<AnyElement> = match state.popup {
            PopupKind::AddScope => {
                let mut menu = div()
                    .id("settings-file-colors-scope-menu")
                    .test_support()
                    .absolute()
                    .top(px(56.))
                    .left(px(12.))
                    .w(px(150.))
                    .p(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .occlude();
                for (scope_id, label) in SCOPES {
                    menu = menu.child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-file-colors-scope-option-{scope_id}"
                            )))
                            .aria_label(label)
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
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.file_colors_add_scope_chosen(scope_id, cx);
                            }))
                            .child(label),
                    );
                }
                Some(menu.into_any_element())
            }
            PopupKind::AddColor | PopupKind::RowColor(_) => {
                let is_add = state.popup == PopupKind::AddColor;
                let row_index = match state.popup {
                    PopupKind::RowColor(index) => Some(index),
                    _ => None,
                };
                let mut menu = div()
                    .id("settings-file-colors-color-menu")
                    .test_support()
                    .absolute()
                    .top(px(if is_add {
                        56.
                    } else {
                        79. + row_index.unwrap_or(0) as f32 * 28.
                    }))
                    .left(px(if is_add { 168. } else { 200. }))
                    .w(px(if is_add { 140. } else { 197. }))
                    .p(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .occlude();
                for (color_id, label, hex) in COLORS {
                    let swatch = parse_hex_color(hex).unwrap_or(swatch_fallback());
                    menu = menu.child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-file-colors-color-option-{color_id}"
                            )))
                            .aria_label(label)
                            .test_support()
                            .h(px(26.))
                            .px(px(6.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if let Some(index) = row_index {
                                    this.file_colors_row_color_chosen(index, color_id, cx);
                                } else {
                                    this.file_colors_add_color_chosen(color_id, cx);
                                }
                            }))
                            .child(div().size(px(12.)).rounded(px(2.)).bg(swatch))
                            .child(div().text_size(px(13.)).text_color(s.text).child(label)),
                    );
                }
                menu = menu.child(
                    div()
                        .id("settings-file-colors-color-option-custom")
                        .aria_label(CUSTOM_COLOR_NAME)
                        .test_support()
                        .h(px(26.))
                        .px(px(6.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let Some(index) = row_index {
                                this.file_colors_row_color_chosen(index, CUSTOM_COLOR_NAME, cx);
                            } else {
                                this.file_colors_add_color_chosen(CUSTOM_COLOR_NAME, cx);
                            }
                        }))
                        .text_size(px(13.))
                        .text_color(s.text)
                        .child(CUSTOM_COLOR_NAME),
                );
                Some(menu.into_any_element())
            }
            PopupKind::CustomColor => {
                let input = Input::new(&state.custom_input)
                    .aria_label("自定义颜色十六进制值")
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
                    .id("settings-file-colors-custom-dialog")
                    .test_support()
                    .absolute()
                    .top(px(128.))
                    .left(px(140.))
                    .w(px(320.))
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
                            .child("选择作用域颜色"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(15.))
                            .text_color(s.text_secondary)
                            .child("十六进制颜色（例如 #3574F0）"),
                    )
                    .child(div().w_full().child(input));
                if let Some(error) = &state.custom_error {
                    dialog = dialog.child(
                        div()
                            .id("settings-file-colors-custom-error")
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
                            "settings-file-colors-custom-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.file_colors_cancel_popup(cx)
                            }),
                        ))
                        .child(controls::outline_button(
                            "settings-file-colors-custom-confirm",
                            "确定",
                            72.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.file_colors_confirm_custom(cx)
                            }),
                        )),
                );
                Some(dialog.into_any_element())
            }
            PopupKind::None => None,
        };

        // 6) 说明（固定两行槽位保持链接行位）与帮助链接
        let description = div()
            .id("settings-file-colors-description")
            .test_support()
            .pt(px(8.))
            .h(px(25.))
            .w_full()
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(s.text_secondary)
            .child("文件可以属于多个范围。如果一个范围有两种颜色，则使用列表中第一个范围的颜色。");
        let link = div()
            .id("settings-file-colors-manage-scopes")
            .aria_label("管理作用域")
            .test_support()
            .relative()
            .top(px(27.))
            .cursor_pointer()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.link)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.file_colors_manage_scopes(cx)))
            .child("管理作用域(&M)…");

        let mut page = div()
            .id("settings-file-colors-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(top_row)
            .child(div().pt(px(13.)).child(table))
            .child(description)
            .child(link);
        if let Some(popup) = popup_overlay {
            page = page.child(popup);
        }
        page.into_any_element()
    }
}

fn swatch_fallback() -> Hsla {
    parse_hex_color("#191A1C").unwrap_or_else(Hsla::black)
}
