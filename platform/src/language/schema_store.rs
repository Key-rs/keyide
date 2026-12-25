//! SchemaStore 目录：解析 `catalog.json`、缓存远程目录并按 `fileMatch` 匹配文件。
//!
//! 目录格式与 IntelliJ Community `JsonCachedValues.getSchemaCatalog` 一致：顶层
//! `schemas` 数组，每项含 `url`、可选 `name`/`description` 与 `fileMatch`
//! （字符串或字符串数组）。目录与 Schema 下载共用同一套 http(s) 限制：拒绝用户信息、
//! 10 秒超时、最多 3 次重定向与响应大小上限。

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

/// SchemaStore 目录地址（与 IntelliJ Community `DEFAULT_CATALOG_HTTPS` 一致）。
pub const SCHEMASTORE_CATALOG_URL: &str = "https://schemastore.org/api/json/catalog.json";
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const CATALOG_CACHE_TTL: Duration = Duration::from_secs(300);
const MAX_CATALOG_BYTES: u64 = 4 * 1024 * 1024;

/// 共享 HTTPS 客户端：复用连接池（多 `$ref` SchemaStore 文档同域请求）并显式选择
/// ureq 3 的 native-tls provider。
static HTTP_AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .max_redirects(3)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build();
    ureq::Agent::new_with_config(config)
});

/// 一条 SchemaStore 目录项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaCatalogEntry {
    pub name: Option<String>,
    pub description: Option<String>,
    pub url: String,
    pub file_match: Vec<String>,
}

impl SchemaCatalogEntry {
    /// 与 `JsonSchemaInfo.getDescription` 对应的展示名：优先 name，其次 description，
    /// 最后回落 URL 中最后一个有意义的路径段。
    pub fn display_name(&self) -> String {
        if let Some(name) = self
            .name
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            return name.to_string();
        }
        if let Some(description) = self
            .description
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            return description.to_string();
        }
        url_display_name(&self.url)
    }
}

fn url_display_name(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let candidate = trimmed
        .rsplit(['/', '\\'])
        .find(|segment| {
            let segment = segment.trim();
            !segment.is_empty()
                && !matches!(
                    segment.to_ascii_lowercase().as_str(),
                    "schema" | "schemas" | "lib" | "cli" | "packages" | "master" | "format"
                )
        })
        .unwrap_or(trimmed);
    if candidate.is_empty() {
        url.to_string()
    } else {
        candidate.to_string()
    }
}

/// 解析 SchemaStore 目录 JSON；缺少 `url` 或 `fileMatch` 类型不符的条目会被忽略。
pub fn parse_catalog(value: &Value) -> Vec<SchemaCatalogEntry> {
    let Some(items) = value.get("schemas").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(url) = object
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
        else {
            continue;
        };
        let name = text_field(object.get("name"));
        let description = text_field(object.get("description"));
        let mut file_match = Vec::new();
        match object.get("fileMatch") {
            Some(Value::String(mask)) => {
                let mask = mask.trim();
                if !mask.is_empty() {
                    file_match.push(mask.to_string());
                }
            }
            Some(Value::Array(items)) => {
                for item in items {
                    if let Some(mask) = item.as_str().map(str::trim).filter(|mask| !mask.is_empty())
                    {
                        file_match.push(mask.to_string());
                    }
                }
            }
            _ => {}
        }
        entries.push(SchemaCatalogEntry {
            name,
            description,
            url: url.to_string(),
            file_match,
        });
    }
    entries
}

fn text_field(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// 解析目录文本；顶层必须是含 `schemas` 数组的对象。
pub fn parse_catalog_text(text: &str) -> Result<Vec<SchemaCatalogEntry>, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|error| format!("SchemaStore 目录 JSON 无效: {error}"))?;
    if value.get("schemas").and_then(Value::as_array).is_none() {
        return Err("SchemaStore 目录缺少 schemas 数组".to_string());
    }
    Ok(parse_catalog(&value))
}

#[derive(Clone)]
struct CachedCatalog {
    fetched: Instant,
    entries: Vec<SchemaCatalogEntry>,
}

static CATALOG_CACHE: LazyLock<Mutex<BTreeMap<String, CachedCatalog>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// 从指定 URL 加载 SchemaStore 目录；默认复用 5 分钟进程内缓存。
pub fn load_catalog_from(
    url: &str,
    remote_enabled: bool,
    force_refresh: bool,
) -> Result<Vec<SchemaCatalogEntry>, String> {
    if !remote_enabled {
        return Err("远程 JSON 架构下载已禁用".to_string());
    }
    if !force_refresh
        && let Ok(cache) = CATALOG_CACHE.lock()
        && let Some(cached) = cache.get(url)
        && cached.fetched.elapsed() < CATALOG_CACHE_TTL
    {
        return Ok(cached.entries.clone());
    }
    let text = fetch_http_text(url, MAX_CATALOG_BYTES)?;
    let entries = parse_catalog_text(&text)?;
    if let Ok(mut cache) = CATALOG_CACHE.lock() {
        cache.insert(
            url.to_string(),
            CachedCatalog {
                fetched: Instant::now(),
                entries: entries.clone(),
            },
        );
    }
    Ok(entries)
}

