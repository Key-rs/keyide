//! 根包设置薄入口（F-5）：通用设置壳在 `keyide_ui::api::settings::ui`，
//! 产品设置目录/页面在 `keyide-product-idea::settings_pages` 与 `settings_catalog`。
//!
//! 本模块只保留组合根入口、产品目录搜索适配与集成测试；不再持有任何设置 UI 实现。

#[cfg(test)]
mod catalog;
#[cfg(test)]
mod fixture_pages;
#[cfg(test)]
pub use fixture_pages::GenericPageFixturePlugin;
#[cfg(test)]
mod tree;

use keyide_platform::application::Application;

#[allow(unused_imports)]
pub use keyide_ui::api::settings::pages::tr;
#[allow(unused_imports)]
pub use keyide_ui::api::settings::pages::{
    SettingsPagesHost as IdeaSettingsPages,
    SettingsPagesHostController as IdeaSettingsPagesController,
};
#[allow(unused_imports)]
pub use keyide_ui::api::settings::ui::{
    EmptySettingsPagesProvider, SettingsApplyContext, SettingsCatalogProvider, SettingsPageInit,
    SettingsPagesController, SettingsPagesProvider, SettingsSearchHit, SettingsView,
    generic_catalog as generic_catalog_with_tree, open, open_at, search_tree,
    settings_window_options, window_title,
};

/// UIF-5：把当前产品目录树与插件/EP 页投影为通用 `keyide_ui::api::settings::SettingsCatalog`。
#[allow(dead_code)]
pub fn generic_catalog(
    application: Option<&Application>,
) -> keyide_ui::api::settings::SettingsCatalog {
    let tree = keyide_ui::api::settings::catalog::build_tree(application);
    generic_catalog_with_tree(application, &tree)
}

/// 搜索设置分类树（标题/关键词/描述/路径），空查询不返回结果。
#[allow(dead_code)]
pub fn search(
    application: Option<&Application>,
    query: &str,
    limit: usize,
) -> Vec<SettingsSearchHit> {
    let tree = keyide_ui::api::settings::catalog::build_tree(application);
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
mod menus_toolbars_tests;

#[cfg(test)]
mod keymap_tests;

#[cfg(test)]
mod keymap_data_tests;

#[cfg(test)]
mod lazy_page_tests;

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
mod set3_tests;

#[cfg(test)]
mod set4_tests;

#[cfg(test)]
mod set5_tests;

#[cfg(test)]
mod set6_tests;

#[cfg(test)]
mod notifications_tests;

#[cfg(test)]
mod editor_completion_popup_tests;

#[cfg(test)]
mod editor_code_editing_tests;

#[cfg(test)]
mod editor_code_postfix_tests;

#[cfg(test)]
mod editor_code_style_tests;

#[cfg(test)]
mod editor_d1b_tests;

#[cfg(test)]
mod build_debugger_tests;

#[cfg(test)]
mod build_run_widget_tests;

#[cfg(test)]
mod build_tools_tests;

#[cfg(test)]
mod default_exclusions_tests;

#[cfg(test)]
mod external_diff_tools_tests;

#[cfg(test)]
mod live_preview_tests;

#[cfg(test)]
mod startup_tasks_tests;

#[cfg(test)]
mod template_data_languages_tests;

#[cfg(test)]
mod editor_inlay_hints_tests;

#[cfg(test)]
mod editor_intentions_tests;

#[cfg(test)]
mod editor_font_tests;

#[cfg(test)]
mod editor_general_appearance_tests;

#[cfg(test)]
mod editor_general_gutter_icons_tests;

#[cfg(test)]
mod editor_general_tabs_tests;

#[cfg(test)]
mod data_editors_tests;

#[cfg(test)]
mod quick_lists_tests;

#[cfg(test)]
mod required_plugins_tests;

#[cfg(test)]
mod trusted_locations_tests;

#[cfg(test)]
mod path_variables_tests;

#[cfg(test)]
mod path_variables_extra_tests;

#[cfg(test)]
mod presentation_assistant_tests;

#[cfg(test)]
mod breadcrumbs_tests;

#[cfg(test)]
mod editor_console_tests;

#[cfg(test)]
mod sticky_lines_tests;

#[cfg(test)]
mod editor_folding_tests;

#[cfg(test)]
mod editor_import_tests;

#[cfg(test)]
mod live_templates_tests;

#[cfg(test)]
mod actions_on_save_tests;

#[cfg(test)]
mod console_font_tests;

#[cfg(test)]
mod external_tools_tests;

#[cfg(test)]
mod support;

#[cfg(test)]
mod reader_mode_tests;

#[cfg(test)]
mod completion_inline_tests;

#[cfg(test)]
mod language_schema_pages_tests;

#[cfg(test)]
mod proofread_pages_tests;

#[cfg(test)]
mod smart_keys_pages_tests;

#[cfg(test)]
mod framework_tests;

#[cfg(test)]
mod vcs_hub_tests;

#[cfg(test)]
mod vcs_changelist_tests;

#[cfg(test)]
mod vcs_confirmation_tests;

#[cfg(test)]
mod vcs_issue_navigation_tests;

#[cfg(test)]
mod vcs_log_tests;

#[cfg(test)]
mod vcs_shelf_tests;

#[cfg(test)]
mod vcs_mapping_tests;

#[cfg(test)]
mod vcs_commit_tests;

#[cfg(test)]
mod vcs_file_status_colors_tests;

#[cfg(test)]
mod vcs_git_tests;

#[cfg(test)]
mod vcs_account_pages_tests;
