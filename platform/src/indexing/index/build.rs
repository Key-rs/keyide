//! 后台索引构建与单文件增量构建（纯 `Send` 数据，可在后台线程/执行器运行）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::language::analysis_exclusions::AnalysisExclusions;
use crate::language::psi::PsiService;
use crate::language::{DocumentSymbol, LineColumn, SyntaxRegistry, TextRange};
use crate::tasks::{CancelToken, ProgressReporter, TaskError};
use crate::vfs::{FileKind, LocalFileSystem};

use super::model::{
    FileIndexEntry, IndexFileParts, IndexPathTypes, IndexSnapshot, SymbolIndexEntry, TextIndexEntry,
};

/// 默认索引阈值：与编辑器的语法预算保持同一量级，但允许通过设置覆盖文件大小阈值。
pub const DEFAULT_INDEX_MAX_FILE_BYTES: u64 = 1024 * 1024;
pub const DEFAULT_INDEX_MAX_LINE_BYTES: usize = 4096;
pub const DEFAULT_INDEX_MAX_FILES: usize = 100_000;
pub const DEFAULT_INDEX_MAX_WORD_OCCURRENCES: usize = 32;

/// 索引规模与文本预算；超限文件仍进入文件索引，但不做文本/符号解析。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexLimits {
    pub max_file_bytes: u64,
    pub max_line_bytes: usize,
    pub max_files: usize,
    pub max_word_occurrences: usize,
}

impl Default for IndexLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: DEFAULT_INDEX_MAX_FILE_BYTES,
            max_line_bytes: DEFAULT_INDEX_MAX_LINE_BYTES,
            max_files: DEFAULT_INDEX_MAX_FILES,
            max_word_occurrences: DEFAULT_INDEX_MAX_WORD_OCCURRENCES,
        }
    }
}

/// 索引事件驱动的全量构建请求（全为可跨线程的纯数据）。
#[derive(Clone, Debug)]
pub struct IndexBuildRequest {
    pub root: PathBuf,
    pub excluded: Vec<PathBuf>,
    pub analysis_exclusions: Arc<AnalysisExclusions>,
    /// 全量扫描时跳过的目录名（由 WorkspaceScanPolicy 提供，平台默认空）。
    pub ignored_dir_names: Vec<String>,
    pub limits: IndexLimits,
    pub types: IndexPathTypes,
    /// 应用注入的语法注册表克隆句柄（后台构建不依赖进程级静态表）。
    pub syntax: SyntaxRegistry,
    /// 工程级 PSI 服务（可选；provider 可用时符号索引优先走 PSI symbols）。
    pub psi: Option<PsiService>,
}

/// 后台构建结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum IndexPatch {
    Upsert(IndexFileParts),
    Remove { path: PathBuf },
}

