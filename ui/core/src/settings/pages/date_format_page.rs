//! 设置窗口「日期格式」页（`system-settings.date-format`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `DateTimeFormatConfigurable.kt` 与 `DateTimeFormatManager.java`：
//! 默认 override=false、use24Hour=true、pattern="dd MMM yyyy"、prettyFormatting=true；
//! 第 1 行复选框 x272；缩进组 x296：`日期格式:` 标签 + 176×28 文本框 (375,114)（16 列，
//! 禁用态边 #33353B/字 #4C4F56）、24 小时复选框 (296,154)（禁用已勾选 #393B40/#6F737A）、
//! 预览注释 y183（`31 12月 2100 23:59`，禁用字 #4C4F56）；pretty 复选框 (272,218) + 说明
//! x296 y241（斜体“今天/昨天/10 分钟前”）。数据格式校验/预览随输入实时更新。
//!
//! 布局对照 `.scratch/idea-ref/settings/system-settings.date-format.png`（884×692，Islands Dark）。

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("system-settings.date-format");
const DEFAULT_PATTERN: &str = "dd MMM yyyy";

const KEYS: [&str; 4] = [
    "override_system_date_format",
    "use_24_hour_time",
    "date_format_pattern",
    "pretty_formatting",
];

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in KEYS {
        let default = match key {
            "use_24_hour_time" | "pretty_formatting" => Value::Bool(true),
            "date_format_pattern" => Value::String(DEFAULT_PATTERN.to_string()),
            _ => Value::Bool(false),
        };
        let is_pattern = key == "date_format_pattern";
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default,
            move |value| match value {
                Value::Bool(_) if !is_pattern => Ok(()),
                Value::String(_) if is_pattern => Ok(()),
                _ => Err("选项类型不符合日期格式页定义".to_string()),
            },
        );
    }
}

/// 日期格式页草稿状态；日期模式文本保存在 `InputState`。
pub(super) struct DateFormatUiState {
    pub(super) input: Entity<InputState>,
    override_system: bool,
    use_24_hour: bool,
    pretty_formatting: bool,
    baseline_override: bool,
    baseline_use_24_hour: bool,
    baseline_pretty: bool,
    baseline_pattern: String,
}

impl DateFormatUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let mut override_system = false;
        let mut use_24_hour = true;
        let mut pretty_formatting = true;
        let mut pattern = DEFAULT_PATTERN.to_string();
        if let Some(settings) = settings {
            if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key(KEYS[0])) {
                override_system = value;
            }
            if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key(KEYS[1])) {
                use_24_hour = value;
            }
            if let Ok(Value::String(value)) = settings.get_raw(&storage_key(KEYS[2]))
                && validate_pattern(&value).is_ok()
            {
                pattern = value;
            }
            if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key(KEYS[3])) {
                pretty_formatting = value;
            }
        }
        let initial = pattern.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(initial.clone()))
        });
        Self {
            input,
            override_system,
            use_24_hour,
            pretty_formatting,
            baseline_override: override_system,
            baseline_use_24_hour: use_24_hour,
            baseline_pretty: pretty_formatting,
            baseline_pattern: pattern,
        }
    }

    pub(super) fn pattern(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn reload(&mut self, settings: Option<&SettingsService>, window: &mut Window, cx: &mut App) {
        let mut override_system = false;
        let mut use_24_hour = true;
        let mut pretty_formatting = true;
        let mut pattern = DEFAULT_PATTERN.to_string();
        if let Some(settings) = settings {
            if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key(KEYS[0])) {
                override_system = value;
            }
            if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key(KEYS[1])) {
                use_24_hour = value;
            }
            if let Ok(Value::String(value)) = settings.get_raw(&storage_key(KEYS[2]))
                && validate_pattern(&value).is_ok()
            {
                pattern = value;
            }
            if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key(KEYS[3])) {
                pretty_formatting = value;
            }
        }
        self.override_system = override_system;
        self.use_24_hour = use_24_hour;
        self.pretty_formatting = pretty_formatting;
        self.baseline_override = override_system;
        self.baseline_use_24_hour = use_24_hour;
        self.baseline_pretty = pretty_formatting;
        self.baseline_pattern = pattern.clone();
        self.input
            .update(cx, |input, cx| input.set_value(pattern, window, cx));
    }
}

