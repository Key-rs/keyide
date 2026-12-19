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
        LanguageDescriptor::new("markdown", "Markdown", [FileType::new("markdown")])
            .with_syntax("markdown"),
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

    #[test]
    fn psi_semantic_definition_references_and_rename_work_without_lsp_for_rust_and_c() {
        use keyide_platform::language::OutlineKind;
        use keyide_platform::tasks::CancelToken;

        let root = std::env::temp_dir().join(format!(
            "keyide-language-pack-psi-semantic-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&root);
        let project_root = root.join("project");
        let src = project_root.join("src");
        std::fs::create_dir_all(&src).expect("建 src");
        let lib = src.join("lib.rs");
        let main = src.join("main.rs");
        let util = src.join("util.c");
        let use_c = src.join("use.c");
        let lib_src = "pub fn helper(x: i32) -> i32 {\n    x + 1\n}\n";
        let main_src = "fn main() {\n    let result = helper(1);\n    let local = result;\n}\n";
        let util_src = "int add(int a, int b) {\n    int sum = a + b;\n    return sum;\n}\n";
        let use_src = "int main(void) {\n    int result = add(1, 2);\n    return result;\n}\n";
        std::fs::write(&lib, lib_src).expect("写 lib.rs");
        std::fs::write(&main, main_src).expect("写 main.rs");
        std::fs::write(&util, util_src).expect("写 util.c");
        std::fs::write(&use_c, use_src).expect("写 use.c");

        let app = Application::new(root.join("config"));
        keyide_platform::file_types::declare_extensions(&app).expect("声明文件类型 EP");
        app.extensions().declare(&LANGUAGE_EP).expect("声明语言 EP");
        let _receipt = install_contributions(&app).expect("安装语言包贡献");
        let project = app.open_folder(&project_root).expect("打开工程");
        let psi = project.psi();
        let cancel = CancelToken::new();
        // 真实消费者：IndexService 增量构建通过 LightStubBuilder 刷新 PSI Stub 索引。
        assert!(project.index().update_file_text(&lib, lib_src));
        assert!(project.index().update_file_text(&main, main_src));
        assert!(project.index().update_file_text(&util, util_src));
        assert!(project.index().update_file_text(&use_c, use_src));
        assert_eq!(psi.stub_index().file_count(), 4);
        assert_eq!(psi.lookup_stubs("helper", "rust").len(), 1);
        assert_eq!(psi.lookup_stubs("add", "c").len(), 1);
        assert_eq!(psi.search_stubs("helper", Some("rust"), 10).len(), 1);

        // Rust：跨文件定义/引用/重命名回退（无 LSP）。
        let helper_in_lib = lib_src.find("helper").expect("lib helper");
        let helper_in_main = main_src.find("helper").expect("main helper");
        let definition = psi
            .definition_at(&main, "rust", main_src, helper_in_main, &cancel)
            .expect("Rust 跨文件定义");
        assert_eq!(definition.targets.len(), 1, "{definition:?}");
        assert_eq!(definition.targets[0].path, lib);
        assert_eq!(
            definition.targets[0].selection_range.slice(lib_src),
            Some("helper")
        );
        assert_eq!(definition.targets[0].kind, OutlineKind::Function);

        let result_def = main_src.find("result").expect("result def");
        let result_ref = main_src.rfind("result").expect("result ref");
        let local_definition = psi
            .definition_at(&main, "rust", main_src, result_ref, &cancel)
            .expect("Rust 局部定义");
        assert_eq!(local_definition.targets.len(), 1);
        assert_eq!(
            local_definition.targets[0].selection_range,
            keyide_platform::language::PsiByteRange::new(result_def, result_def + 6)
        );
        assert_eq!(local_definition.targets[0].kind, OutlineKind::Variable);

        let references = psi
            .references_at(&lib, "rust", lib_src, helper_in_lib, true, &cancel)
            .expect("Rust 跨文件引用");
        assert_eq!(references.len(), 2, "{references:?}");
        assert_eq!(references[0].path, lib);
        assert_eq!(references[1].path, main);
        assert_eq!(references[1].range.slice(main_src), Some("helper"));

        let rename = psi
            .rename_at(
                &main,
                "rust",
                main_src,
                helper_in_main,
                "renamed_helper",
                &cancel,
            )
            .expect("Rust 跨文件重命名")
            .expect("Rust 重命名计划");
        assert_eq!(rename.edits.len(), 2, "{:?}", rename.edits);
        let rust_lib_edit = rename
            .edits
            .iter()
            .find(|edit| edit.path == lib)
            .expect("lib 编辑");
        let rust_main_edit = rename
            .edits
            .iter()
            .find(|edit| edit.path == main)
            .expect("main 编辑");
        assert_eq!(rust_lib_edit.range.slice(lib_src), Some("helper"));
        assert_eq!(rust_main_edit.range.slice(main_src), Some("helper"));
        assert!(
            psi.prepare_rename_at(&main, "rust", main_src, result_ref, &cancel)
                .expect("局部重命名预备")
                .is_some()
        );

        // C：跨文件定义/局部变量解析/引用/重命名回退。
        let add_in_util = util_src.find("add").expect("util add");
        let add_in_use = use_src.find("add").expect("use add");
        let c_definition = psi
            .definition_at(&use_c, "c", use_src, add_in_use, &cancel)
            .expect("C 跨文件定义");
        assert_eq!(c_definition.targets.len(), 1, "{c_definition:?}");
        assert_eq!(c_definition.targets[0].path, util);
        assert_eq!(
            c_definition.targets[0].selection_range.slice(util_src),
            Some("add")
        );
        let c_result_def = use_src.find("result").expect("C result def");
        let c_result_ref = use_src.rfind("result").expect("C result ref");
        let c_local = psi
            .definition_at(&use_c, "c", use_src, c_result_ref, &cancel)
            .expect("C 局部定义");
        assert_eq!(c_local.targets.len(), 1, "{c_local:?}");
        assert_eq!(
            c_local.targets[0].selection_range,
            keyide_platform::language::PsiByteRange::new(c_result_def, c_result_def + 6)
        );
        let c_references = psi
            .references_at(&util, "c", util_src, add_in_util, true, &cancel)
            .expect("C 跨文件引用");
        assert_eq!(c_references.len(), 2, "{c_references:?}");
        let c_rename = psi
            .rename_at(&use_c, "c", use_src, add_in_use, "add_two", &cancel)
            .expect("C 跨文件重命名")
            .expect("C 重命名计划");
        assert_eq!(c_rename.edits.len(), 2, "{:?}", c_rename.edits);
        assert!(
            c_rename
                .edits
                .iter()
                .any(|edit| edit.path == util && edit.range.slice(util_src) == Some("add"))
        );
        assert!(
            c_rename
                .edits
                .iter()
                .any(|edit| edit.path == use_c && edit.range.slice(use_src) == Some("add"))
        );

        drop(project);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn psi_markdown_fenced_code_view_aggregates_highlight_outline_symbols_and_diagnostics() {
        use keyide_platform::language::FoldRange;
        use keyide_platform::tasks::CancelToken;

        let root = std::env::temp_dir().join(format!(
            "keyide-language-pack-psi-markdown-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&root);
        let project_root = root.join("project");
        let docs = project_root.join("docs");
        std::fs::create_dir_all(&docs).expect("建 docs");
        let file = docs.join("demo.md");
        let source = "# Demo Heading\n\nIntro text.\n\n```rust\npub struct Point { x: i32 }\npub fn compute(value: i32) -> i32 {\n    value + 1\n}\n```\n\n```rust\nfn broken( {\n```\n\n```unknown\nignored body\n```\n";
        std::fs::write(&file, source).expect("写 demo.md");

        let app = Application::new(root.join("config"));
        keyide_platform::file_types::declare_extensions(&app).expect("声明文件类型 EP");
        app.extensions().declare(&LANGUAGE_EP).expect("声明语言 EP");
        let _receipt = install_contributions(&app).expect("安装语言包贡献");
        let project = app.open_folder(&project_root).expect("打开工程");
        let psi = project.psi();
        let cancel = CancelToken::new();
        let document = psi
            .parse(&file, "markdown", 1, source, &cancel)
            .expect("解析 Markdown 文件视图");
        let view = &document.view;
        assert_eq!(view.host.language_id, "markdown");
        assert_eq!(
            view.injections.len(),
            2,
            "两个 rust 围栏被注入，未知语言围栏跳过: {:?}",
            view.injections
        );
        let rust_code_start = source.find("pub struct Point").expect("rust block start");
        let rust_code_end = source.find("```\n\n```rust").expect("first rust block end");
        let first = &view.injections[0];
        assert_eq!(first.language_id, "rust");
        assert_eq!(first.kind.as_deref(), Some("markdown.fenced_code"));
        assert_eq!(
            first.host_range,
            keyide_platform::language::PsiByteRange::new(rust_code_start, rust_code_end)
        );
        assert_eq!(
            first.host_range.slice(source),
            Some(
                "pub struct Point { x: i32 }\npub fn compute(value: i32) -> i32 {\n    value + 1\n}\n"
            )
        );
        assert_eq!(
            view.injection_content_at_host_offset(source.find("compute").unwrap())
                .map(|injection| injection.language_id.as_str()),
            Some("rust")
        );
        assert_eq!(
            view.injection_at_host_offset(source.find("```rust").unwrap())
                .map(|injection| injection.language_id.as_str()),
            Some("rust")
        );
        let broken_start = source.rfind("fn broken").expect("broken block");
        let second = &view.injections[1];
        assert!(
            second.host_range.contains_offset(broken_start),
            "第二个代码块应承载语法错误"
        );

        // 聚合语法快照：高亮来自注入 Rust，折叠包含 Markdown 围栏与注入 Rust 折叠，
        // 大纲包含 Markdown 标题与注入 Rust 符号（detail 标记 [rust] 且坐标映射到宿主）。
        let aggregated = document.syntax.as_ref().expect("聚合语法快照");
        assert_eq!(aggregated.language_id, "markdown");
        assert!(aggregated.has_error, "第二个 rust 代码块语法错误应聚合");
        assert!(
            aggregated.highlights.iter().any(|span| {
                span.range.start >= first.host_range.start
                    && span.range.end <= first.host_range.end
                    && !span.capture.is_empty()
            }),
            "注入 Rust 高亮应映射到宿主范围: {:?}",
            aggregated.highlights
        );
        assert!(
            aggregated
                .highlights
                .iter()
                .all(|span| span.range.start < span.range.end && span.range.end <= source.len())
        );
        assert!(
            aggregated
                .folds
                .iter()
                .any(|fold| { fold.start_line == 4 && fold.end_line >= 9 }),
            "Markdown 围栏应产生宿主折叠: {:?}",
            aggregated.folds
        );
        assert_eq!(
            aggregated
                .folds
                .iter()
                .filter(|fold| **fold
                    == FoldRange {
                        start_line: 4,
                        end_line: 9
                    })
                .count(),
            1
        );
        let heading = aggregated
            .outline
            .iter()
            .find(|symbol| symbol.name == "Demo Heading")
            .expect("Markdown 标题大纲");
        assert!(heading.detail.is_none());
        let compute_symbol = aggregated
            .outline
            .iter()
            .find(|symbol| symbol.name == "compute")
            .expect("注入 Rust 函数进入大纲");
        assert_eq!(compute_symbol.detail.as_deref(), Some("[rust]"));
        let compute_host = source.find("compute").expect("compute host offset");
        let expected_start = crate::language::byte_offset_to_line_column(source, compute_host);
        assert_eq!(compute_symbol.selection_range.start, expected_start);
        assert_eq!(
            compute_symbol.selection_range.end,
            crate::language::byte_offset_to_line_column(source, compute_host + "compute".len())
        );
        assert!(
            aggregated
                .outline
                .iter()
                .any(|symbol| symbol.name == "Point" && symbol.detail.as_deref() == Some("[rust]"))
        );

        // 注入诊断映射到宿主坐标，来源统一 keyide.psi。
        let view_diagnostics = crate::language::router::psi_view_diagnostics(view, source);
        assert!(
            view_diagnostics
                .iter()
                .any(|diagnostic| diagnostic.source.as_deref() == Some("keyide.psi")),
            "{view_diagnostics:?}"
        );
        let broken_diag = view_diagnostics
            .iter()
            .find(|diagnostic| {
                diagnostic.message.contains("语法")
                    || diagnostic
                        .code
                        .as_deref()
                        .is_some_and(|code| code.starts_with("psi.syntax"))
            })
            .expect("broken rust block diagnostic");
        let broken_start_pos = crate::language::byte_offset_to_line_column(source, broken_start);
        assert!(
            broken_diag.range.start >= broken_start_pos,
            "注入语法诊断应落在第二个代码块宿主范围: {broken_diag:?}"
        );

        // IndexService / StubIndex 消费注入 stub（符号搜索与来源语言标记）。
        let stubs = psi.lookup_stubs("compute", "markdown");
        assert_eq!(stubs.len(), 1, "Markdown 宿主 stub 应含注入符号");
        assert_eq!(stubs[0].stub.source_language.as_deref(), Some("rust"));
        assert!(
            stubs[0]
                .stub
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("[rust]"))
        );
        assert_eq!(stubs[0].stub.selection_range.slice(source), Some("compute"));
        assert!(project.index().update_file_text(&file, source));
        let matches = project.index().search_symbols("compute", 10);
        let entry = matches
            .iter()
            .find(|entry| entry.path == file && entry.name == "compute")
            .expect("工作区符号搜索应命中 Markdown 内注入 Rust 符号");
        assert_eq!(
            entry.selection_range.start,
            crate::language::byte_offset_to_line_column(source, compute_host)
        );
        assert!(
            entry
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("[rust]"))
        );

        drop(project);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }
}
