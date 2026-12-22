//! 设置窗口「更新」页（`system-settings.updates`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `UpdateSettingsConfigurable.kt`（`_ref/intellij-community`）与
//! `UpdateOptions.kt` 默认值（isCheckNeeded/isPluginsCheckNeeded/isShowWhatsNewEditor=true），
//! 以及 Java 插件 `UpdateSettingsUIProvider` 扩展的 JDK 更新两项。布局对照
//! `.scratch/idea-ref/settings/system-settings.updates.png`（884×692，Islands Dark）：
//! 顶部当前版本行 y88；一级复选框 x272 盒 16px + 标签 x296（y122/151/303/332）；
//! 子项缩进 24px（x296 盒 + 标签 x320，y180/361）；“自动更新插件”说明两行槽位；
//! 检查更新按钮 (272,255) 147×28 + 上次检查文案；分隔线 y404 x272..867 #33353B；
//! 推荐 Toolbox App 40×40 图标 + 标题/两行说明（x322）。频道选择采用 IDEA 参考的
//! EAP 锁定态提示（`updates.settings.channel.locked`）。

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::api::design::Settings;
use crate::api::kit::{
    AnyElement, ClickEvent, Context, FontWeight, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, img, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("system-settings.updates");

const KEYS: [&str; 6] = [
    "check_ide_updates",
    "check_plugin_updates",
    "plugins_auto_update",
    "show_whats_new",
    "check_jdk_updates",
    "remove_outdated_jdks",
];

fn default_value(key: &str) -> bool {
    match key {
        "remove_outdated_jdks" => false,
        // UpdateOptions：isCheckNeeded / isPluginsCheckNeeded / isShowWhatsNewEditor = true；
        // 截图默认“自动更新插件”勾选（monolith 自动启用）。
        _ => true,
    }
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in KEYS {
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            Value::Bool(default_value(key)),
            |value| {
                if value.is_boolean() {
                    Ok(())
                } else {
                    Err("需要布尔值".to_string())
                }
            },
        );
    }
}

/// 更新页草稿状态。
pub(super) struct UpdatesUiState {
    current: BTreeMap<&'static str, bool>,
    baseline: BTreeMap<&'static str, bool>,
    last_checked: String,
}

impl UpdatesUiState {
    pub(super) fn new(
        _application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let mut values = BTreeMap::new();
        for key in KEYS {
            let mut value = default_value(key);
            if let Some(settings) = settings
                && let Ok(Value::Bool(stored)) = settings.get_raw(&storage_key(key))
            {
                value = stored;
            }
            values.insert(key, value);
        }
        Self {
            current: values.clone(),
            baseline: values,
            last_checked: "从不".to_string(),
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.current != self.baseline
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        for key in KEYS {
            if self.current.get(key) != self.baseline.get(key) {
                updates.push((
                    storage_key(key),
                    SettingScope::Application,
                    Value::Bool(self.current.get(key).copied().unwrap_or(false)),
                ));
            }
        }
        updates
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline = self.current.clone();
    }

    pub(super) fn reload(&mut self, settings: Option<&SettingsService>) {
        let mut values = BTreeMap::new();
        for key in KEYS {
            let mut value = default_value(key);
            if let Some(settings) = settings
                && let Ok(Value::Bool(stored)) = settings.get_raw(&storage_key(key))
            {
                value = stored;
            }
            values.insert(key, value);
        }
        self.current = values.clone();
        self.baseline = values;
    }

    fn get(&self, key: &str) -> bool {
        KEYS.iter()
            .find(|candidate| **candidate == key)
            .and_then(|key| self.current.get(key).copied())
            .unwrap_or(false)
    }

    fn set(&mut self, key: &'static str, value: bool) {
        self.current.insert(key, value);
    }
}

impl SettingsPagesHost {
    pub(super) fn updates_init(
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> UpdatesUiState {
        UpdatesUiState::new(application, settings)
    }

    fn updates_toggle(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let next = !self.updates_ui.get(key);
        self.updates_ui.set(key, next);
        cx.notify();
    }

    fn updates_check_now(&mut self, cx: &mut Context<Self>) {
        let label = self
            .application
            .as_ref()
            .map(|application| application.updater().check_now().label())
            .unwrap_or_else(|| "未找到更新服务".to_string());
        self.updates_ui.last_checked = "刚刚".to_string();
        let message = format!("更新检查完成：{label}");
        let _ = self.view.update(cx, |view, cx| {
            view.set_message(Some(message), false);
            cx.notify();
        });
        cx.notify();
    }

    pub(super) fn updates_discard(&mut self, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.updates_ui.reload(settings.as_ref());
        cx.notify();
    }

    pub fn updates_value(&self, key: &str) -> Option<bool> {
        KEYS.contains(&key).then(|| self.updates_ui.get(key))
    }

    pub fn updates_is_dirty(&self) -> bool {
        self.updates_ui.is_dirty()
    }

    pub(super) fn updates_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.updates_ui;
        let check_ide = state.get("check_ide_updates");
        let check_plugins = state.get("check_plugin_updates");
        let auto_update = state.get("plugins_auto_update");
        let show_whats_new = state.get("show_whats_new");
        let check_jdk = state.get("check_jdk_updates");
        let remove_jdks = state.get("remove_outdated_jdks");
        let last_checked = state.last_checked.clone();
        let weak = cx.weak_entity();

        let version_row = div()
            .id("settings-updates-version")
            .test_support()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child(format!("当前版本: keyide {}", env!("CARGO_PKG_VERSION"))),
            )
            .child(controls::secondary_text(
                "settings-updates-build",
                "Community 快照 · 2026-12-21",
                s,
            ));

