//! 行级文本差异模型（INF-P1.4b）：Myers 最短编辑脚本、并排视图行与变更块应用。

use std::ops::Range;

use super::{DiffLine, DiffLineKind};

/// 兜底最大编辑距离；超过后退化为整段删除+插入，避免超长文件同屏全改时内存失控。
const MAX_EDIT_DISTANCE: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffChangeKind {
    Inserted,
    Deleted,
    Modified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffSide {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffChange {
    pub kind: DiffChangeKind,
    /// 左侧起始行（0-based）与长度。
    pub left_start: usize,
    pub left_len: usize,
    /// 右侧起始行（0-based）与长度。
    pub right_start: usize,
    pub right_len: usize,
    /// 统一差异样式的行序列（先删除后新增，不含上下文）。
    pub lines: Vec<DiffLine>,
}

impl DiffChange {
    pub fn left_range(&self) -> Range<usize> {
        self.left_start..self.left_start + self.left_len
    }

    pub fn right_range(&self) -> Range<usize> {
        self.right_start..self.right_start + self.right_len
    }

    pub fn is_empty(&self) -> bool {
        self.left_len == 0 && self.right_len == 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffCell {
    /// 1-based 行号。
    pub line_number: u32,
    pub text: String,
    /// 与对侧配对行相比发生变化的字节区间（仅 Modified 配对行有值）。
    pub changed: Option<Range<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideRowKind {
    Equal,
    Inserted,
    Deleted,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideBySideRow {
    pub kind: SideRowKind,
    pub left: Option<DiffCell>,
    pub right: Option<DiffCell>,
    pub change_index: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextDiffOptions {
    /// 比较时忽略行内空白（空格/制表符）；仍展示原始行内容。
    pub ignore_whitespace: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextDiff {
    left_lines: Vec<String>,
    right_lines: Vec<String>,
    left_trailing_newline: bool,
    right_trailing_newline: bool,
    changes: Vec<DiffChange>,
    rows: Vec<SideBySideRow>,
}

impl TextDiff {
    pub fn compute(left: &str, right: &str) -> Self {
        Self::compute_with_options(left, right, &TextDiffOptions::default())
    }

    pub fn compute_with_options(left: &str, right: &str, options: &TextDiffOptions) -> Self {
        let left_lines: Vec<String> = left.lines().map(str::to_string).collect();
        let right_lines: Vec<String> = right.lines().map(str::to_string).collect();
        let ops = diff_ops(&left_lines, &right_lines, options.ignore_whitespace);
        let mut diff = Self {
            left_trailing_newline: left.ends_with('\n'),
            right_trailing_newline: right.ends_with('\n'),
            left_lines,
            right_lines,
            changes: Vec::new(),
            rows: Vec::new(),
        };
        diff.build(ops);
        diff
    }

    pub fn changes(&self) -> &[DiffChange] {
        &self.changes
    }

    pub fn rows(&self) -> &[SideBySideRow] {
        &self.rows
    }

    pub fn left_lines(&self) -> &[String] {
        &self.left_lines
    }

    pub fn right_lines(&self) -> &[String] {
        &self.right_lines
    }

    pub fn left_text(&self) -> String {
        join_lines(&self.left_lines, self.left_trailing_newline)
    }

    pub fn right_text(&self) -> String {
        join_lines(&self.right_lines, self.right_trailing_newline)
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn change_count(&self) -> usize {
        self.changes.len()
    }

    pub fn left_line_count(&self) -> usize {
        self.left_lines.len()
    }

    pub fn right_line_count(&self) -> usize {
        self.right_lines.len()
    }

    pub fn change_rows(&self, index: usize) -> Option<Range<usize>> {
        self.changes.get(index)?;
        let mut start = None;
        let mut end = None;
        for (row_index, row) in self.rows.iter().enumerate() {
            if row.change_index == Some(index) {
                if start.is_none() {
                    start = Some(row_index);
                }
                end = Some(row_index + 1);
            }
        }
        start.zip(end).map(|(start, end)| start..end)
    }

    /// 将指定变更从 `source` 侧复制到 `target` 侧，返回新的目标侧文本。
    pub fn apply_change(&self, index: usize, source: DiffSide, target: DiffSide) -> Option<String> {
        if source == target {
            return None;
        }
        let change = self.changes.get(index)?;
        let (source_lines, source_start, source_len, source_trailing) = match source {
            DiffSide::Left => (
                &self.left_lines,
                change.left_start,
                change.left_len,
                self.left_trailing_newline,
            ),
            DiffSide::Right => (
                &self.right_lines,
                change.right_start,
                change.right_len,
                self.right_trailing_newline,
            ),
        };
        let source_end = source_start + source_len;
        let source_block = source_lines
            .get(source_start..source_end)
            .unwrap_or_default();

        let (mut target_lines, target_start, target_len, target_trailing) = match target {
            DiffSide::Left => (
                self.left_lines.clone(),
                change.left_start,
                change.left_len,
                self.left_trailing_newline,
            ),
            DiffSide::Right => (
                self.right_lines.clone(),
                change.right_start,
                change.right_len,
                self.right_trailing_newline,
            ),
        };
        let target_was_empty = target_lines.is_empty();
        let target_end = target_start + target_len;
        if target_end > target_lines.len() {
            return None;
        }
        target_lines.splice(target_start..target_end, source_block.iter().cloned());
        let trailing = if target_was_empty {
            source_trailing
        } else {
            target_trailing
        };
        Some(join_lines(&target_lines, trailing))
    }

    /// 接受左侧变更（把左侧块复制到右侧）。本地更改视图中即“还原”。
    pub fn apply_change_to_right(&self, index: usize) -> Option<String> {
        self.apply_change(index, DiffSide::Left, DiffSide::Right)
    }

    /// 接受右侧变更（把右侧块复制到左侧）。
    pub fn apply_change_to_left(&self, index: usize) -> Option<String> {
        self.apply_change(index, DiffSide::Right, DiffSide::Left)
    }

    fn build(&mut self, ops: Vec<EditOp>) {
        let mut left_index = 0usize;
        let mut right_index = 0usize;
        let mut op_index = 0usize;
        while op_index < ops.len() {
            match ops[op_index] {
                EditOp::Equal => {
                    let left_line = &self.left_lines[left_index];
                    let right_line = &self.right_lines[right_index];
                    self.rows.push(SideBySideRow {
                        kind: SideRowKind::Equal,
                        left: Some(DiffCell {
                            line_number: line_number(left_index),
                            text: left_line.clone(),
                            changed: None,
                        }),
                        right: Some(DiffCell {
                            line_number: line_number(right_index),
                            text: right_line.clone(),
                            changed: None,
                        }),
                        change_index: None,
                    });
                    left_index += 1;
                    right_index += 1;
                    op_index += 1;
                }
                EditOp::Delete | EditOp::Insert => {
                    let change_left_start = left_index;
                    let change_right_start = right_index;
                    let mut deleted = Vec::new();
                    let mut inserted = Vec::new();
                    while op_index < ops.len() && ops[op_index] != EditOp::Equal {
                        match ops[op_index] {
                            EditOp::Delete => {
                                deleted.push(self.left_lines[left_index].clone());
                                left_index += 1;
                            }
                            EditOp::Insert => {
                                inserted.push(self.right_lines[right_index].clone());
                                right_index += 1;
                            }
                            EditOp::Equal => unreachable!(),
                        }
                        op_index += 1;
                    }
                    let kind = match (deleted.is_empty(), inserted.is_empty()) {
                        (false, true) => DiffChangeKind::Deleted,
                        (true, false) => DiffChangeKind::Inserted,
                        _ => DiffChangeKind::Modified,
                    };
                    let mut lines = Vec::with_capacity(deleted.len() + inserted.len());
                    for text in &deleted {
                        lines.push(DiffLine {
                            kind: DiffLineKind::Removed,
                            text: text.clone(),
                        });
                    }
                    for text in &inserted {
                        lines.push(DiffLine {
                            kind: DiffLineKind::Added,
                            text: text.clone(),
                        });
                    }
                    let change_index = self.changes.len();
                    let row_count = deleted.len().max(inserted.len());
                    for pair_index in 0..row_count {
                        let left_text = deleted.get(pair_index);
                        let right_text = inserted.get(pair_index);
                        match (left_text, right_text) {
                            (Some(left_text), Some(right_text)) => {
                                let (left_changed, right_changed) =
                                    inline_changed_ranges(left_text, right_text);
                                self.rows.push(SideBySideRow {
                                    kind: SideRowKind::Modified,
                                    left: Some(DiffCell {
                                        line_number: line_number(change_left_start + pair_index),
                                        text: left_text.clone(),
                                        changed: left_changed,
                                    }),
                                    right: Some(DiffCell {
                                        line_number: line_number(change_right_start + pair_index),
                                        text: right_text.clone(),
                                        changed: right_changed,
                                    }),
                                    change_index: Some(change_index),
                                });
                            }
                            (Some(left_text), None) => {
                                self.rows.push(SideBySideRow {
                                    kind: SideRowKind::Deleted,
                                    left: Some(DiffCell {
                                        line_number: line_number(change_left_start + pair_index),
                                        text: left_text.clone(),
                                        changed: None,
                                    }),
                                    right: None,
                                    change_index: Some(change_index),
                                });
                            }
                            (None, Some(right_text)) => {
                                self.rows.push(SideBySideRow {
                                    kind: SideRowKind::Inserted,
                                    left: None,
                                    right: Some(DiffCell {
                                        line_number: line_number(change_right_start + pair_index),
                                        text: right_text.clone(),
                                        changed: None,
                                    }),
                                    change_index: Some(change_index),
                                });
                            }
                            (None, None) => {}
                        }
                    }
                    self.changes.push(DiffChange {
                        kind,
                        left_start: change_left_start,
                        left_len: deleted.len(),
                        right_start: change_right_start,
                        right_len: inserted.len(),
                        lines,
                    });
                }
            }
        }
    }
}

fn line_number(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

fn join_lines(lines: &[String], trailing_newline: bool) -> String {
    let mut text = lines.join("\n");
    if trailing_newline && !lines.is_empty() {
        text.push('\n');
    }
    text
}

fn inline_changed_ranges(left: &str, right: &str) -> (Option<Range<usize>>, Option<Range<usize>>) {
    if left == right {
        return (None, None);
    }
    let left_chars: Vec<(usize, char)> = left.char_indices().collect();
    let right_chars: Vec<(usize, char)> = right.char_indices().collect();
    let mut prefix = 0usize;
    while prefix < left_chars.len()
        && prefix < right_chars.len()
        && left_chars[prefix].1 == right_chars[prefix].1
    {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < left_chars.len() - prefix
        && suffix < right_chars.len() - prefix
        && left_chars[left_chars.len() - 1 - suffix].1
            == right_chars[right_chars.len() - 1 - suffix].1
    {
        suffix += 1;
    }
    let left_start = byte_offset(&left_chars, prefix, left.len());
    let left_end = byte_offset(&left_chars, left_chars.len() - suffix, left.len());
    let right_start = byte_offset(&right_chars, prefix, right.len());
    let right_end = byte_offset(&right_chars, right_chars.len() - suffix, right.len());
    (Some(left_start..left_end), Some(right_start..right_end))
}

fn byte_offset(chars: &[(usize, char)], char_index: usize, len: usize) -> usize {
    chars
        .get(char_index)
        .map(|(offset, _)| *offset)
        .unwrap_or(len)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditOp {
    Equal,
    Delete,
    Insert,
}

fn diff_ops(old: &[String], new: &[String], ignore_whitespace: bool) -> Vec<EditOp> {
    let n = old.len();
    let m = new.len();
    if n == 0 {
        return vec![EditOp::Insert; m];
    }
    if m == 0 {
        return vec![EditOp::Delete; n];
    }
    let equals = |left: &str, right: &str| -> bool {
        if ignore_whitespace {
            strip_whitespace(left) == strip_whitespace(right)
        } else {
            left == right
        }
    };
    let max_distance = (n + m).min(MAX_EDIT_DISTANCE);
    let mut rows: Vec<Vec<isize>> = Vec::new();
    let mut found_at = None;
    // d = 0
    let mut x = 0isize;
    let mut y = 0isize;
    while (x as usize) < n && (y as usize) < m && equals(&old[x as usize], &new[y as usize]) {
        x += 1;
        y += 1;
    }
    rows.push(vec![x]);
    if x as usize >= n && y as usize >= m {
        found_at = Some(0usize);
    }
    if found_at.is_none() {
        'outer: for d in 1..=max_distance {
            let prev = &rows[d - 1];
            let mut row = vec![0isize; d + 1];
            for i in 0..=d {
                let k = -(d as isize) + 2 * (i as isize);
                let down = if i == 0 {
                    None
                } else {
                    prev[i - 1].checked_add(1)
                };
                let right = if i == d { None } else { Some(prev[i]) };
                let mut x = match (down, right) {
                    (Some(down), Some(right)) => {
                        if down < right {
                            right
                        } else {
                            down
                        }
                    }
                    (Some(down), None) => down,
                    (None, Some(right)) => right,
                    (None, None) => 0,
                };
                let mut y = x - k;
                while (x as usize) < n
                    && (y as usize) < m
                    && x >= 0
                    && y >= 0
                    && equals(&old[x as usize], &new[y as usize])
                {
                    x += 1;
                    y += 1;
                }
                row[i] = x;
                if x as usize >= n && y as usize >= m {
                    rows.push(row);
                    found_at = Some(d);
                    break 'outer;
                }
            }
            rows.push(row);
        }
    }
    let Some(found_d) = found_at else {
        let mut ops = vec![EditOp::Delete; n];
        ops.extend(std::iter::repeat_n(EditOp::Insert, m));
        return ops;
    };

    let mut x = n as isize;
    let mut y = m as isize;
    let mut rev = Vec::new();
    for d in (1..=found_d).rev() {
        let prev = &rows[d - 1];
        let k = x - y;
        let di = d as isize;
        let choose_down = if k == -di {
            false
        } else if k == di {
            true
        } else {
            let down_idx = ((k - 1 + (d as isize - 1)) / 2) as usize;
            let right_idx = ((k + 1 + (d as isize - 1)) / 2) as usize;
            let down = prev[down_idx] + 1;
            let right = prev[right_idx];
            down >= right
        };
        let prev_k = if choose_down { k - 1 } else { k + 1 };
        let prev_idx = ((prev_k + (d as isize - 1)) / 2) as usize;
        let prev_x = prev[prev_idx];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            rev.push(EditOp::Equal);
            x -= 1;
            y -= 1;
        }
        if choose_down {
            rev.push(EditOp::Delete);
        } else {
            rev.push(EditOp::Insert);
        }
        x = prev_x;
        y = prev_y;
    }
    while x > 0 && y > 0 {
        rev.push(EditOp::Equal);
        x -= 1;
        y -= 1;
    }
    rev.reverse();
    rev
}

fn strip_whitespace(line: &str) -> String {
    line.chars().filter(|ch| !ch.is_whitespace()).collect()
}
