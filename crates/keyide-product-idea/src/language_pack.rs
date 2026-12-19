//! IDEA 内置语言包数据（UIF-7 阶段 3c）：默认文件类型与语言描述符；
//! Tree-sitter 语法/PSI 贡献由产品核心语言模块装配。

use keyide_platform::file_types::FileTypeDescriptor;
use keyide_platform::language::{LanguageDescriptor, LanguageServerConfig};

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
        LanguageDescriptor::new("markdown", "Markdown", [FileType::new("markdown")])
            .with_syntax("markdown"),
        LanguageDescriptor::new("text", "Plain Text", [FileType::new("text")]),
        LanguageDescriptor::new("shell", "Shell", [FileType::new("shell")]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_pack_descriptors_cover_core_languages_and_file_types() {
        let types = file_type_descriptors();
        assert!(
            types
                .iter()
                .any(|descriptor| descriptor.id.as_str() == "rust")
        );
        assert!(
            types
                .iter()
                .any(|descriptor| descriptor.id.as_str() == "cpp")
        );
        let languages = language_descriptors();
        let rust = languages
            .iter()
            .find(|descriptor| descriptor.id == "rust")
            .expect("rust 语言描述");
        assert_eq!(rust.syntax_language.as_deref(), Some("rust"));
        assert_eq!(
            rust.server.as_ref().map(|server| server.command.as_str()),
            Some("rust-analyzer")
        );
        let cpp = languages
            .iter()
            .find(|descriptor| descriptor.id == "cpp")
            .expect("cpp 语言描述");
        assert_eq!(cpp.file_types.len(), 2);
        assert_eq!(
            cpp.server.as_ref().map(|server| server.command.as_str()),
            Some("clangd")
        );
    }
}
