//! JSON Schema 文档校验（SET-9）：平台内置的本地语言服务。
//!
//! 供产品经 [`LanguageRuntimeOptions`](keyide_ui 语言运行时) 注入；服务读取项目设置中的
//! `language.json-schema.mappings` 值（由产品传入原始 JSON），按 File / Pattern / Directory
//! 匹配当前 `.json` 文档，并读取本地 `schema_path` 做离线校验。`http://` / `https://`
//! 远程 schema 不发起网络请求；未映射、缺文件或损坏 schema 不产生诊断（不伪造结果）。
//!
//! 支持的 JSON Schema 关键字子集（Draft 4/6/7/2019-09/2020-12 的常用部分）：
//! `$ref`（本地指针与 `definitions`/`$defs`）、布尔 schema、`type`、`enum`、`const`、
//! `minimum`/`maximum`/`exclusiveMinimum`/`exclusiveMaximum`/`multipleOf`、
//! `minLength`/`maxLength`/`pattern`、`items`/`prefixItems`/`additionalItems`、
//! `minItems`/`maxItems`/`uniqueItems`/`contains`、`properties`/`patternProperties`/
//! `additionalProperties`/`required`/`minProperties`/`maxProperties`/`propertyNames`、
//! `dependencies`、`allOf`/`anyOf`/`oneOf`/`not`/`if`/`then`/`else`。未列出的关键字
//! 按 JSON Schema 注解语义忽略；不支持跨文件/远程 `$ref` 与 `format` 断言。
//!
//! JSON 语法错误始终报告（所有 `.json` 文档）；Schema 违规仅在有匹配映射时报告。
//! 诊断位置来自轻量语法扫描器，精确到属性值/数组项范围；消息为面向中文界面的简短说明。

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use serde_json::Value;

use super::text::byte_offset_to_line_column;
use super::types::{
    Diagnostic, DiagnosticSeverity, DocumentSnapshot, LanguageCapabilities, LanguageFuture,
    LanguageService, LineColumn, TextDocumentSyncKind, TextRange,
};

pub const JSON_SCHEMA_DIAGNOSTIC_SOURCE: &str = "JSON Schema";
const MAX_SCHEMA_DEPTH: usize = 64;

/// 平台内置的 JSON Schema 文档校验服务（`LanguageService` 实现）。
#[derive(Clone)]
pub struct JsonSchemaLanguageService {
    inner: Arc<JsonSchemaServiceInner>,
}

struct JsonSchemaServiceInner {
    root: Option<PathBuf>,
    mappings: Vec<MappingRule>,
    documents: RwLock<BTreeMap<PathBuf, CachedDocument>>,
    schemas: RwLock<BTreeMap<PathBuf, CachedSchema>>,
}

#[derive(Clone, Debug)]
struct CachedDocument {
    text: String,
    #[allow(dead_code)]
    version: i64,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Clone)]
struct CachedSchema {
    modified: Option<SystemTime>,
    schema: Option<Arc<Value>>,
}

#[derive(Clone, Debug)]
struct MappingRule {
    schema_path: String,
    patterns: Vec<PatternRule>,
}

#[derive(Clone, Debug)]
struct PatternRule {
    path: String,
    kind: PatternKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PatternKind {
    File,
    Pattern,
    Directory,
}

impl JsonSchemaLanguageService {
    /// 从设置值构造服务。`mappings` 期望是 `language.json-schema.mappings` 的数组；
    /// 非法/不完整条目会被忽略。
    pub fn new(root: Option<PathBuf>, mappings: &Value) -> Self {
        let root = root.filter(|path| !path.as_os_str().is_empty());
        Self {
            inner: Arc::new(JsonSchemaServiceInner {
                root,
                mappings: parse_mappings(mappings),
                documents: RwLock::new(BTreeMap::new()),
                schemas: RwLock::new(BTreeMap::new()),
            }),
        }
    }

    /// 直接对一段 JSON 文本做映射匹配与校验（测试/诊断入口，不写文档缓存）。
    pub fn validate_document(&self, path: &Path, text: &str) -> Vec<Diagnostic> {
        self.inner.validate_document(path, text)
    }
}

impl LanguageService for JsonSchemaLanguageService {
    fn capabilities(&self) -> LanguageCapabilities {
        LanguageCapabilities {
            diagnostics: true,
            pull_diagnostics: true,
            sync_kind: TextDocumentSyncKind::Full,
            ..Default::default()
        }
    }

    fn open_document(&self, document: DocumentSnapshot) {
        self.inner.cache_document(&document);
    }

    fn change_document(&self, document: DocumentSnapshot) {
        self.inner.cache_document(&document);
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
        let service = self.clone();
        let path = path.to_path_buf();
        Box::pin(async move { Ok(service.inner.compute_diagnostics(&path)) })
    }
}

impl JsonSchemaServiceInner {
    fn cache_document(&self, document: &DocumentSnapshot) {
        let diagnostics = self
            .documents
            .read()
            .ok()
            .and_then(|documents| {
                documents
                    .get(&document.path)
                    .map(|doc| doc.diagnostics.clone())
            })
            .unwrap_or_default();
        if let Ok(mut documents) = self.documents.write() {
            documents.insert(
                document.path.clone(),
                CachedDocument {
                    text: document.text.clone(),
                    version: document.version,
                    diagnostics,
                },
            );
        }
    }

