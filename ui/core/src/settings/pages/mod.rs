//! IDEA 产品设置页：键位/外观/插件/运维/12 个像素对齐页/插件 schema 页。
//!
//! SET-2 起 keyide 自有的运行配置/调试适配器/测试命令/语言服务器页不再出现在设置树与
//! 设置窗口路由中（底层数据契约保留在平台/UI schema）；特征见 PLAN §4.2。
//! 通过 `crate::api::settings::ui::{SettingsPagesProvider, SettingsPagesController}` 接入通用设置壳；
//! 产品运行时副作用经 `crate::api::host::{ActionHost, SettingsHost}` 调用。

mod accessibility;
mod actions_on_save_page;
mod advanced_settings_page;
mod appearance;
mod breadcrumbs_page;
mod build_debugger_page;
mod build_run_widget_page;
mod build_tools_page;
mod certificates_page;
mod completion_inline_page;
mod console_font_page;
mod data_editors_page;
mod date_format_page;
mod default_exclusions_page;
mod editor_code_editing_page;
mod editor_code_postfix_page;
mod editor_code_style_page;
mod editor_completion_popup_page;
mod editor_console_page;
mod editor_encoding_page;
mod editor_file_types_page;
mod editor_folding_page;
mod editor_font_page;
mod editor_general_appearance_page;
mod editor_general_gutter_icons_page;
mod editor_general_tabs_page;
mod editor_grazi_page;
mod editor_import_page;
mod editor_inlay_hints_page;
mod editor_inspections_page;
mod editor_intentions_page;
mod editor_language_injection_page;
mod editor_spelling_page;
mod editor_templates_page;
mod external_diff_tools_page;
mod external_tools_page;
pub mod factory_registry;
mod file_colors_page;
pub mod form;
mod forms;
mod generic;
mod http_proxy_page;
mod keymap;
pub mod keymap_data;
mod language_default_xml_schemas_page;
mod language_json_schema_page;
mod language_json_schema_remote_page;
mod language_region_page;
mod language_xml_catalog_page;
mod live_preview_page;
mod live_templates_page;
mod menus_toolbars;
mod notifications_page;
mod owned_page;
mod passwords_page;
pub mod path_support;
mod path_variables_page;
mod plugin_page;
mod plugins_page;
mod presentation_assistant_page;
mod privacy_page;
pub mod product_data;
mod quick_lists_page;
pub mod raw_keys;
mod reader_mode_page;
mod registry;
mod required_plugins_page;
mod scopes_page;
mod smart_keys_pages;
mod spec;
mod startup_tasks_page;
mod template_data_languages_page;
pub use spec::{
    OptionKind, OptionSpec, SectionSpec, register_generic_page_spec, registered_page_spec,
};
mod sticky_lines_page;
mod trusted_locations_page;
mod updates_page;
pub mod widgets;

pub use generic::{GenericPageModule, GenericPagesDraft};

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use crate::api::kit::component::input::InputState;
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, SharedString, Subscription, WeakEntity,
    Window,
};
use crate::api::settings::ui::tree::TreeNode;
use crate::api::settings::ui::{
    SettingsApplyContext, SettingsPageChrome, SettingsPageInit, SettingsPagesController,
    SettingsPagesProvider, SettingsView,
};
use keyide_platform::application::{Application, Project};

use plugin_page::PluginPagesDraft;
use registry::{PageInitContext, SettingsPageModule};

pub fn tr(cx: &App, key: &str) -> SharedString {
    crate::api::host::host_application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}

pub fn tr_bundle(cx: &App, bundle: &str, key: &str) -> SharedString {
    crate::api::host::host_application(cx)
        .map(|application| application.i18n().text_or_key_in_bundle(bundle, key))
        .unwrap_or_else(|| key.to_string())
        .into()
}

pub fn tr_bundle_format(cx: &App, bundle: &str, key: &str, args: &[(&str, &str)]) -> SharedString {
    crate::api::host::host_application(cx)
        .map(|application| application.i18n().format_in_bundle(bundle, key, args))
        .unwrap_or_else(|| key.to_string())
        .into()
}

pub struct SettingsPagesHost {
    application: Option<Application>,
    project: Option<Project>,
    view: WeakEntity<SettingsView>,
    plugin_pages: PluginPagesDraft,
    leaf_pages: GenericPagesDraft,
    page_init: PageInitContext,
    modules: RefCell<Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>>>,
}

