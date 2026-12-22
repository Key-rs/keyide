//! 产品设置 schema 注册：安装产品默认调试适配器并注册全部设置 schema。

pub use keyide_ui::api::settings::schema::*;

use keyide_platform::Application;
use keyide_platform::settings::SettingsError;

/// 幂等注册全部产品设置 schema（同时安装产品默认调试适配器）。
pub fn register(application: &Application) -> Result<(), SettingsError> {
    keyide_ui::api::settings::schema::install_default_debug_adapter(
        crate::product_conventions::gdb_adapter_config(),
    );
    keyide_ui::api::settings::schema::register_schema(application)
}
