//! 语言注册表：`FileType` → 语言 → 语法/服务器配置，以及插件贡献扩展点。
//!
//! 平台不内置具体语言/服务器；语言描述由产品核心或插件经 [`LANGUAGE_EP`] 注册。

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};
use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::file_types::{FileTypeId, FileTypeRegistry};
use crate::plugin::PluginId;
use crate::vfs::FileType;

use super::descriptor::LanguageDescriptor;
use super::types::LanguageError;

/// 插件贡献语言配置的扩展点；应用启动时由 `app` 声明并灌入注册表。
pub const LANGUAGE_EP: ExtensionPoint<LanguageDescriptor> =
    ExtensionPoint::new("keyide.language", ExtensionArea::Application);

/// 一条带 owner 的语言注册条目；同一语言 id 可保留多个 owner 的覆盖栈。
#[derive(Clone, Debug)]
struct RegisteredLanguage {
    owner: Option<PluginId>,
    descriptor: LanguageDescriptor,
}

/// 应用级语言注册表服务（`Application::services()` 中持有）。
#[derive(Clone)]
pub struct LanguageRegistry {
    inner: Rc<RefCell<Vec<RegisteredLanguage>>>,
}

impl LanguageRegistry {
    /// 空注册表：具体语言由产品核心/插件贡献注册。
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// 用给定描述符表建注册表（测试/嵌入式）。id 重复时后者覆盖前者。
    pub fn from_descriptors(descriptors: impl IntoIterator<Item = LanguageDescriptor>) -> Self {
        let registry = Self::new();
        for descriptor in descriptors {
            let _ = registry.register(descriptor);
        }
        registry
    }

    /// 注册/覆盖一条无 owner 的语言描述符（兼容入口）。同一 id 替换槽位并保留顺序。
    pub fn register(&self, descriptor: LanguageDescriptor) -> Result<(), LanguageError> {
        if descriptor.id.trim().is_empty() {
            return Err(LanguageError::Protocol("语言 id 不能为空".into()));
        }
        let mut entries = self.inner.borrow_mut();
        if let Some(position) = entries
            .iter()
            .position(|entry| entry.descriptor.id == descriptor.id)
        {
            entries.retain(|entry| entry.descriptor.id != descriptor.id);
            entries.insert(
                position,
                RegisteredLanguage {
                    owner: None,
                    descriptor,
                },
            );
        } else {
            entries.push(RegisteredLanguage {
                owner: None,
                descriptor,
            });
        }
        Ok(())
    }

    /// 注册/覆盖某 owner 贡献的语言描述符；保留其它 owner 的先前条目以便按 owner 撤回后恢复。
    pub fn register_owned(
        &self,
        owner: PluginId,
        descriptor: LanguageDescriptor,
    ) -> Result<(), LanguageError> {
        if descriptor.id.trim().is_empty() {
            return Err(LanguageError::Protocol("语言 id 不能为空".into()));
        }
        let mut entries = self.inner.borrow_mut();
        entries
            .retain(|entry| !(entry.descriptor.id == descriptor.id && entry.owner == Some(owner)));
        entries.push(RegisteredLanguage {
            owner: Some(owner),
            descriptor,
        });
        Ok(())
    }

    /// 移除指定 id 的全部语言描述符（含覆盖栈）；返回原先生效的描述符。
    pub fn unregister(&self, id: &str) -> Option<LanguageDescriptor> {
        let mut entries = self.inner.borrow_mut();
        let last = entries
            .iter()
            .rev()
            .find(|entry| entry.descriptor.id == id)
            .map(|entry| entry.descriptor.clone())?;
        entries.retain(|entry| entry.descriptor.id != id);
        Some(last)
    }

    /// 按 owner 撤回该插件注册的全部语言条目，返回移除条目数；若曾覆盖其它 owner 则自动恢复。
    pub fn unregister_owner(&self, owner: PluginId) -> usize {
        let mut entries = self.inner.borrow_mut();
        let before = entries.len();
        entries.retain(|entry| entry.owner != Some(owner));
        before - entries.len()
    }

    /// 当前生效条目的 owner（无 owner 的兼容注册返回 None）。
    pub fn owner_of(&self, id: &str) -> Option<PluginId> {
        self.inner
            .borrow()
            .iter()
            .rev()
            .find(|entry| entry.descriptor.id == id)
            .and_then(|entry| entry.owner)
    }

