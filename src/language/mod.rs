//! 产品侧语言层适配：语言注册表查询、平台语法快照 → gpui-kit 高亮器、LSP 运行时/提供者。

pub(crate) mod edits;
pub mod highlighter;
pub(crate) mod markdown_psi;
pub mod providers;
pub mod psi;
pub mod router;
pub mod runtime;
pub mod syntax;

use std::path::Path;

use gpui_kit::App;
use keyide_platform::file_types::FileTypeRegistry;
use keyide_platform::language::{
    LanguageClientInfo, LanguageDescriptor, LanguageRegistry, SyntaxEngine, SyntaxError,
    SyntaxSnapshot,
};

/// 当前 Application 的语言注册表；内核未装配时退回内置表（独立测试/面板夹具）。
pub fn registry(cx: &App) -> LanguageRegistry {
    crate::kernel::application(cx)
        .and_then(|application| application.services().get::<LanguageRegistry>())
        .map(|registry| (*registry).clone())
        .unwrap_or_default()
}

pub fn file_types(cx: &App) -> FileTypeRegistry {
    crate::kernel::application(cx)
        .and_then(|application| application.services().get::<FileTypeRegistry>())
        .map(|registry| (*registry).clone())
        .unwrap_or_default()
}

pub fn descriptor_for_path(cx: &App, path: &Path) -> Option<LanguageDescriptor> {
    registry(cx).descriptor_for_path_with_file_types(path, &file_types(cx))
}

/// 产品 LSP 客户端身份：平台 `clientInfo` 由产品注入，不硬编码产品名与平台版本。
pub(crate) fn language_client_info() -> LanguageClientInfo {
    LanguageClientInfo::new("keyide").with_version(env!("CARGO_PKG_VERSION"))
}

/// 大文件/长行保护阈值：超过后跳过 Tree-sitter 后台解析，保留纯文本。
pub const MAX_SYNTAX_FILE_BYTES: usize = 1024 * 1024;
pub const MAX_SYNTAX_LINE_BYTES: usize = 4096;

pub fn within_syntax_budget(text: &str, max_bytes: usize, max_line_bytes: usize) -> bool {
    if text.len() > max_bytes {
        return false;
    }
    !text
        .split('\n')
        .any(|line| line.trim_end_matches('\r').len() > max_line_bytes)
}

pub fn syntax_within_budget(text: &str) -> bool {
    within_syntax_budget(text, MAX_SYNTAX_FILE_BYTES, MAX_SYNTAX_LINE_BYTES)
}

/// 解析文档的初始语法快照；无语法语言返回空快照，解析失败也不阻塞打开文件。
#[allow(dead_code)] // 独立测试/面板夹具辅助；编辑器主路径使用后台解析。
pub fn initial_snapshot(language_id: Option<&str>, text: &str) -> SyntaxSnapshot {
    let Some(language_id) = language_id else {
        return SyntaxSnapshot::empty("");
    };
    match SyntaxEngine::parse(language_id, text) {
        Ok(snapshot) => snapshot,
        Err(SyntaxError::UnsupportedLanguage(_)) => SyntaxSnapshot::empty(language_id),
        Err(err) => {
            crate::debug_log::warn(format!("语法解析暂不可用（{language_id}）: {err}"));
            SyntaxSnapshot::empty(language_id)
        }
    }
}

