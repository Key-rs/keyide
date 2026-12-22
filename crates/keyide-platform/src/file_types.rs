//! FileTypeRegistry：可扩展文件类型描述（扩展名/文件名/glob 模式/优先级/图标 id）。

use std::cell::RefCell;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::{PluginHost, PluginId};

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
        Ok(())
    }

    /// 移除指定 id 的当前槽位，返回被移除的描述符。
    pub fn unregister(&self, id: &str) -> Option<FileTypeDescriptor> {
        let mut inner = self.inner.borrow_mut();
        let index = inner
            .entries
            .iter()
            .position(|entry| entry.descriptor.id == id)?;
        Some(inner.entries.remove(index).descriptor)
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

    /// 按匹配优先级升序返回描述符快照；后台线程可沿表扫描并取最后一个命中项。
    pub fn ordered_descriptors(&self) -> Vec<FileTypeDescriptor> {
        let inner = self.inner.borrow();
        let mut entries: Vec<_> = inner.entries.iter().collect();
        entries.sort_by_key(|entry| (entry.descriptor.priority, entry.seq));
        entries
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

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(FileTypeRegistry::new());
}

/// 支持 `*`（任意串）与 `?`（单字符）的通配符匹配，忽略 ASCII 大小写。
fn wildcard_match(pattern: &str, text: &str) -> bool {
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
