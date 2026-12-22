//! 设置窗口「数据编辑器和查看器」页（`data-editors`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自本机 IDEA 2026.3 内置 `com.intellij.grid` 插件（`grid-plugin.jar` /
//! `intellij.grid.impl.jar` / `intellij.grid.core.impl.jar`）反编译源码：
//! `DataGridAppearanceConfigurable.java` / `DataGridAppearanceConfigurableKt.java` /
//! `DataGridFontOptionsPanel.java` / `DataGridAppearanceSettingsImpl.java` /
//! `AbstractFontOptionsPanel.java` / `EditorFontsConstants.java` 与
//! `TableAndTextCsvFormatPreview.java`：
//! - 「使用自定义字体:」复选框联动字体下拉（JetBrains Mono / Consolas / Segoe UI /
//!   Microsoft YaHei UI）、字号（默认 13.0，4–40，非法文本回退 12.0 并夹取）与行高
//!   （默认 1.2，0.6–3.0，非法文本回退 1.0 并夹取）；未勾选时行 2 禁用且字号/行高不计入脏态；
//! - 「交替行颜色」复选框切换预览表奇偶行底色 `#1F2024`/`#191A1C` 并隐藏水平网格线；
//! - 「将布尔值显示为:」下拉（文本 / 复选框）切换预览 active 列 `• true`/`false` 与
//!   16×16 居中复选框；
//! - 下方为真实 CSV 示例预览表（20 行 `customer_id/first_name/last_name/active/create_date`，
//!   行号列、列分隔线、排序指示、数字列右对齐、预览字体/字号/行高/行高间隔实时刷新）。
//!
//! 布局对照 `.scratch/idea-ref/settings/data-editors.png`（884×692，Islands Dark）：
//! 页宽 692（预览表横向溢出产生内容横向滚动条）；复选框 (272,85)；字体下拉 (296,114)
//! 266×28，字号框 (610,115) 44×28，行高框 (742,115) 44×28；交替行复选 (272,163)；
//! 布尔下拉 (421,192) 116×28；预览面板 (272,252) 宽 692（表头 27、行高 26+1 分隔）。

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("data-editors");
const KEY_USE_CUSTOM_FONT: &str = "use_custom_font";
const KEY_ALTERNATE_ROW_COLORS: &str = "alternate_row_colors";
const KEY_SHOW_BOOLEAN_AS: &str = "show_boolean_as";
const KEY_FONT_FAMILY: &str = "font_family";
const KEY_FONT_SIZE: &str = "font_size";
const KEY_LINE_HEIGHT: &str = "line_height";

const GLOBAL_FONT_SIZE: &str = "13.0";
const GLOBAL_LINE_HEIGHT: &str = "1.2";
const MIN_FONT_SIZE: f32 = 4.0;
const MAX_FONT_SIZE: f32 = 40.0;
const DEFAULT_FALLBACK_FONT_SIZE: f32 = 12.0;
const MIN_LINE_HEIGHT: f32 = 0.6;
const MAX_LINE_HEIGHT: f32 = 3.0;
const DEFAULT_FALLBACK_LINE_HEIGHT: f32 = 1.0;
const MENU_FONT_FAMILY: &str = "font_family";
const MENU_BOOLEAN_MODE: &str = "boolean_mode";

/// 预览表（DataGrid）实测 Islands Dark 颜色；与 `.scratch/idea-ref/settings/data-editors.png` 对齐。
const GRID_HEADER_BG: u32 = 0x29_2A_2C;
const GRID_HEADER_TEXT: u32 = 0xBC_BE_C4;
const GRID_LINE: u32 = 0x32_34_38;
const GRID_ROW_NUMBER: u32 = 0x4B_50_59;
const GRID_CELL_TEXT: u32 = 0xBC_BE_C4;
const GRID_STRIPED_BG: u32 = 0x1F_20_24;
const GRID_SORT_ICON: u32 = 0xA6_A8_AA;

const CHECK_SVG: &[u8] = br##"<svg width="12" height="12" viewBox="0 0 12 12" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.2 6.2L4.8 8.8L9.8 3.4" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const SORT_SVG: &[u8] = br##"<svg width="6" height="8" viewBox="0 0 6 8" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0 3L3 0L6 3Z" fill="#A6A8AA"/><path d="M0 5L3 8L6 5Z" fill="#A6A8AA"/></svg>"##;

