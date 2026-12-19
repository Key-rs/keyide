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

#[allow(unused_imports)]
pub use keyide_ui::actions::builtin::{
    FocusToolWindow, HideToolWindow, OpenToolwindowMenu, ResetToolWindowLayoutAction,
};
#[allow(unused_imports)]
pub use keyide_ui::tool_windows::dock::{Click, ToolwindowMenuAnchor, click_semantics};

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
