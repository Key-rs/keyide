//! Scoped settings for diagnostic rules advertised by the active language providers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::settings::{SettingKey, SettingScope, SettingsError, SettingsService};

use super::{Diagnostic, DiagnosticSeverity, PSI_DIAGNOSTIC_SOURCE};

pub const PREFIX: &str = crate::product_settings_key_prefix!("editor.inspections");
const IDE_KEY: &str = crate::product_settings_key_prefix!("editor.inspections.ide_profiles");
const PROJECT_KEY: &str =
    crate::product_settings_key_prefix!("editor.inspections.project_profiles");
const ACTIVE_KEY: &str = crate::product_settings_key_prefix!("editor.inspections.active_profile");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InspectionLevel {
    Error,
    Warning,
    Information,
    Hint,
}

impl From<InspectionLevel> for DiagnosticSeverity {
    fn from(level: InspectionLevel) -> Self {
        match level {
            InspectionLevel::Error => Self::Error,
            InspectionLevel::Warning => Self::Warning,
            InspectionLevel::Information => Self::Information,
            InspectionLevel::Hint => Self::Hint,
        }
    }
}

/// A stable rule ID must match the provider's emitted diagnostic code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InspectionRule {
    pub code: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub default_state: RuleState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleState {
    pub enabled: bool,
    pub level: InspectionLevel,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InspectionProfile {
    pub locked: bool,
    pub rules: BTreeMap<String, RuleState>,
}

impl InspectionProfile {
    pub fn rule(&self, rule: &InspectionRule) -> RuleState {
        self.rules.get(rule.code).copied().unwrap_or(RuleState {
            enabled: rule.default_state.enabled && !self.locked,
            level: rule.default_state.level,
        })
    }

    pub fn set_rule(&mut self, rule: &InspectionRule, state: RuleState) {
        if !self.locked && state == rule.default_state {
            self.rules.remove(rule.code);
        } else {
            self.rules.insert(rule.code.into(), state);
        }
    }

    pub fn set_locked(&mut self, locked: bool, current_rules: &[InspectionRule]) {
        if self.locked == locked {
            return;
        }
        self.locked = locked;
        for rule in current_rules {
            if locked {
                self.rules
                    .entry(rule.code.into())
                    .or_insert(rule.default_state);
            } else if self.rules.get(rule.code) == Some(&rule.default_state) {
                self.rules.remove(rule.code);
            }
        }
    }

    /// Only provider-declared rules are configurable; diagnostics from LSP or
    /// without a known rule retain the source's severity and cannot be suppressed here.
    pub fn apply(&self, diagnostic: &mut Diagnostic, rules: &[InspectionRule]) -> bool {
        if diagnostic.source.as_deref() == Some(PSI_DIAGNOSTIC_SOURCE)
            && let Some(rule) = rules
                .iter()
                .find(|rule| diagnostic.code.as_deref() == Some(rule.code))
        {
            let state = self.rule(rule);
            diagnostic.severity = state.level.into();
            state.enabled
        } else {
            true
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileScope {
    Ide,
    Project,
}

impl ProfileScope {
    pub fn default_name(self) -> &'static str {
        match self {
            Self::Ide => "Default",
            Self::Project => "Project Default",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProfileId {
    pub scope: ProfileScope,
    pub name: String,
}

impl ProfileId {
    pub fn default_for(scope: ProfileScope) -> Self {
        Self {
            scope,
            name: scope.default_name().into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InspectionProfiles {
    ide: BTreeMap<String, InspectionProfile>,
    project: BTreeMap<String, InspectionProfile>,
    pub selected: ProfileId,
}

impl InspectionProfiles {
    pub fn load(service: Option<&SettingsService>, has_project: bool) -> Self {
        let ide = read(
            service,
            &profiles_key(ProfileScope::Ide),
            SettingScope::Application,
        );
        let project = read(
            service,
            &profiles_key(ProfileScope::Project),
            SettingScope::Project,
        );
        let mut result = Self {
            ide,
            project,
            selected: ProfileId::default_for(ProfileScope::Ide),
        };
        if has_project {
            let preferred = read(service, &active_key(), SettingScope::Project);
            result.selected = if result.get(&preferred).is_some() {
                preferred
            } else {
                ProfileId::default_for(ProfileScope::Project)
            };
        }
        result
    }

    pub fn names(&self, scope: ProfileScope) -> impl Iterator<Item = &str> {
        self.scope(scope).keys().map(String::as_str)
    }

    pub fn get(&self, id: &ProfileId) -> Option<&InspectionProfile> {
        self.scope(id.scope).get(&id.name)
    }

    pub fn get_mut(&mut self, id: &ProfileId) -> Option<&mut InspectionProfile> {
        self.scope_mut(id.scope).get_mut(&id.name)
    }

    pub fn insert(&mut self, id: ProfileId, profile: InspectionProfile) -> Result<(), String> {
        validate_name(&id.name)?;
        match self.scope_mut(id.scope).entry(id.name) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(profile);
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                Err("该作用域内已存在同名配置文件".into())
            }
        }
    }

    pub fn remove(&mut self, id: &ProfileId) -> Option<InspectionProfile> {
        if id.name == id.scope.default_name() {
            return None;
        }
        let removed = self.scope_mut(id.scope).remove(&id.name);
        if removed.is_some() && self.selected == *id {
            self.selected = ProfileId::default_for(id.scope);
        }
        removed
    }

    pub fn updates(&self, baseline: &Self) -> Vec<(String, SettingScope, Value)> {
        let mut changes = Vec::new();
        if self.ide != baseline.ide {
            changes.push((IDE_KEY.into(), SettingScope::Application, json!(self.ide)));
        }
        if self.project != baseline.project {
            changes.push((
                PROJECT_KEY.into(),
                SettingScope::Project,
                json!(self.project),
            ));
        }
        if self.selected != baseline.selected {
            changes.push((
                ACTIVE_KEY.into(),
                SettingScope::Project,
                json!(self.selected),
            ));
        }
        changes
    }

    fn scope(&self, scope: ProfileScope) -> &BTreeMap<String, InspectionProfile> {
        match scope {
            ProfileScope::Ide => &self.ide,
            ProfileScope::Project => &self.project,
        }
    }

    fn scope_mut(&mut self, scope: ProfileScope) -> &mut BTreeMap<String, InspectionProfile> {
        match scope {
            ProfileScope::Ide => &mut self.ide,
            ProfileScope::Project => &mut self.project,
        }
    }
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
        Err("配置文件名称不能为空或包含控制字符".into())
    } else {
        Ok(())
    }
}

fn profiles_key(scope: ProfileScope) -> SettingKey<BTreeMap<String, InspectionProfile>> {
    let (key, storage) = match scope {
        ProfileScope::Ide => (IDE_KEY, SettingScope::Application),
        ProfileScope::Project => (PROJECT_KEY, SettingScope::Project),
    };
    SettingKey::new(
        key,
        "core",
        storage,
        BTreeMap::from([(
            scope.default_name().to_owned(),
            InspectionProfile::default(),
        )]),
    )
    .with_validator(move |profiles| {
        if !profiles.contains_key(scope.default_name()) {
            return Err("不能删除默认检查配置文件".into());
        }
        for name in profiles.keys() {
            validate_name(name)?;
        }
        if profiles
            .values()
            .any(|profile| profile.rules.keys().any(|code| code.trim().is_empty()))
        {
            return Err("检查规则 ID 不能为空".into());
        }
        Ok(())
    })
}

fn active_key() -> SettingKey<ProfileId> {
    SettingKey::new(
        ACTIVE_KEY,
        "core",
        SettingScope::Project,
        ProfileId::default_for(ProfileScope::Project),
    )
    .with_validator(|id| validate_name(&id.name))
}

fn read<T: Clone + serde::de::DeserializeOwned + 'static>(
    service: Option<&SettingsService>,
    key: &SettingKey<T>,
    scope: SettingScope,
) -> T {
    service
        .and_then(|service| service.get_in(key, scope).ok().flatten())
        .unwrap_or_else(|| key.default_value().clone())
}

pub fn register_settings(service: &SettingsService) -> Result<(), SettingsError> {
    if !service.is_registered(IDE_KEY) {
        service.register(&profiles_key(ProfileScope::Ide))?;
    }
    if !service.is_registered(PROJECT_KEY) {
        service.register(&profiles_key(ProfileScope::Project))?;
    }
    if !service.is_registered(ACTIVE_KEY) {
        service.register(&active_key())?;
    }
    Ok(())
}

pub fn affects_inspection_rules(key: &str) -> bool {
    matches!(key, IDE_KEY | PROJECT_KEY | ACTIVE_KEY)
}

pub fn active_profile(service: &SettingsService) -> InspectionProfile {
    let selected = read(Some(service), &active_key(), SettingScope::Project);
    let scope = match selected.scope {
        ProfileScope::Ide => SettingScope::Application,
        ProfileScope::Project => SettingScope::Project,
    };
    let mut book = read(Some(service), &profiles_key(selected.scope), scope);
    book.remove(&selected.name)
        .or_else(|| book.remove(selected.scope.default_name()))
        .unwrap_or_default()
}
