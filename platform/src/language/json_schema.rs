//! JSON Schema 文档校验（SET-9）：平台内置的本地/远程语言服务。
//!
//! 校验引擎使用 `jsonschema`（Draft 4/6/7/2019-09/2020-12，含 `format` 断言、本地/远程
//! `$ref`、`/json-text` 之外的完整关键字实现）。服务读取项目设置中的
//! `language.json-schema.mappings` 值，按 File / Pattern / Directory 匹配当前 JSON / YAML
//! 文档，并读取本地或 `http(s)` 远程 `schema_path` 校验。
//!
//! Schema 解析优先级：用户映射 > YAML 文件头声明 > 常用文件名隐式 Schema > SchemaStore。
//! 后两者仅当 `remote_activity_enabled` 为真时使用，分别受 `implicit_schemas_enabled` 与
//! `catalog_enabled` 门控；`prefer_remote_schemas` 为真时在服务重装后强制刷新远程内容。
//!
//! 远程 Schema 与 SchemaStore 目录通过受限 `ureq` 下载：拒绝带用户信息的 URL、限制大小与
//! 超时、进程内缓存 5 分钟；下载失败不产生伪造诊断。`$ref` 通过自定义 retriever 复用同一套
//! 缓存/下载规则。JSON 语法错误始终报告；YAML 语法错误和 Schema 违规仅在有匹配时报告。

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant, SystemTime};

use jsonschema::{Retrieve, Uri, Validator};
use serde_json::Value;

use super::schema_store::{
    SCHEMASTORE_CATALOG_URL, SchemaCatalogEntry, fetch_http_text, first_matching_entry,
    load_catalog_from, parse_catalog_text,
};
use super::text::byte_offset_to_line_column;
use super::types::{
    Diagnostic, DiagnosticSeverity, DocumentSnapshot, LanguageCapabilities, LanguageFuture,
    LanguageService, LineColumn, TextDocumentSyncKind, TextRange,
};

mod yaml;

pub const JSON_SCHEMA_DIAGNOSTIC_SOURCE: &str = "JSON Schema";
const MAX_REMOTE_SCHEMA_BYTES: u64 = 2 * 1024 * 1024;
const REMOTE_CACHE_TTL: Duration = Duration::from_secs(300);

/// 远程 JSON 架构设置（对应 `language.json-schema.remote.*` 四个 Project 键）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonSchemaRemoteSettings {
    pub remote_activity_enabled: bool,
    pub catalog_enabled: bool,
    pub implicit_schemas_enabled: bool,
    pub prefer_remote_schemas: bool,
}

impl Default for JsonSchemaRemoteSettings {
    fn default() -> Self {
        Self {
            remote_activity_enabled: true,
            catalog_enabled: true,
            implicit_schemas_enabled: true,
            prefer_remote_schemas: false,
        }
    }
}

#[derive(Clone)]
struct SharedRemoteSchema {
    fetched: Instant,
    schema: Option<Arc<Value>>,
}

static REMOTE_SCHEMA_CACHE: LazyLock<RwLock<BTreeMap<String, SharedRemoteSchema>>> =
    LazyLock::new(|| RwLock::new(BTreeMap::new()));

/// 平台内置的 JSON Schema 文档校验服务（`LanguageService` 实现）。
#[derive(Clone)]
pub struct JsonSchemaLanguageService {
    inner: Arc<JsonSchemaServiceInner>,
}

