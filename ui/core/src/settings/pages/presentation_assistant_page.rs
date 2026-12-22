//! 设置窗口「Presentation Assistant」页（`presentation-assistant`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格依据（只读参考 `_ref/intellij-community/platform/platform-impl/presentation-assistant/`）：
//! - `PresentationAssistantConfigurable.kt`：页面控件树（顶部总开关、缩进 24px 的四行
//!   `Popup size` / `Display for` + 单位 / `Position` / `Keymaps` 分组与 Main/Additional 两行）、
//!   下拉联动回填 Label、Additional 复选框控制附加下拉与 Label 启用/禁用、Apply 只写变化字段；
//! - `PresentationAssistantSettings.kt` / `PresentationAssistant.kt` / `KeymapKind.kt`：9 个设置项
//!   的类型、默认值、枚举回退与键位默认标签；
//! - 本机 `localization-zh` 的 `messages/IdeBundle.properties` 中文文案（`Presentation Assistant`
//!   标题由壳显示）。**单位文案决策**：zh jar 中 `presentation.assistant.configurable.duration.seconds`
//!   原值为「秒发送保持活动的消息」（明显是 SSH keep-alive 误译）；主会话决定采用语义正确的「秒」，
//!   此处按要求使用「秒」。
//! - 布局对照 `.scratch/idea-ref/settings/presentation-assistant.png`（884×692，页面原点 (272,85)，
//!   页面 596×540，Islands Dark）：所有控件盒坐标见 §3.2（相对页面坐标），27px 行距、主/附加
//!   Label 输入框比同排下拉低 1px、Keymaps 标题 + y=178 细分隔线。
//!
//! 持久化（全部 Application scope，owner = `generic::STORAGE_PREFIX`，raw key + schema 校验）：
//! - `idea.settings.presentation-assistant.show_action_descriptions`（bool，默认 false）
//! - `...popup_size`（枚举字符串 `small|medium|large`，默认 `medium`；未知值读回回退默认）
//! - `...popup_duration_millis`（i64 毫秒，默认 4000；无范围校验；页面按整数秒读写，
//!   读取 `millis / 1000`，写入 `秒 * 1000`；校验文本可解析为 i64 且乘 1000 不溢出）
//! - `...popup_alignment`（枚举字符串 `top_left|top_center|top_right|bottom_left|bottom_center|bottom_right`，
//!   默认 `bottom_center`；未知值读回回退默认）
//! - `...main_keymap_name`（字符串，默认 `$default`；未知键位名读回回退主目录首项，不误写）
//! - `...main_keymap_label`（字符串，默认 `Win/Linux`；空串合法）
//! - `...show_alternative_keymap`（bool，默认 false；只控制附加下拉/Label 启用与运行期附加键位，
//!   取消勾选保留草稿值）
//! - `...alternative_keymap_name`（字符串，默认 `Mac OS X 10.5+`；未知键位名读回回退附加目录首项）
//! - `...alternative_keymap_label`（字符串，默认 `macOS`；空串合法）
//!
//! 交互：下拉展开菜单一次仅一个（页面根部覆盖层先绘制全页遮罩，点击页面其他区域或再次点击控件
//! 会经遮罩关闭；选择后关闭）；Main/Additional 键位选择变化自动回填对应 Label 输入框；Apply 只
//! 返回变化字段，成功后 `mark_saved` 更新 baseline 并闭合菜单（非规范文本如首尾空白/前导零的输入框
//! 文本对齐通过前台任务延后一次 `set_value` 到 baseline 秒字符串；apply 本身在窗口事件回调内，
//! 无法直接取得 `&mut Window`）；`discard`/`reload` 重读设置、重置三个输入框并关闭菜单。
//!
//! 未接线边界（登记而非占位实现）：keyide 当前没有 Presentation Assistant 运行期——没有动作监听
//! 提示弹层/拖拽偏移/悬停快捷设置菜单/Mac 键位通知；`Theme:` 行默认隐藏且不实现（keyide 无
//! `Registry` 服务，按参考默认无此行）；键位下拉只使用与 IDEA Community Windows 可见目录一致的
//! 静态键位目录，不修改真实 `KeymapService` 或键位切换快捷键行为。

use std::cell::RefCell;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("presentation-assistant");
const KEY_SHOW_ACTION_DESCRIPTIONS: &str = "show_action_descriptions";
const KEY_POPUP_SIZE: &str = "popup_size";
const KEY_POPUP_DURATION_MILLIS: &str = "popup_duration_millis";
const KEY_POPUP_ALIGNMENT: &str = "popup_alignment";
const KEY_MAIN_KEYMAP_NAME: &str = "main_keymap_name";
const KEY_MAIN_KEYMAP_LABEL: &str = "main_keymap_label";
const KEY_SHOW_ALTERNATIVE_KEYMAP: &str = "show_alternative_keymap";
const KEY_ALTERNATIVE_KEYMAP_NAME: &str = "alternative_keymap_name";
const KEY_ALTERNATIVE_KEYMAP_LABEL: &str = "alternative_keymap_label";

