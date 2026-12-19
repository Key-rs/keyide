//! 产品核心语言包（INF-P2.3 语言中立化）：原平台内置文件类型/语言/语法 grammar 迁到产品层。
//!
//! 平台 `FileTypeRegistry` / `LanguageRegistry` / `SyntaxRegistry` 默认全空；本模块以
//! `PluginId("core")` 经统一贡献流水线（FileType/Language/Syntax sinks）贡献产品默认文件类型、
//! 语言描述与 Tree-sitter 语法包，注册项带 owner 可整体撤回/重装；插件仍可覆盖。

use keyide_platform::Application;
use keyide_platform::contribution::{ContributionBatch, ContributionOwner, ContributionReceipt};
use keyide_platform::file_types::FileTypeDescriptor;
use keyide_platform::language::{LanguageDescriptor, LanguageServerConfig};
use keyide_platform::plugin::PluginId;

pub const LANGUAGE_PACK_PLUGIN: PluginId = PluginId("core");

fn owner() -> ContributionOwner {
    ContributionOwner::new(LANGUAGE_PACK_PLUGIN, "Core")
}

/// 产品内置语言包贡献批次：默认文件类型、语言描述与 Tree-sitter 语法提供者。
pub(crate) fn contribution_batch() -> ContributionBatch {
    ContributionBatch {
        file_types: file_type_descriptors(),
        languages: language_descriptors(),
        syntax: crate::language::syntax::builtin_syntax_contributions(),
        psi: crate::language::psi::builtin_psi_contributions(),
        ..ContributionBatch::new()
    }
}

/// 经统一贡献流水线装配产品内置文件类型/语言/语法（owner `core`，可回滚重装）。
pub(crate) fn install_contributions(
    application: &Application,
) -> Result<ContributionReceipt, String> {
    let receipt = application
        .contribution_pipeline()
        .apply(application, &owner(), &contribution_batch())
        .map_err(|error| error.to_string())?;
    application.register_builtin_plugin_descriptor(keyide_platform::plugin::PluginDescriptor::new(
        LANGUAGE_PACK_PLUGIN.0,
        "Core Language Pack",
        env!("CARGO_PKG_VERSION"),
    ));
    Ok(receipt)
}

/// 独立测试/嵌入装配入口：写入 Application 服务与语法注册表。
pub(crate) fn install_registries(application: &Application) {
    if let Err(error) = install_contributions(application) {
        let _ = application
            .logs()
            .error("language-pack", format!("产品语言包贡献失败: {error}"));
    }
}