    fn compute_diagnostics(&self, path: &Path) -> Vec<Diagnostic> {
        if !is_json_path(path) {
            return Vec::new();
        }
        let text = self
            .documents
            .read()
            .ok()
            .and_then(|documents| documents.get(path).map(|doc| doc.text.clone()))
            .or_else(|| std::fs::read_to_string(path).ok());
        let Some(text) = text else {
            return Vec::new();
        };
        let diagnostics = self.validate_document(path, &text);
        if let Ok(mut documents) = self.documents.write()
            && let Some(document) = documents.get_mut(path)
        {
            document.diagnostics = diagnostics.clone();
        }
        diagnostics
    }

    fn validate_document(&self, path: &Path, text: &str) -> Vec<Diagnostic> {
        let value = match serde_json::from_str::<Value>(text) {
            Ok(value) => value,
            Err(error) => return vec![syntax_diagnostic(&error)],
        };
        let Some(mapping) = self.matching_mapping(path) else {
            return Vec::new();
        };
        let Some(schema) = self.load_schema(&mapping.schema_path) else {
            return Vec::new();
        };
        let spans = SpanTree::parse(text).unwrap_or(SpanTree {
            span: 0..text.len(),
            kind: SpanKind::Scalar,
        });
        let mut issues = Vec::new();
        validate_value(
            &value,
            &spans,
            schema.as_ref(),
            schema.as_ref(),
            &mut issues,
            0,
        );
        let mut diagnostics: Vec<Diagnostic> = issues
            .into_iter()
            .map(|issue| issue_to_diagnostic(text, issue))
            .collect();
        diagnostics.sort_by(|left, right| {
            (
                left.range.start.line,
                left.range.start.character,
                &left.message,
            )
                .cmp(&(
                    right.range.start.line,
                    right.range.start.character,
                    &right.message,
                ))
        });
        diagnostics.dedup_by(|left, right| {
            left.range == right.range && left.message == right.message && left.code == right.code
        });
        diagnostics
    }

    fn matching_mapping(&self, path: &Path) -> Option<&MappingRule> {
        let normalized_abs = normalize_path_text(&path.to_string_lossy());
        let file_rel = self
            .root
            .as_deref()
            .and_then(|root| path.strip_prefix(root).ok())
            .map(|relative| normalize_path_text(&relative.to_string_lossy()));
        let file_name = path.file_name().and_then(|name| name.to_str())?;

        let mut best: Option<(u8, usize, usize)> = None;
        for (index, mapping) in self.mappings.iter().enumerate() {
            let Some((priority, specificity)) = mapping
                .patterns
                .iter()
                .filter_map(|pattern| {
                    pattern_match(pattern, &normalized_abs, file_rel.as_deref(), file_name)
                })
                .max_by_key(|(priority, specificity)| {
                    // lower priority number wins; within same priority longer path wins
                    (u8::MAX - *priority, *specificity)
                })
            else {
                continue;
            };
            let candidate = (priority, specificity, index);
            let better = match best {
                None => true,
                Some(current) => {
                    priority < current.0
                        || (priority == current.0 && specificity > current.1)
                        || (priority == current.0 && specificity == current.1 && index < current.2)
                }
            };
            if better {
                best = Some(candidate);
            }
        }
        best.map(|(_, _, index)| &self.mappings[index])
    }

    fn load_schema(&self, schema_path: &str) -> Option<Arc<Value>> {
        if is_remote_path(schema_path) {
            return None;
        }
        let raw = Path::new(schema_path);
        let resolved = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            self.root.as_ref()?.join(raw)
        };
        let modified = std::fs::metadata(&resolved)
            .ok()
            .and_then(|metadata| metadata.modified().ok());
        if let Ok(cache) = self.schemas.read()
            && let Some(cached) = cache.get(&resolved)
            && cached.modified == modified
        {
            return cached.schema.clone();
        }
        let schema = std::fs::read_to_string(&resolved)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .map(Arc::new);
        if let Ok(mut cache) = self.schemas.write() {
            cache.insert(
                resolved,
                CachedSchema {
                    modified,
                    schema: schema.clone(),
                },
            );
        }
        schema
    }
}

fn is_json_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
}

fn parse_mappings(value: &Value) -> Vec<MappingRule> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut mappings = Vec::new();
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(schema_path) = object
            .get("schema_path")
            .and_then(Value::as_str)
            .map(normalize_path_text)
            .filter(|path| !path.is_empty())
        else {
            continue;
        };
        let Some(patterns) = object.get("patterns").and_then(Value::as_array) else {
            continue;
        };
        let patterns: Vec<PatternRule> = patterns
            .iter()
            .filter_map(|pattern| {
                let object = pattern.as_object()?;
                let path = object
                    .get("path")
                    .and_then(Value::as_str)
                    .map(normalize_path_text)
                    .unwrap_or_default();
                let kind = match object.get("kind").and_then(Value::as_str)? {
                    "File" => PatternKind::File,
                    "Pattern" => PatternKind::Pattern,
                    "Directory" => PatternKind::Directory,
                    _ => return None,
                };
                if kind != PatternKind::Directory && path.is_empty() {
                    return None;
                }
                Some(PatternRule { path, kind })
            })
            .collect();
        if patterns.is_empty() {
            continue;
        }
        mappings.push(MappingRule {
            schema_path,
            patterns,
        });
    }
    mappings
}

