//! GitHub / GitLab 账户设置页（归属 `vcs-github` 插件）。

pub mod vcs_account_pages;

use std::sync::Arc;

use keyide_ui::api::settings::catalog::register_factory;
use keyide_ui::api::settings::pages::factory_registry::register_page_factory;

pub fn register_factories() {
    register_page_factory(
        "vcs.github",
        Arc::new(|window, cx, init| vcs_account_pages::init_github_page(window, cx, init.clone())),
    );
    register_page_factory(
        "vcs.gitlab",
        Arc::new(|window, cx, init| vcs_account_pages::init_gitlab_page(window, cx, init.clone())),
    );
    register_factory("vcs.github");
    register_factory("vcs.gitlab");
}
