//! `PsiService`（Project 级服务）：版本化 PSI 缓存、后台解析入口、取消与 LRU 淘汰。
//!
//! 设计参考 IntelliJ `PsiManager`/`PsiModificationTracker`/`CachedValue`：
//! - 缓存键 = `(path, language_id, document_version, provider_revision)`；
//! - 调用方在后台任务解析；本服务本身不阻塞 UI，也不持有文档文本；
//! - 文档变化后调用 [`PsiService::invalidate`]，或直接以新 version 解析自然失效旧条目；
//! - 每个 Project 一份 `PsiService` 快照，provider registry 在 Application 级共享。

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::provider::{PsiError, PsiParseInput, PsiParseOutcome, PsiProviderRegistry};
use super::types::{PsiFile, PsiNodeId};
use crate::language::SyntaxSnapshot;
use crate::tasks::CancelToken;

/// 缓存命中/解析返回的 PSI 文档：不可变 PSI 快照 + 兼容语法快照。
#[derive(Clone, Debug)]
pub struct PsiDocument {
    pub file: Arc<PsiFile>,
    pub syntax: Option<SyntaxSnapshot>,
}

impl PsiDocument {
    pub fn file(&self) -> &Arc<PsiFile> {
        &self.file
    }

    pub fn syntax(&self) -> Option<&SyntaxSnapshot> {
        self.syntax.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PsiCacheKey {
    language_id: String,
    document_version: u64,
    provider_revision: u64,
}

struct CachedPsi {
    key: PsiCacheKey,
    document: Arc<PsiDocument>,
}

struct PsiCache {
    entries: BTreeMap<PathBuf, CachedPsi>,
    order: VecDeque<PathBuf>,
    max_entries: usize,
}

impl PsiCache {
    fn new(max_entries: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            order: VecDeque::new(),
            max_entries: max_entries.max(1),
        }
    }

    fn get(&mut self, path: &Path, key: &PsiCacheKey) -> Option<Arc<PsiDocument>> {
        let matched = self
            .entries
            .get(path)
            .filter(|entry| &entry.key == key)
            .map(|entry| Arc::clone(&entry.document));
        if matched.is_some() {
            self.promote(path);
        }
        matched
    }

    fn insert(&mut self, path: PathBuf, key: PsiCacheKey, document: Arc<PsiDocument>) {
        self.entries
            .insert(path.clone(), CachedPsi { key, document });
        self.promote(&path);
        while self.entries.len() > self.max_entries {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    fn promote(&mut self, path: &Path) {
        if let Some(position) = self.order.iter().position(|candidate| candidate == path) {
            self.order.remove(position);
        }
        self.order.push_back(path.to_path_buf());
    }
}

/// Project 级 PSI 服务（可克隆、`Send + Sync`，可安全传入后台解析任务）。
#[derive(Clone)]
pub struct PsiService {
    registry: PsiProviderRegistry,
    cache: Arc<Mutex<PsiCache>>,
}

impl std::fmt::Debug for PsiService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PsiService")
            .field("registry", &self.registry)
            .field("cache_len", &self.cache_len())
            .finish()
    }
}

impl PsiService {
    pub fn new(registry: PsiProviderRegistry) -> Self {
        Self::with_max_entries(registry, 128)
    }

    pub fn with_max_entries(registry: PsiProviderRegistry, max_entries: usize) -> Self {
        Self {
            registry,
            cache: Arc::new(Mutex::new(PsiCache::new(max_entries))),
        }
    }

    pub fn registry(&self) -> &PsiProviderRegistry {
        &self.registry
    }

    pub fn supports(&self, language_id: &str) -> bool {
        self.registry.supports(language_id)
    }

    pub fn max_entries(&self) -> usize {
        self.cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .max_entries
    }

    pub fn cache_len(&self) -> usize {
        self.cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .entries
            .len()
    }

    /// 同步解析（应在后台任务调用）：命中缓存直接返回；未命中调用 provider 并写入 LRU 缓存。
    pub fn parse(
        &self,
        path: &Path,
        language_id: &str,
        document_version: u64,
        text: &str,
        cancel: &CancelToken,
    ) -> Result<Arc<PsiDocument>, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let language_id = language_id.trim();
        let provider = self
            .registry
            .provider_for(language_id)
            .ok_or_else(|| PsiError::UnsupportedLanguage(language_id.to_string()))?;
        let provider_revision = provider.revision();
        let key = PsiCacheKey {
            language_id: language_id.to_string(),
            document_version,
            provider_revision,
        };
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(path, &key)
        {
            return Ok(hit);
        }
        let input = PsiParseInput {
            path,
            language_id,
            document_version,
            text,
        };
        let outcome = provider.parse(&input, cancel)?;
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let outcome = normalize_outcome(
            outcome,
            path,
            language_id,
            document_version,
            provider_revision,
        )?;
        let document = Arc::new(PsiDocument {
            file: Arc::new(outcome.file),
            syntax: outcome.syntax,
        });
        self.cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(path.to_path_buf(), key, Arc::clone(&document));
        Ok(document)
    }

