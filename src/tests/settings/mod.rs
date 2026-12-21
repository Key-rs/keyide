//! 根包设置薄入口（F-5）：通用设置壳在 `keyide_ui::settings::ui`，
//! 产品设置目录/页面在 `keyide-product-idea::settings_pages` 与 `settings_catalog`。
//!
//! 本模块只保留组合根入口、产品目录搜索适配与集成测试；不再持有任何设置 UI 实现。

#[cfg(test)]
mod catalog;
#[cfg(test)]
mod tree;

use keyide_platform::application::Application;

#[allow(unused_imports)]
pub use keyide_product_idea::settings_pages::tr;
#[allow(unused_imports)]
pub use keyide_ui::settings::ui::{
    EmptySettingsPagesProvider, SettingsApplyContext, SettingsCatalogProvider, SettingsPageInit,
    SettingsPagesController, SettingsPagesProvider, SettingsSearchHit, SettingsView,
    generic_catalog as generic_catalog_with_tree, open, open_at, search_tree,
    settings_window_options, window_title,
};

/// UIF-5：把当前产品目录树与插件/EP 页投影为通用 `keyide_ui::settings::SettingsCatalog`。
#[allow(dead_code)]
pub fn generic_catalog(application: Option<&Application>) -> keyide_ui::settings::SettingsCatalog {
    let tree = crate::product::active()
        .settings_catalog_provider()
        .build_tree(application);
    generic_catalog_with_tree(application, &tree)
}

/// 搜索设置分类树（标题/关键词/描述/路径），空查询不返回结果。
#[allow(dead_code)]
pub fn search(
    application: Option<&Application>,
    query: &str,
    limit: usize,
) -> Vec<SettingsSearchHit> {
    let tree = crate::product::active()
        .settings_catalog_provider()
        .build_tree(application);
    search_tree(&tree, query, limit)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_apply;

#[cfg(test)]
mod accessibility_tests;

#[cfg(test)]
mod appearance_tests;

#[cfg(test)]
mod r3_05_tests;

#[cfg(test)]
mod fixture_pages_tests;

#[cfg(test)]
mod menus_toolbars_tests;

#[cfg(test)]
mod keymap_tests;

#[cfg(test)]
mod updates_tests;

#[cfg(test)]
mod privacy_tests;

#[cfg(test)]
mod date_format_tests;

#[cfg(test)]
mod language_region_tests;

#[cfg(test)]
mod certificates_tests;

#[cfg(test)]
mod http_proxy_tests;

#[cfg(test)]
mod passwords_tests;

#[cfg(test)]
mod file_colors_tests;

#[cfg(test)]
mod scopes_tests;

#[cfg(test)]
mod ep_bridge_tests {
    use super::*;

    #[test]
    fn generic_catalog_projects_builtin_tree_and_search() {
        let catalog = generic_catalog(None);
        assert!(catalog.roots().len() >= 10, "IDEA 顶层分组应进入通用目录");
        assert_eq!(
            catalog.page_count(),
            124,
            "IDEA Community 2026.3 裁剪并补齐捆绑语言/构建页面后投影为 124 个设置页"
        );
        assert!(catalog.page("keymap").is_some());
        assert!(catalog.find("keymap").is_some());
        assert!(catalog.path_of("keymap").is_some());
        let hits = catalog.search("按键映射", 5);
        assert!(hits.iter().any(|hit| hit.page_id == "keymap"));
    }
}
