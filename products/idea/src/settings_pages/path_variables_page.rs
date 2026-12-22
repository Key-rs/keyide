//! 设置窗口「路径变量」页（`path-variables`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `_ref/intellij-community` 的 `PathMacroConfigurable.java` /
//! `PathMacroListEditor.java` / `PathMacroListEditorUI.kt` / `PathMacroTable.java` /
//! `PathMacroEditor.kt`（平台 `preferences.pathVariables`，`projectConfigurable`，
//! `groupId=appearance`、`groupWeight=-10`）：
//! - 页面上方 596×479 边框盒（1px #26282C，绝对 (272,85)..(867,563)）：24px 工具栏
//!   （+ 添加 / − 移除 / ✎ 编辑，图标按参考像素独立绘制）；下方 24px 表头
//!   「名称 | 值」（表头列分隔线 x570 仅表头区域），行高 24、无网格线；
//! - 空态「没有路径变量」13px #73767C，位于表体（高 427）上 1/3 槽；
//! - 底部「忽略的变量:」行（源码 `path.macro.ignored.variables`）：482×28 输入框
//!   （绝对 x386..867、y576..603）与说明「使用 ; 分隔忽略的变量」（12px #73767C，
//!   `path.macro.use.semicolon`，位于输入框正下方）；
//! - 「添加变量 / 编辑变量」嵌入弹层（源码 `PathMacroEditor`）：名称/值两行输入；
//!   OK 仅在名称匹配 `\$([\w\-.]+?)\$` 且值非空且不为 `/` 时可用；添加时重名/系统宏
//!   （`APPLICATION_HOME_DIR`/`APPLICATION_PLUGINS_DIR`/`PROJECT_DIR`/
//!   `MODULE_WORKING_DIR`/`MODULE_DIR`/`USER_HOME`）报「名称为 {name} 的变量已存在」；
//!   确认后按名称排序并选中新增行；编辑移除旧行后插回并按源码保留原行下标选中；
//! - 表格行来源 = 用户路径变量（按名称升序）；`ignore` 字段按源码 `StringTokenizer(s, ";")`
//!   语义解析（丢弃空段、逐段 trim）；`isModified` 比较表格行（显示值）与忽略列表；
//! - 两个 Application 作用域 raw key（对齐源码 `PathMacrosImpl` 全局 `path.macros.xml`；描述符仍为 projectConfigurable）：`idea.settings.path-variables.user_macros`（JSON 对象
//!   name→value，存储值按源码 `PathMacroTable.commit` 归一化为 `/` 分隔并去掉末尾 `/`）
//!   与 `idea.settings.path-variables.ignored_variables`（JSON 字符串数组）；
//!   显示值按源码 `obtainMacroPairs` 转为系统分隔符（Windows 显示 `\`）。
//!
//! 布局对照 `.scratch/idea-ref/settings/path-variables.png`（884×692，Islands Dark）。

use keyide_platform::serde_json::{Map, Value};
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

const PREFIX: &str = "idea.settings.path-variables";
const KEY_USER_MACROS: &str = "user_macros";
const KEY_IGNORED_VARIABLES: &str = "ignored_variables";
const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;
const UNDEFINED_MACRO_RED: u32 = 0xFF_6464;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const BOX_HEIGHT: f32 = 479.;
const TOOLBAR_HEIGHT: f32 = 25.;
const HEADER_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 24.;
const EMPTY_TEXT_TOP: f32 = 137.;

const NAME_HEADER_LEFT: f32 = 8.;
const VALUE_HEADER_LEFT: f32 = 305.;
const DIVIDER_LEFT: f32 = 297.;
const NAME_CELL_LEFT: f32 = 3.;
const VALUE_CELL_LEFT: f32 = 300.;

const IGNORED_ROW_TOP: f32 = 491.;
const IGNORED_INPUT_LEFT: f32 = 114.;
const IGNORED_INPUT_WIDTH: f32 = 482.;
const IGNORED_HELPER_LEFT: f32 = 114.;
const IGNORED_HELPER_TOP: f32 = 526.;

const DIALOG_LEFT: f32 = 98.;
const DIALOG_TOP: f32 = 140.;
const DIALOG_WIDTH: f32 = 400.;
const DIALOG_HEIGHT: f32 = 196.;

