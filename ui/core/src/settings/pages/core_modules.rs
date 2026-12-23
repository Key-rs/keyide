//! 核心设置页模块注册表：把原本散落在 `SettingsPagesHost` 大 `match`/OR 链中的
//! 32 个核心页统一接入 `SettingsPageModule` 契约。
//!
//! 核心页当前仍复用宿主持有的草稿状态（由 `SettingsPagesHost` 管理生命周期与 UI 状态），
//! 模块本身无状态、只做统一分发；插件页可自持状态或忽略 `host` 参数。

use gpui_kit::component::input::InputState;
use gpui_kit::{AnyElement, App, Context, Entity, Window};
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::SettingScope;

use crate::design::Settings;
use crate::settings::ui::page_module::SettingsPageModule;
use crate::settings::ui::tree::TreeNode;

use super::SettingsPagesHost;

type DirtyFn = Box<dyn Fn(&SettingsPagesHost, &App) -> bool>;
type ValidateFn = Box<dyn Fn(&SettingsPagesHost, &App) -> Result<(), String>>;
type UpdatesFn = Box<dyn Fn(&SettingsPagesHost, &App) -> Vec<(String, SettingScope, Value)>>;
type MarkSavedFn = Box<dyn Fn(&mut SettingsPagesHost, &App)>;
type DiscardFn = Box<dyn Fn(&mut SettingsPagesHost, &mut Window, &mut Context<SettingsPagesHost>)>;
type RenderFn = Box<
    dyn Fn(&SettingsPagesHost, &TreeNode, &Settings, &mut Context<SettingsPagesHost>) -> AnyElement,
>;
type InputsFn = Box<dyn Fn(&SettingsPagesHost) -> Vec<Entity<InputState>>>;
type AfterApplyFn = Box<
    dyn Fn(
        &mut SettingsPagesHost,
        Option<&Application>,
        &mut Context<SettingsPagesHost>,
    ) -> Result<(), String>,
>;
type OwnsKeyFn = Box<dyn Fn(&str) -> bool>;

struct CorePage {
    page_id: &'static str,
    factory_key: &'static str,
    key_prefix: &'static str,
    content_width: Option<f32>,
    inputs: Option<InputsFn>,
    dirty: DirtyFn,
    validate: Option<ValidateFn>,
    updates: Option<UpdatesFn>,
    mark_saved: Option<MarkSavedFn>,
    discard: Option<DiscardFn>,
    render: Option<RenderFn>,
    after_apply: Option<AfterApplyFn>,
    owns_key: Option<OwnsKeyFn>,
}

impl CorePage {
    fn new(
        page_id: &'static str,
        factory_key: &'static str,
        key_prefix: &'static str,
        dirty: impl Fn(&SettingsPagesHost, &App) -> bool + 'static,
    ) -> Self {
        Self {
            page_id,
            factory_key,
            key_prefix,
            content_width: None,
            inputs: None,
            dirty: Box::new(dirty),
            validate: None,
            updates: None,
            mark_saved: None,
            discard: None,
            render: None,
            after_apply: None,
            owns_key: None,
        }
    }

    fn width(mut self, width: f32) -> Self {
        self.content_width = Some(width);
        self
    }

    fn inputs(
        mut self,
        inputs: impl Fn(&SettingsPagesHost) -> Vec<Entity<InputState>> + 'static,
    ) -> Self {
        self.inputs = Some(Box::new(inputs));
        self
    }

    fn validate(
        mut self,
        validate: impl Fn(&SettingsPagesHost, &App) -> Result<(), String> + 'static,
    ) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    fn updates(
        mut self,
        updates: impl Fn(&SettingsPagesHost, &App) -> Vec<(String, SettingScope, Value)> + 'static,
    ) -> Self {
        self.updates = Some(Box::new(updates));
        self
    }

    fn mark_saved(mut self, mark_saved: impl Fn(&mut SettingsPagesHost, &App) + 'static) -> Self {
        self.mark_saved = Some(Box::new(mark_saved));
        self
    }

    fn discard(
        mut self,
        discard: impl Fn(&mut SettingsPagesHost, &mut Window, &mut Context<SettingsPagesHost>) + 'static,
    ) -> Self {
        self.discard = Some(Box::new(discard));
        self
    }

