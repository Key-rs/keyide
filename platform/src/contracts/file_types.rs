//! FileTypeRegistry：可扩展文件类型描述（扩展名/文件名/glob 模式/优先级/图标 id）。

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::{PluginHost, PluginId};
use crate::settings::SettingScope;

/// 中性文件类型标识：不内置任何语言/生态枚举，由 `FileTypeRegistry` 与插件贡献决定。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileType(String);

impl FileType {
    pub fn new(id: impl Into<String>) -> Self {
        let id = id.into();
        let trimmed = id.trim();
        if trimmed.is_empty() {
            Self::unknown()
        } else {
            Self(trimmed.to_owned())
        }
    }

    pub fn unknown() -> Self {
        Self("unknown".to_owned())
    }

    pub fn from_id(id: &str) -> Self {
        Self::new(id)
    }

    pub fn from_id_owned(id: String) -> Self {
        Self::new(id)
    }

    pub fn id(&self) -> &str {
        &self.0
    }
}

impl Default for FileType {
    fn default() -> Self {
        Self::unknown()
    }
}

impl fmt::Display for FileType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 文件类型 id：既覆盖运行时注册的类型，也承载插件注册的自定义类型。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileTypeId(String);

impl FileTypeId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn unknown() -> Self {
        Self("unknown".to_owned())
    }
}

impl From<&str> for FileTypeId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for FileTypeId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for FileTypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileTypeError {
    InvalidDescriptor(String),
    DuplicateId(String),
}

impl fmt::Display for FileTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDescriptor(message) => write!(f, "文件类型描述无效: {message}"),
            Self::DuplicateId(id) => write!(f, "文件类型 id 重复: {id}"),
        }
    }
}

impl std::error::Error for FileTypeError {}

/// 文件类型描述。匹配规则：
/// - `extensions` 忽略大小写匹配扩展名（不含点）
/// - `file_names` 忽略大小写精确匹配文件名
/// - `patterns` 对文件名做 `*`/`?` 通配符匹配（忽略大小写）
///
/// 多个描述符同时命中时，`priority` 高者胜；同优先级取后注册者。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTypeDescriptor {
    pub id: String,
    pub name: String,
    pub extensions: Vec<String>,
    pub file_names: Vec<String>,
    pub patterns: Vec<String>,
    pub priority: i32,
    pub icon: Option<String>,
}

impl FileTypeDescriptor {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            extensions: Vec::new(),
            file_names: Vec::new(),
            patterns: Vec::new(),
            priority: 0,
            icon: None,
        }
    }

    pub fn with_extension(mut self, extension: impl Into<String>) -> Self {
        let extension = extension.into();
        let extension = extension
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        if !extension.is_empty() {
            self.extensions.push(extension);
        }
        self
    }

    pub fn with_extensions(mut self, extensions: impl IntoIterator<Item = &'static str>) -> Self {
        for extension in extensions {
            self = self.with_extension(extension);
        }
        self
    }

    pub fn with_file_name(mut self, file_name: impl Into<String>) -> Self {
        let file_name = file_name.into();
        if !file_name.is_empty() {
            self.file_names.push(file_name);
        }
        self
    }

    pub fn with_pattern(mut self, pattern: impl Into<String>) -> Self {
        let pattern = pattern.into();
        if !pattern.is_empty() {
            self.patterns.push(pattern);
        }
        self
    }

    pub fn with_priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    fn file_name_patterns(&self) -> impl Iterator<Item = Cow<'_, str>> {
        self.extensions
            .iter()
            .map(|extension| Cow::Owned(format!("*.{extension}")))
            .chain(
                self.file_names
                    .iter()
                    .chain(&self.patterns)
                    .map(|name| Cow::Borrowed(name.as_str())),
            )
    }

    fn add_file_name_pattern(&mut self, pattern: &str) {
        if let Some(extension) = pattern
            .strip_prefix("*.")
            .filter(|extension| !extension.is_empty() && !extension.contains(['*', '?', '.']))
        {
            self.extensions.push(extension.to_owned());
        } else if pattern.contains(['*', '?']) {
            self.patterns.push(pattern.to_owned());
        } else {
            self.file_names.push(pattern.to_owned());
        }
    }

    pub fn matches_path(&self, path: &Path) -> bool {
        if let Some(extension) = path.extension().and_then(|extension| extension.to_str())
            && self
                .extensions
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(extension))
        {
            return true;
        }
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        if self
            .file_names
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(file_name))
        {
            return true;
        }
        self.patterns
            .iter()
            .any(|pattern| wildcard_match(pattern, file_name))
    }
}

