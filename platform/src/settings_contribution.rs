//! 设置贡献 sink：把声明式设置 schema 注册进 `SettingsService`（owner = 插件 id）
//! 并投影成统一 `ConfigurableEP` 设置页（SchemaForm 工厂、按 scope 挂到其他设置分组）；
//! 撤回时按 owner 注销 schema 与设置页。

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
    SettingContribution, SettingValueKind, duplicate_setting_keys,
};
use crate::plugin::PluginId;
use crate::settings::SettingScope;
use crate::settings_pages::{self, SettingsField, SettingsFieldKind};
use crate::ui::settings::{
    APPLICATION_CONFIGURABLE_EP, ConfigurableEP, OTHER_SETTINGS_GROUP_ID, PROJECT_CONFIGURABLE_EP,
    SCHEMA_FORM_FACTORY_KEY,
};

const SETTINGS_CONTRIBUTION_ORDER: i32 = 100;

struct SettingsSink;

fn intern_static(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

fn setting_field(setting: &SettingContribution) -> SettingsField {
    let kind = match &setting.kind {
        SettingValueKind::String => SettingsFieldKind::Text,
        SettingValueKind::Boolean => SettingsFieldKind::Boolean,
        SettingValueKind::Integer => SettingsFieldKind::Integer,
        SettingValueKind::Choice(values) => {
            let interned: Vec<&'static str> = values
                .iter()
                .map(|value| intern_static(value.as_str()))
                .collect();
            SettingsFieldKind::Choice(Box::leak(interned.into_boxed_slice()))
        }
    };
    let mut field = SettingsField::new(setting.key.clone(), setting.title.clone(), kind);
    if !setting.description.is_empty() {
        field = field.with_description(setting.description.clone());
    }
    field
}

/// 收集某插件已贡献的统一设置页字段（按 scope 合并，供静态+动态贡献合并成单页）。
fn existing_fields_by_scope(
    application: &Application,
    plugin: PluginId,
) -> BTreeMap<SettingScope, Vec<SettingsField>> {
    let mut fields_by_scope: BTreeMap<SettingScope, Vec<SettingsField>> = BTreeMap::new();
    for point in [&APPLICATION_CONFIGURABLE_EP, &PROJECT_CONFIGURABLE_EP] {
        for entry in application.extensions().items(point) {
            if entry.plugin == plugin {
                fields_by_scope
                    .entry(entry.value.scope)
                    .or_default()
                    .extend(entry.value.fields.iter().cloned());
            }
        }
    }
    // 旧 SETTINGS_PAGE_EP 兼容贡献（过渡期）的字段也合并到同一投影页。
    for entry in settings_pages::pages(application) {
        if entry.plugin == plugin {
            fields_by_scope
                .entry(entry.value.scope)
                .or_default()
                .extend(entry.value.fields.iter().cloned());
        }
    }
    fields_by_scope
}

fn page_identity(owner: &ContributionOwner, scope: SettingScope) -> (String, String) {
    match scope {
        SettingScope::Project => (
            format!("runtime.{}.project.settings", owner.plugin),
            format!("{} 工程设置", owner.display_name),
        ),
        SettingScope::Workspace => (
            format!("runtime.{}.workspace.settings", owner.plugin),
            format!("{} 工作区设置", owner.display_name),
        ),
        SettingScope::Application => (
            format!("runtime.{}.settings", owner.plugin),
            format!("{} 设置", owner.display_name),
        ),
    }
}

fn page_ep_for_scope(
    scope: SettingScope,
) -> &'static crate::extensions::ExtensionPoint<ConfigurableEP> {
    if scope == SettingScope::Project {
        &PROJECT_CONFIGURABLE_EP
    } else {
        &APPLICATION_CONFIGURABLE_EP
    }
}

fn existing_page_owners(application: &Application) -> Vec<(String, PluginId)> {
    let mut pages = Vec::new();
    for point in [&APPLICATION_CONFIGURABLE_EP, &PROJECT_CONFIGURABLE_EP] {
        for entry in application.extensions().items(point) {
            pages.push((entry.value.id.clone(), entry.plugin));
        }
    }
    for entry in settings_pages::pages(application) {
        pages.push((entry.value.id.clone(), entry.plugin));
    }
    pages
}

fn remove_plugin_pages(application: &Application, plugin: PluginId) -> usize {
    let mut removed = application
        .extensions()
        .remove_plugin_from(&APPLICATION_CONFIGURABLE_EP, plugin);
    removed += application
        .extensions()
        .remove_plugin_from(&PROJECT_CONFIGURABLE_EP, plugin);
    removed += application
        .extensions()
        .remove_plugin_from(&settings_pages::SETTINGS_PAGE_EP, plugin);
    removed
}

impl ContributionSink for SettingsSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::Settings
    }

    fn validate(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        if let Some(duplicate) = duplicate_setting_keys(&batch.settings) {
            return Err(format!("设置 key 重复: {duplicate}"));
        }
        let settings = application.settings_service();
        for setting in &batch.settings {
            setting.validate()?;
            if settings.is_registered(&setting.key) {
                return Err(format!("设置 key 已被占用: {}", setting.key));
            }
        }
        let existing_pages = existing_page_owners(application);
        let mut scopes = std::collections::BTreeSet::new();
        for setting in &batch.settings {
            if !scopes.insert(setting.scope) {
                continue;
            }
            let (page_id, _) = page_identity(owner, setting.scope);
            if existing_pages
                .iter()
                .any(|(id, plugin)| id == &page_id && *plugin != owner.plugin)
            {
                return Err(format!("设置页 id 已被占用: {page_id}"));
            }
        }
        Ok(())
    }

    fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let settings_service = application.settings_service();
        let mut fields_by_scope = existing_fields_by_scope(application, owner.plugin);
        for setting in &batch.settings {
            let kind = setting.kind.clone();
            settings_service
                .register_raw(
                    setting.key.clone(),
                    owner.plugin.as_str(),
                    setting.scope,
                    setting.default.clone(),
                    move |value| kind.validate(value),
                )
                .map_err(|error| error.to_string())?;
            let fields = fields_by_scope.entry(setting.scope).or_default();
            if !fields.iter().any(|field| field.key == setting.key) {
                fields.push(setting_field(setting));
            }
        }
        remove_plugin_pages(application, owner.plugin);
        for (scope, fields) in fields_by_scope {
            let (page_id, title) = page_identity(owner, scope);
            let description = if owner.description.trim().is_empty() {
                format!("由插件 {} 贡献的设置", owner.plugin)
            } else {
                owner.description.clone()
            };
            let mut keywords = vec![
                owner.plugin.as_str().to_string(),
                owner.display_name.clone(),
                "设置".to_string(),
                "插件".to_string(),
            ];
            keywords.retain(|keyword| !keyword.trim().is_empty());
            let page = ConfigurableEP::new(page_id, title)
                .with_description(description)
                .with_keywords(keywords)
                .in_scope(scope)
                .with_group(OTHER_SETTINGS_GROUP_ID)
                .with_group_weight(0)
                .with_fields(fields)
                .with_factory_key(SCHEMA_FORM_FACTORY_KEY);
            application
                .extensions()
                .register(
                    page_ep_for_scope(scope),
                    owner.plugin,
                    SETTINGS_CONTRIBUTION_ORDER,
                    page,
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize {
        let removed_keys = application
            .settings_service()
            .unregister_owner(owner.plugin.as_str())
            .len();
        let removed_pages = remove_plugin_pages(application, owner.plugin);
        removed_keys + removed_pages
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(Rc::new(SettingsSink));
}
