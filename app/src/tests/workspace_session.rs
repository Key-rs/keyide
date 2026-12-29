//! 工作区会话面板数据服务装配薄入口（F-10：通用服务已迁 keyide_ui::api::panels；
//! Product 图标投影服务在 keyide-product-idea）。

use gpui_kit::App;

pub(crate) use keyide_ui::api::runtime::workspace::WorkspaceSession as Session;
#[allow(unused_imports)]
pub use keyide_ui::api::runtime::workspace::{
    WorkspaceSession, build, debug, editor, import, index, language, notifications, run,
    task_status, terminal, tests, tree, vcs,
};

pub(crate) fn install_services(
    cx: &mut App,
    session: &Session,
    project: &keyide_platform::application::Project,
) {
    session.install_panel_services(cx);
    keyide_ui::api::panels::targets_service::install(cx, session.import(), session.build());
    keyide_ui::api::panels::console_service::install(cx, session.run(), session.build());
    keyide_ui::api::panels::editor_services::install(cx, session.editor());
    keyide_ui::api::panels::debug_service::install(cx, session.debug(), session.editor());
    keyide_ui::api::runtime::workspace::install_search_services(cx, session, project);
    keyide_product_idea::tree_panel::install(cx, session.tree(), Some(session.editor()));
}