pub fn install(application: &Application) {
    install_registries(application);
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

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::file_types::{FILE_TYPE_EP, FileTypeRegistry};
    use keyide_platform::language::{LANGUAGE_EP, LanguageRegistry};
    use std::path::Path;

    #[test]
    fn language_pack_contributions_rollback_clears_registries_and_syntax_and_can_reinstall() {
        let root = std::env::temp_dir().join(format!(
            "keyide-language-pack-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&root);
        let app = Application::new(&root);
        keyide_platform::file_types::declare_extensions(&app).expect("声明文件类型 EP");
        app.extensions().declare(&LANGUAGE_EP).expect("声明语言 EP");

        let receipt = install_contributions(&app).expect("安装语言包贡献");
        let syntax = app.syntax_registry();
        let psi = app.psi_registry();
        let file_types = app
            .services()
            .get::<FileTypeRegistry>()
            .expect("FileTypeRegistry");
        let languages = app
            .services()
            .get::<LanguageRegistry>()
            .expect("LanguageRegistry");
        assert!(syntax.supports("rust"));
        assert!(syntax.supports("c"));
        assert!(syntax.supports("cpp"));
        assert_eq!(syntax.owner_of("rust"), Some(LANGUAGE_PACK_PLUGIN));
        assert!(psi.supports("rust"));
        assert!(psi.supports("c"));
        assert!(psi.supports("cpp"));
        assert_eq!(psi.owner_of("rust"), Some(LANGUAGE_PACK_PLUGIN));
        assert_eq!(
            file_types.classify(Path::new("src/main.rs")).as_str(),
            "rust"
        );
        assert_eq!(file_types.owner_of("rust"), Some(LANGUAGE_PACK_PLUGIN));
        assert!(languages.descriptor("rust").is_some());
        assert_eq!(languages.owner_of("rust"), Some(LANGUAGE_PACK_PLUGIN));
        assert!(
            app.plugin_catalog()
                .descriptors()
                .iter()
                .any(|descriptor| descriptor.id == LANGUAGE_PACK_PLUGIN),
            "语言包应登记为内置插件目录描述符供运行时插件依赖"
        );

        let removed = app.contribution_pipeline().rollback(&app, &receipt);
        assert!(removed > 0, "回执应撤回语言包条目");
        assert!(!syntax.supports("rust"));
        assert!(syntax.language_ids().is_empty());
        assert!(!psi.supports("rust"));
        assert!(psi.language_ids().is_empty());
        assert_eq!(languages.descriptor("rust"), None);
        assert_eq!(file_types.descriptor("rust"), None);
        assert!(app.extensions().items(&FILE_TYPE_EP).is_empty());
        assert!(app.extensions().items(&LANGUAGE_EP).is_empty());

        let reinstall = install_contributions(&app).expect("重装语言包贡献");
        assert!(syntax.supports("rust"));
        assert!(psi.supports("rust"));
        assert_eq!(
            file_types.classify(Path::new("src/main.rs")).as_str(),
            "rust"
        );
        app.contribution_pipeline().rollback(&app, &reinstall);
        assert!(!syntax.supports("rust"));
        assert!(!psi.supports("rust"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn language_pack_psi_provider_serves_project_psi_service_and_index_symbols() {
        let root = std::env::temp_dir().join(format!(
            "keyide-language-pack-psi-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&root);
        let project_root = root.join("project");
        let src = project_root.join("src");
        std::fs::create_dir_all(&src).expect("建 src");
        let file = src.join("main.rs");
        let source = "pub struct Demo { value: i32 }\npub fn demo() -> i32 { 1 }\n";
        std::fs::write(&file, source).expect("写 main.rs");
        let app = Application::new(root.join("config"));
        keyide_platform::file_types::declare_extensions(&app).expect("声明文件类型 EP");
        app.extensions().declare(&LANGUAGE_EP).expect("声明语言 EP");
        let _receipt = install_contributions(&app).expect("安装语言包贡献");
        let project = app.open_folder(&project_root).expect("打开工程");

        let psi = project.psi();
        assert!(psi.supports("rust"));
        let document = psi
            .parse(
                &file,
                "rust",
                1,
                source,
                &keyide_platform::tasks::CancelToken::new(),
            )
            .expect("通过 Project PsiService 解析 Rust");
        assert_eq!(document.file.language_id, "rust");
        assert!(
            document
                .file
                .nodes
                .iter()
                .any(|node| node.kind == "function_item")
        );
        assert!(
            document
                .file
                .symbols
                .iter()
                .any(|symbol| symbol.name == "demo")
        );
        let syntax = document.syntax.as_ref().expect("SyntaxSnapshot 兼容桥");
        assert!(syntax.outline.iter().any(|symbol| symbol.name == "demo"));

        // IndexService 符号索引优先消费 PSI symbols（真实产品消费者接线）。
        assert!(project.index().update_file_text(&file, source));
        let indexed = project.index().symbols_for(&file);
        assert!(
            indexed.iter().any(|symbol| symbol.name == "demo"),
            "PSI 符号应进入索引: {indexed:?}"
        );
        assert!(
            indexed.iter().any(|symbol| symbol.name == "Demo"),
            "PSI 符号应包含结构体: {indexed:?}"
        );
        drop(project);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }
}
