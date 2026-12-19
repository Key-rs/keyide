//! 语言位置换算（F-7/F-9）：UTF-8 字节偏移 ↔ UTF-16 `LineColumn` ↔ 标量列。
//! 中性纯函数，供平台 PSI/LSP、编辑器会话与插件复用。

use crate::language::LineColumn;

/// UTF-8 字节偏移 → 行/UTF-16 列，越界夹到字符边界/文本长度。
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

/// `LineColumn`（UTF-16 单元）→ UTF-8 字节偏移，越界夹到行尾/文本尾。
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

/// UTF-16 列 → Unicode 标量列（给按字符索引的编辑器组件）。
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

/// 大文件 / 长行保护的默认预算。
pub const MAX_SYNTAX_FILE_BYTES: usize = 1024 * 1024;
pub const MAX_SYNTAX_LINE_BYTES: usize = 4096;

/// 文本是否在语法解析预算内（总字节与单行字节上限）。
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_round_trip_utf16_columns_and_clamp_out_of_range() {
        let text = "a😀b\n第二行";
        let after_emoji = "a😀".len();
        let position = byte_offset_to_line_column(text, after_emoji);
        assert_eq!(position, LineColumn::new(0, 3));
        assert_eq!(line_column_to_byte_offset(text, position), after_emoji);
        assert_eq!(
            byte_offset_to_line_column(text, usize::MAX),
            LineColumn::new(1, 3)
        );
        assert_eq!(
            line_column_to_byte_offset(text, LineColumn::new(9, 0)),
            text.len()
        );
        assert_eq!(byte_offset_to_line_column(text, 1), LineColumn::new(0, 1));
    }

    #[test]
    fn char_column_maps_utf16_columns_to_scalar_columns() {
        let text = "a😀b";
        assert_eq!(line_column_to_char_column(text, LineColumn::new(0, 0)), 0);
        assert_eq!(line_column_to_char_column(text, LineColumn::new(0, 1)), 1);
        assert_eq!(line_column_to_char_column(text, LineColumn::new(0, 3)), 2);
        assert_eq!(line_column_to_char_column("", LineColumn::new(3, 1)), 0);
    }
}
