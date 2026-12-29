//! 设置窗口「通知」页（`notifications`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `NotificationsConfigurable.java` / `NotificationsConfigurableUi.kt` /
//! `NotificationSettingsUi.kt` / `DoNotAskConfigurableUi.kt` / `NotificationsConfigurationImpl.java` /
//! `NotificationLocation.kt` / `NotificationSettings.kt`（`_ref/intellij-community`）与本机
//! `localization-zh` 中文键：
//! - 顶部两项全局复选：显示气球通知（`showBalloons` 默认 true）、启用系统通知（默认 true）；
//! - 通知位置下拉（默认右下并显示灰色 `default` 后缀，4 项带方向图标）；
//! - 通知组列表（`NotificationService::group_descriptors` 真实分组，按显示名排序；选中行右侧
//!   显示弹出窗口类型 / 在工具窗口中显示 / 播放声音，弹出窗口类型受“显示气球通知”联动）；
//! - 不再询问通知列表（只读条目可选中移除，底栏禁用减号图标）；
//! - Apply 持久化 `idea.settings.notifications.*` 并把分组显示类型同步回通知服务描述符。
//!
//! 布局对照 `.scratch/idea-ref/settings/notifications.png`（884×692，Islands Dark）：
//! 页宽 596；两个 16px 复选框 (272,85)/(272,114)；位置标签 x272、下拉 (398,143) 191×28；
//! 列表盒 (272,183) 364×214（行高 24、选中行 x281..612 #33353B、内部滚动条）；
//! 右侧“弹出窗口类型”下拉 (728,183) 127×28、工具窗复选框 (652,223)、播放声音 (652,252)
//! 及扬声器预览 (758,252)；不再询问标签 y420、边框盒 (272,440) 596×185、禁用减号图标
//! (279..291,452)。

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, Hsla, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, Rgba, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, WeakEntity, Window, div,
    img, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Application;
use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::ui::notifications::{
    NotificationDisplayType, NotificationGroupDescriptor, builtin_group_descriptors,
};

use super::owned_page::{OwnedPage, OwnedPageState, show_message};
use super::{PageInitContext, SettingsPagesHost, SettingsView};

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("notifications");
const KEY_SHOW_BALLOONS: &str = "show_balloons";
const KEY_SYSTEM_NOTIFICATIONS: &str = "system_notifications";
const KEY_LOCATION: &str = "notification_location";
const KEY_GROUPS: &str = "groups";
const KEY_DO_NOT_ASK: &str = "do_not_ask";

/// `NotificationLocation` 枚举顺序（TOP_RIGHT, BOTTOM_RIGHT, TOP_LEFT, BOTTOM_LEFT）。
const LOCATIONS: [&str; 4] = ["top_right", "bottom_right", "top_left", "bottom_left"];
const DEFAULT_LOCATION: &str = "bottom_right";
const MENU_LOCATION: &str = "location";
const MENU_POPUP_TYPE: &str = "popup_type";

const LOCATION_TOP_RIGHT_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2C13.105 2 14 2.895 14 4V12C14 13.105 13.105 14 12 14H4C2.895 14 2 13.105 2 12V4C2 2.895 2.895 2 4 2H12ZM4 3C3.448 3 3 3.448 3 4V12C3 12.552 3.448 13 4 13H12C12.552 13 13 12.552 13 12V7H10C9.448 7 9 6.552 9 6V3H4ZM10 6H13V4C13 3.448 12.552 3 12 3H10V6Z" fill="#CED0D6"/><path d="M12 3C12.552 3 13 3.448 13 4V6H10V3H12Z" fill="#43454A"/></svg>"##;
const LOCATION_BOTTOM_RIGHT_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2C13.105 2 14 2.895 14 4V12C14 13.105 13.105 14 12 14H4C2.895 14 2 13.105 2 12V4C2 2.895 2.895 2 4 2H12ZM4 3C3.448 3 3 3.448 3 4V12C3 12.552 3.448 13 4 13H9V10C9 9.448 9.448 9 10 9H13V4C13 3.448 12.552 3 12 3H4ZM12 13C12.552 13 13 12.552 13 12V10H10V13H12Z" fill="#CED0D6"/><path d="M13 10V12C13 12.552 12.552 13 12 13H10V10H13Z" fill="#43454A"/></svg>"##;
const LOCATION_TOP_LEFT_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2C13.105 2 14 2.895 14 4V12C14 13.105 13.105 14 12 14H4C2.895 14 2 13.105 2 12V4C2 2.895 2.895 2 4 2H12ZM7 6C7 6.552 6.552 7 6 7H3V12C3 12.552 3.448 13 4 13H12C12.552 13 13 12.552 13 12V4C13 3.448 12.552 3 12 3H7V6ZM4 3C3.448 3 3 3.448 3 4V6H6V3H4Z" fill="#CED0D6"/><path d="M6 3V6H3V4C3 3.448 3.448 3 4 3H6Z" fill="#43454A"/></svg>"##;
const LOCATION_BOTTOM_LEFT_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2C13.105 2 14 2.895 14 4V12C14 13.105 13.105 14 12 14H4C2.895 14 2 13.105 2 12V4C2 2.895 2.895 2 4 2H12ZM6 13V10H3V12C3 12.552 3.448 13 4 13H6ZM12 13C12.552 13 13 12.552 13 12V4C13 3.448 12.552 3 12 3H4C3.448 3 3 3.448 3 4V9H6C6.552 9 7 9.448 7 10V13H12Z" fill="#CED0D6"/><path d="M6 10V13H4C3.448 13 3 12.552 3 12V10H6Z" fill="#43454A"/></svg>"##;