    fn active_last_first(&self) -> Vec<LanguageDescriptor> {
        let entries = self.inner.borrow();
        let mut seen = std::collections::BTreeSet::new();
        let mut active = Vec::new();
        for entry in entries.iter().rev() {
            if seen.insert(entry.descriptor.id.clone()) {
                active.push(entry.descriptor.clone());
            }
        }
        active
    }

    /// 按文件类型查语言；同一类型被多条描述符覆盖时取最后注册者。
    pub fn descriptor_for_file_type(&self, file_type: FileType) -> Option<LanguageDescriptor> {
        self.descriptor_for_file_type_id(file_type.id())
    }

    /// 按可扩展文件类型 id 查语言（含插件自定义 FileTypeId）；只在各语言 id 当前生效条目中查找。
    pub fn descriptor_for_file_type_id(&self, file_type_id: &str) -> Option<LanguageDescriptor> {
        self.active_last_first()
            .into_iter()
            .find(|descriptor| descriptor.matches_file_type_id(file_type_id))
    }

    /// 文件类型 id → 语言 id（双向映射的查询方向）。
    pub fn language_id_for_file_type(&self, file_type_id: &str) -> Option<String> {
        self.descriptor_for_file_type_id(file_type_id)
            .map(|descriptor| descriptor.id)
    }

    /// 语言 id → 该语言声明的全部文件类型 id（双向映射的反向查询）。
    pub fn file_type_ids_for_language(&self, language_id: &str) -> Vec<FileTypeId> {
        self.descriptor(language_id)
            .map(|descriptor| descriptor.all_file_type_ids())
            .unwrap_or_default()
    }

    /// 按 `FileTypeRegistry` 的可扩展分类解析路径语言。
    pub fn descriptor_for_path_with_file_types(
        &self,
        path: &Path,
        file_types: &FileTypeRegistry,
    ) -> Option<LanguageDescriptor> {
        self.descriptor_for_file_type_id(file_types.classify(path).as_str())
    }

    pub fn descriptor(&self, id: &str) -> Option<LanguageDescriptor> {
        self.inner
            .borrow()
            .iter()
            .rev()
            .find(|entry| entry.descriptor.id == id)
            .map(|entry| entry.descriptor.clone())
    }

    pub fn descriptors(&self) -> Vec<LanguageDescriptor> {
        let entries = self.inner.borrow();
        let mut seen = std::collections::BTreeSet::new();
        let mut ids = Vec::new();
        for entry in entries.iter() {
            if seen.insert(entry.descriptor.id.clone()) {
                ids.push(entry.descriptor.id.clone());
            }
        }
        ids.into_iter()
            .filter_map(|id| {
                entries
                    .iter()
                    .rev()
                    .find(|entry| entry.descriptor.id == id)
                    .map(|entry| entry.descriptor.clone())
            })
            .collect()
    }
}

impl Default for LanguageRegistry {
    fn default() -> Self {
        Self::new()
    }
}

const LANGUAGE_CONTRIBUTION_ORDER: i32 = 100;

struct LanguageSink;

