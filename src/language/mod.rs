//! 产品侧语言层适配：语言注册表查询、平台语法快照 → gpui-kit 高亮器、LSP 运行时/提供者。

pub(crate) mod edits;
pub mod highlighter;
pub mod providers;
pub mod runtime;

use std::path::Path;

use gpui_kit::App;
use keyide_platform::file_types::FileTypeRegistry;
use keyide_platform::language::{
    LanguageDescriptor, LanguageRegistry, LineColumn, SyntaxEngine, SyntaxError, SyntaxSnapshot,
};

/// 当前 Application 的语言注册表；内核未装配时退回内置表（独立测试/面板夹具）。
pub fn registry(cx: &App) -> LanguageRegistry {
    crate::kernel::application(cx)
        .and_then(|application| application.services().get::<LanguageRegistry>())
        .map(|registry| (*registry).clone())
        .unwrap_or_else(LanguageRegistry::builtin)
}

pub fn file_types(cx: &App) -> FileTypeRegistry {
    crate::kernel::application(cx)
        .and_then(|application| application.services().get::<FileTypeRegistry>())
        .map(|registry| (*registry).clone())
        .unwrap_or_else(FileTypeRegistry::builtin)
}

pub fn descriptor_for_path(cx: &App, path: &Path) -> Option<LanguageDescriptor> {
    registry(cx).descriptor_for_path_with_file_types(path, &file_types(cx))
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

/// UTF-8 字节偏移 → 零基 `LineColumn`（UTF-16 码元列，供 LSP/平台位置）。
pub fn byte_offset_to_line_column(text: &str, offset: usize) -> LineColumn {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let character = text[line_start..offset]
        .chars()
        .map(|ch| ch.len_utf16() as u32)
        .sum();
    LineColumn::new(line, character)
}

/// 零基 `LineColumn`（UTF-16 码元列）→ UTF-8 字节偏移；越界夹到行尾/文本尾。
pub fn line_column_to_byte_offset(text: &str, position: LineColumn) -> usize {
    let mut line_start = 0usize;
    for (line_index, line) in text.split_inclusive('\n').enumerate() {
        if line_index == position.line as usize {
            let content = line.strip_suffix('\n').unwrap_or(line);
            let mut utf16 = 0u32;
            for (byte_index, ch) in content.char_indices() {
                if utf16 >= position.character {
                    return line_start + byte_index;
                }
                utf16 += ch.len_utf16() as u32;
            }
            return line_start + content.len();
        }
        line_start += line.len();
    }
    text.len()
}

/// 把 UTF-16 码元列换算成 gpui 诊断用的 Unicode 标量列（gpui `RopeExt::position_to_offset` 口径）。
pub fn line_column_to_char_column(text: &str, position: LineColumn) -> u32 {
    let Some(line) = text.split('\n').nth(position.line as usize) else {
        return 0;
    };
    let mut utf16 = 0u32;
    let mut chars = 0u32;
    for ch in line.chars() {
        if utf16 >= position.character {
            break;
        }
        utf16 += ch.len_utf16() as u32;
        chars += 1;
    }
    chars
}

#[cfg(test)]
mod tests {
    use super::*;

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