/// `expui/actions/playSound_dark.svg`（Apache-2.0，JetBrains；填色改为 `#000000` 由 Icon 主题染色）。
const PLAY_SOUND_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill="#000000" d="M7.375 2.75a.596.596 0 0 1 .541.339A.92.92 0 0 1 8 3.5v9a.92.92 0 0 1-.084.411.596.596 0 0 1-.541.339.79.79 0 0 1-.434-.146 2 2 0 0 1-.295-.25L4.293 10.5H2.5c-.41 0-.81-.103-1.104-.396C1.103 9.81 1 9.41 1 9V7c0-.41.103-.81.396-1.104C1.69 5.603 2.09 5.5 2.5 5.5h1.793l2.353-2.354a2 2 0 0 1 .295-.25.791.791 0 0 1 .434-.146M2 9c0 .256.064.357.104.396.04.04.14.104.396.104h2a.5.5 0 0 1 .354.146L7 11.793V4.207L4.854 6.354A.5.5 0 0 1 4.5 6.5h-2c-.256 0-.357.064-.396.104-.04.04-.104.14-.104.396zm11.028-1c0-1.353-.5-2.659-1.401-3.667a.5.5 0 0 1 .746-.666 6.5 6.5 0 0 1 0 8.666.5.5 0 0 1-.746-.666A5.502 5.502 0 0 0 13.028 8m-2.9 0a3 3 0 0 0-.538-1.714.5.5 0 0 1 .82-.572 4.002 4.002 0 0 1 0 4.572.5.5 0 0 1-.82-.572A3 3 0 0 0 10.128 8"/></svg>"##;

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn disabled_icon_color() -> Hsla {
    Hsla::from(Rgba {
        r: 90.0 / 255.0,
        g: 90.0 / 255.0,
        b: 90.0 / 255.0,
        a: 1.0,
    })
}

fn location_label(value: &str) -> &'static str {
    match value {
        "top_right" => "右上",
        "top_left" => "左上",
        "bottom_left" => "左下",
        _ => "右下",
    }
}

fn location_icon(value: &str) -> &'static [u8] {
    match value {
        "top_right" => LOCATION_TOP_RIGHT_SVG,
        "top_left" => LOCATION_TOP_LEFT_SVG,
        "bottom_left" => LOCATION_BOTTOM_LEFT_SVG,
        _ => LOCATION_BOTTOM_RIGHT_SVG,
    }
}

fn location_is_valid(value: &str) -> bool {
    LOCATIONS.contains(&value)
}

fn popup_type_key(display_type: NotificationDisplayType) -> &'static str {
    match display_type {
        NotificationDisplayType::StickyBalloon => "sticky_balloon",
        NotificationDisplayType::Balloon => "balloon",
        _ => "none",
    }
}

fn popup_type_parse(value: &str) -> Option<NotificationDisplayType> {
    match value {
        "none" => Some(NotificationDisplayType::None),
        "balloon" => Some(NotificationDisplayType::Balloon),
        "sticky_balloon" => Some(NotificationDisplayType::StickyBalloon),
        _ => None,
    }
}

fn popup_type_label(display_type: NotificationDisplayType) -> &'static str {
    match display_type {
        NotificationDisplayType::Balloon => "气球",
        NotificationDisplayType::StickyBalloon => "粘性气球",
        _ => "无弹出窗口",
    }
}

fn popup_type_choices() -> [NotificationDisplayType; 3] {
    [
        NotificationDisplayType::None,
        NotificationDisplayType::Balloon,
        NotificationDisplayType::StickyBalloon,
    ]
}

