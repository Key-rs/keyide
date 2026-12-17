//! 停靠布局：面板契约、默认布局、存档读写、面板身份反查。
//!
//! 子模块各对一个变更理由负责，依赖方向是 `layout → panels`、`layout → persistence`、
//! `locator → layout`，不得反向，也不得引用 `workspace` 或 `chrome`。

pub mod commit;
pub mod debug;
pub mod diff;
pub mod editor;
pub mod layout;
pub mod locator;
pub mod panels;
pub mod persistence;
pub mod run;
pub mod skin;
pub mod structure;
pub mod targets;
pub mod terminal;
#[cfg(test)]
pub(crate) mod test_harness;
pub mod tree;

use gpui_kit::Action;

use crate::plugin::PanelName;

/// 打开并聚焦某一块工具窗口面板；点的正是当前显示的那一块时收起所在侧栏。
///
/// 竖条按钮与 `alt-1` / `alt-7` / `alt-f12` 是同一个动作的两个入口，处理逻辑只写在
/// `Workspace` 一处（CONVENTIONS.md §2）。面板身份按实时布局反查，见 [`locator`]。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = dock, no_json)]
pub struct FocusToolWindow(pub PanelName);

/// 用户点竖条按钮（或按快捷键）时应当发生的事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// 展开所在侧栏并聚焦这一块面板。
    Activate,
    /// 已经正看着它，再点就收起。
    Collapse,
}

/// CLion 的语义：侧栏已展开**且**点的就是当前激活的那一块 → 收起；其余一律展开并聚焦。
///
/// 竖条只负责画和发 [`FocusToolWindow`]，判定放在这一层，快捷键入口才能共用同一条规则。
pub const fn click_semantics(dock_open: bool, panel_active: bool) -> Click {
    if dock_open && panel_active {
        Click::Collapse
    } else {
        Click::Activate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_on_the_open_panel_closes_the_strip() {
        assert_eq!(click_semantics(true, true), Click::Collapse);
    }

    #[test]
    fn clicking_a_hidden_or_inactive_panel_shows_it() {
        assert_eq!(click_semantics(false, false), Click::Activate);
        assert_eq!(click_semantics(false, true), Click::Activate);
        assert_eq!(click_semantics(true, false), Click::Activate);
    }
}