fn pattern_match(
    pattern: &PatternRule,
    file_abs: &str,
    file_rel: Option<&str>,
    file_name: &str,
) -> Option<(u8, usize)> {
    let absolute = is_absolute_pattern(&pattern.path);
    match pattern.kind {
        PatternKind::File => {
            let matched = if absolute {
                file_abs == pattern.path
            } else {
                file_rel.is_some_and(|relative| relative == pattern.path)
            };
            matched.then_some((0, pattern.path.len()))
        }
        PatternKind::Pattern => {
            if pattern.path.is_empty() {
                return None;
            }
            let target = if pattern.path.contains('/') {
                file_rel?
            } else {
                file_name
            };
            glob_match(&pattern.path, target).then_some((1, pattern.path.len()))
        }
        PatternKind::Directory => {
            if pattern.path.is_empty() || pattern.path == "." {
                return file_rel.map(|_| (2, 0));
            }
            if absolute {
                let matched = path_is_same_or_descendant(file_abs, &pattern.path);
                matched.then_some((2, pattern.path.len()))
            } else {
                let relative = file_rel?;
                path_is_same_or_descendant(relative, &pattern.path)
                    .then_some((2, pattern.path.len()))
            }
        }
    }
}

fn path_is_same_or_descendant(path: &str, directory: &str) -> bool {
    path == directory
        || path
            .strip_prefix(directory)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut pattern_index, mut text_index) = (0usize, 0usize);
    let mut star_index: Option<usize> = None;
    let mut star_text_index = 0usize;
    while text_index < text.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == '?' || pattern[pattern_index] == text[text_index])
        {
            pattern_index += 1;
            text_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
            star_index = Some(pattern_index);
            pattern_index += 1;
            star_text_index = text_index;
        } else if let Some(star) = star_index {
            pattern_index = star + 1;
            star_text_index += 1;
            text_index = star_text_index;
        } else {
            return false;
        }
    }
    while pattern_index < pattern.len() && pattern[pattern_index] == '*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

fn normalize_path_text(raw: &str) -> String {
    let mut normalized = raw.trim().replace('\\', "/");
    while normalized.starts_with("./") {
        normalized.drain(..2);
    }
    while normalized.len() > 1
        && normalized.ends_with('/')
        && normalized != "/"
        && !is_drive_root(&normalized)
    {
        normalized.pop();
    }
    normalized
}

fn is_drive_root(path: &str) -> bool {
    path.len() == 3
        && path.as_bytes()[1] == b':'
        && path.as_bytes()[2] == b'/'
        && path.as_bytes()[0].is_ascii_alphabetic()
}

fn is_absolute_pattern(path: &str) -> bool {
    path.starts_with('/')
        || (path.len() >= 3
            && path.as_bytes()[0].is_ascii_alphabetic()
            && path.as_bytes()[1] == b':'
            && path.as_bytes()[2] == b'/')
}

fn is_remote_path(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

// ---------------------------------------------------------------------------
// JSON syntax / schema validation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Issue {
    span: Range<usize>,
    message: String,
    code: &'static str,
}

fn syntax_diagnostic(error: &serde_json::Error) -> Diagnostic {
    let line = error.line().saturating_sub(1) as u32;
    let character = error.column().saturating_sub(1) as u32;
    let start = LineColumn::new(line, character);
    let end = LineColumn::new(line, character.saturating_add(1));
    Diagnostic {
        range: TextRange::new(start, end),
        severity: DiagnosticSeverity::Error,
        message: format!("JSON 语法错误: {error}"),
        source: Some(JSON_SCHEMA_DIAGNOSTIC_SOURCE.to_string()),
        code: Some("syntax".to_string()),
    }
}

fn issue_to_diagnostic(text: &str, issue: Issue) -> Diagnostic {
    let start = byte_offset_to_line_column(text, issue.span.start.min(text.len()));
    let mut end = byte_offset_to_line_column(text, issue.span.end.min(text.len()));
    if end <= start {
        end = LineColumn::new(start.line, start.character.saturating_add(1));
    }
    Diagnostic {
        range: TextRange::new(start, end),
        severity: DiagnosticSeverity::Error,
        message: issue.message,
        source: Some(JSON_SCHEMA_DIAGNOSTIC_SOURCE.to_string()),
        code: Some(issue.code.to_string()),
    }
}

fn push_issue(
    issues: &mut Vec<Issue>,
    span: &Range<usize>,
    message: impl Into<String>,
    code: &'static str,
) {
    issues.push(Issue {
        span: span.clone(),
        message: message.into(),
        code,
    });
}

fn type_matches(value: &Value, type_schema: &Value) -> bool {
    match type_schema {
        Value::String(expected) => matches_single_type(value, expected),
        Value::Array(types) => types.iter().any(|expected| {
            expected
                .as_str()
                .is_some_and(|name| matches_single_type(value, name))
        }),
        _ => true,
    }
}