fn popup_default(descriptor: &NotificationGroupDescriptor) -> NotificationDisplayType {
    match descriptor.display_type {
        NotificationDisplayType::Balloon => NotificationDisplayType::Balloon,
        NotificationDisplayType::StickyBalloon => NotificationDisplayType::StickyBalloon,
        _ => NotificationDisplayType::None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GroupSetting {
    display_type: NotificationDisplayType,
    should_log: bool,
    play_sound: bool,
}

impl GroupSetting {
    fn default_for(descriptor: &NotificationGroupDescriptor) -> Self {
        Self {
            display_type: popup_default(descriptor),
            should_log: true,
            play_sound: false,
        }
    }
}

fn groups_for(application: Option<&Application>) -> Vec<NotificationGroupDescriptor> {
    let mut groups = match application {
        Some(application) => application.notifications().group_descriptors(),
        None => builtin_group_descriptors(),
    };
    groups.sort_by(|left, right| {
        left.display_name
            .to_lowercase()
            .cmp(&right.display_name.to_lowercase())
            .then_with(|| left.id.as_str().cmp(right.id.as_str()))
    });
    groups
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_location(settings: Option<&SettingsService>) -> String {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_LOCATION)).ok())
        .and_then(|value| value.as_str().map(str::to_string))
        .filter(|value| location_is_valid(value))
        .unwrap_or_else(|| DEFAULT_LOCATION.to_string())
}

