//! 统一差异/合并模型与服务（P5 → INF-P1.4b）：解析 `git diff` 的 unified diff
//! 与合并冲突标记，提供行级并排差异、变更应用、冲突解决与可插拔内容来源。
//!
//! 只做平台层模型/服务，不认识 Git 进程或 UI；Diff 面板、Merge 流程与 VCS 测试共用。

pub mod external;
mod merge;
mod service;
mod text;
mod vcs;
mod workspace;

#[cfg(test)]
mod tests;

pub use merge::{MergeError, MergeResolution, resolve_conflict, resolve_conflicts};
pub use service::{
    DIFF_CONTENT_SOURCE_EP, DiffContent, DiffContentRequest, DiffContentSource,
    DiffContentSourceContribution, DiffError, DiffRequest, DiffResult, DiffService,
    EMPTY_CONTENT_SOURCE, LOCAL_HISTORY_CONTENT_SOURCE, VCS_REVISION_CONTENT_SOURCE,
    WORKSPACE_CONTENT_SOURCE, content_sources, contribute_content_source, declare_extensions,
};
pub use text::{
    DiffCell, DiffChange, DiffChangeKind, DiffSide, SideBySideRow, SideRowKind, TextDiff,
    TextDiffOptions,
};
pub use vcs::VcsRevisionContentSource;
pub use workspace::{WorkspaceContentSource, read_workspace_file};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub header: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub hunks: Vec<Hunk>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnifiedDiff {
    pub files: Vec<FileDiff>,
}

struct ActiveHunk {
    hunk: Hunk,
    old_remaining: u32,
    new_remaining: u32,
}

impl ActiveHunk {
    fn new(hunk: Hunk) -> Self {
        Self {
            old_remaining: hunk.old_lines,
            new_remaining: hunk.new_lines,
            hunk,
        }
    }

    fn complete(&self) -> bool {
        self.old_remaining == 0 && self.new_remaining == 0
    }

    fn consume(&mut self, raw: &str) {
        if raw.starts_with('\\') {
            return;
        }
        let line = match raw.as_bytes().first() {
            Some(b' ') => {
                self.old_remaining = self.old_remaining.saturating_sub(1);
                self.new_remaining = self.new_remaining.saturating_sub(1);
                DiffLine {
                    kind: DiffLineKind::Context,
                    text: raw[1..].to_string(),
                }
            }
            Some(b'+') => {
                self.new_remaining = self.new_remaining.saturating_sub(1);
                DiffLine {
                    kind: DiffLineKind::Added,
                    text: raw[1..].to_string(),
                }
            }
            Some(b'-') => {
                self.old_remaining = self.old_remaining.saturating_sub(1);
                DiffLine {
                    kind: DiffLineKind::Removed,
                    text: raw[1..].to_string(),
                }
            }
            _ => {
                // 统一差异里空行（被裁剪掉行首空格）或非标准前缀按上下文行容错处理。
                self.old_remaining = self.old_remaining.saturating_sub(1);
                self.new_remaining = self.new_remaining.saturating_sub(1);
                DiffLine {
                    kind: DiffLineKind::Context,
                    text: raw.to_string(),
                }
            }
        };
        self.hunk.lines.push(line);
    }
}

impl UnifiedDiff {
    /// 解析标准统一差异（`---`/`+++` 文件头、`@@` hunk 与行前缀）。
    ///
    /// 平台不识别任何 VCS 专用元数据行（例如某些工具在文件头前输出的额外行会直接忽略），
    /// 路径按 diff 文件头原文保留；行数计数用于判断 hunk 何时结束。
    pub fn parse(text: &str) -> Self {
        let mut diff = Self::default();
        let mut current: Option<FileDiff> = None;
        let mut hunk: Option<ActiveHunk> = None;

        let finish_hunk = |hunk: &mut Option<ActiveHunk>, current: &mut Option<FileDiff>| {
            if let Some(active) = hunk.take()
                && let Some(file) = current.as_mut()
            {
                file.hunks.push(active.hunk);
            }
        };

        for raw in text.lines() {
            if let Some(active) = hunk.as_mut() {
                if !active.complete() {
                    active.consume(raw);
                }
                if active.complete() {
                    finish_hunk(&mut hunk, &mut current);
                }
                continue;
            }

            if let Some(rest) = raw.strip_prefix("--- ") {
                finish_hunk(&mut hunk, &mut current);
                if let Some(file) = current.take() {
                    diff.files.push(file);
                }
                current = Some(FileDiff {
                    old_path: Some(clean_diff_path(rest)),
                    new_path: None,
                    hunks: Vec::new(),
                });
            } else if let Some(rest) = raw.strip_prefix("+++ ") {
                let file = current.get_or_insert_with(|| FileDiff {
                    old_path: None,
                    new_path: None,
                    hunks: Vec::new(),
                });
                file.new_path = Some(clean_diff_path(rest));
            } else if raw.starts_with("@@")
                && let Some(parsed) = parse_hunk_header(raw)
            {
                let file = current.get_or_insert_with(|| FileDiff {
                    old_path: None,
                    new_path: None,
                    hunks: Vec::new(),
                });
                let active = ActiveHunk::new(parsed);
                if active.complete() {
                    file.hunks.push(active.hunk);
                } else {
                    hunk = Some(active);
                }
            }
        }
        finish_hunk(&mut hunk, &mut current);
        if let Some(file) = current.take() {
            diff.files.push(file);
        }
        diff
    }