const DEFAULT_POPUP_SIZE: &str = "medium";
const DEFAULT_POPUP_DURATION_MILLIS: i64 = 4000;
const DEFAULT_POPUP_ALIGNMENT: &str = "bottom_center";
const DEFAULT_MAIN_KEYMAP: &str = "$default";
const DEFAULT_MAIN_LABEL: &str = "Win/Linux";
const DEFAULT_ALTERNATIVE_KEYMAP: &str = "Mac OS X 10.5+";
const DEFAULT_ALTERNATIVE_LABEL: &str = "macOS";

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const MENU_POPUP_SIZE: &str = "popup_size";
const MENU_POSITION: &str = "position";
const MENU_MAIN_KEYMAP: &str = "main_keymap";
const MENU_ALTERNATIVE_KEYMAP: &str = "alternative_keymap";

const DURATION_ERROR: &str = "显示时间需要整数";

const ARROW_ENABLED: u32 = 0x9F_A3_AA;
const ARROW_DISABLED: u32 = 0x51_51_51;

const POPUP_SIZES: [(&str, &str); 3] = [("small", "小"), ("medium", "中"), ("large", "大")];

const POPUP_ALIGNMENTS: [(&str, &str); 6] = [
    ("top_left", "左上"),
    ("top_center", "顶部居中"),
    ("top_right", "右上"),
    ("bottom_left", "左下"),
    ("bottom_center", "底部居中"),
    ("bottom_right", "右下"),
];

/// Windows 下可见的内置键位目录（产品数据/本地化提供品牌键位显示名）。
fn main_keymaps(cx: &App) -> Vec<(String, String)> {
    let alt5 = super::tr(cx, "settings.presentation_assistant.keymap.alt_5").to_string();
    vec![
        ("$default".to_string(), "Windows".to_string()),
        ("Emacs".to_string(), "Emacs".to_string()),
        ("Sublime Text".to_string(), "Sublime Text".to_string()),
        ("Visual Studio".to_string(), "Visual Studio".to_string()),
        ("NetBeans 6.5".to_string(), "NetBeans".to_string()),
        (alt5.clone(), alt5),
    ]
}

/// 附加键位目录：`macOS` 默认替代种类插在首位，随后为上述不含 macOS 的列表。
fn alternative_keymaps(cx: &App) -> Vec<(String, String)> {
    let mut list = vec![("Mac OS X 10.5+".to_string(), "macOS".to_string())];
    list.extend(main_keymaps(cx));
    list
}

/// 8×6 下拉箭头（参考实测墨迹 8×4–6、核心色 `#9FA3AA` 启用 / `#515151` 禁用）。
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0.75 1.25L4 4.5L7.25 1.25" stroke="#000000" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;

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
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(ch.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    out
}

fn parse_duration_seconds(text: &str) -> Option<i64> {
    text.trim().parse::<i64>().ok()
}

fn duration_millis(seconds: i64) -> Option<i64> {
    seconds.checked_mul(1000)
}

fn popup_size_label(value: &str) -> &'static str {
    match value {
        "small" => "小",
        "large" => "大",
        _ => "中",
    }
}

fn popup_alignment_label(value: &str) -> &'static str {
    match value {
        "top_left" => "左上",
        "top_center" => "顶部居中",
        "top_right" => "右上",
        "bottom_left" => "左下",
        "bottom_right" => "右下",
        _ => "底部居中",
    }
}

fn keymap_display(directory: &[(String, String)], name: &str) -> Option<String> {
    directory
        .iter()
        .find(|(id, _)| id == name)
        .map(|(_, display)| display.clone())
}

fn main_keymap_display(cx: &App, name: &str) -> String {
    keymap_display(&main_keymaps(cx), name).unwrap_or_else(|| "Windows".to_string())
}

fn alternative_keymap_display(cx: &App, name: &str) -> String {
    keymap_display(&alternative_keymaps(cx), name).unwrap_or_else(|| "macOS".to_string())
}

fn keymap_default_label(cx: &App, name: &str) -> String {
    match name {
        "$default" => "Win/Linux".to_string(),
        "Mac OS X 10.5+" => "macOS".to_string(),
        _ => keymap_display(&main_keymaps(cx), name).unwrap_or_default(),
    }
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_i64(settings: Option<&SettingsService>, key: &str, default: i64) -> i64 {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_i64())
        .unwrap_or(default)
}

fn load_string(settings: Option<&SettingsService>, key: &str, default: &str) -> String {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_else(|| default.to_string())
}

fn load_choice(
    settings: Option<&SettingsService>,
    key: &str,
    allowed: &[&'static str],
    default: &'static str,
) -> &'static str {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_str().map(str::to_string))
        .and_then(|value| allowed.iter().find(|id| **id == value.as_str()).copied())
        .unwrap_or(default)
}