pub(super) fn watch_input(
    input: &Entity<InputState>,
    cx: &mut Context<SettingsPagesHost>,
) -> Subscription {
    cx.subscribe(input, |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
}

impl SettingsPagesHost {
    pub(super) fn date_format_init(
        window: &mut Window,
        cx: &mut Context<Self>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> DateFormatUiState {
        let _ = application;
        DateFormatUiState::new(window, cx, settings)
    }

    fn date_format_toggle_override(&mut self, cx: &mut Context<Self>) {
        self.date_format_ui.override_system = !self.date_format_ui.override_system;
        cx.notify();
    }

    fn date_format_toggle_24(&mut self, cx: &mut Context<Self>) {
        if self.date_format_ui.override_system {
            self.date_format_ui.use_24_hour = !self.date_format_ui.use_24_hour;
            cx.notify();
        }
    }

    fn date_format_toggle_pretty(&mut self, cx: &mut Context<Self>) {
        self.date_format_ui.pretty_formatting = !self.date_format_ui.pretty_formatting;
        cx.notify();
    }

    pub(super) fn date_format_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.date_format_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn date_format_override(&self) -> bool {
        self.date_format_ui.override_system
    }

    pub fn date_format_use_24(&self) -> bool {
        self.date_format_ui.use_24_hour
    }

    pub fn date_format_pretty(&self) -> bool {
        self.date_format_ui.pretty_formatting
    }

    pub fn date_format_pattern(&self, cx: &App) -> String {
        self.date_format_ui.pattern(cx)
    }

    pub fn date_format_input(&self) -> Entity<InputState> {
        self.date_format_ui.input.clone()
    }

    pub fn date_format_is_dirty(&self, cx: &App) -> bool {
        self.date_format_ui.override_system != self.date_format_ui.baseline_override
            || self.date_format_ui.use_24_hour != self.date_format_ui.baseline_use_24_hour
            || self.date_format_ui.pretty_formatting != self.date_format_ui.baseline_pretty
            || self.date_format_ui.pattern(cx) != self.date_format_ui.baseline_pattern
    }

    pub(super) fn date_format_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let state = &self.date_format_ui;
        let pattern = state.pattern(cx);
        let mut updates = Vec::new();
        if state.override_system != state.baseline_override {
            updates.push((
                storage_key(KEYS[0]),
                SettingScope::Application,
                Value::Bool(state.override_system),
            ));
        }
        if state.use_24_hour != state.baseline_use_24_hour {
            updates.push((
                storage_key(KEYS[1]),
                SettingScope::Application,
                Value::Bool(state.use_24_hour),
            ));
        }
        if pattern != state.baseline_pattern {
            updates.push((
                storage_key(KEYS[2]),
                SettingScope::Application,
                Value::String(pattern),
            ));
        }
        if state.pretty_formatting != state.baseline_pretty {
            updates.push((
                storage_key(KEYS[3]),
                SettingScope::Application,
                Value::Bool(state.pretty_formatting),
            ));
        }
        updates
    }

    pub(super) fn date_format_mark_saved(&mut self, cx: &App) {
        let state = &mut self.date_format_ui;
        state.baseline_override = state.override_system;
        state.baseline_use_24_hour = state.use_24_hour;
        state.baseline_pretty = state.pretty_formatting;
        state.baseline_pattern = state.pattern(cx);
    }

    pub(super) fn validate_date_format(&self, cx: &App) -> Result<(), String> {
        let pattern = self.date_format_ui.pattern(cx);
        validate_pattern(&pattern).map_err(|error| error.to_string())
    }

    pub(super) fn date_format_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.date_format_ui;
        let override_system = state.override_system;
        let use_24_hour = state.use_24_hour;
        let pretty_formatting = state.pretty_formatting;
        let pattern = state.pattern(cx);
        let pattern_error = validate_pattern(&pattern).err();
        let preview = match format_preview(&pattern, use_24_hour) {
            Ok(text) => text,
            Err(error) => error,
        };
        let label_color = if override_system {
            s.text
        } else {
            s.text_disabled
        };
        let preview_color = if override_system {
            s.text_secondary
        } else {
            s.text_disabled
        };
        let group_check_color = if override_system {
            s.text
        } else {
            s.text_disabled
        };

        let weak_override = cx.weak_entity();
        let override_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-date-format-override",
                override_system,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ =
                        weak_override.update(cx, |this, cx| this.date_format_toggle_override(cx));
                },
            ))
            .child(controls::label("重写系统日期和时间格式", s));

        let input_element = Input::new(&state.input)
            .aria_label("日期格式")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!override_system)
            .w_full()
            .bg(if override_system {
                s.input_bg
            } else {
                s.content_bg
            })
            .border_color(if override_system {
                s.input_border
            } else {
                s.menu_border
            })
            .text_color(label_color)
            .text_size(px(13.))
            .rounded(px(4.));
        let input_element = crate::api::kit::Styled::h(input_element, px(28.));
        let field = div()
            .id("settings-date-format-field")
            .test_support()
            .w(px(176.))
            .h(px(28.))
            .child(input_element);
        let date_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .child(
                div()
                    .w(px(79.))
                    .flex_none()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(label_color)
                    .child("日期格式:"),
            )
            .child(field);

        let error_row = pattern_error.map(|error| {
            div()
                .id("settings-date-format-error")
                .aria_label(error.to_string())
                .test_support()
                .pt(px(4.))
                .pl(px(24.))
                .text_size(px(12.))
                .line_height(px(15.))
                .text_color(s.error)
                .child(error.to_string())
        });

        let weak_24 = cx.weak_entity();
        let use24_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-date-format-use24",
                use_24_hour,
                override_system,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_24.update(cx, |this, cx| this.date_format_toggle_24(cx));
                },
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(group_check_color)
                    .child("使用 24 小时时间"),
            );

        let preview_row = div()
            .id("settings-date-format-preview")
            .aria_label(preview.clone())
            .test_support()
            .h(px(15.))
            .flex()
            .items_start()
            .child(
                div()
                    .font_family("Segoe UI")
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(preview_color)
                    .child(preview),
            );

        let weak_pretty = cx.weak_entity();
        let pretty_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-date-format-pretty",
                pretty_formatting,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_pretty.update(cx, |this, cx| this.date_format_toggle_pretty(cx));
                },
            ))
            .child(controls::label("使用美化的格式", s));

        let pretty_comment = div().pl(px(24.)).child(
            div()
                .id("settings-date-format-pretty-comment")
                .test_support()
                .h(px(15.))
                .flex()
                .items_center()
                .text_size(px(12.))
                .line_height(px(15.))
                .text_color(s.text_secondary)
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("将数字日期替换为"),
                )
                .child(
                    div()
                        .italic()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("今天"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("、"),
                )
                .child(
                    div()
                        .italic()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("昨天"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("和 "),
                )
                .child(
                    div()
                        .italic()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("10 分钟前"),
                ),
        );

        let mut group = div().pl(px(24.)).flex().flex_col();
        if let Some(error_row) = error_row {
            group = group
                .child(div().pt(px(13.)).child(date_row))
                .child(error_row);
        } else {
            group = group.child(div().pt(px(13.)).child(date_row));
        }
        group = group
            .child(div().pt(px(12.)).child(use24_row))
            .child(div().pt(px(13.)).child(preview_row));

        div()
            .id("settings-date-format-page")
            .test_support()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(override_row)
            .child(group)
            .child(div().pt(px(20.)).child(pretty_row))
            .child(div().pt(px(7.)).child(pretty_comment))
            .into_any_element()
    }
}