        let checkbox_row =
            |id: &'static str, key: &'static str, label: &'static str, checked: bool| {
                let weak = weak.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(controls::checkbox_box(
                        id,
                        checked,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.updates_toggle(key, cx));
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .whitespace_nowrap()
                            .child(label),
                    )
            };

        let check_ide_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(15.))
            .child(checkbox_row(
                "settings-updates-check-ide",
                "check_ide_updates",
                "检查 IDE 更新",
                check_ide,
            ))
            .child(controls::secondary_text(
                "settings-updates-channel-locked",
                "EAP 版本只能通过 EAP 通道更新",
                s,
            ));

        let plugins_row = checkbox_row(
            "settings-updates-check-plugins",
            "check_plugin_updates",
            "检查插件更新",
            check_plugins,
        );

        let auto_update_block = div()
            .pl(px(24.))
            .flex()
            .flex_col()
            .child(checkbox_row(
                "settings-updates-plugins-auto-update",
                "plugins_auto_update",
                "自动更新插件",
                auto_update,
            ))
            .child(
                div()
                    .pt(px(9.))
                    .pl(px(24.))
                    .h(px(39.))
                    .child(controls::secondary_text(
                        "settings-updates-plugins-auto-update-desc",
                        "更新将在后台下载并在重启后自动应用",
                        s,
                    )),
            );

        let last_checked_text = format!("上次检查: {last_checked}");
        let check_now_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .gap(px(17.))
            .child(controls::outline_button(
                "settings-updates-check-now",
                "检查更新(&C)…",
                147.,
                true,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| this.updates_check_now(cx)),
            ))
            .child(
                div()
                    .id("settings-updates-last-checked")
                    .aria_label(last_checked_text.clone())
                    .test_support()
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(s.text_secondary)
                    .child(last_checked_text),
            );

        let whats_new_row = checkbox_row(
            "settings-updates-show-whats-new",
            "show_whats_new",
            "IDE 更新后在编辑器中显示新功能",
            show_whats_new,
        );

        let jdk_row = checkbox_row(
            "settings-updates-check-jdk",
            "check_jdk_updates",
            "检查 JDK 更新",
            check_jdk,
        );

        let remove_jdk_row = div().pl(px(24.)).child(checkbox_row(
            "settings-updates-remove-outdated-jdks",
            "remove_outdated_jdks",
            "更新后自动删除旧 JDK",
            remove_jdks,
        ));

        let promo_text = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(18.))
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(s.text)
                            .child("我们推荐"),
                    )
                    .child(
                        div()
                            .id("settings-updates-promo-link")
                            .aria_label("Toolbox App")
                            .test_support()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(s.link)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.view_message(
                                    super::tr(cx, "settings.updates.toolbox_line").as_ref(),
                                    cx,
                                )
                            }))
                            .child("Toolbox App")
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(12.))
                                    .text_color(s.link)
                                    .child("↗"),
                            ),
                    ),
            )
            .child(
                div()
                    .pt(px(3.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(s.text)
                            .child("自动获取更新，一键打开您的项目，"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(s.text)
                            .child(super::tr(cx, "settings.updates.promo_line").to_string()),
                    ),
            );
        let promo_row = div()
            .id("settings-updates-promo")
            .test_support()
            .flex()
            .items_start()
            .gap(px(10.))
            .child(
                div()
                    .id("settings-updates-promo-icon")
                    .test_support()
                    .flex_none()
                    .child(
                        img(Arc::new(Image::from_bytes(
                            ImageFormat::Svg,
                            crate::api::design::current_icon(cx, "toolbox").to_vec(),
                        )))
                        .size(px(40.)),
                    ),
            )
            .child(promo_text);

        div()
            .id("settings-updates-page")
            .test_support()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(version_row)
            .child(div().pt(px(21.)).child(check_ide_row))
            .child(div().pt(px(13.)).child(plugins_row))
            .child(div().pt(px(13.)).child(auto_update_block))
            .child(div().pt(px(20.)).child(check_now_row))
            .child(div().pt(px(20.)).child(whats_new_row))
            .child(div().pt(px(13.)).child(jdk_row))
            .child(div().pt(px(13.)).child(remove_jdk_row))
            .child(
                div().pt(px(27.)).w_full().child(
                    div()
                        .id("settings-updates-divider")
                        .test_support()
                        .h(px(1.))
                        .w_full()
                        .bg(s.menu_border),
                ),
            )
            .child(div().pt(px(12.)).child(promo_row))
            .into_any_element()
    }
}