struct JsonSchemaServiceInner {
    root: Option<PathBuf>,
    mappings: Vec<MappingRule>,
    remote: JsonSchemaRemoteSettings,
    implicit_catalog: Vec<SchemaCatalogEntry>,
    catalog_url: String,
    catalog: RwLock<Option<Vec<SchemaCatalogEntry>>>,
    documents: RwLock<BTreeMap<PathBuf, CachedDocument>>,
    schemas: Arc<RwLock<BTreeMap<String, CachedSchema>>>,
    validators: RwLock<BTreeMap<String, Arc<Validator>>>,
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
    fetched: Option<Instant>,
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
                remote: JsonSchemaRemoteSettings {
                    remote_activity_enabled: true,
                    catalog_enabled: false,
                    implicit_schemas_enabled: false,
                    prefer_remote_schemas: false,
                },
                implicit_catalog: Vec::new(),
                catalog_url: SCHEMASTORE_CATALOG_URL.to_string(),
                catalog: RwLock::new(None),
                documents: RwLock::new(BTreeMap::new()),
                schemas: Arc::new(RwLock::new(BTreeMap::new())),
                validators: RwLock::new(BTreeMap::new()),
            }),
        }
    }

    /// 是否允许远程 http(s) Schema（对应 `language.json-schema.remote.remote_activity_enabled`）。
    pub fn with_remote_enabled(self, enabled: bool) -> Self {
        let mut settings = self.inner.remote.clone();
        settings.remote_activity_enabled = enabled;
        self.with_remote_settings(settings)
    }

    /// 应用 `language.json-schema.remote.*` 四键。
    pub fn with_remote_settings(mut self, settings: JsonSchemaRemoteSettings) -> Self {
        self.mutate_inner(|inner| inner.remote = settings);
        self
    }

    /// 覆盖 SchemaStore 目录地址（默认使用官方 `catalog.json`；测试使用本地服务）。
    pub fn with_catalog_url(mut self, url: impl Into<String>) -> Self {
        let url = url.into();
        self.mutate_inner(|inner| inner.catalog_url = url);
        self
    }

    /// 注入产品内置的常用文件名隐式 Schema 目录（SchemaStore catalog 格式）。
    pub fn with_implicit_schemas_json(mut self, json: &str) -> Self {
        let entries = parse_catalog_text(json).unwrap_or_default();
        self.mutate_inner(|inner| inner.implicit_catalog = entries);
        self
    }

    fn mutate_inner(&mut self, mutate: impl FnOnce(&mut JsonSchemaServiceInner)) {
        if Arc::get_mut(&mut self.inner).is_none() {
            let old = &self.inner;
            self.inner = Arc::new(JsonSchemaServiceInner {
                root: old.root.clone(),
                mappings: old.mappings.clone(),
                remote: old.remote.clone(),
                implicit_catalog: old.implicit_catalog.clone(),
                catalog_url: old.catalog_url.clone(),
                catalog: RwLock::new(None),
                documents: RwLock::new(BTreeMap::new()),
                schemas: Arc::clone(&old.schemas),
                validators: RwLock::new(BTreeMap::new()),
            });
        }
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            mutate(inner);
        }
    }

    /// 直接对一段 JSON 或 YAML 文本做映射匹配与校验（不写文档缓存）。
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
        if !is_json_path(path) && !is_yaml_path(path) {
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
        let mut diagnostics = Vec::new();
        if is_yaml_path(path) {
            let Some(schema_path) = self.schema_path_for(path, Some(text)) else {
                return diagnostics;
            };
            let mut validator = None;
            for document in yaml::documents(text) {
                match document {
                    Ok((value, spans)) => {
                        if let Some(validator) =
                            validator.get_or_insert_with(|| self.load_validator(&schema_path))
                        {
                            append_schema_errors(&mut diagnostics, validator, text, &value, &spans);
                        }
                    }
                    Err(error) => diagnostics.push(error.diagnostic(text)),
                }
            }
        } else {
            let value = match serde_json::from_str::<Value>(text) {
                Ok(value) => value,
                Err(error) => return vec![syntax_diagnostic(&error)],
            };
            let Some(validator) = self
                .schema_path_for(path, None)
                .and_then(|schema_path| self.load_validator(&schema_path))
            else {
                return diagnostics;
            };
            let spans = SpanTree::parse(text).unwrap_or(SpanTree {
                span: 0..text.len(),
                kind: SpanKind::Scalar,
            });
            append_schema_errors(&mut diagnostics, &validator, text, &value, &spans);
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
        diagnostics
    }

    fn load_validator(&self, schema_path: &str) -> Option<Arc<Validator>> {
        let schema = self.load_schema(schema_path)?;
        self.validator_for(schema_path, &schema)
    }

    fn schema_path_for(&self, path: &Path, yaml_text: Option<&str>) -> Option<String> {
        if let Some(mapping) = self.matching_mapping(path) {
            return Some(mapping.schema_path.clone());
        }
        if let Some(schema) = yaml_text.and_then(yaml::schema_directive) {
            if is_remote_path(schema) {
                return Some(schema.to_string());
            }
            if let Some(local) = self.yaml_directive_path(path, schema) {
                return Some(local.to_string_lossy().into_owned());
            }
        }
        if !self.remote.remote_activity_enabled {
            return None;
        }
        let relative = self
            .root
            .as_deref()
            .and_then(|root| path.strip_prefix(root).ok())
            .map(|relative| relative.to_string_lossy().replace('\\', "/"));
        let file_name = path.file_name().and_then(|name| name.to_str())?;
        if self.remote.implicit_schemas_enabled
            && let Some(entry) =
                first_matching_entry(&self.implicit_catalog, relative.as_deref(), file_name)
        {
            return Some(entry.url.clone());
        }
        if self.remote.catalog_enabled {
            return self.matching_catalog_entry(relative.as_deref(), file_name);
        }
        None
    }

    fn yaml_directive_path(&self, document: &Path, schema: &str) -> Option<PathBuf> {
        let schema_path = Path::new(schema);
        if schema_path.is_absolute() {
            return Some(schema_path.to_path_buf());
        }
        if url::Url::parse(schema).is_ok() {
            return file_uri_to_path(schema);
        }
        let document = if document.is_absolute() {
            document.to_path_buf()
        } else if let Some(root) = &self.root {
            root.join(document)
        } else {
            document.to_path_buf()
        };
        std::path::absolute(document.parent()?.join(schema_path)).ok()
    }

    fn matching_catalog_entry(&self, relative: Option<&str>, file_name: &str) -> Option<String> {
        if let Ok(catalog) = self.catalog.read()
            && let Some(entries) = catalog.as_ref()
        {
            return first_matching_entry(entries, relative, file_name)
                .map(|entry| entry.url.clone());
        }
        let entries = match load_catalog_from(
            &self.catalog_url,
            self.remote.remote_activity_enabled,
            self.remote.prefer_remote_schemas,
        ) {
            Ok(entries) => entries,
            Err(error) => {
                crate::debug_log::warn(format!("加载 SchemaStore 目录失败: {error}"));
                Vec::new()
            }
        };
        let matched =
            first_matching_entry(&entries, relative, file_name).map(|entry| entry.url.clone());
        if let Ok(mut catalog) = self.catalog.write() {
            *catalog = Some(entries);
        }
        matched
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
            return self
                .remote
                .remote_activity_enabled
                .then(|| self.remote_schema(schema_path))
                .flatten();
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
        let key = resolved.to_string_lossy().into_owned();
        if let Ok(cache) = self.schemas.read()
            && let Some(cached) = cache.get(&key)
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
                key,
                CachedSchema {
                    modified,
                    fetched: None,
                    schema: schema.clone(),
                },
            );
        }
        schema
    }

    fn remote_schema(&self, url: &str) -> Option<Arc<Value>> {
        cached_remote_schema(url, self.remote.prefer_remote_schemas, &self.schemas)
    }

    fn validator_for(&self, schema_path: &str, schema: &Value) -> Option<Arc<Validator>> {
        let key = format!("{schema_path}\u{0}{}", cache_identity(schema));
        if let Ok(validators) = self.validators.read()
            && let Some(validator) = validators.get(&key)
        {
            return Some(validator.clone());
        }
        let retriever = CachedSchemaRetriever {
            root: self.root.clone(),
            schemas: Arc::clone(&self.schemas),
            remote_enabled: self.remote.remote_activity_enabled,
            prefer_remote: self.remote.prefer_remote_schemas,
        };
        let base_uri = if is_remote_path(schema_path) {
            Some(schema_path.to_string())
        } else {
            let raw = Path::new(schema_path);
            let resolved = if raw.is_absolute() {
                raw.to_path_buf()
            } else {
                self.root.as_ref()?.join(raw)
            };
            super::lsp::path_to_file_uri(&resolved)
        };
        if self.remote.remote_activity_enabled
            && let Some(base_uri) = base_uri.as_deref()
            && let Ok(base) = url::Url::parse(base_uri)
        {
            prefetch_remote_refs(
                schema,
                &base,
                &self.schemas,
                self.remote.prefer_remote_schemas,
            );
        }
        let mut options = jsonschema::options()
            .with_retriever(retriever)
            .should_validate_formats(true);
        if let Some(base_uri) = base_uri {
            options = options.with_base_uri(base_uri);
        }
        let validator = options.build(schema).ok().map(Arc::new)?;
        if let Ok(mut validators) = self.validators.write() {
            if validators.len() > 128 {
                validators.clear();
            }
            validators.insert(key, validator.clone());
        }
        Some(validator)
    }
}