/// Java `SimpleDateFormat` 规则校验（与 `DateTimeFormatConfigurable.validateDatePattern` 对齐）：
/// 非法模式字母/未闭合引号 → 无效模式；含引号则跳过时间字母检查；否则禁止 a/H/h/K/k/m/S/s。
pub(super) fn validate_pattern(pattern: &str) -> Result<(), String> {
    let mut chars = pattern.chars().peekable();
    let mut in_quote = false;
    let mut has_quote = false;
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                continue;
            }
            has_quote = true;
            in_quote = !in_quote;
            continue;
        }
        if in_quote {
            continue;
        }
        if c.is_ascii_alphabetic() && !"GyYMLwWdDFEuahKkHmsSzZX".contains(c) {
            return Err(format!("无效模式: Illegal pattern character '{c}'"));
        }
    }
    if in_quote {
        return Err("无效模式: Unterminated quote".to_string());
    }
    if !has_quote && pattern.chars().any(|c| "aHhKkmSs".contains(c)) {
        return Err("日期格式不应包含时间模式(小时、分钟、秒)".to_string());
    }
    Ok(())
}

/// 格式化示例日期 2100-12-31 23:59（`DateFormatUtil.getSampleDateTime`），支持常用日期/时间模式字母。
pub(super) fn format_preview(pattern: &str, use_24_hour: bool) -> Result<String, String> {
    let mut chars = pattern.chars().peekable();
    let mut in_quote = false;
    while let Some(&c) = chars.peek() {
        if c == '\'' {
            chars.next();
            if chars.peek() == Some(&'\'') {
                chars.next();
                continue;
            }
            in_quote = !in_quote;
            continue;
        }
        if !in_quote && c.is_ascii_alphabetic() && !"GyYMLwWdDFEuahKkHmsSzZX".contains(c) {
            return Err(format!("无效模式: Illegal pattern character '{c}'"));
        }
        chars.next();
    }
    if in_quote {
        return Err("无效模式: Unterminated quote".to_string());
    }
    let date = format_tokens(pattern, false);
    let time = if use_24_hour {
        format_tokens("HH:mm", true)
    } else {
        format_tokens("h:mm a", true)
    };
    Ok(format!("{date} {time}"))
}

