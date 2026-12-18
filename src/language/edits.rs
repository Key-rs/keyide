//! 多文件 `WorkspaceEdit` 的纯文本应用：UTF-16 `LineColumn` 范围 → UTF-8 字节区间，
//! 校验后从后向前替换并映射光标偏移。

use std::ops::Range;

use keyide_platform::language::{LineColumn, TextEdit};

struct ResolvedEdit {
    range: Range<usize>,
    new_text: String,
}

/// 把一组 `TextEdit` 应用到文本；范围不可重叠，`caret`（UTF-8 字节偏移）随编辑映射。
/// 失败时返回错误文案，不产生半成品结果。
pub(crate) fn apply_text_edits(
    text: &str,
    edits: &[TextEdit],
    caret: Option<usize>,
) -> Result<(String, Option<usize>), String> {
    let mut resolved = Vec::with_capacity(edits.len());
    for edit in edits {
        let start = position_to_offset(text, edit.range.start)?;
        let end = position_to_offset(text, edit.range.end)?;
        if start > end {
            return Err(format!(
                "编辑范围起点晚于终点：{}:{} → {}:{}",
                edit.range.start.line,
                edit.range.start.character,
                edit.range.end.line,
                edit.range.end.character
            ));
        }
        resolved.push(ResolvedEdit {
            range: start..end,
            new_text: edit.new_text.clone(),
        });
    }
    resolved.sort_by_key(|edit| (edit.range.start, edit.range.end));
    for pair in resolved.windows(2) {
        if pair[0].range.end > pair[1].range.start {
            return Err("文本编辑范围重叠".to_string());
        }
    }

    let new_caret = caret.map(|original| map_caret(original, &resolved));
    let mut result = text.to_string();
    for edit in resolved.into_iter().rev() {
        result.replace_range(edit.range, &edit.new_text);
    }
    Ok((result, new_caret))
}

fn map_caret(original: usize, edits: &[ResolvedEdit]) -> usize {
    let mut delta: isize = 0;
    for edit in edits {
        let start = edit.range.start;
        let end = edit.range.end;
        if end <= original {
            delta += edit.new_text.len() as isize - (end - start) as isize;
        } else if start < original && original < end {
            return (start as isize + delta + edit.new_text.len() as isize).max(0) as usize;
        } else {
            break;
        }
    }
    (original as isize + delta).max(0) as usize
}

fn position_to_offset(text: &str, position: LineColumn) -> Result<usize, String> {
    let mut line_start = 0usize;
    let mut line_index = 0u32;
    for segment in text.split_inclusive('\n') {
        if line_index == position.line {
            let line = segment.strip_suffix('\n').unwrap_or(segment);
            let line = line.strip_suffix('\r').unwrap_or(line);
            return offset_in_line(line_start, line, position);
        }
        line_start += segment.len();
        line_index += 1;
    }
    if line_index == position.line {
        if position.character == 0 {
            return Ok(line_start);
        }
        return Err(format!(
            "位置列越界：{}:{}",
            position.line, position.character
        ));
    }
    Err(format!("位置行越界：{}", position.line))
}

fn offset_in_line(line_start: usize, line: &str, position: LineColumn) -> Result<usize, String> {
    let mut utf16 = 0u32;
    for (byte_index, ch) in line.char_indices() {
        if utf16 == position.character {
            return Ok(line_start + byte_index);
        }
        utf16 += ch.len_utf16() as u32;
        if utf16 > position.character {
            return Err(format!(
                "位置列落在 UTF-16 代理对中间：{}:{}",
                position.line, position.character
            ));
        }
    }
    if utf16 == position.character {
        Ok(line_start + line.len())
    } else {
        Err(format!(
            "位置列越界：{}:{}",
            position.line, position.character
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::language::TextRange;

    fn edit(start: (u32, u32), end: (u32, u32), text: &str) -> TextEdit {
        TextEdit {
            range: TextRange::new(
                LineColumn::new(start.0, start.1),
                LineColumn::new(end.0, end.1),
            ),
            new_text: text.to_string(),
        }
    }

    #[test]
    fn applies_multiple_edits_from_back_to_front_with_utf16_columns() {
        let text = "fn main() {\n    let 中文 = 1;\n    中文 += 1;\n}\n";
        // 行 1/2 的「中文」各占 2 个 UTF-16 码元：列 8..10（缩进 4 + "let " 4）。
        let edits = vec![
            edit((1, 8), (1, 10), "renamed"),
            edit((2, 4), (2, 6), "renamed"),
        ];
        let caret = text.find("中文").map(|offset| offset + 3);
        let (updated, new_caret) = apply_text_edits(text, &edits, caret).expect("应用编辑");
        assert_eq!(
            updated,
            "fn main() {\n    let renamed = 1;\n    renamed += 1;\n}\n"
        );
        assert_eq!(&updated[new_caret.expect("光标")..new_caret.unwrap()], "");
        assert!(updated[..new_caret.unwrap()].ends_with("renamed"));
    }

    #[test]
    fn surrogate_pairs_keep_utf16_offsets_exact() {
        let text = "let a😀b = 1;\n";
        // 行内 UTF-16 列：0..4 "let "，4 是 a，5..7 是 emoji（代理对），7..8 是 b。
        let edits = vec![edit((0, 7), (0, 8), "β")];
        let (updated, _) = apply_text_edits(text, &edits, None).expect("emoji 后替换");
        assert_eq!(updated, "let a😀β = 1;\n");
        assert!(position_to_offset(text, LineColumn::new(0, 6)).is_err());
    }

    #[test]
    fn overlapping_or_out_of_range_edits_fail_without_touching_text() {
        let text = "abcdef\n";
        let overlapping = vec![edit((0, 1), (0, 4), "x"), edit((0, 3), (0, 5), "y")];
        assert!(apply_text_edits(text, &overlapping, None).is_err());

        let out_of_range = vec![edit((0, 2), (0, 99), "x")];
        assert!(apply_text_edits(text, &out_of_range, None).is_err());
        let bad_line = vec![edit((3, 0), (3, 1), "x")];
        assert!(apply_text_edits(text, &bad_line, None).is_err());
    }

    #[test]
    fn caret_after_edits_shifts_by_inserted_length_and_handles_trailing_line() {
        let text = "alpha beta\n";
        let edits = vec![edit((0, 0), (0, 5), "one")];
        let (updated, caret) = apply_text_edits(text, &edits, Some(text.len())).expect("应用编辑");
        assert_eq!(updated, "one beta\n");
        assert_eq!(caret, Some(updated.len()));

        let insertion = vec![edit((1, 0), (1, 0), "tail")];
        let (updated, caret) = apply_text_edits("a\n", &insertion, Some(2)).expect("文末空行插入");
        assert_eq!(updated, "a\ntail");
        assert_eq!(caret, Some(6));
    }
}
