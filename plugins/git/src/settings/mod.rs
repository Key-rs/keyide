//! Git 插件设置页（`vcs.git`）。

pub mod vcs_git_page;

use std::sync::Arc;

use keyide_ui::api::settings::catalog::register_factory;
use keyide_ui::api::settings::pages::factory_registry::register_page_factory;

pub fn register_factories() {
    register_page_factory(
        "vcs.git",
        Arc::new(|window, cx, init| vcs_git_page::init_page(window, cx, init.clone())),
    );
    register_factory("vcs.git");
}