pub use keyide_platform::language::{
    byte_offset_to_line_column, line_column_to_byte_offset, line_column_to_char_column,
};

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::language::LineColumn;

    #[test]
    fn char_column_conversion_accounts_for_surrogate_pairs() {
        let text = "a😀b\n中文x";
        // 行 0: a(1 UTF-16) 😀(2) b(1)
        assert_eq!(line_column_to_char_column(text, LineColumn::new(0, 1)), 1);
        assert_eq!(line_column_to_char_column(text, LineColumn::new(0, 3)), 2);
        assert_eq!(line_column_to_char_column(text, LineColumn::new(0, 4)), 3);
        assert_eq!(line_column_to_char_column(text, LineColumn::new(1, 2)), 2);
        assert_eq!(line_column_to_char_column(text, LineColumn::new(9, 0)), 0);
    }

    #[test]
    fn line_column_conversion_uses_utf16_units() {
        let text = "fn main() {\n    let 中文 = \"x\";\n}\n";
        let offset = text.find("中文").unwrap();
        let position = byte_offset_to_line_column(text, offset);
        assert_eq!(position, LineColumn::new(1, 8));
        assert_eq!(line_column_to_byte_offset(text, position), offset);

        // 行内 UTF-16 列落在中文字符之后（中文 2 个 UTF-16 码元）。
        let after = LineColumn::new(1, 12);
        let byte = line_column_to_byte_offset(text, after);
        assert_eq!(&text[byte..byte + 1], " ");
        assert_eq!(byte_offset_to_line_column(text, byte), after);
    }

    #[test]
    fn out_of_range_positions_clamp_safely() {
        let text = "a\nb";
        assert_eq!(byte_offset_to_line_column(text, 999), LineColumn::new(1, 1));
        assert_eq!(
            line_column_to_byte_offset(text, LineColumn::new(99, 0)),
            text.len()
        );
        assert_eq!(
            line_column_to_byte_offset(text, LineColumn::new(0, 99)),
            text.find('\n').unwrap()
        );
        assert_eq!(text.len(), 3);
    }

    #[test]
    fn syntax_budget_rejects_large_files_and_long_lines() {
        assert!(within_syntax_budget("fn main() {}\n", 64, 16));
        assert!(!within_syntax_budget(&"a".repeat(65), 64, 1024));
        assert!(!within_syntax_budget("short\n0123456789\n", 64, 8));
        assert!(within_syntax_budget("short\r\nline\r\n", 64, 8));
    }

    #[test]
    fn lsp_client_info_uses_product_name_and_package_version() {
        let info = language_client_info();
        assert_eq!(info.name, "keyide");
        assert_eq!(info.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    }

    #[gpui_kit::test]
    fn product_bootstrap_registers_builtin_language_pack_and_cmake_file_type(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| crate::app::init_with_plugins(cx, &[]));
        cx.update(|cx| {
            let file_types = file_types(cx);
            assert_eq!(
                file_types.classify(Path::new("src/main.rs")).as_str(),
                "rust"
            );
            assert_eq!(
                file_types.classify(Path::new("include/math.hpp")).as_str(),
                "header"
            );
            assert_eq!(
                file_types.classify(Path::new("README.md")).as_str(),
                "markdown"
            );
            assert_eq!(
                file_types.classify(Path::new("CMakeLists.txt")).as_str(),
                "cmake",
                "CMake 插件经 FILE_TYPE_EP 贡献 cmake 文件类型"
            );
            let rust = descriptor_for_path(cx, Path::new("src/main.rs")).expect("Rust 语言");
            assert_eq!(rust.id, "rust");
            assert_eq!(rust.syntax_language.as_deref(), Some("rust"));
            assert_eq!(
                rust.server.as_ref().map(|server| server.command.as_str()),
                Some("rust-analyzer")
            );
            let cpp = descriptor_for_path(cx, Path::new("src/a.cpp")).expect("C++ 语言");
            assert_eq!(cpp.id, "cpp");
            assert_eq!(cpp.syntax_language.as_deref(), Some("cpp"));
            assert_eq!(
                cpp.server.as_ref().map(|server| server.command.as_str()),
                Some("clangd")
            );
            let application = crate::kernel::application(cx).expect("应用").clone();
            assert!(
                application
                    .syntax_registry()
                    .parse("rust", "fn main() {}\n")
                    .is_ok(),
                "产品语言包应把 Tree-sitter 语法注册进 Application SyntaxRegistry"
            );
            assert_eq!(
                crate::debug::default_debug_adapter_config().command,
                "gdb",
                "产品默认调试适配器由产品层提供，不放在平台 DebugAdapterConfig 默认值"
            );
        });
    }

    #[gpui_kit::test]
    fn plugin_file_type_and_language_resolve_from_path(cx: &mut gpui_kit::TestAppContext) {
        use keyide_platform::file_types::{self, FileTypeDescriptor};
        use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

        struct ZigPlugin;
        impl Plugin for ZigPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("zig-support", "Zig Support", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                file_types::contribute(
                    host,
                    FileTypeDescriptor::new("zig", "Zig")
                        .with_extension("zig")
                        .with_file_name("build.zig")
                        .with_icon("zig"),
                );
                host.register_extension(
                    &keyide_platform::language::LANGUAGE_EP,
                    0,
                    LanguageDescriptor::new("zig", "Zig", [])
                        .with_file_type_ids(["zig"])
                        .with_syntax("zig"),
                );
            }
        }

        cx.update(|cx| crate::app::init_with_plugins(cx, &[&ZigPlugin]));
        let descriptor = cx
            .update(|cx| descriptor_for_path(cx, Path::new("src/main.zig")))
            .expect("插件文件类型应解析到 zig 语言");
        assert_eq!(descriptor.id, "zig");
        let registry = cx.update(|cx| file_types(cx));
        assert_eq!(registry.classify(Path::new("build.zig")).as_str(), "zig");
        assert_eq!(
            registry.icon_id(Path::new("src/main.zig")).as_deref(),
            Some("zig")
        );
        let languages = cx.update(|cx| {
            crate::kernel::application(cx)
                .expect("应用")
                .services()
                .get::<LanguageRegistry>()
                .expect("语言注册表")
        });
        assert_eq!(
            languages.language_id_for_file_type("zig").as_deref(),
            Some("zig")
        );
    }
}