fn load_keymap(
    settings: Option<&SettingsService>,
    key: &str,
    directory: &[(String, String)],
) -> String {
    let stored = settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_str().map(str::to_string));
    match stored {
        Some(name) if directory.iter().any(|(id, _)| id == &name) => name,
        _ => directory
            .first()
            .map(|(id, _)| id.clone())
            .unwrap_or_default(),
    }
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for key in [KEY_SHOW_ACTION_DESCRIPTIONS, KEY_SHOW_ALTERNATIVE_KEYMAP] {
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
        storage_key(KEY_POPUP_SIZE),
        owner,
        SettingScope::Application,
        Value::String(DEFAULT_POPUP_SIZE.to_string()),
        |value| match value.as_str() {
            Some(size) if POPUP_SIZES.iter().any(|(id, _)| *id == size) => Ok(()),
            Some(size) => Err(format!("无效的弹出窗口大小: {size}")),
            None => Err("弹出窗口大小需要字符串".to_string()),
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_POPUP_DURATION_MILLIS),
        owner,
        SettingScope::Application,
        Value::from(DEFAULT_POPUP_DURATION_MILLIS),
        |value| {
            if value.as_i64().is_some() {
                Ok(())
            } else {
                Err("弹出窗口显示时间需要整数".to_string())
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_POPUP_ALIGNMENT),
        owner,
        SettingScope::Application,
        Value::String(DEFAULT_POPUP_ALIGNMENT.to_string()),
        |value| match value.as_str() {
            Some(alignment) if POPUP_ALIGNMENTS.iter().any(|(id, _)| *id == alignment) => Ok(()),
            Some(alignment) => Err(format!("无效的弹出窗口位置: {alignment}")),
            None => Err("弹出窗口位置需要字符串".to_string()),
        },
    );
    for (key, default) in [
        (KEY_MAIN_KEYMAP_NAME, DEFAULT_MAIN_KEYMAP),
        (KEY_MAIN_KEYMAP_LABEL, DEFAULT_MAIN_LABEL),
        (KEY_ALTERNATIVE_KEYMAP_NAME, DEFAULT_ALTERNATIVE_KEYMAP),
        (KEY_ALTERNATIVE_KEYMAP_LABEL, DEFAULT_ALTERNATIVE_LABEL),
    ] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::String(default.to_string()),
            |value| {
                if value.is_string() {
                    Ok(())
                } else {
                    Err("需要字符串".to_string())
                }
            },
        );
    }
}

fn label_box(
    id: &'static str,
    text: impl Into<SharedString>,
    left: f32,
    top: f32,
    height: f32,
    color: Hsla,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .h(px(height))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(color)
        .whitespace_nowrap()
        .child(text.into())
        .into_any_element()
}