fn matches_single_type(value: &Value, expected: &str) -> bool {
    match expected {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "number" => value.is_number(),
        "integer" => {
            value.is_i64()
                || value.is_u64()
                || value.as_f64().is_some_and(|number| number.fract() == 0.0)
        }
        "string" => value.is_string(),
        // 未知/不支持的类型名按注解忽略，避免对合法文档误报。
        _ => true,
    }
}

fn describe_type(type_schema: &Value) -> String {
    match type_schema {
        Value::String(name) => name.clone(),
        Value::Array(types) => types
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" 或 "),
        _ => "有效类型".to_string(),
    }
}

fn resolve_ref<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    let pointer = reference.strip_prefix('#')?;
    if pointer.is_empty() {
        return Some(root);
    }
    if !pointer.starts_with('/') {
        return None;
    }
    let decoded = percent_decode(pointer)?;
    root.pointer(&decoded)
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = *bytes.get(index + 1)?;
            let low = *bytes.get(index + 2)?;
            let high = (high as char).to_digit(16)?;
            let low = (low as char).to_digit(16)?;
            output.push((high * 16 + low) as u8);
            index += 3;
        } else {
            output.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(output).ok()
}

fn is_valid(value: &Value, span: &SpanTree, schema: &Value, root: &Value, depth: usize) -> bool {
    let mut issues = Vec::new();
    validate_value(
        value,
        span,
        schema,
        root,
        &mut issues,
        depth.saturating_add(1),
    );
    issues.is_empty()
}

fn validate_value(
    value: &Value,
    span: &SpanTree,
    schema: &Value,
    root: &Value,
    issues: &mut Vec<Issue>,
    depth: usize,
) -> bool {
    let before = issues.len();
    if depth > MAX_SCHEMA_DEPTH {
        return true;
    }
    match schema {
        Value::Bool(true) => return true,
        Value::Bool(false) => {
            push_issue(issues, &span.span, "此架构不允许任何值", "false-schema");
            return false;
        }
        Value::Object(object) => {
            if let Some(reference) = object.get("$ref").and_then(Value::as_str)
                && let Some(target) = resolve_ref(root, reference)
            {
                validate_value(value, span, target, root, issues, depth + 1);
            }
            if let Some(type_schema) = object.get("type")
                && !type_matches(value, type_schema)
            {
                push_issue(
                    issues,
                    &span.span,
                    format!("类型应为 {}", describe_type(type_schema)),
                    "type",
                );
                return false;
            }
            if let Some(values) = object.get("enum").and_then(Value::as_array)
                && !values.iter().any(|candidate| candidate == value)
            {
                push_issue(issues, &span.span, "值必须是允许的枚举值之一", "enum");
            }
            if let Some(constant) = object.get("const")
                && constant != value
            {
                push_issue(issues, &span.span, "值必须等于约束值", "const");
            }
            validate_number(value, span, object, issues);
            validate_string(value, span, object, issues);
            validate_array(value, span, object, root, issues, depth);
            validate_object(value, span, object, root, issues, depth);
            validate_combinators(value, span, object, root, issues, depth);
        }
        _ => {}
    }
    issues.len() == before
}

fn validate_number(
    value: &Value,
    span: &SpanTree,
    schema: &serde_json::Map<String, Value>,
    issues: &mut Vec<Issue>,
) {
    let Some(number) = value.as_f64() else {
        return;
    };
    let minimum = schema.get("minimum").and_then(Value::as_f64);
    if let Some(minimum) = minimum {
        let exclusive = matches!(schema.get("exclusiveMinimum"), Some(Value::Bool(true)));
        if exclusive {
            if number <= minimum {
                push_issue(
                    issues,
                    &span.span,
                    format!("数值应大于 {minimum}"),
                    "exclusiveMinimum",
                );
            }
        } else if number < minimum {
            push_issue(
                issues,
                &span.span,
                format!("数值应大于或等于 {minimum}"),
                "minimum",
            );
        }
    }
    if let Some(exclusive) = schema.get("exclusiveMinimum").and_then(Value::as_f64)
        && number <= exclusive
    {
        push_issue(
            issues,
            &span.span,
            format!("数值应大于 {exclusive}"),
            "exclusiveMinimum",
        );
    }
    let maximum = schema.get("maximum").and_then(Value::as_f64);
    if let Some(maximum) = maximum {
        let exclusive = matches!(schema.get("exclusiveMaximum"), Some(Value::Bool(true)));
        if exclusive {
            if number >= maximum {
                push_issue(
                    issues,
                    &span.span,
                    format!("数值应小于 {maximum}"),
                    "exclusiveMaximum",
                );
            }
        } else if number > maximum {
            push_issue(
                issues,
                &span.span,
                format!("数值应小于或等于 {maximum}"),
                "maximum",
            );
        }
    }
    if let Some(exclusive) = schema.get("exclusiveMaximum").and_then(Value::as_f64)
        && number >= exclusive
    {
        push_issue(
            issues,
            &span.span,
            format!("数值应小于 {exclusive}"),
            "exclusiveMaximum",
        );
    }
    if let Some(multiple) = schema.get("multipleOf").and_then(Value::as_f64)
        && multiple > 0.0
    {
        let quotient = number / multiple;
        if (quotient - quotient.round()).abs() > 1e-9 {
            push_issue(
                issues,
                &span.span,
                format!("数值应为 {multiple} 的倍数"),
                "multipleOf",
            );
        }
    }
}