    pub fn is_empty(&self) -> bool {
        self.files.iter().all(|file| file.hunks.is_empty())
    }

    pub fn line_count(&self) -> usize {
        self.files
            .iter()
            .flat_map(|file| file.hunks.iter())
            .map(|hunk| hunk.lines.len())
            .sum()
    }
}

fn clean_diff_path(raw: &str) -> String {
    raw.split('\t')
        .next()
        .unwrap_or(raw)
        .trim()
        .trim_matches('"')
        .to_string()
}

fn parse_hunk_header(header: &str) -> Option<Hunk> {
    let mut parts = header.split_whitespace();
    let _at = parts.next()?;
    let old = parts.next()?.strip_prefix('-')?;
    let new = parts.next()?.strip_prefix('+')?;
    let (old_start, old_lines) = parse_range(old)?;
    let (new_start, new_lines) = parse_range(new)?;
    Some(Hunk {
        header: header.to_string(),
        old_start,
        old_lines,
        new_start,
        new_lines,
        lines: Vec::new(),
    })
}

fn parse_range(spec: &str) -> Option<(u32, u32)> {
    let range = spec.split(',').next().unwrap_or(spec);
    if let Some((start, count)) = spec.split_once(',') {
        let _ = range;
        Some((start.parse().ok()?, count.parse().ok()?))
    } else {
        Some((spec.parse().ok()?, 1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeConflict {
    pub start_line: u32,
    pub ours_label: String,
    pub ours: Vec<String>,
    pub theirs_label: String,
    pub theirs: Vec<String>,
    pub end_line: u32,
}

enum ConflictState {
    Ours {
        start_line: u32,
        label: String,
        lines: Vec<String>,
    },
    Theirs {
        start_line: u32,
        ours_label: String,
        ours: Vec<String>,
        label: String,
        lines: Vec<String>,
    },
}

/// 扫描标准 `<<<<<<< / ======= / >>>>>>>` 冲突块；未闭合块按读到文件尾处理。
pub fn parse_merge_conflicts(text: &str) -> Vec<MergeConflict> {
    let mut conflicts = Vec::new();
    let mut state: Option<ConflictState> = None;
    for (index, line) in text.lines().enumerate() {
        let line_no = index as u32 + 1;
        if let Some(label) = line.strip_prefix("<<<<<<<") {
            if let Some(open) = state.take() {
                push_unfinished(open, line_no.saturating_sub(1), &mut conflicts);
            }
            state = Some(ConflictState::Ours {
                start_line: line_no,
                label: label.trim().to_string(),
                lines: Vec::new(),
            });
            continue;
        }
        match state.take() {
            Some(ConflictState::Ours {
                start_line,
                label,
                lines,
            }) => {
                if line.starts_with("=======") {
                    state = Some(ConflictState::Theirs {
                        start_line,
                        ours_label: label,
                        ours: lines,
                        label: line.trim_start_matches('=').trim().to_string(),
                        lines: Vec::new(),
                    });
                } else {
                    let mut lines = lines;
                    lines.push(line.to_string());
                    state = Some(ConflictState::Ours {
                        start_line,
                        label,
                        lines,
                    });
                }
            }
            Some(ConflictState::Theirs {
                start_line,
                ours_label,
                ours,
                label,
                mut lines,
            }) => {
                if let Some(theirs_label) = line.strip_prefix(">>>>>>>") {
                    conflicts.push(MergeConflict {
                        start_line,
                        ours_label,
                        ours,
                        theirs_label: theirs_label.trim().to_string(),
                        theirs: lines,
                        end_line: line_no,
                    });
                } else {
                    lines.push(line.to_string());
                    state = Some(ConflictState::Theirs {
                        start_line,
                        ours_label,
                        ours,
                        label,
                        lines,
                    });
                }
            }
            None => {}
        }
    }
    if let Some(open) = state {
        let end_line = text.lines().count() as u32;
        push_unfinished(open, end_line, &mut conflicts);
    }
    conflicts
}

fn push_unfinished(state: ConflictState, end_line: u32, out: &mut Vec<MergeConflict>) {
    match state {
        ConflictState::Ours {
            start_line,
            label,
            lines,
        } => out.push(MergeConflict {
            start_line,
            ours_label: label,
            ours: lines,
            theirs_label: String::new(),
            theirs: Vec::new(),
            end_line,
        }),
        ConflictState::Theirs {
            start_line,
            ours_label,
            ours,
            label,
            lines,
        } => out.push(MergeConflict {
            start_line,
            ours_label,
            ours,
            theirs_label: label,
            theirs: lines,
            end_line,
        }),
    }
}

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let local_history = context.require::<crate::local_history::LocalHistoryService>();
    let mut diff_sources = content_sources(context.application);
    diff_sources.push(local_history.as_ref().content_source());
    context
        .services
        .register(DiffService::from_sources(diff_sources));
}