const SAMPLE_ROWS: [(&str, &str, &str, bool, &str); 20] = [
    ("1", "MARY", "SMITH", true, "2006-02-14"),
    ("2", "PATRICIA", "JOHNSON", true, "2006-02-14"),
    ("3", "LINDA", "WILLIAMS", true, "2006-02-14"),
    ("4", "BARBARA", "JONES", false, "2006-02-14"),
    ("5", "ELIZABETH", "BROWN", false, "2006-02-14"),
    ("6", "JENNIFER", "DAVIS", true, "2006-02-14"),
    ("7", "MARIA", "MILLER", false, "2006-02-14"),
    ("8", "SUSAN", "WILSON", true, "2006-02-14"),
    ("9", "MARGARET", "MOORE", true, "2006-02-14"),
    ("10", "DOROTHY", "TAYLOR", true, "2006-02-14"),
    ("11", "LISA", "ANDERSON", true, "2006-02-14"),
    ("12", "NANCY", "THOMAS", true, "2006-02-14"),
    ("13", "KAREN", "JACKSON", false, "2006-02-14"),
    ("14", "BETTY", "WHITE", true, "2006-02-14"),
    ("15", "HELEN", "HARRIS", true, "2006-02-14"),
    ("16", "SANDRA", "MARTIN", true, "2006-02-14"),
    ("17", "DONNA", "THOMPSON", true, "2006-02-14"),
    ("18", "CAROL", "GARCIA", true, "2006-02-14"),
    ("19", "RUTH", "MARTINEZ", false, "2006-02-14"),
    ("20", "SHARON", "ROBINSON", false, "2006-02-14"),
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

fn slug(name: &str) -> String {
    name.chars()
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BooleanMode {
    Text,
    Checkboxes,
}

impl BooleanMode {
    fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Checkboxes => "checkboxes",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(Self::Text),
            "checkboxes" => Some(Self::Checkboxes),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Text => "文本",
            Self::Checkboxes => "复选框",
        }
    }
}

fn format_decimal(value: f32) -> String {
    let text = format!("{value}");
    if text.contains('.') {
        text
    } else {
        format!("{text}.0")
    }
}

fn parse_font_size(text: &str) -> f32 {
    match text.trim().parse::<f32>() {
        Ok(value) if value.is_finite() => value.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        _ => DEFAULT_FALLBACK_FONT_SIZE,
    }
}

fn parse_line_height(text: &str) -> f32 {
    match text.trim().parse::<f32>() {
        Ok(value) if value.is_finite() => value.clamp(MIN_LINE_HEIGHT, MAX_LINE_HEIGHT),
        _ => DEFAULT_FALLBACK_LINE_HEIGHT,
    }
}

fn format_font_size(value: f32) -> String {
    format_decimal(value.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE))
}

fn format_line_height(value: f32) -> String {
    format_decimal(value.clamp(MIN_LINE_HEIGHT, MAX_LINE_HEIGHT))
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_string(settings: Option<&SettingsService>, key: &str, default: &str) -> String {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_str().map(str::to_string))
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn load_float(settings: Option<&SettingsService>, key: &str, default: f32) -> f32 {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_f64())
        .map(|value| value as f32)
        .filter(|value| value.is_finite())
        .unwrap_or(default)
}

fn load_font_size_text(settings: Option<&SettingsService>) -> String {
    let value = load_float(settings, KEY_FONT_SIZE, 13.0).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    format_font_size(value)
}

fn load_line_height_text(settings: Option<&SettingsService>) -> String {
    let value = load_float(settings, KEY_LINE_HEIGHT, 1.2).clamp(MIN_LINE_HEIGHT, MAX_LINE_HEIGHT);
    format_line_height(value)
}

fn load_boolean_mode(settings: Option<&SettingsService>) -> BooleanMode {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_SHOW_BOOLEAN_AS)).ok())
        .and_then(|value| value.as_str().and_then(BooleanMode::parse))
        .unwrap_or(BooleanMode::Text)
}