/// Content identity for validator cache entries (remote/local schema changes alter it).
fn cache_identity(schema: &Value) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    schema.to_string().hash(&mut hasher);
    hasher.finish()
}

struct CachedSchemaRetriever {
    root: Option<PathBuf>,
    schemas: Arc<RwLock<BTreeMap<String, CachedSchema>>>,
    remote_enabled: bool,
    prefer_remote: bool,
}

impl Retrieve for CachedSchemaRetriever {
    fn retrieve(
        &self,
        uri: &Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let raw = uri.as_str();
        if is_remote_path(raw) {
            // 和远程引用不可达时一样，禁用远程活动时仅跳过该分支。
            return Ok(self
                .remote_enabled
                .then(|| cached_remote_schema(raw, self.prefer_remote, &self.schemas))
                .flatten()
                .map_or(Value::Bool(true), |schema| (*schema).clone()));
        }
        let path = file_uri_to_path(raw).or_else(|| {
            let path = Path::new(raw);
            if path.is_absolute() {
                Some(path.to_path_buf())
            } else {
                self.root.as_ref().map(|root| root.join(path))
            }
        });
        let Some(path) = path else {
            return Err(format!("不支持的 Schema 引用: {raw}").into());
        };
        let text = std::fs::read_to_string(&path)?;
        let schema = serde_json::from_str::<Value>(&text)?;
        Ok(schema)
    }
}

fn fetch_remote_schema(url: &str) -> Result<Value, String> {
    let body = fetch_http_text(url, MAX_REMOTE_SCHEMA_BYTES)?;
    serde_json::from_str::<Value>(&body).map_err(|error| format!("Schema JSON 无效: {error}"))
}

/// 收集 Schema 中指向 http(s) 的外部 `$ref`，在构建 validator 前最多 8 路并发预热，
/// 避免多 `$ref` SchemaStore 文档逐个串行握手。
fn prefetch_remote_refs(
    schema: &Value,
    base: &url::Url,
    local: &RwLock<BTreeMap<String, CachedSchema>>,
    prefer_remote: bool,
) {
    let mut refs = std::collections::BTreeSet::new();
    collect_remote_refs(schema, base, &mut refs);
    let refs: Vec<String> = refs.into_iter().collect();
    for chunk in refs.chunks(8) {
        std::thread::scope(|scope| {
            for url in chunk {
                scope.spawn(move || {
                    let _ = cached_remote_schema(url, prefer_remote, local);
                });
            }
        });
    }
}

