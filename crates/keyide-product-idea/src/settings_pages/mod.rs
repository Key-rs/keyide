//! IDEA 产品设置页：键位/外观/插件/运维/12 个像素对齐页/插件 schema 页。
//!
//! SET-2 起 keyide 自有的运行配置/调试适配器/测试命令/语言服务器页不再出现在设置树与
//! 设置窗口路由中（底层数据契约保留在平台/UI schema）；特征见 PLAN §4.2。
//! 通过 `keyide_ui::api::settings::ui::{SettingsPagesProvider, SettingsPagesController}` 接入通用设置壳；
//! 产品运行时副作用经 `keyide_ui::api::host::{ActionHost, SettingsHost}` 调用。

mod accessibility;
mod actions_on_save_page;
mod appearance;
mod backup_sync_page;
mod breadcrumbs_page;
mod certificates_page;
mod console_font_page;
mod data_editors_page;
mod date_format_page;
mod editor_console_page;
mod editor_folding_page;
mod editor_import_page;
mod external_tools_page;
mod file_colors_page;
mod fixture_specs;
mod form;
mod forms;
mod generic;
mod http_proxy_page;
mod keymap;
mod keymap_data;
mod language_region_page;
mod live_templates_page;
mod menus_toolbars;
mod notifications_page;
mod operations_page;
mod passwords_page;
mod path_support;
mod path_variables_page;
mod plugin_page;
mod plugins_page;
mod presentation_assistant_page;
mod privacy_page;
mod quick_lists_page;
mod raw_keys;
mod reader_mode_page;
mod registry;
mod required_plugins_page;
mod scopes_page;
mod spec;
mod sticky_lines_page;
mod trusted_locations_page;
mod updates_page;
mod vcs_account_pages;
mod vcs_changelist_page;
mod vcs_commit_page;
mod vcs_confirmation_page;
mod vcs_file_status_colors_page;
mod vcs_git_page;
mod vcs_issue_navigation_page;
mod vcs_log_page;
mod vcs_mapping_page;
mod vcs_shelf_page;
mod widgets;

pub use generic::GenericPagesDraft;

use std::any::Any;
use std::rc::Rc;

use keyide_platform::application::{Application, Project};
use keyide_ui::api::kit::component::input::InputState;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, SharedString, Subscription, WeakEntity,
    Window,
};
use keyide_ui::api::settings::ui::tree::TreeNode;
use keyide_ui::api::settings::ui::{
    SettingsApplyContext, SettingsPageInit, SettingsPagesController, SettingsPagesProvider,
    SettingsView,
};

use keymap::KeymapState;
use plugin_page::PluginPagesDraft;
use registry::{PageInitContext, SettingsPageModule};

pub fn tr(cx: &App, key: &str) -> SharedString {
    keyide_ui::api::host::host_application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}

