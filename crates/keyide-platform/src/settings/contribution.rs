//! 设置贡献 sink：把声明式设置 schema 注册进 `SettingsService`（owner = 插件 id）
//! 并投影成 `SETTINGS_PAGE_EP` 设置页；撤回时按 owner 注销 schema 与设置页。

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
    SettingContribution, SettingValueKind, duplicate_setting_keys,
};
use crate::settings::SettingScope;
use crate::settings_pages::{self, Configurable, SettingsField, SettingsFieldKind};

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
        let existing_pages = application
            .extensions()
            .items(&settings_pages::SETTINGS_PAGE_EP);
        let mut scopes = std::collections::BTreeSet::new();
        for setting in &batch.settings {
            if !scopes.insert(setting.scope) {
                continue;
            }
            let page_id = match setting.scope {
                SettingScope::Project => format!("runtime.{}.project.settings", owner.plugin),
                SettingScope::Application | SettingScope::Workspace => {
                    format!("runtime.{}.settings", owner.plugin)
                }
            };
            if existing_pages
                .iter()
                .any(|entry| entry.value.id == page_id && entry.plugin != owner.plugin)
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
        let mut fields_by_scope: BTreeMap<SettingScope, Vec<SettingsField>> = BTreeMap::new();
        // 同一 owner 的静态清单设置页与握手新增设置页合并到一张页（避免重复页 id）。
        for entry in application
            .extensions()
            .items(&settings_pages::SETTINGS_PAGE_EP)
        {
            if entry.plugin == owner.plugin {
                fields_by_scope
                    .entry(entry.value.scope)
                    .or_default()
                    .extend(entry.value.fields.iter().cloned());
            }
        }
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
        let had_existing_pages = application
            .extensions()
            .items(&settings_pages::SETTINGS_PAGE_EP)
            .iter()
            .any(|entry| entry.plugin == owner.plugin);
        if had_existing_pages {
            application
                .extensions()
                .remove_plugin_from(&settings_pages::SETTINGS_PAGE_EP, owner.plugin);
        }
        for (scope, fields) in fields_by_scope {
            let (page_id, title) = match scope {
                SettingScope::Project => (
                    format!("runtime.{}.project.settings", owner.plugin),
                    format!("{} 工程设置", owner.display_name),
                ),
                SettingScope::Application | SettingScope::Workspace => (
                    format!("runtime.{}.settings", owner.plugin),
                    format!("{} 设置", owner.display_name),
                ),
            };
            let description = if owner.description.trim().is_empty() {
                format!("由插件 {} 贡献的设置", owner.plugin)
            } else {
                owner.description.clone()
            };
            let page = Configurable::new(page_id, title)
                .with_description(description)
                .in_scope(scope)
                .with_fields(fields);
            application
                .extensions()
                .register(
                    &settings_pages::SETTINGS_PAGE_EP,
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
        let removed_pages = application
            .extensions()
            .remove_plugin_from(&settings_pages::SETTINGS_PAGE_EP, owner.plugin);
        removed_keys + removed_pages
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(Rc::new(SettingsSink));
}