/// 从 SchemaStore 默认地址加载目录。
pub fn load_schema_store_catalog(
    remote_enabled: bool,
    force_refresh: bool,
) -> Result<Vec<SchemaCatalogEntry>, String> {
    load_catalog_from(SCHEMASTORE_CATALOG_URL, remote_enabled, force_refresh)
}

/// 受限的 http(s) 文本下载：拒绝用户信息、10 秒总超时、最多 3 次重定向、限制响应大小。
pub(crate) fn fetch_http_text(url: &str, max_bytes: u64) -> Result<String, String> {
    let parsed = url::Url::parse(url).map_err(|error| format!("URL 无效: {error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("仅支持 http(s) URL".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL 不得包含用户信息".to_string());
    }
    let mut response = HTTP_AGENT
        .get(url)
        .call()
        .map_err(|error| format!("下载失败: {error}"))?;
    response
        .body_mut()
        .with_config()
        .limit(max_bytes)
        .read_to_string()
        .map_err(|error| format!("读取失败: {error}"))
}

/// 返回目录中首个匹配当前文件的条目（与 IDEA `findMatchedEntry` 一致按目录顺序）。
pub fn first_matching_entry<'a>(
    entries: &'a [SchemaCatalogEntry],
    relative_path: Option<&str>,
    file_name: &str,
) -> Option<&'a SchemaCatalogEntry> {
    entries
        .iter()
        .find(|entry| catalog_entry_matches(entry, relative_path, file_name))
}

/// 将目录项的 `fileMatch` 与工程相对路径/文件名匹配。
pub fn catalog_entry_matches(
    entry: &SchemaCatalogEntry,
    relative_path: Option<&str>,
    file_name: &str,
) -> bool {
    if entry.file_match.is_empty() {
        return false;
    }
    let relative = relative_path.map(normalize_relative_path);
    for mask in &entry.file_match {
        let mask = normalize_mask(mask);
        if mask.is_empty() {
            continue;
        }
        if mask.contains('/') {
            if let Some(relative) = relative.as_deref()
                && glob_match_path(&mask, relative)
            {
                return true;
            }
        } else if glob_match_path(&mask, file_name) {
            return true;
        }
    }
    false
}

fn normalize_relative_path(path: &str) -> String {
    let mut normalized = path.trim().replace('\\', "/");
    while let Some(rest) = normalized.strip_prefix("./") {
        normalized = rest.to_string();
    }
    while normalized.starts_with('/') {
        normalized.remove(0);
    }
    normalized
}

fn normalize_mask(mask: &str) -> String {
    let mut normalized = mask.trim().replace('\\', "/");
    while let Some(rest) = normalized.strip_prefix("./") {
        normalized = rest.to_string();
    }
    normalized
}

/// Java glob 风格路径匹配：`**` 段匹配零个或多个目录，`*`/`?` 不跨 `/`，支持 `{a,b}`。
fn glob_match_path(mask: &str, path: &str) -> bool {
    let path_segments: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    for expanded in expand_braces(mask) {
        let pattern_segments: Vec<&str> = expanded
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect();
        if match_segments(&pattern_segments, &path_segments) {
            return true;
        }
    }
    false
}

fn match_segments(pattern: &[&str], path: &[&str]) -> bool {
    match (pattern.first(), path.first()) {
        (None, None) => true,
        (Some(&"**"), _) => {
            (0..=path.len()).any(|skip| match_segments(&pattern[1..], &path[skip..]))
        }
        (Some(segment), Some(path_segment)) => {
            match_segment(segment, path_segment) && match_segments(&pattern[1..], &path[1..])
        }
        _ => false,
    }
}

fn match_segment(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    match_segment_chars(&pattern, &text)
}

fn match_segment_chars(pattern: &[char], text: &[char]) -> bool {
    let Some((&head, rest)) = pattern.split_first() else {
        return text.is_empty();
    };
    match head {
        '*' => (0..=text.len()).any(|skip| match_segment_chars(rest, &text[skip..])),
        '?' => !text.is_empty() && match_segment_chars(rest, &text[1..]),
        '[' => match_char_class(rest, text).is_some_and(|(matched, consumed)| {
            matched && match_segment_chars(consumed, &text[1..])
        }),
        literal => {
            text.first().is_some_and(|&character| character == literal)
                && match_segment_chars(rest, &text[1..])
        }
    }
}

