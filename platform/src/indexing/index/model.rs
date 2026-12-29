//! 索引数据对象与查询契约：文件 / 文本 / 符号三类索引的纯数据快照。
//!
//! `IndexSnapshot` 是后台构建产物与磁盘缓存载荷；三个 trait 把查询能力与具体存储解耦，
//! 公开 API 不引入 GPUI 或具体文件系统类型。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::file_types::{FileTypeDescriptor, FileTypeRegistry};
use crate::language::{LanguageRegistry, LineColumn, OutlineKind, TextRange};
use crate::tasks::CancelToken;
use crate::vfs::FileType;

use crate::indexing::name_match::{file_match_rank, query_name_rank};

/// 单个文件的索引条目（文件索引）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIndexEntry {
    pub path: PathBuf,
    pub name: String,
    pub file_type: FileType,
    pub size: u64,
}

/// 单个文件的词项位置表（文本索引）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextIndexEntry {
    pub path: PathBuf,
    pub line_count: u32,
    pub word_count: u32,
    /// 小写词项 → 出现位置（UTF-16 行列，与语言层口径一致）；每词项有上限保护。
    pub words: BTreeMap<String, Vec<LineColumn>>,
}

/// 单个符号条目（符号索引）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolIndexEntry {
    pub path: PathBuf,
    pub name: String,
    pub detail: Option<String>,
    pub kind: OutlineKind,
    pub range: TextRange,
    pub selection_range: TextRange,
}

/// 文本索引命中：文件路径 + 命中的行号（零基、去重排序）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextSearchHit {
    pub path: PathBuf,
    pub lines: Vec<u32>,
}

/// 文件索引查询契约。
pub trait FileIndex {
    fn file_count(&self) -> usize;
    fn files(&self) -> Vec<FileIndexEntry>;
    fn file(&self, path: &Path) -> Option<FileIndexEntry>;
    fn search_files(&self, query: &str, limit: usize) -> Vec<FileIndexEntry>;
}

/// 文本索引查询契约。
pub trait TextIndex {
    fn text_entry(&self, path: &Path) -> Option<TextIndexEntry>;
    fn search_text(&self, query: &str, limit: usize) -> Vec<TextSearchHit>;
}

/// 符号索引查询契约。
pub trait SymbolIndex {
    fn symbol_count(&self) -> usize;
    fn symbols(&self, path: &Path) -> Vec<SymbolIndexEntry>;
    fn search_symbols(&self, query: &str, limit: usize) -> Vec<SymbolIndexEntry>;
}

/// 可序列化的索引快照：三类索引以路径为键；缓存层负责扁平化编码。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexSnapshot {
    pub(crate) files: BTreeMap<PathBuf, FileIndexEntry>,
    pub(crate) texts: BTreeMap<PathBuf, TextIndexEntry>,
    /// 已注册语法提供者的大纲索引。
    pub(crate) symbols: BTreeMap<PathBuf, Vec<SymbolIndexEntry>>,
    /// LSP `workspace/symbol` 覆盖层（不写入磁盘缓存，由语言服务器就绪后重建）。
    pub(crate) lsp_symbols: BTreeMap<PathBuf, Vec<SymbolIndexEntry>>,
}

/// 单个文件索引结果（文件条目 + 可选文本/符号部分）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexFileParts {
    pub file: FileIndexEntry,
    pub text: Option<TextIndexEntry>,
    pub symbols: Vec<SymbolIndexEntry>,
}