fn validate_string(
    value: &Value,
    span: &SpanTree,
    schema: &serde_json::Map<String, Value>,
    issues: &mut Vec<Issue>,
) {
    let Some(text) = value.as_str() else {
        return;
    };
    let length = text.chars().count();
    if let Some(minimum) = schema.get("minLength").and_then(Value::as_u64)
        && (length as u64) < minimum
    {
        push_issue(
            issues,
            &span.span,
            format!("字符串长度不能少于 {minimum}"),
            "minLength",
        );
    }
    if let Some(maximum) = schema.get("maxLength").and_then(Value::as_u64)
        && (length as u64) > maximum
    {
        push_issue(
            issues,
            &span.span,
            format!("字符串长度不能超过 {maximum}"),
            "maxLength",
        );
    }
    if let Some(pattern) = schema.get("pattern").and_then(Value::as_str)
        && let Ok(regex) = crate::regex_support::Regex::new(pattern)
        && !regex.is_match(text)
    {
        push_issue(
            issues,
            &span.span,
            format!("字符串应匹配正则表达式 {pattern}"),
            "pattern",
        );
    }
}

fn validate_array(
    value: &Value,
    span: &SpanTree,
    schema: &serde_json::Map<String, Value>,
    root: &Value,
    issues: &mut Vec<Issue>,
    depth: usize,
) {
    let Some(items) = value.as_array() else {
        return;
    };
    if let Some(minimum) = schema.get("minItems").and_then(Value::as_u64)
        && (items.len() as u64) < minimum
    {
        push_issue(
            issues,
            &span.span,
            format!("数组元素不能少于 {minimum} 个"),
            "minItems",
        );
    }
    if let Some(maximum) = schema.get("maxItems").and_then(Value::as_u64)
        && (items.len() as u64) > maximum
    {
        push_issue(
            issues,
            &span.span,
            format!("数组元素不能超过 {maximum} 个"),
            "maxItems",
        );
    }
    if matches!(schema.get("uniqueItems"), Some(Value::Bool(true))) {
        'outer: for right in 1..items.len() {
            for left in 0..right {
                if items[left] == items[right] {
                    let child = span.child(right).unwrap_or(span);
                    push_issue(issues, &child.span, "数组元素不得重复", "uniqueItems");
                    break 'outer;
                }
            }
        }
    }
    if let Some(contains) = schema.get("contains") {
        let any = items.iter().enumerate().any(|(index, item)| {
            let child = span.child(index).unwrap_or(span);
            is_valid(item, child, contains, root, depth + 1)
        });
        if !any {
            push_issue(issues, &span.span, "数组应包含至少一个匹配项", "contains");
        }
    }

    let prefix_len = if let Some(prefix) = schema.get("prefixItems").and_then(Value::as_array) {
        for (index, item_schema) in prefix.iter().enumerate() {
            if let Some(item) = items.get(index) {
                let child = span.child(index).unwrap_or(span);
                validate_value(item, child, item_schema, root, issues, depth + 1);
            }
        }
        prefix.len()
    } else {
        0
    };

    if let Some(item_schema) = schema.get("items") {
        if let Some(tuple) = item_schema.as_array() {
            for (index, tuple_schema) in tuple.iter().enumerate() {
                if let Some(item) = items.get(index) {
                    let child = span.child(index).unwrap_or(span);
                    validate_value(item, child, tuple_schema, root, issues, depth + 1);
                }
            }
            if let Some(additional) = schema.get("additionalItems") {
                for (index, item) in items.iter().enumerate().skip(tuple.len()) {
                    let child = span.child(index).unwrap_or(span);
                    match additional {
                        Value::Bool(false) => {
                            push_issue(
                                issues,
                                &child.span,
                                "不允许额外的数组项",
                                "additionalItems",
                            );
                        }
                        _ => {
                            validate_value(item, child, additional, root, issues, depth + 1);
                        }
                    }
                }
            }
        } else {
            let start = if schema.contains_key("prefixItems") {
                prefix_len
            } else {
                0
            };
            for (index, item) in items.iter().enumerate().skip(start) {
                let child = span.child(index).unwrap_or(span);
                match item_schema {
                    Value::Bool(false) => {
                        push_issue(issues, &child.span, "不允许额外的数组项", "items");
                    }
                    _ => {
                        validate_value(item, child, item_schema, root, issues, depth + 1);
                    }
                }
            }
        }
    }
}

