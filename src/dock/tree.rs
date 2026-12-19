//! 项目树面板（UIF-7 阶段 3aa 起迁入 `keyide_ui::panels::tree`；根包保留薄出口与测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_ui::panels::tree::ProjectTreePanel;

#[allow(unused_imports)]
pub(crate) use crate::tree_panel_service::{
    RUST_FILE_COLOR, art, file_icon_for_path, file_type_icon_for,
};

#[cfg(test)]
mod tests;