    /// 解析但不写入 PSI 缓存（供索引等一次性消费，避免覆盖打开文档的版本快照）。
    pub fn parse_uncached(
        &self,
        path: &Path,
        language_id: &str,
        document_version: u64,
        text: &str,
        cancel: &CancelToken,
    ) -> Result<PsiDocument, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let language_id = language_id.trim();
        let provider = self
            .registry
            .provider_for(language_id)
            .ok_or_else(|| PsiError::UnsupportedLanguage(language_id.to_string()))?;
        let input = PsiParseInput {
            path,
            language_id,
            document_version,
            text,
        };
        let outcome = provider.parse(&input, cancel)?;
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let outcome = normalize_outcome(
            outcome,
            path,
            language_id,
            document_version,
            provider.revision(),
        )?;
        Ok(PsiDocument {
            file: Arc::new(outcome.file),
            syntax: outcome.syntax,
        })
    }

    /// 只读缓存查询（不触发解析）：仅当语言/版本/provider revision 与缓存一致时命中。
    pub fn cached_document(
        &self,
        path: &Path,
        language_id: &str,
        document_version: u64,
    ) -> Option<Arc<PsiDocument>> {
        let language_id = language_id.trim();
        let provider = self.registry.provider_for(language_id)?;
        let key = PsiCacheKey {
            language_id: language_id.to_string(),
            document_version,
            provider_revision: provider.revision(),
        };
        self.cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(path, &key)
    }

    pub fn document(&self, path: &Path) -> Option<Arc<PsiDocument>> {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let valid = cache.entries.get(path).is_some_and(|entry| {
            self.registry
                .provider_for(&entry.key.language_id)
                .is_some_and(|provider| provider.revision() == entry.key.provider_revision)
        });
        if !valid {
            cache.entries.remove(path);
            cache.order.retain(|candidate| candidate != path);
            return None;
        }
        cache
            .entries
            .get(path)
            .map(|entry| Arc::clone(&entry.document))
    }

    pub fn psi_file(&self, path: &Path) -> Option<Arc<PsiFile>> {
        self.document(path)
            .map(|document| Arc::clone(&document.file))
    }

    pub fn syntax_snapshot(&self, path: &Path) -> Option<SyntaxSnapshot> {
        self.document(path)
            .and_then(|document| document.syntax.clone())
    }

    pub fn invalidate(&self, path: &Path) -> bool {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let removed = cache.entries.remove(path).is_some();
        if removed {
            cache.order.retain(|candidate| candidate != path);
        }
        removed
    }

    pub fn clear(&self) -> usize {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let removed = cache.entries.len();
        cache.entries.clear();
        cache.order.clear();
        removed
    }
}

fn normalize_outcome(
    mut outcome: PsiParseOutcome,
    path: &Path,
    language_id: &str,
    document_version: u64,
    provider_revision: u64,
) -> Result<PsiParseOutcome, PsiError> {
    let file = &mut outcome.file;
    file.path = path.to_path_buf();
    file.language_id = language_id.to_string();
    file.document_version = document_version;
    file.provider_revision = provider_revision;
    if file.root.index() >= file.nodes.len() || file.nodes.is_empty() {
        return Err(PsiError::Parse("PSI 根节点不在 arena 中".to_string()));
    }
    for node in &file.nodes {
        if node.range.start > node.range.end {
            return Err(PsiError::Parse(format!(
                "PSI 节点 {:?} 的字节区间倒置",
                node.id
            )));
        }
        for child in &node.children {
            if child.index() >= file.nodes.len() {
                return Err(PsiError::Parse(format!(
                    "PSI 节点 {:?} 的子节点越界",
                    node.id
                )));
            }
        }
    }
    if let Some(syntax) = &mut outcome.syntax
        && syntax.language_id.is_empty()
    {
        syntax.language_id = language_id.to_string();
    }
    Ok(outcome)
}

/// 供测试/嵌入使用的 provider 解析入口（绕过缓存；不依赖 Project）。
pub fn parse_direct(
    registry: &PsiProviderRegistry,
    path: &Path,
    language_id: &str,
    document_version: u64,
    text: &str,
    cancel: &CancelToken,
) -> Result<PsiParseOutcome, PsiError> {
    if cancel.is_cancelled() {
        return Err(PsiError::Cancelled);
    }
    let provider = registry
        .provider_for(language_id)
        .ok_or_else(|| PsiError::UnsupportedLanguage(language_id.to_string()))?;
    let input = PsiParseInput {
        path,
        language_id,
        document_version,
        text,
    };
    let outcome = provider.parse(&input, cancel)?;
    normalize_outcome(
        outcome,
        path,
        language_id,
        document_version,
        provider.revision(),
    )
}

/// 便于测试构造普通节点。
pub fn make_node(
    id: PsiNodeId,
    kind: impl Into<String>,
    parent: Option<PsiNodeId>,
    children: Vec<PsiNodeId>,
    range: super::types::PsiByteRange,
    named: bool,
) -> super::types::PsiNode {
    super::types::PsiNode {
        id,
        kind: kind.into(),
        parent,
        children,
        range,
        named,
    }
}