impl IndexSnapshot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
            && self.texts.is_empty()
            && self.symbols.is_empty()
            && self.lsp_symbols.is_empty()
    }

    pub fn text_count(&self) -> usize {
        self.texts.len()
    }

    pub fn symbol_file_count(&self) -> usize {
        self.symbols
            .keys()
            .chain(self.lsp_symbols.keys())
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn text_entry(&self, path: &Path) -> Option<&TextIndexEntry> {
        self.texts.get(path)
    }

    /// 某文件的符号（语法大纲 + LSP 覆盖层合并去重；同位置 LSP 条目覆盖语法条目）。
    pub fn symbols_for(&self, path: &Path) -> Vec<SymbolIndexEntry> {
        let syntax = self.symbols.get(path).map_or(&[][..], Vec::as_slice);
        let lsp = self.lsp_symbols.get(path).map_or(&[][..], Vec::as_slice);
        if lsp.is_empty() {
            return syntax.to_vec();
        }
        let mut merged = syntax.to_vec();
        for lsp_symbol in lsp {
            if let Some(existing) = merged.iter_mut().find(|existing| {
                existing.name == lsp_symbol.name
                    && existing.selection_range.start == lsp_symbol.selection_range.start
            }) {
                *existing = lsp_symbol.clone();
            } else {
                merged.push(lsp_symbol.clone());
            }
        }
        merged
    }

    pub fn symbol_count(&self) -> usize {
        let syntax_total: usize = self.symbols.values().map(Vec::len).sum();
        let lsp_total: usize = self.lsp_symbols.values().map(Vec::len).sum();
        let duplicates: usize = self
            .lsp_symbols
            .iter()
            .map(|(path, lsp)| {
                let syntax = self.symbols.get(path).map_or(&[][..], Vec::as_slice);
                lsp.iter()
                    .filter(|symbol| {
                        syntax.iter().any(|existing| {
                            existing.name == symbol.name
                                && existing.selection_range.start == symbol.selection_range.start
                        })
                    })
                    .count()
            })
            .sum();
        syntax_total + lsp_total - duplicates
    }

    pub fn lsp_symbol_count(&self) -> usize {
        self.lsp_symbols.values().map(Vec::len).sum()
    }

    pub(crate) fn upsert_parts(&mut self, parts: IndexFileParts) {
        let path = parts.file.path.clone();
        self.files.insert(path.clone(), parts.file);
        match parts.text {
            Some(text) => {
                self.texts.insert(path.clone(), text);
            }
            None => {
                self.texts.remove(&path);
            }
        }
        // 文件内容变化后旧 LSP 符号可能过期，等待下一次 workspace/symbol 覆盖。
        self.lsp_symbols.remove(&path);
        if parts.symbols.is_empty() {
            self.symbols.remove(&path);
        } else {
            self.symbols.insert(path, parts.symbols);
        }
    }

    pub(crate) fn remove_path(&mut self, path: &Path) -> bool {
        let file = self.files.remove(path).is_some();
        let text = self.texts.remove(path).is_some();
        let symbols = self.symbols.remove(path).is_some();
        let lsp = self.lsp_symbols.remove(path).is_some();
        file || text || symbols || lsp
    }

    pub(crate) fn replace_lsp_symbols(
        &mut self,
        grouped: BTreeMap<PathBuf, Vec<SymbolIndexEntry>>,
    ) -> bool {
        let changed = self.lsp_symbols != grouped;
        self.lsp_symbols = grouped;
        changed
    }

    pub(crate) fn clear_lsp_symbols(&mut self) -> bool {
        if self.lsp_symbols.is_empty() {
            return false;
        }
        self.lsp_symbols.clear();
        true
    }

    pub(crate) fn file_count_internal(&self) -> usize {
        self.files.len()
    }

    /// 带作用域过滤与取消检查点的文件搜索；供 `SearchService` 复用。
    pub fn search_files_scoped(
        &self,
        query: &str,
        limit: usize,
        accept: impl Fn(&Path) -> bool,
        cancel: Option<&CancelToken>,
    ) -> Vec<FileIndexEntry> {
        if limit == 0 {
            return Vec::new();
        }
        let needle = query.trim().to_lowercase();
        let mut scored: Vec<(u8, usize, &FileIndexEntry)> = Vec::new();
        for entry in self.files.values() {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                break;
            }
            if !accept(&entry.path) {
                continue;
            }
            let rank = if needle.is_empty() {
                3
            } else {
                let path = entry.path.to_string_lossy();
                match file_match_rank(&needle, &entry.name, &path) {
                    Some(rank) => rank,
                    None => continue,
                }
            };
            scored.push((rank, entry.path.as_os_str().len(), entry));
        }
        scored.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then(left.1.cmp(&right.1))
                .then_with(|| left.2.path.cmp(&right.2.path))
        });
        scored
            .into_iter()
            .take(limit)
            .map(|(_, _, entry)| entry.clone())
            .collect()
    }

    /// 带作用域过滤与取消检查点的文本搜索。
    pub fn search_text_scoped(
        &self,
        query: &str,
        limit: usize,
        accept: impl Fn(&Path) -> bool,
        cancel: Option<&CancelToken>,
    ) -> Vec<TextSearchHit> {
        if limit == 0 {
            return Vec::new();
        }
        let terms: Vec<String> = query
            .split_whitespace()
            .map(str::to_lowercase)
            .filter(|term| !term.is_empty())
            .collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for entry in self.texts.values() {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                break;
            }
            if !accept(&entry.path) {
                continue;
            }
            let mut lines = BTreeSet::new();
            let mut matched_all = true;
            for term in &terms {
                let mut found = false;
                for (word, positions) in &entry.words {
                    if word.contains(term.as_str()) {
                        found = true;
                        lines.extend(positions.iter().map(|position| position.line));
                    }
                }
                if !found {
                    matched_all = false;
                    break;
                }
            }
            if matched_all {
                hits.push(TextSearchHit {
                    path: entry.path.clone(),
                    lines: lines.into_iter().collect(),
                });
                if hits.len() >= limit {
                    break;
                }
            }
        }
        hits
    }

    /// 带作用域过滤与取消检查点的符号搜索。
    pub fn search_symbols_scoped(
        &self,
        query: &str,
        limit: usize,
        accept: impl Fn(&Path) -> bool,
        cancel: Option<&CancelToken>,
    ) -> Vec<SymbolIndexEntry> {
        self.search_symbols_scoped_filtered(query, limit, accept, |_| true, cancel)
    }

    /// Symbol search with an optional per-symbol predicate (for example the
    /// Search Everywhere `Classes` tab keeping only class-like kinds).
    pub fn search_symbols_scoped_filtered(
        &self,
        query: &str,
        limit: usize,
        accept: impl Fn(&Path) -> bool,
        keep_symbol: impl Fn(&SymbolIndexEntry) -> bool,
        cancel: Option<&CancelToken>,
    ) -> Vec<SymbolIndexEntry> {
        if limit == 0 {
            return Vec::new();
        }
        let needle = query.trim().to_lowercase();
        let mut scored: Vec<(u8, &SymbolIndexEntry)> = Vec::new();
        let score = |symbol: &SymbolIndexEntry| -> Option<u8> {
            if needle.is_empty() {
                return Some(3);
            }
            query_name_rank(&needle, &symbol.name)
        };
        for symbols in self.symbols.values() {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                break;
            }
            for symbol in symbols {
                if !accept(&symbol.path) || !keep_symbol(symbol) {
                    continue;
                }
                if let Some(rank) = score(symbol) {
                    scored.push((rank, symbol));
                }
            }
        }
        if !cancel.is_some_and(CancelToken::is_cancelled) {
            for (path, symbols) in &self.lsp_symbols {
                if cancel.is_some_and(CancelToken::is_cancelled) {
                    break;
                }
                let syntax = self.symbols.get(path).map_or(&[][..], Vec::as_slice);
                for symbol in symbols {
                    if !accept(&symbol.path) || !keep_symbol(symbol) {
                        continue;
                    }
                    let duplicate = syntax.iter().any(|existing| {
                        existing.name == symbol.name
                            && existing.selection_range.start == symbol.selection_range.start
                    });
                    if duplicate {
                        continue;
                    }
                    if let Some(rank) = score(symbol) {
                        scored.push((rank, symbol));
                    }
                }
            }
        }
        scored.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| left.1.path.cmp(&right.1.path))
                .then_with(|| {
                    left.1
                        .selection_range
                        .start
                        .cmp(&right.1.selection_range.start)
                })
                .then_with(|| left.1.name.cmp(&right.1.name))
        });
        scored
            .into_iter()
            .take(limit)
            .map(|(_, symbol)| symbol.clone())
            .collect()
    }
}

