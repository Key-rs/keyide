//! 语言服务器设置页草稿：应用级/工程级两层覆盖（enabled/command/args/env），
//! 模板来自当前 `LanguageRegistry`，保存走 typed `language.servers` schema。

use std::collections::BTreeMap;

use gpui_kit::component::input::InputState;
use gpui_kit::{App, Context, Entity, Window};
use keyide_platform::application::Project;
use keyide_platform::language::{
    LanguageServerConfig, LanguageServerOverride, LanguageServerSettings,
};
use keyide_platform::settings::SettingScope;

use super::SettingsView;
use super::drafts::{TextField, format_env, parse_env, split_args};

#[derive(Clone)]
pub(super) struct LanguageServerTemplate {
    pub id: String,
    pub language_id: String,
    pub title: String,
    pub default_config: LanguageServerConfig,
}

/// 从语言注册表收集全部服务器槽位（主服务器 + 额外服务器 / 插件贡献）。
pub(super) fn server_templates(cx: &App) -> Vec<LanguageServerTemplate> {
    let registry = crate::language::registry(cx);
    let mut templates = Vec::new();
    for descriptor in registry.descriptors() {
        let configs = descriptor.server_configs();
        let multiple = configs.len() > 1;
        for (id, default_config) in configs {
            let title = if multiple && id != descriptor.id {
                format!("{} · {}", descriptor.name, id)
            } else {
                descriptor.name.clone()
            };
            templates.push(LanguageServerTemplate {
                id,
                language_id: descriptor.id.clone(),
                title,
                default_config,
            });
        }
    }
    templates
}

fn load_scope_settings(project: Option<&Project>, scope: SettingScope) -> LanguageServerSettings {
    project
        .and_then(|project| {
            crate::settings_schema::load_language_server_settings_in(project, scope).ok()
        })
        .unwrap_or_default()
}

fn format_env_map(env: &BTreeMap<String, String>) -> String {
    let pairs: Vec<(String, String)> = env
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    format_env(&pairs)
}

#[derive(Clone)]
pub(super) struct ScopeFields {
    pub enabled: bool,
    initial_enabled: bool,
    pub command: TextField,
    pub args: TextField,
    pub env: TextField,
}

impl ScopeFields {
    fn new(
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        overlay: &LanguageServerOverride,
        default_config: &LanguageServerConfig,
    ) -> Self {
        let enabled = overlay.enabled.unwrap_or(default_config.enabled);
        let command = overlay
            .command
            .clone()
            .unwrap_or_else(|| default_config.command.clone());
        let args = overlay
            .args
            .clone()
            .unwrap_or_else(|| default_config.args.clone())
            .join(" ");
        let env = format_env_map(&overlay.env);
        Self {
            enabled,
            initial_enabled: enabled,
            command: TextField::new(window, cx, &command, "留空继承描述符命令"),
            args: TextField::new(window, cx, &args, "以空格分隔；留空继承描述符参数"),
            env: TextField::new(window, cx, &env, "KEY=VALUE; KEY2=VALUE2"),
        }
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        self.enabled != self.initial_enabled
            || self.command.is_dirty(cx)
            || self.args.is_dirty(cx)
            || self.env.is_dirty(cx)
    }

    pub fn mark_saved(&mut self, cx: &App) {
        self.initial_enabled = self.enabled;
        self.command.mark_saved(cx);
        self.args.mark_saved(cx);
        self.env.mark_saved(cx);
    }

    fn reload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        overlay: &LanguageServerOverride,
        default_config: &LanguageServerConfig,
    ) {
        self.enabled = overlay.enabled.unwrap_or(default_config.enabled);
        self.initial_enabled = self.enabled;
        let command = overlay
            .command
            .clone()
            .unwrap_or_else(|| default_config.command.clone());
        let args = overlay
            .args
            .clone()
            .unwrap_or_else(|| default_config.args.clone())
            .join(" ");
        let env = format_env_map(&overlay.env);
        self.command.set_value(window, cx, &command);
        self.args.set_value(window, cx, &args);
        self.env.set_value(window, cx, &env);
    }

    fn to_override(
        &self,
        default_config: &LanguageServerConfig,
        cx: &App,
    ) -> Result<LanguageServerOverride, String> {
        let command_text = self.command.value(cx).trim().to_string();
        let command = if command_text.is_empty() || command_text == default_config.command {
            None
        } else {
            Some(command_text)
        };
        let args = split_args(&self.args.value(cx));
        let args = if args == default_config.args {
            None
        } else {
            Some(args)
        };
        let env_vec = parse_env(&self.env.value(cx))?;
        let env = env_vec.into_iter().collect::<BTreeMap<_, _>>();
        Ok(LanguageServerOverride {
            enabled: (self.enabled != default_config.enabled).then_some(self.enabled),
            command,
            args,
            env,
        })
    }
}

#[derive(Clone)]
pub(super) struct LanguageServerEntryDraft {
    pub id: String,
    pub language_id: String,
    pub title: String,
    pub default_config: LanguageServerConfig,
    pub application: ScopeFields,
    pub project: ScopeFields,
}

impl LanguageServerEntryDraft {
    pub fn fields(&self, scope: SettingScope) -> &ScopeFields {
        match scope {
            SettingScope::Application => &self.application,
            _ => &self.project,
        }
    }

    pub fn fields_mut(&mut self, scope: SettingScope) -> &mut ScopeFields {
        match scope {
            SettingScope::Application => &mut self.application,
            _ => &mut self.project,
        }
    }