pub(super) fn register_schema(settings: Option<&SettingsService>, global_font_family: &str) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for key in [KEY_USE_CUSTOM_FONT, KEY_ALTERNATE_ROW_COLORS] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::Bool(false),
            |value| {
                if value.is_boolean() {
                    Ok(())
                } else {
                    Err("需要布尔值".to_string())
                }
            },
        );
    }
    let _ = settings.register_raw(
        storage_key(KEY_SHOW_BOOLEAN_AS),
        owner,
        SettingScope::Application,
        Value::String("text".to_string()),
        |value| match value.as_str().and_then(BooleanMode::parse) {
            Some(_) => Ok(()),
            None => Err("布尔值显示方式必须为 text 或 checkboxes".to_string()),
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_FONT_FAMILY),
        owner,
        SettingScope::Application,
        Value::String(global_font_family.to_string()),
        |value| match value.as_str() {
            Some(text) if !text.trim().is_empty() => Ok(()),
            _ => Err("字体族需要非空字符串".to_string()),
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_FONT_SIZE),
        owner,
        SettingScope::Application,
        Value::from(13.0f64),
        |value| {
            let Some(number) = value.as_f64() else {
                return Err("字号需要数字".to_string());
            };
            if (f64::from(MIN_FONT_SIZE)..=f64::from(MAX_FONT_SIZE)).contains(&number) {
                Ok(())
            } else {
                Err(format!("字号需要在 {MIN_FONT_SIZE}–{MAX_FONT_SIZE} 之间"))
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_LINE_HEIGHT),
        owner,
        SettingScope::Application,
        Value::from(1.2f64),
        |value| {
            let Some(number) = value.as_f64() else {
                return Err("行高需要数字".to_string());
            };
            if number >= f64::from(MIN_LINE_HEIGHT) && number <= f64::from(MAX_LINE_HEIGHT) {
                Ok(())
            } else {
                Err(format!(
                    "行高需要在 {MIN_LINE_HEIGHT}–{MAX_LINE_HEIGHT} 之间"
                ))
            }
        },
    );
}

/// 数据编辑器和查看器页草稿状态。
pub(super) struct DataEditorsUiState {
    use_custom_font: bool,
    baseline_use_custom_font: bool,
    alternate_row_colors: bool,
    baseline_alternate_row_colors: bool,
    show_boolean_as: BooleanMode,
    baseline_show_boolean_as: BooleanMode,
    font_family: String,
    baseline_font_family: String,
    global_font_family: String,
    font_size_input: Entity<InputState>,
    line_height_input: Entity<InputState>,
    baseline_font_size_text: String,
    baseline_line_height_text: String,
    open_menu: Option<&'static str>,
}

