//! 设置窗口「Backup and Sync」页（`backup-sync`，IDE 自有非 VCS 页，默认未登录态）。
//!
//! 规格与源码依据（只读参考）：
//! - `_ref/intellij-community/platform/settings-sync-core/` 的 `SettingsSyncConfigurable.kt`：
//!   默认 `SettingsSyncSettings.State.syncEnabled = false`、`userAccountsList` 为空、
//!   `hasMultipleProviders = false`，因此页面仅显示 `settings.sync.info.message` 说明行与
//!   `config.button.login` 登录按钮；`intellij.settingsSync.core.xml` 注册为
//!   `applicationConfigurable id="settings.sync"`、`groupId="root"`、`groupWeight="5"`；
//! - 本机 `localization-zh.jar` 的 `messages/SettingsSyncBundle.properties`：
//!   `settings.sync.info.message` = `同步 UI、代码和系统设置、按键映射、插件和工具。`，
//!   `config.button.login` = `使用 JetBrains Account 登录…`（末尾 U+2026）；
//! - 布局对照 `.scratch/idea-ref/settings/idea-settings-backup.png`（884×692，Islands Dark，
//!   页面原点 (272,85)、596×540）：说明行容器相对页 `(0,1,596,17)`（13px/17 行高，墨迹
//!   y88..100），登录按钮相对 `(0,29,207,28)`（1px 边框、圆角 4、13px 居中文本，无图标）。
//!   该参考图为旧灰化色板（`#161718/#86878B/#2E3034`）；本页按当前活动态主题令牌渲染
//!   （页面由壳提供 `s.content_bg`，说明文字 `s.text_secondary`，登录按钮由
//!   `controls::outline_button` 使用 `s.input_border`/`s.text`），与其它已完成设置页一致。
//!
//! 未接线边界（按源码 §1.4 的本地/网络划分）：
//! - 登录走 JetBrains 账号与网络（源码 `RemoteCommunicatorHolder`/`SettingsSyncAuthService`，
//!   本机 OSS 还需安装 marketplace 插件），keyide 尚无 SettingsSync 后端/账号服务；点击登录
//!   按钮只显示可见未接线提示并记录一次点击状态，不写用户/同步状态、不联网、不伪造登录
//!   成功、不渲染启用复选框/用户下拉/同步类别/跨 IDE 选项/禁用与错误对话框；
//! - 默认未登录页没有可编辑字段：不注册任何持久化 key，`is_dirty` 恒 false，
//!   `build_updates` 恒空，Apply/Reset/Cancel 不产生配置写入；
//! - 本页无图标，不复制任何 JVM 图标资产。

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::InputState;
use keyide_ui::api::kit::{
    AnyElement, App, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const INFO_TOP: f32 = 1.;
const INFO_TEXT: &str = "同步 UI、代码和系统设置、按键映射、插件和工具。";

const LOGIN_TOP: f32 = 29.;
const LOGIN_WIDTH: f32 = 207.;
const LOGIN_HEIGHT: f32 = 28.;
const LOGIN_TEXT: &str = "使用 JetBrains Account 登录…";
/// 未接线提示（测试/宿主可经 `settings-message` 观察）。
const LOGIN_UNWIRED_MESSAGE: &str = "Backup and Sync 登录未接线";

/// Backup and Sync 页草稿状态。
///
/// 默认未登录页没有可编辑字段与持久化状态；只记录登录按钮是否被点击（测试观察用，
/// 不落盘、不代表登录态）。
pub(super) struct BackupSyncUiState {
    login_clicked: bool,
}

impl BackupSyncUiState {
    pub(super) fn new(
        _settings: Option<&SettingsService>,
        _window: &mut Window,
        _cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        Self {
            login_clicked: false,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        Vec::new()
    }

    pub(super) fn is_dirty(&self, _cx: &App) -> bool {
        false
    }

    pub(super) fn validate(&self, _cx: &App) -> Result<(), String> {
        Ok(())
    }

    pub(super) fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        Vec::new()
    }

    pub(super) fn mark_saved(&mut self, _cx: &App) {}

    pub(super) fn reload(
        &mut self,
        _settings: Option<&SettingsService>,
        _window: &mut Window,
        _cx: &mut Context<IdeaSettingsPages>,
    ) {
        self.login_clicked = false;
    }
}

pub(super) fn watch_inputs(
    _state: &BackupSyncUiState,
    _cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    Vec::new()
}

impl IdeaSettingsPages {
    pub(super) fn backup_sync_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> BackupSyncUiState {
        BackupSyncUiState::new(settings, window, cx)
    }

    pub(super) fn backup_sync_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.backup_sync_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn backup_sync_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.backup_sync_ui.build_updates(cx)
    }

    pub(super) fn backup_sync_mark_saved(&mut self, cx: &App) {
        self.backup_sync_ui.mark_saved(cx);
    }

    pub fn backup_sync_dirty(&self, cx: &App) -> bool {
        self.backup_sync_ui.is_dirty(cx)
    }

    pub fn backup_sync_validate(&self, cx: &App) -> Result<(), String> {
        self.backup_sync_ui.validate(cx)
    }

    /// 测试/宿主观察：登录按钮是否被点击过（未接线，不代表登录态）。
    pub fn backup_sync_login_clicked(&self) -> bool {
        self.backup_sync_ui.login_clicked
    }

    fn backup_sync_trigger_login(&mut self, cx: &mut Context<Self>) {
        self.backup_sync_ui.login_clicked = true;
        self.view_message(LOGIN_UNWIRED_MESSAGE, cx);
    }

    pub(super) fn backup_sync_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let info = div()
            .id("settings-backup-sync-info")
            .aria_label(INFO_TEXT)
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(INFO_TOP))
            .w(px(PAGE_WIDTH))
            .text_size(px(13.))
            .line_height(px(17.))
            .text_color(s.text_secondary)
            .child(INFO_TEXT);

        let login = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(0.))
                .top(px(LOGIN_TOP))
                .w(px(LOGIN_WIDTH))
                .h(px(LOGIN_HEIGHT))
                .child(controls::outline_button(
                    "settings-backup-sync-login",
                    LOGIN_TEXT,
                    LOGIN_WIDTH,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.backup_sync_trigger_login(cx);
                        });
                    },
                ))
        };

        div()
            .id("settings-backup-sync-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(info)
            .child(login)
            .into_any_element()
    }
}
