//! 工作区会话面板数据服务装配薄入口（F-10：通用服务已迁 keyide_ui::panels；
//! Product 图标投影服务在 keyide-product-idea）。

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
    keyide_ui::panels::targets_service::install(cx, session.import.clone(), session.build.clone());
    keyide_ui::panels::console_service::install(cx, session.run.clone(), session.build.clone());
    keyide_ui::panels::editor_services::install(cx, session.editor.clone());
    keyide_ui::panels::debug_service::install(cx, session.debug.clone());
    keyide_product_idea::tree_panel::install(
        cx,
        session.tree.clone(),
        Some(session.editor.clone()),
    );
}