impl DataEditorsUiState {
    pub(super) fn new(
        application: Option<&Application>,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Self {
        let _ = application;
        let global_font_family = crate::api::design::current_mono_font(cx);
        register_schema(settings, &global_font_family);
        let use_custom_font = load_bool(settings, KEY_USE_CUSTOM_FONT, false);
        let alternate_row_colors = load_bool(settings, KEY_ALTERNATE_ROW_COLORS, false);
        let show_boolean_as = load_boolean_mode(settings);
        let (font_family, font_size_text, line_height_text) = if use_custom_font {
            (
                load_string(settings, KEY_FONT_FAMILY, &global_font_family),
                load_font_size_text(settings),
                load_line_height_text(settings),
            )
        } else {
            (
                global_font_family.clone(),
                GLOBAL_FONT_SIZE.to_string(),
                GLOBAL_LINE_HEIGHT.to_string(),
            )
        };
        let font_size_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(font_size_text.clone()))
        });
        let line_height_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(line_height_text.clone()))
        });
        Self {
            use_custom_font,
            baseline_use_custom_font: use_custom_font,
            alternate_row_colors,
            baseline_alternate_row_colors: alternate_row_colors,
            show_boolean_as,
            baseline_show_boolean_as: show_boolean_as,
            font_family: font_family.clone(),
            baseline_font_family: font_family,
            global_font_family,
            font_size_input,
            line_height_input,
            baseline_font_size_text: font_size_text,
            baseline_line_height_text: line_height_text,
            open_menu: None,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.font_size_input.clone(), self.line_height_input.clone()]
    }

    fn font_size_text(&self, cx: &App) -> String {
        self.font_size_input.read(cx).value().to_string()
    }

    fn line_height_text(&self, cx: &App) -> String {
        self.line_height_input.read(cx).value().to_string()
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        if self.use_custom_font != self.baseline_use_custom_font
            || self.alternate_row_colors != self.baseline_alternate_row_colors
            || self.show_boolean_as != self.baseline_show_boolean_as
        {
            return true;
        }
        if self.use_custom_font
            && (self.font_family != self.baseline_font_family
                || self.font_size_text(cx) != self.baseline_font_size_text
                || self.line_height_text(cx) != self.baseline_line_height_text)
        {
            return true;
        }
        false
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.use_custom_font != self.baseline_use_custom_font {
            updates.push((
                storage_key(KEY_USE_CUSTOM_FONT),
                SettingScope::Application,
                Value::Bool(self.use_custom_font),
            ));
        }
        if self.alternate_row_colors != self.baseline_alternate_row_colors {
            updates.push((
                storage_key(KEY_ALTERNATE_ROW_COLORS),
                SettingScope::Application,
                Value::Bool(self.alternate_row_colors),
            ));
        }
        if self.show_boolean_as != self.baseline_show_boolean_as {
            updates.push((
                storage_key(KEY_SHOW_BOOLEAN_AS),
                SettingScope::Application,
                Value::String(self.show_boolean_as.key().to_string()),
            ));
        }
        let size_text = self.font_size_text(cx);
        let line_text = self.line_height_text(cx);
        let size = parse_font_size(&size_text);
        let line_height = parse_line_height(&line_text);
        if self.use_custom_font {
            let custom_toggled = self.use_custom_font != self.baseline_use_custom_font;
            if custom_toggled || self.font_family != self.baseline_font_family {
                updates.push((
                    storage_key(KEY_FONT_FAMILY),
                    SettingScope::Application,
                    Value::String(self.font_family.clone()),
                ));
            }
            if custom_toggled || size_text != self.baseline_font_size_text {
                updates.push((
                    storage_key(KEY_FONT_SIZE),
                    SettingScope::Application,
                    Value::from(f64::from(size)),
                ));
            }
            if custom_toggled || line_text != self.baseline_line_height_text {
                updates.push((
                    storage_key(KEY_LINE_HEIGHT),
                    SettingScope::Application,
                    Value::from(f64::from(line_height)),
                ));
            }
        } else if self.baseline_use_custom_font {
            updates.extend([
                (
                    storage_key(KEY_FONT_FAMILY),
                    SettingScope::Application,
                    Value::String(self.global_font_family.clone()),
                ),
                (
                    storage_key(KEY_FONT_SIZE),
                    SettingScope::Application,
                    Value::from(13.0f64),
                ),
                (
                    storage_key(KEY_LINE_HEIGHT),
                    SettingScope::Application,
                    Value::from(1.2f64),
                ),
            ]);
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.baseline_use_custom_font = self.use_custom_font;
        self.baseline_alternate_row_colors = self.alternate_row_colors;
        self.baseline_show_boolean_as = self.show_boolean_as;
        self.baseline_font_family = self.font_family.clone();
        self.baseline_font_size_text = self.font_size_text(cx);
        self.baseline_line_height_text = self.line_height_text(cx);
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        let global_font_family = crate::api::design::current_mono_font(cx);
        let use_custom_font = load_bool(settings, KEY_USE_CUSTOM_FONT, false);
        let alternate_row_colors = load_bool(settings, KEY_ALTERNATE_ROW_COLORS, false);
        let show_boolean_as = load_boolean_mode(settings);
        let (font_family, font_size_text, line_height_text) = if use_custom_font {
            (
                load_string(settings, KEY_FONT_FAMILY, &global_font_family),
                load_font_size_text(settings),
                load_line_height_text(settings),
            )
        } else {
            (
                global_font_family.clone(),
                GLOBAL_FONT_SIZE.to_string(),
                GLOBAL_LINE_HEIGHT.to_string(),
            )
        };
        self.global_font_family = global_font_family;
        self.use_custom_font = use_custom_font;
        self.baseline_use_custom_font = use_custom_font;
        self.alternate_row_colors = alternate_row_colors;
        self.baseline_alternate_row_colors = alternate_row_colors;
        self.show_boolean_as = show_boolean_as;
        self.baseline_show_boolean_as = show_boolean_as;
        self.font_family = font_family.clone();
        self.baseline_font_family = font_family;
        self.baseline_font_size_text = font_size_text.clone();
        self.baseline_line_height_text = line_height_text.clone();
        self.font_size_input.update(cx, |input, cx| {
            input.set_value(font_size_text, window, cx);
        });
        self.line_height_input.update(cx, |input, cx| {
            input.set_value(line_height_text, window, cx);
        });
        self.open_menu = None;
    }
}

pub(super) fn watch_inputs(
    state: &DataEditorsUiState,
    cx: &mut Context<SettingsPagesHost>,
) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    for input in state.input_entities() {
        subscriptions.push(cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
    }
    subscriptions
}

impl SettingsPagesHost {
    pub(super) fn data_editors_init(
        application: Option<&Application>,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> DataEditorsUiState {
        DataEditorsUiState::new(application, settings, window, cx)
    }

    fn data_editors_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn data_editors_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.data_editors_settings();
        self.data_editors_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn data_editors_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.data_editors_ui.build_updates(cx)
    }

    pub(super) fn data_editors_mark_saved(&mut self, cx: &App) {
        self.data_editors_ui.mark_saved(cx);
    }

    pub(super) fn data_editors_dirty(&self, cx: &App) -> bool {
        self.data_editors_ui.is_dirty(cx)
    }

    pub fn data_editors_is_dirty(&self, cx: &App) -> bool {
        self.data_editors_ui.is_dirty(cx)
    }

    pub fn data_editors_use_custom_font(&self) -> bool {
        self.data_editors_ui.use_custom_font
    }

