//! 产品核心语言包（INF-P2.3 语言中立化）：原平台内置文件类型/语言/语法 grammar 迁到产品层。
//!
//! 平台 `FileTypeRegistry` / `LanguageRegistry` / `SyntaxEngine` 默认全空；本模块以
//! `PluginId("core")` 贡献产品默认文件类型、语言描述与 Tree-sitter 语法包，插件仍可覆盖。

use keyide_platform::Application;
use keyide_platform::file_types::{self, FileTypeDescriptor};
use keyide_platform::language::{LANGUAGE_EP, LanguageDescriptor, LanguageServerConfig};
use keyide_platform::plugin::PluginId;

pub const LANGUAGE_PACK_PLUGIN: PluginId = PluginId("core");

/// 直接把默认文件类型/语言注册进 Application 服务与语法引擎（独立测试/嵌入装配）。
pub(crate) fn install_registries(application: &Application) {
    if let Some(registry) = application
        .services()
        .get::<keyide_platform::file_types::FileTypeRegistry>()
    {
        for descriptor in file_type_descriptors() {
            if let Err(error) = registry.register(descriptor) {
                crate::debug_log::error(format!("产品文件类型注册失败: {error}"));
            }
        }
    }
    if let Some(registry) = application
        .services()
        .get::<keyide_platform::language::LanguageRegistry>()
    {
        for descriptor in language_descriptors() {
            if let Err(error) = registry.register(descriptor) {
                crate::debug_log::error(format!("产品语言注册失败: {error}"));
            }
        }
    }
    crate::language::syntax::install_builtin_grammars();
}

pub fn install(application: &Application) {
    install_registries(application);
    for descriptor in file_type_descriptors() {
        let order = descriptor.priority;
        if let Err(error) = application.extensions().register(
            &file_types::FILE_TYPE_EP,
            LANGUAGE_PACK_PLUGIN,
            order,
            descriptor,
        ) {
            crate::debug_log::error(format!("产品文件类型贡献失败: {error}"));
        }
    }
    for descriptor in language_descriptors() {
        if let Err(error) =
            application
                .extensions()
                .register(&LANGUAGE_EP, LANGUAGE_PACK_PLUGIN, 0, descriptor)
        {
            crate::debug_log::error(format!("产品语言描述贡献失败: {error}"));
        }
    }
}

pub fn file_type_descriptors() -> Vec<FileTypeDescriptor> {
    vec![
        FileTypeDescriptor::new("rust", "Rust")
            .with_extension("rs")
            .with_icon("rust"),
        FileTypeDescriptor::new("c", "C")
            .with_extension("c")
            .with_icon("c"),
        FileTypeDescriptor::new("cpp", "C++")
            .with_extensions(["cpp", "cc", "cxx"])
            .with_icon("cpp"),
        FileTypeDescriptor::new("header", "C/C++ Header")
            .with_extensions(["h", "hpp", "hh", "hxx"])
            .with_icon("header"),
        FileTypeDescriptor::new("text", "Text")
            .with_extension("txt")
            .with_icon("text"),
        FileTypeDescriptor::new("json", "JSON")
            .with_extension("json")
            .with_icon("json"),
        FileTypeDescriptor::new("markdown", "Markdown")
            .with_extensions(["md", "markdown"])
            .with_icon("markdown"),
        FileTypeDescriptor::new("toml", "TOML")
            .with_extension("toml")
            .with_icon("toml"),
        FileTypeDescriptor::new("yaml", "YAML")
            .with_extensions(["yaml", "yml"])
            .with_icon("yaml"),
        FileTypeDescriptor::new("xml", "XML")
            .with_extension("xml")
            .with_icon("xml"),
        FileTypeDescriptor::new("shell", "Shell")
            .with_extensions(["sh", "bash", "zsh", "ps1"])
            .with_icon("shell"),
        FileTypeDescriptor::new("unknown", "Unknown").with_icon("unknown"),
    ]
}

pub fn language_descriptors() -> Vec<LanguageDescriptor> {
    use keyide_platform::vfs::FileType;
    vec![
        LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_syntax("rust")
            .with_server(LanguageServerConfig::new("rust-analyzer")),
        LanguageDescriptor::new("c", "C", [FileType::new("c")])
            .with_syntax("c")
            .with_server(LanguageServerConfig::new("clangd")),
        LanguageDescriptor::new(
            "cpp",
            "C++",
            [FileType::new("cpp"), FileType::new("header")],
        )
        .with_syntax("cpp")
        .with_server(LanguageServerConfig::new("clangd")),
        LanguageDescriptor::new("json", "JSON", [FileType::new("json")]),
        LanguageDescriptor::new("toml", "TOML", [FileType::new("toml")]),
        LanguageDescriptor::new("markdown", "Markdown", [FileType::new("markdown")]),
        LanguageDescriptor::new("text", "Plain Text", [FileType::new("text")]),
        LanguageDescriptor::new("shell", "Shell", [FileType::new("shell")]),
    ]
}