fn validate_object(
    value: &Value,
    span: &SpanTree,
    schema: &serde_json::Map<String, Value>,
    root: &Value,
    issues: &mut Vec<Issue>,
    depth: usize,
) {
    let Some(map) = value.as_object() else {
        return;
    };
    if let Some(minimum) = schema.get("minProperties").and_then(Value::as_u64)
        && (map.len() as u64) < minimum
    {
        push_issue(
            issues,
            &span.span,
            format!("对象属性不能少于 {minimum} 个"),
            "minProperties",
        );
    }
    if let Some(maximum) = schema.get("maxProperties").and_then(Value::as_u64)
        && (map.len() as u64) > maximum
    {
        push_issue(
            issues,
            &span.span,
            format!("对象属性不能超过 {maximum} 个"),
            "maxProperties",
        );
    }
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for name in required.iter().filter_map(Value::as_str) {
            if !map.contains_key(name) {
                push_issue(
                    issues,
                    &span.span,
                    format!("缺少必需属性 \"{name}\""),
                    "required",
                );
            }
        }
    }
    if let Some(property_names) = schema.get("propertyNames") {
        for name in map.keys() {
            let property_name = Value::String(name.clone());
            let child = span.property(name).unwrap_or(span);
            validate_value(
                &property_name,
                child,
                property_names,
                root,
                issues,
                depth + 1,
            );
        }
    }

    let mut matched: Vec<String> = Vec::new();
    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        for (name, property_schema) in properties {
            if let Some(property_value) = map.get(name) {
                matched.push(name.clone());
                let child = span.property(name).unwrap_or(span);
                validate_value(
                    property_value,
                    child,
                    property_schema,
                    root,
                    issues,
                    depth + 1,
                );
            }
        }
    }
    if let Some(patterns) = schema.get("patternProperties").and_then(Value::as_object) {
        for (pattern, property_schema) in patterns {
            let Ok(regex) = crate::regex_support::Regex::new(pattern) else {
                continue;
            };
            for (name, property_value) in map {
                if regex.is_match(name) {
                    if !matched.contains(name) {
                        matched.push(name.clone());
                    }
                    let child = span.property(name).unwrap_or(span);
                    validate_value(
                        property_value,
                        child,
                        property_schema,
                        root,
                        issues,
                        depth + 1,
                    );
                }
            }
        }
    }
    if let Some(additional) = schema.get("additionalProperties") {
        for (name, property_value) in map {
            if matched.iter().any(|matched_name| matched_name == name) {
                continue;
            }
            let child = span.property(name).unwrap_or(span);
            match additional {
                Value::Bool(false) => {
                    push_issue(
                        issues,
                        &child.span,
                        format!("不允许属性 \"{name}\""),
                        "additionalProperties",
                    );
                }
                _ => {
                    validate_value(property_value, child, additional, root, issues, depth + 1);
                }
            }
        }
    }
    if let Some(dependencies) = schema.get("dependencies").and_then(Value::as_object) {
        for (name, dependency) in dependencies {
            if !map.contains_key(name) {
                continue;
            }
            if let Some(required) = dependency.as_array() {
                for required_name in required.iter().filter_map(Value::as_str) {
                    if !map.contains_key(required_name) {
                        push_issue(
                            issues,
                            &span.span,
                            format!("缺少必需属性 \"{required_name}\""),
                            "dependencies",
                        );
                    }
                }
            } else {
                validate_value(value, span, dependency, root, issues, depth + 1);
            }
        }
    }
}

fn validate_combinators(
    value: &Value,
    span: &SpanTree,
    schema: &serde_json::Map<String, Value>,
    root: &Value,
    issues: &mut Vec<Issue>,
    depth: usize,
) {
    if let Some(branches) = schema.get("allOf").and_then(Value::as_array) {
        for branch in branches {
            validate_value(value, span, branch, root, issues, depth + 1);
        }
    }
    if let Some(branches) = schema.get("anyOf").and_then(Value::as_array) {
        let valid = branches
            .iter()
            .any(|branch| is_valid(value, span, branch, root, depth + 1));
        if !valid {
            push_issue(
                issues,
                &span.span,
                "值应匹配 anyOf 中的任意一个架构",
                "anyOf",
            );
        }
    }
    if let Some(branches) = schema.get("oneOf").and_then(Value::as_array) {
        let matches = branches
            .iter()
            .filter(|branch| is_valid(value, span, branch, root, depth + 1))
            .count();
        if matches != 1 {
            push_issue(
                issues,
                &span.span,
                format!("值应恰好匹配 oneOf 中的一个架构（实际匹配 {matches} 个）"),
                "oneOf",
            );
        }
    }
    if let Some(not_schema) = schema.get("not")
        && is_valid(value, span, not_schema, root, depth + 1)
    {
        push_issue(issues, &span.span, "值不应匹配 not 架构", "not");
    }
    if let Some(if_schema) = schema.get("if") {
        let condition = is_valid(value, span, if_schema, root, depth + 1);
        let branch = if condition {
            schema.get("then")
        } else {
            schema.get("else")
        };
        if let Some(branch) = branch {
            validate_value(value, span, branch, root, issues, depth + 1);
        }
    }
}

// ---------------------------------------------------------------------------
// Span tracking for JSON documents
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct SpanTree {
    span: Range<usize>,
    kind: SpanKind,
}

#[derive(Clone, Debug)]
enum SpanKind {
    Scalar,
    Array(Vec<SpanTree>),
    Object(Vec<(String, SpanTree)>),
}

impl SpanTree {
    fn parse(text: &str) -> Option<Self> {
        let mut parser = SpanParser {
            text,
            bytes: text.as_bytes(),
            position: 0,
        };
        parser.skip_whitespace();
        let tree = parser.parse_value()?;
        parser.skip_whitespace();
        (parser.position == parser.bytes.len()).then_some(tree)
    }

