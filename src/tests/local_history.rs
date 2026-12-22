//! 本地历史窗口（UIF-7 阶段 3ab 起迁入 `keyide_product_idea::local_history`；根包保留宿主装配与集成测试）。

pub use keyide_product_idea::local_history::*;

use std::rc::Rc;

use gpui_kit::{App, Window};
use keyide_product_idea::local_history::{LocalHistoryHost, RefreshVcsFn, open_with_host};

/// 产品组合根入口：解析当前窗口工程/VCS/对话框宿主后打开本地历史窗口。
pub fn open(scope: LocalHistoryScope, window: &mut Window, cx: &mut App) {
    let (project, vcs) = match crate::workspace_runtime::runtime_for_window(window, cx) {
        Some(runtime) => {
            let runtime = runtime.read(cx);
            (Some(runtime.project()), Some(runtime.session.vcs().clone()))
        }
        None => (
            crate::workspace_runtime::active_project(cx),
            crate::workspace_session::vcs(cx),
        ),
    };
    let dialog_service = keyide_ui::api::host::current_application(cx)
        .map(|application| (*application.dialogs()).clone())
        .unwrap_or_default();
    let refresh_vcs: Option<RefreshVcsFn> = vcs.map(|vcs| {
        let refresh: RefreshVcsFn = Rc::new(move |cx: &mut App| {
            vcs.update(cx, |vcs, cx| vcs.refresh(cx));
        });
        refresh
    });
    open_with_host(
        scope,
        window,
        cx,
        LocalHistoryHost {
            project,
            refresh_vcs,
            dialog_service,
            outcome_handler: Some(Rc::new(keyide_ui::api::dialogs::handle_outcome)),
        },
    );
}

#[cfg(test)]
use crate::theme;
#[cfg(test)]
use gpui_kit::AppContext as _;
#[cfg(test)]
use gpui_kit::{Entity, Hsla, px, size};

#[cfg(test)]
#[path = "local_history/tests.rs"]
mod tests;
