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
use std::time::Duration;

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, FontWeight, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, WeakEntity, Window, div, img, px,
};
use crate::api::settings::ui::{SettingsView, controls};
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::updater::{UpdateChannel, UpdateState};

use super::owned_page::{OwnedPage, OwnedPageState, show_message};
use super::raw_keys::RawKeySet;
use super::{PageInitContext, SettingsPagesHost};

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

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<UpdatesUiState> {
    OwnedPage::new(cx, |_| {
        let keys = KEYS.into_iter().fold(RawKeySet::new(PREFIX), |keys, key| {
            keys.bool(key, SettingScope::Application, default_value(key))
        });
        let settings = init.settings.clone();
        let _ = keys.register(settings.as_ref());
        let baseline = keys.load_all(settings.as_ref());
        let updater_settings = init
            .application
            .as_ref()
            .map(|application| application.updater().settings())
            .unwrap_or_default();
        let status = init
            .application
            .as_ref()
            .map(|application| application.updater().state())
            .unwrap_or(UpdateState::Idle);
        UpdatesUiState {
            keys,
            settings,
            application: init.application.clone(),
            view: init.view.clone(),
            current: baseline.clone(),
            baseline,
            last_checked: "从不",
            channel: updater_settings.channel,
            baseline_channel: updater_settings.channel,
            auto_download: updater_settings.silent_updates,
            baseline_auto_download: updater_settings.silent_updates,
            status,
            busy: false,
        }
    })
}

/// 更新页草稿状态。
pub(super) struct UpdatesUiState {
    keys: RawKeySet,
    settings: Option<SettingsService>,
    application: Option<Application>,
    view: WeakEntity<SettingsView>,
    current: BTreeMap<String, Value>,
    baseline: BTreeMap<String, Value>,
    last_checked: &'static str,
    channel: UpdateChannel,
    baseline_channel: UpdateChannel,
    auto_download: bool,
    baseline_auto_download: bool,
    status: UpdateState,
    busy: bool,
}

#[derive(Clone, Copy)]
enum UpdateTaskKind {
    Check,
    Download,
}

impl UpdatesUiState {
    fn get(&self, key: &str) -> bool {
        self.current[key] == Value::Bool(true)
    }

    fn toggle(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let value = self.current.get_mut(key).expect("registered update flag");
        *value = Value::Bool(*value != Value::Bool(true));
        cx.notify();
    }

    fn cycle_channel(&mut self, cx: &mut Context<Self>) {
        self.channel = self.channel.next();
        self.baseline_channel = self.channel;
        if let Some(application) = self.application.as_ref()
            && let Err(error) =
                crate::api::settings::ui::operations::set_update_channel(application, self.channel)
        {
            show_message(&self.view, &format!("保存更新频道失败：{error}"), cx);
        }
        cx.notify();
    }

    fn toggle_auto_download(&mut self, cx: &mut Context<Self>) {
        self.auto_download = !self.auto_download;
        self.baseline_auto_download = self.auto_download;
        if let Some(application) = self.application.as_ref()
            && let Err(error) = crate::api::settings::ui::operations::set_silent_updates(
                application,
                self.auto_download,
            )
        {
            show_message(&self.view, &format!("保存自动下载设置失败：{error}"), cx);
        }
        cx.notify();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        crate::api::settings::ui::operations::request_install_and_restart(cx);
    }

    fn check_now(&mut self, cx: &mut Context<Self>) {
        self.start_update_task(cx, UpdateTaskKind::Check);
    }

    fn download_update(&mut self, cx: &mut Context<Self>) {
        self.start_update_task(cx, UpdateTaskKind::Download);
    }

    fn start_update_task(&mut self, cx: &mut Context<Self>, kind: UpdateTaskKind) {
        if self.busy {
            return;
        }
        let Some(application) = self.application.clone() else {
            show_message(&self.view, "未找到更新服务", cx);
            return;
        };
        self.busy = true;
        self.status = match kind {
            UpdateTaskKind::Check => UpdateState::Checking,
            UpdateTaskKind::Download => application.updater().state(),
        };
        if matches!(kind, UpdateTaskKind::Check) {
            self.last_checked = "检查中…";
        }
        cx.notify();
        let updater = (*application.updater()).clone();
        let poll_updater = updater.clone();
        let view = self.view.clone();
        // Completion task: blocking work runs on the background executor and
        // notifications/state updates run back on the foreground thread.
        cx.spawn(async move |weak, cx| {
            let state = cx
                .background_executor()
                .spawn(async move {
                    match kind {
                        UpdateTaskKind::Check => updater.check_and_download(),
                        UpdateTaskKind::Download => updater.download_now(),
                    }
                })
                .await;
            let label = state.label();
            crate::api::settings::ui::operations::handle_update_state(&application, &state);
            let message = match kind {
                UpdateTaskKind::Check => format!("更新检查完成：{label}"),
                UpdateTaskKind::Download => format!("更新下载完成：{label}"),
            };
            let _ = weak.update(cx, |this, cx| {
                this.busy = false;
                this.status = state;
                if matches!(kind, UpdateTaskKind::Check) {
                    this.last_checked = "刚刚";
                }
                show_message(&view, &message, cx);
                cx.notify();
            });
        })
        .detach();
        // Foreground polling keeps progress labels live during a download.
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let snapshot = poll_updater.state();
                let busy = weak
                    .update(cx, |this, cx| {
                        if !this.busy {
                            return false;
                        }
                        if this.status != snapshot {
                            this.status = snapshot;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !busy {
                    break;
                }
            }
        })
        .detach();
    }
}