impl SettingsPagesHost {
    fn new(window: &mut Window, cx: &mut Context<Self>, init: &SettingsPageInit) -> Self {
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
        let leaf_pages =
            GenericPagesDraft::new(window, cx, init.application.as_ref(), settings.as_ref());
        let page_init = PageInitContext {
            application: init.application.clone(),
            project: init.project.clone(),
            settings: settings.clone(),
            view: init.view.clone(),
        };
        let modules: Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>> = vec![
            Box::new(reader_mode_page::init_page(window, cx, page_init.clone())),
            Box::new(accessibility::init_page(page_init.clone())),
            Box::new(language_default_xml_schemas_page::init_page(
                window,
                cx,
                page_init.clone(),
            )),
            Box::new(language_xml_catalog_page::init_page(
                window,
                cx,
                page_init.clone(),
            )),
            Box::new(language_json_schema_remote_page::init_page(
                window,
                cx,
                page_init.clone(),
            )),
            Box::new(language_json_schema_page::init_page(
                window,
                cx,
                page_init.clone(),
            )),
            Box::new(editor_spelling_page::init_page(
                window,
                cx,
                page_init.clone(),
            )),
            Box::new(editor_grazi_page::init_page(window, cx, page_init.clone())),
            Box::new(smart_keys_pages::init_page(
                window,
                cx,
                page_init.clone(),
                "editor.code.smart-keys.yaml",
            )),
            Box::new(smart_keys_pages::init_page(
                window,
                cx,
                page_init.clone(),
                "editor.code.smart-keys.json",
            )),
            Box::new(smart_keys_pages::init_page(
                window,
                cx,
                page_init.clone(),
                "editor.code.smart-keys.markdown",
            )),
            Box::new(smart_keys_pages::init_page(
                window,
                cx,
                page_init.clone(),
                "editor.code.smart-keys.html-css",
            )),
            Box::new(appearance::init_page(window, cx, &page_init)),
            Box::new(menus_toolbars::init_page(window, cx, &page_init)),
            Box::new(file_colors_page::init_page(window, cx, &page_init)),
            Box::new(scopes_page::init_page(window, cx, &page_init)),
            Box::new(notifications_page::init_page(window, cx, &page_init)),
            Box::new(updates_page::init_page(window, cx, &page_init)),
            Box::new(privacy_page::init_page(window, cx, &page_init)),
            Box::new(date_format_page::init_page(window, cx, &page_init)),
            Box::new(certificates_page::init_page(window, cx, &page_init)),
            Box::new(http_proxy_page::init_page(window, cx, &page_init)),
            Box::new(passwords_page::init_page(window, cx, &page_init)),
            Box::new(language_region_page::init_page(window, cx, &page_init)),
            Box::new(breadcrumbs_page::init_page(window, cx, &page_init)),
            Box::new(editor_console_page::init_page(window, cx, &page_init)),
            Box::new(sticky_lines_page::init_page(window, cx, &page_init)),
            Box::new(editor_folding_page::init_page(window, cx, &page_init)),
            Box::new(editor_import_page::init_page(window, cx, &page_init)),
            Box::new(live_templates_page::init_page(window, cx, &page_init)),
            Box::new(console_font_page::init_page(window, cx, &page_init)),
            Box::new(keymap::init_page(window, cx, &page_init)),
            Box::new(editor_completion_popup_page::init_page(
                window, cx, &page_init,
            )),
            Box::new(completion_inline_page::CompletionInlinePageModule),
            Box::new(editor_general_appearance_page::init_page(
                window, cx, &page_init,
            )),
            Box::new(editor_general_tabs_page::init_page(window, cx, &page_init)),
            Box::new(editor_general_gutter_icons_page::init_page(
                window, cx, &page_init,
            )),
            Box::new(editor_code_postfix_page::init_page(window, cx, &page_init)),
            Box::new(editor_code_editing_page::init_page(window, cx, &page_init)),
            Box::new(editor_font_page::init_page(window, cx, &page_init)),
            Box::new(editor_code_style_page::init_page(window, cx, &page_init)),
            Box::new(editor_inspections_page::init_page(window, cx, &page_init)),
            Box::new(editor_templates_page::init_page(window, cx, &page_init)),
            Box::new(editor_encoding_page::init_page(window, cx, &page_init)),
            Box::new(editor_file_types_page::init_page(window, cx, &page_init)),
            Box::new(editor_inlay_hints_page::init_page(window, cx, &page_init)),
            Box::new(editor_intentions_page::init_page(window, cx, &page_init)),
            Box::new(editor_language_injection_page::init_page(
                window, cx, &page_init,
            )),
            Box::new(build_debugger_page::init_page(cx, &page_init)),
            Box::new(build_run_widget_page::init_page(cx, &page_init)),
            Box::new(build_tools_page::init_page(cx, &page_init)),
            Box::new(default_exclusions_page::init_page(window, cx, &page_init)),
            Box::new(template_data_languages_page::init_page(cx, &page_init)),
            Box::new(external_diff_tools_page::init_page(cx, &page_init)),
            Box::new(startup_tasks_page::init_page(cx, &page_init)),
            Box::new(live_preview_page::init_page(window, cx, &page_init)),
            Box::new(actions_on_save_page::init_page(window, cx, &page_init)),
            Box::new(external_tools_page::init_page(window, cx, &page_init)),
            Box::new(plugins_page::init_page(window, cx, &page_init)),
            Box::new(advanced_settings_page::init_page(window, cx, &page_init)),
            Box::new(data_editors_page::init_page(window, cx, &page_init)),
            Box::new(quick_lists_page::init_page(window, cx, &page_init)),
            Box::new(required_plugins_page::init_page(window, cx, &page_init)),
            Box::new(trusted_locations_page::init_page(window, cx, &page_init)),
            Box::new(path_variables_page::init_page(window, cx, &page_init)),
            Box::new(presentation_assistant_page::init_page(
                window, cx, &page_init,
            )),
        ];
        Self {
            application: init.application.clone(),
            project: init.project.clone(),
            view: init.view.clone(),
            plugin_pages,
            leaf_pages,
            page_init,
            modules: RefCell::new(modules),
        }
    }

