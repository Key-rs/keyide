//! 设置页贡献（P1）：扩展点与元数据注册；设置对话框 UI 留给后续切片。
//!
//! 插件在 `Plugin::contribute` 里经 [`contribute`] 贡献设置页；本轮没有设置界面，
//! 只保留产品侧扩展点与查询入口，供假插件验收和后续 Settings UI 消费。

use keyide_platform::Application;
use keyide_platform::extensions::{ExtensionArea, ExtensionEntry, ExtensionError, ExtensionPoint};
use keyide_platform::plugin::PluginHost;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsPageContribution {
    pub id: &'static str,
    pub title: &'static str,
}

#[allow(dead_code)] // P1 验收（假插件）与后续设置 UI 使用。
impl SettingsPageContribution {
    pub const fn new(id: &'static str, title: &'static str) -> Self {
        Self { id, title }
    }
}

/// 产品侧设置页扩展点（应用级）。
pub const SETTINGS_PAGE_EP: ExtensionPoint<SettingsPageContribution> =
    ExtensionPoint::new("keyide.settingsPage", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&SETTINGS_PAGE_EP)
}

/// 插件宿主写设置页贡献的入口。P1 验收使用，设置 UI 落地后由界面读取。
#[allow(dead_code)]
pub fn contribute(host: &mut PluginHost<'_>, page: SettingsPageContribution) {
    host.register_extension(&SETTINGS_PAGE_EP, 0, page);
}

/// 当前应用的设置页列表（按贡献排序）。P1 由测试/后续设置 UI 读取。
#[allow(dead_code)]
pub fn pages(application: &Application) -> Vec<ExtensionEntry<SettingsPageContribution>> {
    application.extensions().items(&SETTINGS_PAGE_EP)
}