    fn render(
        mut self,
        render: impl Fn(
            &SettingsPagesHost,
            &TreeNode,
            &Settings,
            &mut Context<SettingsPagesHost>,
        ) -> AnyElement
        + 'static,
    ) -> Self {
        self.render = Some(Box::new(render));
        self
    }

    fn after_apply(
        mut self,
        after_apply: impl Fn(
            &mut SettingsPagesHost,
            Option<&Application>,
            &mut Context<SettingsPagesHost>,
        ) -> Result<(), String>
        + 'static,
    ) -> Self {
        self.after_apply = Some(Box::new(after_apply));
        self
    }

    fn owns_key(mut self, owns_key: impl Fn(&str) -> bool + 'static) -> Self {
        self.owns_key = Some(Box::new(owns_key));
        self
    }
}

impl SettingsPageModule<SettingsPagesHost> for CorePage {
    fn page_id(&self) -> &'static str {
        self.page_id
    }

    fn factory_key(&self) -> &'static str {
        self.factory_key
    }

    fn key_prefix(&self) -> &'static str {
        self.key_prefix
    }

    fn content_width(&self) -> Option<f32> {
        self.content_width
    }

    fn input_entities(&self, host: &SettingsPagesHost) -> Vec<Entity<InputState>> {
        self.inputs
            .as_ref()
            .map_or_else(Vec::new, |inputs| inputs(host))
    }

    fn is_dirty(&self, host: &SettingsPagesHost, cx: &App) -> bool {
        (self.dirty)(host, cx)
    }

    fn validate(&self, host: &SettingsPagesHost, cx: &App) -> Result<(), String> {
        match &self.validate {
            Some(validate) => validate(host, cx),
            None => Ok(()),
        }
    }

    fn build_updates(
        &self,
        host: &SettingsPagesHost,
        cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        match &self.updates {
            Some(updates) => updates(host, cx),
            None => Vec::new(),
        }
    }

    fn mark_saved(&mut self, host: &mut SettingsPagesHost, cx: &App) {
        if let Some(mark_saved) = &self.mark_saved {
            mark_saved(host, cx);
        }
    }

    fn discard(
        &mut self,
        host: &mut SettingsPagesHost,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        if let Some(discard) = &self.discard {
            discard(host, window, cx);
        }
    }

    fn render(
        &self,
        host: &SettingsPagesHost,
        node: &TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let render = self
            .render
            .as_ref()
            .unwrap_or_else(|| panic!("核心设置页 {} 缺少 render 实现", self.page_id));
        render(host, node, style, cx)
    }

    fn owns_key(&self, key: &str) -> bool {
        match &self.owns_key {
            Some(owns_key) => owns_key(key),
            None => super::settings_key_owned(self.key_prefix, key),
        }
    }

    fn after_apply(
        &mut self,
        host: &mut SettingsPagesHost,
        application: Option<&Application>,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Result<(), String> {
        match &self.after_apply {
            Some(after_apply) => after_apply(host, application, cx),
            None => {
                if let Some(mark_saved) = &self.mark_saved {
                    mark_saved(host, cx);
                }
                Ok(())
            }
        }
    }
}

/// 全部核心页模块（用于 `SettingsPagesHost::new` 一次性注册；均为轻量无状态分发器）。
pub(super) fn core_pages() -> Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>> {
    let mut pages = Vec::new();
    pages.extend(appearance_pages());
    pages.extend(system_pages());
    pages.extend(editor_pages());
    pages.push(Box::new(
        super::completion_inline_page::CompletionInlinePageModule,
    ));
    pages.extend(tool_pages());
    pages.extend(data_pages());
    pages
}

