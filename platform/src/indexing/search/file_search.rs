//! Exact, line-oriented cross-file search used by Replace in Files.
//!
//! The plan captures open document buffers and project scan settings on the foreground.
//! Execution is a pure blocking operation that can run on a background executor.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::document::{DocumentService, content_fingerprint, logical_text_from_disk};
use crate::language::analysis_exclusions::AnalysisExclusions;
use crate::language::{FileEdit, LineColumn, TextEdit, TextRange, WorkspaceEdit};
use crate::tasks::CancelToken;
use crate::vfs::LocalFileSystem;

pub const DEFAULT_FILE_SEARCH_MAX_RESULTS: usize = 2_000;
pub const DEFAULT_FILE_SEARCH_MAX_FILES: usize = 100_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSearchQuery {
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// Whitespace/comma-separated masks such as `*.rs`, `src/**/*.toml`.
    pub include_globs: Vec<String>,
    pub max_results: usize,
}

impl FileSearchQuery {
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            case_sensitive: false,
            whole_word: false,
            include_globs: Vec::new(),
            max_results: DEFAULT_FILE_SEARCH_MAX_RESULTS,
        }
    }

    pub fn with_case_sensitive(mut self, value: bool) -> Self {
        self.case_sensitive = value;
        self
    }

    pub fn with_whole_word(mut self, value: bool) -> Self {
        self.whole_word = value;
        self
    }

    pub fn with_include_globs(
        mut self,
        value: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.include_globs = value.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_max_results(mut self, limit: usize) -> Self {
        self.max_results = limit;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSearchMatch {
    /// Zero-based line number.
    pub line: u32,
    /// Zero-based UTF-16 columns in the logical line.
    pub start_column: u32,
    pub end_column: u32,
    /// A bounded preview of the line (possibly elided at the edges).
    pub preview: String,
    /// UTF-8 byte range of the match inside `preview`.
    pub highlight_start: usize,
    pub highlight_end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSearchFile {
    pub path: PathBuf,
    /// Present when the searched text came from an open document buffer.
    pub open_version: Option<i64>,
    /// Fingerprint of the logical text searched.
    pub fingerprint: u128,
    pub matches: Vec<FileSearchMatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileSearchResponse {
    pub files: Vec<FileSearchFile>,
    pub match_count: usize,
    pub truncated: bool,
    pub cancelled: bool,
    pub scanned_files: usize,
    pub skipped_files: usize,
}

impl FileSearchResponse {
    /// Build one guarded workspace edit. Every target is tied either to its observed open
    /// document version or to the searched content fingerprint.
    pub fn to_workspace_edit(&self, replacement: &str) -> Result<WorkspaceEdit, FileSearchError> {
        if self.truncated {
            return Err(FileSearchError::Truncated);
        }
        let changes = self
            .files
            .iter()
            .filter(|file| !file.matches.is_empty())
            .map(|file| {
                let edits = file
                    .matches
                    .iter()
                    .map(|matched| TextEdit {
                        range: TextRange::new(
                            LineColumn::new(matched.line, matched.start_column),
                            LineColumn::new(matched.line, matched.end_column),
                        ),
                        new_text: replacement.to_owned(),
                    })
                    .collect();
                let mut change = FileEdit::new(&file.path, edits);
                change.version = file.open_version;
                change.base_fingerprint = Some(file.fingerprint);
                change
            })
            .collect();
        Ok(WorkspaceEdit { changes })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileSearchError {
    NoProject,
    EmptyQuery,
    MultilineQuery,
    InvalidQueryLimit,
    Truncated,
    Engine(String),
}

impl std::fmt::Display for FileSearchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoProject => write!(formatter, "当前没有打开的工程"),
            Self::EmptyQuery => write!(formatter, "请输入要查找的内容"),
            Self::MultilineQuery => write!(formatter, "在文件中查找暂不支持跨行表达式"),
            Self::InvalidQueryLimit => write!(formatter, "匹配结果上限必须大于 0"),
            Self::Truncated => write!(formatter, "结果过多，请缩小搜索范围后再全部替换"),
            Self::Engine(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for FileSearchError {}

#[derive(Clone, Debug)]
struct OpenFileSnapshot {
    path: PathBuf,
    text: String,
    version: i64,
}

#[derive(Clone)]
pub struct FileSearchPlan {
    root: PathBuf,
    excluded_roots: Vec<PathBuf>,
    exclusions: Arc<AnalysisExclusions>,
    ignored_dir_names: Vec<String>,
    max_file_bytes: u64,
    open_files: HashMap<String, OpenFileSnapshot>,
    query: FileSearchQuery,
}

impl FileSearchPlan {
    pub fn query(&self) -> &FileSearchQuery {
        &self.query
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Scan the project and collect exact literal matches. This is blocking and
    /// cooperatively cancellable at directory/file and match boundaries.
    pub fn execute(&self, cancel: &CancelToken) -> FileSearchResponse {
        let Some(matcher) = Matcher::new(&self.query) else {
            return FileSearchResponse::default();
        };
        let filter = GlobFilter::new(&self.query.include_globs);
        let mut response = FileSearchResponse::default();
        let mut open_files = self.open_files.clone();
        let mut visited_dirs = HashSet::new();
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            if cancel.is_cancelled() {
                response.cancelled = true;
                return finish(response);
            }
            if !visited_dirs.insert(path_key(&dir)) {
                continue;
            }
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            let mut children = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                let file_type = match entry.file_type() {
                    Ok(file_type) => file_type,
                    Err(_) => continue,
                };
                if file_type.is_dir() {
                    if is_reparse_directory(&path, &file_type) {
                        continue;
                    }
                    children.push((path, true));
                } else if file_type.is_file() {
                    children.push((path, false));
                }
            }
            children.sort_by(|left, right| left.0.cmp(&right.0));
            for (path, is_dir) in children.into_iter().rev() {
                if cancel.is_cancelled() {
                    response.cancelled = true;
                    return finish(response);
                }
                if self.is_excluded_path(&path, is_dir) {
                    continue;
                }
                if is_dir {
                    stack.push(path);
                    continue;
                }
                if !filter.matches(&path, &self.root) {
                    continue;
                }
                if response.scanned_files >= DEFAULT_FILE_SEARCH_MAX_FILES {
                    response.truncated = true;
                    return finish(response);
                }
                response.scanned_files += 1;
                let identity = path_key(&path);
                let open = open_files.remove(&identity);
                if let Some(open) = open {
                    if self.search_text(
                        &open.path,
                        &open.text,
                        Some(open.version),
                        &matcher,
                        &mut response,
                        cancel,
                    ) {
                        return finish(response);
                    }
                    continue;
                }
                let metadata = match std::fs::metadata(&path) {
                    Ok(metadata) => metadata,
                    Err(_) => {
                        response.skipped_files += 1;
                        continue;
                    }
                };
                if metadata.len() > self.max_file_bytes {
                    response.skipped_files += 1;
                    continue;
                }
                let raw = match LocalFileSystem.read_text(&path) {
                    Ok(raw) => raw,
                    Err(_) => {
                        response.skipped_files += 1;
                        continue;
                    }
                };
                let logical = logical_text_from_disk(&raw);
                if self.search_text(&path, &logical, None, &matcher, &mut response, cancel) {
                    return finish(response);
                }
            }
        }

        // Open buffers whose files no longer exist (or were skipped before reaching them)
        // are still searchable. Files found on disk above already consumed their entry.
        let mut remaining_open = open_files.into_values().collect::<Vec<_>>();
        remaining_open.sort_by(|left, right| left.path.cmp(&right.path));
        for open in remaining_open {
            if cancel.is_cancelled() {
                response.cancelled = true;
                return finish(response);
            }
            if !path_is_under(&open.path, &self.root)
                || self.is_excluded_path(&open.path, false)
                || !filter.matches(&open.path, &self.root)
            {
                continue;
            }
            if response.scanned_files >= DEFAULT_FILE_SEARCH_MAX_FILES {
                response.truncated = true;
                return finish(response);
            }
            response.scanned_files += 1;
            if self.search_text(
                &open.path,
                &open.text,
                Some(open.version),
                &matcher,
                &mut response,
                cancel,
            ) {
                return finish(response);
            }
        }

        finish(response)
    }

    fn is_excluded_path(&self, path: &Path, is_dir: bool) -> bool {
        if self
            .excluded_roots
            .iter()
            .any(|excluded| path_is_under(path, excluded))
        {
            return true;
        }
        if self.exclusions.excludes_entry(&self.root, path, is_dir) {
            return true;
        }
        if is_dir {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if self
                .ignored_dir_names
                .iter()
                .any(|ignored| ignored.eq_ignore_ascii_case(name))
            {
                return true;
            }
        } else {
            let relative = path.strip_prefix(&self.root).unwrap_or(path);
            if relative.parent().is_some_and(|parent| {
                parent.components().any(|component| {
                    let name = component.as_os_str().to_string_lossy();
                    self.ignored_dir_names
                        .iter()
                        .any(|ignored| ignored.eq_ignore_ascii_case(name.as_ref()))
                })
            }) {
                return true;
            }
        }
        false
    }

    /// Returns true when scanning must stop because the result limit was reached or cancelled.
    fn search_text(
        &self,
        path: &Path,
        text: &str,
        open_version: Option<i64>,
        matcher: &Matcher,
        response: &mut FileSearchResponse,
        cancel: &CancelToken,
    ) -> bool {
        if cancel.is_cancelled() {
            response.cancelled = true;
            return true;
        }
        let fingerprint = content_fingerprint(text);
        let mut matches = Vec::new();
        let mut line_number = 0u32;
        let mut start = 0usize;
        while start <= text.len() {
            if cancel.is_cancelled() {
                response.cancelled = true;
                return true;
            }
            let rest = &text[start..];
            if rest.is_empty() && start == text.len() && text.ends_with(['\n', '\r']) {
                break;
            }
            let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
            let line = &rest[..end];
            if !line.is_empty() {
                let ranges = matcher.find_ranges(line);
                for (match_start, match_end) in ranges {
                    if response.match_count >= self.query.max_results {
                        response.truncated = true;
                        return true;
                    }
                    let (preview, highlight_start, highlight_end) =
                        preview_for_match(line, match_start, match_end);
                    matches.push(FileSearchMatch {
                        line: line_number,
                        start_column: utf16_len(&line[..match_start]),
                        end_column: utf16_len(&line[..match_end]),
                        preview,
                        highlight_start,
                        highlight_end,
                    });
                    response.match_count += 1;
                }
            }
            let bytes = rest.as_bytes();
            if bytes.is_empty() {
                break;
            }
            let newline_len =
                if bytes.get(end) == Some(&b'\r') && bytes.get(end + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
            start += end + newline_len;
            line_number = line_number.saturating_add(1);
            if end == rest.len() {
                break;
            }
        }
        if !matches.is_empty() {
            response.files.push(FileSearchFile {
                path: path.to_path_buf(),
                open_version,
                fingerprint,
                matches,
            });
        }
        false
    }
}

impl crate::search::SearchService {
    /// Snapshot scan rules and open documents on the foreground and return a Send plan.
    pub fn plan_file_search(
        &self,
        documents: &DocumentService,
        query: FileSearchQuery,
    ) -> Result<FileSearchPlan, FileSearchError> {
        if query.query.is_empty() {
            return Err(FileSearchError::EmptyQuery);
        }
        if query.query.contains(['\r', '\n']) {
            return Err(FileSearchError::MultilineQuery);
        }
        if query.max_results == 0 {
            return Err(FileSearchError::InvalidQueryLimit);
        }
        let root = self
            .index
            .root()
            .ok_or(FileSearchError::NoProject)?
            .to_path_buf();
        if !root.is_dir() {
            return Err(FileSearchError::NoProject);
        }
        let mut open_files = HashMap::new();
        for handle in documents.documents() {
            let document = handle.borrow();
            let path = document.path().to_path_buf();
            if !path_is_under(&path, &root) {
                continue;
            }
            let Ok(version) = i64::try_from(document.version()) else {
                continue;
            };
            open_files.insert(
                path_key(&path),
                OpenFileSnapshot {
                    path,
                    text: document.text().to_owned(),
                    version,
                },
            );
        }
        Ok(FileSearchPlan {
            root,
            excluded_roots: self.index.excluded_paths(),
            exclusions: self.index.analysis_exclusions(),
            ignored_dir_names: self.index.ignored_dir_names(),
            max_file_bytes: documents.limits().max_file_bytes,
            open_files,
            query,
        })
    }
}

fn path_is_under(path: &Path, root: &Path) -> bool {
    if path.starts_with(root) {
        return true;
    }
    if cfg!(windows) {
        let path = path.to_string_lossy().replace('/', "\\").to_lowercase();
        let root = root.to_string_lossy().replace('/', "\\").to_lowercase();
        let root = root.trim_end_matches('\\');
        path == root
            || path
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('\\'))
    } else {
        false
    }
}

fn path_key(path: &Path) -> String {
    if cfg!(windows) {
        path.to_string_lossy().replace('/', "\\").to_lowercase()
    } else {
        path.to_string_lossy().into_owned()
    }
}

fn is_reparse_directory(path: &Path, file_type: &std::fs::FileType) -> bool {
    if file_type.is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        if std::fs::symlink_metadata(path)
            .map(|metadata| metadata.file_attributes() & 0x400 != 0)
            .unwrap_or(true)
        {
            return true;
        }
    }
    let _ = path;
    false
}

fn utf16_len(text: &str) -> u32 {
    text.chars()
        .map(|character| u32::try_from(character.len_utf16()).unwrap_or(2))
        .sum::<u32>()
}

fn preview_for_match(line: &str, match_start: usize, match_end: usize) -> (String, usize, usize) {
    const LIMIT: usize = 240;
    if line.len() <= LIMIT {
        return (line.to_owned(), match_start, match_end);
    }
    let mut starts = line
        .char_indices()
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    starts.push(line.len());
    let start_char = starts
        .partition_point(|&index| index <= match_start)
        .saturating_sub(1);
    let end_char = starts
        .partition_point(|&index| index < match_end)
        .max(start_char + 1);
    let from_char = start_char.saturating_sub(60);
    let to_char = (end_char + 60).min(starts.len() - 1);
    let slice_start = starts[from_char];
    let slice_end = starts[to_char];
    let mut preview = String::new();
    if from_char > 0 {
        preview.push('…');
    }
    let prefix_len = preview.len();
    preview.push_str(&line[slice_start..slice_end]);
    if to_char < starts.len() - 1 {
        preview.push('…');
    }
    (
        preview,
        prefix_len + match_start.saturating_sub(slice_start),
        prefix_len + match_end.saturating_sub(slice_start),
    )
}

struct Matcher {
    query: String,
    folded: Option<String>,
    whole_word: bool,
}

impl Matcher {
    fn new(query: &FileSearchQuery) -> Option<Self> {
        let folded = if query.case_sensitive {
            None
        } else {
            Some(query.query.chars().flat_map(char::to_lowercase).collect())
        };
        Some(Self {
            query: query.query.clone(),
            folded,
            whole_word: query.whole_word,
        })
    }

    fn find_ranges(&self, line: &str) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        let mut last_end = 0usize;
        if let Some(folded_query) = &self.folded {
            let (folded, segments) = fold_with_map(line);
            let mut from = 0usize;
            while from <= folded.len() {
                let Some(offset) = folded[from..].find(folded_query) else {
                    break;
                };
                let folded_start = from + offset;
                let folded_end = folded_start + folded_query.len();
                let start = map_folded_start(&segments, folded_start);
                let end = map_folded_end(&segments, folded_end);
                if (!self.whole_word || is_whole_word(line, start, end))
                    && start >= last_end
                    && start < end
                {
                    ranges.push((start, end));
                    last_end = end;
                }
                from = folded_end;
            }
        } else {
            let mut from = 0usize;
            while from <= line.len() {
                let Some(offset) = line[from..].find(self.query.as_str()) else {
                    break;
                };
                let start = from + offset;
                let end = start + self.query.len();
                if (!self.whole_word || is_whole_word(line, start, end)) && start >= last_end {
                    ranges.push((start, end));
                    last_end = end;
                }
                from = end;
            }
        }
        ranges
    }
}

fn finish(mut response: FileSearchResponse) -> FileSearchResponse {
    response
        .files
        .sort_by(|left, right| left.path.cmp(&right.path));
    response
}

fn fold_with_map(line: &str) -> (String, Vec<(usize, usize, usize)>) {
    let mut folded = String::with_capacity(line.len());
    let mut segments = Vec::new();
    for (index, character) in line.char_indices() {
        let end = index + character.len_utf8();
        for lower in character.to_lowercase() {
            segments.push((folded.len(), index, end));
            folded.push(lower);
        }
    }
    (folded, segments)
}

fn map_folded_start(segments: &[(usize, usize, usize)], folded_start: usize) -> usize {
    let index = segments.partition_point(|&(start, _, _)| start <= folded_start);
    if index == 0 { 0 } else { segments[index - 1].1 }
}

fn map_folded_end(segments: &[(usize, usize, usize)], folded_end: usize) -> usize {
    let index = segments.partition_point(|&(start, _, _)| start < folded_end);
    if index == 0 { 0 } else { segments[index - 1].2 }
}

fn is_whole_word(line: &str, start: usize, end: usize) -> bool {
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    let before = line[..start].chars().next_back().is_some_and(is_word);
    let after = line[end..].chars().next().is_some_and(is_word);
    !before && !after
}

struct GlobFilter {
    patterns: Vec<String>,
}

impl GlobFilter {
    fn new(patterns: &[String]) -> Self {
        Self {
            patterns: patterns
                .iter()
                .flat_map(|pattern| {
                    pattern.split(|character: char| {
                        character.is_whitespace() || character == ',' || character == ';'
                    })
                })
                .map(|pattern| pattern.trim().replace('\\', "/"))
                .filter(|pattern| !pattern.is_empty())
                .collect(),
        }
    }

    fn matches(&self, path: &Path, root: &Path) -> bool {
        if self.patterns.is_empty() {
            return true;
        }
        let relative = path
            .strip_prefix(root)
            .map(|relative| relative.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"));
        let file_name = path.file_name().map(|name| name.to_string_lossy());
        self.patterns.iter().any(|pattern| {
            if pattern.contains('/') {
                glob_path_match(pattern.trim_start_matches("./"), relative.as_str())
            } else {
                file_name
                    .as_deref()
                    .is_some_and(|name| glob_component_match(pattern, name))
            }
        })
    }
}

fn glob_path_match(pattern: &str, path: &str) -> bool {
    let pattern = pattern.split('/').collect::<Vec<_>>();
    let path = path.split('/').collect::<Vec<_>>();
    fn walk(pattern: &[&str], path: &[&str]) -> bool {
        match (pattern.first(), path.first()) {
            (None, None) => true,
            (Some(&"**"), _) => {
                walk(&pattern[1..], path) || (!path.is_empty() && walk(pattern, &path[1..]))
            }
            (Some(part), Some(segment)) => {
                glob_component_match(part, segment) && walk(&pattern[1..], &path[1..])
            }
            _ => false,
        }
    }
    walk(&pattern, &path)
}

fn glob_component_match(pattern: &str, text: &str) -> bool {
    let mut pattern_chars = pattern.chars().peekable();
    let mut text_chars = text.chars().peekable();
    let mut star = None;
    while let Some(&character) = text_chars.peek() {
        match pattern_chars.peek() {
            Some('*') => {
                pattern_chars.next();
                star = Some((pattern_chars.clone(), text_chars.clone()));
            }
            Some('?') => {
                pattern_chars.next();
                text_chars.next();
            }
            Some(&expected) if character_eq_on_platform(expected, character) => {
                pattern_chars.next();
                text_chars.next();
            }
            _ => {
                let Some((rest_pattern, rest_text)) = &mut star else {
                    return false;
                };
                rest_text.next();
                pattern_chars = rest_pattern.clone();
                text_chars = rest_text.clone();
            }
        }
    }
    pattern_chars.all(|character| character == '*')
}

fn character_eq_on_platform(left: char, right: char) -> bool {
    if cfg!(windows) {
        left.to_lowercase().eq(right.to_lowercase())
    } else {
        left == right
    }
}

#[cfg(test)]
mod tests;
