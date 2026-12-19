//! 语言注册表：`FileType` → 语言 → 语法/服务器配置，以及插件贡献扩展点。
//!
//! 内置 Rust/C/C++（Tree-sitter 语法 + 默认服务器 `rust-analyzer` / `clangd`）与
//! 纯文本类语言；插件经 [`LANGUAGE_EP`] 贡献或覆盖 [`LanguageDescriptor`]。

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::file_types::{FileTypeId, FileTypeRegistry};
use crate::vfs::FileType;

use super::descriptor::{LanguageDescriptor, LanguageServerConfig};
use super::types::LanguageError;

/// 插件贡献语言配置的扩展点；应用启动时由 `app` 声明并灌入注册表。
pub const LANGUAGE_EP: ExtensionPoint<LanguageDescriptor> =
    ExtensionPoint::new("keyide.language", ExtensionArea::Application);

/// 应用级语言注册表服务（`Application::services()` 中持有）。
#[derive(Clone)]
pub struct LanguageRegistry {
    inner: Rc<RefCell<Vec<LanguageDescriptor>>>,
}

impl LanguageRegistry {
    /// 内置语言表：Rust / C / C++（含头文件）/ JSON / TOML / Markdown / 纯文本 / Shell。
    pub fn builtin() -> Self {
        Self {
            inner: Rc::new(RefCell::new(builtin_descriptors())),
        }
    }

    /// 用给定描述符表建注册表（测试/嵌入式）。id 重复时后者覆盖前者。
    pub fn from_descriptors(descriptors: impl IntoIterator<Item = LanguageDescriptor>) -> Self {
        let registry = Self {
            inner: Rc::new(RefCell::new(Vec::new())),
        };
        for descriptor in descriptors {
            let _ = registry.register(descriptor);
        }
        registry
    }

    /// 注册/覆盖一条语言描述符。同一 id 整体替换（保留原槽位）；新 id 追加。
    pub fn register(&self, descriptor: LanguageDescriptor) -> Result<(), LanguageError> {
        if descriptor.id.trim().is_empty() {
            return Err(LanguageError::Protocol("语言 id 不能为空".into()));
        }
        let mut descriptors = self.inner.borrow_mut();
        if let Some(slot) = descriptors.iter_mut().find(|d| d.id == descriptor.id) {
            *slot = descriptor;
        } else {
            descriptors.push(descriptor);
        }
        Ok(())
    }

    /// 移除指定 id 的语言描述符（运行时插件撤回/重启时恢复原槽位）。
    pub fn unregister(&self, id: &str) -> Option<LanguageDescriptor> {
        let mut descriptors = self.inner.borrow_mut();
        let index = descriptors
            .iter()
            .position(|descriptor| descriptor.id == id)?;
        Some(descriptors.remove(index))
    }

    /// 按文件类型查语言；同一类型被多条描述符覆盖时取最后注册者。
    pub fn descriptor_for_file_type(&self, file_type: FileType) -> Option<LanguageDescriptor> {
        self.descriptor_for_file_type_id(file_type.id())
    }

