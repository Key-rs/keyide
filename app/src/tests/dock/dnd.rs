//! 停靠区拖拽入口（F-6）：实现已迁入 `keyide_ui::api::tool_windows::dock::dnd`。

#[allow(unused_imports)]
pub use keyide_ui::api::tool_windows::dock::dnd::{
    DropTarget, ToolWindowDrag, ToolWindowDragPreview, clear_feedback, clear_group_bounds,
    clear_placement_bounds, clear_stale_feedback, commit_move, drag_offset, drop_label, feedback,
    pane_drop_target, rail_drop_target, record_group_bounds, region_highlight, set_drag_offset,
    set_feedback, target_bounds, tooltip, update_pane_feedback, update_rail_section_feedback,
};

#[cfg(test)]
mod tests;
