//! 停靠工具窗口布局入口（F-6）：真源与算法已迁入 `keyide_ui::api::tool_windows::dock`。
//! 根包只保留薄 re-export；组合根/测试通过显式 `HostWindowId` 访问布局状态。

#[allow(unused_imports)]
pub use keyide_ui::api::tool_windows::dock::layout_state::{
    SavedToolWindowState, ToolWindowState, anchor_of_for, apply_move, default_states,
    default_visible_in_group, group_contributions, group_entries_for, install_default_layout_for,
    install_layout_for, is_split_for, is_visible_for, layout_from_area, move_tool_window_for,
    rail_slots_for, restore_layout_for, saved_snapshot_entries, saved_snapshot_for, set_hidden_for,
    show_in_group_for,
};

#[cfg(test)]
mod tests;