fn format_tokens(pattern: &str, time: bool) -> String {
    let mut out = String::new();
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0usize;
    let mut in_quote = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if i + 1 < chars.len() && chars[i + 1] == '\'' {
                out.push('\'');
                i += 2;
                continue;
            }
            in_quote = !in_quote;
            i += 1;
            continue;
        }
        if in_quote || !c.is_ascii_alphabetic() {
            out.push(c);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && chars[j] == c {
            j += 1;
        }
        let count = j - i;
        match c {
            'y' => {
                if count <= 2 {
                    out.push_str("00");
                } else {
                    out.push_str(&format!("{:0width$}", 2100, width = count.min(4)));
                }
            }
            'M' | 'L' => match count {
                1 => out.push_str("12"),
                2 => out.push_str("12"),
                3 => out.push_str("12月"),
                _ => out.push_str("十二月"),
            },
            'd' => out.push_str(&format!("{:0width$}", 31, width = count.min(2))),
            'E' => {
                if count >= 4 {
                    out.push_str("星期五");
                } else {
                    out.push_str("周五");
                }
            }
            'H' => out.push_str(&format!("{:0width$}", 23, width = count.min(2))),
            'h' => out.push_str(&format!("{:0width$}", 11, width = count.min(2))),
            'm' => out.push_str(&format!("{:0width$}", 59, width = count.min(2))),
            's' => out.push_str(&format!("{:0width$}", 0, width = count.min(2))),
            'a' => out.push_str(if time { "下午" } else { "AM" }),
            'G' => out.push_str("公元"),
            'u' => out.push('1'),
            _ => {
                for _ in 0..count {
                    out.push(c);
                }
            }
        }
        i = j;
    }
    out
}