pub struct IdeaSettingsPages {
    application: Option<Application>,
    project: Option<Project>,
    view: WeakEntity<SettingsView>,
    keymap: KeymapState,
    plugin_pages: PluginPagesDraft,
    leaf_pages: GenericPagesDraft,
    appearance_ui: appearance::AppearanceUiState,
    accessibility_ui: accessibility::AccessibilityUiState,
    updates_ui: updates_page::UpdatesUiState,
    privacy_ui: privacy_page::PrivacyUiState,
    date_format_ui: date_format_page::DateFormatUiState,
    certificates_ui: certificates_page::CertificatesUiState,
    http_proxy_ui: http_proxy_page::HttpProxyUiState,
    passwords_ui: passwords_page::PasswordsUiState,
    file_colors_ui: file_colors_page::FileColorsUiState,
    scopes_ui: scopes_page::ScopesUiState,
    language_region_ui: language_region_page::LanguageRegionUiState,
    menus_ui: menus_toolbars::MenusToolbarsUiState,
    notifications_ui: notifications_page::NotificationsUiState,
    data_editors_ui: data_editors_page::DataEditorsUiState,
    quick_lists_ui: quick_lists_page::QuickListsUiState,
    required_plugins_ui: required_plugins_page::RequiredPluginsUiState,
    trusted_locations_ui: trusted_locations_page::TrustedLocationsUiState,
    path_variables_ui: path_variables_page::PathVariablesUiState,
    presentation_assistant_ui: presentation_assistant_page::PresentationAssistantUiState,
    backup_sync_ui: backup_sync_page::BackupSyncUiState,
    breadcrumbs_ui: breadcrumbs_page::BreadcrumbsUiState,
    editor_console_ui: editor_console_page::EditorConsoleUiState,
    modules: Vec<Box<dyn SettingsPageModule<IdeaSettingsPages>>>,
    sticky_lines_ui: sticky_lines_page::StickyLinesUiState,
    editor_folding_ui: editor_folding_page::EditorFoldingUiState,
    editor_import_ui: editor_import_page::EditorImportUiState,
    live_templates_ui: live_templates_page::LiveTemplatesUiState,
    actions_on_save_ui: actions_on_save_page::ActionsOnSaveUiState,
    console_font_ui: console_font_page::ConsoleFontUiState,
    external_tools_ui: external_tools_page::ExternalToolsUiState,
    notifications_scroll: keyide_ui::api::kit::ScrollHandle,
    menus_scroll: keyide_ui::api::kit::ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl IdeaSettingsPages {
    fn new(window: &mut Window, cx: &mut Context<Self>, init: &SettingsPageInit) -> Self {
        let keymap = KeymapState::new(window, cx);
        let plugin_pages = PluginPagesDraft::new(
            window,
            cx,
            init.application.as_ref(),
            init.project.as_ref(),
            init.settings_service.as_ref(),
        );
        let settings = init.settings_service.clone().or_else(|| {
            init.project
                .as_ref()
                .map(|project| project.settings_service().clone())
                .or_else(|| {
                    init.application
                        .as_ref()
                        .map(|application| application.settings_service().clone())
                })
        });
        let leaf_pages = GenericPagesDraft::new(
            window,
            cx,
            init.application.as_ref(),
            init.project.as_ref(),
            settings.as_ref(),
        );
        let current_theme = crate::theme::theme(cx).name.clone();
        let appearance_ui = appearance::AppearanceUiState::new(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
            current_theme,
        );
        let accessibility_ui =
            IdeaSettingsPages::accessibility_init(init.application.as_ref(), settings.as_ref());
        let updates_ui =
            IdeaSettingsPages::updates_init(init.application.as_ref(), settings.as_ref());
        let privacy_ui =
            IdeaSettingsPages::privacy_init(init.application.as_ref(), settings.as_ref());
        let date_format_ui = IdeaSettingsPages::date_format_init(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
        );
        let certificates_ui = IdeaSettingsPages::certificates_init(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
        );
        let http_proxy_ui = IdeaSettingsPages::http_proxy_init(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
        );
        let passwords_ui = IdeaSettingsPages::passwords_init(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
        );
        let file_colors_ui = IdeaSettingsPages::file_colors_init(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
        );
        let scopes_ui = IdeaSettingsPages::scopes_init(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
        );
        let language_region_ui = IdeaSettingsPages::language_region_init(
            init.application.as_ref(),
            settings.as_ref(),
            window,
            cx,
        );
        let menus_ui = IdeaSettingsPages::menus_toolbars_init(
            window,
            cx,
            init.application.as_ref(),
            settings.as_ref(),
        );
        let notifications_ui =
            IdeaSettingsPages::notifications_init(init.application.as_ref(), settings.as_ref());
        let data_editors_ui = IdeaSettingsPages::data_editors_init(
            init.application.as_ref(),
            settings.as_ref(),
            window,
            cx,
        );
        let quick_lists_ui = IdeaSettingsPages::quick_lists_init(settings.as_ref(), window, cx);
        let required_plugins_ui = IdeaSettingsPages::required_plugins_init(settings.as_ref());
        let trusted_locations_ui =
            IdeaSettingsPages::trusted_locations_init(settings.as_ref(), window, cx);
        let path_variables_ui =
            IdeaSettingsPages::path_variables_init(settings.as_ref(), window, cx);
        let presentation_assistant_ui =
            IdeaSettingsPages::presentation_assistant_init(settings.as_ref(), window, cx);
        let backup_sync_ui = IdeaSettingsPages::backup_sync_init(settings.as_ref(), window, cx);
        let breadcrumbs_ui = IdeaSettingsPages::breadcrumbs_init(settings.as_ref(), window, cx);
        let editor_console_ui =
            IdeaSettingsPages::editor_console_init(settings.as_ref(), window, cx);
        let sticky_lines_ui = IdeaSettingsPages::sticky_lines_init(settings.as_ref(), window, cx);
        let editor_folding_ui =
            IdeaSettingsPages::editor_folding_init(settings.as_ref(), window, cx);
        let editor_import_ui = IdeaSettingsPages::editor_import_init(settings.as_ref(), window, cx);
        let live_templates_ui =
            IdeaSettingsPages::live_templates_init(settings.as_ref(), window, cx);
        let actions_on_save_ui =
            IdeaSettingsPages::actions_on_save_init(settings.as_ref(), window, cx);
        let console_font_ui = IdeaSettingsPages::console_font_init(settings.as_ref(), window, cx);
        let external_tools_ui =
            IdeaSettingsPages::external_tools_init(settings.as_ref(), window, cx);
        let mut subscriptions = vec![
            date_format_page::watch_input(&date_format_ui.input, cx),
            certificates_page::watch_input(&certificates_ui.add_input, cx),
        ];
        subscriptions.extend(keymap::watch_inputs(&keymap, cx));
        subscriptions.extend(http_proxy_page::watch_inputs(&http_proxy_ui, cx));
        subscriptions.extend(passwords_page::watch_inputs(&passwords_ui, cx));
        subscriptions.extend(file_colors_page::watch_inputs(&file_colors_ui, cx));
        subscriptions.extend(scopes_page::watch_inputs(&scopes_ui, cx));
        subscriptions.extend(data_editors_page::watch_inputs(&data_editors_ui, cx));
        subscriptions.extend(quick_lists_page::watch_inputs(&quick_lists_ui, cx));
        subscriptions.extend(path_variables_page::watch_inputs(&path_variables_ui, cx));
        subscriptions.extend(presentation_assistant_page::watch_inputs(
            &presentation_assistant_ui,
            cx,
        ));
        subscriptions.extend(backup_sync_page::watch_inputs(&backup_sync_ui, cx));
        subscriptions.extend(breadcrumbs_page::watch_inputs(&breadcrumbs_ui, cx));
        subscriptions.extend(editor_console_page::watch_inputs(&editor_console_ui, cx));
        subscriptions.extend(sticky_lines_page::watch_inputs(&sticky_lines_ui, cx));
        subscriptions.extend(editor_folding_page::watch_inputs(&editor_folding_ui, cx));
        subscriptions.extend(editor_import_page::watch_inputs(&editor_import_ui, cx));
        subscriptions.extend(live_templates_page::watch_inputs(&live_templates_ui, cx));
        subscriptions.extend(actions_on_save_page::watch_inputs(&actions_on_save_ui, cx));
        subscriptions.extend(console_font_page::watch_inputs(&console_font_ui, cx));
        subscriptions.extend(external_tools_page::watch_inputs(&external_tools_ui, cx));
        let modules: Vec<Box<dyn SettingsPageModule<IdeaSettingsPages>>> = vec![
            Box::new(reader_mode_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            )),
            vcs_changelist_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_issue_navigation_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_confirmation_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_log_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_shelf_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_mapping_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_commit_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_file_status_colors_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_git_page::init_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_account_pages::init_github_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
            vcs_account_pages::init_gitlab_page(
                window,
                cx,
                PageInitContext {
                    application: init.application.clone(),
                    project: init.project.clone(),
                    settings: settings.clone(),
                    view: init.view.clone(),
                },
            ),
        ];
        Self {
            application: init.application.clone(),
            project: init.project.clone(),
            view: init.view.clone(),
            keymap,
            plugin_pages,
            leaf_pages,
            appearance_ui,
            accessibility_ui,
            updates_ui,
            privacy_ui,
            date_format_ui,
            certificates_ui,
            http_proxy_ui,
            passwords_ui,
            file_colors_ui,
            scopes_ui,
            language_region_ui,
            menus_ui,
            notifications_ui,
            data_editors_ui,
            quick_lists_ui,
            required_plugins_ui,
            trusted_locations_ui,
            path_variables_ui,
            presentation_assistant_ui,
            backup_sync_ui,
            breadcrumbs_ui,
            editor_console_ui,
            modules,
            sticky_lines_ui,
            editor_folding_ui,
            editor_import_ui,
            live_templates_ui,
            actions_on_save_ui,
            console_font_ui,
            external_tools_ui,
            notifications_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            menus_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// 外观页背景图像路径输入框（测试/宿主驱动）。
    pub fn appearance_background_input(&self) -> Option<Entity<InputState>> {
        self.appearance_ui.background_input_for_settings()
    }

    /// 插件设置页字段输入框。
    pub fn plugin_field_input(&self, page_id: &str, key: &str) -> Option<Entity<InputState>> {
        self.plugin_pages.field_input(page_id, key)
    }

    /// 新注册页面（`SettingsPageModule`）的字段展示值（测试/诊断）。
    pub fn form_field_value(&self, page_id: &str, field: &str) -> Option<String> {
        self.modules
            .iter()
            .find(|module| module.page_id() == page_id)
            .and_then(|module| module.debug_value(field))
    }

    /// 新注册页面的输入框实体（测试/宿主驱动，可选实现）。
    pub fn form_input(&self, page_id: &str, field: &str) -> Option<Entity<InputState>> {
        self.modules
            .iter()
            .find(|module| module.page_id() == page_id)
            .and_then(|module| module.debug_input(field))
    }

    fn module_content_widths(&self) -> Vec<(String, f32)> {
        self.modules
            .iter()
            .filter_map(|module| {
                module
                    .content_width()
                    .map(|width| (module.page_id().to_string(), width))
            })
            .collect()
    }

    fn inputs(&self) -> Vec<Entity<InputState>> {
        let mut inputs = Vec::new();
        inputs.extend(self.keymap.input_entities());
        inputs.extend(self.plugin_pages.inputs());
        inputs.extend(self.leaf_pages.inputs());
        if let Some(input) = self.appearance_ui.background_input_for_settings() {
            inputs.push(input);
        }
        inputs.push(self.menus_ui.search.clone());
        inputs.push(self.menus_ui.edit_input.clone());
        inputs.push(self.date_format_ui.input.clone());
        inputs.push(self.certificates_ui.add_input.clone());
        inputs.extend(self.http_proxy_ui.input_entities());
        inputs.extend(self.passwords_ui.input_entities());
        inputs.extend(self.file_colors_ui.input_entities());
        inputs.extend(self.scopes_ui.input_entities());
        inputs.extend(self.data_editors_ui.input_entities());
        inputs.extend(self.quick_lists_ui.input_entities());
        inputs.extend(self.required_plugins_ui.input_entities());
        inputs.extend(self.trusted_locations_ui.input_entities());
        inputs.extend(self.path_variables_ui.input_entities());
        inputs.extend(self.presentation_assistant_ui.input_entities());
        inputs.extend(self.backup_sync_ui.input_entities());
        inputs.extend(self.breadcrumbs_ui.input_entities());
        inputs.extend(self.editor_console_ui.input_entities());
        inputs.extend(self.sticky_lines_ui.input_entities());
        inputs.extend(self.editor_folding_ui.input_entities());
        inputs.extend(self.editor_import_ui.input_entities());
        inputs.extend(self.live_templates_ui.input_entities());
        inputs.extend(self.actions_on_save_ui.input_entities());
        inputs.extend(self.console_font_ui.input_entities());
        inputs.extend(self.external_tools_ui.input_entities());
        for module in &self.modules {
            inputs.extend(module.input_entities());
        }
        inputs
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.plugin_pages.is_dirty(cx)
            || self.leaf_pages.is_dirty(cx)
            || self.appearance_ui.is_dirty()
            || self.accessibility_ui.is_dirty()
            || self.updates_ui.is_dirty()
            || self.privacy_ui.is_dirty()
            || self.date_format_is_dirty(cx)
            || self.certificates_ui.is_dirty()
            || self.http_proxy_ui.is_dirty(cx)
            || self.passwords_ui.is_dirty(cx)
            || self.file_colors_ui.is_dirty()
            || self.scopes_ui.is_dirty(cx)
            || self.language_region_ui.is_dirty()
            || self.menus_ui.is_dirty()
            || self.notifications_ui.is_dirty()
            || self.data_editors_dirty(cx)
            || self.quick_lists_dirty(cx)
            || self.required_plugins_dirty()
            || self.trusted_locations_dirty()
            || self.path_variables_dirty(cx)
            || self.presentation_assistant_dirty(cx)
            || self.keymap_dirty(cx)
            || self.backup_sync_dirty(cx)
            || self.breadcrumbs_dirty(cx)
            || self.editor_console_dirty(cx)
            || self.sticky_lines_dirty(cx)
            || self.editor_folding_dirty(cx)
            || self.editor_import_dirty(cx)
            || self.live_templates_dirty(cx)
            || self.actions_on_save_dirty(cx)
            || self.console_font_dirty(cx)
            || self.external_tools_dirty(cx)
            || self.modules.iter().any(|module| module.is_dirty(cx))
    }

    fn page_dirty(&self, page_id: &str, cx: &App) -> bool {
        if let Some(module) = self
            .modules
            .iter()
            .find(|module| module.page_id() == page_id)
        {
            return module.is_dirty(cx);
        }
        match page_id {
            "look-feel" => self.appearance_ui.is_dirty(),
            "accessibility" => self.accessibility_ui.is_dirty(),
            "system-settings.updates" => self.updates_ui.is_dirty(),
            "system-settings.privacy" => self.privacy_ui.is_dirty(),
            "system-settings.date-format" => self.date_format_is_dirty(cx),
            "system-settings.certificates" => self.certificates_ui.is_dirty(),
            "system-settings.http-proxy" => self.http_proxy_ui.is_dirty(cx),
            "system-settings.passwords" => self.passwords_ui.is_dirty(cx),
            "file-colors" => self.file_colors_ui.is_dirty(),
            "scopes" => self.scopes_ui.is_dirty(cx),
            "system-settings.language-region" => self.language_region_ui.is_dirty(),
            "menus-toolbars" => self.menus_ui.is_dirty(),
            "notifications" => self.notifications_ui.is_dirty(),
            "data-editors" => self.data_editors_dirty(cx),
            "quick-lists" => self.quick_lists_dirty(cx),
            "required-plugins" => self.required_plugins_dirty(),
            "trusted-locations" => self.trusted_locations_dirty(),
            "path-variables" => self.path_variables_dirty(cx),
            "presentation-assistant" => self.presentation_assistant_dirty(cx),
            "keymap" => self.keymap_dirty(cx),
            "backup-sync" => self.backup_sync_dirty(cx),
            "editor.general.breadcrumbs" => self.breadcrumbs_dirty(cx),
            "editor.general.console" => self.editor_console_dirty(cx),
            "editor.general.sticky-lines" => self.sticky_lines_dirty(cx),
            "editor.code.folding" => self.editor_folding_dirty(cx),
            "editor.general.import" => self.editor_import_dirty(cx),
            "editor.live-templates" => self.live_templates_dirty(cx),
            "tools.actions-on-save" => self.actions_on_save_dirty(cx),
            "editor.console-font" => self.console_font_dirty(cx),
            "tools.external-tools" => self.external_tools_dirty(cx),
            other => other.strip_prefix("plugin:").map_or_else(
                || self.plugin_pages.page_dirty(other, cx) || self.leaf_pages.page_dirty(other, cx),
                |id| self.plugin_pages.page_dirty(id, cx),
            ),
        }
    }

    fn validate_pages(&self, cx: &App) -> Result<(), (String, String)> {
        if let Some(application) =
            keyide_ui::api::host::host_application(cx).or_else(|| self.application.clone())
        {
            for entry in keyide_platform::settings_pages::pages(&application) {
                if let Err(message) = entry.value.validate() {
                    return Err((
                        format!("plugin:{}", entry.value.id),
                        format!("插件设置页 {} 校验失败: {message}", entry.value.title),
                    ));
                }
            }
        }
        if let Err(error) = self.validate_date_format(cx) {
            return Err(("system-settings.date-format".to_string(), error));
        }
        if let Err(error) = self.validate_http_proxy(cx) {
            return Err(("system-settings.http-proxy".to_string(), error));
        }
        if let Err(error) = self.validate_passwords(cx) {
            return Err(("system-settings.passwords".to_string(), error));
        }
        if let Err(error) = self.validate_scopes(cx) {
            return Err(("scopes".to_string(), error));
        }
        if let Err(error) = self.quick_lists_validate(cx) {
            return Err(("quick-lists".to_string(), error));
        }
        if let Err(error) = self.presentation_assistant_validate(cx) {
            return Err(("presentation-assistant".to_string(), error));
        }
        if let Err(error) = self.keymap_validate(cx) {
            return Err(("keymap".to_string(), error));
        }
        if let Err(error) = self.backup_sync_validate(cx) {
            return Err(("backup-sync".to_string(), error));
        }
        if let Err(error) = self.breadcrumbs_validate(cx) {
            return Err(("editor.general.breadcrumbs".to_string(), error));
        }
        if let Err(error) = self.editor_console_validate(cx) {
            return Err(("editor.general.console".to_string(), error));
        }
        if let Err(error) = self.sticky_lines_validate(cx) {
            return Err(("editor.general.sticky-lines".to_string(), error));
        }
        if let Err(error) = self.editor_folding_validate(cx) {
            return Err(("editor.code.folding".to_string(), error));
        }
        if let Err(error) = self.editor_import_validate(cx) {
            return Err(("editor.general.import".to_string(), error));
        }
        if let Err(error) = self.live_templates_validate(cx) {
            return Err(("editor.live-templates".to_string(), error));
        }
        if let Err(error) = self.actions_on_save_validate(cx) {
            return Err(("tools.actions-on-save".to_string(), error));
        }
        if let Err(error) = self.console_font_validate(cx) {
            return Err(("editor.console-font".to_string(), error));
        }
        if let Err(error) = self.external_tools_validate(cx) {
            return Err(("tools.external-tools".to_string(), error));
        }
        for module in &self.modules {
            if let Err(error) = module.validate(cx) {
                return Err((module.page_id().to_string(), error));
            }
        }
        Ok(())
    }

    fn apply_pages(
        &mut self,
        cx: &mut Context<Self>,
        context: &SettingsApplyContext,
    ) -> Result<(), (String, String)> {
        let Some(project) = context.project.clone().or_else(|| self.project.clone()) else {
            return Err((
                "look-feel".to_string(),
                "没有打开的工程，无法保存工程级设置".to_string(),
            ));
        };
        self.validate_pages(cx)?;
        self.validate_generic_pages(cx)?;
        let plugin_updates = self
            .plugin_pages
            .build_updates(cx)
            .map_err(|(page_id, message)| (format!("plugin:{page_id}"), message))?;
        let leaf_updates = self.leaf_pages.build_updates(cx)?;
        let appearance_updates = self.appearance_ui.build_updates();
        let accessibility_updates = self.accessibility_ui.build_updates();
        let updates_page_updates = self.updates_ui.build_updates();
        let privacy_updates = self.privacy_ui.build_updates();
        let date_format_updates = self.date_format_updates(cx);
        let certificates_updates = self.certificates_updates();
        let http_proxy_updates = self.http_proxy_updates(cx);
        let passwords_updates = self.passwords_updates(cx);
        let file_colors_updates = self.file_colors_updates();
        let scopes_updates = self.scopes_updates(cx);
        let language_region_updates = self.language_region_updates();
        let menus_updates = self.menus_ui.build_updates();
        let notifications_updates = self.notifications_ui.build_updates();
        let data_editors_updates = self.data_editors_updates(cx);
        let quick_lists_updates = self.quick_lists_updates(cx);
        let required_plugins_updates = self.required_plugins_updates();
        let trusted_locations_updates = self.trusted_locations_updates();
        let path_variables_updates = self.path_variables_updates(cx);
        let presentation_assistant_updates = self.presentation_assistant_updates(cx);
        let breadcrumbs_updates = self.breadcrumbs_updates(cx);
        let editor_console_updates = self.editor_console_updates(cx);
        let sticky_lines_updates = self.sticky_lines_updates(cx);
        let editor_folding_updates = self.editor_folding_updates(cx);
        let editor_import_updates = self.editor_import_updates(cx);
        let live_templates_updates = self.live_templates_updates(cx);
        let actions_on_save_updates = self.actions_on_save_updates(cx);
        let console_font_updates = self.console_font_updates(cx);
        let external_tools_updates = self.external_tools_updates(cx);
        let module_updates: Vec<
            Vec<(
                String,
                keyide_platform::settings::SettingScope,
                keyide_platform::serde_json::Value,
            )>,
        > = self
            .modules
            .iter()
            .map(|module| module.build_updates(cx))
            .collect();
        let has_module_updates = module_updates.iter().any(|updates| !updates.is_empty());
        let keymap_dirty = self.keymap_dirty(cx);
        let keymap_snapshot = self.keymap_settings_snapshot(cx);

        if !plugin_updates.is_empty()
            || !leaf_updates.is_empty()
            || !appearance_updates.is_empty()
            || !accessibility_updates.is_empty()
            || !updates_page_updates.is_empty()
            || !privacy_updates.is_empty()
            || !date_format_updates.is_empty()
            || !certificates_updates.is_empty()
            || !http_proxy_updates.is_empty()
            || !passwords_updates.is_empty()
            || !file_colors_updates.is_empty()
            || !scopes_updates.is_empty()
            || !language_region_updates.is_empty()
            || !menus_updates.is_empty()
            || !notifications_updates.is_empty()
            || !data_editors_updates.is_empty()
            || !quick_lists_updates.is_empty()
            || !required_plugins_updates.is_empty()
            || !trusted_locations_updates.is_empty()
            || !path_variables_updates.is_empty()
            || !presentation_assistant_updates.is_empty()
            || !breadcrumbs_updates.is_empty()
            || !editor_console_updates.is_empty()
            || !sticky_lines_updates.is_empty()
            || !editor_folding_updates.is_empty()
            || !editor_import_updates.is_empty()
            || !live_templates_updates.is_empty()
            || !actions_on_save_updates.is_empty()
            || !console_font_updates.is_empty()
            || !external_tools_updates.is_empty()
            || has_module_updates
            || keymap_dirty
        {
            use keyide_ui::api::settings::schema;
            schema::register_schema(project.application())
                .map_err(|error| ("look-feel".to_string(), error.to_string()))?;
            let transaction = project.settings_service().transaction(|transaction| {
                for (key, scope, value) in &plugin_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &leaf_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &appearance_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &accessibility_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &updates_page_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &privacy_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &date_format_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &certificates_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &http_proxy_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &passwords_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &file_colors_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &scopes_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &language_region_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &menus_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &notifications_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &data_editors_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &quick_lists_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &required_plugins_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &trusted_locations_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &path_variables_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &presentation_assistant_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &breadcrumbs_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &editor_console_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &sticky_lines_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &editor_folding_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &editor_import_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &live_templates_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &actions_on_save_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &console_font_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &external_tools_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for updates in &module_updates {
                    for (key, scope, value) in updates {
                        transaction.set_raw(key, *scope, value.clone())?;
                    }
                }
                if keymap_dirty {
                    transaction.set(
                        &keyide_ui::api::settings::schema::keymap_settings_key(),
                        keymap_snapshot.clone(),
                    )?;
                }
                Ok(())
            });
            if let Err(error) = transaction {
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.notifications.")
                {
                    return Err(("notifications".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.data-editors.")
                {
                    return Err(("data-editors".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.quick-lists.")
                {
                    return Err(("quick-lists".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.required-plugins.")
                {
                    return Err(("required-plugins".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.trusted-locations.")
                {
                    return Err(("trusted-locations".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.path-variables.")
                {
                    return Err(("path-variables".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.presentation-assistant.")
                {
                    return Err(("presentation-assistant".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key == keyide_ui::api::settings::schema::KEYMAP_SETTINGS_KEY
                {
                    return Err(("keymap".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.editor.general.breadcrumbs.")
                {
                    return Err(("editor.general.breadcrumbs".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.editor.general.console.")
                {
                    return Err(("editor.general.console".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.editor.sticky-lines.")
                {
                    return Err(("editor.general.sticky-lines".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.editor.code.folding.")
                {
                    return Err(("editor.code.folding".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.editor.general.import.")
                {
                    return Err(("editor.general.import".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.editor.live-templates.")
                {
                    return Err(("editor.live-templates".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.tools-actions-on-save.")
                {
                    return Err(("tools.actions-on-save".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.console-font.")
                {
                    return Err(("editor.console-font".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && key.starts_with("idea.settings.tools.external-tools.")
                {
                    return Err(("tools.external-tools".to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && let Some(module) = self.modules.iter().find(|module| {
                        key == module.key_prefix()
                            || key.starts_with(&format!("{}.", module.key_prefix()))
                    })
                {
                    return Err((module.page_id().to_string(), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && let Some(page_id) = self.plugin_pages.page_for_key(key)
                {
                    return Err((format!("plugin:{page_id}"), error.to_string()));
                }
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && let Some(page_id) = self.leaf_pages.page_for_key(key)
                {
                    return Err((page_id.to_string(), error.to_string()));
                }
                return Err(("look-feel".to_string(), error.to_string()));
            }
        }
        self.plugin_pages.mark_saved(cx);
        self.leaf_pages.mark_saved(cx);
        if let Some(application) = context
            .application
            .clone()
            .or_else(|| self.application.clone())
            && let Err(error) = self.appearance_apply_theme(&application, cx)
        {
            return Err(("look-feel".to_string(), error));
        }
        self.appearance_ui.mark_saved();
        self.accessibility_ui.mark_saved();
        self.updates_ui.mark_saved();
        self.privacy_ui.mark_saved();
        self.date_format_mark_saved(cx);
        self.certificates_mark_saved();
        if let Some(application) = context
            .application
            .clone()
            .or_else(|| self.application.clone())
            && let Err(error) = self.http_proxy_apply_credentials(&application, cx)
        {
            return Err(("system-settings.http-proxy".to_string(), error));
        }
        self.http_proxy_mark_saved(cx);
        self.passwords_mark_saved(cx);
        self.file_colors_mark_saved();
        self.scopes_mark_saved(cx);
        if let Some(application) = context
            .application
            .clone()
            .or_else(|| self.application.clone())
        {
            let _ = self
                .language_region_apply_language(&application, cx)
                .map_err(|error| ("system-settings.language-region".to_string(), error))?;
        }
        self.language_region_mark_saved();
        self.menus_ui.mark_saved();
        self.notifications_ui.mark_saved();
        self.data_editors_mark_saved(cx);
        self.quick_lists_mark_saved(cx);
        self.required_plugins_mark_saved();
        self.trusted_locations_mark_saved();
        self.path_variables_mark_saved(cx);
        self.presentation_assistant_mark_saved(cx);
        self.keymap_apply_runtime(cx)
            .map_err(|message| ("keymap".to_string(), message))?;
        self.keymap_mark_saved(cx);
        self.backup_sync_mark_saved(cx);
        self.breadcrumbs_mark_saved(cx);
        self.editor_console_mark_saved(cx);
        self.sticky_lines_mark_saved(cx);
        self.editor_folding_mark_saved(cx);
        self.editor_import_mark_saved(cx);
        self.live_templates_mark_saved(cx);
        self.actions_on_save_mark_saved(cx);
        if let Some(application) = context
            .application
            .clone()
            .or_else(|| self.application.clone())
        {
            self.console_font_apply_scheme(&application, cx)
                .map_err(|error| ("editor.console-font".to_string(), error))?;
        }
        self.console_font_mark_saved(cx);
        self.external_tools_mark_saved(cx);
        for module in &mut self.modules {
            module.mark_saved(cx);
        }
        if let Some(application) = context
            .application
            .clone()
            .or_else(|| self.application.clone())
        {
            self.notifications_apply_runtime(&application);
        }
        Ok(())
    }

    /// 放弃指定页面的未保存草稿并重新从持久化设置加载（BHV-06）。
    fn discard_page(&mut self, page_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self
            .modules
            .iter()
            .position(|module| module.page_id() == page_id)
        {
            self.modules[index].discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "look-feel" {
            self.appearance_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "accessibility" {
            self.accessibility_discard(cx);
            cx.notify();
            return;
        }
        if page_id == "system-settings.updates" {
            self.updates_discard(cx);
            cx.notify();
            return;
        }
        if page_id == "system-settings.privacy" {
            self.privacy_discard(cx);
            cx.notify();
            return;
        }
        if page_id == "system-settings.date-format" {
            self.date_format_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "system-settings.certificates" {
            self.certificates_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "system-settings.http-proxy" {
            self.http_proxy_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "system-settings.passwords" {
            self.passwords_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "file-colors" {
            self.file_colors_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "scopes" {
            self.scopes_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "system-settings.language-region" {
            self.language_region_discard(cx);
            cx.notify();
            return;
        }
        if page_id == "menus-toolbars" {
            self.menus_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "notifications" {
            self.notifications_discard(cx);
            return;
        }
        if page_id == "data-editors" {
            self.data_editors_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "quick-lists" {
            self.quick_lists_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "required-plugins" {
            self.required_plugins_discard();
            cx.notify();
            return;
        }
        if page_id == "trusted-locations" {
            self.trusted_locations_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "path-variables" {
            self.path_variables_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "presentation-assistant" {
            self.presentation_assistant_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "keymap" {
            self.keymap_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "backup-sync" {
            self.backup_sync_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "editor.general.breadcrumbs" {
            self.breadcrumbs_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "editor.general.console" {
            self.editor_console_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "editor.general.sticky-lines" {
            self.sticky_lines_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "editor.code.folding" {
            self.editor_folding_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "editor.general.import" {
            self.editor_import_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "editor.live-templates" {
            self.live_templates_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "tools.actions-on-save" {
            self.actions_on_save_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "editor.console-font" {
            self.console_font_discard(window, cx);
            cx.notify();
            return;
        }
        if page_id == "tools.external-tools" {
            self.external_tools_discard(window, cx);
            cx.notify();
            return;
        }
        if self.leaf_pages.has_page(page_id) {
            let settings = self
                .project
                .as_ref()
                .map(|project| project.settings_service().clone())
                .or_else(|| {
                    self.application
                        .as_ref()
                        .map(|application| application.settings_service().clone())
                });
            self.leaf_pages
                .reload_page(page_id, window, cx, settings.as_ref());
            cx.notify();
            return;
        }
        let id = page_id.strip_prefix("plugin:").unwrap_or(page_id);
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.plugin_pages
            .reload_page(id, window, cx, settings.as_ref());
        cx.notify();
    }

    fn consume_events(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        events: &[keyide_platform::settings::SettingsChanged],
    ) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let settings = Some(project.settings_service().clone());
        self.leaf_pages
            .consume_events(window, cx, settings.as_ref(), events);
        for module in &mut self.modules {
            module.on_settings_changed(window, cx, events);
        }
    }

    fn sync_catalog(&mut self, tree: &[TreeNode], window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.leaf_pages
            .sync_from_tree(tree, settings.as_ref(), window, cx);
        self.plugin_pages.sync_from_application(
            window,
            cx,
            self.application.as_ref(),
            self.project.as_ref(),
            settings.as_ref(),
        );
    }

    /// 组合根页面工厂宿主：只按统一 `factory_key` 分发（SET-3 起不再匹配产品 `NodeKind`）。
    fn render_factory_page(
        &self,
        page_id: &str,
        factory_key: &str,
        node: &TreeNode,
        style: &keyide_ui::api::design::Settings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(module) = self
            .modules
            .iter()
            .find(|module| module.factory_key() == factory_key || module.page_id() == page_id)
        {
            return Some(module.render(style, cx));
        }
        match factory_key {
            "look-feel" => Some(self.appearance_page(style, cx)),
            "accessibility" => Some(self.accessibility_page(style, cx)),
            "menus-toolbars" => Some(self.menus_toolbars_page(style, cx)),
            "system-settings.updates" => Some(self.updates_page(style, cx)),
            "system-settings.privacy" => Some(self.privacy_page(style, cx)),
            "system-settings.date-format" => Some(self.date_format_page(style, cx)),
            "system-settings.certificates" => Some(self.certificates_page(style, cx)),
            "system-settings.http-proxy" => Some(self.http_proxy_page(style, cx)),
            "system-settings.passwords" => Some(self.passwords_page(style, cx)),
            "system-settings.language-region" => Some(self.language_region_page(style, cx)),
            "file-colors" => Some(self.file_colors_page(style, cx)),
            "scopes" => Some(self.scopes_page(style, cx)),
            "notifications" => Some(self.notifications_page(style, cx)),
            "data-editors" => Some(self.data_editors_page(style, cx)),
            "quick-lists" => Some(self.quick_lists_page(style, cx)),
            "required-plugins" => Some(self.required_plugins_page(style, cx)),
            "trusted-locations" => Some(self.trusted_locations_page(style, cx)),
            "path-variables" => Some(self.path_variables_page(style, cx)),
            "presentation-assistant" => Some(self.presentation_assistant_page(style, cx)),
            "keymap" => Some(self.keymap_page(style, cx)),
            "backup-sync" => Some(self.backup_sync_page(style, cx)),
            "editor.general.breadcrumbs" => Some(self.breadcrumbs_page(style, cx)),
            "editor.general.console" => Some(self.editor_console_page(style, cx)),
            "sticky-lines" => Some(self.sticky_lines_page(style, cx)),
            "editor.code.folding" => Some(self.editor_folding_page(style, cx)),
            "editor.general.import" => Some(self.editor_import_page(style, cx)),
            "editor.live-templates" => Some(self.live_templates_page(style, cx)),
            "tools.actions-on-save" => Some(self.actions_on_save_page(style, cx)),
            "editor.console-font" => Some(self.console_font_page(style, cx)),
            "tools.external-tools" => Some(self.external_tools_page(style, cx)),
            "plugins" => Some(self.plugins_page(style, node, cx)),
            "advanced-settings" => Some(self.operations_page(style, node, cx)),
            "generic.page" => self.generic_page(page_id, node, style, cx),
            crate::settings_catalog::LEGACY_PLUGIN_PAGE_FACTORY_KEY => {
                Some(self.plugin_page(style, node, cx))
            }
            _ => None,
        }
    }
}

pub struct IdeaSettingsPagesController {
    pages: Entity<IdeaSettingsPages>,
    _subscriptions: Vec<Subscription>,
    module_widths: Vec<(String, f32)>,
}

impl IdeaSettingsPagesController {
    /// 产品设置页实体（供宿主/集成测试观察草稿状态；控制器内部持有）。
    pub fn pages_entity(&self) -> Entity<IdeaSettingsPages> {
        self.pages.clone()
    }
}

impl SettingsPagesController for IdeaSettingsPagesController {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn default_page(&self) -> Option<String> {
        Some("look-feel".to_string())
    }

    fn inputs(&self, cx: &App) -> Vec<Entity<InputState>> {
        self.pages.read(cx).inputs()
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.pages.read(cx).is_dirty(cx)
    }

    fn page_dirty(&self, page_id: &str, cx: &App) -> bool {
        self.pages.read(cx).page_dirty(page_id, cx)
    }

    fn page_content_width(&self, page_id: &str) -> Option<f32> {
        if let Some(width) = match page_id {
            "look-feel" => Some(640.),
            "data-editors" => Some(692.),
            "editor.general.console" => Some(582.),
            "editor.code.folding" => Some(582.),
            "editor.general.import" => Some(582.),
            _ => None,
        } {
            return Some(width);
        }
        self.module_widths
            .iter()
            .find(|(id, _)| id == page_id)
            .map(|(_, width)| *width)
    }

    fn validate(&self, cx: &App) -> Result<(), (String, String)> {
        self.pages.read(cx).validate_pages(cx)
    }

    fn apply(
        &mut self,
        cx: &mut App,
        context: &SettingsApplyContext,
    ) -> Result<(), (String, String)> {
        self.pages
            .update(cx, |pages, cx| pages.apply_pages(cx, context))
    }

    fn mark_saved(&mut self, _: &mut App) {}

    fn discard_page(&mut self, page_id: &str, window: &mut Window, cx: &mut App) {
        self.pages
            .update(cx, |pages, cx| pages.discard_page(page_id, window, cx));
    }

    fn consume_settings_events(
        &mut self,
        window: &mut Window,
        cx: &mut App,
        events: &[keyide_platform::settings::SettingsChanged],
    ) {
        self.pages
            .update(cx, |pages, cx| pages.consume_events(window, cx, events));
    }

    fn on_catalog_changed(&mut self, tree: &[TreeNode], window: &mut Window, cx: &mut App) {
        self.pages.update(cx, |pages, cx| {
            pages.sync_catalog(tree, window, cx);
        });
    }

    fn render_page(
        &self,
        page_id: &str,
        factory_key: &str,
        node: &TreeNode,
        style: &keyide_ui::api::design::Settings,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.pages.update(cx, |pages, cx| {
            pages.render_factory_page(page_id, factory_key, node, style, cx)
        })
    }
}

pub struct IdeaSettingsPagesProvider;

impl SettingsPagesProvider for IdeaSettingsPagesProvider {
    fn create(
        &self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        init: &SettingsPageInit,
    ) -> Box<dyn SettingsPagesController> {
        let init = SettingsPageInit {
            application: init.application.clone(),
            project: init.project.clone(),
            settings_service: init.settings_service.clone(),
            parent_window: init.parent_window,
            window: init.window,
            view: init.view.clone(),
        };
        let pages = cx.new(|cx| IdeaSettingsPages::new(window, cx, &init));
        let module_widths = pages.read(cx).module_content_widths();
        let subscription = cx.observe(&pages, |_, _, cx| cx.notify());
        Box::new(IdeaSettingsPagesController {
            pages,
            _subscriptions: vec![subscription],
            module_widths,
        })
    }
}

pub fn provider() -> Rc<dyn SettingsPagesProvider> {
    Rc::new(IdeaSettingsPagesProvider)
}

/// 安装 IDEA 设置页提供者（产品安装时调用）。
pub fn install(cx: &mut App) {
    keyide_ui::api::settings::ui::install_settings_pages_provider(cx, provider());
}

/// IDEA 设置目录提供者（静态分类树 + 插件页合并）。
pub struct IdeaSettingsCatalogProvider;

impl keyide_ui::api::settings::ui::SettingsCatalogProvider for IdeaSettingsCatalogProvider {
    fn build_tree(&self, application: Option<&Application>) -> Vec<TreeNode> {
        crate::settings_catalog::build_tree(application)
    }
}

pub fn catalog_provider() -> Rc<dyn keyide_ui::api::settings::ui::SettingsCatalogProvider> {
    Rc::new(IdeaSettingsCatalogProvider)
}

pub fn install_catalog(cx: &mut App) {
    keyide_ui::api::settings::ui::install_settings_catalog_provider(cx, catalog_provider());
}

pub fn install_if_missing(cx: &mut App) {
    if keyide_ui::api::settings::ui::settings_pages_provider(cx).is_none() {
        install(cx);
    }
    if keyide_ui::api::settings::ui::settings_catalog_provider(cx).is_none() {
        install_catalog(cx);
    }
}

/// 供测试/产品入口直接读取产品动作目录式设置页贡献（无需 GPUI 上下文）。
pub fn catalog_tree_for(application: Option<&Application>) -> Vec<TreeNode> {
    crate::settings_catalog::build_tree(application)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_ui::api::settings::ui::tree::NodeKind;

    fn find<'a>(nodes: &'a [TreeNode], id: &str) -> Option<&'a TreeNode> {
        for node in nodes {
            if node.id == id {
                return Some(node);
            }
            if let Some(found) = find(&node.children, id) {
                return Some(found);
            }
        }
        None
    }

    #[test]
    fn idea_settings_providers_expose_catalog_tree_and_page_providers() {
        let tree = catalog_tree_for(None);
        assert!(tree.len() >= 10, "IDEA 顶层设置分组应齐全");
        for (id, factory_key) in [
            ("look-feel", "look-feel"),
            ("keymap", "keymap"),
            ("backup-sync", "backup-sync"),
            ("editor.general.breadcrumbs", "editor.general.breadcrumbs"),
            ("editor.general.console", "editor.general.console"),
            ("editor.general.sticky-lines", "sticky-lines"),
            ("editor.code.folding", "editor.code.folding"),
            ("editor.general.import", "editor.general.import"),
            ("editor.live-templates", "editor.live-templates"),
            ("tools.actions-on-save", "tools.actions-on-save"),
            ("editor.console-font", "editor.console-font"),
            ("tools.external-tools", "tools.external-tools"),
            ("plugins", "plugins"),
            ("notifications", "notifications"),
            ("data-editors", "data-editors"),
            ("quick-lists", "quick-lists"),
            ("required-plugins", "required-plugins"),
            ("trusted-locations", "trusted-locations"),
            ("path-variables", "path-variables"),
            ("presentation-assistant", "presentation-assistant"),
            ("advanced-settings", "advanced-settings"),
            ("editor.reader-mode", "editor.reader-mode"),
            ("vcs.changelist", "vcs.changelist"),
            ("vcs.confirmation", "vcs.confirmation"),
            ("vcs.issue-navigation", "vcs.issue-navigation"),
            ("vcs.log", "vcs.log"),
            ("vcs.shelf", "vcs.shelf"),
            ("vcs.mapping", "vcs.mapping"),
            ("vcs.commit", "vcs-commit"),
            ("vcs.file-status-colors", "vcs.file-status-colors"),
            ("vcs.gitlab", "vcs.gitlab"),
        ] {
            let node = find(&tree, id).unwrap_or_else(|| panic!("缺少页面 {id}"));
            assert_eq!(node.kind, NodeKind::Page);
            assert_eq!(node.factory_key.as_deref(), Some(factory_key));
        }
        assert_eq!(
            find(&tree, "group.appearance").map(|node| node.kind),
            Some(NodeKind::Group)
        );
        let catalog = catalog_provider();
        assert_eq!(catalog.build_tree(None).len(), tree.len());
        let pages = provider();
        assert!(std::rc::Rc::strong_count(&pages) >= 1);
    }
}
