//! 设置页 / Configurable 框架（INF-P1.5c 起实现在 `keyide_platform::settings_pages`）。
//!
//! 产品侧仅重导出平台契约，保留既有 `crate::settings_pages::*` 调用点；设置窗口与
//! 分类树消费插件的页面描述与 schema 字段。

#[allow(unused_imports)] // 保留既有设置页调用点（生产/测试/后续插件共用）。
pub use keyide_platform::settings_pages::{
    Configurable, SETTINGS_PAGE_EP, SettingsField, SettingsFieldKind, SettingsPageContribution,
    SettingsReset, SettingsValidator, contribute, declare_extensions, page, pages,
};