fn appearance_pages() -> Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>> {
    vec![
        Box::new(
            CorePage::new("look-feel", "look-feel", "", |h, _| {
                h.appearance_ui.is_dirty()
            })
            .width(640.)
            .inputs(|h| {
                h.appearance_ui
                    .background_input_for_settings()
                    .into_iter()
                    .collect()
            })
            .updates(|h, _| h.appearance_ui.build_updates())
            .mark_saved(|h, _| h.appearance_ui.mark_saved())
            .discard(|h, w, cx| h.appearance_discard(w, cx))
            .render(|h, _, s, cx| h.appearance_page(s, cx))
            .after_apply(|h, app, cx| {
                if let Some(app) = app {
                    h.appearance_apply_theme(app, cx)?;
                }
                h.appearance_ui.mark_saved();
                Ok(())
            }),
        ),
        Box::new(
            CorePage::new("accessibility", "accessibility", "", |h, _| {
                h.accessibility_ui.is_dirty()
            })
            .updates(|h, _| h.accessibility_ui.build_updates())
            .mark_saved(|h, _| h.accessibility_ui.mark_saved())
            .discard(|h, _, cx| h.accessibility_discard(cx))
            .render(|h, _, s, cx| h.accessibility_page(s, cx)),
        ),
        Box::new(
            CorePage::new("menus-toolbars", "menus-toolbars", "", |h, _| {
                h.menus_ui.is_dirty()
            })
            .inputs(|h| vec![h.menus_ui.search.clone(), h.menus_ui.edit_input.clone()])
            .updates(|h, _| h.menus_ui.build_updates())
            .mark_saved(|h, _| h.menus_ui.mark_saved())
            .discard(|h, w, cx| h.menus_discard(w, cx))
            .render(|h, _, s, cx| h.menus_toolbars_page(s, cx)),
        ),
        Box::new(
            CorePage::new("file-colors", "file-colors", "", |h, _| {
                h.file_colors_ui.is_dirty()
            })
            .inputs(|h| h.file_colors_ui.input_entities())
            .updates(|h, _| h.file_colors_updates())
            .mark_saved(|h, _| h.file_colors_mark_saved())
            .discard(|h, w, cx| h.file_colors_discard(w, cx))
            .render(|h, _, s, cx| h.file_colors_page(s, cx)),
        ),
        Box::new(
            CorePage::new("scopes", "scopes", "", |h, cx| h.scopes_ui.is_dirty(cx))
                .inputs(|h| h.scopes_ui.input_entities())
                .validate(|h, cx| h.validate_scopes(cx))
                .updates(|h, cx| h.scopes_updates(cx))
                .mark_saved(|h, cx| h.scopes_mark_saved(cx))
                .discard(|h, w, cx| h.scopes_discard(w, cx))
                .render(|h, _, s, cx| h.scopes_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "notifications",
                "notifications",
                key_prefix("notifications."),
                |h, _| h.notifications_ui.is_dirty(),
            )
            .updates(|h, _| h.notifications_ui.build_updates())
            .discard(|h, _, cx| h.notifications_discard(cx))
            .render(|h, _, s, cx| h.notifications_page(s, cx))
            .after_apply(|h, app, _| {
                h.notifications_ui.mark_saved();
                if let Some(app) = app {
                    h.notifications_apply_runtime(app);
                }
                Ok(())
            }),
        ),
    ]
}

