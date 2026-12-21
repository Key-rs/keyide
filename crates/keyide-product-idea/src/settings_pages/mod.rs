//! IDEA 产品设置页（F-5）：运行/调试/测试/语言服务器/键位/外观/插件/运维/插件 schema 页。
//!
//! 通过 `keyide_ui::settings::ui::{SettingsPagesProvider, SettingsPagesController}` 接入通用设置壳；
//! 产品运行时副作用经 `keyide_ui::host::{ActionHost, SettingsHost}` 调用。

mod accessibility;
mod appearance;
mod certificates_page;
mod date_format_page;
mod drafts;
mod file_colors_page;
mod fixture_specs;
mod forms;
mod generic;
mod http_proxy_page;
mod keymap;
mod language_region_page;
mod language_servers;
mod menus_toolbars;
mod operations_page;
mod passwords_page;
mod plugin_page;
mod plugins_page;
mod privacy_page;
mod scopes_page;
mod spec;
mod updates_page;

pub use generic::GenericPagesDraft;

use std::any::Any;
use std::rc::Rc;

use keyide_platform::application::{Application, Project};
use keyide_platform::debugger::DebugAdapterConfig;
use keyide_platform::settings::SettingScope;
use keyide_ui::kit::component::input::InputState;
use keyide_ui::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, SharedString, Subscription,
    WeakEntity, Window,
};
use keyide_ui::settings::ui::tree::{NodeKind, TreeNode};
use keyide_ui::settings::ui::{
    SettingsApplyContext, SettingsPageInit, SettingsPagesController, SettingsPagesProvider,
    SettingsView,
};

use drafts::{DebugDraft, RunDraft, TestDraft};
use keymap::KeymapState;
use language_servers::LanguageServersDraft;
use plugin_page::PluginPagesDraft;

pub fn tr(cx: &App, key: &str) -> SharedString {
    keyide_ui::host::host_application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}

pub(crate) fn default_debug_adapter_config() -> DebugAdapterConfig {
    crate::product_conventions::gdb_adapter_config()
}

