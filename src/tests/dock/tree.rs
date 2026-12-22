//! 项目树面板（UIF-7 阶段 3aa 起迁入 `keyide_ui::api::panels::tree`；F-10 产品图标投影归
//! `keyide_product_idea::tree_panel`；根包保留薄出口与测试）。

#[allow(unused_imports)]
pub use keyide_ui::api::panels::tree::ProjectTreePanel;

#[allow(unused_imports)]
pub(crate) use keyide_product_idea::tree_panel::{
    RUST_FILE_COLOR, art, file_icon_for_path, file_type_icon_for,
};

#[cfg(test)]
mod tests;
