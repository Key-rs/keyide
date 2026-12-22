//! 设置窗口「受信任的位置」页（`trusted-locations`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `_ref/intellij-community` 的 `TrustedHostsConfigurable.kt` /
//! `TrustedPathsSettings.kt` / `TrustedPaths.kt`：
//! - 顶部单行说明（`trusted.folders.settings.label`，中文取自本机 `localization-zh` 的
//!   `IdeBundle`：位于这些本地目录下的项目和文件将被视为受信任）；
//! - 下方 596×511 边框盒（1px #26282C，绝对 y114..624）：24px 工具栏（+ 添加 / − 移除 /
//!   ↑ 上移 / ↓ 下移，四个 26px 槽位，图标按参考像素绘制：+、− 13px 线条，↑/↓ 16px 矢量）；
//! - 空态「没有要显示的内容」13px #73767C，位于列表区（h 484）上 1/3 槽；
//! - 列表行高 24、整行选中 #2A4371；+ 打开「新建受信任的位置」对话框（路径输入框 + 取消/确定，
//!   源码 `TextFieldWithBrowseButton` 的文件夹选择按钮因 keyide 无原生文件选择服务未接线）；
//!   确认后 `~` 展开为用户主目录，按源码插入规则落位：有选中行则插到该索引前，否则插到
//!   `max(len-1, 0)`；`−` 删除选中行；↑/↓ 移动选中行（首/尾禁用对应方向）；
//! - 两个应用级 raw key 模拟源码双存储：
//!   `idea.settings.trusted-locations.trusted_paths`（用户管理列表，保持顺序）与
//!   `idea.settings.trusted-locations.explicit_trusted_paths`（确认对话框明确信任列表，排序）；
//!   页面展示合并列表（settings 顺序 + explicit 中不在 settings 的路径，按源码
//!   `getMergedTrustedPaths`）。Apply 按源码 `applyMergedTrustedPaths` 将既有条目留在原存储、
//!   新条目写入用户管理存储，回写后重新合并草稿；Reset/放弃重新读两存储。
//!
//! 布局对照 `.scratch/idea-ref/settings/trusted-locations.png`（884×692，Islands Dark）。

use std::collections::BTreeSet;

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.trusted-locations";
const KEY_TRUSTED_PATHS: &str = "trusted_paths";
const KEY_EXPLICIT_TRUSTED_PATHS: &str = "explicit_trusted_paths";
const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const BOX_TOP: f32 = 29.;
const BOX_HEIGHT: f32 = 511.;
const TOOLBAR_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 24.;
const EMPTY_TEXT_TOP: f32 = 157.;

const DIALOG_LEFT: f32 = 108.;
const DIALOG_TOP: f32 = 132.;
const DIALOG_WIDTH: f32 = 380.;
const DIALOG_HEIGHT: f32 = 136.;

const LABEL_TEXT: &str = "位于这些本地目录下的项目和文件将被视为受信任";
const EMPTY_TEXT: &str = "没有要显示的内容";
const DIALOG_TITLE: &str = "新建受信任的位置";

const MOVE_UP_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 13V2M3.5 6.5L8.5 2L12.5 6.5M2.5 13.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const MOVE_DOWN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 2V13M3.5 8.5L8.5 13L12.5 8.5M2.5 1.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;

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

fn load_strings(settings: Option<&SettingsService>, key: &str) -> Vec<String> {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn normalize_explicit(paths: Vec<String>) -> Vec<String> {
    let mut sorted = paths;
    sorted.sort();
    sorted.dedup();
    sorted
}

fn merge_trusted_paths(settings_paths: &[String], explicit_paths: &[String]) -> Vec<String> {
    let settings_set: BTreeSet<&str> = settings_paths.iter().map(String::as_str).collect();
    let mut merged = settings_paths.to_vec();
    for path in explicit_paths {
        if !settings_set.contains(path.as_str()) && !merged.contains(path) {
            merged.push(path.clone());
        }
    }
    merged
}

fn expand_user_home(text: &str) -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    if home.is_empty() {
        return text.to_string();
    }
    if text == "~" {
        return home;
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        return format!("{}/{}", home.trim_end_matches(['/', '\\']), rest);
    }
    text.to_string()
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for key in [KEY_TRUSTED_PATHS, KEY_EXPLICIT_TRUSTED_PATHS] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::Array(Vec::new()),
            |value| {
                let Some(entries) = value.as_array() else {
                    return Err("受信任位置列表需要字符串数组".to_string());
                };
                if entries.iter().any(|entry| !entry.is_string()) {
                    return Err("受信任位置条目必须为字符串".to_string());
                }
                Ok(())
            },
        );
    }
}