impl OwnedPageState for UpdatesUiState {
    const PAGE_ID: &'static str = "system-settings.updates";
    const KEY_PREFIX: &'static str = PREFIX;

    fn is_dirty(&self, _cx: &App) -> bool {
        self.current != self.baseline
            || self.channel != self.baseline_channel
            || self.auto_download != self.baseline_auto_download
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.keys.build_updates(&self.current, &self.baseline)
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.baseline.clone_from(&self.current);
    }

    fn after_apply(
        &mut self,
        application: Option<&Application>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(application) = application {
            let check_ide = self.get("check_ide_updates");
            crate::api::settings::ui::operations::set_check_on_startup(application, check_ide)?;
        }
        self.mark_saved(cx);
        Ok(())
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.current = self.keys.load_all(self.settings.as_ref());
        self.baseline.clone_from(&self.current);
        if let Some(application) = self.application.as_ref() {
            let settings = application.updater().settings();
            self.channel = settings.channel;
            self.baseline_channel = settings.channel;
            self.auto_download = settings.silent_updates;
            self.baseline_auto_download = settings.silent_updates;
        }
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let check_ide = self.get("check_ide_updates");
        let check_plugins = self.get("check_plugin_updates");
        let auto_update = self.get("plugins_auto_update");
        let show_whats_new = self.get("show_whats_new");
        let check_jdk = self.get("check_jdk_updates");
        let remove_jdks = self.get("remove_outdated_jdks");
        let weak = cx.weak_entity();
        let channel_text = format!("更新频道: {}", self.channel.label());
        let status_text = if self.busy && matches!(self.status, UpdateState::Idle) {
            "正在处理更新…".to_string()
        } else {
            self.status.label()
        };
        let can_download = !self.busy && matches!(self.status, UpdateState::Available { .. });
        let can_install = !self.busy && matches!(self.status, UpdateState::ReadyToInstall { .. });
        let downloading = self.busy && matches!(self.status, UpdateState::Downloading { .. });

        let version = self
            .application
            .as_ref()
            .map(|app| app.updater().current_version());
        let current_version =
            keyide_platform::updater::display_version(version.as_deref().unwrap_or("—"));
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
                    .child(format!("当前版本: KeyIDE {current_version}")),
            )
            .child(controls::secondary_text(
                "settings-updates-build",
                "Community",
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
                            let _ = weak.update(cx, |this, cx| this.toggle(key, cx));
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
                channel_text,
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

        let last_checked_text = format!("上次检查: {}", self.last_checked);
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
                cx.listener(|this, _: &ClickEvent, _, cx| this.check_now(cx)),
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
                                let message = super::tr(cx, "settings.updates.toolbox_line");
                                show_message(&this.view, message.as_ref(), cx);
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
            .child(
                div()
                    .pt(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("settings-updates-status-row")
                            .test_support()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(controls::outline_button(
                                "settings-updates-channel",
                                format!("切换频道: {}", self.channel.label()),
                                176.,
                                !self.busy,
                                s,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.cycle_channel(cx)),
                            ))
                            .child({
                                let weak_auto = weak.clone();
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(controls::checkbox_box(
                                        "settings-updates-auto-download",
                                        self.auto_download,
                                        !self.busy,
                                        s,
                                        move |_: &ClickEvent, _, cx| {
                                            let _ = weak_auto.update(cx, |this, cx| {
                                                this.toggle_auto_download(cx)
                                            });
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .line_height(px(16.))
                                            .text_color(s.text)
                                            .whitespace_nowrap()
                                            .child("自动下载更新"),
                                    )
                            }),
                    )
                    .child(
                        div()
                            .id("settings-updates-status")
                            .aria_label(status_text.clone())
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .child(status_text),
                    )
                    .when(can_download || can_install || downloading, |block| {
                        block.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .when(can_download, |row| {
                                    row.child(controls::outline_button(
                                        "settings-updates-download",
                                        "下载更新(&D)",
                                        147.,
                                        true,
                                        s,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.download_update(cx)
                                        }),
                                    ))
                                })
                                .when(can_install, |row| {
                                    row.child(controls::outline_button(
                                        "settings-updates-install",
                                        "安装并重启(&I)",
                                        147.,
                                        true,
                                        s,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.install_update(cx)
                                        }),
                                    ))
                                }),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl SettingsPagesHost {
    pub fn updates_value(&self, key: &str, cx: &App) -> Option<bool> {
        self.owned_page_state::<UpdatesUiState>(cx)
            .current
            .get(key)
            .and_then(Value::as_bool)
    }

    pub fn updates_is_dirty(&self, cx: &App) -> bool {
        self.owned_page_state::<UpdatesUiState>(cx).is_dirty(cx)
    }
}