fn collect_remote_refs(
    schema: &Value,
    base: &url::Url,
    out: &mut std::collections::BTreeSet<String>,
) {
    match schema {
        Value::Object(object) => {
            let current = object
                .get("$id")
                .and_then(Value::as_str)
                .and_then(|id| base.join(id).ok())
                .unwrap_or_else(|| base.clone());
            if let Some(reference) = object.get("$ref").and_then(Value::as_str)
                && !reference.starts_with('#')
                && let Ok(mut resolved) = current.join(reference)
                && matches!(resolved.scheme(), "http" | "https")
            {
                resolved.set_fragment(None);
                out.insert(resolved.to_string());
            }
            for value in object.values() {
                collect_remote_refs(value, &current, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_remote_refs(item, base, out);
            }
        }
        _ => {}
    }
}

/// 远程 Schema 内容缓存：默认跨服务复用 5 分钟；`prefer_remote_schemas` 为真时忽略共享
/// 缓存（在服务重装后重新下载），但同一服务实例内仍复用本地缓存避免逐键刷新。
fn cached_remote_schema(
    url: &str,
    prefer_remote: bool,
    local: &RwLock<BTreeMap<String, CachedSchema>>,
) -> Option<Arc<Value>> {
    if !prefer_remote
        && let Ok(cache) = REMOTE_SCHEMA_CACHE.read()
        && let Some(cached) = cache.get(url)
        && cached.fetched.elapsed() < REMOTE_CACHE_TTL
    {
        return cached.schema.clone();
    }
    if let Ok(cache) = local.read()
        && let Some(cached) = cache.get(url)
        && cached
            .fetched
            .is_some_and(|at| at.elapsed() < REMOTE_CACHE_TTL)
    {
        return cached.schema.clone();
    }
    let schema = match fetch_remote_schema(url) {
        Ok(value) => Some(Arc::new(value)),
        Err(error) => {
            crate::debug_log::warn(format!("加载远程 JSON Schema 失败 ({url}): {error}"));
            None
        }
    };
    let fetched = Instant::now();
    if let Ok(mut cache) = local.write() {
        cache.insert(
            url.to_string(),
            CachedSchema {
                modified: None,
                fetched: Some(fetched),
                schema: schema.clone(),
            },
        );
    }
    if let Some(shared_schema) = schema.clone()
        && let Ok(mut cache) = REMOTE_SCHEMA_CACHE.write()
    {
        cache.insert(
            url.to_string(),
            SharedRemoteSchema {
                fetched,
                schema: Some(shared_schema),
            },
        );
    }
    schema
}

fn file_uri_to_path(raw: &str) -> Option<PathBuf> {
    let url = url::Url::parse(raw).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}

fn is_json_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
}

fn is_yaml_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("yaml") || extension.eq_ignore_ascii_case("yml")
        })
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
// Diagnostics
// ---------------------------------------------------------------------------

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

fn append_schema_errors(
    diagnostics: &mut Vec<Diagnostic>,
    validator: &Validator,
    text: &str,
    value: &Value,
    spans: &SpanTree,
) {
    diagnostics.extend(validator.iter_errors(value).map(|error| {
        let span = spans.resolve_pointer(error.instance_path().as_str());
        error_to_diagnostic(text, span, &error)
    }));
}

fn error_to_diagnostic(
    text: &str,
    span: Range<usize>,
    error: &jsonschema::ValidationError<'_>,
) -> Diagnostic {
    let start = byte_offset_to_line_column(text, span.start.min(text.len()));
    let mut end = byte_offset_to_line_column(text, span.end.min(text.len()));
    if end <= start {
        end = LineColumn::new(start.line, start.character.saturating_add(1));
    }
    let code = error
        .schema_path()
        .as_str()
        .rsplit('/')
        .next()
        .filter(|segment| !segment.is_empty())
        .unwrap_or("schema");
    Diagnostic {
        range: TextRange::new(start, end),
        severity: DiagnosticSeverity::Error,
        message: error.to_string(),
        source: Some(JSON_SCHEMA_DIAGNOSTIC_SOURCE.to_string()),
        code: Some(code.trim_start_matches("properties/").to_string()),
    }
}