    /// 按可扩展文件类型 id 查语言（含插件自定义 FileTypeId）。
    pub fn descriptor_for_file_type_id(&self, file_type_id: &str) -> Option<LanguageDescriptor> {
        self.inner
            .borrow()
            .iter()
            .rev()
            .find(|descriptor| descriptor.matches_file_type_id(file_type_id))
            .cloned()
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

    /// 按路径扩展名解析语言（内置硬编码分类；插件扩展请用 `descriptor_for_path_with_file_types`）。
    pub fn descriptor_for_path(&self, path: &Path) -> Option<LanguageDescriptor> {
        self.descriptor_for_file_type(FileType::from_path(path))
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
            .find(|descriptor| descriptor.id == id)
            .cloned()
    }

    pub fn descriptors(&self) -> Vec<LanguageDescriptor> {
        self.inner.borrow().clone()
    }
}

impl Default for LanguageRegistry {
    fn default() -> Self {
        Self::builtin()
    }
}

fn builtin_descriptors() -> Vec<LanguageDescriptor> {
    vec![
        LanguageDescriptor::new("rust", "Rust", [FileType::Rust])
            .with_syntax("rust")
            .with_server(LanguageServerConfig::new("rust-analyzer")),
        LanguageDescriptor::new("c", "C", [FileType::C])
            .with_syntax("c")
            .with_server(LanguageServerConfig::new("clangd")),
        LanguageDescriptor::new("cpp", "C++", [FileType::Cpp, FileType::Header])
            .with_syntax("cpp")
            .with_server(LanguageServerConfig::new("clangd")),
        LanguageDescriptor::new("json", "JSON", [FileType::Json]),
        LanguageDescriptor::new("toml", "TOML", [FileType::Toml]),
        LanguageDescriptor::new("markdown", "Markdown", [FileType::Markdown]),
        LanguageDescriptor::new("text", "Plain Text", [FileType::Text]),
        LanguageDescriptor::new("shell", "Shell", [FileType::Shell]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_registry_maps_rust_c_cpp_and_plain_types() {
        let registry = LanguageRegistry::builtin();
        let rust = registry
            .descriptor_for_path(Path::new("src/main.rs"))
            .expect("Rust 映射");
        assert_eq!(rust.id, "rust");
        assert_eq!(rust.syntax_language.as_deref(), Some("rust"));
        assert_eq!(
            rust.server.as_ref().map(|s| s.command.as_str()),
            Some("rust-analyzer")
        );

        let c = registry
            .descriptor_for_path(Path::new("src/a.c"))
            .expect("C 映射");
        assert_eq!(c.id, "c");
        assert_eq!(
            c.server.as_ref().map(|s| s.command.as_str()),
            Some("clangd")
        );

        let cpp = registry
            .descriptor_for_path(Path::new("include/geometry.hpp"))
            .expect("C++ 映射");
        assert_eq!(cpp.id, "cpp");
        assert_eq!(cpp.syntax_language.as_deref(), Some("cpp"));
        assert_eq!(
            registry
                .descriptor_for_path(Path::new("include/plain.h"))
                .map(|d| d.id),
            Some("cpp".into())
        );

        let text = registry
            .descriptor_for_path(Path::new("notes.txt"))
            .expect("文本映射");
        assert_eq!(text.id, "text");
        assert!(text.syntax_language.is_none());
        assert!(text.server.is_none());

        assert!(
            registry
                .descriptor_for_path(Path::new("Makefile"))
                .is_none()
        );
    }

    #[test]
    fn registering_the_same_id_replaces_in_place_and_new_type_override_wins() {
        let registry = LanguageRegistry::builtin();
        let count = registry.descriptors().len();
        registry
            .register(
                LanguageDescriptor::new("rust", "Rust (custom)", [FileType::Rust])
                    .with_syntax("rust")
                    .with_server(LanguageServerConfig::new("rust-analyzer-custom").arg("--log")),
            )
            .expect("覆盖 rust");
        assert_eq!(registry.descriptors().len(), count, "同 id 覆盖不增加条目");
        let rust = registry.descriptor("rust").expect("rust");
        assert_eq!(rust.name, "Rust (custom)");
        assert_eq!(
            rust.server.as_ref().map(|s| s.command.as_str()),
            Some("rust-analyzer-custom")
        );

        // 新语言抢一个已有 FileType：后注册者胜出，旧语言仍可按 id 找到。
        registry
            .register(LanguageDescriptor::new(
                "rust-next",
                "Rust Next",
                [FileType::Rust],
            ))
            .expect("新语言");
        assert_eq!(
            registry
                .descriptor_for_file_type(FileType::Rust)
                .map(|d| d.id),
            Some("rust-next".into())
        );
        assert!(registry.descriptor("rust").is_some());
    }

    #[test]
    fn custom_file_type_ids_map_both_directions_with_registry() {
        use crate::file_types::{FileTypeDescriptor, FileTypeRegistry};

        let file_types = FileTypeRegistry::builtin();
        file_types
            .register(
                FileTypeDescriptor::new("zig", "Zig")
                    .with_extension("zig")
                    .with_icon("zig"),
            )
            .expect("注册 zig 文件类型");
        let languages = LanguageRegistry::builtin();
        languages
            .register(
                LanguageDescriptor::new("zig", "Zig", [])
                    .with_file_type_ids(["zig"])
                    .with_syntax("zig"),
            )
            .expect("注册 zig 语言");

        let descriptor = languages
            .descriptor_for_path_with_file_types(Path::new("src/main.zig"), &file_types)
            .expect("按注册表解析 zig");
        assert_eq!(descriptor.id, "zig");
        assert_eq!(
            languages.language_id_for_file_type("zig").as_deref(),
            Some("zig")
        );
        assert_eq!(
            languages.file_type_ids_for_language("zig"),
            vec![FileTypeId::new("zig")]
        );
        assert_eq!(
            languages.file_type_ids_for_language("rust"),
            vec![FileTypeId::new("rust")]
        );
        assert_eq!(
            languages
                .descriptor_for_file_type(FileType::Custom("zig".to_owned()))
                .map(|d| d.id),
            Some("zig".to_owned())
        );
        assert!(
            languages
                .descriptor_for_path_with_file_types(Path::new("README.unknown"), &file_types)
                .is_none()
        );
    }

    #[test]
    fn empty_language_id_is_rejected() {
        let registry = LanguageRegistry::builtin();
        assert!(matches!(
            registry.register(LanguageDescriptor::new("  ", "bad", [FileType::Text])),
            Err(LanguageError::Protocol(_))
        ));
    }

    #[test]
    fn descriptors_keep_server_args_and_env() {
        let registry = LanguageRegistry::from_descriptors([LanguageDescriptor::new(
            "cpp",
            "C++",
            [FileType::Cpp],
        )
        .with_syntax("cpp")
        .with_server(
            LanguageServerConfig::new("clangd")
                .arg("--background-index")
                .env("CLANGD_TEST", "1"),
        )]);
        let descriptor = registry.descriptor("cpp").expect("cpp");
        let server = descriptor.server.expect("server");
        assert_eq!(server.command, "clangd");
        assert_eq!(server.args, ["--background-index"]);
        assert_eq!(server.env, [("CLANGD_TEST".to_string(), "1".to_string())]);
    }
}