fn combo_box(
    id: &'static str,
    text: impl Into<SharedString>,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = text.into();
    let arrow = if enabled {
        hsla(ARROW_ENABLED)
    } else {
        hsla(ARROW_DISABLED)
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
        .rounded(px(4.))
        .border_1()
        .border_color(if enabled {
            s.input_border
        } else {
            s.menu_border
        })
        .when(enabled, |this| {
            this.bg(s.menu_bg).cursor_pointer().on_click(on_click)
        })
        .when(!enabled, |this| this.bg(Hsla::transparent_black()))
        .child(
            div()
                .pl(px(8.))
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
            div().pr(px(9.)).flex_none().child(
                crate::api::kit::component::Icon::default()
                    .data(CHEVRON_DOWN_SVG)
                    .size(px(8.))
                    .text_color(arrow),
            ),
        )
        .into_any_element()
}

fn menu_item(
    id: String,
    label: impl Into<SharedString>,
    selected: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = label.into();
    div()
        .id(SharedString::from(id))
        .aria_label(label.clone())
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
        .child(label)
        .into_any_element()
}

/// Presentation Assistant 页草稿状态（输入框实体持文本草稿，各字段保留 baseline 用于脏态/只写变化）。
pub(super) struct PresentationAssistantUiState {
    window: AnyWindowHandle,
    duration_input: Entity<InputState>,
    main_label_input: Entity<InputState>,
    alternative_label_input: Entity<InputState>,
    show_action_descriptions: bool,
    baseline_show_action_descriptions: bool,
    popup_size: &'static str,
    baseline_popup_size: &'static str,
    baseline_duration_millis: i64,
    baseline_duration_text: String,
    duration_clean_raw: Rc<RefCell<Option<String>>>,
    popup_alignment: &'static str,
    baseline_popup_alignment: &'static str,
    main_keymap: String,
    baseline_main_keymap: String,
    baseline_main_label: String,
    show_alternative_keymap: bool,
    baseline_show_alternative_keymap: bool,
    alternative_keymap: String,
    baseline_alternative_keymap: String,
    baseline_alternative_label: String,
    open_menu: Option<&'static str>,
}

impl PresentationAssistantUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Self {
        register_schema(settings);
        let window_handle = window.window_handle();
        let show_action_descriptions = load_bool(settings, KEY_SHOW_ACTION_DESCRIPTIONS, false);
        let popup_size = load_choice(
            settings,
            KEY_POPUP_SIZE,
            &["small", "medium", "large"],
            DEFAULT_POPUP_SIZE,
        );
        let duration_millis = load_i64(
            settings,
            KEY_POPUP_DURATION_MILLIS,
            DEFAULT_POPUP_DURATION_MILLIS,
        );
        let duration_text = (duration_millis / 1000).to_string();
        let popup_alignment = load_choice(
            settings,
            KEY_POPUP_ALIGNMENT,
            &[
                "top_left",
                "top_center",
                "top_right",
                "bottom_left",
                "bottom_center",
                "bottom_right",
            ],
            DEFAULT_POPUP_ALIGNMENT,
        );
        let main_keymaps = main_keymaps(cx);
        let alternative_keymaps = alternative_keymaps(cx);
        let main_keymap = load_keymap(settings, KEY_MAIN_KEYMAP_NAME, &main_keymaps);
        let main_label = load_string(settings, KEY_MAIN_KEYMAP_LABEL, DEFAULT_MAIN_LABEL);
        let main_label_baseline = main_label.clone();
        let show_alternative_keymap = load_bool(settings, KEY_SHOW_ALTERNATIVE_KEYMAP, false);
        let alternative_keymap =
            load_keymap(settings, KEY_ALTERNATIVE_KEYMAP_NAME, &alternative_keymaps);
        let alternative_label = load_string(
            settings,
            KEY_ALTERNATIVE_KEYMAP_LABEL,
            DEFAULT_ALTERNATIVE_LABEL,
        );
        let alternative_label_baseline = alternative_label.clone();
        let duration_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(duration_text.clone()))
        });
        let main_label_input =
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(main_label)));
        let alternative_label_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(alternative_label))
        });
        Self {
            window: window_handle,
            duration_input,
            main_label_input,
            alternative_label_input,
            show_action_descriptions,
            baseline_show_action_descriptions: show_action_descriptions,
            popup_size,
            baseline_popup_size: popup_size,
            baseline_duration_millis: duration_millis,
            baseline_duration_text: duration_text,
            duration_clean_raw: Rc::new(RefCell::new(None)),
            popup_alignment,
            baseline_popup_alignment: popup_alignment,
            main_keymap: main_keymap.clone(),
            baseline_main_keymap: main_keymap,
            baseline_main_label: main_label_baseline,
            show_alternative_keymap,
            baseline_show_alternative_keymap: show_alternative_keymap,
            alternative_keymap: alternative_keymap.clone(),
            baseline_alternative_keymap: alternative_keymap,
            baseline_alternative_label: alternative_label_baseline,
            open_menu: None,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![
            self.duration_input.clone(),
            self.main_label_input.clone(),
            self.alternative_label_input.clone(),
        ]
    }

    fn duration_text(&self, cx: &App) -> String {
        self.duration_input.read(cx).value().to_string()
    }

    fn main_label_text(&self, cx: &App) -> String {
        self.main_label_input.read(cx).value().to_string()
    }

    fn alternative_label_text(&self, cx: &App) -> String {
        self.alternative_label_input.read(cx).value().to_string()
    }

    fn duration_is_clean(&self, duration_text: &str) -> bool {
        duration_text == self.baseline_duration_text
            || self.duration_clean_raw.borrow().as_deref() == Some(duration_text)
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        let duration_text = self.duration_text(cx);
        !self.duration_is_clean(&duration_text)
            || self.show_action_descriptions != self.baseline_show_action_descriptions
            || self.popup_size != self.baseline_popup_size
            || self.popup_alignment != self.baseline_popup_alignment
            || self.main_keymap != self.baseline_main_keymap
            || self.main_label_text(cx) != self.baseline_main_label
            || self.show_alternative_keymap != self.baseline_show_alternative_keymap
            || self.alternative_keymap != self.baseline_alternative_keymap
            || self.alternative_label_text(cx) != self.baseline_alternative_label
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        let text = self.duration_text(cx);
        match parse_duration_seconds(&text) {
            Some(seconds) if duration_millis(seconds).is_some() => Ok(()),
            _ => Err(DURATION_ERROR.to_string()),
        }
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.show_action_descriptions != self.baseline_show_action_descriptions {
            updates.push((
                storage_key(KEY_SHOW_ACTION_DESCRIPTIONS),
                SettingScope::Application,
                Value::Bool(self.show_action_descriptions),
            ));
        }
        if self.popup_size != self.baseline_popup_size {
            updates.push((
                storage_key(KEY_POPUP_SIZE),
                SettingScope::Application,
                Value::String(self.popup_size.to_string()),
            ));
        }
        let duration_text = self.duration_text(cx);
        if duration_text != self.baseline_duration_text
            && let Some(seconds) = parse_duration_seconds(&duration_text)
            && let Some(millis) = duration_millis(seconds)
            && millis != self.baseline_duration_millis
        {
            updates.push((
                storage_key(KEY_POPUP_DURATION_MILLIS),
                SettingScope::Application,
                Value::from(millis),
            ));
        }
        if self.popup_alignment != self.baseline_popup_alignment {
            updates.push((
                storage_key(KEY_POPUP_ALIGNMENT),
                SettingScope::Application,
                Value::String(self.popup_alignment.to_string()),
            ));
        }
        if self.main_keymap != self.baseline_main_keymap {
            updates.push((
                storage_key(KEY_MAIN_KEYMAP_NAME),
                SettingScope::Application,
                Value::String(self.main_keymap.clone()),
            ));
        }
        let main_label = self.main_label_text(cx);
        if main_label != self.baseline_main_label {
            updates.push((
                storage_key(KEY_MAIN_KEYMAP_LABEL),
                SettingScope::Application,
                Value::String(main_label),
            ));
        }
        if self.show_alternative_keymap != self.baseline_show_alternative_keymap {
            updates.push((
                storage_key(KEY_SHOW_ALTERNATIVE_KEYMAP),
                SettingScope::Application,
                Value::Bool(self.show_alternative_keymap),
            ));
        }
        if self.alternative_keymap != self.baseline_alternative_keymap {
            updates.push((
                storage_key(KEY_ALTERNATIVE_KEYMAP_NAME),
                SettingScope::Application,
                Value::String(self.alternative_keymap.clone()),
            ));
        }
        let alternative_label = self.alternative_label_text(cx);
        if alternative_label != self.baseline_alternative_label {
            updates.push((
                storage_key(KEY_ALTERNATIVE_KEYMAP_LABEL),
                SettingScope::Application,
                Value::String(alternative_label),
            ));
        }
        updates
    }

    /// 将输入框的非规范文本（首尾空白/前导零）在对齐到 baseline 秒字符串前延后同步一次。
    /// Apply 在窗口事件回调中执行，无法直接拿到 `&mut Window`，故通过前台任务在下一轮
    /// 事件循环调用 `set_value`；若输入值已变化（用户又编辑）则不覆盖。
    fn schedule_duration_sync(&self, canonical: String, expected: String, cx: &App) {
        let input = self.duration_input.clone();
        let handle = self.window;
        let pending = Rc::clone(&self.duration_clean_raw);
        cx.spawn(async move |cx| {
            let _ = cx.update_window(handle, |_, window, cx| {
                if input.read(cx).value().as_ref() == expected {
                    input.update(cx, |input, cx| input.set_value(canonical, window, cx));
                }
                *pending.borrow_mut() = None;
            });
        })
        .detach();
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        let duration_raw = self.duration_text(cx);
        if let Some(seconds) = parse_duration_seconds(&duration_raw)
            && let Some(millis) = duration_millis(seconds)
        {
            self.baseline_duration_millis = millis;
            let canonical = seconds.to_string();
            if duration_raw != canonical {
                *self.duration_clean_raw.borrow_mut() = Some(duration_raw.clone());
                self.schedule_duration_sync(canonical.clone(), duration_raw, cx);
            } else {
                *self.duration_clean_raw.borrow_mut() = None;
            }
            self.baseline_duration_text = canonical;
        }
        self.baseline_show_action_descriptions = self.show_action_descriptions;
        self.baseline_popup_size = self.popup_size;
        self.baseline_popup_alignment = self.popup_alignment;
        self.baseline_main_keymap = self.main_keymap.clone();
        self.baseline_main_label = self.main_label_text(cx);
        self.baseline_show_alternative_keymap = self.show_alternative_keymap;
        self.baseline_alternative_keymap = self.alternative_keymap.clone();
        self.baseline_alternative_label = self.alternative_label_text(cx);
        self.open_menu = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.window = window.window_handle();
        self.show_action_descriptions = load_bool(settings, KEY_SHOW_ACTION_DESCRIPTIONS, false);
        self.baseline_show_action_descriptions = self.show_action_descriptions;
        self.popup_size = load_choice(
            settings,
            KEY_POPUP_SIZE,
            &["small", "medium", "large"],
            DEFAULT_POPUP_SIZE,
        );
        self.baseline_popup_size = self.popup_size;
        let duration_millis = load_i64(
            settings,
            KEY_POPUP_DURATION_MILLIS,
            DEFAULT_POPUP_DURATION_MILLIS,
        );
        let duration_text = (duration_millis / 1000).to_string();
        self.baseline_duration_millis = duration_millis;
        self.baseline_duration_text = duration_text.clone();
        *self.duration_clean_raw.borrow_mut() = None;
        self.popup_alignment = load_choice(
            settings,
            KEY_POPUP_ALIGNMENT,
            &[
                "top_left",
                "top_center",
                "top_right",
                "bottom_left",
                "bottom_center",
                "bottom_right",
            ],
            DEFAULT_POPUP_ALIGNMENT,
        );
        self.baseline_popup_alignment = self.popup_alignment;
        let main_keymaps = main_keymaps(cx);
        let alternative_keymaps = alternative_keymaps(cx);
        self.main_keymap = load_keymap(settings, KEY_MAIN_KEYMAP_NAME, &main_keymaps);
        self.baseline_main_keymap = self.main_keymap.clone();
        let main_label = load_string(settings, KEY_MAIN_KEYMAP_LABEL, DEFAULT_MAIN_LABEL);
        self.baseline_main_label = main_label.clone();
        self.show_alternative_keymap = load_bool(settings, KEY_SHOW_ALTERNATIVE_KEYMAP, false);
        self.baseline_show_alternative_keymap = self.show_alternative_keymap;
        self.alternative_keymap =
            load_keymap(settings, KEY_ALTERNATIVE_KEYMAP_NAME, &alternative_keymaps);
        self.baseline_alternative_keymap = self.alternative_keymap.clone();
        let alternative_label = load_string(
            settings,
            KEY_ALTERNATIVE_KEYMAP_LABEL,
            DEFAULT_ALTERNATIVE_LABEL,
        );
        self.baseline_alternative_label = alternative_label.clone();
        self.open_menu = None;
        self.duration_input.update(cx, |input, cx| {
            input.set_value(duration_text, window, cx);
        });
        self.main_label_input.update(cx, |input, cx| {
            input.set_value(main_label, window, cx);
        });
        self.alternative_label_input.update(cx, |input, cx| {
            input.set_value(alternative_label, window, cx);
        });
    }
}

