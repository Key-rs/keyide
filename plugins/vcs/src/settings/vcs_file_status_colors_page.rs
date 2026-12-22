//! 设置窗口「文件状态颜色 / File Status Colors」页（`vcs.file-status-colors`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`FileStatusColorsConfigurable.kt`、
//! `FileStatusColorsTableModel.java`、`FileStatusColorsTable.java`、`FileStatusColorDescriptor.java`、
//! `FileStatusFactory.java`、`FileStatusImpl.java`、`ColorPanel.java` 与
//! `.scratch/specs/vcs-file-status-colors.md`；几何对照本机实时补采真实参考帧
//! `.scratch/idea-ref/settings/vcs.file-status-colors.png`（884×692，Islands Dark，初始无选中态；
//! 表格边框 x244..495 / y85..597，行高 22，底部 `* Customized`；归一化页面原点 (272,85)）。
//!
//! keyide 平台真实文件状态为 6 项（`keyide_platform::vcs::FileStatus`），本页按真实 6 状态
//! 构造表格（按本地化名称排序），不硬编码 IDEA 的 20 个状态；默认色来自当前 IDE 主题
//! `active.vcs`。页面主体走声明式 `FormPageSpec` + `FormPageHooks`（Custom 表格/右侧色块面板/
//! hex 颜色弹层接入统一 dirty/updates/mark_saved/reset）。
//!
//! 持久化：Application 作用域 raw key `idea.settings.vcs.file-status-colors.colors`（默认 `{}`），
//! JSON 对象：缺省键 = 跟随主题默认；`null` = 显式取消颜色；`#RRGGBB` = 自定义覆盖（大写归一化）；
//! schema 拒绝非对象/非 null 非 6 位 hex 字符串。运行时主题消费端覆盖未接线（仅持久化与页面渲染）。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::{UiColor, current_ide_theme};
use keyide_ui::api::kit::component::input::{InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, div, px,
};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{FormPageHooks, FormPageModule, FormPageSpec, FormRow};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets::{self, DialogButtonSpec};
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.file-status-colors";
const PREFIX: &str = "idea.settings.vcs.file-status-colors";
const KEY_COLORS: &str = "colors";
const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const TABLE_W: f32 = 252.;
const TABLE_H: f32 = 513.;
const ROW_H: f32 = 22.;
const TABLE_INNER_W: f32 = 250.;

const STATUS_ROWS: [(&str, &str); 6] = [
    ("modified", "已修改"),
    ("deleted", "已删除"),
    ("conflicted", "已合并，但存在冲突"),
    ("added", "已添加"),
    ("renamed", "已重命名"),
    ("untracked", "未知"),
];
const FALLBACK_DEFAULTS: [&str; 6] = [
    "#70AEFF", "#6F737A", "#DE6A66", "#73BD79", "#70AEFF", "#E88F89",
];

const DIALOG_W: f32 = 420.;
const DIALOG_H: f32 = 190.;
const DIALOG_X: f32 = 88.;
const DIALOG_Y: f32 = 175.;
const HEX_ERROR: &str = "请输入有效的十六进制颜色（例如 #3574F0）。";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-file-status-colors-{suffix}")
}

