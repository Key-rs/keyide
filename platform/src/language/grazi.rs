//! Grazi 自然语言校对运行时（SET-9 B2）：平台内置英文语法/拼写诊断服务。
//!
//! 使用 `harper-core` 离线引擎，由 KeyIDE 自己的词法扫描提取注释、文档、字符串字面量
//! 或纯文本文档，再映射回原文件范围；不引入额外语法解析依赖。读取
//! `editor.grazi.checking_context` / `suppressed` / `rule_changes` 设置：
//! 检查位置与语言禁用、例外词/短语过滤、规则开关均真实生效。每条诊断附带替换建议和
//! “添加到例外”快速修复数据；设置页通过 [`grazi_rule_catalog`] 读取真实规则列表。

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

use harper_core::linting::{Lint, LintGroup, LintKind, Linter, StructuredConfig, Suggestion};
use harper_core::parsers::PlainEnglish;
use harper_core::spell::{FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect, DictWordMetadata, Document};
use serde_json::{Value, json};

use super::text::byte_offset_to_line_column;
use super::types::{
    CodeAction, Diagnostic, DiagnosticSeverity, DocumentSnapshot, FileEdit, LanguageCapabilities,
    LanguageFuture, LanguageService, LineColumn, TextDocumentSyncKind, TextEdit, TextRange,
    WorkspaceEdit,
};

mod dictionaries;

use dictionaries::{LoadedDictionaries, SpellingDictionaries};

pub const GRAZI_DIAGNOSTIC_SOURCE: &str = "Grazi";

/// 设置页规则列表的一项（来自 Harper `LintGroup` 的真实 linter 名称）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraziRuleInfo {
    pub id: String,
    pub enabled: bool,
}

/// Harper 当前随 `LintGroup::new_curated` 注册的全部规则。
///
/// 规则清单只取决于 `StructuredConfig::curated()`；不要为读取配置构造整个
/// `LintGroup`（构造全部 linter 在 debug 构建下需要数秒，设置页打开会被拖慢）。
pub fn grazi_rule_catalog() -> Vec<GraziRuleInfo> {
    static CATALOG: OnceLock<Vec<GraziRuleInfo>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            let config = StructuredConfig::curated()
                .to_flat_config()
                .unwrap_or_default();
            let Ok(Value::Object(map)) = serde_json::to_value(&config) else {
                return Vec::new();
            };
            let mut rules: Vec<GraziRuleInfo> = map
                .keys()
                .map(|id| GraziRuleInfo {
                    id: id.clone(),
                    enabled: config.is_rule_enabled(id),
                })
                .collect();
            rules.sort_by(|left, right| left.id.cmp(&right.id));
            rules
        })
        .clone()
}

#[derive(Clone, Debug, Default)]
struct CheckingContext {
    check_in_comments: bool,
    check_in_documentation: bool,
    check_in_string_literals: bool,
    disabled_languages: Vec<String>,
}