pub(super) fn watch_inputs(
    state: &PresentationAssistantUiState,
    cx: &mut Context<SettingsPagesHost>,
) -> Vec<Subscription> {
    state
        .input_entities()
        .into_iter()
        .map(|input| {
            cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        })
        .collect()
}

impl SettingsPagesHost {
    pub(super) fn presentation_assistant_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> PresentationAssistantUiState {
        PresentationAssistantUiState::new(settings, window, cx)
    }

    fn presentation_assistant_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn presentation_assistant_discard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self.presentation_assistant_settings();
        self.presentation_assistant_ui
            .reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn presentation_assistant_updates(
        &self,
        cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        self.presentation_assistant_ui.build_updates(cx)
    }

    pub(super) fn presentation_assistant_mark_saved(&mut self, cx: &App) {
        self.presentation_assistant_ui.mark_saved(cx);
    }

    pub(super) fn presentation_assistant_dirty(&self, cx: &App) -> bool {
        self.presentation_assistant_ui.is_dirty(cx)
    }

    pub(super) fn presentation_assistant_validate(&self, cx: &App) -> Result<(), String> {
        self.presentation_assistant_ui.validate(cx)
    }

    pub fn presentation_assistant_is_dirty(&self, cx: &App) -> bool {
        self.presentation_assistant_ui.is_dirty(cx)
    }