fn system_pages() -> Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>> {
    vec![
        Box::new(
            CorePage::new(
                "system-settings.updates",
                "system-settings.updates",
                "",
                |h, _| h.updates_ui.is_dirty(),
            )
            .updates(|h, _| h.updates_ui.build_updates())
            .mark_saved(|h, _| h.updates_ui.mark_saved())
            .discard(|h, _, cx| h.updates_discard(cx))
            .render(|h, _, s, cx| h.updates_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "system-settings.privacy",
                "system-settings.privacy",
                "",
                |h, _| h.privacy_ui.is_dirty(),
            )
            .updates(|h, _| h.privacy_ui.build_updates())
            .mark_saved(|h, _| h.privacy_ui.mark_saved())
            .discard(|h, _, cx| h.privacy_discard(cx))
            .render(|h, _, s, cx| h.privacy_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "system-settings.date-format",
                "system-settings.date-format",
                "",
                |h, cx| h.date_format_is_dirty(cx),
            )
            .inputs(|h| vec![h.date_format_ui.input.clone()])
            .validate(|h, cx| h.validate_date_format(cx))
            .updates(|h, cx| h.date_format_updates(cx))
            .mark_saved(|h, cx| h.date_format_mark_saved(cx))
            .discard(|h, w, cx| h.date_format_discard(w, cx))
            .render(|h, _, s, cx| h.date_format_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "system-settings.certificates",
                "system-settings.certificates",
                "",
                |h, _| h.certificates_ui.is_dirty(),
            )
            .inputs(|h| vec![h.certificates_ui.add_input.clone()])
            .updates(|h, _| h.certificates_updates())
            .mark_saved(|h, _| h.certificates_mark_saved())
            .discard(|h, w, cx| h.certificates_discard(w, cx))
            .render(|h, _, s, cx| h.certificates_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "system-settings.http-proxy",
                "system-settings.http-proxy",
                "",
                |h, cx| h.http_proxy_ui.is_dirty(cx),
            )
            .inputs(|h| h.http_proxy_ui.input_entities())
            .validate(|h, cx| h.validate_http_proxy(cx))
            .updates(|h, cx| h.http_proxy_updates(cx))
            .mark_saved(|h, cx| h.http_proxy_mark_saved(cx))
            .discard(|h, w, cx| h.http_proxy_discard(w, cx))
            .render(|h, _, s, cx| h.http_proxy_page(s, cx))
            .after_apply(|h, app, cx| {
                if let Some(app) = app {
                    h.http_proxy_apply_credentials(app, cx)?;
                }
                h.http_proxy_mark_saved(cx);
                Ok(())
            }),
        ),
        Box::new(
            CorePage::new(
                "system-settings.passwords",
                "system-settings.passwords",
                "",
                |h, cx| h.passwords_ui.is_dirty(cx),
            )
            .inputs(|h| h.passwords_ui.input_entities())
            .validate(|h, cx| h.validate_passwords(cx))
            .updates(|h, cx| h.passwords_updates(cx))
            .mark_saved(|h, cx| h.passwords_mark_saved(cx))
            .discard(|h, w, cx| h.passwords_discard(w, cx))
            .render(|h, _, s, cx| h.passwords_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "system-settings.language-region",
                "system-settings.language-region",
                "",
                |h, _| h.language_region_ui.is_dirty(),
            )
            .updates(|h, _| h.language_region_updates())
            .discard(|h, _, cx| h.language_region_discard(cx))
            .render(|h, _, s, cx| h.language_region_page(s, cx))
            .after_apply(|h, app, cx| {
                if let Some(app) = app {
                    h.language_region_apply_language(app, cx)?;
                }
                h.language_region_mark_saved();
                Ok(())
            }),
        ),
    ]
}