fn load_do_not_ask(settings: Option<&SettingsService>) -> Vec<String> {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_DO_NOT_ASK)).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| {
            entries
                .into_iter()
                .filter_map(|entry| entry.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn load_groups(
    settings: Option<&SettingsService>,
    descriptors: &[NotificationGroupDescriptor],
) -> BTreeMap<String, GroupSetting> {
    let stored = settings
        .and_then(|service| service.get_raw(&storage_key(KEY_GROUPS)).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    let mut groups = BTreeMap::new();
    for descriptor in descriptors {
        let mut setting = GroupSetting::default_for(descriptor);
        if let Some(Value::Object(entry)) = stored.get(descriptor.id.as_str()) {
            if let Some(display_type) = entry
                .get("display_type")
                .and_then(Value::as_str)
                .and_then(popup_type_parse)
            {
                setting.display_type = display_type;
            }
            if let Some(should_log) = entry.get("should_log").and_then(Value::as_bool) {
                setting.should_log = should_log;
            }
            if let Some(play_sound) = entry.get("play_sound").and_then(Value::as_bool) {
                setting.play_sound = play_sound;
            }
        }
        groups.insert(descriptor.id.as_str().to_string(), setting);
    }
    groups
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_SHOW_BALLOONS),
        owner,
        SettingScope::Application,
        Value::Bool(true),
        |value| {
            if value.is_boolean() {
                Ok(())
            } else {
                Err("需要布尔值".to_string())
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_SYSTEM_NOTIFICATIONS),
        owner,
        SettingScope::Application,
        Value::Bool(true),
        |value| {
            if value.is_boolean() {
                Ok(())
            } else {
                Err("需要布尔值".to_string())
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_LOCATION),
        owner,
        SettingScope::Application,
        Value::String(DEFAULT_LOCATION.to_string()),
        |value| match value.as_str() {
            Some(location) if location_is_valid(location) => Ok(()),
            Some(location) => Err(format!("无效的通知位置: {location}")),
            None => Err("通知位置需要字符串".to_string()),
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_DO_NOT_ASK),
        owner,
        SettingScope::Application,
        Value::Array(Vec::new()),
        |value| {
            let Some(entries) = value.as_array() else {
                return Err("不再询问列表需要字符串数组".to_string());
            };
            if entries.iter().any(|entry| !entry.is_string()) {
                return Err("不再询问列表条目必须为字符串".to_string());
            }
            Ok(())
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_GROUPS),
        owner,
        SettingScope::Application,
        Value::Object(Map::new()),
        |value| {
            let Some(groups) = value.as_object() else {
                return Err("通知分组设置需要对象".to_string());
            };
            for (group_id, entry) in groups {
                let Some(entry) = entry.as_object() else {
                    return Err(format!("通知分组 {group_id} 设置需要对象"));
                };
                if let Some(display_type) = entry.get("display_type") {
                    let Some(display_type) = display_type.as_str() else {
                        return Err(format!("通知分组 {group_id} 显示类型需要字符串"));
                    };
                    if popup_type_parse(display_type).is_none() {
                        return Err(format!("无效的通知显示类型: {display_type}"));
                    }
                }
                for field in ["should_log", "play_sound"] {
                    if let Some(flag) = entry.get(field)
                        && !flag.is_boolean()
                    {
                        return Err(format!("通知分组 {group_id} 的 {field} 需要布尔值"));
                    }
                }
            }
            Ok(())
        },
    );
}

/// 通知页草稿状态。
pub(super) struct NotificationsUiState {
    settings: Option<SettingsService>,
    view: WeakEntity<SettingsView>,
    notifications_scroll: ScrollHandle,
    groups: Vec<NotificationGroupDescriptor>,
    current_groups: BTreeMap<String, GroupSetting>,
    baseline_groups: BTreeMap<String, GroupSetting>,
    show_balloons: bool,
    baseline_show_balloons: bool,
    system_notifications: bool,
    baseline_system_notifications: bool,
    location: String,
    baseline_location: String,
    do_not_ask: Vec<String>,
    baseline_do_not_ask: Vec<String>,
    selected_group: Option<String>,
    selected_do_not_ask: Option<usize>,
    open_menu: Option<&'static str>,
}

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<NotificationsUiState> {
    OwnedPage::new(cx, |_| NotificationsUiState::new(init))
}

impl NotificationsUiState {
    fn new(init: &PageInitContext) -> Self {
        let settings = init.settings.as_ref();
        register_schema(settings);
        let groups = groups_for(init.application.as_ref());
        let selected_group = groups
            .first()
            .map(|descriptor| descriptor.id.as_str().to_string());
        let current_groups = load_groups(settings, &groups);
        let show_balloons = load_bool(settings, KEY_SHOW_BALLOONS, true);
        let system_notifications = load_bool(settings, KEY_SYSTEM_NOTIFICATIONS, true);
        let location = load_location(settings);
        let do_not_ask = load_do_not_ask(settings);
        Self {
            settings: init.settings.clone(),
            view: init.view.clone(),
            notifications_scroll: ScrollHandle::new(),
            groups,
            baseline_groups: current_groups.clone(),
            current_groups,
            show_balloons,
            baseline_show_balloons: show_balloons,
            system_notifications,
            baseline_system_notifications: system_notifications,
            location: location.clone(),
            baseline_location: location,
            do_not_ask: do_not_ask.clone(),
            baseline_do_not_ask: do_not_ask,
            selected_group,
            selected_do_not_ask: None,
            open_menu: None,
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.show_balloons != self.baseline_show_balloons
            || self.system_notifications != self.baseline_system_notifications
            || self.location != self.baseline_location
            || self.current_groups != self.baseline_groups
            || self.do_not_ask != self.baseline_do_not_ask
    }

    fn serialize_groups(&self) -> Value {
        let mut map = Map::new();
        for descriptor in &self.groups {
            let Some(setting) = self.current_groups.get(descriptor.id.as_str()) else {
                continue;
            };
            if *setting == GroupSetting::default_for(descriptor) {
                continue;
            }
            let mut entry = Map::new();
            entry.insert(
                "display_type".to_string(),
                Value::String(popup_type_key(setting.display_type).to_string()),
            );
            entry.insert("should_log".to_string(), Value::Bool(setting.should_log));
            entry.insert("play_sound".to_string(), Value::Bool(setting.play_sound));
            map.insert(descriptor.id.as_str().to_string(), Value::Object(entry));
        }
        Value::Object(map)
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.show_balloons != self.baseline_show_balloons {
            updates.push((
                storage_key(KEY_SHOW_BALLOONS),
                SettingScope::Application,
                Value::Bool(self.show_balloons),
            ));
        }
        if self.system_notifications != self.baseline_system_notifications {
            updates.push((
                storage_key(KEY_SYSTEM_NOTIFICATIONS),
                SettingScope::Application,
                Value::Bool(self.system_notifications),
            ));
        }
        if self.location != self.baseline_location {
            updates.push((
                storage_key(KEY_LOCATION),
                SettingScope::Application,
                Value::String(self.location.clone()),
            ));
        }
        if self.current_groups != self.baseline_groups {
            updates.push((
                storage_key(KEY_GROUPS),
                SettingScope::Application,
                self.serialize_groups(),
            ));
        }
        if self.do_not_ask != self.baseline_do_not_ask {
            updates.push((
                storage_key(KEY_DO_NOT_ASK),
                SettingScope::Application,
                Value::Array(
                    self.do_not_ask
                        .iter()
                        .map(|entry| Value::String(entry.clone()))
                        .collect(),
                ),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline_show_balloons = self.show_balloons;
        self.baseline_system_notifications = self.system_notifications;
        self.baseline_location = self.location.clone();
        self.baseline_groups = self.current_groups.clone();
        self.baseline_do_not_ask = self.do_not_ask.clone();
    }

    pub(super) fn reload(&mut self, settings: Option<&SettingsService>) {
        self.show_balloons = load_bool(settings, KEY_SHOW_BALLOONS, true);
        self.baseline_show_balloons = self.show_balloons;
        self.system_notifications = load_bool(settings, KEY_SYSTEM_NOTIFICATIONS, true);
        self.baseline_system_notifications = self.system_notifications;
        self.location = load_location(settings);
        self.baseline_location = self.location.clone();
        self.current_groups = load_groups(settings, &self.groups);
        self.baseline_groups = self.current_groups.clone();
        self.do_not_ask = load_do_not_ask(settings);
        self.baseline_do_not_ask = self.do_not_ask.clone();
        if self
            .selected_group
            .as_deref()
            .is_none_or(|selected| !self.current_groups.contains_key(selected))
        {
            self.selected_group = self
                .groups
                .first()
                .map(|descriptor| descriptor.id.as_str().to_string());
        }
        self.selected_do_not_ask = None;
        self.open_menu = None;
    }

    fn selected_setting(&self) -> Option<&GroupSetting> {
        self.selected_group
            .as_deref()
            .and_then(|id| self.current_groups.get(id))
    }

    fn selected_descriptor(&self) -> Option<&NotificationGroupDescriptor> {
        let selected = self.selected_group.as_deref()?;
        self.groups
            .iter()
            .find(|descriptor| descriptor.id.as_str() == selected)
    }
}

impl NotificationsUiState {
    fn apply_runtime(&self, application: &Application) {
        let service = application.notifications();
        for descriptor in &self.groups {
            let Some(setting) = self.current_groups.get(descriptor.id.as_str()) else {
                continue;
            };
            let default = popup_default(descriptor);
            let display_type = if setting.display_type == default {
                descriptor.display_type
            } else {
                setting.display_type
            };
            if display_type == descriptor.display_type {
                continue;
            }
            let mut updated = descriptor.clone();
            updated.display_type = display_type;
            let _ = service.register_group_descriptor(updated);
        }
    }

    fn notifications_toggle_global(&mut self, key: &'static str, cx: &mut Context<Self>) {
        match key {
            KEY_SHOW_BALLOONS => {
                self.show_balloons = !self.show_balloons;
                if !self.show_balloons {
                    self.open_menu = None;
                }
            }
            KEY_SYSTEM_NOTIFICATIONS => {
                self.system_notifications = !self.system_notifications;
            }
            _ => return,
        }
        cx.notify();
    }

    fn notifications_select_group(&mut self, group_id: String, cx: &mut Context<Self>) {
        if !self.current_groups.contains_key(&group_id) {
            return;
        }
        self.selected_group = Some(group_id);
        self.open_menu = None;
        cx.notify();
    }

    fn notifications_toggle_group_flag(&mut self, field: &'static str, cx: &mut Context<Self>) {
        let Some(selected) = self.selected_group.clone() else {
            return;
        };
        let Some(setting) = self.current_groups.get_mut(&selected) else {
            return;
        };
        match field {
            "should_log" => setting.should_log = !setting.should_log,
            "play_sound" => setting.play_sound = !setting.play_sound,
            _ => return,
        }
        cx.notify();
    }

    fn notifications_toggle_menu(&mut self, menu: &'static str, cx: &mut Context<Self>) {
        if menu == MENU_POPUP_TYPE && !self.show_balloons {
            self.open_menu = None;
            cx.notify();
            return;
        }
        self.open_menu = if self.open_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    fn notifications_pick_location(&mut self, location: String, cx: &mut Context<Self>) {
        if location_is_valid(&location) {
            self.location = location;
        }
        self.open_menu = None;
        cx.notify();
    }

    fn notifications_pick_popup_type(
        &mut self,
        display_type: NotificationDisplayType,
        cx: &mut Context<Self>,
    ) {
        if let Some(selected) = self.selected_group.clone()
            && let Some(setting) = self.current_groups.get_mut(&selected)
        {
            setting.display_type = display_type;
        }
        self.open_menu = None;
        cx.notify();
    }

    fn notifications_select_do_not_ask(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.do_not_ask.len() {
            self.selected_do_not_ask = Some(index);
            cx.notify();
        }
    }

    fn notifications_remove_do_not_ask(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.selected_do_not_ask else {
            return;
        };
        if index >= self.do_not_ask.len() {
            self.selected_do_not_ask = None;
            cx.notify();
            return;
        }
        self.do_not_ask.remove(index);
        self.selected_do_not_ask = if self.do_not_ask.is_empty() {
            None
        } else {
            Some(index.min(self.do_not_ask.len() - 1))
        };
        cx.notify();
    }

    fn notifications_preview_sound(&mut self, cx: &mut Context<Self>) {
        let label = self
            .selected_descriptor()
            .map(|descriptor| descriptor.display_name.clone())
            .unwrap_or_else(|| "通知".to_string());
        preview_sound_beep();
        show_message(&self.view, &format!("已预览声音：{label}"), cx);
    }

    fn notifications_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = self;
        let weak = cx.weak_entity();
        let show_balloons = state.show_balloons;
        let system_notifications = state.system_notifications;
        let location = state.location.clone();
        let selected_group = state.selected_group.clone();
        let selected_setting = state.selected_setting().copied();
        let open_menu = state.open_menu;

        let show_balloons_row = {
            let weak = weak.clone();
            div()
                .flex()
                .items_center()
                .h(px(16.))
                .child(controls::checkbox_box(
                    "settings-notifications-show-balloons",
                    show_balloons,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.notifications_toggle_global(KEY_SHOW_BALLOONS, cx)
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
                        .child("显示气球通知"),
                )
        };
        let system_notifications_row = {
            let weak = weak.clone();
            div()
                .flex()
                .items_center()
                .h(px(16.))
                .child(controls::checkbox_box(
                    "settings-notifications-system",
                    system_notifications,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.notifications_toggle_global(KEY_SYSTEM_NOTIFICATIONS, cx)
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
                        .child("启用系统通知"),
                )
        };

        // ---------- 通知位置下拉 ----------
        let location_combo = {
            let open = open_menu == Some(MENU_LOCATION);
            let location_click = location.clone();
            let mut column = div().relative().w(px(191.)).flex().flex_col();
            let combo = div()
                .id("settings-notifications-location")
                .aria_label(location_label(&location_click))
                .test_support()
                .h(px(28.))
                .w(px(191.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .border_1()
                .border_color(s.input_border)
                .bg(s.menu_bg)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.notifications_toggle_menu(MENU_LOCATION, cx);
                }))
                .child(
                    div()
                        .id("settings-notifications-location-icon")
                        .test_support()
                        .ml(px(8.))
                        .size(px(16.))
                        .flex_none()
                        .child(
                            img(Arc::new(Image::from_bytes(
                                ImageFormat::Svg,
                                location_icon(&location_click).to_vec(),
                            )))
                            .size(px(16.)),
                        ),
                )
                .child(
                    div()
                        .pl(px(7.))
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(location_label(&location_click)),
                )
                .when(location_click == DEFAULT_LOCATION, |this| {
                    this.child(
                        div()
                            .pl(px(6.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .whitespace_nowrap()
                            .child("default"),
                    )
                })
                .child(div().flex_1())
                .child(
                    div().pr(px(8.)).flex_none().child(
                        crate::api::kit::component::Icon::new(
                            crate::api::kit::component::IconName::ChevronDown,
                        )
                        .size(px(12.))
                        .text_color(s.text_secondary),
                    ),
                );
            column = column.child(combo);
            if open {
                let mut menu = div()
                    .id("settings-notifications-location-menu")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(29.))
                    .w(px(191.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .occlude();
                for value in LOCATIONS {
                    let selected = value == location_click;
                    let value_owned = value.to_string();
                    menu = menu.child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-notifications-location-menu-{}",
                                value.replace('_', "-")
                            )))
                            .aria_label(location_label(value))
                            .test_support()
                            .h(px(24.))
                            .w_full()
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .rounded(px(2.))
                            .text_size(px(13.))
                            .text_color(s.text)
                            .cursor_pointer()
                            .when(selected, |this| this.bg(s.row_selected_bg))
                            .when(!selected, |this| {
                                this.hover(|style| style.bg(s.row_hover_bg))
                            })
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.notifications_pick_location(value_owned.clone(), cx);
                            }))
                            .child(
                                div().size(px(16.)).flex_none().mr(px(6.)).child(
                                    img(Arc::new(Image::from_bytes(
                                        ImageFormat::Svg,
                                        location_icon(value).to_vec(),
                                    )))
                                    .size(px(16.)),
                                ),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .child(location_label(value)),
                            )
                            .when(value == DEFAULT_LOCATION, |this| {
                                this.child(
                                    div()
                                        .pl(px(6.))
                                        .text_size(px(12.))
                                        .text_color(s.text_secondary)
                                        .child("default"),
                                )
                            }),
                    );
                }
                column = column.child(controls::choice_popup(menu));
            }
            column.into_any_element()
        };

        // ---------- 通知组列表 ----------
        let selected_index = selected_group.as_deref().and_then(|selected| {
            state
                .groups
                .iter()
                .position(|descriptor| descriptor.id.as_str() == selected)
        });
        let mut rows = Vec::new();
        for (index, descriptor) in state.groups.iter().enumerate() {
            let selected = selected_index == Some(index);
            let group_id = descriptor.id.as_str().to_string();
            let row = div()
                .id(SharedString::from(format!(
                    "settings-notifications-group-{index}"
                )))
                .aria_label(descriptor.display_name.clone())
                .test_support()
                .h(px(24.))
                .w_full()
                .rounded(px(4.))
                .pl(px(8.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .when(selected, |this| this.bg(s.menu_border))
                .when(!selected, |this| {
                    this.hover(|style| style.bg(s.row_hover_bg))
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.notifications_select_group(group_id.clone(), cx);
                }))
                .child(descriptor.display_name.clone());
            rows.push(row.into_any_element());
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .id("settings-notifications-empty")
                    .test_support()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .pl(px(8.))
                    .text_size(px(12.))
                    .text_color(s.text_secondary)
                    .child("未配置通知")
                    .into_any_element(),
            );
        }
        let list_box = div()
            .id("settings-notifications-list-box")
            .test_support()
            .relative()
            .w(px(364.))
            .h(px(214.))
            .flex_none()
            .rounded(px(4.))
            .border_1()
            .border_color(s.border)
            .bg(s.content_bg)
            .child(
                div()
                    .id("settings-notifications-list")
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.notifications_scroll)
                    .pl(px(8.))
                    .pr(px(22.))
                    .child(div().flex().flex_col().children(rows)),
            )
            .child(
                crate::api::kit::component::scroll::Scrollbar::vertical(&self.notifications_scroll)
                    .mode(crate::api::kit::component::scroll::ScrollbarMode::Always)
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
            );

        // ---------- 右侧分组属性 ----------
        let popup_enabled = show_balloons && selected_setting.is_some();
        let popup_type = if show_balloons {
            selected_setting
                .map(|setting| setting.display_type)
                .unwrap_or(NotificationDisplayType::None)
        } else {
            NotificationDisplayType::None
        };
        let popup_combo = {
            let open =
                open_menu == Some(MENU_POPUP_TYPE) && selected_setting.is_some() && show_balloons;
            let mut column = div().relative().w(px(127.)).flex().flex_col();
            let combo = controls::combo_box(
                "settings-notifications-popup-type",
                popup_type_label(popup_type),
                None,
                127.,
                popup_enabled,
                s,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.notifications_toggle_menu(MENU_POPUP_TYPE, cx);
                }),
            );
            column = column.child(combo);
            if open {
                let mut menu = div()
                    .id("settings-notifications-popup-type-menu")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(29.))
                    .w(px(127.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .occlude();
                for choice in popup_type_choices() {
                    let selected = choice == popup_type;
                    menu = menu.child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-notifications-popup-type-menu-{}",
                                popup_type_key(choice).replace('_', "-")
                            )))
                            .aria_label(popup_type_label(choice))
                            .test_support()
                            .h(px(24.))
                            .w_full()
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .rounded(px(2.))
                            .text_size(px(13.))
                            .text_color(s.text)
                            .cursor_pointer()
                            .when(selected, |this| this.bg(s.row_selected_bg))
                            .when(!selected, |this| {
                                this.hover(|style| style.bg(s.row_hover_bg))
                            })
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.notifications_pick_popup_type(choice, cx);
                            }))
                            .child(popup_type_label(choice)),
                    );
                }
                column = column.child(controls::choice_popup(menu));
            }
            column.into_any_element()
        };
        let show_in_tool_window = selected_setting
            .map(|setting| setting.should_log)
            .unwrap_or(false);
        let play_sound = selected_setting
            .map(|setting| setting.play_sound)
            .unwrap_or(false);
        let group_enabled = selected_setting.is_some();
        let show_tool_row = {
            let weak = weak.clone();
            div()
                .flex()
                .items_center()
                .h(px(16.))
                .child(controls::checkbox_box(
                    "settings-notifications-show-in-tool-window",
                    show_in_tool_window,
                    group_enabled,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.notifications_toggle_group_flag("should_log", cx)
                        });
                    },
                ))
                .child(
                    div()
                        .pl(px(8.))
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(if group_enabled {
                            s.text
                        } else {
                            s.text_disabled
                        })
                        .whitespace_nowrap()
                        .child("在工具窗口中显示"),
                )
        };
        let play_sound_row = {
            let weak = weak.clone();
            div()
                .relative()
                .flex()
                .items_center()
                .h(px(16.))
                .w(px(216.))
                .child(controls::checkbox_box(
                    "settings-notifications-play-sound",
                    play_sound,
                    group_enabled,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.notifications_toggle_group_flag("play_sound", cx)
                        });
                    },
                ))
                .child(
                    div()
                        .pl(px(8.))
                        .w(px(90.))
                        .flex_none()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(if group_enabled {
                            s.text
                        } else {
                            s.text_disabled
                        })
                        .whitespace_nowrap()
                        .child("播放声音"),
                )
                .child(
                    div()
                        .id("settings-notifications-sound-preview")
                        .aria_label("预览声音")
                        .test_support()
                        .size(px(16.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(3.))
                        .cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.notifications_preview_sound(cx);
                        }))
                        .child(
                            crate::api::kit::component::Icon::default()
                                .data(PLAY_SOUND_SVG)
                                .size(px(16.))
                                .text_color(if group_enabled {
                                    s.icon
                                } else {
                                    s.text_disabled
                                }),
                        ),
                )
        };
        let right_panel = div()
            .w(px(216.))
            .flex_none()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(28.))
                    .child(
                        div()
                            .id("settings-notifications-popup-label")
                            .test_support()
                            .w(px(76.))
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .whitespace_nowrap()
                            .child("弹出窗口类型:"),
                    )
                    .child(popup_combo),
            )
            .child(div().pt(px(12.)).child(show_tool_row))
            .child(div().pt(px(13.)).child(play_sound_row));

        // ---------- 不再询问通知 ----------
        let do_not_ask_selected = state.selected_do_not_ask;
        let remove_enabled = do_not_ask_selected.is_some();
        let remove_button = {
            div()
                .id("settings-notifications-do-not-ask-remove")
                .aria_label("移除不再询问通知")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .when(remove_enabled, |this| {
                    this.cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.notifications_remove_do_not_ask(cx);
                        }))
                })
                .child(
                    div().relative().left(px(1.)).w(px(13.)).h(px(13.)).child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(6.))
                            .w(px(13.))
                            .h(px(1.))
                            .bg(if remove_enabled {
                                s.icon
                            } else {
                                disabled_icon_color()
                            }),
                    ),
                )
        };
        let toolbar = div()
            .relative()
            .h(px(24.))
            .w_full()
            .flex_none()
            .child(remove_button);
        let mut do_not_ask_rows = Vec::new();
        for (index, entry) in state.do_not_ask.iter().enumerate() {
            let selected = do_not_ask_selected == Some(index);
            do_not_ask_rows.push(
                div()
                    .id(SharedString::from(format!(
                        "settings-notifications-do-not-ask-{index}"
                    )))
                    .aria_label(entry.clone())
                    .test_support()
                    .h(px(24.))
                    .w_full()
                    .pl(px(8.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .when(selected, |this| this.bg(s.row_selected_bg))
                    .when(!selected, |this| {
                        this.hover(|style| style.bg(s.row_hover_bg))
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.notifications_select_do_not_ask(index, cx);
                    }))
                    .child(entry.clone())
                    .into_any_element(),
            );
        }
        let do_not_ask_box = div()
            .id("settings-notifications-do-not-ask-box")
            .test_support()
            .w(px(596.))
            .h(px(185.))
            .rounded(px(2.))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .child(toolbar)
            .children(do_not_ask_rows);

        div()
            .id("settings-notifications-page")
            .test_support()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(show_balloons_row)
            .child(div().pt(px(13.)).child(system_notifications_row))
            .child(
                div().pt(px(13.)).child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(28.))
                        .child(
                            div()
                                .id("settings-notifications-location-label")
                                .test_support()
                                .w(px(126.))
                                .h(px(28.))
                                .flex()
                                .items_center()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child("通知位置:"),
                        )
                        .child(location_combo),
                ),
            )
            .child(
                div()
                    .pt(px(12.))
                    .flex()
                    .items_start()
                    .gap(px(16.))
                    .child(list_box)
                    .child(right_panel),
            )
            .child(
                div().pt(px(20.)).child(
                    div().h(px(16.)).flex().items_center().child(
                        div()
                            .id("settings-notifications-do-not-ask-label")
                            .test_support()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .whitespace_nowrap()
                            .child("不再询问通知:"),
                    ),
                ),
            )
            .child(div().pt(px(7.)).child(do_not_ask_box))
            .into_any_element()
    }
}