    pub fn presentation_assistant_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "duration" => Some(self.presentation_assistant_ui.duration_input.clone()),
            "main_label" => Some(self.presentation_assistant_ui.main_label_input.clone()),
            "alternative_label" => Some(
                self.presentation_assistant_ui
                    .alternative_label_input
                    .clone(),
            ),
            _ => None,
        }
    }

    pub fn presentation_assistant_value(&self, field: &str) -> Option<String> {
        let state = &self.presentation_assistant_ui;
        match field {
            "popup_size" => Some(state.popup_size.to_string()),
            "popup_alignment" => Some(state.popup_alignment.to_string()),
            "main_keymap" => Some(state.main_keymap.clone()),
            "alternative_keymap" => Some(state.alternative_keymap.clone()),
            "show_action_descriptions" => Some(state.show_action_descriptions.to_string()),
            "show_alternative_keymap" => Some(state.show_alternative_keymap.to_string()),
            "open_menu" => state.open_menu.map(str::to_string),
            _ => None,
        }
    }

    pub fn presentation_assistant_menu_open(&self) -> Option<String> {
        self.presentation_assistant_ui.open_menu.map(str::to_string)
    }

    fn presentation_assistant_toggle_show_descriptions(&mut self, cx: &mut Context<Self>) {
        self.presentation_assistant_ui.show_action_descriptions =
            !self.presentation_assistant_ui.show_action_descriptions;
        cx.notify();
    }

    fn presentation_assistant_toggle_additional(&mut self, cx: &mut Context<Self>) {
        let next = !self.presentation_assistant_ui.show_alternative_keymap;
        self.presentation_assistant_ui.show_alternative_keymap = next;
        if !next && self.presentation_assistant_ui.open_menu == Some(MENU_ALTERNATIVE_KEYMAP) {
            self.presentation_assistant_ui.open_menu = None;
        }
        cx.notify();
    }

    fn presentation_assistant_toggle_menu(&mut self, menu: &'static str, cx: &mut Context<Self>) {
        if menu == MENU_ALTERNATIVE_KEYMAP
            && !self.presentation_assistant_ui.show_alternative_keymap
        {
            self.presentation_assistant_ui.open_menu = None;
            cx.notify();
            return;
        }
        self.presentation_assistant_ui.open_menu =
            if self.presentation_assistant_ui.open_menu == Some(menu) {
                None
            } else {
                Some(menu)
            };
        cx.notify();
    }

    fn presentation_assistant_close_menu(&mut self, cx: &mut Context<Self>) {
        if self.presentation_assistant_ui.open_menu.is_some() {
            self.presentation_assistant_ui.open_menu = None;
            cx.notify();
        }
    }

    fn presentation_assistant_pick_popup_size(
        &mut self,
        value: &'static str,
        cx: &mut Context<Self>,
    ) {
        if POPUP_SIZES.iter().any(|(id, _)| *id == value) {
            self.presentation_assistant_ui.popup_size = value;
        }
        self.presentation_assistant_ui.open_menu = None;
        cx.notify();
    }

    fn presentation_assistant_pick_alignment(
        &mut self,
        value: &'static str,
        cx: &mut Context<Self>,
    ) {
        if POPUP_ALIGNMENTS.iter().any(|(id, _)| *id == value) {
            self.presentation_assistant_ui.popup_alignment = value;
        }
        self.presentation_assistant_ui.open_menu = None;
        cx.notify();
    }

    fn presentation_assistant_pick_main_keymap(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if main_keymaps(cx).iter().any(|(id, _)| id == &name) {
            let changed = self.presentation_assistant_ui.main_keymap != name;
            self.presentation_assistant_ui.main_keymap = name.clone();
            if changed {
                let label = keymap_default_label(cx, &name);
                let input = self.presentation_assistant_ui.main_label_input.clone();
                input.update(cx, |input, cx| input.set_value(label, window, cx));
            }
        }
        self.presentation_assistant_ui.open_menu = None;
        cx.notify();
    }

    fn presentation_assistant_pick_alternative_keymap(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.presentation_assistant_ui.show_alternative_keymap
            && alternative_keymaps(cx).iter().any(|(id, _)| id == &name)
        {
            let changed = self.presentation_assistant_ui.alternative_keymap != name;
            self.presentation_assistant_ui.alternative_keymap = name.clone();
            if changed {
                let label = keymap_default_label(cx, &name);
                let input = self
                    .presentation_assistant_ui
                    .alternative_label_input
                    .clone();
                input.update(cx, |input, cx| input.set_value(label, window, cx));
            }
        }
        self.presentation_assistant_ui.open_menu = None;
        cx.notify();
    }

    pub(super) fn presentation_assistant_page(
        &self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.presentation_assistant_ui;
        let show_action_descriptions = state.show_action_descriptions;
        let popup_size = state.popup_size;
        let popup_alignment = state.popup_alignment;
        let main_keymap = state.main_keymap.clone();
        let show_alternative_keymap = state.show_alternative_keymap;
        let alternative_keymap = state.alternative_keymap.clone();
        let open_menu =
            if state.open_menu == Some(MENU_ALTERNATIVE_KEYMAP) && !show_alternative_keymap {
                None
            } else {
                state.open_menu
            };
        let alternative_label_text = state.alternative_label_input.read(cx).value().to_string();

        // ---------- 顶部总开关 ----------
        let toggle_row = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(controls::checkbox_box(
                    "settings-presentation-assistant-toggle",
                    show_action_descriptions,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.presentation_assistant_toggle_show_descriptions(cx)
                        });
                    },
                ))
                .child(
                    div()
                        .id("settings-presentation-assistant-toggle-label")
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child("在弹出窗口中显示操作名称和快捷方式"),
                )
        };

        // ---------- 缩进 24px 的四行（Popup size / Display for / Position / Keymaps） ----------
        let popup_size_label_el = label_box(
            "settings-presentation-assistant-popup-size-label",
            "弹出窗口大小:",
            24.,
            29.,
            28.,
            s.text,
        );
        let popup_size_combo = {
            let weak = cx.weak_entity();
            combo_box(
                "settings-presentation-assistant-popup-size",
                popup_size_label(popup_size),
                94.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.presentation_assistant_toggle_menu(MENU_POPUP_SIZE, cx)
                    });
                },
            )
        };

        let duration_row = {
            let input = Input::new(&state.duration_input)
                .aria_label("显示时间")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let input = crate::api::kit::Styled::h(input, px(28.));
            div()
                .id("settings-presentation-assistant-duration")
                .test_support()
                .absolute()
                .left(px(116.))
                .top(px(69.))
                .w(px(66.))
                .h(px(28.))
                .child(input)
        };

        let duration_label = label_box(
            "settings-presentation-assistant-duration-label",
            "显示:",
            24.,
            69.,
            28.,
            s.text,
        );
        let seconds_label = label_box(
            "settings-presentation-assistant-seconds",
            "秒",
            189.,
            69.,
            28.,
            s.text,
        );

        let position_label = label_box(
            "settings-presentation-assistant-position-label",
            "位置:",
            24.,
            109.,
            28.,
            s.text,
        );
        let position_combo = {
            let weak = cx.weak_entity();
            combo_box(
                "settings-presentation-assistant-position",
                popup_alignment_label(popup_alignment),
                131.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.presentation_assistant_toggle_menu(MENU_POSITION, cx)
                    });
                },
            )
        };

        // ---------- Keymaps 分组：标题（x=24 墨迹 x25）+ 细线 y=178 x=83..595 ----------
        let keymaps_header = label_box(
            "settings-presentation-assistant-keymaps-header",
            "按键映射",
            24.,
            170.,
            16.,
            s.text,
        );
        let keymaps_line = div()
            .id("settings-presentation-assistant-keymaps-line")
            .test_support()
            .absolute()
            .left(px(83.))
            .top(px(178.))
            .w(px(513.))
            .h(px(1.))
            .bg(s.menu_border);

        // ---------- 主键位行：Main 下拉 + Label 输入框（比同排下拉低 1px） ----------
        let main_keymap_combo = {
            let weak = cx.weak_entity();
            combo_box(
                "settings-presentation-assistant-main-keymap",
                main_keymap_display(cx, &main_keymap),
                121.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.presentation_assistant_toggle_menu(MENU_MAIN_KEYMAP, cx)
                    });
                },
            )
        };
        let main_keymap_label_caption = label_box(
            "settings-presentation-assistant-main-label-caption",
            "主:",
            48.,
            198.,
            28.,
            s.text,
        );
        let main_label_caption = label_box(
            "settings-presentation-assistant-main-label-text",
            "标签:",
            222.,
            198.,
            28.,
            s.text,
        );
        let main_label_input = {
            let input = Input::new(&state.main_label_input)
                .aria_label("主键位标签")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let input = crate::api::kit::Styled::h(input, px(28.));
            div()
                .id("settings-presentation-assistant-main-label")
                .test_support()
                .absolute()
                .left(px(263.))
                .top(px(199.))
                .w(px(198.))
                .h(px(28.))
                .child(input)
        };

        // ---------- 附加键位行：复选框 + 下拉 + Label 输入框（受复选框启用/禁用） ----------
        let additional_row = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(48.))
                .top(px(245.))
                .h(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(controls::checkbox_box(
                    "settings-presentation-assistant-additional",
                    show_alternative_keymap,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.presentation_assistant_toggle_additional(cx)
                        });
                    },
                ))
                .child(
                    div()
                        .id("settings-presentation-assistant-additional-label")
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child("其他:"),
                )
        };
        let alternative_keymap_combo = {
            let weak = cx.weak_entity();
            combo_box(
                "settings-presentation-assistant-alternative-keymap",
                alternative_keymap_display(cx, &alternative_keymap),
                121.,
                show_alternative_keymap,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.presentation_assistant_toggle_menu(MENU_ALTERNATIVE_KEYMAP, cx)
                    });
                },
            )
        };
        let alternative_label_caption = label_box(
            "settings-presentation-assistant-alternative-label-caption",
            "标签:",
            276.,
            239.,
            28.,
            if show_alternative_keymap {
                s.text
            } else {
                s.text_disabled
            },
        );
        let alternative_label_field: AnyElement = if show_alternative_keymap {
            let input = Input::new(&state.alternative_label_input)
                .aria_label("附加键位标签")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            crate::api::kit::Styled::h(input, px(28.)).into_any_element()
        } else {
            // 禁用态按实测 #33353B 边框 / #4C4F56 文字绘制（Input::disabled 会再叠 0.5 透明度），
            // 盒子与草稿值（InputState 文本）保持不变。
            div()
                .w_full()
                .h(px(28.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.input_bg)
                .px(px(8.))
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text_disabled)
                .whitespace_nowrap()
                .child(alternative_label_text)
                .into_any_element()
        };
        let alternative_label_input = div()
            .id("settings-presentation-assistant-alternative-label")
            .test_support()
            .absolute()
            .left(px(317.))
            .top(px(240.))
            .w(px(198.))
            .h(px(28.))
            .child(alternative_label_field);

        // ---------- 下拉菜单覆盖层（页面根部最后绘制；先遮罩后菜单） ----------
        let mut overlays: Vec<AnyElement> = Vec::new();
        if open_menu.is_some() {
            let weak = cx.weak_entity();
            overlays.push(
                div()
                    .id("settings-presentation-assistant-menu-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .occlude()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ =
                            weak.update(cx, |this, cx| this.presentation_assistant_close_menu(cx));
                    })
                    .into_any_element(),
            );
        }
        if open_menu == Some(MENU_POPUP_SIZE) {
            let mut menu = div()
                .id("settings-presentation-assistant-popup-size-menu")
                .test_support()
                .absolute()
                .left(px(116.))
                .top(px(58.))
                .w(px(94.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (value, label) in POPUP_SIZES {
                let selected = value == popup_size;
                let weak = cx.weak_entity();
                menu = menu.child(menu_item(
                    format!("settings-presentation-assistant-popup-size-option-{value}"),
                    label,
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.presentation_assistant_pick_popup_size(value, cx)
                        });
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        } else if open_menu == Some(MENU_POSITION) {
            let mut menu = div()
                .id("settings-presentation-assistant-position-menu")
                .test_support()
                .absolute()
                .left(px(116.))
                .top(px(138.))
                .w(px(131.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (value, label) in POPUP_ALIGNMENTS {
                let selected = value == popup_alignment;
                let weak = cx.weak_entity();
                menu = menu.child(menu_item(
                    format!(
                        "settings-presentation-assistant-position-option-{}",
                        value.replace('_', "-")
                    ),
                    label,
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.presentation_assistant_pick_alignment(value, cx)
                        });
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        } else if open_menu == Some(MENU_MAIN_KEYMAP) {
            let mut menu = div()
                .id("settings-presentation-assistant-main-keymap-menu")
                .test_support()
                .absolute()
                .left(px(86.))
                .top(px(227.))
                .w(px(121.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (name, display) in main_keymaps(cx) {
                let selected = name == main_keymap;
                let weak = cx.weak_entity();
                let name_owned = name.clone();
                menu = menu.child(menu_item(
                    format!(
                        "settings-presentation-assistant-main-keymap-option-{}",
                        slug(&name)
                    ),
                    display,
                    selected,
                    s,
                    move |_: &ClickEvent, window, cx| {
                        let name = name_owned.clone();
                        let _ = weak.update(cx, |this, cx| {
                            this.presentation_assistant_pick_main_keymap(name, window, cx);
                        });
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        } else if open_menu == Some(MENU_ALTERNATIVE_KEYMAP) && show_alternative_keymap {
            let mut menu = div()
                .id("settings-presentation-assistant-alternative-keymap-menu")
                .test_support()
                .absolute()
                .left(px(140.))
                .top(px(268.))
                .w(px(121.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (name, display) in alternative_keymaps(cx) {
                let selected = name == alternative_keymap;
                let weak = cx.weak_entity();
                let name_owned = name.clone();
                menu = menu.child(menu_item(
                    format!(
                        "settings-presentation-assistant-alternative-keymap-option-{}",
                        slug(&name)
                    ),
                    display,
                    selected,
                    s,
                    move |_: &ClickEvent, window, cx| {
                        let name = name_owned.clone();
                        let _ = weak.update(cx, |this, cx| {
                            this.presentation_assistant_pick_alternative_keymap(name, window, cx);
                        });
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        }

        let mut page = div()
            .id("settings-presentation-assistant-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(toggle_row)
            .child(popup_size_label_el)
            .child(
                div()
                    .absolute()
                    .left(px(116.))
                    .top(px(29.))
                    .child(popup_size_combo),
            )
            .child(duration_label)
            .child(duration_row)
            .child(seconds_label)
            .child(position_label)
            .child(
                div()
                    .absolute()
                    .left(px(116.))
                    .top(px(109.))
                    .child(position_combo),
            )
            .child(keymaps_header)
            .child(keymaps_line)
            .child(main_keymap_label_caption)
            .child(
                div()
                    .absolute()
                    .left(px(86.))
                    .top(px(198.))
                    .child(main_keymap_combo),
            )
            .child(main_label_caption)
            .child(main_label_input)
            .child(additional_row)
            .child(
                div()
                    .absolute()
                    .left(px(140.))
                    .top(px(239.))
                    .child(alternative_keymap_combo),
            )
            .child(alternative_label_caption)
            .child(alternative_label_input);
        for overlay in overlays {
            page = page.child(overlay);
        }
        page.into_any_element()
    }
}
