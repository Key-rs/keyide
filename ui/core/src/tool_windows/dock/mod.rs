//! 停靠区/工具窗口布局迁移目标模块（F-6）：布局真源、停靠默认布局、拖拽、定位、
//! 皮肤与面板工厂桥接。布局状态始终按显式 `HostWindowId` 隔离。

use gpui_kit::{Global, Window};
use keyide_platform::ui::host::HostWindowId;

pub mod dnd;
pub mod layout;
pub mod layout_state;
pub mod locator;
pub mod panels;
pub mod persistence;
pub mod skin;

pub use layout_state::{
    SavedToolWindowState, ToolWindowState, anchor_of_for, apply_move, default_states,
    default_visible_in_group, group_contributions, group_entries_for, install_default_layout_for,
    install_layout_for, is_split_for, is_visible_for, layout_from_area, move_tool_window_for,
    rail_slots_for, restore_layout_for, saved_snapshot_entries, saved_snapshot_for, set_hidden_for,
    show_in_group_for,
};

/// 当前 gpui 窗口在停靠布局真源中的显式窗口标识。
pub fn window_id(window: &Window) -> HostWindowId {
    HostWindowId::new(window.window_handle().window_id().as_u64())
}

/// 工具窗 `⋮` 菜单锚点（窗口逻辑坐标）：发出动作前由点击处写入。
#[derive(Clone, Copy, Debug, Default)]
pub struct ToolwindowMenuAnchor {
    pub x: f32,
    pub y: f32,
}

impl Global for ToolwindowMenuAnchor {}

/// 用户点竖条按钮（或按快捷键）时应当发生的事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// 工具窗口当前已显示 → 隐藏它（竖条按钮保留）。
    Hide,
    /// 未显示 → 展开所在侧栏、显示并聚焦它。
    Show,
}

/// 已经正看着这块工具窗口 → 隐藏；否则显示并聚焦。
pub const fn click_semantics(shown: bool) -> Click {
    if shown { Click::Hide } else { Click::Show }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_on_the_shown_panel_hides_it() {
        assert_eq!(click_semantics(true), Click::Hide);
    }

    #[test]
    fn clicking_a_hidden_or_inactive_panel_shows_it() {
        assert_eq!(click_semantics(false), Click::Show);
    }
}
