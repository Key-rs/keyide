//! 停靠布局：面板契约、默认布局、存档读写、面板身份反查。
//!
//! 子模块各对一个变更理由负责，依赖方向是 `layout → panels`、`layout → persistence`、
//! `locator → layout`，不得反向，也不得引用 `workspace` 或 `chrome`。

pub mod build;
pub mod commit;
pub mod debug;
pub mod diff;
pub mod dnd;
pub mod editor;
pub(crate) mod editor_popups;
pub mod layout;
pub mod locator;
pub mod notifications;
pub mod panels;
pub mod persistence;
pub mod problems;
pub mod run;
pub mod skin;
pub mod structure;
pub mod targets;
pub mod terminal;
#[cfg(test)]
pub(crate) mod test_harness;
pub mod tool_windows;
pub mod tree;

use gpui_kit::Global;

pub use keyide_ui::actions::builtin::{
    FocusToolWindow, HideToolWindow, OpenToolwindowMenu, ResetToolWindowLayoutAction,
};

/// `OpenToolwindowMenu` 的锚点（窗口逻辑坐标）：发出动作前由点击处写入。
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

/// IDEA 的语义：已经正看着这块工具窗口 → 隐藏；否则显示并聚焦。
///
/// 竖条只负责画和发 [`FocusToolWindow`]，判定放在这一层，快捷键入口才能共用同一条规则。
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