fn editor_pages() -> Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>> {
    vec![
        Box::new(
            CorePage::new(
                "editor.general.breadcrumbs",
                "editor.general.breadcrumbs",
                key_prefix("editor.general.breadcrumbs."),
                |h, cx| h.breadcrumbs_dirty(cx),
            )
            .inputs(|h| h.breadcrumbs_ui.input_entities())
            .validate(|h, cx| h.breadcrumbs_validate(cx))
            .updates(|h, cx| h.breadcrumbs_updates(cx))
            .mark_saved(|h, cx| h.breadcrumbs_mark_saved(cx))
            .discard(|h, w, cx| h.breadcrumbs_discard(w, cx))
            .render(|h, _, s, cx| h.breadcrumbs_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "editor.general.console",
                "editor.general.console",
                key_prefix("editor.general.console."),
                |h, cx| h.editor_console_dirty(cx),
            )
            .width(582.)
            .inputs(|h| h.editor_console_ui.input_entities())
            .validate(|h, cx| h.editor_console_validate(cx))
            .updates(|h, cx| h.editor_console_updates(cx))
            .mark_saved(|h, cx| h.editor_console_mark_saved(cx))
            .discard(|h, w, cx| h.editor_console_discard(w, cx))
            .render(|h, _, s, cx| h.editor_console_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "editor.general.sticky-lines",
                "sticky-lines",
                key_prefix("editor.sticky-lines."),
                |h, cx| h.sticky_lines_dirty(cx),
            )
            .inputs(|h| h.sticky_lines_ui.input_entities())
            .validate(|h, cx| h.sticky_lines_validate(cx))
            .updates(|h, cx| h.sticky_lines_updates(cx))
            .mark_saved(|h, cx| h.sticky_lines_mark_saved(cx))
            .discard(|h, w, cx| h.sticky_lines_discard(w, cx))
            .render(|h, _, s, cx| h.sticky_lines_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "editor.code.folding",
                "editor.code.folding",
                key_prefix("editor.code.folding."),
                |h, cx| h.editor_folding_dirty(cx),
            )
            .width(582.)
            .inputs(|h| h.editor_folding_ui.input_entities())
            .validate(|h, cx| h.editor_folding_validate(cx))
            .updates(|h, cx| h.editor_folding_updates(cx))
            .mark_saved(|h, cx| h.editor_folding_mark_saved(cx))
            .discard(|h, w, cx| h.editor_folding_discard(w, cx))
            .render(|h, _, s, cx| h.editor_folding_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "editor.general.import",
                "editor.general.import",
                key_prefix("editor.general.import."),
                |h, cx| h.editor_import_dirty(cx),
            )
            .width(582.)
            .inputs(|h| h.editor_import_ui.input_entities())
            .validate(|h, cx| h.editor_import_validate(cx))
            .updates(|h, cx| h.editor_import_updates(cx))
            .mark_saved(|h, cx| h.editor_import_mark_saved(cx))
            .discard(|h, w, cx| h.editor_import_discard(w, cx))
            .render(|h, _, s, cx| h.editor_import_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "editor.live-templates",
                "editor.live-templates",
                key_prefix("editor.live-templates."),
                |h, cx| h.live_templates_dirty(cx),
            )
            .inputs(|h| h.live_templates_ui.input_entities())
            .validate(|h, cx| h.live_templates_validate(cx))
            .updates(|h, cx| h.live_templates_updates(cx))
            .mark_saved(|h, cx| h.live_templates_mark_saved(cx))
            .discard(|h, w, cx| h.live_templates_discard(w, cx))
            .render(|h, _, s, cx| h.live_templates_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "editor.console-font",
                "editor.console-font",
                key_prefix("console-font."),
                |h, cx| h.console_font_dirty(cx),
            )
            .inputs(|h| h.console_font_ui.input_entities())
            .validate(|h, cx| h.console_font_validate(cx))
            .updates(|h, cx| h.console_font_updates(cx))
            .mark_saved(|h, cx| h.console_font_mark_saved(cx))
            .discard(|h, w, cx| h.console_font_discard(w, cx))
            .render(|h, _, s, cx| h.console_font_page(s, cx))
            .after_apply(|h, app, cx| {
                if let Some(app) = app {
                    h.console_font_apply_scheme(app, cx)?;
                }
                h.console_font_mark_saved(cx);
                Ok(())
            }),
        ),
        Box::new(
            CorePage::new("keymap", "keymap", "", |h, cx| h.keymap_dirty(cx))
                .inputs(|h| h.keymap.input_entities())
                .validate(|h, cx| h.keymap_validate(cx))
                .mark_saved(|h, cx| h.keymap_mark_saved(cx))
                .discard(|h, w, cx| h.keymap_discard(w, cx))
                .render(|h, _, s, cx| h.keymap_page(s, cx))
                .owns_key(|key| key == crate::api::settings::schema::KEYMAP_SETTINGS_KEY)
                .after_apply(|h, _, cx| {
                    h.keymap_apply_runtime(cx)?;
                    h.keymap_mark_saved(cx);
                    Ok(())
                }),
        ),
    ]
}