struct AddLocationDialogState {
    path_input: Entity<InputState>,
}

/// 受信任的位置页草稿状态。
pub(super) struct TrustedLocationsUiState {
    items: Vec<String>,
    baseline_trusted_paths: Vec<String>,
    baseline_explicit_paths: Vec<String>,
    selected: Option<usize>,
    dialog: Option<AddLocationDialogState>,
    list_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl TrustedLocationsUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let trusted_paths = load_strings(settings, KEY_TRUSTED_PATHS);
        let explicit_paths = normalize_explicit(load_strings(settings, KEY_EXPLICIT_TRUSTED_PATHS));
        let items = merge_trusted_paths(&trusted_paths, &explicit_paths);
        let _ = (window, cx);
        Self {
            items,
            baseline_trusted_paths: trusted_paths,
            baseline_explicit_paths: explicit_paths,
            selected: None,
            dialog: None,
            list_scroll: keyide_ui::api::kit::ScrollHandle::new(),
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        match &self.dialog {
            Some(dialog) => vec![dialog.path_input.clone()],
            None => Vec::new(),
        }
    }

    fn baseline_merged(&self) -> Vec<String> {
        merge_trusted_paths(&self.baseline_trusted_paths, &self.baseline_explicit_paths)
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.items != self.baseline_merged()
    }