    pub fn data_editors_alternate_row_colors(&self) -> bool {
        self.data_editors_ui.alternate_row_colors
    }

    pub fn data_editors_show_boolean_as(&self) -> &'static str {
        self.data_editors_ui.show_boolean_as.key()
    }

    pub fn data_editors_font_family(&self) -> &str {
        &self.data_editors_ui.font_family
    }

    pub fn data_editors_font_size(&self, cx: &App) -> String {
        self.data_editors_ui.font_size_text(cx)
    }

    pub fn data_editors_line_height(&self, cx: &App) -> String {
        self.data_editors_ui.line_height_text(cx)
    }

    pub fn data_editors_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "font_size" => Some(self.data_editors_ui.font_size_input.clone()),
            "line_height" => Some(self.data_editors_ui.line_height_input.clone()),
            _ => None,
        }
    }

    fn data_editors_toggle_use_custom_font(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.data_editors_ui.use_custom_font;
        self.data_editors_ui.use_custom_font = next;
        if !next {
            let global = crate::api::design::current_mono_font(cx);
            self.data_editors_ui.global_font_family = global.clone();
            self.data_editors_ui.font_family = global;
            self.data_editors_ui
                .font_size_input
                .update(cx, |input, cx| {
                    input.set_value(GLOBAL_FONT_SIZE, window, cx);
                });
            self.data_editors_ui
                .line_height_input
                .update(cx, |input, cx| {
                    input.set_value(GLOBAL_LINE_HEIGHT, window, cx);
                });
            if self.data_editors_ui.open_menu == Some(MENU_FONT_FAMILY) {
                self.data_editors_ui.open_menu = None;
            }
        }
        cx.notify();
    }

    fn data_editors_toggle_alternate(&mut self, cx: &mut Context<Self>) {
        self.data_editors_ui.alternate_row_colors = !self.data_editors_ui.alternate_row_colors;
        cx.notify();
    }

    fn data_editors_toggle_menu(&mut self, menu: &'static str, cx: &mut Context<Self>) {
        if menu == MENU_FONT_FAMILY && !self.data_editors_ui.use_custom_font {
            self.data_editors_ui.open_menu = None;
            cx.notify();
            return;
        }
        self.data_editors_ui.open_menu = if self.data_editors_ui.open_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    fn data_editors_pick_font_family(&mut self, family: String, cx: &mut Context<Self>) {
        if crate::api::settings::pages::product_data::font_families(cx)
            .iter()
            .any(|(name, _)| name == &family)
        {
            self.data_editors_ui.font_family = family;
        }
        self.data_editors_ui.open_menu = None;
        cx.notify();
    }

    fn data_editors_pick_boolean_mode(&mut self, mode: BooleanMode, cx: &mut Context<Self>) {
        self.data_editors_ui.show_boolean_as = mode;
        self.data_editors_ui.open_menu = None;
        cx.notify();
    }

    fn data_editors_menu_item(
        &self,
        id: &str,
        label: &str,
        selected: bool,
        s: &Settings,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        div()
            .id(SharedString::from(id.to_string()))
            .aria_label(label.to_string())
            .test_support()
            .h(px(24.))
            .w_full()
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(2.))
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .cursor_pointer()
            .when(selected, |this| this.bg(s.row_selected_bg))
            .when(!selected, |this| {
                this.hover(|style| style.bg(s.row_hover_bg))
            })
            .on_click(on_click)
            .child(label.to_string())
            .into_any_element()
    }

    fn data_editors_combo_box(
        id: &'static str,
        label: impl Into<SharedString>,
        width: f32,
        enabled: bool,
        s: &Settings,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let text = label.into();
        let arrow = if enabled {
            s.text_secondary
        } else {
            s.text_disabled
        };
        div()
            .id(id)
            .aria_label(text.clone())
            .test_support()
            .h(px(28.))
            .w(px(width))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(8.))
            .pr(px(9.))
            .rounded(px(4.))
            .border_1()
            .border_color(if enabled {
                s.input_border
            } else {
                s.menu_border
            })
            .when(enabled, |this| this.bg(s.menu_bg).cursor_pointer())
            .when(!enabled, |this| this.bg(Hsla::transparent_black()))
            .when(enabled, |this| this.on_click(on_click))
            .child(
                div()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if enabled { s.text } else { s.text_disabled })
                    .child(text),
            )
            .child(div().flex_1())
            .child(
                crate::api::kit::component::Icon::new(
                    crate::api::kit::component::IconName::ChevronDown,
                )
                .size(px(12.))
                .text_color(arrow),
            )
            .into_any_element()
    }

    fn data_editors_disabled_field(text: String, s: &Settings) -> AnyElement {
        div()
            .w_full()
            .h(px(28.))
            .rounded(px(4.))
            .border_1()
            .border_color(s.menu_border)
            .bg(s.input_bg)
            .px(px(8.))
            .pb(px(2.))
            .flex()
            .items_center()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(s.text_disabled)
            .whitespace_nowrap()
            .child(text)
            .into_any_element()
    }

    pub(super) fn data_editors_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.data_editors_ui;
        let use_custom_font = state.use_custom_font;
        let alternate = state.alternate_row_colors;
        let boolean_mode = state.show_boolean_as;
        let font_family = state.font_family.clone();
        let font_size = parse_font_size(&state.font_size_text(cx));
        let line_height = parse_line_height(&state.line_height_text(cx));

        // ---------- 行 1：使用自定义字体 ----------
        let weak = cx.weak_entity();
        let weak_custom = cx.weak_entity();
        let custom_font_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .child(controls::checkbox_box(
                "settings-data-editors-use-custom-font",
                use_custom_font,
                true,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak_custom.update(cx, |this, cx| {
                        this.data_editors_toggle_use_custom_font(window, cx)
                    });
                },
            ))
            .child(
                div()
                    .pl(px(8.))
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .whitespace_nowrap()
                    .child("使用自定义字体:"),
            );

        // ---------- 行 2：字体选项（缩进 24px，未勾选禁用） ----------
        let font_family_combo = Self::data_editors_combo_box(
            "settings-data-editors-font-family",
            font_family.clone(),
            266.,
            use_custom_font,
            s,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.data_editors_toggle_menu(MENU_FONT_FAMILY, cx)
            }),
        );
        // 输入框固定 28px 高；未勾选自定义字体时按 IDEA 禁用态绘制（#4C4F56 文字，
        // 不走 gpui Input 的 0.5 透明度，避免禁用文字偏暗）。
        let font_size_field = {
            let wrapper = div()
                .id("settings-data-editors-font-size")
                .test_support()
                .w(px(44.))
                .h(px(28.));
            if use_custom_font {
                let input = state.font_size_input.clone();
                let element = Input::new(&input)
                    .aria_label("字号")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .pb(px(2.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(12.))
                    .rounded(px(4.));
                wrapper.child(crate::api::kit::Styled::h(element, px(28.)))
            } else {
                wrapper.child(Self::data_editors_disabled_field(
                    state.font_size_text(cx),
                    s,
                ))
            }
        };
        let line_height_field = {
            let wrapper = div()
                .id("settings-data-editors-line-height")
                .test_support()
                .w(px(44.))
                .h(px(28.));
            if use_custom_font {
                let input = state.line_height_input.clone();
                let element = Input::new(&input)
                    .aria_label("行高")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .pb(px(2.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(12.))
                    .rounded(px(4.));
                wrapper.child(crate::api::kit::Styled::h(element, px(28.)))
            } else {
                wrapper.child(Self::data_editors_disabled_field(
                    state.line_height_text(cx),
                    s,
                ))
            }
        };
        let font_options_row = div()
            .relative()
            .w(px(596.))
            .h(px(28.))
            .child(
                div()
                    .absolute()
                    .left(px(24.))
                    .top(px(0.))
                    .child(font_family_combo),
            )
            .child(
                div()
                    .id("settings-data-editors-size-label")
                    .test_support()
                    .absolute()
                    .left(px(306.))
                    .top(px(0.))
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if use_custom_font {
                        s.text
                    } else {
                        s.text_disabled
                    })
                    .whitespace_nowrap()
                    .child("大小:"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(338.))
                    .top(px(1.))
                    .child(font_size_field),
            )
            .child(
                div()
                    .id("settings-data-editors-line-height-label")
                    .test_support()
                    .absolute()
                    .left(px(398.))
                    .top(px(0.))
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if use_custom_font {
                        s.text
                    } else {
                        s.text_disabled
                    })
                    .whitespace_nowrap()
                    .child("行高:"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(470.))
                    .top(px(1.))
                    .child(line_height_field),
            );

        // ---------- 行 3：交替行颜色 ----------
        let weak_alt = cx.weak_entity();
        let alternate_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .child(controls::checkbox_box(
                "settings-data-editors-alternate-row-colors",
                alternate,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_alt.update(cx, |this, cx| this.data_editors_toggle_alternate(cx));
                },
            ))
            .child(
                div()
                    .pl(px(8.))
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .whitespace_nowrap()
                    .child("交替行颜色"),
            );

        // ---------- 行 4：将布尔值显示为 ----------
        let boolean_row = div()
            .relative()
            .w(px(596.))
            .h(px(28.))
            .child(
                div()
                    .id("settings-data-editors-boolean-label")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .whitespace_nowrap()
                    .child("将布尔值显示为:"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(149.))
                    .top(px(0.))
                    .w(px(116.))
                    .child(Self::data_editors_combo_box(
                        "settings-data-editors-show-boolean-as",
                        boolean_mode.label(),
                        116.,
                        true,
                        s,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.data_editors_toggle_menu(MENU_BOOLEAN_MODE, cx)
                        }),
                    )),
            );

        // ---------- 预览表（DataGrid 20 行示例） ----------
        let row_height = ((font_size * line_height + 10.0).round()).max(13.);
        let header_text = |text: &'static str| {
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .font_family(font_family.clone())
                .text_color(hsla(GRID_HEADER_TEXT))
                .whitespace_nowrap()
                .child(text)
        };
        let header_cell =
            |text: Option<&'static str>, width: f32, sort: bool, divider: bool| -> AnyElement {
                let mut cell = div()
                    .relative()
                    .h(px(26.))
                    .w(px(width))
                    .flex_none()
                    .when(divider, |this| this.border_r_1().border_color(s.border))
                    .flex()
                    .items_center();
                if let Some(text) = text {
                    cell = cell.pl(px(4.)).child(header_text(text));
                }
                if sort {
                    cell = cell.child(
                        div()
                            .absolute()
                            .right(px(15.5))
                            .top(px(9.))
                            .w(px(6.))
                            .h(px(8.))
                            .child(
                                crate::api::kit::component::Icon::default()
                                    .data(SORT_SVG)
                                    .size(px(6.))
                                    .text_color(hsla(GRID_SORT_ICON)),
                            ),
                    );
                }
                cell.into_any_element()
            };
        let header = div()
            .flex()
            .items_center()
            .h(px(26.))
            .w_full()
            .bg(hsla(GRID_HEADER_BG))
            .child(header_cell(None, 33., false, true))
            .child(header_cell(Some("customer_id"), 128., true, true))
            .child(header_cell(Some("first_name"), 120., true, true))
            .child(header_cell(Some("last_name"), 112., true, true))
            .child(header_cell(Some("active"), 88., true, true))
            .child(header_cell(Some("create_date"), 209., true, false));

        let cell_text = |text: String, color: Hsla| -> AnyElement {
            div()
                .text_size(px(font_size))
                .line_height(px(font_size * line_height))
                .font_family(font_family.clone())
                .text_color(color)
                .whitespace_nowrap()
                .child(text)
                .into_any_element()
        };
        let mut rows = Vec::new();
        for (row_index, (id, first, last, active, date)) in SAMPLE_ROWS.iter().enumerate() {
            let striped_here = alternate && row_index % 2 == 0;
            let row_bg = if striped_here {
                hsla(GRID_STRIPED_BG)
            } else {
                s.content_bg
            };
            let separator_bg = if alternate { row_bg } else { hsla(GRID_LINE) };
            let text_color = hsla(GRID_CELL_TEXT);
            let row_id =
                SharedString::from(format!("settings-data-editors-preview-row-{row_index}"));
            let active_cell: AnyElement = match boolean_mode {
                BooleanMode::Text => {
                    let value_text = if *active { "true" } else { "false" };
                    div()
                        .id(SharedString::from(format!(
                            "settings-data-editors-preview-active-{}",
                            row_index
                        )))
                        .aria_label(format!("{} {} · {}", first, last, value_text))
                        .test_support()
                        .h_full()
                        .w_full()
                        .flex()
                        .items_center()
                        .pb(px(4.))
                        .child(
                            div()
                                .pl(px(6.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(div().w(px(8.)).flex().justify_center().child(cell_text(
                                    if *active {
                                        "•".to_string()
                                    } else {
                                        String::new()
                                    },
                                    text_color,
                                )))
                                .child(cell_text(value_text.to_string(), text_color)),
                        )
                        .into_any_element()
                }
                BooleanMode::Checkboxes => {
                    let checkbox = if *active {
                        div()
                            .size(px(16.))
                            .rounded(px(2.))
                            .bg(s.checkbox_checked)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                crate::api::kit::component::Icon::default()
                                    .data(CHECK_SVG)
                                    .size(px(12.))
                                    .text_color(Hsla::white()),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .size(px(16.))
                            .rounded(px(2.))
                            .bg(s.control_bg)
                            .border_1()
                            .border_color(s.control_border)
                            .into_any_element()
                    };
                    div()
                        .id(SharedString::from(format!(
                            "settings-data-editors-preview-checkbox-{}",
                            row_index
                        )))
                        .test_support()
                        .h_full()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .pr(px(4.))
                        .child(checkbox)
                        .into_any_element()
                }
            };
            let column_cell = |width: f32,
                               divider: bool,
                               align_right: bool,
                               align_center: bool,
                               child: AnyElement|
             -> AnyElement {
                div()
                    .h(px(row_height))
                    .w(px(width))
                    .flex_none()
                    .flex()
                    .items_center()
                    .when(divider, |this| {
                        this.border_r_1().border_color(hsla(GRID_LINE))
                    })
                    .when(align_right, |this| this.justify_end().pr(px(5.)))
                    .when(align_center, |this| this.justify_center())
                    .when(!align_right && !align_center, |this| this.pl(px(3.)))
                    .child(child)
                    .into_any_element()
            };
            let row_body = div()
                .h(px(row_height))
                .w_full()
                .flex()
                .items_center()
                .bg(row_bg)
                .child(column_cell(
                    33.,
                    true,
                    false,
                    true,
                    cell_text(id.to_string(), hsla(GRID_ROW_NUMBER)),
                ))
                .child(column_cell(
                    128.,
                    true,
                    true,
                    false,
                    cell_text((row_index + 1).to_string(), text_color),
                ))
                .child(column_cell(
                    120.,
                    true,
                    false,
                    false,
                    cell_text((*first).to_string(), text_color),
                ))
                .child(column_cell(
                    112.,
                    true,
                    false,
                    false,
                    cell_text((*last).to_string(), text_color),
                ))
                .child(column_cell(88., true, false, false, active_cell))
                .child(column_cell(
                    209.,
                    false,
                    false,
                    false,
                    cell_text((*date).to_string(), text_color),
                ));
            rows.push(
                div()
                    .id(row_id)
                    .test_support()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(row_body)
                    .child(div().h(px(1.)).w_full().bg(separator_bg))
                    .into_any_element(),
            );
        }
        let preview = div()
            .id("settings-data-editors-preview")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(167.))
            .w(px(692.))
            .flex()
            .flex_col()
            .border_1()
            .border_color(s.border)
            .child(header)
            .child(div().h(px(1.)).w_full().bg(s.border))
            .children(rows);

        // 下拉菜单在页面根部最后绘制，避免被后续兄弟控件（交替行/布尔值行/预览表）盖住。
        let font_menu_overlay = if use_custom_font && state.open_menu == Some(MENU_FONT_FAMILY) {
            let mut menu = div()
                .id("settings-data-editors-font-family-menu")
                .test_support()
                .absolute()
                .left(px(24.))
                .top(px(58.))
                .w(px(266.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            let font_families = crate::api::settings::pages::product_data::font_families(cx);
            for (family, _) in &font_families {
                let selected = *family == font_family;
                let weak_pick = weak.clone();
                let family_owned = family.to_string();
                let item_id = format!("settings-data-editors-font-family-menu-{}", slug(family));
                menu = menu.child(self.data_editors_menu_item(
                    &item_id,
                    family,
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak_pick.update(cx, |this, cx| {
                            this.data_editors_pick_font_family(family_owned.clone(), cx);
                        });
                    },
                ));
            }
            Some(menu.into_any_element())
        } else {
            None
        };
        let boolean_menu_overlay = if state.open_menu == Some(MENU_BOOLEAN_MODE) {
            let mut menu = div()
                .id("settings-data-editors-show-boolean-as-menu")
                .test_support()
                .absolute()
                .left(px(149.))
                .top(px(136.))
                .w(px(116.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for mode in [BooleanMode::Text, BooleanMode::Checkboxes] {
                let selected = mode == boolean_mode;
                let weak_pick = weak.clone();
                let item_id = format!("settings-data-editors-show-boolean-as-menu-{}", mode.key());
                menu = menu.child(self.data_editors_menu_item(
                    &item_id,
                    mode.label(),
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak_pick.update(cx, |this, cx| {
                            this.data_editors_pick_boolean_mode(mode, cx);
                        });
                    },
                ));
            }
            Some(menu.into_any_element())
        } else {
            None
        };

        div()
            .id("settings-data-editors-page")
            .test_support()
            .relative()
            .w(px(692.))
            .h(px(736.))
            .flex()
            .flex_col()
            .child(custom_font_row)
            .child(div().pt(px(13.)).child(font_options_row))
            .child(div().pt(px(21.)).child(alternate_row))
            .child(div().pt(px(13.)).child(boolean_row))
            .child(preview)
            .when_some(font_menu_overlay, |this, menu| this.child(menu))
            .when_some(boolean_menu_overlay, |this, menu| this.child(menu))
            .into_any_element()
    }
}