fn tool_pages() -> Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>> {
    vec![
        Box::new(
            CorePage::new(
                "tools.actions-on-save",
                "tools.actions-on-save",
                key_prefix("tools-actions-on-save."),
                |h, cx| h.actions_on_save_dirty(cx),
            )
            .inputs(|h| h.actions_on_save_ui.input_entities())
            .validate(|h, cx| h.actions_on_save_validate(cx))
            .updates(|h, cx| h.actions_on_save_updates(cx))
            .mark_saved(|h, cx| h.actions_on_save_mark_saved(cx))
            .discard(|h, w, cx| h.actions_on_save_discard(w, cx))
            .render(|h, _, s, cx| h.actions_on_save_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "tools.external-tools",
                "tools.external-tools",
                key_prefix("tools.external-tools."),
                |h, cx| h.external_tools_dirty(cx),
            )
            .inputs(|h| h.external_tools_ui.input_entities())
            .validate(|h, cx| h.external_tools_validate(cx))
            .updates(|h, cx| h.external_tools_updates(cx))
            .mark_saved(|h, cx| h.external_tools_mark_saved(cx))
            .discard(|h, w, cx| h.external_tools_discard(w, cx))
            .render(|h, _, s, cx| h.external_tools_page(s, cx)),
        ),
        Box::new(
            CorePage::new("backup-sync", "backup-sync", "", |h, cx| {
                h.backup_sync_dirty(cx)
            })
            .inputs(|h| h.backup_sync_ui.input_entities())
            .validate(|h, cx| h.backup_sync_validate(cx))
            .updates(|h, cx| h.backup_sync_updates(cx))
            .mark_saved(|h, cx| h.backup_sync_mark_saved(cx))
            .discard(|h, w, cx| h.backup_sync_discard(w, cx))
            .render(|h, _, s, cx| h.backup_sync_page(s, cx)),
        ),
        Box::new(
            CorePage::new("plugins", "plugins", "", |_, _| false)
                .render(|h, node, s, cx| h.plugins_page(s, node, cx)),
        ),
        Box::new(
            CorePage::new("advanced-settings", "advanced-settings", "", |_, _| false)
                .render(|h, node, s, cx| h.operations_page(s, node, cx)),
        ),
    ]
}

fn data_pages() -> Vec<Box<dyn SettingsPageModule<SettingsPagesHost>>> {
    vec![
        Box::new(
            CorePage::new(
                "data-editors",
                "data-editors",
                key_prefix("data-editors."),
                |h, cx| h.data_editors_dirty(cx),
            )
            .width(692.)
            .inputs(|h| h.data_editors_ui.input_entities())
            .updates(|h, cx| h.data_editors_updates(cx))
            .mark_saved(|h, cx| h.data_editors_mark_saved(cx))
            .discard(|h, w, cx| h.data_editors_discard(w, cx))
            .render(|h, _, s, cx| h.data_editors_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "quick-lists",
                "quick-lists",
                key_prefix("quick-lists."),
                |h, cx| h.quick_lists_dirty(cx),
            )
            .inputs(|h| h.quick_lists_ui.input_entities())
            .validate(|h, cx| h.quick_lists_validate(cx))
            .updates(|h, cx| h.quick_lists_updates(cx))
            .mark_saved(|h, cx| h.quick_lists_mark_saved(cx))
            .discard(|h, w, cx| h.quick_lists_discard(w, cx))
            .render(|h, _, s, cx| h.quick_lists_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "required-plugins",
                "required-plugins",
                key_prefix("required-plugins."),
                |h, _| h.required_plugins_dirty(),
            )
            .inputs(|h| h.required_plugins_ui.input_entities())
            .updates(|h, _| h.required_plugins_updates())
            .mark_saved(|h, _| h.required_plugins_mark_saved())
            .discard(|h, _, _| h.required_plugins_discard())
            .render(|h, _, s, cx| h.required_plugins_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "trusted-locations",
                "trusted-locations",
                key_prefix("trusted-locations."),
                |h, _| h.trusted_locations_dirty(),
            )
            .inputs(|h| h.trusted_locations_ui.input_entities())
            .updates(|h, _| h.trusted_locations_updates())
            .mark_saved(|h, _| h.trusted_locations_mark_saved())
            .discard(|h, w, cx| h.trusted_locations_discard(w, cx))
            .render(|h, _, s, cx| h.trusted_locations_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "path-variables",
                "path-variables",
                key_prefix("path-variables."),
                |h, cx| h.path_variables_dirty(cx),
            )
            .inputs(|h| h.path_variables_ui.input_entities())
            .updates(|h, cx| h.path_variables_updates(cx))
            .mark_saved(|h, cx| h.path_variables_mark_saved(cx))
            .discard(|h, w, cx| h.path_variables_discard(w, cx))
            .render(|h, _, s, cx| h.path_variables_page(s, cx)),
        ),
        Box::new(
            CorePage::new(
                "presentation-assistant",
                "presentation-assistant",
                key_prefix("presentation-assistant."),
                |h, cx| h.presentation_assistant_dirty(cx),
            )
            .inputs(|h| h.presentation_assistant_ui.input_entities())
            .validate(|h, cx| h.presentation_assistant_validate(cx))
            .updates(|h, cx| h.presentation_assistant_updates(cx))
            .mark_saved(|h, cx| h.presentation_assistant_mark_saved(cx))
            .discard(|h, w, cx| h.presentation_assistant_discard(w, cx))
            .render(|h, _, s, cx| h.presentation_assistant_page(s, cx)),
        ),
    ]
}

