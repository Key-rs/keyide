//! Project template-data mappings, separate from host file type and parser selection.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::application::Project;
use crate::file_types::{is_valid_file_name_pattern, wildcard_match};
use crate::settings::{LEGACY_PRODUCT_SETTINGS_PREFIX, SettingKey, SettingScope, SettingsService};

use super::{LanguageDescriptor, LanguageRegistry};

pub const SETTINGS_PREFIX: &str =
    crate::product_settings_key_prefix!("language.template-data-languages");
pub const MAPPINGS_KEY: &str =
    crate::product_settings_key_prefix!("language.template-data-languages.mappings");
pub const PATTERNS_KEY: &str =
    crate::product_settings_key_prefix!("language.template-data-languages.patterns");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MappingKind {
    File,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathMapping {
    pub kind: MappingKind,
    pub language: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TemplateDataMappings {
    pub project_language: Option<String>,
    pub paths: BTreeMap<String, PathMapping>,
}

impl TemplateDataMappings {
    pub fn load(settings: &SettingsService) -> Self {
        settings
            .get_in(&mappings_key(), SettingScope::Project)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Resolves a proposed or saved project mapping. Call only for the data view of a
    /// known template, not to detect a template or decide its host language.
    pub fn resolve(&self, project: &Project, path: &Path) -> Option<LanguageDescriptor> {
        let registry = project.application().services().get::<LanguageRegistry>()?;
        let configured = self.configured_language(path, || project_contains(project, path));
        if let Some(descriptor) = configured.and_then(|id| registry.descriptor(id)) {
            return Some(descriptor);
        }
        filename_default_with_registry(project, path, &registry)
            .or_else(|| configured.and_then(|_| registry.descriptor("text")))
    }

    fn configured_language(
        &self,
        path: &Path,
        in_project_content: impl FnOnce() -> bool,
    ) -> Option<&str> {
        path.ancestors()
            .enumerate()
            .find_map(|(depth, candidate)| {
                let target = candidate.to_str()?;
                let mapping = self.paths.get(target).or_else(|| {
                    if cfg!(windows) {
                        self.paths.iter().find_map(|(path, mapping)| {
                            same_path(Path::new(path), candidate).then_some(mapping)
                        })
                    } else {
                        None
                    }
                })?;
                (depth == 0 || mapping.kind == MappingKind::Directory)
                    .then_some(mapping.language.as_str())
            })
            .or_else(|| {
                self.project_language
                    .as_deref()
                    .filter(|_| in_project_content())
            })
    }
}

/// Entry point for a template provider that has identified the template host. This
/// resolves only the data language; it does not classify the file or parse any text.
pub fn resolve(project: &Project, path: &Path) -> Option<LanguageDescriptor> {
    TemplateDataMappings::load(project.settings_service()).resolve(project, path)
}

/// Application-wide filename default, without project or path overrides.
pub fn filename_default(project: &Project, path: &Path) -> Option<LanguageDescriptor> {
    let registry = project.application().services().get::<LanguageRegistry>()?;
    filename_default_with_registry(project, path, &registry)
}

fn filename_default_with_registry(
    project: &Project,
    path: &Path,
    registry: &LanguageRegistry,
) -> Option<LanguageDescriptor> {
    let patterns = project
        .application()
        .settings_service()
        .get_in(&patterns_key(), SettingScope::Application)
        .ok()
        .flatten()?;
    registry.descriptor(patterns.resolve(path)?)
}

fn mappings_key() -> SettingKey<TemplateDataMappings> {
    SettingKey::new(
        MAPPINGS_KEY,
        LEGACY_PRODUCT_SETTINGS_PREFIX,
        SettingScope::Project,
        TemplateDataMappings::default(),
    )
    .with_validator(|mappings| {
        if mappings
            .project_language
            .as_deref()
            .is_some_and(|id| !valid_language_id(id))
        {
            return Err("Invalid project template data language".into());
        }
        let mut paths = BTreeSet::new();
        for (path, mapping) in &mappings.paths {
            let target = Path::new(path);
            let key = target
                .components()
                .map(|part| part.as_os_str())
                .collect::<PathBuf>();
            let key = key.to_string_lossy();
            if !target.is_absolute()
                || target
                    .components()
                    .any(|part| matches!(part, Component::ParentDir))
                || (cfg!(not(windows)) && path != key.as_ref())
                || path.chars().any(char::is_control)
                || !paths.insert(if cfg!(windows) {
                    key.to_ascii_lowercase()
                } else {
                    key.into_owned()
                })
                || !valid_language_id(&mapping.language)
            {
                return Err(format!("Invalid template data mapping: {path}"));
            }
        }
        Ok(())
    })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
struct FilenamePatterns(BTreeMap<String, String>);

impl FilenamePatterns {
    fn resolve(&self, path: &Path) -> Option<&str> {
        let file_name = path.file_name()?.to_str()?;
        self.0
            .iter()
            .filter_map(|(pattern, language)| {
                let priority = if pattern.eq_ignore_ascii_case(file_name) {
                    (3, pattern.len())
                } else if !pattern.contains(['*', '?']) || !wildcard_match(pattern, file_name) {
                    return None;
                } else if pattern
                    .strip_prefix("*.")
                    .is_some_and(|extension| !extension.contains(['*', '?', '.']))
                {
                    (1, pattern.len())
                } else {
                    (2, pattern.len())
                };
                Some((priority, language.as_str()))
            })
            .max_by_key(|(priority, _)| *priority)
            .map(|(_, language)| language)
    }
}

fn patterns_key() -> SettingKey<FilenamePatterns> {
    SettingKey::new(
        PATTERNS_KEY,
        LEGACY_PRODUCT_SETTINGS_PREFIX,
        SettingScope::Application,
        FilenamePatterns::default(),
    )
    .with_validator(|patterns| {
        let mut seen = BTreeSet::new();
        for (pattern, id) in &patterns.0 {
            if !is_valid_file_name_pattern(pattern)
                || !seen.insert(pattern.to_ascii_lowercase())
                || !valid_language_id(id)
            {
                return Err(format!("Invalid template data filename pattern: {pattern}"));
            }
        }
        Ok(())
    })
}

fn valid_language_id(id: &str) -> bool {
    !id.is_empty() && id == id.trim() && !id.chars().any(char::is_control)
}

fn project_contains(project: &Project, path: &Path) -> bool {
    project.model().locate(path).map_or_else(
        || {
            project
                .root()
                .is_some_and(|root| path_is_within(path, root))
        },
        |location| !location.excluded,
    )
}

pub fn same_path(left: &Path, right: &Path) -> bool {
    let mut left = left.components();
    let mut right = right.components();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if same_component(a, b) => {}
            _ => return false,
        }
    }
}

pub fn path_is_within(path: &Path, directory: &Path) -> bool {
    let mut path = path.components();
    directory.components().all(|part| {
        path.next()
            .is_some_and(|candidate| same_component(candidate, part))
    })
}

fn same_component(left: Component<'_>, right: Component<'_>) -> bool {
    if cfg!(windows) {
        left.as_os_str().eq_ignore_ascii_case(right.as_os_str())
    } else {
        left == right
    }
}

pub(crate) fn install_settings(settings: &SettingsService) {
    settings
        .register(&mappings_key())
        .expect("template data mappings schema");
    settings
        .register(&patterns_key())
        .expect("template data patterns schema");
}
