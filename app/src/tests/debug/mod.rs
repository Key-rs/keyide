//! 调试运行时薄出口（F-8.2 起实现位于 `keyide_ui::api::runtime::debug`）。

use keyide_platform::debugger::DebugAdapterConfig;

#[allow(unused_imports)]
pub use keyide_ui::api::runtime::debug::{DebugBreakpoints, DebugRuntime, DebugStatus};
#[allow(unused_imports)]
pub use keyide_ui::api::settings::schema::DEBUG_ADAPTER_KEY;

/// 产品默认调试适配器配置（GDB DAP；属于 IDEA 参考产品，不放在平台/通用层默认里）。
pub(crate) fn default_debug_adapter_config() -> DebugAdapterConfig {
    crate::product_conventions::gdb_adapter_config()
}

#[cfg(test)]
mod preferences_tests;
#[cfg(test)]
mod tests;