impl CheckingContext {
    fn from_value(value: Option<&Value>) -> Self {
        let Some(object) = value.and_then(Value::as_object) else {
            return Self {
                check_in_comments: true,
                check_in_documentation: true,
                check_in_string_literals: false,
                disabled_languages: Vec::new(),
            };
        };
        let flag =
            |key: &str, default: bool| object.get(key).and_then(Value::as_bool).unwrap_or(default);
        Self {
            check_in_comments: flag("check_in_comments", true),
            check_in_documentation: flag("check_in_documentation", true),
            check_in_string_literals: flag("check_in_string_literals", false),
            disabled_languages: string_list(object.get("disabled_languages")),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct RuleChanges {
    enabled: Vec<String>,
    disabled: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct LanguageSpec {
    line: Vec<String>,
    comment_directives: Vec<String>,
    block: Option<(String, String)>,
    strings: bool,
    whole_document: bool,
    aliases: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct GraziConfig {
    checking: CheckingContext,
    suppressed: Vec<String>,
    rules: RuleChanges,
    languages: BTreeMap<String, LanguageSpec>,
}

impl GraziConfig {
    fn from_value(value: &Value) -> Self {
        let context = value.get("checking_context");
        let suppressed: Vec<String> = string_list(value.get("suppressed"))
            .into_iter()
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect();
        let rule_changes = value.get("rule_changes");
        let rules = RuleChanges {
            enabled: string_list(rule_changes.and_then(|v| v.get("user_enabled_rules"))),
            disabled: string_list(rule_changes.and_then(|v| v.get("user_disabled_rules"))),
        };
        Self {
            checking: CheckingContext::from_value(context),
            suppressed,
            rules,
            languages: parse_languages(value.get("languages")),
        }
    }

    fn language_disabled(&self, language_id: &str) -> bool {
        let key = language_id.trim().to_ascii_lowercase();
        let mut aliases = vec![key.clone()];
        if let Some(spec) = self.languages.get(&key) {
            aliases.extend(spec.aliases.iter().map(|alias| alias.to_ascii_lowercase()));
        }
        self.checking.disabled_languages.iter().any(|item| {
            let normalized = item.trim().trim_start_matches('.').to_ascii_lowercase();
            let short = normalized.split_whitespace().next().unwrap_or(&normalized);
            aliases.iter().any(|alias| {
                alias.eq_ignore_ascii_case(&normalized) || alias.eq_ignore_ascii_case(short)
            })
        })
    }
}

fn parse_languages(value: Option<&Value>) -> BTreeMap<String, LanguageSpec> {
    let mut languages = BTreeMap::new();
    let Some(object) = value.and_then(Value::as_object) else {
        return languages;
    };
    for (id, entry) in object {
        let Some(object) = entry.as_object() else {
            continue;
        };
        let line = string_list(object.get("line"));
        let block = object
            .get("block")
            .and_then(Value::as_array)
            .filter(|items| items.len() == 2)
            .and_then(|items| {
                Some((
                    items.first()?.as_str()?.to_string(),
                    items.get(1)?.as_str()?.to_string(),
                ))
            });
        languages.insert(
            id.trim().to_ascii_lowercase(),
            LanguageSpec {
                line,
                comment_directives: string_list(object.get("comment_directives")),
                block,
                strings: object
                    .get("strings")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                whole_document: object
                    .get("whole_document")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                aliases: string_list(object.get("aliases")),
            },
        );
    }
    languages
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// 平台内置 Grazi 文档诊断服务（`LanguageService` 实现）。
#[derive(Clone)]
pub struct GraziLanguageService {
    inner: Arc<GraziInner>,
}

struct GraziInner {
    config: RwLock<GraziConfig>,
    spelling: SpellingDictionaries,
    documents: RwLock<BTreeMap<PathBuf, CachedDocument>>,
}

#[derive(Clone, Debug)]
struct CachedDocument {
    language_id: String,
    version: i64,
    text: String,
    diagnostics: Vec<Diagnostic>,
    findings: Vec<Finding>,
}

#[derive(Clone, Debug)]
struct Finding {
    range: Range<usize>,
    message: String,
    code: String,
    word: String,
    suggestions: Vec<FindingSuggestion>,
}

#[derive(Clone, Debug)]
struct FindingSuggestion {
    new_text: String,
    after: bool,
}

impl GraziLanguageService {
    /// 从校对设置与 `spelling` 词典配置构造服务。词典文件路径由调用方解析。
    pub fn new(config: &Value) -> Self {
        Self {
            inner: Arc::new(GraziInner {
                config: RwLock::new(GraziConfig::from_value(config)),
                spelling: SpellingDictionaries::new(config.get("spelling")),
                documents: RwLock::new(BTreeMap::new()),
            }),
        }
    }

    /// 直接检查一段文本（测试/诊断入口；不写文档缓存）。
    pub fn check_text(&self, language_id: &str, text: &str) -> Vec<Diagnostic> {
        self.inner.check_text(language_id, text).0
    }

    /// 返回当前真实生效的规则清单（合并 `rule_changes` 后）。
    pub fn rules(&self) -> Vec<GraziRuleInfo> {
        let config = self
            .inner
            .config
            .read()
            .map(|config| config.clone())
            .unwrap_or_default();
        grazi_rule_catalog()
            .into_iter()
            .map(|mut rule| {
                if config.rules.enabled.iter().any(|id| id == &rule.id) {
                    rule.enabled = true;
                }
                if config.rules.disabled.iter().any(|id| id == &rule.id) {
                    rule.enabled = false;
                }
                rule
            })
            .collect()
    }
}

impl LanguageService for GraziLanguageService {
    fn capabilities(&self) -> LanguageCapabilities {
        LanguageCapabilities {
            diagnostics: true,
            pull_diagnostics: true,
            code_actions: true,
            sync_kind: TextDocumentSyncKind::Full,
            ..Default::default()
        }
    }

    fn open_document(&self, document: DocumentSnapshot) {
        self.inner.cache_document(document);
    }

    fn change_document(&self, document: DocumentSnapshot) {
        self.inner.cache_document(document);
    }

    fn close_document(&self, path: &Path) {
        if let Ok(mut documents) = self.inner.documents.write() {
            documents.remove(path);
        }
    }

    fn diagnostic_snapshot(&self, path: &Path) -> Vec<Diagnostic> {
        self.inner
            .documents
            .read()
            .ok()
            .and_then(|documents| documents.get(path).map(|doc| doc.diagnostics.clone()))
            .unwrap_or_default()
    }

    fn pull_diagnostics(&self, path: &Path) -> LanguageFuture<Vec<Diagnostic>> {
        let inner = Arc::clone(&self.inner);
        let path = path.to_path_buf();
        Box::pin(async move { Ok(inner.compute_diagnostics(&path)) })
    }

    fn code_actions(&self, path: &Path, range: TextRange) -> LanguageFuture<Vec<CodeAction>> {
        let path = path.to_path_buf();
        let actions = self.inner.code_actions(&path, range);
        Box::pin(async move { Ok(actions) })
    }

    fn apply_code_action_data(&self, data: &str) {
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return;
        };
        let Some(word) = value.get("grazi_exception").and_then(Value::as_str) else {
            return;
        };
        let word = word.trim();
        if word.is_empty() {
            return;
        }
        if let Ok(mut config) = self.inner.config.write()
            && !config.suppressed.iter().any(|item| item == word)
        {
            config.suppressed.push(word.to_string());
        }
    }
}

impl GraziInner {
    fn cache_document(&self, document: DocumentSnapshot) {
        let Ok(mut documents) = self.documents.write() else {
            return;
        };
        let diagnostics = match documents.get_mut(&document.path) {
            Some(current) if current.version >= document.version => return,
            Some(current) => std::mem::take(&mut current.diagnostics),
            None => Vec::new(),
        };
        documents.insert(
            document.path,
            CachedDocument {
                language_id: document.language_id,
                version: document.version,
                text: document.text,
                diagnostics,
                findings: Vec::new(),
            },
        );
    }

    fn compute_diagnostics(&self, path: &Path) -> Vec<Diagnostic> {
        let Some((language_id, version, text)) = self.documents.read().ok().and_then(|documents| {
            documents
                .get(path)
                .map(|doc| (doc.language_id.clone(), doc.version, doc.text.clone()))
        }) else {
            return Vec::new();
        };
        let (diagnostics, findings) = self.check_text(&language_id, &text);
        if let Ok(mut documents) = self.documents.write()
            && let Some(document) = documents.get_mut(path)
        {
            if document.version == version
                && document.language_id == language_id
                && document.text == text
            {
                document.diagnostics = diagnostics.clone();
                document.findings = findings;
            } else {
                return document.diagnostics.clone();
            }
        }
        diagnostics
    }

    fn check_text(&self, language_id: &str, text: &str) -> (Vec<Diagnostic>, Vec<Finding>) {
        let config = self
            .config
            .read()
            .map(|config| config.clone())
            .unwrap_or_default();
        if config.language_disabled(language_id) {
            return (Vec::new(), Vec::new());
        }
        let Some(spec) = config
            .languages
            .get(&language_id.trim().to_ascii_lowercase())
            .cloned()
        else {
            return (Vec::new(), Vec::new());
        };
        let segments = extract_segments(&spec, text, &config.checking);
        if segments.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let spelling = self.spelling.load();
        let dictionary = build_dictionary(&config.suppressed, spelling);
        let mut linter = LintGroup::new_curated(Arc::clone(&dictionary), Dialect::American);
        for rule in &config.rules.disabled {
            if linter.config.has_rule(rule) {
                linter.config.set_rule_enabled(rule, false);
            }
        }
        for rule in &config.rules.enabled {
            if linter.config.has_rule(rule) {
                linter.config.set_rule_enabled(rule, true);
            }
        }
        let line_starts = line_starts(text);
        let mut diagnostics = Vec::new();
        let mut findings = Vec::new();
        for segment in segments {
            let fragment = &text[segment.start..segment.end];
            let mut char_offsets: Vec<usize> =
                fragment.char_indices().map(|(index, _)| index).collect();
            char_offsets.push(fragment.len());
            let document = Document::new(fragment, &PlainEnglish, &*dictionary);
            for lint in linter.lint(&document) {
                let Some(finding) = finding_from_lint(
                    text,
                    segment.start,
                    &char_offsets,
                    &lint,
                    &config.suppressed,
                ) else {
                    continue;
                };
                if lint.lint_kind == LintKind::Spelling
                    && spelling.accepts_hunspell(text[finding.range.clone()].trim())
                {
                    continue;
                }
                let start = line_column_at(text, &line_starts, finding.range.start);
                let mut end = line_column_at(text, &line_starts, finding.range.end);
                if end <= start {
                    end = LineColumn::new(start.line, start.character.saturating_add(1));
                }
                diagnostics.push(Diagnostic {
                    range: TextRange::new(start, end),
                    severity: DiagnosticSeverity::Warning,
                    message: finding.message.clone(),
                    source: Some(GRAZI_DIAGNOSTIC_SOURCE.to_string()),
                    code: Some(finding.code.clone()),
                });
                findings.push(finding);
            }
        }
        diagnostics.sort_by(|left, right| {
            (
                left.range.start.line,
                left.range.start.character,
                &left.code,
                &left.message,
            )
                .cmp(&(
                    right.range.start.line,
                    right.range.start.character,
                    &right.code,
                    &right.message,
                ))
        });
        diagnostics.dedup_by(|left, right| {
            left.range == right.range && left.message == right.message && left.code == right.code
        });
        let diagnostics_ranges: Vec<TextRange> = diagnostics.iter().map(|d| d.range).collect();
        findings.retain(|finding| {
            let range = TextRange::new(
                line_column_at(text, &line_starts, finding.range.start),
                line_column_at(text, &line_starts, finding.range.end),
            );
            diagnostics_ranges.contains(&range)
        });
        findings.sort_by_key(|finding| finding.range.start);
        findings.dedup_by(|left, right| left.range == right.range && left.message == right.message);
        (diagnostics, findings)
    }

    fn code_actions(&self, path: &Path, range: TextRange) -> Vec<CodeAction> {
        let Ok(documents) = self.documents.read() else {
            return Vec::new();
        };
        let Some(document) = documents.get(path) else {
            return Vec::new();
        };
        let text = &document.text;
        let range_start = line_column_to_byte(text, range.start);
        let range_end = line_column_to_byte(text, range.end);
        let mut actions = Vec::new();
        for finding in &document.findings {
            if finding.range.end < range_start || finding.range.start > range_end {
                continue;
            }
            let start = byte_offset_to_line_column(text, finding.range.start);
            let end = byte_offset_to_line_column(text, finding.range.end);
            for suggestion in &finding.suggestions {
                let edit_range = if suggestion.after {
                    TextRange::new(end, end)
                } else {
                    TextRange::new(start, end)
                };
                let title = if suggestion.new_text.is_empty() {
                    "删除".to_string()
                } else if suggestion.after {
                    format!("在后方插入 “{}”", suggestion.new_text)
                } else {
                    format!("替换为 “{}”", suggestion.new_text)
                };
                let mut edit = FileEdit::new(
                    path,
                    vec![TextEdit {
                        range: edit_range,
                        new_text: suggestion.new_text.clone(),
                    }],
                );
                edit.version = Some(document.version);
                actions.push(CodeAction {
                    title,
                    kind: Some("quickfix".to_string()),
                    workspace_edit: Some(WorkspaceEdit {
                        changes: vec![edit],
                    }),
                    disabled_reason: None,
                    is_preferred: true,
                    data: None,
                });
            }
            if !finding.word.is_empty() {
                actions.push(CodeAction {
                    title: format!("将 “{}” 添加到例外", finding.word),
                    kind: Some("quickfix".to_string()),
                    workspace_edit: None,
                    disabled_reason: None,
                    is_preferred: false,
                    data: Some(json!({ "grazi_exception": finding.word }).to_string()),
                });
            }
        }
        actions
    }
}

fn build_dictionary(suppressed: &[String], spelling: &LoadedDictionaries) -> Arc<MergedDictionary> {
    let mut merged = MergedDictionary::new();
    merged.add_dictionary(FstDictionary::curated());
    if let Some(words) = &spelling.words {
        merged.add_dictionary(words.clone());
    }
    if !suppressed.is_empty() {
        let mut words = MutableDictionary::new();
        for word in suppressed {
            words.append_word_str(word, DictWordMetadata::default());
        }
        merged.add_dictionary(Arc::new(words));
    }
    Arc::new(merged)
}

fn finding_from_lint(
    full: &str,
    fragment_offset: usize,
    char_offsets: &[usize],
    lint: &Lint,
    suppressed: &[String],
) -> Option<Finding> {
    if lint.span.start >= lint.span.end || lint.span.end >= char_offsets.len() {
        return None;
    }
    let start = fragment_offset + char_offsets[lint.span.start];
    let end = fragment_offset + char_offsets[lint.span.end];
    if start >= end || end > full.len() {
        return None;
    }
    let trimmed = full[start..end].trim();
    if trimmed.is_empty() || is_suppressed(trimmed, suppressed) {
        return None;
    }
    let word = first_word(trimmed).unwrap_or_else(|| trimmed.to_string());
    if is_suppressed(&word, suppressed) {
        return None;
    }
    let suggestions = lint
        .suggestions
        .iter()
        .filter_map(suggestion_to_finding)
        .collect();
    Some(Finding {
        range: start..end,
        message: lint.message.clone(),
        code: lint.lint_kind.to_string_key(),
        word,
        suggestions,
    })
}

fn suggestion_to_finding(suggestion: &Suggestion) -> Option<FindingSuggestion> {
    match suggestion {
        Suggestion::ReplaceWith(chars) => Some(FindingSuggestion {
            new_text: chars.iter().collect(),
            after: false,
        }),
        Suggestion::InsertAfter(chars) => Some(FindingSuggestion {
            new_text: chars.iter().collect(),
            after: true,
        }),
        Suggestion::Remove => Some(FindingSuggestion {
            new_text: String::new(),
            after: false,
        }),
    }
}

fn is_suppressed(matched: &str, suppressed: &[String]) -> bool {
    let lower = matched.to_ascii_lowercase();
    suppressed.iter().any(|entry| {
        let entry = entry.trim().to_ascii_lowercase();
        if entry.is_empty() {
            return false;
        }
        // Exact word, complete multi-word phrase, or any word of a suppressed phrase.
        lower == entry
            || lower
                .split(|c: char| !c.is_alphanumeric() && c != '\'')
                .any(|word| word == entry || entry.split_whitespace().any(|part| part == word))
            || lower.contains(&entry)
    })
}

fn first_word(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .find(|part| !part.is_empty())
        .map(str::to_string)
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(
        text.bytes()
            .enumerate()
            .filter_map(|(index, byte)| (byte == b'\n').then_some(index + 1)),
    );
    starts
}

fn line_column_at(text: &str, line_starts: &[usize], offset: usize) -> LineColumn {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let line_index = line_starts
        .partition_point(|start| *start <= offset)
        .saturating_sub(1);
    let line_start = line_starts[line_index];
    let character = text[line_start..offset]
        .chars()
        .map(|ch| ch.len_utf16() as u32)
        .sum();
    LineColumn::new(line_index as u32, character)
}

fn line_column_to_byte(text: &str, position: LineColumn) -> usize {
    let mut line = 0u32;
    let mut column = 0u32;
    for (byte, ch) in text.char_indices() {
        if line == position.line && column >= position.character {
            return byte;
        }
        if ch == '\n' {
            if line == position.line {
                return byte;
            }
            line += 1;
            column = 0;
        } else {
            column += 1;
        }
    }
    text.len()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SegmentKind {
    Comment,
    Documentation,
    StringLiteral,
    WholeDocument,
}

#[derive(Clone, Debug)]
struct Segment {
    start: usize,
    end: usize,
    #[allow(dead_code)]
    kind: SegmentKind,
}

fn extract_segments(spec: &LanguageSpec, text: &str, checking: &CheckingContext) -> Vec<Segment> {
    if spec.whole_document {
        let enabled = checking.check_in_documentation || checking.check_in_comments;
        return enabled
            .then_some(Segment {
                start: 0,
                end: text.len(),
                kind: SegmentKind::WholeDocument,
            })
            .into_iter()
            .collect();
    }
    if spec.line.is_empty() && spec.block.is_none() && !spec.strings {
        return Vec::new();
    }
    if !checking.check_in_comments
        && !checking.check_in_documentation
        && !checking.check_in_string_literals
    {
        return Vec::new();
    }
    scan_segments(text, spec, checking)
}

fn scan_segments(text: &str, spec: &LanguageSpec, checking: &CheckingContext) -> Vec<Segment> {
    let bytes = text.as_bytes();
    let mut segments = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        // Line comments.
        if let Some(marker) = spec
            .line
            .iter()
            .find(|marker| text[index..].starts_with(marker.as_str()))
        {
            let content_start = index + marker.len();
            let mut end = content_start;
            while end < bytes.len() && bytes[end] != b'\n' {
                end += 1;
            }
            let is_doc = marker == "//"
                && (text[index..].starts_with("///") || text[index..].starts_with("//!"));
            let enabled = if is_doc {
                checking.check_in_documentation
            } else {
                checking.check_in_comments
            };
            if enabled {
                let trimmed = trim_segment(text, content_start, end);
                if trimmed.start < trimmed.end
                    && !spec
                        .comment_directives
                        .iter()
                        .any(|prefix| text[trimmed.clone()].starts_with(prefix))
                {
                    segments.push(Segment {
                        start: trimmed.start,
                        end: trimmed.end,
                        kind: if is_doc {
                            SegmentKind::Documentation
                        } else {
                            SegmentKind::Comment
                        },
                    });
                }
            }
            index = end;
            continue;
        }
        // Block comments.
        if let Some((open, close)) = spec.block.as_ref()
            && text[index..].starts_with(open.as_str())
        {
            let content_start = index + open.len();
            let Some(relative_end) = text[content_start..].find(close.as_str()) else {
                break;
            };
            let content_end = content_start + relative_end;
            let is_doc = text[index..].starts_with("/**") || open == "<!--";
            let enabled = if is_doc {
                checking.check_in_documentation
            } else {
                checking.check_in_comments
            };
            if enabled {
                let trimmed = trim_segment(text, content_start, content_end);
                if trimmed.start < trimmed.end {
                    segments.push(Segment {
                        start: trimmed.start,
                        end: trimmed.end,
                        kind: if is_doc {
                            SegmentKind::Documentation
                        } else {
                            SegmentKind::Comment
                        },
                    });
                }
            }
            index = content_end + close.len();
            continue;
        }
        // String literals.
        if spec.strings
            && checking.check_in_string_literals
            && matches!(bytes[index], b'"' | b'\'' | b'`')
        {
            let quote = bytes[index];
            let content_start = index + 1;
            let mut position = content_start;
            while position < bytes.len() {
                match bytes[position] {
                    b'\\' => position += 2,
                    byte if byte == quote => break,
                    b'\n' if quote != b'`' => break,
                    _ => position += 1,
                }
            }
            let content_end = position.min(bytes.len());
            let trimmed = trim_segment(text, content_start, content_end);
            if trimmed.start < trimmed.end {
                segments.push(Segment {
                    start: trimmed.start,
                    end: trimmed.end,
                    kind: SegmentKind::StringLiteral,
                });
            }
            index = if content_end < bytes.len() && bytes[content_end] == quote {
                content_end + 1
            } else {
                content_end
            };
            continue;
        }
        // Advance by one UTF-8 character.
        let ch = text[index..].chars().next().unwrap_or('\0');
        index += ch.len_utf8();
    }
    segments
}

fn trim_segment(text: &str, start: usize, end: usize) -> Range<usize> {
    if start >= end || end > text.len() {
        return start..start;
    }
    let slice = &text[start..end];
    let leading = slice
        .char_indices()
        .find(|(_, ch)| !ch.is_whitespace() && *ch != '*' && *ch != '/' && *ch != '!')
        .map(|(index, _)| index)
        .unwrap_or(slice.len());
    let trailing = slice
        .char_indices()
        .rev()
        .find(|(_, ch)| !ch.is_whitespace())
        .map(|(index, ch)| index + ch.len_utf8())
        .unwrap_or(leading)
        .max(leading);
    let trimmed_start = start + leading;
    let trimmed_end = (start + trailing).min(end).max(trimmed_start);
    trimmed_start..trimmed_end
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;

    fn default_config() -> Value {
        json!({
            "checking_context": {
                "check_in_comments": true,
                "check_in_documentation": true,
                "check_in_string_literals": false,
                "disabled_languages": []
            },
            "suppressed": [],
            "rule_changes": {
                "user_enabled_rules": [],
                "user_disabled_rules": []
            },
            "languages": {
                "code": {
                    "line": ["//"],
                    "block": ["/*", "*/"],
                    "strings": true,
                    "aliases": ["Code"]
                },
                "doc": {
                    "whole_document": true,
                    "aliases": ["Doc"]
                }
            }
        })
    }

    #[test]
    fn comments_get_real_harper_diagnostics_and_clean_text_is_quiet() {
        let service = GraziLanguageService::new(&default_config());
        let diagnostics = service.check_text("code", "// This is an test.\nfn main() {}\n");
        assert!(!diagnostics.is_empty(), "应检查注释里的英文语法");
        assert!(
            diagnostics
                .iter()
                .all(|diag| diag.source.as_deref() == Some(GRAZI_DIAGNOSTIC_SOURCE))
        );
        assert!(
            diagnostics.iter().all(|diag| diag.range.start.line == 0),
            "{diagnostics:?}"
        );
        assert!(
            service
                .check_text("code", "// This is a test.\nfn main() {}\n")
                .is_empty()
        );
        assert!(service.check_text("code", "fn main() {}\n").is_empty());
    }

    #[test]
    fn context_flags_and_language_disable_control_extraction() {
        let mut config = default_config();
        config["checking_context"]["check_in_comments"] = json!(false);
        let service = GraziLanguageService::new(&config);
        assert!(
            service
                .check_text("code", "// This is an test.\n")
                .is_empty()
        );

        config["checking_context"]["check_in_comments"] = json!(true);
        config["checking_context"]["disabled_languages"] = json!(["Doc"]);
        let service = GraziLanguageService::new(&config);
        assert!(
            service
                .check_text("markdown", "This is an test.\n")
                .is_empty()
        );
        assert!(
            !service
                .check_text("code", "// This is an test.\n")
                .is_empty()
        );

        let mut strings = default_config();
        strings["checking_context"]["check_in_string_literals"] = json!(true);
        let service = GraziLanguageService::new(&strings);
        let diagnostics =
            service.check_text("code", "fn main() { let _ = \"This is an test\"; }\n");
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn comment_directives_do_not_produce_spelling_warnings() {
        let mut config = default_config();
        config["languages"]["config"] = json!({
            "line": ["#"],
            "comment_directives": ["yaml-language-server:"],
        });
        let diagnostics = GraziLanguageService::new(&config).check_text(
            "config",
            "# yaml-language-server: $schema=./local.schema.json\n# This is an test.\n",
        );
        assert!(!diagnostics.is_empty());
        assert!(diagnostics.iter().all(|d| d.range.start.line == 1));
    }

    #[test]
    fn suppressed_exceptions_filter_lints_and_are_added_as_dictionary_words() {
        let mut config = default_config();
        config["suppressed"] = json!(["an test"]);
        let service = GraziLanguageService::new(&config);
        assert!(
            service
                .check_text("code", "// This is an test.\n")
                .is_empty()
        );

        config["suppressed"] = json!([]);
        let service = GraziLanguageService::new(&config);
        assert!(
            !service
                .check_text("code", "// This is an test.\n")
                .is_empty()
        );
        service.open_document(DocumentSnapshot::new(
            PathBuf::from("a.code"),
            "code",
            1,
            "// This is an test.\n",
        ));
        service.apply_code_action_data(r#"{"grazi_exception":"an test"}"#);
        let diagnostics = block_on(service.pull_diagnostics(Path::new("a.code"))).unwrap();
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn spelling_dictionaries_recognize_words_and_hunspell_affixes_without_disabling_grammar() {
        let dir = tempfile::tempdir().unwrap();
        let words = dir.path().join("words.txt");
        let dic = dir.path().join("custom.dic");
        std::fs::write(&words, "\u{feff}# vocabulary\nzorbix\n").unwrap();
        std::fs::write(&dic, "1\nsnarfle/S\n").unwrap();
        std::fs::write(
            dic.with_extension("aff"),
            "SET UTF-8\nSFX S Y 1\nSFX S 0 s .\n",
        )
        .unwrap();
        let text = "Zorbix, quorblax, frobnox, and snarfles. This is an test.";
        let misspellings = |service: &GraziLanguageService| {
            service
                .check_text("doc", text)
                .into_iter()
                .filter(|d| d.code.as_deref() == Some("Spelling"))
                .map(|d| {
                    text[d.range.start.character as usize..d.range.end.character as usize]
                        .to_owned()
                })
                .collect::<Vec<_>>()
        };

        let mut config = default_config();
        assert_eq!(
            misspellings(&GraziLanguageService::new(&config)),
            ["Zorbix", "quorblax", "frobnox", "snarfles"]
        );
        config["spelling"] = json!({
            "application_words": ["quorblax"],
            "project_words": ["frobnox"],
            "custom_dictionaries": [dir.path().join("missing.txt"), words, dic]
        });
        let service = GraziLanguageService::new(&config);
        assert!(misspellings(&service).is_empty());
        assert!(
            service
                .check_text("doc", text)
                .iter()
                .any(|d| d.range.start.character >= 41),
            "an test still gets a grammar diagnostic"
        );
    }

    #[test]
    fn rule_catalog_is_real_and_rule_changes_are_applied() {
        let rules = grazi_rule_catalog();
        assert!(rules.len() > 50, "Harper 应提供真实规则集: {}", rules.len());
        assert!(rules.iter().any(|rule| rule.id == "RepeatedWords"));
        let mut config = default_config();
        config["rule_changes"]["user_disabled_rules"] = json!(["RepeatedWords"]);
        let service = GraziLanguageService::new(&config);
        assert!(
            !service
                .rules()
                .into_iter()
                .find(|rule| rule.id == "RepeatedWords")
                .expect("rule")
                .enabled
        );
        let diagnostics = service.check_text("code", "// the the test\n");
        assert!(
            diagnostics
                .iter()
                .all(|diag| diag.code.as_deref() != Some("Repetition")),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn code_actions_include_replacements_and_exception_quick_fix() {
        let service = GraziLanguageService::new(&default_config());
        let path = PathBuf::from("a.code");
        let text = "// This is an test.\n";
        service.open_document(DocumentSnapshot::new(path.clone(), "code", 1, text));
        let diagnostics = block_on(service.pull_diagnostics(&path)).unwrap();
        assert!(!diagnostics.is_empty());
        let range = diagnostics[0].range;
        let actions = block_on(service.code_actions(&path, range)).unwrap();
        assert!(actions.iter().any(|action| action.data.is_some()));
        assert!(actions.iter().any(|action| {
            action.workspace_edit.as_ref().is_some_and(|edit| {
                edit.changes.iter().any(|change| {
                    change.path == path && change.version == Some(1) && !change.edits.is_empty()
                })
            })
        }));
        let exception = actions
            .iter()
            .find(|action| action.data.is_some())
            .expect("exception action");
        assert!(exception.title.contains("添加到例外"));
        let data: Value = serde_json::from_str(exception.data.as_deref().unwrap()).unwrap();
        assert!(data["grazi_exception"].as_str().is_some());
    }
}