    fn split_stores(&self) -> (Vec<String>, Vec<String>) {
        let settings_before: BTreeSet<&str> = self
            .baseline_trusted_paths
            .iter()
            .map(String::as_str)
            .collect();
        let explicit_before: BTreeSet<&str> = self
            .baseline_explicit_paths
            .iter()
            .map(String::as_str)
            .collect();
        let after: BTreeSet<&str> = self.items.iter().map(String::as_str).collect();
        let new_trusted: Vec<String> = self
            .items
            .iter()
            .filter(|path| {
                settings_before.contains(path.as_str()) || !explicit_before.contains(path.as_str())
            })
            .cloned()
            .collect();
        let new_explicit: Vec<String> = self
            .baseline_explicit_paths
            .iter()
            .filter(|path| after.contains(path.as_str()))
            .cloned()
            .collect();
        (new_trusted, new_explicit)
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let (new_trusted, new_explicit) = self.split_stores();
        let mut updates = Vec::new();
        if new_trusted != self.baseline_trusted_paths {
            updates.push((
                storage_key(KEY_TRUSTED_PATHS),
                SettingScope::Application,
                Value::Array(
                    new_trusted
                        .into_iter()
                        .map(Value::String)
                        .collect::<Vec<_>>(),
                ),
            ));
        }
        if new_explicit != self.baseline_explicit_paths {
            updates.push((
                storage_key(KEY_EXPLICIT_TRUSTED_PATHS),
                SettingScope::Application,
                Value::Array(
                    new_explicit
                        .into_iter()
                        .map(Value::String)
                        .collect::<Vec<_>>(),
                ),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self) {
        let (new_trusted, new_explicit) = self.split_stores();
        self.baseline_explicit_paths = new_explicit.clone();
        self.baseline_trusted_paths = new_trusted.clone();
        self.items = merge_trusted_paths(&new_trusted, &new_explicit);
        self.selected = None;
        self.dialog = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let trusted_paths = load_strings(settings, KEY_TRUSTED_PATHS);
        let explicit_paths = normalize_explicit(load_strings(settings, KEY_EXPLICIT_TRUSTED_PATHS));
        self.items = merge_trusted_paths(&trusted_paths, &explicit_paths);
        self.baseline_trusted_paths = trusted_paths;
        self.baseline_explicit_paths = explicit_paths;
        self.selected = None;
        self.dialog = None;
        let _ = (window, cx);
    }
}

impl IdeaSettingsPages {
    pub(super) fn trusted_locations_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> TrustedLocationsUiState {
        TrustedLocationsUiState::new(settings, window, cx)
    }

    fn trusted_locations_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn trusted_locations_discard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self.trusted_locations_settings();
        self.trusted_locations_ui
            .reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn trusted_locations_updates(&self) -> Vec<(String, SettingScope, Value)> {
        self.trusted_locations_ui.build_updates()
    }

    pub(super) fn trusted_locations_mark_saved(&mut self) {
        self.trusted_locations_ui.mark_saved();
    }

    pub(super) fn trusted_locations_dirty(&self) -> bool {
        self.trusted_locations_ui.is_dirty()
    }

    pub fn trusted_locations_is_dirty(&self) -> bool {
        self.trusted_locations_ui.is_dirty()
    }

    pub fn trusted_locations_len(&self) -> usize {
        self.trusted_locations_ui.items.len()
    }

    pub fn trusted_locations_item(&self, index: usize) -> Option<String> {
        self.trusted_locations_ui.items.get(index).cloned()
    }

    pub fn trusted_locations_selected(&self) -> Option<usize> {
        self.trusted_locations_ui.selected
    }

    pub fn trusted_locations_dialog_open(&self) -> bool {
        self.trusted_locations_ui.dialog.is_some()
    }

    pub fn trusted_locations_input(&self, field: &str) -> Option<Entity<InputState>> {
        let dialog = self.trusted_locations_ui.dialog.as_ref()?;
        match field {
            "dialog_path" => Some(dialog.path_input.clone()),
            _ => None,
        }
    }

    fn trusted_locations_open_add_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.trusted_locations_ui.dialog.is_some() {
            return;
        }
        let path_input = cx.new(|cx| InputState::new(window, cx));
        self.trusted_locations_ui.dialog = Some(AddLocationDialogState { path_input });
        cx.notify();
    }

    fn trusted_locations_cancel_dialog(&mut self, cx: &mut Context<Self>) {
        self.trusted_locations_ui.dialog = None;
        cx.notify();
    }

    fn trusted_locations_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.trusted_locations_ui.dialog.take() else {
            return;
        };
        let raw = dialog.path_input.read(cx).value().to_string();
        let path = expand_user_home(&raw);
        let count = self.trusted_locations_ui.items.len();
        let insert_position = match self.trusted_locations_ui.selected {
            Some(index) if index < count => index,
            Some(index) => index.min(count),
            None => count.saturating_sub(1),
        };
        let previous_selected = self.trusted_locations_ui.selected;
        self.trusted_locations_ui
            .items
            .insert(insert_position, path);
        self.trusted_locations_ui.selected = previous_selected.map(|index| {
            if index >= insert_position {
                index + 1
            } else {
                index
            }
        });
        cx.notify();
    }

    fn trusted_locations_select(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.trusted_locations_ui.items.len() {
            self.trusted_locations_ui.selected = Some(index);
            cx.notify();
        }
    }

    fn trusted_locations_remove_selected(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.trusted_locations_ui.selected else {
            return;
        };
        if index >= self.trusted_locations_ui.items.len() {
            return;
        }
        self.trusted_locations_ui.items.remove(index);
        self.trusted_locations_ui.selected = None;
        cx.notify();
    }

    fn trusted_locations_move_selected(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(index) = self.trusted_locations_ui.selected else {
            return;
        };
        let len = self.trusted_locations_ui.items.len();
        if index >= len {
            return;
        }
        let target = index as isize + delta;
        if target < 0 || target as usize >= len {
            return;
        }
        let target = target as usize;
        self.trusted_locations_ui.items.swap(index, target);
        self.trusted_locations_ui.selected = Some(target);
        cx.notify();
    }

    fn trusted_locations_icon_button(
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

    fn trusted_locations_plus_icon(color: Hsla) -> AnyElement {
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

    fn trusted_locations_minus_icon(color: Hsla) -> AnyElement {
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

    fn trusted_locations_arrow_icon(svg: &'static [u8], color: Hsla) -> AnyElement {
        div()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(svg)
                    .size(px(16.))
                    .text_color(color),
            )
            .into_any_element()
    }

    pub(super) fn trusted_locations_page(
        &self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.trusted_locations_ui;
        let selected = state.selected;
        let has_selection = selected.is_some_and(|index| index < state.items.len());
        let can_move_up = selected.is_some_and(|index| index > 0 && index < state.items.len());
        let can_move_down = selected.is_some_and(|index| index + 1 < state.items.len());

        let title = div()
            .id("settings-trusted-locations-title")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(1.))
            .w(px(PAGE_WIDTH))
            .text_size(px(13.))
            .line_height(px(17.))
            .text_color(s.text)
            .child(LABEL_TEXT);

        let add_button = {
            let weak = cx.weak_entity();
            Self::trusted_locations_icon_button(
                "settings-trusted-locations-add",
                "添加受信任的位置",
                1.,
                true,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.trusted_locations_open_add_dialog(window, cx);
                    });
                },
                Self::trusted_locations_plus_icon(s.icon),
            )
        };
        let remove_button = {
            let weak = cx.weak_entity();
            Self::trusted_locations_icon_button(
                "settings-trusted-locations-remove",
                "移除受信任的位置",
                27.,
                has_selection,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.trusted_locations_remove_selected(cx);
                    });
                },
                Self::trusted_locations_minus_icon(if has_selection {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let up_button = {
            let weak = cx.weak_entity();
            Self::trusted_locations_icon_button(
                "settings-trusted-locations-up",
                "上移受信任的位置",
                53.,
                can_move_up,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.trusted_locations_move_selected(-1, cx);
                    });
                },
                Self::trusted_locations_arrow_icon(
                    MOVE_UP_SVG,
                    if can_move_up {
                        s.icon
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    },
                ),
            )
        };
        let down_button = {
            let weak = cx.weak_entity();
            Self::trusted_locations_icon_button(
                "settings-trusted-locations-down",
                "下移受信任的位置",
                79.,
                can_move_down,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.trusted_locations_move_selected(1, cx);
                    });
                },
                Self::trusted_locations_arrow_icon(
                    MOVE_DOWN_SVG,
                    if can_move_down {
                        s.icon
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    },
                ),
            )
        };
        let toolbar = div()
            .id("settings-trusted-locations-toolbar")
            .test_support()
            .relative()
            .w_full()
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .child(add_button)
            .child(remove_button)
            .child(up_button)
            .child(down_button);

        let list_body: AnyElement = if state.items.is_empty() {
            div()
                .id("settings-trusted-locations-list")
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
                                .id("settings-trusted-locations-empty")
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
            for (index, path) in state.items.iter().enumerate() {
                let is_selected = selected == Some(index);
                let weak = cx.weak_entity();
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-trusted-locations-row-{index}"
                        )))
                        .aria_label(path.clone())
                        .test_support()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .pr(px(8.))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .when(is_selected, |this| this.bg(s.row_selected_bg))
                        .when(!is_selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.trusted_locations_select(index, cx);
                            });
                        })
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(path.clone()),
                        ),
                );
            }
            div()
                .id("settings-trusted-locations-list")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    div()
                        .id("settings-trusted-locations-scroll")
                        .test_support()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&state.list_scroll)
                        .pt(px(4.))
                        .pb(px(4.))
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

        let list_box = div()
            .id("settings-trusted-locations-box")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(BOX_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(BOX_HEIGHT))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(toolbar)
            .child(list_body);

        let dialog_overlay: Option<AnyElement> = state.dialog.as_ref().map(|dialog| {
            let path_input = Input::new(&dialog.path_input)
                .aria_label("受信任的位置路径")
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
            let dialog_panel = div()
                .id("settings-trusted-locations-dialog")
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
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(DIALOG_TITLE),
                )
                .child(
                    div()
                        .id("settings-trusted-locations-dialog-path")
                        .test_support()
                        .w_full()
                        .h(px(28.))
                        .child(keyide_ui::api::kit::Styled::h(path_input, px(28.))),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-trusted-locations-dialog-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_cancel.update(cx, |this, cx| {
                                    this.trusted_locations_cancel_dialog(cx);
                                });
                            },
                        ))
                        .child(controls::outline_button(
                            "settings-trusted-locations-dialog-ok",
                            "确定",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_ok.update(cx, |this, cx| {
                                    this.trusted_locations_confirm_dialog(cx);
                                });
                            },
                        )),
                );

            div()
                .id("settings-trusted-locations-dialog-layer")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .child(
                    div()
                        .id("settings-trusted-locations-dialog-backdrop")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size_full()
                        .occlude()
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak_backdrop.update(cx, |this, cx| {
                                this.trusted_locations_cancel_dialog(cx);
                            });
                        }),
                )
                .child(dialog_panel)
                .into_any_element()
        });

        let mut page = div()
            .id("settings-trusted-locations-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(title)
            .child(list_box);
        if let Some(dialog) = dialog_overlay {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}