fn key_prefix(suffix: &'static str) -> &'static str {
    match suffix {
        "notifications." => keyide_platform::product_settings_key_prefix!("notifications."),
        "editor.general.breadcrumbs." => {
            keyide_platform::product_settings_key_prefix!("editor.general.breadcrumbs.")
        }
        "editor.general.console." => {
            keyide_platform::product_settings_key_prefix!("editor.general.console.")
        }
        "editor.sticky-lines." => {
            keyide_platform::product_settings_key_prefix!("editor.sticky-lines.")
        }
        "editor.code.folding." => {
            keyide_platform::product_settings_key_prefix!("editor.code.folding.")
        }
        "editor.general.import." => {
            keyide_platform::product_settings_key_prefix!("editor.general.import.")
        }
        "editor.live-templates." => {
            keyide_platform::product_settings_key_prefix!("editor.live-templates.")
        }
        "console-font." => keyide_platform::product_settings_key_prefix!("console-font."),
        "tools-actions-on-save." => {
            keyide_platform::product_settings_key_prefix!("tools-actions-on-save.")
        }
        "tools.external-tools." => {
            keyide_platform::product_settings_key_prefix!("tools.external-tools.")
        }
        "data-editors." => keyide_platform::product_settings_key_prefix!("data-editors."),
        "quick-lists." => keyide_platform::product_settings_key_prefix!("quick-lists."),
        "required-plugins." => keyide_platform::product_settings_key_prefix!("required-plugins."),
        "trusted-locations." => {
            keyide_platform::product_settings_key_prefix!("trusted-locations.")
        }
        "path-variables." => keyide_platform::product_settings_key_prefix!("path-variables."),
        "presentation-assistant." => {
            keyide_platform::product_settings_key_prefix!("presentation-assistant.")
        }
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn core_page_modules_cover_every_custom_descriptor_factory() {
        let pages = core_pages();
        assert_eq!(pages.len(), 33, "核心页模块应覆盖全部 33 个核心自定义页");
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for page in &pages {
            assert!(
                ids.insert(page.page_id()),
                "核心设置页 id 重复: {}",
                page.page_id()
            );
            assert!(
                keys.insert(page.factory_key()),
                "核心设置页 factory key 重复: {}",
                page.factory_key()
            );
            assert!(!page.key_prefix().starts_with("idea.settings.."));
        }
        for page in crate::settings::builtin::registered_ide_pages() {
            let Some(factory) = page.descriptor.kind.factory_key() else {
                continue;
            };
            if factory == crate::settings::builtin::GENERIC_PAGE_FACTORY_KEY
                || matches!(
                    factory,
                    "editor.reader-mode"
                        | "language.default-xml-schemas"
                        | "language.xml.catalog"
                        | "language.json-schema.remote"
                        | "language.json-schema"
                        | "editor.spelling"
                        | "editor.grazi"
                        | "editor.code.smart-keys.html-css"
                        | "editor.code.smart-keys.json"
                        | "editor.code.smart-keys.markdown"
                        | "editor.code.smart-keys.yaml"
                )
            {
                // generic.page 由共享叶页渲染器处理；reader-mode 与恢复的 bundled-plugin 页
                // 在 SettingsPagesHost::new 直接以自持状态模块创建。
                continue;
            }
            assert!(
                keys.contains(factory),
                "核心页 {} 的 factory key {} 未注册 SettingsPageModule",
                page.descriptor.id,
                factory
            );
            assert!(
                ids.contains(page.descriptor.id.as_str()),
                "核心页 {} 未注册 SettingsPageModule",
                page.descriptor.id
            );
        }
    }
}