impl OwnedPageState for NotificationsUiState {
    const PAGE_ID: &'static str = "notifications";
    const KEY_PREFIX: &'static str = PREFIX;

    fn is_dirty(&self, _cx: &App) -> bool {
        self.is_dirty()
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.build_updates()
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.mark_saved();
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        self.reload(settings.as_ref());
        cx.notify();
    }

    fn after_apply(
        &mut self,
        application: Option<&Application>,
        _cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.mark_saved();
        if let Some(application) = application {
            self.apply_runtime(application);
        }
        Ok(())
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        self.notifications_page(s, cx)
    }
}

impl SettingsPagesHost {
    pub fn notifications_show_balloons(&self, cx: &App) -> bool {
        self.owned_page_state::<NotificationsUiState>(cx)
            .show_balloons
    }

    pub fn notifications_system_notifications(&self, cx: &App) -> bool {
        self.owned_page_state::<NotificationsUiState>(cx)
            .system_notifications
    }

    pub fn notifications_location<'a>(&self, cx: &'a App) -> &'a str {
        &self.owned_page_state::<NotificationsUiState>(cx).location
    }

    pub fn notifications_selected_group<'a>(&self, cx: &'a App) -> Option<&'a str> {
        self.owned_page_state::<NotificationsUiState>(cx)
            .selected_group
            .as_deref()
    }

    pub fn notifications_group_ids(&self, cx: &App) -> Vec<String> {
        self.owned_page_state::<NotificationsUiState>(cx)
            .groups
            .iter()
            .map(|descriptor| descriptor.id.as_str().to_string())
            .collect()
    }

    pub fn notifications_group_setting(
        &self,
        group_id: &str,
        cx: &App,
    ) -> Option<(NotificationDisplayType, bool, bool)> {
        self.owned_page_state::<NotificationsUiState>(cx)
            .current_groups
            .get(group_id)
            .map(|setting| (setting.display_type, setting.should_log, setting.play_sound))
    }

    pub fn notifications_do_not_ask<'a>(&self, cx: &'a App) -> &'a [String] {
        &self.owned_page_state::<NotificationsUiState>(cx).do_not_ask
    }

    pub fn notifications_is_dirty(&self, cx: &App) -> bool {
        self.owned_page_state::<NotificationsUiState>(cx).is_dirty()
    }
}

#[cfg(target_os = "windows")]
fn preview_sound_beep() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBeep(u_type: u32) -> i32;
    }
    // SAFETY: Win32 MessageBeep 无指针参数、线程安全，0xFFFFFFFF 播放系统默认提示音。
    unsafe {
        MessageBeep(0xFFFF_FFFF);
    }
}

#[cfg(not(target_os = "windows"))]
fn preview_sound_beep() {}
