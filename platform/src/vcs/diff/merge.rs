//! 合并冲突解析与解决（INF-P1.4b）：保留工作区换行风格，支持逐个或批量选择冲突侧。

use std::fmt;

use super::parse_merge_conflicts;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MergeResolution {
    /// 保留 `<<<<<<<` 到 `=======` 的当前侧（ours/left）。
    Left,
    /// 保留 `=======` 到 `>>>>>>>` 的远端侧（theirs/right）。
    Right,
    /// 先当前侧后远端侧拼接（both）。
    Both,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeError {
    ConflictIndexOutOfRange { index: usize, count: usize },
    ConflictCountMismatch { expected: usize, actual: usize },
}

impl fmt::Display for MergeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConflictIndexOutOfRange { index, count } => {
                write!(f, "合并冲突索引越界: {index}（共 {count} 个冲突）")
            }
            Self::ConflictCountMismatch { expected, actual } => {
                write!(
                    f,
                    "合并冲突解决数量不匹配: 共 {expected} 个冲突，收到 {actual} 个选择"
                )
            }
        }
    }
}

impl std::error::Error for MergeError {}

/// 解决单个冲突块；未指定的其它冲突块保持标记原样。
pub fn resolve_conflict(
    text: &str,
    conflict_index: usize,
    resolution: MergeResolution,
) -> Result<String, MergeError> {
    let conflicts = parse_merge_conflicts(text);
    let count = conflicts.len();
    let Some(conflict) = conflicts.get(conflict_index) else {
        return Err(MergeError::ConflictIndexOutOfRange {
            index: conflict_index,
            count,
        });
    };
    let lines: Vec<&str> = text.lines().collect();
    let start = conflict.start_line.saturating_sub(1) as usize;
    let end = (conflict.end_line as usize).min(lines.len());
    if start >= lines.len() || start > end {
        return Ok(text.to_string());
    }
    let selected: Vec<String> = match resolution {
        MergeResolution::Left => conflict.ours.clone(),
        MergeResolution::Right => conflict.theirs.clone(),
        MergeResolution::Both => {
            let mut both = conflict.ours.clone();
            both.extend(conflict.theirs.iter().cloned());
            both
        }
    };
    let mut merged: Vec<String> = Vec::with_capacity(lines.len() - (end - start) + selected.len());
    merged.extend(lines[..start].iter().map(|line| (*line).to_string()));
    merged.extend(selected);
    merged.extend(lines[end..].iter().map(|line| (*line).to_string()));
    Ok(join_like(text, &merged))
}

/// 解决全部冲突块；选择数量必须与冲突数量一致。
pub fn resolve_conflicts(
    text: &str,
    resolutions: &[MergeResolution],
) -> Result<String, MergeError> {
    let expected = parse_merge_conflicts(text).len();
    if expected != resolutions.len() {
        return Err(MergeError::ConflictCountMismatch {
            expected,
            actual: resolutions.len(),
        });
    }
    let mut result = text.to_string();
    for (index, resolution) in resolutions.iter().enumerate().rev() {
        result = resolve_conflict(&result, index, *resolution)?;
    }
    Ok(result)
}

fn join_like(original: &str, lines: &[String]) -> String {
    let separator = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let trailing = original.ends_with('\n');
    let mut out = lines.join(separator);
    if trailing && !lines.is_empty() {
        out.push_str(separator);
    }
    out
}