fn key_of(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn is_valid_hex(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

fn normalize_hex(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let with_hash = if trimmed.starts_with('#') {
        trimmed.to_string()
    } else {
        format!("#{trimmed}")
    };
    is_valid_hex(&with_hash).then(|| with_hash.to_ascii_uppercase())
}

fn validate_colors(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("文件状态颜色必须为对象".to_string());
    };
    for (key, item) in object {
        if item.is_null() {
            continue;
        }
        let Some(text) = item.as_str() else {
            return Err(format!("状态 {key} 的颜色必须为字符串或 null"));
        };
        if !is_valid_hex(text) {
            return Err(format!("状态 {key} 的颜色必须为 #RRGGBB"));
        }
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX).value(
        KEY_COLORS,
        SettingScope::Application,
        Value::Object(Map::new()),
        validate_colors,
    )
}

fn parse_hex(hex: &str) -> Option<Hsla> {
    let value = normalize_hex(hex)?;
    let digits = &value[1..];
    let r = u8::from_str_radix(&digits[0..2], 16).ok()?;
    let g = u8::from_str_radix(&digits[2..4], 16).ok()?;
    let b = u8::from_str_radix(&digits[4..6], 16).ok()?;
    Some(Hsla::from(Rgba {
        r: f32::from(r) / 255.,
        g: f32::from(g) / 255.,
        b: f32::from(b) / 255.,
        a: 1.,
    }))
}

fn contrast_text(color: Hsla) -> Hsla {
    let rgba = Rgba::from(color);
    let r = (rgba.r * 255.).round();
    let g = (rgba.g * 255.).round();
    let b = (rgba.b * 255.).round();
    let gray = 0.212656 * r + 0.715158 * g + 0.072186 * b;
    let delta: f32 = if gray < 0x20 as f32 {
        0x60 as f32
    } else if gray < 0x50 as f32 {
        0x40 as f32
    } else if gray < 0x80 as f32 {
        0x20 as f32
    } else if gray < 0xB0 as f32 {
        -(0x20 as f32)
    } else if gray < 0xE0 as f32 {
        -(0x40 as f32)
    } else {
        -(0x60 as f32)
    };
    let foreground = (gray + delta + delta).clamp(0., 255.) as u8;
    let channel = f32::from(foreground) / 255.;
    Hsla::from(Rgba {
        r: channel,
        g: channel,
        b: channel,
        a: 1.,
    })
}

fn theme_defaults(cx: &App) -> Vec<String> {
    let Some(theme) = current_ide_theme(cx) else {
        return FALLBACK_DEFAULTS
            .iter()
            .map(|value| (*value).to_string())
            .collect();
    };
    let vcs = &theme.active.vcs;
    [
        vcs.modified,
        vcs.deleted,
        vcs.conflicted,
        vcs.added,
        vcs.renamed,
        vcs.untracked,
    ]
    .into_iter()
    .map(|color| UiColor::from_hsla(color).to_hex().to_ascii_uppercase())
    .collect()
}

fn load_saved_colors(
    settings: Option<&SettingsService>,
    defaults: &[String],
) -> BTreeMap<String, Value> {
    let raw = settings
        .and_then(|service| service.get_raw(&key_of(KEY_COLORS)).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    let mut saved = BTreeMap::new();
    for (index, (id, _)) in STATUS_ROWS.iter().enumerate() {
        let Some(value) = raw.get(*id) else {
            continue;
        };
        if value.is_null() {
            saved.insert((*id).to_string(), Value::Null);
        } else if let Some(text) = value.as_str()
            && let Some(hex) = normalize_hex(text)
            && hex != defaults.get(index).map(String::as_str).unwrap_or("")
        {
            saved.insert((*id).to_string(), Value::String(hex));
        }
    }
    saved
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ColorDraft {
    Default,
    None,
    Hex(String),
}

impl ColorDraft {
    fn from_saved(value: Option<&Value>) -> Self {
        match value {
            Some(Value::Null) => Self::None,
            Some(Value::String(text)) => {
                normalize_hex(text).map(Self::Hex).unwrap_or(Self::Default)
            }
            _ => Self::Default,
        }
    }

    fn effective(&self, default_hex: &str) -> Option<String> {
        match self {
            Self::Default => Some(default_hex.to_string()),
            Self::None => None,
            Self::Hex(hex) => Some(hex.clone()),
        }
    }

    fn is_modified(&self, default_hex: &str) -> bool {
        match self.effective(default_hex) {
            Some(hex) => !hex.eq_ignore_ascii_case(default_hex),
            None => true,
        }
    }

    fn map_value(&self, default_hex: &str) -> Option<Value> {
        if !self.is_modified(default_hex) {
            return None;
        }
        match self {
            Self::Default => None,
            Self::None => Some(Value::Null),
            Self::Hex(hex) => Some(Value::String(hex.to_ascii_uppercase())),
        }
    }
}

#[derive(Clone)]
struct ColorDialogState {
    text: String,
    error: Option<String>,
}

struct StatusColorsState {
    defaults: Vec<String>,
    drafts: Vec<ColorDraft>,
    saved: BTreeMap<String, Value>,
    selected: Option<usize>,
    dialog: Option<ColorDialogState>,
}

impl StatusColorsState {
    fn current_map(&self) -> BTreeMap<String, Value> {
        let mut map = BTreeMap::new();
        for (index, (id, _)) in STATUS_ROWS.iter().enumerate() {
            let default_hex = self.defaults.get(index).map(String::as_str).unwrap_or("");
            if let Some(value) = self
                .drafts
                .get(index)
                .and_then(|draft| draft.map_value(default_hex))
            {
                map.insert((*id).to_string(), value);
            }
        }
        map
    }
}

fn build_spec(
    state: Rc<RefCell<StatusColorsState>>,
    hex_input: Entity<InputState>,
    settings: Option<SettingsService>,
    weak: keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    subscription: Subscription,
) -> FormPageSpec {
    let hook_dirty = Rc::clone(&state);
    let hook_updates = Rc::clone(&state);
    let hook_saved = Rc::clone(&state);
    let hook_reset = Rc::clone(&state);
    let hook_validate = Rc::clone(&state);
    let settings_for_reset = settings.clone();
    let hooks = FormPageHooks {
        dirty: Some(Rc::new(move || {
            let state = hook_dirty.borrow();
            state.current_map() != state.saved
        })),
        validate: Some(Rc::new(move || {
            let state = hook_validate.borrow();
            let value = Value::Object(state.current_map().into_iter().collect());
            validate_colors(&value)
        })),
        updates: Some(Rc::new(move || {
            let state = hook_updates.borrow();
            let map = state.current_map();
            if map == state.saved {
                Vec::new()
            } else {
                vec![(
                    key_of(KEY_COLORS),
                    SettingScope::Application,
                    Value::Object(map.into_iter().collect()),
                )]
            }
        })),
        mark_saved: Some(Rc::new(move || {
            let mut state = hook_saved.borrow_mut();
            state.saved = state.current_map();
            state.dialog = None;
        })),
        reset: Some(Rc::new(move || {
            let mut state = hook_reset.borrow_mut();
            let defaults = state.defaults.clone();
            let saved = load_saved_colors(settings_for_reset.as_ref(), &defaults);
            state.drafts = STATUS_ROWS
                .iter()
                .map(|(id, _)| ColorDraft::from_saved(saved.get(*id)))
                .collect();
            state.saved = saved;
            state.selected = None;
            state.dialog = None;
        })),
        extra_text: None,
    };
    let page_state = Rc::clone(&state);
    let page_input = hex_input.clone();
    let page_weak = weak.clone();
    let dialog_state_rc = Rc::clone(&state);
    let dialog_input = hex_input.clone();
    let dialog_weak = weak;
    let mut spec = FormPageSpec::new(PAGE_ID, PREFIX, PAGE_WIDTH, PAGE_HEIGHT)
        .with_keys(keys())
        .extra_input("color_hex", hex_input)
        .extra_subscription(subscription)
        .with_hooks(hooks)
        .row(FormRow::custom(
            "content",
            0.,
            0.,
            PAGE_WIDTH,
            PAGE_HEIGHT,
            move |_view, s, cx| render_page(&page_state, &page_input, &page_weak, s, cx),
        ));
    spec = spec.row(
        FormRow::custom(
            "dialog-region",
            0.,
            0.,
            PAGE_WIDTH,
            PAGE_HEIGHT,
            move |_view, s, cx| {
                render_color_dialog(&dialog_state_rc, &dialog_input, &dialog_weak, s, cx)
            },
        )
        .visible_when({
            let state = Rc::clone(&state);
            move || state.borrow().dialog.is_some()
        }),
    );
    spec
}

fn render_page(
    state: &Rc<RefCell<StatusColorsState>>,
    hex_input: &Entity<InputState>,
    weak: &keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    s: &keyide_ui::api::design::Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let (defaults, drafts, selected) = {
        let st = state.borrow();
        (st.defaults.clone(), st.drafts.clone(), st.selected)
    };

    let mut children: Vec<AnyElement> = Vec::new();
    children.push(widgets::table_box(
        elem("table"),
        0.,
        0.,
        TABLE_W,
        TABLE_H,
        s,
        Vec::new(),
    ));
    for (index, (id, name)) in STATUS_ROWS.iter().enumerate() {
        let is_selected = selected == Some(index);
        let default_hex = defaults.get(index).map(String::as_str).unwrap_or("");
        let modified = drafts
            .get(index)
            .is_some_and(|draft| draft.is_modified(default_hex));
        let color = drafts
            .get(index)
            .and_then(|draft| draft.effective(default_hex))
            .and_then(|hex| parse_hex(&hex));
        let row_state = Rc::clone(state);
        let row_weak = weak.clone();
        let marker = if modified { "*" } else { "" };
        let marker_color = if is_selected {
            s.text
        } else {
            widgets::hsla(0x75_76_73)
        };
        let name_color = if is_selected {
            s.text
        } else {
            color.unwrap_or(s.text)
        };
        let row = div()
            .id(SharedString::from(elem(&format!("row-{id}"))))
            .test_support()
            .aria_label((*name).to_string())
            .absolute()
            .left(px(1.))
            .top(px(1. + ROW_H * index as f32))
            .w(px(TABLE_INNER_W))
            .h(px(ROW_H))
            .occlude()
            .cursor_pointer()
            .when(is_selected, |this| this.bg(s.row_selected_bg))
            .when(!is_selected, |this| {
                this.hover(|style| style.bg(s.row_hover_bg))
            })
            .on_click(move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                row_state.borrow_mut().selected = Some(index);
                let _ = row_weak.update(cx, |_, cx| cx.notify());
            })
            .child(widgets::label_box(
                elem(&format!("row-{id}-marker")),
                marker,
                6.,
                3.,
                10.,
                16.,
                s,
                marker_color,
                13.,
            ))
            .child(widgets::label_box(
                elem(&format!("row-{id}-name")),
                *name,
                17.,
                3.,
                226.,
                16.,
                s,
                name_color,
                13.,
            ));
        children.push(row.into_any_element());
    }
    children.push(widgets::label_box(
        elem("customized"),
        "* 自定义",
        0.,
        525.,
        140.,
        15.,
        s,
        s.text_secondary,
        12.,
    ));

    if let Some(index) = selected {
        let default_hex = defaults.get(index).map(String::as_str).unwrap_or("");
        let draft = drafts.get(index).cloned().unwrap_or(ColorDraft::Default);
        let effective_hex = draft.effective(default_hex);
        let modified = draft.is_modified(default_hex);
        let color = effective_hex.as_deref().and_then(parse_hex);
        let use_color = effective_hex.is_some();
        let toggle_state = Rc::clone(state);
        let toggle_weak = weak.clone();
        children.push(widgets::checkbox_row(
            elem("use"),
            "文件状态颜色:",
            268.,
            6.,
            use_color,
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                {
                    let mut st = toggle_state.borrow_mut();
                    let current = st.drafts.get(index).cloned().unwrap_or(ColorDraft::Default);
                    let next = if current
                        .effective(st.defaults.get(index).map(String::as_str).unwrap_or(""))
                        .is_some()
                    {
                        ColorDraft::None
                    } else {
                        ColorDraft::Default
                    };
                    if let Some(slot) = st.drafts.get_mut(index) {
                        *slot = next;
                    }
                }
                let _ = toggle_weak.update(cx, |_, cx| cx.notify());
            },
        ));

        let display_hex = effective_hex
            .as_deref()
            .and_then(normalize_hex)
            .map(|hex| hex[1..].to_string())
            .unwrap_or_default();
        let (bg, fg) = match color {
            Some(color) => (color, contrast_text(color)),
            None => (s.content_bg, s.text_disabled),
        };
        let open_state = Rc::clone(state);
        let open_weak = weak.clone();
        let open_input = hex_input.clone();
        let open_text = effective_hex
            .clone()
            .or_else(|| Some(default_hex.to_string()))
            .unwrap_or_else(|| "#000000".to_string());
        let mut panel = div()
            .id(SharedString::from(elem("color")))
            .test_support()
            .aria_label(display_hex.clone())
            .absolute()
            .left(px(390.))
            .top(px(2.))
            .w(px(90.))
            .h(px(28.))
            .rounded(px(4.))
            .border_1()
            .border_color(s.input_border)
            .bg(bg)
            .flex()
            .items_center()
            .pl(px(8.))
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(fg)
            .whitespace_nowrap()
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                {
                    let mut st = open_state.borrow_mut();
                    st.dialog = Some(ColorDialogState {
                        text: open_text.clone(),
                        error: None,
                    });
                }
                open_input.update(cx, |input, cx| {
                    input.set_value(SharedString::from(open_text.clone()), window, cx);
                });
                let _ = open_weak.update(cx, |_, cx| cx.notify());
            });
        panel = panel.child(display_hex);
        children.push(panel.into_any_element());

        let restore_state = Rc::clone(state);
        let restore_weak = weak.clone();
        children.push(widgets::outline_button_at(
            elem("restore"),
            "还原为默认值",
            268.,
            42.,
            132.,
            modified,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                {
                    let mut st = restore_state.borrow_mut();
                    if let Some(slot) = st.drafts.get_mut(index) {
                        *slot = ColorDraft::Default;
                    }
                }
                let _ = restore_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    let _ = cx;
    div()
        .relative()
        .w(px(PAGE_WIDTH))
        .h(px(PAGE_HEIGHT))
        .children(children)
        .into_any_element()
}

fn render_color_dialog(
    state: &Rc<RefCell<StatusColorsState>>,
    hex_input: &Entity<InputState>,
    weak: &keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    s: &keyide_ui::api::design::Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let input_text = hex_input.read(cx).value().to_string();
    {
        let mut st = state.borrow_mut();
        if let Some(dialog) = st.dialog.as_mut()
            && dialog.text != input_text
        {
            dialog.text = input_text;
            dialog.error = None;
        }
    }
    let dialog = state.borrow().dialog.clone();
    let Some(dialog) = dialog else {
        return div().into_any_element();
    };
    let mut children: Vec<AnyElement> = Vec::new();
    children.push(widgets::label_box(
        elem("hex-label"),
        "十六进制颜色(&H):",
        16.,
        54.,
        140.,
        16.,
        s,
        s.text,
        13.,
    ));
    children.push(widgets::input_box(
        elem("hex-input"),
        hex_input,
        "颜色",
        168.,
        48.,
        236.,
        28.,
        true,
        s,
    ));

    let cancel_state = Rc::clone(state);
    let cancel_weak = weak.clone();
    let on_cancel = move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
        cancel_state.borrow_mut().dialog = None;
        let _ = cancel_weak.update(cx, |_, cx| cx.notify());
    };
    let ok_state = Rc::clone(state);
    let ok_input = hex_input.clone();
    let ok_weak = weak.clone();
    let on_ok = move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
        let text = ok_input.read(cx).value().to_string();
        let normalized = normalize_hex(&text);
        {
            let mut st = ok_state.borrow_mut();
            let Some(selected) = st.selected else {
                st.dialog = None;
                return;
            };
            match normalized {
                Some(hex) => {
                    if let Some(slot) = st.drafts.get_mut(selected) {
                        *slot = ColorDraft::Hex(hex);
                    }
                    st.dialog = None;
                }
                None => {
                    if let Some(dialog) = st.dialog.as_mut() {
                        dialog.text = text;
                        dialog.error = Some(HEX_ERROR.to_string());
                    }
                }
            }
        }
        let _ = ok_weak.update(cx, |_, cx| cx.notify());
    };
    children.extend(widgets::dialog_footer(
        DIALOG_W,
        DIALOG_H,
        dialog.error.as_deref(),
        DialogButtonSpec::new(elem("hex-ok"), "确定", true, true),
        DialogButtonSpec::new(elem("hex-cancel"), "取消", true, false),
        s,
        on_ok,
        on_cancel,
    ));
    let backdrop_state = Rc::clone(state);
    let backdrop_weak = weak.clone();
    widgets::dialog_shell(
        elem("dialog-layer"),
        elem("dialog-panel"),
        PAGE_WIDTH,
        PAGE_HEIGHT,
        DIALOG_X,
        DIALOG_Y,
        DIALOG_W,
        DIALOG_H,
        Some("选择颜色"),
        s,
        move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
            backdrop_state.borrow_mut().dialog = None;
            let _ = backdrop_weak.update(cx, |_, cx| cx.notify());
        },
        children,
    )
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let _ = keys().register(init.settings.as_ref());
    let defaults = theme_defaults(cx);
    let saved = load_saved_colors(init.settings.as_ref(), &defaults);
    let drafts: Vec<ColorDraft> = STATUS_ROWS
        .iter()
        .map(|(id, _)| ColorDraft::from_saved(saved.get(*id)))
        .collect();
    let initial_hex = drafts
        .first()
        .and_then(|draft| draft.effective(&defaults[0]))
        .unwrap_or_else(|| defaults[0].clone());
    let state = Rc::new(RefCell::new(StatusColorsState {
        defaults,
        drafts,
        saved,
        selected: None,
        dialog: None,
    }));
    let hex_input =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(initial_hex)));
    let sub_state = Rc::clone(&state);
    let sub_input = hex_input.clone();
    let sub_weak = cx.weak_entity();
    let subscription = cx.subscribe(&hex_input, move |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = sub_input.read(cx).value().to_string();
            if let Some(dialog) = sub_state.borrow_mut().dialog.as_mut() {
                dialog.text = text;
                dialog.error = None;
            }
            let _ = sub_weak.update(cx, |_, cx| cx.notify());
        }
    });
    let weak = cx.weak_entity();
    let spec = build_spec(
        Rc::clone(&state),
        hex_input,
        init.settings.clone(),
        weak,
        subscription,
    );
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::serde_json::json;

    #[test]
    fn file_status_helpers_validate_hex_and_drafts() {
        assert!(is_valid_hex("#70AEFF"));
        assert!(is_valid_hex("#aabbcc"));
        assert!(!is_valid_hex("70AEFF"));
        assert!(!is_valid_hex("#12345"));
        assert!(!is_valid_hex("#GGGGGG"));
        assert_eq!(normalize_hex("112233").as_deref(), Some("#112233"));
        assert_eq!(normalize_hex(" #112233 ").as_deref(), Some("#112233"));
        assert!(normalize_hex("xyz").is_none());
        assert!(validate_colors(&json!({"modified": "#112233", "added": null})).is_ok());
        assert!(validate_colors(&json!({"modified": "112233"})).is_err());
        assert!(validate_colors(&json!([])).is_err());
        assert!(validate_colors(&json!({"modified": 1})).is_err());
        let draft = ColorDraft::from_saved(Some(&json!("#112233")));
        assert_eq!(draft, ColorDraft::Hex("#112233".into()));
        assert!(draft.is_modified("#70AEFF"));
        assert_eq!(draft.map_value("#70AEFF"), Some(json!("#112233")));
        let default = ColorDraft::Default;
        assert!(!default.is_modified("#70AEFF"));
        assert_eq!(default.map_value("#70AEFF"), None);
        let none = ColorDraft::None;
        assert!(none.is_modified("#70AEFF"));
        assert_eq!(none.map_value("#70AEFF"), Some(Value::Null));
        let same = ColorDraft::Hex("#70AEFF".into());
        assert!(!same.is_modified("#70AEFF"));
        assert_eq!(same.map_value("#70AEFF"), None);
        let mut names: Vec<&str> = STATUS_ROWS.iter().map(|(_, name)| *name).collect();
        let sorted = {
            let mut copy = names.clone();
            copy.sort();
            copy
        };
        assert_eq!(names, sorted, "状态行必须按本地化名称排序");
        names.clear();
        assert!(parse_hex("#70AEFF").is_some());
        assert!(parse_hex("bad").is_none());
    }
}