    fn child(&self, index: usize) -> Option<&Self> {
        match &self.kind {
            SpanKind::Array(items) => items.get(index),
            _ => None,
        }
    }

    fn property(&self, name: &str) -> Option<&Self> {
        match &self.kind {
            SpanKind::Object(entries) => entries
                .iter()
                .rev()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }
}

struct SpanParser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    position: usize,
}

impl<'a> SpanParser<'a> {
    fn skip_whitespace(&mut self) {
        while matches!(
            self.bytes.get(self.position),
            Some(b' ' | b'\n' | b'\r' | b'\t')
        ) {
            self.position += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn parse_value(&mut self) -> Option<SpanTree> {
        self.skip_whitespace();
        let start = self.position;
        match self.peek()? {
            b'{' => {
                self.position += 1;
                let mut entries = Vec::new();
                self.skip_whitespace();
                if self.peek() == Some(b'}') {
                    self.position += 1;
                } else {
                    loop {
                        self.skip_whitespace();
                        let key = self.parse_string()?;
                        self.skip_whitespace();
                        if self.peek() != Some(b':') {
                            return None;
                        }
                        self.position += 1;
                        let value = self.parse_value()?;
                        entries.push((key, value));
                        self.skip_whitespace();
                        match self.peek()? {
                            b',' => self.position += 1,
                            b'}' => {
                                self.position += 1;
                                break;
                            }
                            _ => return None,
                        }
                    }
                }
                Some(SpanTree {
                    span: start..self.position,
                    kind: SpanKind::Object(entries),
                })
            }
            b'[' => {
                self.position += 1;
                let mut items = Vec::new();
                self.skip_whitespace();
                if self.peek() == Some(b']') {
                    self.position += 1;
                } else {
                    loop {
                        items.push(self.parse_value()?);
                        self.skip_whitespace();
                        match self.peek()? {
                            b',' => self.position += 1,
                            b']' => {
                                self.position += 1;
                                break;
                            }
                            _ => return None,
                        }
                    }
                }
                Some(SpanTree {
                    span: start..self.position,
                    kind: SpanKind::Array(items),
                })
            }
            b'"' => {
                self.parse_string()?;
                Some(SpanTree {
                    span: start..self.position,
                    kind: SpanKind::Scalar,
                })
            }
            _ => {
                while let Some(byte) = self.peek() {
                    if matches!(byte, b' ' | b'\n' | b'\r' | b'\t' | b',' | b']' | b'}') {
                        break;
                    }
                    self.position += 1;
                }
                (self.position > start).then_some(SpanTree {
                    span: start..self.position,
                    kind: SpanKind::Scalar,
                })
            }
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        let start = self.position;
        if self.peek() != Some(b'"') {
            return None;
        }
        self.position += 1;
        while let Some(byte) = self.peek() {
            self.position += 1;
            match byte {
                b'\\' => {
                    self.position = self.position.checked_add(1)?;
                    if self.position > self.bytes.len() {
                        return None;
                    }
                }
                b'"' => {
                    let slice = self.text.get(start..self.position)?;
                    return serde_json::from_str::<String>(slice).ok();
                }
                _ => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::LanguageService;
    use crate::serde_json::json;
    use futures::executor::block_on;

    fn service_with_schema(temp: &TempDir, schema: &str) -> JsonSchemaLanguageService {
        std::fs::create_dir_all(temp.root.join("schemas")).expect("schema dir");
        std::fs::write(temp.root.join("schemas").join("user.json"), schema).expect("schema file");
        let mappings = json!([{
            "name": "User",
            "schema_path": "schemas/user.json",
            "schema_version": "SCHEMA_7",
            "patterns": [
                {"path": "data/user.json", "kind": "File"},
                {"path": "*.config.json", "kind": "Pattern"},
                {"path": "config", "kind": "Directory"}
            ]
        }]);
        JsonSchemaLanguageService::new(Some(temp.root.clone()), &mappings)
    }

    struct TempDir {
        root: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("keyide-json-schema-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("temp root");
            Self { root }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn mapped_documents_get_type_required_and_ref_diagnostics_with_spans() {
        let temp = TempDir::new("mapped");
        let service = service_with_schema(
            &temp,
            r##"{
                "type": "object",
                "required": ["name", "age"],
                "properties": {
                    "name": {"type": "string", "minLength": 3},
                    "age": {"$ref": "#/definitions/age"},
                    "tags": {"type": "array", "items": {"type": "string"}, "uniqueItems": true}
                },
                "definitions": {
                    "age": {"type": "integer", "minimum": 0}
                },
                "additionalProperties": false
            }"##,
        );
        let path = temp.root.join("data").join("user.json");
        let text = "{\n  \"name\": \"ab\",\n  \"age\": -1,\n  \"tags\": [\"a\", \"a\"],\n  \"extra\": true\n}";
        let diagnostics = service.validate_document(&path, text);
        let messages: Vec<&str> = diagnostics
            .iter()
            .map(|diag| diag.message.as_str())
            .collect();
        assert!(
            messages
                .iter()
                .any(|message| message.contains("字符串长度不能少于 3"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("数值应大于或等于 0"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("数组元素不得重复"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("不允许属性 \"extra\""))
        );
        let name_diag = diagnostics
            .iter()
            .find(|diag| diag.message.contains("字符串长度不能少于 3"))
            .expect("name diagnostic");
        assert_eq!(name_diag.range.start.line, 1);
        assert_eq!(name_diag.range.start.character, 10);
        assert_eq!(name_diag.range.end.character, 14);
        assert!(
            diagnostics
                .iter()
                .all(|diag| diag.source.as_deref() == Some(JSON_SCHEMA_DIAGNOSTIC_SOURCE))
        );

        let valid = "{\"name\": \"alice\", \"age\": 30, \"tags\": [\"a\", \"b\"]}";
        assert!(service.validate_document(&path, valid).is_empty());
    }

    #[test]
    fn file_pattern_and_directory_mappings_match_and_unmapped_files_are_quiet() {
        let temp = TempDir::new("mappings");
        let service = service_with_schema(&temp, r#"{"type": "object"}"#);
        for relative in [
            "data/user.json",
            "nested/app.config.json",
            "config/settings.json",
        ] {
            let path = temp.root.join(relative);
            let diagnostics = service.validate_document(&path, "[1]");
            assert_eq!(diagnostics.len(), 1, "{relative} 应命中映射");
            assert!(diagnostics[0].message.contains("类型应为 object"));
        }
        let unmapped = temp.root.join("other.json");
        assert!(service.validate_document(&unmapped, "[1]").is_empty());
        let url_mapping = JsonSchemaLanguageService::new(
            Some(temp.root.clone()),
            &json!([{
                "schema_path": "https://example.com/schema.json",
                "patterns": [{"path": "remote.json", "kind": "File"}]
            }]),
        );
        assert!(
            url_mapping
                .validate_document(&temp.root.join("remote.json"), "{}")
                .is_empty()
        );
    }

    #[test]
    fn syntax_errors_are_reported_without_a_mapping() {
        let temp = TempDir::new("syntax");
        let service = JsonSchemaLanguageService::new(None, &json!([]));
        let diagnostics = service.validate_document(&temp.root.join("broken.json"), "{\"a\": ");
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].severity, DiagnosticSeverity::Error);
        assert!(diagnostics[0].message.contains("JSON 语法错误"));
        assert_eq!(diagnostics[0].code.as_deref(), Some("syntax"));
    }

    #[test]
    fn service_caches_document_text_and_pulls_diagnostics() {
        let temp = TempDir::new("pull");
        let service = service_with_schema(
            &temp,
            r#"{"type": "object", "required": ["name"], "properties": {"name": {"type": "string"}}}"#,
        );
        let path = temp.root.join("data").join("user.json");
        service.open_document(DocumentSnapshot::new(
            path.clone(),
            "json",
            1,
            "{\"name\": \"alice\"}",
        ));
        assert!(
            block_on(service.pull_diagnostics(&path))
                .unwrap()
                .is_empty()
        );
        service.change_document(DocumentSnapshot::new(
            path.clone(),
            "json",
            2,
            "{\"name\": 1}",
        ));
        let diagnostics = block_on(service.pull_diagnostics(&path)).unwrap();
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains("类型应为 string"));
        assert_eq!(service.diagnostic_snapshot(&path), diagnostics);
        service.close_document(&path);
        assert!(service.diagnostic_snapshot(&path).is_empty());
    }

    #[test]
    fn combinator_and_array_keywords_are_validated() {
        let temp = TempDir::new("keywords");
        let service = service_with_schema(
            &temp,
            r#"{
                "type": "object",
                "properties": {
                    "choice": {"oneOf": [{"type": "string"}, {"type": "integer"}]},
                    "pair": {"type": "array", "prefixItems": [{"type": "string"}], "items": {"type": "integer"}},
                    "positive": {"type": "number", "exclusiveMinimum": 0, "multipleOf": 0.5},
                    "text": {"type": "string", "pattern": "^[a-z]+$", "maxLength": 4},
                    "flag": {"const": true}
                }
            }"#,
        );
        let path = temp.root.join("data").join("user.json");
        let text = r#"{
            "choice": 1.5,
            "pair": ["a", "b"],
            "positive": 0,
            "text": "ABCDE",
            "flag": false
        }"#;
        let diagnostics = service.validate_document(&path, text);
        let messages: Vec<&str> = diagnostics
            .iter()
            .map(|diag| diag.message.as_str())
            .collect();
        assert!(messages.iter().any(|message| message.contains("oneOf")));
        assert!(
            messages
                .iter()
                .any(|message| message.contains("类型应为 integer"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("数值应大于 0"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("字符串应匹配正则表达式"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("字符串长度不能超过 4"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.contains("值必须等于约束值"))
        );
    }

    #[test]
    fn span_parser_matches_escaped_strings_and_nested_paths() {
        let text = r#"{"a\"b": {"c": [10, {"d": "x"}]}}"#;
        let tree = SpanTree::parse(text).expect("span tree");
        let nested = tree
            .property("a\"b")
            .and_then(|value| value.property("c"))
            .and_then(|value| value.child(1))
            .and_then(|value| value.property("d"))
            .expect("nested span");
        assert_eq!(&text[nested.span.clone()], "\"x\"");
    }
}
