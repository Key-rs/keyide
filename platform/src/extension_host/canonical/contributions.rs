//! 规范清单到平台贡献批次的适配：命令、设置、语言、文件类型、调试适配器。

use std::path::Path;

use keyide_plugin_api::{
    CommandPlace as ManifestPlace, CommandToggle as ManifestToggle, PluginManifest,
    PluginSettingContribution, SettingKind, SettingScope,
};

use crate::commands::{CommandContext, CommandContribution, CommandPlace, CommandToggle};
use crate::contribution::{ContributionBatch, SettingContribution, SettingValueKind};
use crate::debugger::{DebugAdapterConfig, DebugAdapterDescriptor};
use crate::file_types::FileTypeDescriptor;
use crate::language::{LanguageDescriptor, LanguageServerConfig};
use crate::settings::SettingScope as PlatformSettingScope;
use crate::vfs::FileType;

pub fn build_contribution_batch(
    manifest: &PluginManifest,
    package_dir: &Path,
) -> ContributionBatch {
    let mut file_types = build_file_types(manifest);
    let languages = build_languages(manifest, package_dir, &mut file_types);
    ContributionBatch {
        commands: build_commands(manifest),
        settings: build_settings(&manifest.contributes.settings),
        languages,
        file_types,
        debug_adapters: build_debug_adapters(manifest, package_dir),
        ..ContributionBatch::default()
    }
}

/// 包内 `./` 相对入口解析为已安装包目录下的绝对路径；裸命令保持 PATH 解析。
fn resolve_executable(package_dir: &Path, command: &str) -> String {
    if let Some(relative) = command
        .strip_prefix("./")
        .or_else(|| command.strip_prefix(".\\"))
    {
        package_dir.join(relative).to_string_lossy().into_owned()
    } else {
        command.to_string()
    }
}

fn build_commands(manifest: &PluginManifest) -> Vec<CommandContribution> {
    manifest
        .contributes
        .commands
        .iter()
        .map(|command| {
            let places: Vec<CommandPlace> = if command.places.is_empty() {
                vec![CommandPlace::ActionSearch]
            } else {
                command
                    .places
                    .iter()
                    .map(|place| place_from_manifest(*place))
                    .collect()
            };
            let places: &'static [CommandPlace] = Box::leak(places.into_boxed_slice());
            let plugin_id = manifest.id.clone();
            let command_id = command.id.clone();
            let toggle = match command.toggle {
                ManifestToggle::None => CommandToggle::None,
                ManifestToggle::Checkbox => CommandToggle::Checkbox,
                ManifestToggle::Radio => CommandToggle::Radio,
            };
            let mut contribution = CommandContribution::new(
                command.id.clone(),
                command.title.clone(),
                places,
                move |context: &mut dyn CommandContext| {
                    run_from_context(&plugin_id, &command_id, context);
                },
            );
            if let Some(icon) = &command.icon {
                contribution = contribution.with_icon(icon.clone());
            }
            contribution.with_toggle(toggle)
        })
        .collect()
}

fn run_from_context(plugin_id: &str, command_id: &str, context: &mut dyn CommandContext) {
    let application = context.application().clone();
    let project = context.project().cloned();
    if project
        .as_ref()
        .is_some_and(|project| !project.is_trusted())
    {
        let _ = application
            .logs()
            .warn("plugin", "工作区处于受限模式，已阻止插件命令");
        return;
    }
    let project_root = project
        .as_ref()
        .and_then(|project| project.root().map(Path::to_path_buf));
    if let Err(error) = application.canonical_plugins().spawn_command(
        &application,
        plugin_id,
        command_id,
        project_root,
    ) {
        let _ = application.logs().error_with_fields(
            "plugin",
            "规范插件命令执行失败",
            [
                ("plugin", plugin_id.to_string()),
                ("command", command_id.to_string()),
                ("error", error),
            ],
        );
    }
}

fn place_from_manifest(place: ManifestPlace) -> CommandPlace {
    match place {
        ManifestPlace::MainMenu => CommandPlace::MainMenu,
        ManifestPlace::MainToolbar => CommandPlace::MainToolbar,
        ManifestPlace::ActionSearch => CommandPlace::ActionSearch,
        ManifestPlace::EditorPopup => CommandPlace::EditorPopup,
        ManifestPlace::ToolwindowPopup => CommandPlace::ToolwindowPopup,
    }
}