/// Filename associations are application preferences; provider descriptions remain unchanged.
pub const FILE_TYPE_SETTINGS_PREFIX: &str =
    crate::product_settings_key_prefix!("editor.file-types");
pub const FILE_NAME_ASSOCIATIONS_FIELD: &str = "name_associations";

/// KeyIDE's filename matchers are case-insensitive and permit `*` and `?`, not paths.
pub fn is_valid_file_name_pattern(pattern: &str) -> bool {
    !pattern.trim().is_empty()
        && pattern == pattern.trim()
        && !pattern.ends_with('.')
        && !pattern.contains(['/', '\\', ':', '<', '>', '"', '|', ';'])
        && !pattern.chars().any(char::is_control)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileNameAssociations(BTreeMap<String, AssociationOverride>);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AssociationOverride {
    assigned_to: Option<String>,
    removed_from: BTreeSet<String>,
}

impl FileNameAssociations {
    pub fn validate(value: &Value) -> Result<(), String> {
        let preferences: Self =
            Self::deserialize(value).map_err(|error| format!("无效文件名关联: {error}"))?;
        let valid_id = |id: &str| !id.trim().is_empty() && id == id.trim() && id != "unknown";
        let mut seen = BTreeSet::new();
        for (name, association) in preferences.0 {
            if !is_valid_file_name_pattern(&name)
                || !seen.insert(name.to_ascii_lowercase())
                || !association.assigned_to.as_deref().is_none_or(valid_id)
                || !association.removed_from.iter().all(|id| valid_id(id))
            {
                return Err(format!("无效或重复的文件名关联: {name}"));
            }
        }
        Ok(())
    }

    fn key(&self, pattern: &str) -> Option<&String> {
        self.0
            .keys()
            .find(|name| name.eq_ignore_ascii_case(pattern))
    }

    fn edit(&mut self, pattern: String, update: impl FnOnce(&mut AssociationOverride)) {
        let mut association = self
            .key(&pattern)
            .cloned()
            .and_then(|key| self.0.remove(&key))
            .unwrap_or_default();
        update(&mut association);
        if association != AssociationOverride::default() {
            self.0.insert(pattern, association);
        }
    }

    pub fn assign(&mut self, pattern: String, file_type: &str) {
        self.edit(pattern, |association| {
            association.removed_from.remove(file_type);
            association.assigned_to = Some(file_type.to_owned());
        });
    }

    pub fn remove(&mut self, pattern: String, file_type: &str, descriptors: &[FileTypeDescriptor]) {
        self.edit(pattern.clone(), |association| {
            let reassigned = association.assigned_to.as_deref() == Some(file_type);
            if reassigned {
                association.assigned_to = None;
            }
            for descriptor in descriptors {
                if descriptor.id != "unknown"
                    && (reassigned || descriptor.id == file_type)
                    && descriptor
                        .file_name_patterns()
                        .any(|name| name.eq_ignore_ascii_case(&pattern))
                {
                    association.removed_from.insert(descriptor.id.clone());
                }
            }
        });
    }

    /// Effective display patterns for a draft without mutating the running registry.
    pub fn patterns_by_type<'a>(
        &self,
        descriptors: &'a [FileTypeDescriptor],
    ) -> BTreeMap<&'a str, BTreeSet<String>> {
        let mut result: BTreeMap<&str, BTreeSet<String>> = descriptors
            .iter()
            .filter(|descriptor| descriptor.id != "unknown")
            .map(|descriptor| {
                (
                    descriptor.id.as_str(),
                    descriptor
                        .file_name_patterns()
                        .map(Cow::into_owned)
                        .collect(),
                )
            })
            .collect();
        for (pattern, association) in &self.0 {
            let target = Self::active_target(association, &result);
            for (id, names) in &mut result {
                if target.is_some() || association.removed_from.contains(*id) {
                    names.retain(|name| !name.eq_ignore_ascii_case(pattern));
                }
            }
            if let Some(target) = target {
                result
                    .get_mut(target)
                    .expect("active target is registered")
                    .insert(pattern.clone());
            }
        }
        result
    }

    fn active_target<'a, V>(
        association: &'a AssociationOverride,
        registered: &BTreeMap<&str, V>,
    ) -> Option<&'a str> {
        association
            .assigned_to
            .as_deref()
            .filter(|target| registered.contains_key(target))
    }
}

