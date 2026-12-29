//! 多文件 `WorkspaceEdit` 的纯文本应用：UTF-16 `LineColumn` 范围 → UTF-8 字节区间，
//! 按范围顺序校验并一次性组装文本，同时映射光标偏移。

use std::ops::Range;

use crate::language::{LineColumn, TextEdit};

struct ResolvedEdit<'a> {
    range: Range<usize>,
    new_text: &'a str,
}

fn order(position: LineColumn) -> (u32, u32) {
    (position.line, position.character)
}

/// 把一组 `TextEdit` 应用到文本；范围不可重叠，`caret`（UTF-8 字节偏移）随编辑映射。
/// 失败时返回错误文案，不产生半成品结果。
pub fn apply_text_edits(
    text: &str,
    edits: &[TextEdit],
    caret: Option<usize>,
) -> Result<(String, Option<usize>), String> {
    let mut sorted: Vec<_> = edits.iter().collect();
    sorted.sort_by_key(|edit| (order(edit.range.start), order(edit.range.end)));
    let mut cursor = TextCursor::default();
    let mut resolved = Vec::with_capacity(edits.len());
    let mut bytes = text.len();
    for edit in sorted {
        let range = edit.range;
        if order(range.start) > order(range.end) {
            return Err(format!(
                "编辑范围起点晚于终点：{}:{} → {}:{}",
                range.start.line, range.start.character, range.end.line, range.end.character
            ));
        }
        if order(range.start) < order(cursor.position) {
            return Err("文本编辑范围重叠".to_string());
        }
        let start = cursor.offset(text, range.start)?;
        let end = cursor.offset(text, range.end)?;
        bytes = (bytes - (end - start))
            .checked_add(edit.new_text.len())
            .ok_or("编辑结果过大")?;
        resolved.push(ResolvedEdit {
            range: start..end,
            new_text: &edit.new_text,
        });
    }

    let new_caret = caret.map(|original| map_caret(original, &resolved));
    let mut result = String::with_capacity(bytes);
    let mut start = 0;
    for edit in resolved {
        result.push_str(&text[start..edit.range.start]);
        result.push_str(edit.new_text);
        start = edit.range.end;
    }
    result.push_str(&text[start..]);
    Ok((result, new_caret))
}

fn map_caret(original: usize, edits: &[ResolvedEdit<'_>]) -> usize {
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

#[derive(Default)]
struct TextCursor {
    position: LineColumn,
    bytes: usize,
}

impl TextCursor {
    // Non-overlapping edits arrive in range order. No per-edit rescan or line table.
    fn offset(&mut self, text: &str, target: LineColumn) -> Result<usize, String> {
        while self.position.line < target.line {
            let remaining = &text[self.bytes..];
            let end = remaining
                .find(['\r', '\n'])
                .ok_or_else(|| format!("位置行越界：{}:{}", target.line, target.character))?;
            let crlf = remaining.as_bytes()[end] == b'\r'
                && remaining.as_bytes().get(end + 1) == Some(&b'\n');
            self.bytes += end + 1 + usize::from(crlf);
            self.position = LineColumn::new(self.position.line + 1, 0);
        }
        for ch in text[self.bytes..].chars() {
            if self.position.character == target.character {
                break;
            }
            if ch == '\r' || ch == '\n' {
                break;
            }
            self.position.character += ch.len_utf16() as u32;
            self.bytes += ch.len_utf8();
            if self.position.character > target.character {
                return Err(format!(
                    "位置列落在 UTF-16 代理对中间：{}:{}",
                    target.line, target.character
                ));
            }
        }
        if self.position.character != target.character {
            return Err(format!("位置列越界：{}:{}", target.line, target.character));
        }
        Ok(self.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::TextRange;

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
        assert!(apply_text_edits(text, &[edit((0, 6), (0, 7), "x")], None).is_err());
    }

    #[test]
    fn ranges_follow_mixed_newlines_and_preserve_order_of_equal_insertions() {
        let text = "aa\rb😀\r\ncc";
        let edits = [
            edit((2, 0), (2, 0), "A"),
            edit((1, 1), (1, 3), "x"),
            edit((2, 0), (2, 0), "B"),
        ];
        assert_eq!(
            apply_text_edits(text, &edits, None).unwrap().0,
            "aa\rbx\r\nABcc"
        );
        assert!(apply_text_edits(text, &[edit((3, 0), (3, 0), "x")], None).is_err());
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