const COLUMN_NAME: &str = "名称";
const COLUMN_VALUE: &str = "值";
const IGNORED_LABEL: &str = "忽略的变量:";
const IGNORED_HELPER: &str = "使用 ; 分隔忽略的变量";
const EMPTY_TEXT: &str = "没有路径变量";
const DIALOG_ADD_TITLE: &str = "添加变量";
const DIALOG_EDIT_TITLE: &str = "编辑变量";
const DIALOG_NAME_LABEL: &str = "名称:";
const DIALOG_VALUE_LABEL: &str = "值:";

/// IDEA `PathMacrosImpl.SYSTEM_MACROS`（`PathMacroUtil` 常量）。
const SYSTEM_MACROS: &[&str] = &[
    "APPLICATION_HOME_DIR",
    "APPLICATION_PLUGINS_DIR",
    "PROJECT_DIR",
    "MODULE_WORKING_DIR",
    "MODULE_DIR",
    "USER_HOME",
];

/// 参考图中编辑铅笔图标的核心像素（相对 16×16 图标盒，由参考截图逐像素测量）。
const PENCIL_PIXELS: [(f32, f32); 28] = [
    (10., 2.),
    (12., 2.),
    (9., 3.),
    (13., 3.),
    (8., 4.),
    (13., 4.),
    (7., 5.),
    (9., 5.),
    (13., 5.),
    (6., 6.),
    (10., 6.),
    (12., 6.),
    (5., 7.),
    (11., 7.),
    (4., 8.),
    (10., 8.),
    (3., 9.),
    (9., 9.),
    (2., 10.),
    (8., 10.),
    (2., 11.),
    (7., 11.),
    (2., 12.),
    (6., 12.),
    (2., 13.),
    (3., 13.),
    (4., 13.),
    (5., 13.),
];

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

fn is_system_macro(name: &str) -> bool {
    SYSTEM_MACROS.contains(&name)
}

/// `PathMacrosCollector.MACRO_PATTERN` = `\$([\w\-.]+?)\$`，对 `"$" + name + "$"` 做整串匹配。
fn valid_macro_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
}

fn parse_ignored(text: &str) -> Vec<String> {
    // 源码 `StringTokenizer(s, ";")` 跳过空段，再逐段 trim。
    text.split(';')
        .filter(|part| !part.is_empty())
        .map(|part| part.trim().to_string())
        .collect()
}

fn display_value(stored: &str) -> String {
    if cfg!(windows) {
        stored.replace('/', "\\")
    } else {
        stored.to_string()
    }
}

/// 源码 `PathMacroTable.commit`：`trimEnd(value.replace(File.separatorChar, '/'), "/")`。
fn normalize_value(display: &str) -> String {
    let trimmed = display.trim();
    let replaced = trimmed.replace('\\', "/");
    replaced.trim_end_matches('/').to_string()
}

