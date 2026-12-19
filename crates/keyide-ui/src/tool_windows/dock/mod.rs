//! 停靠区/工具窗口布局迁移目标模块（F-6）。

pub mod layout_state;
pub mod persistence;

pub use layout_state::{
    SavedToolWindowState, ToolWindowState, anchor_of_for, apply_move, default_states,
    default_visible_in_group, group_contributions, group_entries_for, install_default_layout_for,
    install_layout_for, is_split_for, is_visible_for, layout_from_area, move_tool_window_for,
    rail_slots_for, restore_layout_for, saved_snapshot_entries, saved_snapshot_for, set_hidden_for,
    show_in_group_for,
};