fn build_settings(settings: &[PluginSettingContribution]) -> Vec<SettingContribution> {
    settings
        .iter()
        .map(|setting| {
            let kind = match &setting.kind {
                SettingKind::String => SettingValueKind::String,
                SettingKind::Boolean => SettingValueKind::Boolean,
                SettingKind::Integer => SettingValueKind::Integer,
                SettingKind::Choice { values } => SettingValueKind::Choice(values.clone()),
            };
            let scope = match setting.scope {
                SettingScope::Application => PlatformSettingScope::Application,
                SettingScope::Project => PlatformSettingScope::Project,
            };
            SettingContribution::new(
                setting.key.clone(),
                setting.title.clone(),
                scope,
                kind,
                setting.effective_default(),
            )
            .with_description(setting.description.clone())
        })
        .collect()
}

fn build_file_types(manifest: &PluginManifest) -> Vec<FileTypeDescriptor> {
    manifest
        .contributes
        .file_types
        .iter()
        .map(|file_type| {
            let mut descriptor =
                FileTypeDescriptor::new(file_type.id.clone(), file_type.name.clone())
                    .with_priority(file_type.priority);
            for extension in &file_type.extensions {
                descriptor = descriptor.with_extension(extension);
            }
            for file_name in &file_type.file_names {
                descriptor = descriptor.with_file_name(file_name);
            }
            for pattern in &file_type.patterns {
                descriptor = descriptor.with_pattern(pattern);
            }
            if let Some(icon) = &file_type.icon {
                descriptor = descriptor.with_icon(icon);
            }
            descriptor
        })
        .collect()
}

fn build_languages(
    manifest: &PluginManifest,
    package_dir: &Path,
    file_types: &mut Vec<FileTypeDescriptor>,
) -> Vec<LanguageDescriptor> {
    manifest
        .contributes
        .languages
        .iter()
        .map(|language| {
            let mut descriptor = LanguageDescriptor::new(
                language.id.clone(),
                language.name.clone(),
                language
                    .extensions
                    .iter()
                    .map(|extension| FileType::from_id(extension))
                    .collect::<Vec<_>>(),
            );
            let mut file_type_ids = language.file_type_ids.clone();
            for extension in &language.extensions {
                if file_types.iter().any(|file_type| {
                    file_type
                        .extensions
                        .iter()
                        .any(|item| item.eq_ignore_ascii_case(extension))
                }) {
                    continue;
                }
                let id = format!("{}.{}", language.id, extension);
                let descriptor =
                    FileTypeDescriptor::new(id.clone(), format!("{} ({extension})", language.name))
                        .with_extension(extension);
                file_types.push(descriptor);
                if !file_type_ids.contains(&id) {
                    file_type_ids.push(id);
                }
            }
            descriptor.file_type_ids = file_type_ids
                .into_iter()
                .map(crate::file_types::FileTypeId::new)
                .collect();
            descriptor.syntax_language = language.syntax_language.clone();
            if let Some(server) = &language.server {
                let mut config =
                    LanguageServerConfig::new(resolve_executable(package_dir, &server.command))
                        .with_enabled(server.enabled);
                config.args = server.args.clone();
                config.env = server
                    .env
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                descriptor.server = Some(config);
            }
            descriptor
        })
        .collect()
}

fn build_debug_adapters(
    manifest: &PluginManifest,
    package_dir: &Path,
) -> Vec<DebugAdapterDescriptor> {
    manifest
        .contributes
        .debug_adapters
        .iter()
        .map(|adapter| {
            let config = DebugAdapterConfig::new(resolve_executable(package_dir, &adapter.command))
                .with_args(adapter.args.clone())
                .with_env(
                    adapter
                        .env
                        .iter()
                        .map(|(key, value)| (key.clone(), value.clone())),
                );
            DebugAdapterDescriptor::new(adapter.id.clone(), adapter.display_name.clone(), config)
        })
        .collect()
}
