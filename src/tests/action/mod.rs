//! 动作系统组合根薄出口（F-4）：内核/载体/键位/命令面板/展开菜单已迁入 `keyide_ui::api::actions`；
//! 产品动作目录由产品包 `action_catalog` 提供，本文件仅保留根包兼容出口与默认目录兜底。

pub mod carrier;
pub mod catalog;
pub mod expanded_menu;
pub mod keymap;
pub mod menu_tree;
pub mod palette;
pub mod rules;
pub mod search;
pub mod state;
pub mod tree;
pub mod views;

#[allow(unused_imports)] // 根包过渡期薄出口
pub use keyide_ui::api::actions::kernel::{
    ACTION_EP, ActionContext, ActionId, ActionRegistry, Entry, EntryAvailability, Group,
    InvokePluginAction, Kind, Member, Place, Presentation, Unimplemented, contribute_plugin_action,
    declare_extensions, present,
};

use keyide_ui::api::kit::App;

/// 建动作表：产品未安装目录提供者时以 IDEA 默认目录兜底（兼容独立测试），再委托通用内核。
pub fn install(cx: &mut App) {
    keyide_product_idea::action_catalog::install_if_missing(cx);
    keyide_ui::api::actions::kernel::install(cx);
}

/// 运行时插件启停/崩溃后重建动作表。
#[allow(dead_code)]
pub fn refresh_application_actions(cx: &mut App) {
    keyide_product_idea::action_catalog::install_if_missing(cx);
    keyide_ui::api::actions::kernel::refresh_application_actions(cx);
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