impl ContributionSink for LanguageSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::Language
    }

    fn validate(
        &self,
        _application: &Application,
        _owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let mut ids = std::collections::BTreeSet::new();
        for language in &batch.languages {
            if language.id.trim().is_empty() {
                return Err("语言 id 不能为空".to_string());
            }
            if language.name.trim().is_empty() {
                return Err(format!("语言 {} 的名称不能为空", language.id));
            }
            if let Some(server) = &language.server
                && server.command.trim().is_empty()
            {
                return Err(format!("语言 {} 的 server.command 不能为空", language.id));
            }
            if !ids.insert(language.id.as_str()) {
                return Err(format!("语言 id 重复: {}", language.id));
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
            .get::<LanguageRegistry>()
            .ok_or_else(|| "语言注册表服务未装配".to_string())?;
        for descriptor in &batch.languages {
            registry
                .register_owned(owner.plugin, descriptor.clone())
                .map_err(|error| error.to_string())?;
            let already_declared = application
                .extensions()
                .items(&LANGUAGE_EP)
                .iter()
                .any(|entry| entry.plugin == owner.plugin && entry.value.id == descriptor.id);
            if application.extensions().is_declared(LANGUAGE_EP.id()) && !already_declared {
                application
                    .extensions()
                    .register(
                        &LANGUAGE_EP,
                        owner.plugin,
                        LANGUAGE_CONTRIBUTION_ORDER,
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
            .get::<LanguageRegistry>()
            .map(|registry| registry.unregister_owner(owner.plugin))
            .unwrap_or(0);
        let extension_removed = application
            .extensions()
            .remove_plugin_from(&LANGUAGE_EP, owner.plugin);
        registry_removed + extension_removed
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(std::rc::Rc::new(LanguageSink));
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    super::template_data::install_settings(application.settings_service());
    application.services().register(LanguageRegistry::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_types::{FileTypeDescriptor, FileTypeRegistry};
    use crate::language::descriptor::LanguageServerConfig;

    fn sample_file_types() -> FileTypeRegistry {
        let registry = FileTypeRegistry::new();
        registry
            .register(FileTypeDescriptor::new("unknown", "Unknown").with_icon("unknown"))
            .expect("兜底类型");
        registry
            .register(
                FileTypeDescriptor::new("alpha", "Alpha")
                    .with_extension("alpha")
                    .with_icon("alpha"),
            )
            .expect("alpha");
        registry
            .register(
                FileTypeDescriptor::new("beta", "Beta")
                    .with_extensions(["beta", "b"])
                    .with_icon("beta"),
            )
            .expect("beta");
        registry
            .register(
                FileTypeDescriptor::new("plain", "Plain")
                    .with_extension("txt")
                    .with_icon("plain"),
            )
            .expect("plain");
        registry
    }

    fn sample_languages() -> LanguageRegistry {
        LanguageRegistry::from_descriptors([
            LanguageDescriptor::new("alpha", "Alpha", [FileType::new("alpha")])
                .with_syntax("alpha-syntax")
                .with_server(LanguageServerConfig::new("alpha-lsp")),
            LanguageDescriptor::new("beta", "Beta", [FileType::new("beta"), FileType::new("b")])
                .with_syntax("beta-syntax")
                .with_server(LanguageServerConfig::new("beta-lsp")),
            LanguageDescriptor::new("plain", "Plain", [FileType::new("plain")]),
        ])
    }

    #[test]
    fn empty_registry_is_neutral_and_resolves_nothing() {
        let registry = LanguageRegistry::new();
        assert!(registry.descriptors().is_empty());
        assert!(registry.descriptor("anything").is_none());
        assert!(registry.descriptor_for_file_type_id("anything").is_none());
        assert!(
            registry
                .descriptor_for_path_with_file_types(
                    Path::new("src/main.alpha"),
                    &sample_file_types()
                )
                .is_none()
        );
    }

    #[test]
    fn explicit_registry_maps_types_languages_and_paths() {
        let file_types = sample_file_types();
        let registry = sample_languages();
        assert_eq!(registry.descriptors().len(), 3);

        let alpha = registry
            .descriptor_for_path_with_file_types(Path::new("src/main.alpha"), &file_types)
            .expect("alpha 映射");
        assert_eq!(alpha.id, "alpha");
        assert_eq!(alpha.syntax_language.as_deref(), Some("alpha-syntax"));
        assert_eq!(
            alpha.server.as_ref().map(|s| s.command.as_str()),
            Some("alpha-lsp")
        );

        let beta = registry
            .descriptor_for_path_with_file_types(Path::new("src/lib.BETA"), &file_types)
            .expect("beta 映射");
        assert_eq!(beta.id, "beta");
        assert_eq!(beta.syntax_language.as_deref(), Some("beta-syntax"));
        assert_eq!(
            beta.server.as_ref().map(|s| s.command.as_str()),
            Some("beta-lsp")
        );
        assert_eq!(
            registry
                .descriptor_for_path_with_file_types(Path::new("include/plain.b"), &file_types)
                .map(|d| d.id),
            Some("beta".into())
        );

        let plain = registry
            .descriptor_for_path_with_file_types(Path::new("notes.txt"), &file_types)
            .expect("纯文本映射");
        assert_eq!(plain.id, "plain");
        assert!(plain.syntax_language.is_none());
        assert!(plain.server.is_none());

        assert!(
            registry
                .descriptor_for_path_with_file_types(Path::new("README.unknown"), &file_types)
                .is_none()
        );
        assert_eq!(
            registry
                .descriptor_for_file_type(FileType::new("alpha"))
                .map(|d| d.id),
            Some("alpha".into())
        );
    }

    #[test]
    fn registering_the_same_id_replaces_in_place_and_new_type_override_wins() {
        let registry = sample_languages();
        let count = registry.descriptors().len();
        registry
            .register(
                LanguageDescriptor::new("alpha", "Alpha (custom)", [FileType::new("alpha")])
                    .with_syntax("alpha-syntax")
                    .with_server(LanguageServerConfig::new("alpha-lsp-custom").arg("--log")),
            )
            .expect("覆盖 alpha");
        assert_eq!(registry.descriptors().len(), count, "同 id 覆盖不增加条目");
        let alpha = registry.descriptor("alpha").expect("alpha");
        assert_eq!(alpha.name, "Alpha (custom)");
        assert_eq!(
            alpha.server.as_ref().map(|s| s.command.as_str()),
            Some("alpha-lsp-custom")
        );

        // 新语言抢一个已有 FileType：后注册者胜出，旧语言仍可按 id 找到。
        registry
            .register(LanguageDescriptor::new(
                "alpha-next",
                "Alpha Next",
                [FileType::new("alpha")],
            ))
            .expect("新语言");
        assert_eq!(
            registry
                .descriptor_for_file_type(FileType::new("alpha"))
                .map(|d| d.id),
            Some("alpha-next".into())
        );
        assert!(registry.descriptor("alpha").is_some());
    }

    #[test]
    fn custom_file_type_ids_map_both_directions_with_registry() {
        let file_types = FileTypeRegistry::new();
        file_types
            .register(
                FileTypeDescriptor::new("custom", "Custom")
                    .with_extension("custom")
                    .with_icon("custom"),
            )
            .expect("注册 custom 文件类型");
        let languages = LanguageRegistry::new();
        languages
            .register(
                LanguageDescriptor::new("custom-lang", "Custom Lang", [])
                    .with_file_type_ids(["custom"])
                    .with_syntax("custom-syntax"),
            )
            .expect("注册 custom 语言");

        let descriptor = languages
            .descriptor_for_path_with_file_types(Path::new("src/main.custom"), &file_types)
            .expect("按注册表解析 custom");
        assert_eq!(descriptor.id, "custom-lang");
        assert_eq!(
            languages.language_id_for_file_type("custom").as_deref(),
            Some("custom-lang")
        );
        assert_eq!(
            languages.file_type_ids_for_language("custom-lang"),
            vec![FileTypeId::new("custom")]
        );
        assert_eq!(
            languages
                .descriptor_for_file_type(FileType::new("custom"))
                .map(|d| d.id),
            Some("custom-lang".to_owned())
        );
        assert!(
            languages
                .descriptor_for_path_with_file_types(Path::new("README.unknown"), &file_types)
                .is_none()
        );
    }

    #[test]
    fn empty_language_id_is_rejected() {
        let registry = LanguageRegistry::new();
        assert!(matches!(
            registry.register(LanguageDescriptor::new(
                "  ",
                "bad",
                [FileType::new("plain")]
            )),
            Err(LanguageError::Protocol(_))
        ));
    }

    #[test]
    fn descriptors_keep_server_args_and_env() {
        let registry = LanguageRegistry::from_descriptors([LanguageDescriptor::new(
            "beta",
            "Beta",
            [FileType::new("beta")],
        )
        .with_syntax("beta-syntax")
        .with_server(
            LanguageServerConfig::new("beta-lsp")
                .arg("--background-index")
                .env("BETA_TEST", "1"),
        )]);
        let descriptor = registry.descriptor("beta").expect("beta");
        let server = descriptor.server.expect("server");
        assert_eq!(server.command, "beta-lsp");
        assert_eq!(server.args, ["--background-index"]);
        assert_eq!(server.env, [("BETA_TEST".to_string(), "1".to_string())]);
    }
}