    pub fn inputs(&self) -> [Entity<InputState>; 6] {
        [
            self.application.command.input.clone(),
            self.application.args.input.clone(),
            self.application.env.input.clone(),
            self.project.command.input.clone(),
            self.project.args.input.clone(),
            self.project.env.input.clone(),
        ]
    }
}

pub(super) struct LanguageServersDraft {
    pub entries: Vec<LanguageServerEntryDraft>,
    pub scope: SettingScope,
}

impl LanguageServersDraft {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        project: Option<&Project>,
    ) -> Self {
        let templates = server_templates(cx);
        let application = match project {
            Some(project) => load_scope_settings(Some(project), SettingScope::Application),
            None => crate::kernel::application(cx)
                .and_then(|application| {
                    crate::settings_schema::load_application_language_server_settings(application)
                        .ok()
                })
                .unwrap_or_default(),
        };
        let project_settings = load_scope_settings(project, SettingScope::Project);
        let known_ids: Vec<String> = templates
            .iter()
            .map(|template| template.id.clone())
            .collect();
        let mut extra_ids: Vec<String> = application
            .servers
            .keys()
            .chain(project_settings.servers.keys())
            .filter(|id| !known_ids.contains(id))
            .cloned()
            .collect();
        extra_ids.sort();
        extra_ids.dedup();

        let mut entries = Vec::new();
        for template in templates {
            let app_overlay = application
                .servers
                .get(&template.id)
                .cloned()
                .unwrap_or_default();
            let project_overlay = project_settings
                .servers
                .get(&template.id)
                .cloned()
                .unwrap_or_default();
            entries.push(LanguageServerEntryDraft {
                id: template.id,
                language_id: template.language_id,
                title: template.title,
                default_config: template.default_config.clone(),
                application: ScopeFields::new(window, cx, &app_overlay, &template.default_config),
                project: ScopeFields::new(window, cx, &project_overlay, &template.default_config),
            });
        }
        for id in extra_ids {
            let default_config = LanguageServerConfig::new("");
            let app_overlay = application.servers.get(&id).cloned().unwrap_or_default();
            let project_overlay = project_settings
                .servers
                .get(&id)
                .cloned()
                .unwrap_or_default();
            entries.push(LanguageServerEntryDraft {
                id: id.clone(),
                language_id: id.clone(),
                title: id,
                default_config: default_config.clone(),
                application: ScopeFields::new(window, cx, &app_overlay, &default_config),
                project: ScopeFields::new(window, cx, &project_overlay, &default_config),
            });
        }
        Self {
            entries,
            scope: SettingScope::Project,
        }
    }

    pub fn inputs(&self) -> Vec<Entity<InputState>> {
        self.entries
            .iter()
            .flat_map(|entry| entry.inputs().into_iter())
            .collect()
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        self.scope_dirty(SettingScope::Application, cx)
            || self.scope_dirty(SettingScope::Project, cx)
    }

    pub fn scope_dirty(&self, scope: SettingScope, cx: &App) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.fields(scope).is_dirty(cx))
    }

    pub fn build_scope(
        &self,
        scope: SettingScope,
        cx: &App,
    ) -> Result<LanguageServerSettings, String> {
        let mut servers = BTreeMap::new();
        for entry in &self.entries {
            let overlay = entry
                .fields(scope)
                .to_override(&entry.default_config, cx)
                .map_err(|error| format!("{}：{error}", entry.title))?;
            if !overlay.is_empty() {
                servers.insert(entry.id.clone(), overlay);
            }
        }
        Ok(LanguageServerSettings { servers })
    }

    pub fn mark_saved(&mut self, cx: &App) {
        for entry in &mut self.entries {
            entry.application.mark_saved(cx);
            entry.project.mark_saved(cx);
        }
    }

    pub fn reload_scope(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        project: &Project,
        scope: SettingScope,
    ) {
        let settings = load_scope_settings(Some(project), scope);
        for entry in &mut self.entries {
            let overlay = settings.servers.get(&entry.id).cloned().unwrap_or_default();
            let default_config = entry.default_config.clone();
            entry
                .fields_mut(scope)
                .reload(window, cx, &overlay, &default_config);
        }
    }
}

impl SettingsView {
    pub(super) fn set_language_servers_scope(
        &mut self,
        scope: SettingScope,
        cx: &mut Context<Self>,
    ) {
        if self.language_servers.scope == scope {
            return;
        }
        self.language_servers.scope = scope;
        self.message = None;
        self.message_is_error = false;
        cx.notify();
    }

    pub(super) fn toggle_language_server_enabled(
        &mut self,
        server_id: &str,
        cx: &mut Context<Self>,
    ) {
        let scope = self.language_servers.scope;
        if let Some(entry) = self
            .language_servers
            .entries
            .iter_mut()
            .find(|entry| entry.id == server_id)
        {
            let fields = entry.fields_mut(scope);
            fields.enabled = !fields.enabled;
            cx.notify();
        }
    }

    pub(super) fn restart_language_server(&mut self, server_id: &str, cx: &mut Context<Self>) {
        if let Some(runtime) = self.language_runtime.clone() {
            let result = runtime.update(cx, |runtime, cx| runtime.restart_server(server_id, cx));
            if let Err(error) = result {
                self.message = Some(format!("重启语言服务器失败：{error}"));
                self.message_is_error = true;
            } else {
                self.message = Some(format!("已请求重启语言服务器 {server_id}"));
                self.message_is_error = false;
            }
        }
        cx.notify();
    }
}
