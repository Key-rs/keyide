//! 设置入口菜单薄出口（F-10 起产品菜单数据与渲染位于 `keyide_product_idea::settings_entry_menu`）。

#[allow(unused_imports)]
pub use keyide_product_idea::settings_entry_menu::*;
#[allow(unused_imports)]
pub use keyide_ui::api::settings::entry_menu::*;

#[cfg(test)]
use gpui_kit::{App, Context, Window, px};

#[cfg(test)]
mod tests;