#[derive(Clone)]
struct RegisteredFileType {
    descriptor: FileTypeDescriptor,
    seq: u64,
    owner: Option<PluginId>,
    /// 被 owner 覆盖前的槽位快照（按注册顺序压栈，owner 撤回时恢复）。
    previous: Vec<(Option<PluginId>, FileTypeDescriptor, u64)>,
}

/// 文件类型注册表：内置类型 + 插件贡献；查询现算，支持注册覆盖与 owner 撤回。
#[derive(Clone)]
pub struct FileTypeRegistry {
    inner: Rc<RefCell<RegistryInner>>,
}

struct RegistryInner {
    entries: Vec<RegisteredFileType>,
    next_seq: u64,
    associations: FileNameAssociations,
    effective_rules: Option<Vec<FileTypeDescriptor>>,
}

impl RegistryInner {
    fn ordered_entries(&self) -> Vec<&RegisteredFileType> {
        let mut entries: Vec<_> = self.entries.iter().collect();
        entries.sort_by_key(|entry| (entry.descriptor.priority, entry.seq));
        entries
    }

    fn update_effective_rules(&mut self) {
        if self.associations.0.is_empty() {
            self.effective_rules = None;
            return;
        }

        let mut rules: Vec<_> = self
            .ordered_entries()
            .into_iter()
            .map(|entry| entry.descriptor.clone())
            .collect();
        let ids: BTreeMap<_, _> = self
            .entries
            .iter()
            .filter(|entry| entry.descriptor.id != "unknown")
            .map(|entry| (entry.descriptor.id.as_str(), entry))
            .collect();
        let mut assignments = BTreeMap::<_, FileTypeDescriptor>::new();
        for (pattern, association) in &self.associations.0 {
            let target = FileNameAssociations::active_target(association, &ids);
            for descriptor in &mut rules {
                if descriptor.id == "unknown"
                    || (target.is_none() && !association.removed_from.contains(&descriptor.id))
                {
                    continue;
                }
                descriptor.extensions.retain(|extension| {
                    !pattern
                        .strip_prefix("*.")
                        .is_some_and(|value| extension.eq_ignore_ascii_case(value))
                });
                descriptor
                    .file_names
                    .retain(|name| !name.eq_ignore_ascii_case(pattern));
                descriptor
                    .patterns
                    .retain(|name| !name.eq_ignore_ascii_case(pattern));
            }
            if let Some(target) = target {
                let entry = ids[target];
                let descriptor = &entry.descriptor;
                assignments
                    .entry((descriptor.priority, entry.seq))
                    .or_insert_with(|| FileTypeDescriptor {
                        icon: descriptor.icon.clone(),
                        priority: descriptor.priority,
                        ..FileTypeDescriptor::new(target, &descriptor.name)
                    })
                    .add_file_name_pattern(pattern);
            }
        }
        // Explicit associations take precedence without changing contribution priority.
        // Keep the regular priority and registration order among overlapping user patterns.
        rules.extend(assignments.into_values());
        self.effective_rules = Some(rules);
    }
}