    fn view_message(&self, message: &str, cx: &mut Context<Self>) {
        owned_page::show_message(&self.view, message, cx);
    }

    /// Typed readback for existing page diagnostics; the registry still owns every page.
    fn owned_page_state<'a, S: owned_page::OwnedPageState>(&self, cx: &'a App) -> &'a S {
        self.modules
            .borrow()
            .iter()
            .find_map(|module| {
                (module.as_ref() as &dyn Any).downcast_ref::<owned_page::OwnedPage<S>>()
            })
            .unwrap_or_else(|| panic!("设置页 {} 未注册", S::PAGE_ID))
            .state()
            .read(cx)
    }

    /// 插件设置页字段输入框。
    pub fn plugin_field_input(&self, page_id: &str, key: &str) -> Option<Entity<InputState>> {
        self.plugin_pages.field_input(page_id, key)
    }

    /// 新注册页面（`SettingsPageModule`）的字段展示值（测试/诊断）。
    pub fn form_field_value(&self, page_id: &str, field: &str) -> Option<String> {
        self.modules
            .borrow()
            .iter()
            .find(|module| module.page_id() == page_id)
            .and_then(|module| module.debug_value(self, field))
    }

    /// 解析当前页使用的设置服务（工程优先，其次应用服务）。
    pub(super) fn page_settings(&self) -> Option<keyide_platform::settings::SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    /// 新注册页面的输入框实体（测试/宿主驱动，可选实现）。
    pub fn form_input(&self, page_id: &str, field: &str) -> Option<Entity<InputState>> {
        self.modules
            .borrow()
            .iter()
            .find(|module| module.page_id() == page_id)
            .and_then(|module| module.debug_input(self, field))
    }

    fn module_content_widths(&self) -> Vec<(String, f32)> {
        self.modules
            .borrow()
            .iter()
            .filter_map(|module| {
                module
                    .content_width()
                    .map(|width| (module.page_id().to_string(), width))
            })
            .collect()
    }

    fn inputs(&self, cx: &App) -> Vec<Entity<InputState>> {
        let mut inputs = Vec::new();
        inputs.extend(self.plugin_pages.inputs());
        inputs.extend(self.leaf_pages.inputs());
        for module in self.modules.borrow().iter() {
            inputs.extend(module.input_entities(self, cx));
        }
        inputs
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.plugin_pages.is_dirty(cx)
            || self.leaf_pages.is_dirty(cx)
            || self
                .modules
                .borrow()
                .iter()
                .any(|module| module.is_dirty(self, cx))
    }

    fn page_dirty(&self, page_id: &str, cx: &App) -> bool {
        if let Some(module) = self
            .modules
            .borrow()
            .iter()
            .find(|module| module.page_id() == page_id)
        {
            return module.is_dirty(self, cx);
        }
        if let Some(id) = page_id.strip_prefix("plugin:") {
            return self.plugin_pages.page_dirty(id, cx);
        }
        self.plugin_pages.page_dirty(page_id, cx) || self.leaf_pages.page_dirty(page_id, cx)
    }

    fn validate_pages(&self, cx: &App) -> Result<(), (String, String)> {
        if let Some(application) =
            crate::api::host::host_application(cx).or_else(|| self.application.clone())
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
        for module in self.modules.borrow().iter() {
            if let Err(error) = module.validate(self, cx) {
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
        let module_updates: Vec<
            Vec<(
                String,
                keyide_platform::settings::SettingScope,
                keyide_platform::serde_json::Value,
            )>,
        > = {
            let host: &SettingsPagesHost = self;
            self.modules
                .borrow()
                .iter()
                .map(|module| module.build_updates(host, cx))
                .collect()
        };
        let has_module_updates = module_updates.iter().any(|updates| !updates.is_empty());

        if !plugin_updates.is_empty() || !leaf_updates.is_empty() || has_module_updates {
            use crate::api::settings::schema;
            schema::register_schema(project.application())
                .map_err(|error| ("look-feel".to_string(), error.to_string()))?;
            let transaction = project.settings_service().transaction(|transaction| {
                for (key, scope, value) in &plugin_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for (key, scope, value) in &leaf_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                for updates in &module_updates {
                    for (key, scope, value) in updates {
                        transaction.set_raw(key, *scope, value.clone())?;
                    }
                }
                Ok(())
            });
            if let Err(error) = transaction {
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error {
                    if let Some(module) = self
                        .modules
                        .borrow()
                        .iter()
                        .find(|module| module.owns_key(key))
                    {
                        return Err((module.page_id().to_string(), error.to_string()));
                    }
                    if let Some(page_id) = self.plugin_pages.page_for_key(key) {
                        return Err((format!("plugin:{page_id}"), error.to_string()));
                    }
                    if let Some(page_id) = self.leaf_pages.page_for_key(key) {
                        return Err((page_id.to_string(), error.to_string()));
                    }
                }
                return Err(("look-feel".to_string(), error.to_string()));
            }
        }
        self.plugin_pages.mark_saved(cx);
        self.leaf_pages.mark_saved(cx);
        let application = context
            .application
            .clone()
            .or_else(|| self.application.clone());
        let mut modules = self.modules.replace(Vec::new());
        let mut result = Ok(());
        for module in modules.iter_mut() {
            if let Err(error) = module.after_apply(self, application.as_ref(), cx) {
                result = Err((module.page_id().to_string(), error));
                break;
            }
        }
        *self.modules.borrow_mut() = modules;
        if module_updates
            .iter()
            .flatten()
            .any(|(key, _, _)| crate::editor::preferences::affects_presentation(key))
        {
            cx.refresh_windows();
        }
        result
    }

    /// 放弃指定页面的未保存草稿并重新从持久化设置加载（BHV-06）。
    fn discard_page(&mut self, page_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut modules = self.modules.replace(Vec::new());
        let found = if let Some(module) = modules
            .iter_mut()
            .find(|module| module.page_id() == page_id)
        {
            module.discard(self, window, cx);
            true
        } else {
            false
        };
        *self.modules.borrow_mut() = modules;
        if found {
            cx.notify();
            return;
        }
        if self.leaf_pages.has_page(page_id) {
            let settings = self.page_settings();
            self.leaf_pages
                .reload_page(page_id, window, cx, settings.as_ref());
            cx.notify();
            return;
        }
        let id = page_id.strip_prefix("plugin:").unwrap_or(page_id);
        let settings = self.page_settings();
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
        let mut modules = self.modules.replace(Vec::new());
        for module in modules.iter_mut() {
            module.on_settings_changed(self, window, cx, events);
        }
        *self.modules.borrow_mut() = modules;
    }

    fn sync_catalog(&mut self, tree: &[TreeNode], window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.page_settings();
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

    /// 按 factory key 懒实例化插件页模块（首次渲染该页时才调用工厂）。
    fn ensure_lazy_module(
        &self,
        page_id: &str,
        factory_key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .modules
            .borrow()
            .iter()
            .any(|module| module.factory_key() == factory_key || module.page_id() == page_id)
        {
            return;
        }
        let Some(factory) = factory_registry::page_factory(factory_key) else {
            return;
        };
        let module = factory(window, cx, &self.page_init);
        self.modules.borrow_mut().push(module);
    }

    /// 组合根页面工厂宿主：只按统一 `factory_key` 分发（SET-3 起不再匹配产品 `NodeKind`）。
    fn render_factory_page(
        &self,
        page_id: &str,
        factory_key: &str,
        node: &TreeNode,
        style: &crate::api::design::Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.ensure_lazy_module(page_id, factory_key, window, cx);
        if let Some(module) = self
            .modules
            .borrow()
            .iter()
            .find(|module| module.factory_key() == factory_key || module.page_id() == page_id)
        {
            return Some(module.render(self, node, style, cx));
        }
        match factory_key {
            "generic.page" => self.generic_page(page_id, node, style, cx),
            crate::settings::catalog::LEGACY_PLUGIN_PAGE_FACTORY_KEY => {
                Some(self.plugin_page(style, node, cx))
            }
            _ => None,
        }
    }
}

pub struct SettingsPagesHostController {
    pages: Entity<SettingsPagesHost>,
    _subscriptions: Vec<Subscription>,
    module_widths: Vec<(String, f32)>,
}

impl SettingsPagesHostController {
    /// 产品设置页实体（供宿主/集成测试观察草稿状态；控制器内部持有）。
    pub fn pages_entity(&self) -> Entity<SettingsPagesHost> {
        self.pages.clone()
    }
}

impl SettingsPagesController for SettingsPagesHostController {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn default_page(&self) -> Option<String> {
        Some("look-feel".to_string())
    }

    fn inputs(&self, cx: &App) -> Vec<Entity<InputState>> {
        self.pages.read(cx).inputs(cx)
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.pages.read(cx).is_dirty(cx)
    }

    fn page_dirty(&self, page_id: &str, cx: &App) -> bool {
        self.pages.read(cx).page_dirty(page_id, cx)
    }

    fn page_content_width(&self, page_id: &str) -> Option<f32> {
        self.module_widths
            .iter()
            .find(|(id, _)| id == page_id)
            .map(|(_, width)| *width)
    }

    fn page_chrome(
        &self,
        page_id: &str,
        style: &crate::api::design::Settings,
        cx: &mut App,
    ) -> SettingsPageChrome {
        self.pages.update(cx, |pages, cx| {
            pages
                .modules
                .borrow()
                .iter()
                .find(|module| module.page_id() == page_id)
                .map_or_else(SettingsPageChrome::default, |module| {
                    module.chrome(style, cx)
                })
        })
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
        style: &crate::api::design::Settings,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.pages.update(cx, |pages, cx| {
            pages.render_factory_page(page_id, factory_key, node, style, window, cx)
        })
    }
}

pub struct SettingsPagesHostProvider;

impl SettingsPagesProvider for SettingsPagesHostProvider {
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
        let pages = cx.new(|cx| SettingsPagesHost::new(window, cx, &init));
        let module_widths = pages.read(cx).module_content_widths();
        let subscription = cx.observe(&pages, |_, _, cx| cx.notify());
        Box::new(SettingsPagesHostController {
            pages,
            _subscriptions: vec![subscription],
            module_widths,
        })
    }
}

pub fn provider() -> Rc<dyn SettingsPagesProvider> {
    Rc::new(SettingsPagesHostProvider)
}

/// 安装 IDEA 设置页提供者（产品安装时调用）。
pub fn install(cx: &mut App) {
    crate::api::settings::ui::install_settings_pages_provider(cx, provider());
}

/// IDEA 设置目录提供者（静态分类树 + 插件页合并）。
pub struct SettingsCatalogHostProvider;

impl crate::api::settings::ui::SettingsCatalogProvider for SettingsCatalogHostProvider {
    fn build_tree(&self, application: Option<&Application>) -> Vec<TreeNode> {
        crate::settings::catalog::build_tree(application)
    }
}

pub fn catalog_provider() -> Rc<dyn crate::api::settings::ui::SettingsCatalogProvider> {
    Rc::new(SettingsCatalogHostProvider)
}

pub fn install_catalog(cx: &mut App) {
    crate::api::settings::ui::install_settings_catalog_provider(cx, catalog_provider());
}

pub fn install_if_missing(cx: &mut App) {
    if crate::api::settings::ui::settings_pages_provider(cx).is_none() {
        install(cx);
    }
    if crate::api::settings::ui::settings_catalog_provider(cx).is_none() {
        install_catalog(cx);
    }
}

/// 供测试/产品入口直接读取产品动作目录式设置页贡献（无需 GPUI 上下文）。
pub fn catalog_tree_for(application: Option<&Application>) -> Vec<TreeNode> {
    crate::settings::catalog::build_tree(application)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::settings::ui::tree::NodeKind;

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