/// 对单个文件做文件/文本/符号索引。
pub(crate) fn index_file_parts(
    path: &Path,
    size: u64,
    text: Option<&str>,
    limits: &IndexLimits,
    types: &IndexPathTypes,
    syntax: &SyntaxRegistry,
    psi: Option<&PsiService>,
) -> IndexFileParts {
    let resolved = types.resolve(path);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let file = FileIndexEntry {
        path: path.to_path_buf(),
        name,
        file_type: resolved.file_type,
        size,
    };
    let Some(text) = text else {
        return IndexFileParts {
            file,
            text: None,
            symbols: Vec::new(),
        };
    };
    if text.len() as u64 > limits.max_file_bytes {
        return IndexFileParts {
            file,
            text: None,
            symbols: Vec::new(),
        };
    }
    let text_entry = index_text(path, text, limits);
    let symbols = resolved
        .syntax_language
        .as_deref()
        .filter(|language| {
            syntax.supports(language) || psi.is_some_and(|psi| psi.supports(language))
        })
        .map(|language| index_symbols(path, language, text, syntax, psi))
        .unwrap_or_default();
    IndexFileParts {
        file,
        text: Some(text_entry),
        symbols,
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn index_text(path: &Path, text: &str, limits: &IndexLimits) -> TextIndexEntry {
    let mut words: BTreeMap<String, Vec<LineColumn>> = BTreeMap::new();
    let mut word_count = 0u32;
    for (line_index, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.len() > limits.max_line_bytes {
            continue;
        }
        let line_number = u32::try_from(line_index).unwrap_or(u32::MAX);
        let mut column = 0u32;
        let mut token = String::new();
        let mut token_start = LineColumn::default();
        for ch in line.chars() {
            if is_word_char(ch) {
                if token.is_empty() {
                    token_start = LineColumn::new(line_number, column);
                }
                token.push(ch);
            } else if !token.is_empty() {
                commit_word(&mut words, &mut word_count, &mut token, token_start, limits);
            }
            column = column.saturating_add(ch.len_utf16() as u32);
        }
        if !token.is_empty() {
            commit_word(&mut words, &mut word_count, &mut token, token_start, limits);
        }
    }
    let line_count = if text.is_empty() {
        0
    } else {
        u32::try_from(text.lines().count()).unwrap_or(u32::MAX)
    };
    TextIndexEntry {
        path: path.to_path_buf(),
        line_count,
        word_count,
        words,
    }
}

fn commit_word(
    words: &mut BTreeMap<String, Vec<LineColumn>>,
    word_count: &mut u32,
    token: &mut String,
    start: LineColumn,
    limits: &IndexLimits,
) {
    *word_count = word_count.saturating_add(1);
    let lowered = std::mem::take(token).to_lowercase();
    let positions = words.entry(lowered).or_default();
    if positions.len() < limits.max_word_occurrences {
        positions.push(start);
    }
}

fn index_symbols(
    path: &Path,
    syntax_language: &str,
    text: &str,
    syntax: &SyntaxRegistry,
    psi: Option<&PsiService>,
) -> Vec<SymbolIndexEntry> {
    if let Some(psi) = psi
        && psi.supports(syntax_language)
        && let Ok(stub_tree) =
            psi.refresh_stubs_from_text(path, syntax_language, text, &CancelToken::new())
        && (!stub_tree.stubs.is_empty() || !syntax.supports(syntax_language))
    {
        return stub_tree
            .stubs
            .iter()
            .map(|stub| SymbolIndexEntry {
                path: path.to_path_buf(),
                name: stub.name.clone(),
                detail: stub.detail.clone(),
                kind: stub.kind,
                range: byte_range_to_text_range(stub.range, text),
                selection_range: byte_range_to_text_range(stub.selection_range, text),
            })
            .collect();
    }
    let Ok(snapshot) = syntax.parse(syntax_language, text) else {
        return Vec::new();
    };
    let mut symbols = Vec::new();
    collect_symbols(path, &snapshot.outline, &mut symbols);
    symbols
}

fn byte_range_to_text_range(range: crate::language::psi::PsiByteRange, text: &str) -> TextRange {
    TextRange::new(
        byte_offset_to_line_column(text, range.start),
        byte_offset_to_line_column(text, range.end),
    )
}

pub(crate) fn byte_offset_to_line_column(text: &str, offset: usize) -> LineColumn {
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

fn collect_symbols(path: &Path, outline: &[DocumentSymbol], out: &mut Vec<SymbolIndexEntry>) {
    for symbol in outline {
        out.push(SymbolIndexEntry {
            path: path.to_path_buf(),
            name: symbol.name.clone(),
            detail: symbol.detail.clone(),
            kind: symbol.kind,
            range: symbol.range,
            selection_range: symbol.selection_range,
        });
        collect_symbols(path, &symbol.children, out);
    }
}

/// 后台全量构建：先扫描文件清单，再逐文件建索引；每个文件前后检查取消令牌。
pub(crate) fn build_index(
    request: &IndexBuildRequest,
    cancel: &CancelToken,
    progress: &ProgressReporter,
) -> Result<IndexSnapshot, TaskError> {
    progress.set_stage("扫描工程文件");
    cancel.check()?;
    let mut file_paths: Vec<(PathBuf, u64)> = Vec::new();
    let mut stack = vec![request.root.clone()];
    while let Some(dir) = stack.pop() {
        cancel.check()?;
        let entries = match LocalFileSystem.read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries {
            cancel.check()?;
            if request
                .excluded
                .iter()
                .any(|excluded| entry.path.starts_with(excluded))
                || request.analysis_exclusions.excludes_entry(
                    &request.root,
                    &entry.path,
                    entry.kind == FileKind::Directory,
                )
            {
                continue;
            }
            match entry.kind {
                FileKind::Directory => {
                    let name = entry
                        .path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default();
                    if request
                        .ignored_dir_names
                        .iter()
                        .any(|ignored| ignored.eq_ignore_ascii_case(name))
                    {
                        continue;
                    }
                    stack.push(entry.path);
                }
                FileKind::File => {
                    if file_paths.len() >= request.limits.max_files {
                        continue;
                    }
                    let size = LocalFileSystem
                        .metadata(&entry.path)
                        .map(|metadata| metadata.size)
                        .unwrap_or(0);
                    file_paths.push((entry.path, size));
                }
            }
        }
    }
    file_paths.sort_by(|left, right| left.0.cmp(&right.0));
    let total = file_paths.len() as u64;
    progress.set_stage("建立文件/文本/符号索引");
    progress.set_progress(0, Some(total));
    let mut snapshot = IndexSnapshot::new();
    for (index, (path, size)) in file_paths.iter().enumerate() {
        cancel.check()?;
        let text = if *size <= request.limits.max_file_bytes {
            LocalFileSystem
                .read_text(path)
                .ok()
                .filter(|text| text.len() as u64 <= request.limits.max_file_bytes)
        } else {
            None
        };
        let parts = index_file_parts(
            path,
            *size,
            text.as_deref(),
            &request.limits,
            &request.types,
            &request.syntax,
            request.psi.as_ref(),
        );
        snapshot.upsert_parts(parts);
        progress.set_progress(index as u64 + 1, Some(total));
    }
    Ok(snapshot)
}

/// 后台增量构建：对脏路径读取磁盘内容，产出可合并的 upsert/remove 补丁。
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_incremental_patches(
    upserts: &[PathBuf],
    removals: &[PathBuf],
    limits: &IndexLimits,
    types: &IndexPathTypes,
    syntax: &SyntaxRegistry,
    psi: Option<&PsiService>,
    cancel: &CancelToken,
    progress: &ProgressReporter,
) -> Result<Vec<IndexPatch>, TaskError> {
    progress.set_stage("同步索引变更");
    let total = (upserts.len() + removals.len()) as u64;
    progress.set_progress(0, Some(total));
    let mut done = 0u64;
    let mut patches = Vec::new();
    for path in removals {
        cancel.check()?;
        patches.push(IndexPatch::Remove { path: path.clone() });
        done += 1;
        progress.set_progress(done, Some(total));
    }
    for path in upserts {
        cancel.check()?;
        let patch = match LocalFileSystem.metadata(path) {
            Ok(metadata) if metadata.kind == FileKind::File => {
                let text = if metadata.size <= limits.max_file_bytes {
                    LocalFileSystem
                        .read_text(path)
                        .ok()
                        .filter(|text| text.len() as u64 <= limits.max_file_bytes)
                } else {
                    None
                };
                IndexPatch::Upsert(index_file_parts(
                    path,
                    metadata.size,
                    text.as_deref(),
                    limits,
                    types,
                    syntax,
                    psi,
                ))
            }
            _ => IndexPatch::Remove { path: path.clone() },
        };
        patches.push(patch);
        done += 1;
        progress.set_progress(done, Some(total));
    }
    Ok(patches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_tracks_utf16_columns_and_respects_long_lines() {
        let limits = IndexLimits {
            max_line_bytes: 16,
            ..IndexLimits::default()
        };
        let entry = index_text(
            Path::new("a.txt"),
            "hello 😀 world\n01234567890123456789\nlast_line",
            &limits,
        );
        assert_eq!(entry.words["hello"], vec![LineColumn::new(0, 0)]);
        assert_eq!(entry.words["world"], vec![LineColumn::new(0, 9)]);
        assert!(!entry.words.keys().any(|word| word.starts_with("0123")));
        assert_eq!(entry.words["last_line"], vec![LineColumn::new(2, 0)]);
        assert_eq!(entry.word_count, 3);
    }
}