impl Default for FileTypeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl FileTypeRegistry {
    /// 空注册表：文件类型完全由插件/产品贡献注册；`unknown` 仅作未命中兜底 id。
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(RegistryInner {
                entries: Vec::new(),
                next_seq: 0,
                associations: FileNameAssociations::default(),
                effective_rules: None,
            })),
        }
    }

    fn normalize_descriptor(
        mut descriptor: FileTypeDescriptor,
    ) -> Result<FileTypeDescriptor, FileTypeError> {
        descriptor.id = descriptor.id.trim().to_owned();
        if descriptor.id.is_empty() {
            return Err(FileTypeError::InvalidDescriptor(
                "文件类型 id 不能为空".to_owned(),
            ));
        }
        if descriptor.name.trim().is_empty() {
            return Err(FileTypeError::InvalidDescriptor(
                "文件类型名称不能为空".to_owned(),
            ));
        }
        descriptor.name = descriptor.name.trim().to_owned();
        Ok(descriptor)
    }

    /// 注册/覆盖一条无 owner 的文件类型描述；同 id 原地替换（保留槽位顺序）。
    pub fn register(&self, descriptor: FileTypeDescriptor) -> Result<(), FileTypeError> {
        let descriptor = Self::normalize_descriptor(descriptor)?;
        let mut inner = self.inner.borrow_mut();
        let seq = inner.next_seq;
        inner.next_seq += 1;
        if let Some(slot) = inner
            .entries
            .iter_mut()
            .find(|entry| entry.descriptor.id == descriptor.id)
        {
            slot.descriptor = descriptor;
            slot.seq = seq;
            slot.owner = None;
            slot.previous.clear();
        } else {
            inner.entries.push(RegisteredFileType {
                descriptor,
                seq,
                owner: None,
                previous: Vec::new(),
            });
        }
        inner.update_effective_rules();
        Ok(())
    }

    /// 注册/覆盖一条带 owner 的描述符；保留被覆盖槽位，按 owner 撤回时自动恢复。
    pub fn register_owned(
        &self,
        owner: PluginId,
        descriptor: FileTypeDescriptor,
    ) -> Result<(), FileTypeError> {
        let descriptor = Self::normalize_descriptor(descriptor)?;
        let mut inner = self.inner.borrow_mut();
        let seq = inner.next_seq;
        inner.next_seq += 1;
        if let Some(slot) = inner
            .entries
            .iter_mut()
            .find(|entry| entry.descriptor.id == descriptor.id)
        {
            if slot.owner == Some(owner) {
                slot.descriptor = descriptor;
                slot.seq = seq;
            } else {
                slot.previous
                    .push((slot.owner, slot.descriptor.clone(), slot.seq));
                slot.descriptor = descriptor;
                slot.owner = Some(owner);
                slot.seq = seq;
            }
        } else {
            inner.entries.push(RegisteredFileType {
                descriptor,
                seq,
                owner: Some(owner),
                previous: Vec::new(),
            });
        }
        inner.update_effective_rules();
        Ok(())
    }

    /// 移除指定 id 的当前槽位，返回被移除的描述符。
    pub fn unregister(&self, id: &str) -> Option<FileTypeDescriptor> {
        let mut inner = self.inner.borrow_mut();
        let index = inner
            .entries
            .iter()
            .position(|entry| entry.descriptor.id == id)?;
        let descriptor = inner.entries.remove(index).descriptor;
        inner.update_effective_rules();
        Some(descriptor)
    }

    /// 按 owner 撤回该插件当前生效的全部描述符并恢复被覆盖的先前槽位，返回撤回条目数。
    /// 即使该 owner 的条目正被另一插件覆盖（藏在覆盖栈中）也一并移除，避免后续恢复幽灵条目。
    pub fn unregister_owner(&self, owner: PluginId) -> usize {
        let mut inner = self.inner.borrow_mut();
        let mut removed = 0usize;
        let mut index = 0usize;
        while index < inner.entries.len() {
            let entry = &mut inner.entries[index];
            let before = entry.previous.len();
            entry
                .previous
                .retain(|(previous_owner, _, _)| *previous_owner != Some(owner));
            removed += before - entry.previous.len();
            if entry.owner == Some(owner) {
                removed += 1;
                if let Some((previous_owner, previous_descriptor, previous_seq)) =
                    entry.previous.pop()
                {
                    entry.owner = previous_owner;
                    entry.descriptor = previous_descriptor;
                    entry.seq = previous_seq;
                } else {
                    inner.entries.remove(index);
                    continue;
                }
            }
            index += 1;
        }
        if removed != 0 {
            inner.update_effective_rules();
        }
        removed
    }

    pub fn owner_of(&self, id: &str) -> Option<PluginId> {
        self.inner
            .borrow()
            .entries
            .iter()
            .find(|entry| entry.descriptor.id == id)
            .and_then(|entry| entry.owner)
    }

    pub fn descriptors(&self) -> Vec<FileTypeDescriptor> {
        self.inner
            .borrow()
            .entries
            .iter()
            .map(|entry| entry.descriptor.clone())
            .collect()
    }

    /// Effective rule snapshot in ascending precedence, including explicit user associations
    /// after provider rules. Consumers can scan backward to find the winning file type.
    pub fn ordered_descriptors(&self) -> Vec<FileTypeDescriptor> {
        let inner = self.inner.borrow();
        if let Some(rules) = &inner.effective_rules {
            return rules.clone();
        }
        inner
            .ordered_entries()
            .into_iter()
            .map(|entry| entry.descriptor.clone())
            .collect()
    }

    pub fn descriptor(&self, id: &str) -> Option<FileTypeDescriptor> {
        self.inner
            .borrow()
            .entries
            .iter()
            .find(|entry| entry.descriptor.id == id)
            .map(|entry| entry.descriptor.clone())
    }

    /// 按路径解析最佳匹配描述符；无命中返回 `None`。
    pub fn resolve(&self, path: &Path) -> Option<FileTypeDescriptor> {
        let inner = self.inner.borrow();
        if let Some(rules) = &inner.effective_rules {
            let found = rules
                .iter()
                .rev()
                .find(|descriptor| descriptor.id != "unknown" && descriptor.matches_path(path))?;
            return inner
                .entries
                .iter()
                .find(|entry| entry.descriptor.id == found.id)
                .map(|entry| entry.descriptor.clone());
        }
        let mut best: Option<(i32, u64, &FileTypeDescriptor)> = None;
        for entry in &inner.entries {
            if entry.descriptor.id == "unknown" || !entry.descriptor.matches_path(path) {
                continue;
            }
            let key = (entry.descriptor.priority, entry.seq);
            let better = match best {
                None => true,
                Some((priority, seq, _)) => key > (priority, seq),
            };
            if better {
                best = Some((key.0, key.1, &entry.descriptor));
            }
        }
        best.map(|(_, _, descriptor)| descriptor.clone())
    }

    pub fn classify(&self, path: &Path) -> FileTypeId {
        self.resolve(path)
            .map(|descriptor| FileTypeId::new(descriptor.id))
            .unwrap_or_else(FileTypeId::unknown)
    }

    pub fn file_type(&self, path: &Path) -> FileType {
        FileType::from_id(self.classify(path).as_str())
    }

    pub fn icon_id(&self, path: &Path) -> Option<String> {
        self.resolve(path)
            .and_then(|descriptor| descriptor.icon)
            .or_else(|| {
                self.descriptor("unknown")
                    .and_then(|descriptor| descriptor.icon)
            })
    }
}