/// 解析 `[abc]` / `[a-z]` / `[!abc]` 字符类；返回是否匹配及字符类之后的模式切片。
fn match_char_class<'a>(pattern: &'a [char], text: &[char]) -> Option<(bool, &'a [char])> {
    let close = pattern.iter().position(|&character| character == ']')?;
    let class = &pattern[..close];
    let after = &pattern[close + 1..];
    let (negated, class) = match class.split_first() {
        Some(('!', rest)) | Some(('^', rest)) => (true, rest),
        _ => (false, class),
    };
    let character = *text.first()?;
    let mut matched = false;
    let mut index = 0;
    while index < class.len() {
        if index + 2 < class.len() && class[index + 1] == '-' {
            let start = class[index];
            let end = class[index + 2];
            if start <= character && character <= end {
                matched = true;
            }
            index += 3;
        } else {
            if class[index] == character {
                matched = true;
            }
            index += 1;
        }
    }
    Some((matched != negated, after))
}

fn expand_braces(pattern: &str) -> Vec<String> {
    const MAX_VARIANTS: usize = 32;
    let chars: Vec<char> = pattern.chars().collect();
    let Some(open) = chars.iter().position(|&character| character == '{') else {
        return vec![pattern.to_string()];
    };
    let mut depth = 0usize;
    let mut close = None;
    for (index, &character) in chars.iter().enumerate().skip(open) {
        match character {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else {
        return vec![pattern.to_string()];
    };
    let prefix: String = chars[..open].iter().collect();
    let suffix: String = chars[close + 1..].iter().collect();
    let inner: String = chars[open + 1..close].iter().collect();
    let mut variants = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut parts = Vec::new();
    for (index, character) in inner.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&inner[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);
    for part in parts {
        for expanded_part in expand_braces(part) {
            let combined = format!("{prefix}{expanded_part}{suffix}");
            for expanded in expand_braces(&combined) {
                if !variants.contains(&expanded) {
                    variants.push(expanded);
                }
                if variants.len() >= MAX_VARIANTS {
                    return variants;
                }
            }
        }
    }
    if variants.is_empty() {
        vec![pattern.to_string()]
    } else {
        variants
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serde_json::json;

    #[test]
    fn parses_catalog_entries_and_supports_string_or_array_file_match() {
        let entries = parse_catalog(&json!({
            "schemas": [
                {"name": "package.json", "description": "npm manifest", "fileMatch": ["package.json", "**/.config/package.json"], "url": "https://www.schemastore.org/package.json"},
                {"name": "single", "fileMatch": "*.single.json", "url": "https://example.com/single.json"},
                {"name": "missing url", "fileMatch": ["x.json"]},
                {"name": "empty", "fileMatch": [], "url": "https://example.com/empty.json"}
            ]
        }));
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].display_name(), "package.json");
        assert_eq!(
            entries[0].file_match,
            vec!["package.json", "**/.config/package.json"]
        );
        assert_eq!(entries[1].file_match, vec!["*.single.json"]);
        assert_eq!(entries[2].url, "https://example.com/empty.json");
    }

    #[test]
    fn catalog_matcher_matches_file_names_directories_and_braces() {
        let entries = parse_catalog(&json!({
            "schemas": [
                {"name": "package", "fileMatch": ["package.json"], "url": "https://example.com/package.json"},
                {"name": "workflow", "fileMatch": ["**/.github/workflows/*.yml"], "url": "https://example.com/workflow.json"},
                {"name": "group", "fileMatch": ["**/group-{single,multi}.{json,toml}"], "url": "https://example.com/group.json"}
            ]
        }));
        assert!(catalog_entry_matches(
            &entries[0],
            Some("package.json"),
            "package.json"
        ));
        assert!(catalog_entry_matches(
            &entries[0],
            Some("sub/package.json"),
            "package.json"
        ));
        assert!(!catalog_entry_matches(
            &entries[0],
            Some("package1.json"),
            "package1.json"
        ));

        assert!(catalog_entry_matches(
            &entries[1],
            Some(".github/workflows/main.yml"),
            "main.yml"
        ));
        assert!(catalog_entry_matches(
            &entries[1],
            Some("site/.github/workflows/main.yml"),
            "main.yml"
        ));
        assert!(!catalog_entry_matches(
            &entries[1],
            Some(".github/workflows/a/main.yml"),
            "main.yml"
        ));

        assert!(catalog_entry_matches(
            &entries[2],
            Some("group-single.json"),
            "group-single.json"
        ));
        assert!(catalog_entry_matches(
            &entries[2],
            Some("a/group-multi.toml"),
            "group-multi.toml"
        ));
        assert!(!catalog_entry_matches(
            &entries[2],
            Some("group-single.yaml"),
            "group-single.yaml"
        ));
    }

    #[test]
    fn invalid_catalog_payload_is_rejected() {
        assert!(parse_catalog_text("not json").is_err());
        assert!(parse_catalog_text("{}").is_err());
        assert!(parse_catalog_text(r#"{"schemas":[]}"#).is_ok());
    }
}