impl FileIndex for IndexSnapshot {
    fn file_count(&self) -> usize {
        self.files.len()
    }

    fn files(&self) -> Vec<FileIndexEntry> {
        self.files.values().cloned().collect()
    }

    fn file(&self, path: &Path) -> Option<FileIndexEntry> {
        self.files.get(path).cloned()
    }

    fn search_files(&self, query: &str, limit: usize) -> Vec<FileIndexEntry> {
        self.search_files_scoped(query, limit, |_| true, None)
    }
}

impl TextIndex for IndexSnapshot {
    fn text_entry(&self, path: &Path) -> Option<TextIndexEntry> {
        self.texts.get(path).cloned()
    }

    fn search_text(&self, query: &str, limit: usize) -> Vec<TextSearchHit> {
        self.search_text_scoped(query, limit, |_| true, None)
    }
}

impl SymbolIndex for IndexSnapshot {
    fn symbol_count(&self) -> usize {
        IndexSnapshot::symbol_count(self)
    }

    fn symbols(&self, path: &Path) -> Vec<SymbolIndexEntry> {
        self.symbols_for(path)
    }

    fn search_symbols(&self, query: &str, limit: usize) -> Vec<SymbolIndexEntry> {
        self.search_symbols_scoped(query, limit, |_| true, None)
    }
}