pub struct IdeaSettingsPages {
    application: Option<Application>,
    project: Option<Project>,
    parent_window: Option<AnyWindowHandle>,
    view: WeakEntity<SettingsView>,
    run: RunDraft,
    debug: DebugDraft,
    test: TestDraft,
    language_servers: LanguageServersDraft,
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
    menus_scroll: keyide_ui::kit::ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl IdeaSettingsPages {
    fn new(window: &mut Window, cx: &mut Context<Self>, init: &SettingsPageInit) -> Self {
        let run = RunDraft::new(window, cx, init.project.as_ref());
        let debug = DebugDraft::new(window, cx, init.project.as_ref());
        let test = TestDraft::new(window, cx, init.project.as_ref());
        let language_servers = LanguageServersDraft::new(window, cx, init.project.as_ref());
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
        let mut subscriptions = vec![
            keymap::watch_input(&keymap.input, cx),
            date_format_page::watch_input(&date_format_ui.input, cx),
            certificates_page::watch_input(&certificates_ui.add_input, cx),
        ];
        subscriptions.extend(http_proxy_page::watch_inputs(&http_proxy_ui, cx));
        subscriptions.extend(passwords_page::watch_inputs(&passwords_ui, cx));
        subscriptions.extend(file_colors_page::watch_inputs(&file_colors_ui, cx));
        subscriptions.extend(scopes_page::watch_inputs(&scopes_ui, cx));
        Self {
            application: init.application.clone(),
            project: init.project.clone(),
            parent_window: init.parent_window,
            view: init.view.clone(),
            run,
            debug,
            test,
            language_servers,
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
            menus_scroll: keyide_ui::kit::ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// 运行配置页输入框（字段：`name` / `program` / `args` / `workdir`）。
    pub fn run_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "name" => Some(self.run.name.input.clone()),
            "program" => Some(self.run.program.input.clone()),
            "args" => Some(self.run.args.input.clone()),
            "workdir" => Some(self.run.workdir.input.clone()),
            _ => None,
        }
    }

    /// 调试适配器页输入框（字段：`command` / `args` / `env`）。
    pub fn debug_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "command" => Some(self.debug.command.input.clone()),
            "args" => Some(self.debug.args.input.clone()),
            "env" => Some(self.debug.env.input.clone()),
            _ => None,
        }
    }

    /// 测试命令页输入框（字段：`name` / `program` / `args` / `workdir`）。
    pub fn test_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "name" => Some(self.test.name.input.clone()),
            "program" => Some(self.test.program.input.clone()),
            "args" => Some(self.test.args.input.clone()),
            "workdir" => Some(self.test.workdir.input.clone()),
            _ => None,
        }
    }

    /// 当前语言服务器页作用域。
    pub fn language_servers_scope(&self) -> SettingScope {
        self.language_servers.scope
    }

    /// 指定语言服务器在给定作用域下是否启用。
    pub fn language_server_enabled(&self, server_id: &str, scope: SettingScope) -> Option<bool> {
        self.language_servers
            .entries
            .iter()
            .find(|entry| entry.id == server_id)
            .map(|entry| entry.fields(scope).enabled)
    }

    /// 指定语言服务器在给定作用域下的输入框（字段：`command` / `args` / `env`）。
    pub fn language_server_input(
        &self,
        server_id: &str,
        scope: SettingScope,
        field: &str,
    ) -> Option<Entity<InputState>> {
        let entry = self
            .language_servers
            .entries
            .iter()
            .find(|entry| entry.id == server_id)?;
        let fields = entry.fields(scope);
        match field {
            "command" => Some(fields.command.input.clone()),
            "args" => Some(fields.args.input.clone()),
            "env" => Some(fields.env.input.clone()),
            _ => None,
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

    /// 键位页输入框。
    pub fn keymap_input(&self) -> Entity<InputState> {
        self.keymap.input.clone()
    }

    /// 预选键位页动作。
    pub fn set_keymap_selected(&mut self, id: Option<String>) {
        self.keymap.selected = id;
    }

    fn inputs(&self) -> Vec<Entity<InputState>> {
        let mut inputs = Vec::new();
        inputs.extend(self.run.inputs());
        inputs.extend(self.debug.inputs());
        inputs.extend(self.test.inputs());
        inputs.extend(self.language_servers.inputs());
        inputs.push(self.keymap.input.clone());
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
        inputs
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.run.is_dirty(cx)
            || self.debug.is_dirty(cx)
            || self.test.is_dirty(cx)
            || self.language_servers.is_dirty(cx)
            || self.plugin_pages.is_dirty(cx)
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
    }

    fn page_dirty(&self, page_id: &str, cx: &App) -> bool {
        match page_id {
            "run" => self.run.is_dirty(cx),
            "debug" => self.debug.is_dirty(cx),
            "test" => self.test.is_dirty(cx),
            "language.servers" => self.language_servers.is_dirty(cx),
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
            other => other.strip_prefix("plugin:").map_or_else(
                || self.plugin_pages.page_dirty(other, cx) || self.leaf_pages.page_dirty(other, cx),
                |id| self.plugin_pages.page_dirty(id, cx),
            ),
        }
    }

    fn validate_pages(&self, cx: &App) -> Result<(), (String, String)> {
        if let Some(application) =
            keyide_ui::host::host_application(cx).or_else(|| self.application.clone())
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
        Ok(())
    }

    fn apply_pages(
        &mut self,
        cx: &mut Context<Self>,
        context: &SettingsApplyContext,
    ) -> Result<(), (String, String)> {
        let Some(project) = context.project.clone().or_else(|| self.project.clone()) else {
            return Err((
                "run".to_string(),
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
        let run_update = if self.run.is_dirty(cx) {
            let config = self
                .run
                .build(cx)
                .map_err(|message| ("run".to_string(), message))?;
            let list = self.run.updated_list(config.clone());
            Some((config, list))
        } else {
            None
        };
        let debug_update = if self.debug.is_dirty(cx) {
            Some(
                self.debug
                    .build(cx)
                    .map_err(|message| ("debug".to_string(), message))?,
            )
        } else {
            None
        };
        let test_update = if self.test.is_dirty(cx) {
            Some(
                self.test
                    .build(cx)
                    .map_err(|message| ("test".to_string(), message))?,
            )
        } else {
            None
        };
        let language_application = if self
            .language_servers
            .scope_dirty(SettingScope::Application, cx)
        {
            Some(
                self.language_servers
                    .build_scope(SettingScope::Application, cx)
                    .map_err(|message| ("language.servers".to_string(), message))?,
            )
        } else {
            None
        };
        let language_project = if self.language_servers.scope_dirty(SettingScope::Project, cx) {
            Some(
                self.language_servers
                    .build_scope(SettingScope::Project, cx)
                    .map_err(|message| ("language.servers".to_string(), message))?,
            )
        } else {
            None
        };
        let language_dirty = language_application.is_some() || language_project.is_some();

        if run_update.is_some()
            || debug_update.is_some()
            || test_update.is_some()
            || language_dirty
            || !plugin_updates.is_empty()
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
        {
            use keyide_ui::settings::schema;
            schema::register_schema(project.application())
                .map_err(|error| ("run".to_string(), error.to_string()))?;
            let transaction = project.settings_service().transaction(|transaction| {
                if let Some((_, list)) = &run_update {
                    transaction.set(&schema::run_configurations_key(), list.clone())?;
                }
                if let Some(config) = &debug_update {
                    transaction.set(&schema::debug_adapter_key(), config.clone())?;
                }
                if let Some(config) = &test_update {
                    transaction.set(&schema::test_command_key(), Some(config.clone()))?;
                }
                if let Some(settings) = &language_application {
                    transaction.set_in(
                        &schema::language_servers_key(),
                        SettingScope::Application,
                        settings.clone(),
                    )?;
                }
                if let Some(settings) = &language_project {
                    transaction.set_in(
                        &schema::language_servers_key(),
                        SettingScope::Project,
                        settings.clone(),
                    )?;
                }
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
                Ok(())
            });
            if let Err(error) = transaction {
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
                let page = match &error {
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == keyide_platform::execution::RUN_CONFIGURATIONS_KEY =>
                    {
                        "run"
                    }
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == schema::DEBUG_ADAPTER_KEY =>
                    {
                        "debug"
                    }
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == schema::TEST_COMMAND_KEY =>
                    {
                        "test"
                    }
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == schema::LANGUAGE_SERVERS_KEY =>
                    {
                        "language.servers"
                    }
                    _ if run_update.is_some() => "run",
                    _ if debug_update.is_some() => "debug",
                    _ if test_update.is_some() => "test",
                    _ => "language.servers",
                };
                return Err((page.to_string(), error.to_string()));
            }
            let host = keyide_ui::host::settings_host(cx);
            let window = Some(context.window);
            if let Some((config, list)) = run_update {
                if let Some(host) = &host {
                    host.reload_run(cx, window, &project);
                }
                self.run.mark_saved(cx, &config, list);
            }
            if debug_update.is_some() {
                if let Some(host) = &host {
                    host.reload_debug(cx, window);
                }
                self.debug.mark_saved(cx);
            }
            if let Some(config) = test_update {
                if let Some(host) = &host {
                    host.reload_tests(cx, window, &project);
                }
                self.test.mark_saved(cx, &config);
            }
            if language_dirty {
                if let Some(host) = &host {
                    host.reload_language(cx, window, &project);
                }
                self.language_servers.mark_saved(cx);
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
        Ok(())
    }

    /// 放弃指定页面的未保存草稿并重新从持久化设置加载（BHV-06）。
    fn discard_page(&mut self, page_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        use keyide_ui::settings::schema;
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
        match page_id {
            "run" => {
                if let Some(project) = self.project.clone()
                    && let Ok(list) = schema::load_run_configurations(&project)
                {
                    self.run.reload(window, cx, list);
                }
            }
            "debug" => {
                if let Some(project) = self.project.clone()
                    && let Ok(config) = schema::load_debug_adapter(&project)
                {
                    self.debug.reload(window, cx, &config);
                }
            }
            "test" => {
                if let Some(project) = self.project.clone()
                    && let Ok(config) = schema::load_test_command(&project)
                {
                    self.test.reload(window, cx, config.as_ref());
                }
            }
            "language.servers" => {
                let scope = self.language_servers.scope;
                if let Some(project) = self.project.clone() {
                    self.language_servers
                        .reload_scope(window, cx, &project, scope);
                }
            }
            other => {
                let id = other.strip_prefix("plugin:").unwrap_or(other);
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
            }
        }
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
        let mut reload_run = false;
        let mut reload_debug = false;
        let mut reload_test = false;
        for event in events {
            if event.key == keyide_ui::settings::schema::LANGUAGE_SERVERS_KEY {
                if matches!(
                    event.scope,
                    SettingScope::Application | SettingScope::Project
                ) && !self.language_servers.scope_dirty(event.scope, cx)
                {
                    self.language_servers
                        .reload_scope(window, cx, &project, event.scope);
                }
                continue;
            }
            if event.scope != SettingScope::Project {
                continue;
            }
            match event.key.as_str() {
                keyide_platform::execution::RUN_CONFIGURATIONS_KEY if !self.run.is_dirty(cx) => {
                    reload_run = true;
                }
                keyide_ui::settings::schema::DEBUG_ADAPTER_KEY if !self.debug.is_dirty(cx) => {
                    reload_debug = true;
                }
                keyide_ui::settings::schema::TEST_COMMAND_KEY if !self.test.is_dirty(cx) => {
                    reload_test = true;
                }
                _ => {}
            }
        }
        if reload_run
            && let Ok(list) = keyide_ui::settings::schema::load_run_configurations(&project)
        {
            self.run.reload(window, cx, list);
        }
        if reload_debug
            && let Ok(config) = keyide_ui::settings::schema::load_debug_adapter(&project)
        {
            self.debug.reload(window, cx, &config);
        }
        if reload_test && let Ok(config) = keyide_ui::settings::schema::load_test_command(&project)
        {
            self.test.reload(window, cx, config.as_ref());
        }
        let settings = Some(project.settings_service().clone());
        self.leaf_pages
            .consume_events(window, cx, settings.as_ref(), events);
    }

    fn render_page_inner(
        &self,
        page_id: &str,
        kind: NodeKind,
        node: &TreeNode,
        style: &keyide_ui::design::Settings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        match kind {
            NodeKind::Run => Some(self.run_page(style)),
            NodeKind::Debug => Some(self.debug_page(style)),
            NodeKind::Test => Some(self.test_page(style)),
            NodeKind::LanguageServers => Some(self.language_servers_page(style, cx)),
            NodeKind::Keymap => Some(self.keymap_page(style, cx)),
            NodeKind::Appearance => Some(self.appearance_page(style, cx)),
            NodeKind::Plugins => Some(self.plugins_page(style, node, cx)),
            NodeKind::Operations => Some(self.operations_page(style, node, cx)),
            NodeKind::Plugin => Some(self.plugin_page(style, node, cx)),
            NodeKind::Placeholder if page_id == "accessibility" => {
                Some(self.accessibility_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "system-settings.updates" => {
                Some(self.updates_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "system-settings.privacy" => {
                Some(self.privacy_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "system-settings.date-format" => {
                Some(self.date_format_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "system-settings.certificates" => {
                Some(self.certificates_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "system-settings.http-proxy" => {
                Some(self.http_proxy_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "system-settings.passwords" => {
                Some(self.passwords_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "file-colors" => {
                Some(self.file_colors_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "scopes" => Some(self.scopes_page(style, cx)),
            NodeKind::Placeholder if page_id == "system-settings.language-region" => {
                Some(self.language_region_page(style, cx))
            }
            NodeKind::Placeholder if page_id == "menus-toolbars" => {
                Some(self.menus_toolbars_page(style, cx))
            }
            NodeKind::Placeholder => self.generic_page(page_id, node, style, cx),
            NodeKind::Group => None,
        }
    }
}

pub struct IdeaSettingsPagesController {
    pages: Entity<IdeaSettingsPages>,
    _subscriptions: Vec<Subscription>,
}

impl IdeaSettingsPagesController {
    /// 产品设置页实体（供宿主/集成测试观察草稿状态；控制器内部持有）。
    pub fn pages_entity(&self) -> Entity<IdeaSettingsPages> {
        self.pages.clone()
    }

    pub fn keymap_input(&self, cx: &App) -> Entity<InputState> {
        self.pages.read(cx).keymap.input.clone()
    }

    pub fn set_keymap_selected(&self, id: Option<String>, cx: &mut App) {
        self.pages.update(cx, |pages, _| pages.keymap.selected = id);
    }

    pub fn select_keymap_action(&self, id: String, cx: &mut App) {
        self.pages
            .update(cx, |pages, cx| pages.select_keymap_action(id, cx));
    }

    pub fn submit_keymap_shortcut(&self, cx: &mut App) {
        self.pages
            .update(cx, |pages, cx| pages.submit_keymap_shortcut(cx));
    }
}

impl SettingsPagesController for IdeaSettingsPagesController {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn default_page(&self) -> Option<String> {
        Some("run".to_string())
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
        match page_id {
            "look-feel" => Some(640.),
            _ => None,
        }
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

    fn render_page(
        &self,
        page_id: &str,
        kind: NodeKind,
        node: &TreeNode,
        style: &keyide_ui::design::Settings,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.pages.update(cx, |pages, cx| {
            pages.render_page_inner(page_id, kind, node, style, cx)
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
        let subscription = cx.observe(&pages, |_, _, cx| cx.notify());
        Box::new(IdeaSettingsPagesController {
            pages,
            _subscriptions: vec![subscription],
        })
    }
}

pub fn provider() -> Rc<dyn SettingsPagesProvider> {
    Rc::new(IdeaSettingsPagesProvider)
}

/// 安装 IDEA 设置页提供者（产品安装时调用）。
pub fn install(cx: &mut App) {
    keyide_ui::settings::ui::install_settings_pages_provider(cx, provider());
}

/// IDEA 设置目录提供者（静态分类树 + 插件页合并）。
pub struct IdeaSettingsCatalogProvider;

impl keyide_ui::settings::ui::SettingsCatalogProvider for IdeaSettingsCatalogProvider {
    fn build_tree(&self, application: Option<&Application>) -> Vec<TreeNode> {
        crate::settings_catalog::build_tree(application)
    }
}

pub fn catalog_provider() -> Rc<dyn keyide_ui::settings::ui::SettingsCatalogProvider> {
    Rc::new(IdeaSettingsCatalogProvider)
}

pub fn install_catalog(cx: &mut App) {
    keyide_ui::settings::ui::install_settings_catalog_provider(cx, catalog_provider());
}

pub fn install_if_missing(cx: &mut App) {
    if keyide_ui::settings::ui::settings_pages_provider(cx).is_none() {
        install(cx);
    }
    if keyide_ui::settings::ui::settings_catalog_provider(cx).is_none() {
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
    use keyide_ui::settings::ui::tree::NodeKind;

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
        assert_eq!(
            find(&tree, "look-feel").map(|node| node.kind),
            Some(NodeKind::Appearance)
        );
        assert_eq!(
            find(&tree, "keymap").map(|node| node.kind),
            Some(NodeKind::Keymap)
        );
        assert_eq!(
            find(&tree, "plugins").map(|node| node.kind),
            Some(NodeKind::Plugins)
        );
        let catalog = catalog_provider();
        assert_eq!(catalog.build_tree(None).len(), tree.len());
        let pages = provider();
        assert!(std::rc::Rc::strong_count(&pages) >= 1);
    }
}