// ---------------------------------------------------------------------------
// Instance source spans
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

    fn resolve_pointer(&self, pointer: &str) -> Range<usize> {
        let Some(pointer) = pointer.strip_prefix('/') else {
            return self.span.clone();
        };
        let mut current = self;
        for token in pointer.split('/') {
            let next = match &current.kind {
                SpanKind::Scalar => None,
                SpanKind::Array(items) => token.parse::<usize>().ok().and_then(|i| items.get(i)),
                SpanKind::Object(entries) => {
                    let decoded;
                    let name = if token.contains('~') {
                        decoded = token.replace("~1", "/").replace("~0", "~");
                        decoded.as_str()
                    } else {
                        token
                    };
                    entries
                        .iter()
                        .rev()
                        .find(|(key, _)| key == name)
                        .map(|(_, value)| value)
                }
            };
            let Some(next) = next else {
                break;
            };
            current = next;
        }
        current.span.clone()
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
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn service_with_schema(temp: &TempDir, schema: &str) -> JsonSchemaLanguageService {
        std::fs::create_dir_all(temp.root.join("schemas")).expect("schema dir");
        std::fs::write(temp.root.join("schemas").join("user.json"), schema).expect("schema file");
        let mappings = json!([{
            "name": "User",
            "schema_path": "schemas/user.json",
            "schema_version": "SCHEMA_7",
            "patterns": [
                {"path": "data/user.json", "kind": "File"},
                {"path": "data/user.yml", "kind": "File"},
                {"path": "*.config.json", "kind": "Pattern"},
                {"path": "*.config.yaml", "kind": "Pattern"},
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
    fn mapped_documents_report_errors_with_spans_and_codes() {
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
        let codes: Vec<&str> = diagnostics
            .iter()
            .filter_map(|diag| diag.code.as_deref())
            .collect();
        assert!(codes.contains(&"minLength"), "{codes:?}");
        assert!(codes.contains(&"minimum"), "{codes:?}");
        assert!(codes.contains(&"uniqueItems"), "{codes:?}");
        assert!(codes.contains(&"additionalProperties"), "{codes:?}");
        let name_diag = diagnostics
            .iter()
            .find(|diag| diag.code.as_deref() == Some("minLength"))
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
            assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
        }
        let unmapped = temp.root.join("other.json");
        assert!(service.validate_document(&unmapped, "[1]").is_empty());
    }

    #[test]
    fn yaml_mappings_and_pull_diagnostics_use_exact_utf16_ranges() {
        let temp = TempDir::new("yaml-mapped");
        let service = service_with_schema(
            &temp,
            r#"{
                "properties": {"jobs": {"items": {"properties": {
                    "0": {"properties": {"key/~": {"type": "integer"}}}
                }}}}
            }"#,
        );
        let line = r#"  - {emoji: "🦀", "0": {"key/~": "bad"}}"#;
        let text = format!("jobs:\r\n{line}\r\n");
        let path = temp.root.join("data/user.yml");
        service.open_document(DocumentSnapshot::new(
            path.clone(),
            "yaml",
            1,
            text.as_str(),
        ));
        let diagnostics = block_on(service.pull_diagnostics(&path)).expect("YAML diagnostics");
        let start = line.split_once("\"bad\"").unwrap().0.encode_utf16().count() as u32;
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
        assert_eq!(
            diagnostics[0].range,
            TextRange::new(LineColumn::new(1, start), LineColumn::new(1, start + 5))
        );
        for relative in ["nested/app.config.yaml", "config/settings.YAML"] {
            let errors = service.validate_document(&temp.root.join(relative), &text);
            assert_eq!(errors, diagnostics, "{relative}");
        }
        assert!(
            service
                .validate_document(&temp.root.join("unmapped.yaml"), &text)
                .is_empty()
        );
    }

    #[test]
    fn yaml_core_values_aliases_merges_and_block_scalars_validate_as_data() {
        let temp = TempDir::new("yaml-values");
        let service = service_with_schema(
            &temp,
            r#"{"type":"object","required":["app"],"properties":{"app":{
                "type":"object","required":["mode","enabled","port","title","alias","empty"],
                "properties":{
                    "mode":{"const":"on"},"enabled":{"const":true},"port":{"const":16},
                    "title":{"const":"First line second line"},"alias":{"const":16},
                    "empty":{"type":"null"}
                }
            }}}"#,
        );
        let text = "\u{feff}defaults: &defaults {mode: on, enabled: TRUE}\n\
                    app:\n  <<: *defaults\n  port: &port 0x10\n  alias: *port\n  empty: null\n  \
                    title: >-\n    First line\n    second line\n";
        let path = temp.root.join("data/user.yml");
        let errors = service.validate_document(&path, text);
        assert!(errors.is_empty(), "{errors:?}");

        let errors = service.validate_document(&path, &text.replace("0x10", "0x11"));
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(
            errors
                .iter()
                .all(|error| error.code.as_deref() == Some("const"))
        );
        assert_eq!(errors[0].range.start, LineColumn::new(3, 14));
        assert_eq!(errors[1].range.start, LineColumn::new(4, 9));
    }

    #[test]
    fn yaml_streams_validate_each_document_including_null() {
        let temp = TempDir::new("yaml-stream");
        let service = service_with_schema(
            &temp,
            r#"{"type":"object","properties":{"port":{"type":"integer"}}}"#,
        );
        let text = "port: 1\n---\nnull\n---\nport: wrong\n...\n---\nport: 2\n";
        let errors = service.validate_document(&temp.root.join("data/user.yml"), text);
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert_eq!(errors[0].code.as_deref(), Some("type"));
        assert_eq!(
            errors[0].range,
            TextRange::new(LineColumn::new(2, 0), LineColumn::new(2, 4))
        );
        assert_eq!(
            errors[1].range,
            TextRange::new(LineColumn::new(4, 6), LineColumn::new(4, 11))
        );
    }

    #[test]
    fn mapped_yaml_reports_syntax_and_non_json_values_without_schema_noise() {
        let temp = TempDir::new("yaml-errors");
        let service = service_with_schema(&temp, r#"{"type":"object","required":["name"]}"#);
        let mapped = temp.root.join("data/user.yml");
        let broken = "name: Ada\nother: @invalid\n";
        let errors = service.validate_document(&mapped, broken);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code.as_deref(), Some("syntax"));
        assert_eq!(errors[0].range.start, LineColumn::new(1, 7));
        assert!(
            service
                .validate_document(&temp.root.join("other.yml"), broken)
                .is_empty()
        );

        for text in ["1: one\n", "number: .inf\n", "bytes: !!binary YQ==\n"] {
            let errors = service.validate_document(&mapped, text);
            assert_eq!(errors.len(), 1, "{text}: {errors:?}");
            assert_eq!(errors[0].code.as_deref(), Some("yaml-value"), "{text}");
        }
    }

    #[test]
    fn yaml_header_schema_is_document_relative_and_explicit_mapping_wins() {
        let temp = TempDir::new("yaml-header");
        let schemas = temp.root.join("data/schemas");
        std::fs::create_dir_all(&schemas).expect("schema dir");
        std::fs::write(schemas.join("app.json"), r#"{"$ref":"types.json"}"#)
            .expect("directive schema");
        std::fs::write(
            schemas.join("types.json"),
            r#"{"properties":{"enabled":{"type":"boolean"}}}"#,
        )
        .expect("referenced schema");

        let path = temp.root.join("data/user.yml");
        let text = "# yaml-language-server: $schema=./schemas/app.json\nenabled: 1\n";
        let service = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_remote_enabled(false);
        let errors = service.validate_document(&path, text);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code.as_deref(), Some("type"));
        assert_eq!(errors[0].range.start, LineColumn::new(1, 9));

        let explicitly_mapped = service_with_schema(&temp, r#"{"required":["owner"]}"#);
        let errors = explicitly_mapped.validate_document(&path, text);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].message.contains("owner"), "{errors:?}");
        assert!(
            service
                .validate_document(
                    &path,
                    "script: |\n  # yaml-language-server: $schema=schemas/app.json\nenabled: 1\n",
                )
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
        assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
        assert_eq!(service.diagnostic_snapshot(&path), diagnostics);
        service.close_document(&path);
        assert!(service.diagnostic_snapshot(&path).is_empty());
    }

    #[test]
    fn combinator_format_and_modern_keywords_are_validated() {
        let temp = TempDir::new("keywords");
        let service = service_with_schema(
            &temp,
            r##"{
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "object",
                "properties": {
                    "choice": {"oneOf": [{"type": "string"}, {"type": "integer"}]},
                    "pair": {"type": "array", "prefixItems": [{"type": "string"}], "items": {"type": "integer"}},
                    "positive": {"type": "number", "exclusiveMinimum": 0, "multipleOf": 0.5},
                    "text": {"type": "string", "pattern": "^[a-z]+$", "maxLength": 4},
                    "flag": {"const": true},
                    "mail": {"type": "string", "format": "email"}
                }
            }"##,
        );
        let path = temp.root.join("data").join("user.json");
        let text = r#"{
            "choice": 1.5,
            "pair": ["a", "b"],
            "positive": 0,
            "text": "ABCDE",
            "flag": false,
            "mail": "not-an-email"
        }"#;
        let diagnostics = service.validate_document(&path, text);
        let codes: Vec<&str> = diagnostics
            .iter()
            .filter_map(|diag| diag.code.as_deref())
            .collect();
        assert!(codes.contains(&"oneOf"), "{codes:?}");
        assert!(codes.contains(&"type"), "{codes:?}");
        assert!(codes.contains(&"exclusiveMinimum"), "{codes:?}");
        assert!(codes.contains(&"pattern"), "{codes:?}");
        assert!(codes.contains(&"maxLength"), "{codes:?}");
        assert!(codes.contains(&"const"), "{codes:?}");
        assert!(codes.contains(&"format"), "{codes:?}");
    }

    #[test]
    fn cross_file_local_ref_and_remote_schema_fetch_work() {
        let temp = TempDir::new("remote");
        std::fs::create_dir_all(temp.root.join("schemas")).expect("schema dir");
        std::fs::write(
            temp.root.join("schemas").join("base.json"),
            r#"{"type":"object","required":["id"],"properties":{"id":{"type":"integer"}}}"#,
        )
        .expect("base schema");
        std::fs::write(
            temp.root.join("schemas").join("user.json"),
            r#"{"$ref":"base.json"}"#,
        )
        .expect("user schema");
        let local = JsonSchemaLanguageService::new(
            Some(temp.root.clone()),
            &json!([{
                "schema_path": "schemas/user.json",
                "patterns": [{"path": "data/user.json", "kind": "File"}]
            }]),
        );
        let path = temp.root.join("data").join("user.json");
        let diagnostics = local.validate_document(&path, r#"{"id":"x"}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code.as_deref(), Some("type"));

        // Local TCP server avoids external network dependence in the remote test.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("addr");
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 1024];
                let _ = stream.read(&mut buffer);
                let body =
                    r#"{"type":"object","required":["ok"],"properties":{"ok":{"type":"boolean"}}}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let url = format!("http://{address}/schema.json");
        let remote = JsonSchemaLanguageService::new(
            Some(temp.root.clone()),
            &json!([{
                "schema_path": url,
                "patterns": [{"path": "remote.json", "kind": "File"}]
            }]),
        );
        let remote_path = temp.root.join("remote.json");
        let diagnostics = remote.validate_document(&remote_path, r#"{"ok":1}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
        // Second validation must hit the in-memory cache (server already closed).
        assert_eq!(
            remote.validate_document(&remote_path, r#"{"ok":1}"#).len(),
            1
        );
        let disabled = JsonSchemaLanguageService::new(
            Some(temp.root.clone()),
            &json!([{
                "schema_path": url,
                "patterns": [{"path": "remote.json", "kind": "File"}]
            }]),
        )
        .with_remote_enabled(false);
        assert!(
            disabled
                .validate_document(&remote_path, r#"{"ok":1}"#)
                .is_empty()
        );
        let _ = server.join();
    }

    #[test]
    fn span_parser_resolves_escaped_keys_and_nested_paths() {
        let text = r#"{"a\"b": {"c": [10, {"d": "x"}]}}"#;
        let tree = SpanTree::parse(text).expect("span tree");
        let nested = tree.resolve_pointer("/a\"b/c/1/d");
        assert_eq!(&text[nested], "\"x\"");
    }

    fn bind_test_http() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("addr");
        (listener, format!("http://{address}"))
    }

    fn spawn_test_http(listener: TcpListener, bodies: Vec<String>) -> std::thread::JoinHandle<()> {
        listener.set_nonblocking(true).expect("nonblocking");
        std::thread::spawn(move || {
            let started = Instant::now();
            let mut served = 0usize;
            while served < bodies.len() && started.elapsed() < Duration::from_secs(5) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut request = Vec::new();
                        let mut buffer = [0u8; 2048];
                        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                            match stream.read(&mut buffer) {
                                Ok(0) | Err(_) => break,
                                Ok(read) => request.extend_from_slice(&buffer[..read]),
                            }
                        }
                        let body = &bodies[served];
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                        let _ = stream.shutdown(std::net::Shutdown::Write);
                        std::thread::sleep(Duration::from_millis(20));
                        served += 1;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        })
    }

    fn remote_settings(
        catalog_enabled: bool,
        implicit_schemas_enabled: bool,
        prefer_remote_schemas: bool,
    ) -> JsonSchemaRemoteSettings {
        JsonSchemaRemoteSettings {
            remote_activity_enabled: true,
            catalog_enabled,
            implicit_schemas_enabled,
            prefer_remote_schemas,
        }
    }

    #[test]
    fn schema_store_catalog_matches_files_and_respects_catalog_and_remote_switches() {
        let temp = TempDir::new("catalog");
        let schema =
            r#"{"type":"object","required":["name"],"properties":{"name":{"type":"string"}}}"#;
        let (listener, base_url) = bind_test_http();
        let catalog = json!({
            "schemas": [
                {
                    "name": "package.json",
                    "description": "npm manifest",
                    "fileMatch": ["package.json", "**/.config/*.json"],
                    "url": format!("{base_url}/schema.json")
                }
            ]
        })
        .to_string();
        let server = spawn_test_http(listener, vec![catalog, schema.to_string()]);
        let service = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_catalog_url(format!("{base_url}/catalog.json"))
            .with_remote_settings(remote_settings(true, false, false));
        let package = temp.root.join("package.json");
        let diagnostics = service.validate_document(&package, r#"{"name": 1}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
        let nested = temp.root.join("sub").join(".config").join("app.json");
        assert_eq!(
            service
                .validate_document(&nested, r#"{"name": false}"#)
                .len(),
            1
        );
        let _ = server.join();

        let disabled = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_catalog_url(format!("{base_url}/catalog.json"))
            .with_remote_settings(remote_settings(false, false, false));
        assert!(
            disabled
                .validate_document(&package, r#"{"name": 1}"#)
                .is_empty()
        );
        let remote_off = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_catalog_url(format!("{base_url}/catalog.json"))
            .with_remote_settings(JsonSchemaRemoteSettings {
                remote_activity_enabled: false,
                ..remote_settings(true, true, false)
            });
        assert!(
            remote_off
                .validate_document(&package, r#"{"name": 1}"#)
                .is_empty()
        );
    }

    #[test]
    fn yaml_schema_store_and_implicit_schemas_reuse_remote_refs_and_policy() {
        let temp = TempDir::new("yaml-catalog");
        let (listener, base) = bind_test_http();
        let schema_url = format!("{base}/workflow.json");
        let catalog = json!({
            "schemas": [{
                "fileMatch": ["**/.github/workflows/*.yml"],
                "url": schema_url,
            }]
        })
        .to_string();
        let server = spawn_test_http(
            listener,
            vec![
                catalog.clone(),
                r#"{"$ref":"workflow-types.json"}"#.to_string(),
                r#"{"properties":{"enabled":{"type":"boolean"}}}"#.to_string(),
            ],
        );
        let path = temp.root.join(".github/workflows/build.yml");
        let workflow = "enabled: 1\n";
        let schema_store = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_catalog_url(format!("{base}/catalog.json"))
            .with_remote_settings(remote_settings(true, false, false));
        let errors = schema_store.validate_document(&path, workflow);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code.as_deref(), Some("type"));
        let _ = server.join();

        let implicit = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_remote_settings(remote_settings(false, true, false))
            .with_implicit_schemas_json(&catalog);
        assert_eq!(implicit.validate_document(&path, workflow), errors);

        let directive = format!("# yaml-language-server: $schema={schema_url}\n{workflow}");
        let remote_on = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]));
        let directive_errors = remote_on.validate_document(&path, &directive);
        assert_eq!(directive_errors.len(), 1, "{directive_errors:?}");
        assert_eq!(directive_errors[0].range.start, LineColumn::new(1, 9));
        let remote_off = implicit.with_remote_enabled(false);
        assert!(remote_off.validate_document(&path, workflow).is_empty());
        assert!(remote_off.validate_document(&path, &directive).is_empty());

        let local_ref = format!(
            r#"{{"allOf":[{{"$ref":"{base}/workflow-types.json"}}],"properties":{{"name":{{"type":"string"}}}}}}"#
        );
        let local = service_with_schema(&temp, &local_ref).with_remote_enabled(false);
        let diagnostics =
            local.validate_document(&temp.root.join("data/user.yml"), "enabled: 1\nname: true\n");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].range.start, LineColumn::new(1, 6));
    }

    #[test]
    fn user_mapping_overrides_implicit_schema_and_implicit_switch_is_honored() {
        let temp = TempDir::new("implicit");
        std::fs::create_dir_all(temp.root.join("schemas")).expect("schema dir");
        std::fs::write(
            temp.root.join("schemas").join("user.json"),
            r#"{"type":"object","required":["user"]}"#,
        )
        .expect("user schema");
        let schema = r#"{"type":"object","required":["implicit"]}"#;
        let (listener, base) = bind_test_http();
        let implicit_json = json!({
            "schemas": [{
                "name": "Implicit",
                "fileMatch": ["data.json"],
                "url": format!("{base}/implicit.json")
            }]
        })
        .to_string();
        let server = spawn_test_http(listener, vec![schema.to_string()]);
        let document = temp.root.join("data.json");
        let implicit_service = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_remote_settings(remote_settings(false, true, false))
            .with_implicit_schemas_json(&implicit_json);
        let diagnostics = implicit_service.validate_document(&document, r#"{"user": "x"}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("implicit"));
        let _ = server.join();

        let user_mapping = json!([{
            "name": "User",
            "schema_path": "schemas/user.json",
            "patterns": [{"path": "data.json", "kind": "File"}]
        }]);
        let user_service = JsonSchemaLanguageService::new(Some(temp.root.clone()), &user_mapping)
            .with_remote_settings(remote_settings(true, true, false))
            .with_implicit_schemas_json(&implicit_json);
        let diagnostics = user_service.validate_document(&document, r#"{"implicit": 1}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("user"));

        let disabled = JsonSchemaLanguageService::new(Some(temp.root.clone()), &json!([]))
            .with_remote_settings(remote_settings(false, false, false))
            .with_implicit_schemas_json(&implicit_json);
        assert!(
            disabled
                .validate_document(&document, r#"{"user": "x"}"#)
                .is_empty()
        );
    }

    #[test]
    fn unreachable_remote_ref_degrades_without_hiding_other_diagnostics() {
        let temp = TempDir::new("ref-fallback");
        let (listener, base) = bind_test_http();
        let schema = format!(
            r#"{{"$id":"{base}/schema.json","type":"object","properties":{{"name":{{"type":"string"}},"extra":{{"$ref":"missing.json"}}}}}}"#
        );
        let server = spawn_test_http(listener, vec![schema]);
        let mappings = json!([{
            "name": "RemoteRef",
            "schema_path": format!("{base}/schema.json"),
            "patterns": [{"path": "data.json", "kind": "File"}]
        }]);
        let service = JsonSchemaLanguageService::new(Some(temp.root.clone()), &mappings)
            .with_remote_settings(remote_settings(false, false, false));
        let document = temp.root.join("data.json");
        let diagnostics =
            service.validate_document(&document, r#"{"name": 1, "extra": {"any": true}}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
        let _ = server.join();
    }

    #[test]
    fn prefer_remote_schemas_refreshes_shared_cache_after_service_recreation() {
        let temp = TempDir::new("prefer");
        let v1 = r#"{"type":"object","required":["a"]}"#.to_string();
        let v2 = r#"{"type":"object","required":["b"]}"#.to_string();
        let (listener, base) = bind_test_http();
        let server = spawn_test_http(listener, vec![v1, v2]);
        let url = format!("{base}/schema.json");
        let mappings = json!([{
            "name": "Remote",
            "schema_path": url,
            "patterns": [{"path": "data.json", "kind": "File"}]
        }]);
        let document = temp.root.join("data.json");
        let cached = JsonSchemaLanguageService::new(Some(temp.root.clone()), &mappings)
            .with_remote_settings(remote_settings(false, false, false));
        assert!(
            cached
                .validate_document(&document, r#"{"a": 1}"#)
                .is_empty()
        );
        let reused = JsonSchemaLanguageService::new(Some(temp.root.clone()), &mappings)
            .with_remote_settings(remote_settings(false, false, false));
        let diagnostics = reused.validate_document(&document, r#"{"b": 1}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("a"));
        let refreshed = JsonSchemaLanguageService::new(Some(temp.root.clone()), &mappings)
            .with_remote_settings(remote_settings(false, false, true));
        let diagnostics = refreshed.validate_document(&document, r#"{"a": 1}"#);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("b"));
        let _ = server.join();
    }
}
