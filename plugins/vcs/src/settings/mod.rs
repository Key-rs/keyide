//! VCS 核心设置页（归属内置 VCS 插件，对应 IDEA bundled plugin `intellij.platform.vcs`）。

pub mod vcs_changelist_page;
pub mod vcs_commit_page;
pub mod vcs_confirmation_page;
pub mod vcs_file_status_colors_page;
pub mod vcs_issue_navigation_page;
pub mod vcs_log_page;
pub mod vcs_mapping_page;
pub mod vcs_shelf_page;

use std::sync::Arc;

use keyide_ui::api::settings::catalog::register_factory;
use keyide_ui::api::settings::pages::factory_registry::register_page_factory;

/// 注册 VCS 页面模块工厂（由插件 `contribute` 调用）。
pub fn register_factories() {
    register_page_factory(
        "vcs.changelist",
        Arc::new(|window, cx, init| vcs_changelist_page::init_page(window, cx, init.clone())),
    );
    register_page_factory(
        "vcs.commit",
        Arc::new(|window, cx, init| vcs_commit_page::init_page(window, cx, init.clone())),
    );
    register_page_factory(
        "vcs.confirmation",
        Arc::new(|window, cx, init| vcs_confirmation_page::init_page(window, cx, init.clone())),
    );
    register_page_factory(
        "vcs.file-status-colors",
        Arc::new(|window, cx, init| {
            vcs_file_status_colors_page::init_page(window, cx, init.clone())
        }),
    );
    register_page_factory(
        "vcs.issue-navigation",
        Arc::new(|window, cx, init| vcs_issue_navigation_page::init_page(window, cx, init.clone())),
    );
    register_page_factory(
        "vcs.log",
        Arc::new(|window, cx, init| vcs_log_page::init_page(window, cx, init.clone())),
    );
    register_page_factory(
        "vcs.mapping",
        Arc::new(|window, cx, init| vcs_mapping_page::init_page(window, cx, init.clone())),
    );
    register_page_factory(
        "vcs.shelf",
        Arc::new(|window, cx, init| vcs_shelf_page::init_page(window, cx, init.clone())),
    );
    for key in [
        "vcs.changelist",
        "vcs.commit",
        "vcs.confirmation",
        "vcs.file-status-colors",
        "vcs.issue-navigation",
        "vcs.log",
        "vcs.mapping",
        "vcs.shelf",
    ] {
        register_factory(key);
    }
}
