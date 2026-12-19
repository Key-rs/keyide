//! 工作区会话薄出口（F-8.2 起会话实体/读取入口位于 `keyide_ui::runtime::workspace`）。
//!
//! 根包仅保留面板数据服务装配（各面板投影服务仍为组合根适配器）。

use gpui_kit::App;

pub(crate) use keyide_ui::runtime::workspace::WorkspaceSession as Session;
#[allow(unused_imports)]
pub use keyide_ui::runtime::workspace::{
    WorkspaceSession, build, debug, editor, import, index, language, notifications, run,
    task_status, terminal, tests, tree, vcs,
};

pub(crate) fn install_services(cx: &mut App, session: &Session) {
    keyide_ui::panels::register_panel_service(cx, session.editor.clone());
    keyide_ui::panels::register_panel_service(cx, session.tree.clone());
    keyide_ui::panels::register_panel_service(cx, session.index.clone());
    keyide_ui::panels::register_panel_service(cx, session.language.clone());
    keyide_ui::panels::register_panel_service(cx, session.import.clone());
    keyide_ui::panels::register_panel_service(cx, session.build.clone());
    keyide_ui::panels::register_panel_service(cx, session.run.clone());
    keyide_ui::panels::register_panel_service(cx, session.debug.clone());
    keyide_ui::panels::register_panel_service(cx, session.vcs.clone());
    keyide_ui::panels::register_panel_service(cx, session.tests.clone());
    keyide_ui::panels::register_panel_service(cx, session.terminal.clone());
    keyide_ui::panels::register_panel_service(cx, session.task_status.clone());
    keyide_ui::panels::register_panel_service(cx, session.notifications.clone());
    crate::targets_service::install(cx, session.import.clone(), session.build.clone());
    crate::console_services::install(cx, session.run.clone(), session.build.clone());
    crate::editor_panel_services::install(cx, session.editor.clone());
    crate::debug_panel_service::install(cx, session.debug.clone());
    crate::tree_panel_service::install(cx, session.tree.clone(), Some(session.editor.clone()));
}