/// 路径 → 文件类型 / 语言 / 语法的纯数据映射快照（可安全送进后台线程）。
///
/// 后台索引线程不能直接访问 `Rc<RefCell<_>>` 的注册表，因此在主线程把注册表拍平成不可变规则。
#[derive(Clone, Debug, Default)]
pub struct IndexPathTypes {
    rules: Vec<FileTypeDescriptor>,
    languages: BTreeMap<String, String>,
    syntax_languages: BTreeMap<String, String>,
}

/// 单条路径的解析结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPathType {
    pub file_type: FileType,
    pub language_id: Option<String>,
    pub syntax_language: Option<String>,
}

impl IndexPathTypes {
    pub fn from_registries(file_types: &FileTypeRegistry, languages: &LanguageRegistry) -> Self {
        let rules = file_types.ordered_descriptors();
        let mut language_map = BTreeMap::new();
        let mut syntax_map = BTreeMap::new();
        for descriptor in languages.descriptors() {
            for file_type_id in descriptor.all_file_type_ids() {
                let id = file_type_id.as_str().to_owned();
                language_map.insert(id.clone(), descriptor.id.clone());
                if let Some(syntax) = &descriptor.syntax_language {
                    syntax_map.insert(id, syntax.clone());
                } else {
                    syntax_map.remove(&id);
                }
            }
        }
        Self {
            rules,
            languages: language_map,
            syntax_languages: syntax_map,
        }
    }

    pub fn builtin() -> Self {
        Self::from_registries(&FileTypeRegistry::new(), &LanguageRegistry::new())
    }

    pub fn resolve(&self, path: &Path) -> ResolvedPathType {
        let matched = self
            .rules
            .iter()
            .rfind(|rule| rule.id != "unknown" && rule.matches_path(path));
        let Some(rule) = matched else {
            return ResolvedPathType {
                file_type: FileType::unknown(),
                language_id: None,
                syntax_language: None,
            };
        };
        ResolvedPathType {
            file_type: FileType::from_id(&rule.id),
            language_id: self.languages.get(&rule.id).cloned(),
            syntax_language: self.syntax_languages.get(&rule.id).cloned(),
        }
    }
}