fn load_user_macros(settings: Option<&SettingsService>) -> Vec<(String, String)> {
    let mut macros: Vec<(String, String)> = settings
        .and_then(|service| service.get_raw(&storage_key(KEY_USER_MACROS)).ok())
        .and_then(|value| value.as_object().cloned())
        .map(|object| {
            object
                .iter()
                .filter_map(|(name, value)| {
                    value.as_str().map(|text| (name.clone(), text.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    // 源码 `PathMacrosImpl.loadState` 跳过系统宏名。
    macros.retain(|(name, _)| !is_system_macro(name));
    macros.sort_by(|a, b| a.0.cmp(&b.0));
    macros
}

fn load_ignored(settings: Option<&SettingsService>) -> Vec<String> {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_IGNORED_VARIABLES)).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_USER_MACROS),
        owner,
        SettingScope::Application,
        Value::Object(Map::new()),
        |value| {
            let Some(entries) = value.as_object() else {
                return Err("路径变量需要名称到路径的对象映射".to_string());
            };
            if entries.iter().any(|(_, entry)| !entry.is_string()) {
                return Err("路径变量的值必须为字符串".to_string());
            }
            Ok(())
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_IGNORED_VARIABLES),
        owner,
        SettingScope::Application,
        Value::Array(Vec::new()),
        |value| {
            let Some(entries) = value.as_array() else {
                return Err("忽略的变量需要字符串数组".to_string());
            };
            if entries.iter().any(|entry| !entry.is_string()) {
                return Err("忽略的变量条目必须为字符串".to_string());
            }
            Ok(())
        },
    );
}

fn ok_enabled(name_raw: &str, value_raw: &str, editing: bool) -> bool {
    let name_ok = if editing {
        valid_macro_name(name_raw) && !is_system_macro(name_raw)
    } else {
        valid_macro_name(name_raw)
    };
    let value = value_raw.trim();
    name_ok && !value.is_empty() && value != "/"
}

struct PathVariableDialogState {
    editing: bool,
    target: Option<usize>,
    name_input: Entity<InputState>,
    value_input: Entity<InputState>,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

/// 路径变量页草稿状态。
pub(super) struct PathVariablesUiState {
    macros: Vec<(String, String)>,
    baseline_user: Vec<(String, String)>,
    baseline_ignored: Vec<String>,
    ignored_input: Entity<InputState>,
    selected: Option<usize>,
    dialog: Option<PathVariableDialogState>,
    list_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl PathVariablesUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let user = load_user_macros(settings);
        let ignored = load_ignored(settings);
        let macros = user
            .iter()
            .map(|(name, value)| (name.clone(), display_value(value)))
            .collect();
        let ignored_text = ignored.join(";");
        let ignored_input = cx
            .new(|cx| InputState::new(window, cx).default_value(SharedString::from(ignored_text)));
        Self {
            macros,
            baseline_user: user,
            baseline_ignored: ignored,
            ignored_input,
            selected: None,
            dialog: None,
            list_scroll: keyide_ui::api::kit::ScrollHandle::new(),
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        let mut inputs = vec![self.ignored_input.clone()];
        if let Some(dialog) = &self.dialog {
            inputs.push(dialog.name_input.clone());
            inputs.push(dialog.value_input.clone());
        }
        inputs
    }

    fn baseline_display(&self) -> Vec<(String, String)> {
        self.baseline_user
            .iter()
            .map(|(name, value)| (name.clone(), display_value(value)))
            .collect()
    }

    fn parsed_ignored(&self, cx: &App) -> Vec<String> {
        parse_ignored(self.ignored_input.read(cx).value().as_ref())
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.macros != self.baseline_display() || self.parsed_ignored(cx) != self.baseline_ignored
    }

    fn has_macro_with_name(&self, name: &str) -> bool {
        is_system_macro(name) || self.macros.iter().any(|(existing, _)| existing == name)
    }

    /// 归一化并写入存储的宏列表：空白值跳过；同名键按 JSON 对象语义后者覆盖前者、按名称排序。
    fn cleaned_macros(&self) -> Vec<(String, String)> {
        let mut cleaned = std::collections::BTreeMap::new();
        for (name, value) in &self.macros {
            let stored = normalize_value(value);
            if !stored.is_empty() {
                cleaned.insert(name.clone(), stored);
            }
        }
        cleaned.into_iter().collect()
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        let cleaned = self.cleaned_macros();
        if cleaned != self.baseline_user {
            let mut map = Map::new();
            for (name, value) in &cleaned {
                map.insert(name.clone(), Value::String(value.clone()));
            }
            updates.push((
                storage_key(KEY_USER_MACROS),
                SettingScope::Application,
                Value::Object(map),
            ));
        }
        let ignored = self.parsed_ignored(cx);
        if ignored != self.baseline_ignored {
            updates.push((
                storage_key(KEY_IGNORED_VARIABLES),
                SettingScope::Application,
                Value::Array(ignored.into_iter().map(Value::String).collect()),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        let cleaned = self.cleaned_macros();
        self.macros = cleaned
            .iter()
            .map(|(name, value)| (name.clone(), display_value(value)))
            .collect();
        self.baseline_user = cleaned;
        self.baseline_ignored = self.parsed_ignored(cx);
        self.selected = None;
        self.dialog = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let user = load_user_macros(settings);
        let ignored = load_ignored(settings);
        self.macros = user
            .iter()
            .map(|(name, value)| (name.clone(), display_value(value)))
            .collect();
        self.baseline_user = user;
        self.baseline_ignored = ignored.clone();
        self.selected = None;
        self.dialog = None;
        let ignored_text = ignored.join(";");
        self.ignored_input.update(cx, |input, cx| {
            input.set_value(ignored_text, window, cx);
        });
    }
}

pub(super) fn watch_inputs(
    state: &PathVariablesUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    vec![
        cx.subscribe(&state.ignored_input, |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }),
    ]
}

impl IdeaSettingsPages {
    pub(super) fn path_variables_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> PathVariablesUiState {
        PathVariablesUiState::new(settings, window, cx)
    }

    fn path_variables_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn path_variables_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.path_variables_settings();
        self.path_variables_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn path_variables_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.path_variables_ui.build_updates(cx)
    }

    pub(super) fn path_variables_mark_saved(&mut self, cx: &App) {
        self.path_variables_ui.mark_saved(cx);
    }

    pub(super) fn path_variables_dirty(&self, cx: &App) -> bool {
        self.path_variables_ui.is_dirty(cx)
    }

    pub fn path_variables_is_dirty(&self, cx: &App) -> bool {
        self.path_variables_ui.is_dirty(cx)
    }

    pub fn path_variables_len(&self) -> usize {
        self.path_variables_ui.macros.len()
    }

    pub fn path_variables_item(&self, index: usize) -> Option<(String, String)> {
        self.path_variables_ui.macros.get(index).cloned()
    }

    pub fn path_variables_selected(&self) -> Option<usize> {
        self.path_variables_ui.selected
    }

    pub fn path_variables_dialog_open(&self) -> bool {
        self.path_variables_ui.dialog.is_some()
    }

    pub fn path_variables_dialog_title(&self) -> Option<&'static str> {
        self.path_variables_ui.dialog.as_ref().map(|dialog| {
            if dialog.editing {
                DIALOG_EDIT_TITLE
            } else {
                DIALOG_ADD_TITLE
            }
        })
    }

    pub fn path_variables_dialog_error(&self) -> Option<String> {
        self.path_variables_ui
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.error.clone())
    }

    pub fn path_variables_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "ignored" => Some(self.path_variables_ui.ignored_input.clone()),
            "dialog_name" => self
                .path_variables_ui
                .dialog
                .as_ref()
                .map(|dialog| dialog.name_input.clone()),
            "dialog_value" => self
                .path_variables_ui
                .dialog
                .as_ref()
                .map(|dialog| dialog.value_input.clone()),
            _ => None,
        }
    }

    fn path_variables_open_dialog(
        &mut self,
        editing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = if editing {
            let Some(index) = self.path_variables_ui.selected else {
                return;
            };
            let Some((name, value)) = self.path_variables_ui.macros.get(index).cloned() else {
                return;
            };
            Some((index, name, value))
        } else {
            None
        };
        let (initial_name, initial_value) = target
            .as_ref()
            .map(|(_, name, value)| (name.clone(), value.clone()))
            .unwrap_or_default();
        let name_input = cx
            .new(|cx| InputState::new(window, cx).default_value(SharedString::from(initial_name)));
        let value_input = cx
            .new(|cx| InputState::new(window, cx).default_value(SharedString::from(initial_value)));
        let mut subscriptions = Vec::new();
        for input in [&name_input, &value_input] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(dialog) = this.path_variables_ui.dialog.as_mut() {
                        dialog.error = None;
                    }
                    cx.notify();
                }
            }));
        }
        self.path_variables_ui.dialog = Some(PathVariableDialogState {
            editing,
            target: target.map(|(index, _, _)| index),
            name_input,
            value_input,
            error: None,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn path_variables_cancel_dialog(&mut self, cx: &mut Context<Self>) {
        self.path_variables_ui.dialog = None;
        cx.notify();
    }

    fn path_variables_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.path_variables_ui.dialog.as_ref() else {
            return;
        };
        let name_raw = dialog.name_input.read(cx).value().to_string();
        let value_raw = dialog.value_input.read(cx).value().to_string();
        let editing = dialog.editing;
        if !ok_enabled(&name_raw, &value_raw, editing) {
            return;
        }
        let name = name_raw.trim().to_string();
        let value = value_raw.trim().to_string();
        if !editing && self.path_variables_ui.has_macro_with_name(&name) {
            if let Some(dialog) = self.path_variables_ui.dialog.as_mut() {
                dialog.error = Some(format!("名称为 {name} 的变量已存在"));
            }
            cx.notify();
            return;
        }
        let target = dialog.target;
        self.path_variables_ui.dialog = None;
        let state = &mut self.path_variables_ui;
        if editing {
            if let Some(index) = target
                && index < state.macros.len()
            {
                state.macros.remove(index);
            }
            state.macros.push((name, value));
            state.macros.sort_by(|a, b| a.0.cmp(&b.0));
            let len = state.macros.len();
            state.selected = if len == 0 {
                None
            } else {
                Some(target.unwrap_or(0).min(len - 1))
            };
        } else {
            state.macros.push((name.clone(), value));
            state.macros.sort_by(|a, b| a.0.cmp(&b.0));
            state.selected = state.macros.iter().position(|(entry, _)| entry == &name);
        }
        cx.notify();
    }

    fn path_variables_select(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.path_variables_ui.macros.len() {
            self.path_variables_ui.selected = Some(index);
            cx.notify();
        }
    }

    fn path_variables_remove_selected(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.path_variables_ui.selected else {
            return;
        };
        let len = self.path_variables_ui.macros.len();
        if index >= len {
            return;
        }
        self.path_variables_ui.macros.remove(index);
        let remaining = self.path_variables_ui.macros.len();
        self.path_variables_ui.selected = if index < remaining {
            Some(index)
        } else if remaining > 0 {
            Some(remaining - 1)
        } else {
            None
        };
        cx.notify();
    }

    fn path_variables_icon_button(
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

    fn path_variables_plus_icon(color: Hsla) -> AnyElement {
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

    fn path_variables_minus_icon(color: Hsla) -> AnyElement {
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

    fn path_variables_pencil_icon(color: Hsla) -> AnyElement {
        let mut icon = div().relative().size(px(16.));
        for (x, y) in PENCIL_PIXELS {
            icon = icon.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .size(px(1.))
                    .bg(color),
            );
        }
        icon.into_any_element()
    }

    pub(super) fn path_variables_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.path_variables_ui;
        let selected = state.selected;
        let has_selection = selected.is_some_and(|index| index < state.macros.len());

        let add_button = {
            let weak = cx.weak_entity();
            Self::path_variables_icon_button(
                "settings-path-variables-add",
                "添加变量",
                1.,
                true,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.path_variables_open_dialog(false, window, cx);
                    });
                },
                Self::path_variables_plus_icon(s.icon),
            )
        };
        let remove_button = {
            let weak = cx.weak_entity();
            Self::path_variables_icon_button(
                "settings-path-variables-remove",
                "移除变量",
                27.,
                has_selection,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.path_variables_remove_selected(cx);
                    });
                },
                Self::path_variables_minus_icon(if has_selection {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let edit_button = {
            let weak = cx.weak_entity();
            Self::path_variables_icon_button(
                "settings-path-variables-edit",
                "编辑变量",
                53.,
                has_selection,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.path_variables_open_dialog(true, window, cx);
                    });
                },
                Self::path_variables_pencil_icon(if has_selection {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let toolbar = div()
            .id("settings-path-variables-toolbar")
            .test_support()
            .relative()
            .w_full()
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .child(add_button)
            .child(remove_button)
            .child(edit_button);

        let header = div()
            .id("settings-path-variables-header")
            .test_support()
            .relative()
            .w_full()
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .child(
                div()
                    .id("settings-path-variables-header-name")
                    .test_support()
                    .absolute()
                    .left(px(NAME_HEADER_LEFT))
                    .top(px(0.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child(COLUMN_NAME),
            )
            .child(
                div()
                    .id("settings-path-variables-divider")
                    .test_support()
                    .absolute()
                    .left(px(DIVIDER_LEFT))
                    .top(px(1.))
                    .w(px(1.))
                    .h(px(23.))
                    .bg(s.border),
            )
            .child(
                div()
                    .id("settings-path-variables-header-value")
                    .test_support()
                    .absolute()
                    .left(px(VALUE_HEADER_LEFT))
                    .top(px(0.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child(COLUMN_VALUE),
            );

        let body: AnyElement = if state.macros.is_empty() {
            div()
                .id("settings-path-variables-body")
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
                        .top(px(EMPTY_TEXT_TOP))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("settings-path-variables-empty")
                                .test_support()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text_secondary)
                                .child(EMPTY_TEXT),
                        ),
                )
                .into_any_element()
        } else {
            let mut rows = div().flex().flex_col().w_full();
            for (index, (name, value)) in state.macros.iter().enumerate() {
                let is_selected = selected == Some(index);
                let weak = cx.weak_entity();
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-path-variables-row-{index}"
                        )))
                        .aria_label(name.clone())
                        .test_support()
                        .relative()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .flex_none()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .cursor_pointer()
                        .when(is_selected, |this| this.bg(s.row_selected_bg))
                        .when(!is_selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.path_variables_select(index, cx);
                            });
                        })
                        .child(
                            div()
                                .absolute()
                                .left(px(NAME_CELL_LEFT))
                                .top(px(0.))
                                .h(px(ROW_HEIGHT))
                                .max_w(px(280.))
                                .flex()
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .when(value.is_empty(), |this| {
                                    this.text_color(hsla(UNDEFINED_MACRO_RED))
                                })
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(VALUE_CELL_LEFT))
                                .top(px(0.))
                                .h(px(ROW_HEIGHT))
                                .max_w(px(290.))
                                .flex()
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(value.clone()),
                        ),
                );
            }
            div()
                .id("settings-path-variables-body")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    div()
                        .id("settings-path-variables-scroll")
                        .test_support()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&state.list_scroll)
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
                .into_any_element()
        };

        let table_box = div()
            .id("settings-path-variables-box")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(PAGE_WIDTH))
            .h(px(BOX_HEIGHT))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(toolbar)
            .child(header)
            .child(body);

        let ignored_label = div()
            .id("settings-path-variables-ignored-label")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(IGNORED_ROW_TOP))
            .h(px(28.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .child(IGNORED_LABEL);

        let ignored_input = Input::new(&state.ignored_input)
            .aria_label("忽略的变量")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let ignored_field = div()
            .id("settings-path-variables-ignored-input")
            .test_support()
            .absolute()
            .left(px(IGNORED_INPUT_LEFT))
            .top(px(IGNORED_ROW_TOP))
            .w(px(IGNORED_INPUT_WIDTH))
            .h(px(28.))
            .child(keyide_ui::api::kit::Styled::h(ignored_input, px(28.)));

        let ignored_helper = div()
            .id("settings-path-variables-ignored-helper")
            .test_support()
            .absolute()
            .left(px(IGNORED_HELPER_LEFT))
            .top(px(IGNORED_HELPER_TOP))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(s.text_secondary)
            .child(IGNORED_HELPER);

        let dialog_overlay: Option<AnyElement> = state.dialog.as_ref().map(|dialog| {
            let name_raw = dialog.name_input.read(cx).value().to_string();
            let value_raw = dialog.value_input.read(cx).value().to_string();
            let enabled = ok_enabled(&name_raw, &value_raw, dialog.editing);
            let title = if dialog.editing {
                DIALOG_EDIT_TITLE
            } else {
                DIALOG_ADD_TITLE
            };
            let name_input = Input::new(&dialog.name_input)
                .aria_label("路径变量名称")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let value_input = Input::new(&dialog.value_input)
                .aria_label("路径变量值")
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
            let weak_backdrop = cx.weak_entity();
            let mut panel = div()
                .id("settings-path-variables-dialog")
                .test_support()
                .absolute()
                .left(px(DIALOG_LEFT))
                .top(px(DIALOG_TOP))
                .w(px(DIALOG_WIDTH))
                .h(px(DIALOG_HEIGHT))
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
                        .id("settings-path-variables-dialog-title")
                        .test_support()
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
                                .id("settings-path-variables-dialog-name-label")
                                .test_support()
                                .w(px(64.))
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .child(DIALOG_NAME_LABEL),
                        )
                        .child(
                            div()
                                .id("settings-path-variables-dialog-name")
                                .test_support()
                                .flex_1()
                                .h(px(28.))
                                .child(keyide_ui::api::kit::Styled::h(name_input, px(28.))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("settings-path-variables-dialog-value-label")
                                .test_support()
                                .w(px(64.))
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .child(DIALOG_VALUE_LABEL),
                        )
                        .child(
                            div()
                                .id("settings-path-variables-dialog-value")
                                .test_support()
                                .flex_1()
                                .h(px(28.))
                                .child(keyide_ui::api::kit::Styled::h(value_input, px(28.))),
                        ),
                );
            if let Some(error) = &dialog.error {
                panel = panel.child(
                    div()
                        .id("settings-path-variables-dialog-error")
                        .test_support()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(s.error)
                        .child(error.clone()),
                );
            }
            panel = panel.child(div().flex_1()).child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(controls::outline_button(
                        "settings-path-variables-dialog-cancel",
                        "取消",
                        72.,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_cancel.update(cx, |this, cx| {
                                this.path_variables_cancel_dialog(cx);
                            });
                        },
                    ))
                    .child(controls::outline_button(
                        "settings-path-variables-dialog-ok",
                        "确定",
                        72.,
                        enabled,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_ok.update(cx, |this, cx| {
                                this.path_variables_confirm_dialog(cx);
                            });
                        },
                    )),
            );

            div()
                .id("settings-path-variables-dialog-layer")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .child(
                    div()
                        .id("settings-path-variables-dialog-backdrop")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size_full()
                        .occlude()
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak_backdrop.update(cx, |this, cx| {
                                this.path_variables_cancel_dialog(cx);
                            });
                        }),
                )
                .child(panel)
                .into_any_element()
        });

        let mut page = div()
            .id("settings-path-variables-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(table_box)
            .child(ignored_label)
            .child(ignored_field)
            .child(ignored_helper);
        if let Some(dialog) = dialog_overlay {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}