/// 插件贡献文件类型的扩展点（应用级）。
pub const FILE_TYPE_EP: ExtensionPoint<FileTypeDescriptor> =
    ExtensionPoint::new("keyide.fileType", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&FILE_TYPE_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, descriptor: FileTypeDescriptor) {
    let order = descriptor.priority;
    host.register_extension(&FILE_TYPE_EP, order, descriptor);
}

struct FileTypeSink;

impl ContributionSink for FileTypeSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::FileType
    }

    fn validate(
        &self,
        _application: &Application,
        _owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let mut ids = std::collections::BTreeSet::new();
        for descriptor in &batch.file_types {
            FileTypeRegistry::normalize_descriptor(descriptor.clone())
                .map_err(|error| error.to_string())?;
            if !ids.insert(descriptor.id.trim()) {
                return Err(format!("文件类型 id 重复: {}", descriptor.id.trim()));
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
        let registry = application
            .services()
            .get::<FileTypeRegistry>()
            .ok_or_else(|| "FileTypeRegistry 服务未装配".to_string())?;
        for descriptor in &batch.file_types {
            registry
                .register_owned(owner.plugin, descriptor.clone())
                .map_err(|error| error.to_string())?;
            let already_declared =
                application
                    .extensions()
                    .items(&FILE_TYPE_EP)
                    .iter()
                    .any(|entry| {
                        entry.plugin == owner.plugin && entry.value.id == descriptor.id.trim()
                    });
            if application.extensions().is_declared(FILE_TYPE_EP.id()) && !already_declared {
                application
                    .extensions()
                    .register(
                        &FILE_TYPE_EP,
                        owner.plugin,
                        descriptor.priority,
                        descriptor.clone(),
                    )
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }

    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize {
        let registry_removed = application
            .services()
            .get::<FileTypeRegistry>()
            .map(|registry| registry.unregister_owner(owner.plugin))
            .unwrap_or(0);
        let extension_removed = application
            .extensions()
            .remove_plugin_from(&FILE_TYPE_EP, owner.plugin);
        registry_removed + extension_removed
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(std::rc::Rc::new(FileTypeSink));
}

pub(crate) fn install_application_services(application: &Application) {
    let registry = FileTypeRegistry::new();
    let settings = application.settings_service();
    let key = format!("{FILE_TYPE_SETTINGS_PREFIX}.{FILE_NAME_ASSOCIATIONS_FIELD}");
    settings
        .register_raw(
            &key,
            crate::settings::LEGACY_PRODUCT_SETTINGS_PREFIX,
            SettingScope::Application,
            json!({}),
            FileNameAssociations::validate,
        )
        .expect("file name association settings schema");
    if let Ok(value) = settings.get_raw(&key)
        && let Ok(preferences) = FileNameAssociations::deserialize(&value)
    {
        registry.inner.borrow_mut().associations = preferences;
    }
    let inner = Rc::downgrade(&registry.inner);
    let subscription = settings.subscribe(move |event| {
        if event.key == key
            && event.scope == SettingScope::Application
            && let Some(inner) = inner.upgrade()
        {
            let mut inner = inner.borrow_mut();
            inner.associations = event
                .new_value
                .as_ref()
                .and_then(|value| FileNameAssociations::deserialize(value).ok())
                .unwrap_or_default();
            inner.update_effective_rules();
        }
    });
    application.disposer().register(move || drop(subscription));
    application.services().register(registry);
}

/// 支持 `*`（任意串）与 `?`（单字符）的通配符匹配，忽略 ASCII 大小写。
pub(crate) fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let text: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut match_from = 0usize;
    while ti < text.len() {
        if pi < pattern.len() && (pattern[pi] == '?' || pattern[pi] == text[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = Some(pi);
            match_from = ti;
            pi += 1;
        } else if let Some(star_index) = star {
            pi = star_index + 1;
            match_from += 1;
            ti = match_from;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    #[test]
    fn empty_registry_is_neutral_and_explicit_descriptors_classify() {
        let registry = FileTypeRegistry::new();
        assert!(registry.descriptors().is_empty());
        assert_eq!(registry.classify(Path::new("main.rs")).as_str(), "unknown");
        assert_eq!(registry.icon_id(Path::new("main.rs")), None);
        registry
            .register(FileTypeDescriptor::new("unknown", "Unknown").with_icon("unknown"))
            .expect("注册兜底");
        registry
            .register(
                FileTypeDescriptor::new("custom", "Custom")
                    .with_extension("rs")
                    .with_icon("custom"),
            )
            .expect("注册自定义类型");
        assert_eq!(
            registry.classify(Path::new("src/main.rs")).as_str(),
            "custom"
        );
        assert_eq!(
            registry.icon_id(Path::new("src/main.rs")).as_deref(),
            Some("custom")
        );
        assert_eq!(
            registry.icon_id(Path::new("noext")).as_deref(),
            Some("unknown")
        );
        assert_eq!(
            registry.file_type(Path::new("src/main.rs")),
            FileType::new("custom")
        );
        assert_eq!(
            registry.file_type(Path::new("README.md")),
            FileType::unknown()
        );
    }

    #[test]
    fn descriptors_support_file_names_patterns_and_priority() {
        let registry = FileTypeRegistry::new();
        registry
            .register(
                FileTypeDescriptor::new("make", "Make")
                    .with_file_name("Makefile")
                    .with_pattern("*.mk")
                    .with_priority(1)
                    .with_icon("make-icon"),
            )
            .expect("注册");
        registry
            .register(
                FileTypeDescriptor::new("make-override", "Make Override")
                    .with_pattern("Make*")
                    .with_priority(5)
                    .with_icon("override-icon"),
            )
            .expect("高优先级");
        assert_eq!(
            registry.classify(Path::new("Makefile")).as_str(),
            "make-override"
        );
        assert_eq!(
            registry.icon_id(Path::new("Makefile")).as_deref(),
            Some("override-icon")
        );
        registry
            .register(
                FileTypeDescriptor::new("script", "Script")
                    .with_file_name("script.cfg")
                    .with_pattern("*.script")
                    .with_icon("script"),
            )
            .expect("注册自定义脚本类型");
        assert_eq!(
            registry.classify(Path::new("script.cfg")).as_str(),
            "script"
        );
        assert_eq!(
            registry.classify(Path::new("tool.script")).as_str(),
            "script"
        );
        assert!(wildcard_match("*.script", "tool.SCRIPT"));
        assert!(!wildcard_match("*.script", "tool.script.bak"));
    }

    #[test]
    fn plugin_file_type_contribution_registers_into_registry() {
        struct ZigPlugin;
        impl Plugin for ZigPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("zig", "Zig", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                contribute(
                    host,
                    FileTypeDescriptor::new("zig", "Zig")
                        .with_extension("zig")
                        .with_file_name("build.zig")
                        .with_icon("zig"),
                );
            }
        }
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-file-types-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        )));
        declare_extensions(&app).expect("声明");
        let report = app.load_plugins(&[&ZigPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let failures = crate::contribution::materialize_extension_points(&app);
        assert!(failures.is_empty(), "{failures:?}");
        let registry = app
            .services()
            .get::<FileTypeRegistry>()
            .expect("FileTypeRegistry");
        assert_eq!(registry.classify(Path::new("src/main.zig")).as_str(), "zig");
        assert_eq!(
            registry.file_type(Path::new("src/main.zig")),
            FileType::new("zig")
        );
        assert_eq!(registry.owner_of("zig"), Some(PluginId("zig")));
    }

    #[test]
    fn invalid_and_replaced_descriptors_are_handled() {
        let registry = FileTypeRegistry::new();
        assert!(
            registry
                .register(FileTypeDescriptor::new("  ", "Bad"))
                .is_err()
        );
        registry
            .register(FileTypeDescriptor::new("foo", "Foo").with_extension(".FOO"))
            .expect("注册");
        registry
            .register(
                FileTypeDescriptor::new("foo", "Foo v2")
                    .with_extension("bar")
                    .with_icon("foo-v2"),
            )
            .expect("覆盖");
        assert_eq!(registry.descriptor("foo").expect("描述符").name, "Foo v2");
        assert_eq!(registry.classify(Path::new("a.bar")).as_str(), "foo");
        assert_eq!(registry.classify(Path::new("a.foo")).as_str(), "unknown");
        assert_eq!(registry.descriptors().len(), 1);
    }
}
