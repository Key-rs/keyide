//! `PsiService`（Project 级服务）：版本化 PSI 缓存、后台解析入口、取消、LRU、Stub 索引与
//! 基于 PSI side table + StubIndex 的本地解析/引用/重命名回退。
//!
//! 设计参考 IntelliJ `PsiManager`/`PsiModificationTracker`/`CachedValue`/`StubIndex`：
//! - 缓存键 = `(path, language_id, document_version, provider_revision)`；
//! - 调用方在后台任务解析；本服务本身不阻塞 UI，也不持有文档文本（只保留有界覆盖快照）；
//! - 文档变化后调用 [`PsiService::invalidate`] / [`PsiService::remove_file`]，或以新版本解析自然失效；
//! - Stub 索引由 [`PsiService::refresh_stubs_from_text`] 或解析结果更新，供跨文件解析/引用/重命名；
//! - 每个 Project 一份 `PsiService` 快照，provider registry 在 Application 级共享。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use super::provider::{
    PsiError, PsiLanguageProvider, PsiParseInput, PsiParseOutcome, PsiProviderRegistry,
    PsiSemanticRequest,
};
use super::stub::{PsiStamps, PsiStubIndex, PsiStubRef, PsiStubTree, stable_content_hash};
use super::types::{
    PsiByteRange, PsiFile, PsiNodeId, PsiReferenceMatch, PsiRenamePlan, PsiResolveResult,
    PsiTarget, PsiTextEdit,
};
use super::view::{PsiFileView, PsiFileViewProvider};
use crate::language::{OutlineKind, SyntaxSnapshot};
use crate::tasks::CancelToken;

/// 缓存命中/解析返回的 PSI 文档：不可变 PSI 快照 + 兼容语法快照 + 多语言注入视图。
#[derive(Clone, Debug)]
pub struct PsiDocument {
    pub file: Arc<PsiFile>,
    pub syntax: Option<SyntaxSnapshot>,
    pub view: Arc<PsiFileView>,
}

impl PsiDocument {
    pub fn file(&self) -> &Arc<PsiFile> {
        &self.file
    }

    pub fn syntax(&self) -> Option<&SyntaxSnapshot> {
        self.syntax.as_ref()
    }

    pub fn view(&self) -> &Arc<PsiFileView> {
        &self.view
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

#[derive(Clone)]
struct OverlayDocument {
    version: u64,
    text: Arc<str>,
}

type PsiFileReader = Arc<dyn Fn(&Path) -> Option<String> + Send + Sync>;

fn default_file_reader(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Project 级 PSI 服务（可克隆、`Send + Sync`，可安全传入后台解析任务）。
#[derive(Clone)]
pub struct PsiService {
    registry: PsiProviderRegistry,
    cache: Arc<Mutex<PsiCache>>,
    stubs: PsiStubIndex,
    stamps: PsiStamps,
    known_files: Arc<RwLock<BTreeMap<PathBuf, String>>>,
    overlays: Arc<RwLock<BTreeMap<PathBuf, OverlayDocument>>>,
    reader: PsiFileReader,
}

impl std::fmt::Debug for PsiService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PsiService")
            .field("registry", &self.registry)
            .field("cache_len", &self.cache_len())
            .field("stubs", &self.stubs)
            .field("stamps", &self.stamps)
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
            stubs: PsiStubIndex::new(),
            stamps: PsiStamps::new(),
            known_files: Arc::new(RwLock::new(BTreeMap::new())),
            overlays: Arc::new(RwLock::new(BTreeMap::new())),
            reader: Arc::new(default_file_reader),
        }
    }

    /// 注入外部文件文本读取器（默认读取本机磁盘；嵌入/测试/远程 VFS 可替换）。
    pub fn with_file_reader(
        mut self,
        reader: impl Fn(&Path) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.reader = Arc::new(reader);
        self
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

    /// Project 级 Stub 索引（只保存外部可见声明；可查询/测试/后续持久化）。
    pub fn stub_index(&self) -> &PsiStubIndex {
        &self.stubs
    }

    /// PSI 版本戳（文件/provider/索引 generation；供缓存/消费者有效性判断）。
    pub fn stamps(&self) -> &PsiStamps {
        &self.stamps
    }

    fn provider_for(&self, language_id: &str) -> Result<Arc<dyn PsiLanguageProvider>, PsiError> {
        self.registry
            .provider_for(language_id.trim())
            .ok_or_else(|| PsiError::UnsupportedLanguage(language_id.trim().to_string()))
    }

    fn remember_overlay(&self, path: &Path, version: u64, text: &str) {
        let mut overlays = self
            .overlays
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        let should_replace = overlays
            .get(path)
            .is_none_or(|existing| version >= existing.version);
        if should_replace {
            overlays.insert(
                path.to_path_buf(),
                OverlayDocument {
                    version,
                    text: Arc::from(text),
                },
            );
        }
    }

    /// 当前 PSI 已知文本：优先打开文档的 overlay（未保存编辑），否则读取外部文件。
    pub fn source_text(&self, path: &Path) -> Option<String> {
        if let Some(overlay) = self
            .overlays
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(path)
        {
            return Some(overlay.text.to_string());
        }
        (self.reader)(path)
    }

    fn known_language(&self, path: &Path) -> Option<String> {
        self.known_files
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(path)
            .cloned()
    }

    fn record_known_file(&self, path: &Path, language_id: &str) {
        self.known_files
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(path.to_path_buf(), language_id.to_string());
    }

    fn record_parsed_document(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        view: &PsiFileView,
    ) {
        self.record_known_file(path, language_id);
        let tree = PsiStubTree::from_file_view(view, text);
        self.stubs.update(tree);
        self.stamps.bump_index();
        self.stamps.bump_file(path);
    }

    fn view_provider(&self) -> PsiFileViewProvider {
        PsiFileViewProvider::new(self.registry.clone())
    }

    fn view_is_current(&self, document: &PsiDocument) -> bool {
        self.view_provider().view_is_current(&document.view)
    }

    fn build_document(
        &self,
        provider: &Arc<dyn PsiLanguageProvider>,
        path: &Path,
        language_id: &str,
        document_version: u64,
        text: &str,
        cancel: &CancelToken,
    ) -> Result<PsiDocument, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let outcome = provider.parse(
            &PsiParseInput {
                path,
                language_id,
                document_version,
                text,
            },
            cancel,
        )?;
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
        let host_file = Arc::new(outcome.file);
        let view = self.view_provider().build_view(
            Arc::clone(&host_file),
            outcome.syntax.clone(),
            text,
            cancel,
        )?;
        let syntax = if view.injections.is_empty() {
            outcome.syntax
        } else {
            Some(view.aggregate_syntax(text))
        };
        Ok(PsiDocument {
            file: host_file,
            syntax,
            view: Arc::new(view),
        })
    }

    fn cache_get_current(&self, path: &Path, key: &PsiCacheKey) -> Option<Arc<PsiDocument>> {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let document = cache.get(path, key)?;
        if self.view_is_current(&document) {
            return Some(document);
        }
        cache.entries.remove(path);
        cache.order.retain(|candidate| candidate != path);
        None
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
        self.remember_overlay(path, document_version, text);
        let provider = self.provider_for(language_id)?;
        let provider_revision = provider.revision();
        let key = PsiCacheKey {
            language_id: language_id.to_string(),
            document_version,
            provider_revision,
        };
        if let Some(hit) = self.cache_get_current(path, &key) {
            return Ok(hit);
        }
        let document = Arc::new(self.build_document(
            &provider,
            path,
            language_id,
            document_version,
            text,
            cancel,
        )?);
        self.cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(path.to_path_buf(), key, Arc::clone(&document));
        self.record_parsed_document(path, language_id, text, &document.view);
        Ok(document)
    }

    /// 解析但不写入 PSI 缓存（供索引/候选文件解析等一次性消费，避免污染文档快照与 Stub 索引）。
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
        let provider = self.provider_for(language_id)?;
        self.build_document(&provider, path, language_id, document_version, text, cancel)
    }

    /// 只读缓存查询（不触发解析）：仅当语言/版本/provider revision（含注入片段 provider）与缓存一致时命中。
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
        self.cache_get_current(path, &key)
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
                && self.view_is_current(&entry.document)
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

    /// 缓存中的文件视图（宿主 + 注入片段）；未缓存/已失效返回 `None`。
    pub fn file_view(&self, path: &Path) -> Option<Arc<PsiFileView>> {
        self.document(path)
            .map(|document| Arc::clone(&document.view))
    }

    pub fn syntax_snapshot(&self, path: &Path) -> Option<SyntaxSnapshot> {
        self.document(path)
            .and_then(|document| document.syntax.clone())
    }

    /// 构建单文件 stub 树：优先 provider 的轻量 `PsiStubProvider::stub_tree`（不建 PSI arena），
    /// 否则回退解析 PSI 并从符号 side table 派生。
    pub fn build_stub_tree(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        cancel: &CancelToken,
    ) -> Result<PsiStubTree, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let language_id = language_id.trim();
        let provider = self.provider_for(language_id)?;
        let input = PsiParseInput {
            path,
            language_id,
            document_version: 0,
            text,
        };
        if let Some(mut tree) = provider.stub_tree(&input, cancel)? {
            if cancel.is_cancelled() {
                return Err(PsiError::Cancelled);
            }
            tree.path = path.to_path_buf();
            tree.language_id = language_id.to_string();
            tree.provider_revision = provider.revision();
            tree.content_hash = stable_content_hash(text);
            return Ok(tree);
        }
        let document = self.build_document(&provider, path, language_id, 0, text, cancel)?;
        Ok(PsiStubTree::from_file_view(&document.view, text))
    }

    /// 为单文件文本重建 Stub 索引（IndexService 扫描/更新文件时调用，LightStubBuilder 入口）。
    pub fn refresh_stubs_from_text(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        cancel: &CancelToken,
    ) -> Result<PsiStubTree, PsiError> {
        let language_id = language_id.trim();
        let tree = self.build_stub_tree(path, language_id, text, cancel)?;
        self.record_known_file(path, language_id);
        self.stubs.update(tree.clone());
        self.stamps.bump_index();
        self.stamps.bump_file(path);
        Ok(tree)
    }

    fn valid_stub_ref(&self, entry: &PsiStubRef) -> bool {
        let Some(tree) = self.stubs.tree_for(&entry.path) else {
            return false;
        };
        self.registry
            .provider_for(&entry.stub.language_id)
            .is_some_and(|provider| provider.revision() == tree.provider_revision)
    }

    /// 精确名字搜索 Stub（可按语言过滤，并剔除 provider 已变更/撤回的陈旧条目）。
    pub fn lookup_stubs(&self, name: &str, language_id: &str) -> Vec<PsiStubRef> {
        self.stubs
            .lookup_exact_for_language(name, language_id)
            .into_iter()
            .filter(|entry| self.valid_stub_ref(entry))
            .collect()
    }

    /// 工作区符号搜索（来源为 StubIndex；可按语言过滤并限制数量）。
    pub fn search_stubs(
        &self,
        query: &str,
        language_id: Option<&str>,
        limit: usize,
    ) -> Vec<PsiStubRef> {
        if limit == 0 {
            return Vec::new();
        }
        let raw = match language_id {
            Some(language_id) => self.stubs.search_for_language(
                query,
                language_id,
                limit.saturating_mul(2).max(limit),
            ),
            None => self.stubs.search(query),
        };
        raw.into_iter()
            .filter(|entry| self.valid_stub_ref(entry))
            .take(limit)
            .collect()
    }

    /// 解析光标处符号的定义/引用目标（本地作用域优先，StubIndex/当前文件符号兜底）。
    pub fn definition_at(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        offset: usize,
        cancel: &CancelToken,
    ) -> Result<PsiResolveResult, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let language_id = language_id.trim();
        let provider = self.provider_for(language_id)?;
        let document = self.build_document(&provider, path, language_id, 0, text, cancel)?;
        if let Some(result) = provider.resolve_reference(&PsiSemanticRequest {
            file: &document.file,
            text,
            offset,
        })? {
            return Ok(result);
        }
        let analysis = self.analyze(&provider, &document.file, text, offset);
        Ok(analysis.resolve)
    }

    /// 查找光标处符号的全部引用（局部变量走作用域解析；全局符号扫描已知同语言文件 + Stub 声明）。
    pub fn references_at(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        offset: usize,
        include_declaration: bool,
        cancel: &CancelToken,
    ) -> Result<Vec<PsiReferenceMatch>, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let language_id = language_id.trim();
        let provider = self.provider_for(language_id)?;
        let document = self.build_document(&provider, path, language_id, 0, text, cancel)?;
        let analysis = self.analyze(&provider, &document.file, text, offset);
        self.collect_references(
            &provider,
            &document.file,
            path,
            text,
            &analysis,
            include_declaration,
            None,
            cancel,
        )
    }

    /// 重命名预备：光标在可解析符号上时返回标识符字节范围（供编辑器弹层预选）。
    pub fn prepare_rename_at(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        offset: usize,
        cancel: &CancelToken,
    ) -> Result<Option<PsiByteRange>, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let language_id = language_id.trim();
        let provider = self.provider_for(language_id)?;
        let document = self.build_document(&provider, path, language_id, 0, text, cancel)?;
        let Some(identifier) = identifier_range_at(text, offset) else {
            return Ok(None);
        };
        let analysis = self.analyze(&provider, &document.file, text, offset);
        let resolvable = match &analysis.origin {
            ReferenceOrigin::Local { .. } => true,
            ReferenceOrigin::Global { targets, .. } => !targets.is_empty(),
            ReferenceOrigin::None => false,
        };
        Ok(resolvable.then_some(identifier))
    }

    /// 本地重命名：产出跨文件字节范围文本编辑（调用方校验文档版本后经 DocumentService 应用）。
    pub fn rename_at(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        offset: usize,
        new_name: &str,
        cancel: &CancelToken,
    ) -> Result<Option<PsiRenamePlan>, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let language_id = language_id.trim();
        let provider = self.provider_for(language_id)?;
        let document = self.build_document(&provider, path, language_id, 0, text, cancel)?;
        let analysis = self.analyze(&provider, &document.file, text, offset);
        let Some(old_name) = analysis.name.as_deref() else {
            return Ok(None);
        };
        if new_name.trim().is_empty()
            || new_name == old_name
            || !provider.validate_new_name(new_name)
        {
            return Ok(None);
        }
        let target = match &analysis.origin {
            ReferenceOrigin::Local { target, .. } => target.clone(),
            ReferenceOrigin::Global { targets, .. } => {
                let Some(target) = targets.first() else {
                    return Ok(None);
                };
                target.clone()
            }
            ReferenceOrigin::None => return Ok(None),
        };
        let mut expected_text = BTreeMap::new();
        let matches = self.collect_references(
            &provider,
            &document.file,
            path,
            text,
            &analysis,
            true,
            Some(&mut expected_text),
            cancel,
        )?;
        if matches.is_empty() {
            return Ok(None);
        }
        if matches.iter().any(|reference| reference.path == path) {
            expected_text.insert(path.to_path_buf(), text.to_string());
        }
        let is_local_only = matches!(analysis.origin, ReferenceOrigin::Local { .. });
        let mut edits = Vec::with_capacity(matches.len());
        for reference in matches {
            if expected_text
                .get(&reference.path)
                .and_then(|text| reference.range.slice(text))
                != Some(old_name)
            {
                return Err(PsiError::Parse(format!(
                    "重命名目标或索引已过期: {}",
                    reference.path.display()
                )));
            }
            edits.push(PsiTextEdit {
                path: reference.path,
                range: reference.range,
                new_text: new_name.to_string(),
            });
        }
        Ok(Some(PsiRenamePlan {
            target,
            edits,
            expected_text,
            is_local_only,
        }))
    }

    fn analyze(
        &self,
        provider: &Arc<dyn PsiLanguageProvider>,
        file: &Arc<PsiFile>,
        text: &str,
        offset: usize,
    ) -> AnalyzedReference {
        let Some(identifier) = identifier_range_at(text, offset) else {
            return AnalyzedReference::none(None);
        };
        // 1) 局部引用：优先按作用域链解析到局部定义；找不到再按全局符号/Stub 兜底。
        if let Some(reference) = file.local_references.iter().find(|reference| {
            reference.range == identifier || reference.range.contains_offset(identifier.start)
        }) {
            if let Some(definition_index) = resolve_local_definition(file, reference) {
                let target = target_from_local_definition(
                    &file.path,
                    &file.local_definitions[definition_index],
                );
                return AnalyzedReference {
                    name: Some(reference.name.clone()),
                    resolve: PsiResolveResult::resolved(target.clone()),
                    origin: ReferenceOrigin::Local {
                        target,
                        definition_index,
                    },
                };
            }
            let targets = self.global_targets_for_name(provider, file, &reference.name);
            return AnalyzedReference::global(reference.name.clone(), targets);
        }
        // 2) 局部定义：若同时是文件符号（函数/类型/模块等），按全局符号处理；否则按局部定义。
        if let Some((definition_index, definition)) = file
            .local_definitions
            .iter()
            .enumerate()
            .find(|(_, definition)| {
                definition.range == identifier || definition.range.contains_offset(identifier.start)
            })
        {
            if let Some(symbol) = file.symbols.iter().find(|symbol| {
                symbol.selection_range == identifier || symbol.selection_range == definition.range
            }) {
                let targets = self.global_targets_for_name(provider, file, &symbol.name);
                return AnalyzedReference::global(symbol.name.clone(), targets);
            }
            let target = target_from_local_definition(&file.path, definition);
            return AnalyzedReference {
                name: Some(definition.name.clone()),
                resolve: PsiResolveResult::resolved(target.clone()),
                origin: ReferenceOrigin::Local {
                    target,
                    definition_index,
                },
            };
        }
        // 3) 文件符号声明名。
        if let Some(symbol) = file.symbols.iter().find(|symbol| {
            symbol.selection_range == identifier
                || symbol.selection_range.contains_offset(identifier.start)
        }) {
            let targets = self.global_targets_for_name(provider, file, &symbol.name);
            return AnalyzedReference::global(symbol.name.clone(), targets);
        }
        // 4) 普通标识符：按名字查当前文件符号 + StubIndex。
        let name = identifier.slice(text).unwrap_or_default().to_string();
        if name.is_empty() {
            return AnalyzedReference::none(None);
        }
        let targets = self.global_targets_for_name(provider, file, &name);
        AnalyzedReference::global(name, targets)
    }

    fn global_targets_for_name(
        &self,
        provider: &Arc<dyn PsiLanguageProvider>,
        current_file: &PsiFile,
        name: &str,
    ) -> Vec<PsiTarget> {
        let mut targets: BTreeMap<(PathBuf, usize, usize), PsiTarget> = BTreeMap::new();
        for symbol in &current_file.symbols {
            if symbol.name == name {
                let target = target_from_symbol(&current_file.path, symbol);
                targets.insert(
                    (
                        target.path.clone(),
                        target.selection_range.start,
                        target.selection_range.end,
                    ),
                    target,
                );
            }
        }
        let _ = provider;
        for entry in self.lookup_stubs(name, &current_file.language_id) {
            if entry.path == current_file.path {
                continue;
            }
            let target = PsiTarget {
                path: entry.path.clone(),
                range: entry.stub.range,
                selection_range: entry.stub.selection_range,
                name: entry.stub.name.clone(),
                kind: entry.stub.kind,
                definition_kind: None,
            };
            targets.insert(
                (
                    target.path.clone(),
                    target.selection_range.start,
                    target.selection_range.end,
                ),
                target,
            );
        }
        targets.into_values().collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_references(
        &self,
        provider: &Arc<dyn PsiLanguageProvider>,
        current_file: &Arc<PsiFile>,
        current_path: &Path,
        current_text: &str,
        analysis: &AnalyzedReference,
        include_declaration: bool,
        mut expected_text: Option<&mut BTreeMap<PathBuf, String>>,
        cancel: &CancelToken,
    ) -> Result<Vec<PsiReferenceMatch>, PsiError> {
        match &analysis.origin {
            ReferenceOrigin::None => Ok(Vec::new()),
            ReferenceOrigin::Local {
                target,
                definition_index,
            } => {
                let mut matches = Vec::new();
                if include_declaration
                    && target.name == current_file.local_definitions[*definition_index].name
                {
                    matches.push(PsiReferenceMatch {
                        path: current_path.to_path_buf(),
                        range: target.selection_range,
                        name: target.name.clone(),
                    });
                }
                for reference in &current_file.local_references {
                    if cancel.is_cancelled() {
                        return Err(PsiError::Cancelled);
                    }
                    if reference.name != target.name {
                        continue;
                    }
                    if resolve_local_definition(current_file, reference) == Some(*definition_index)
                    {
                        matches.push(PsiReferenceMatch {
                            path: current_path.to_path_buf(),
                            range: reference.range,
                            name: reference.name.clone(),
                        });
                    }
                }
                matches.sort_by(|left, right| {
                    left.path
                        .cmp(&right.path)
                        .then_with(|| left.range.start.cmp(&right.range.start))
                        .then_with(|| left.range.end.cmp(&right.range.end))
                });
                matches
                    .dedup_by(|left, right| left.path == right.path && left.range == right.range);
                Ok(matches)
            }
            ReferenceOrigin::Global { name, targets } => {
                if targets.is_empty() || name.is_empty() {
                    return Ok(Vec::new());
                }
                let mut out: BTreeMap<(PathBuf, usize, usize), PsiReferenceMatch> = BTreeMap::new();
                if include_declaration {
                    for target in targets {
                        out.insert(
                            (
                                target.path.clone(),
                                target.selection_range.start,
                                target.selection_range.end,
                            ),
                            PsiReferenceMatch {
                                path: target.path.clone(),
                                range: target.selection_range,
                                name: name.clone(),
                            },
                        );
                    }
                }
                let language_id = current_file.language_id.clone();
                let mut candidates: BTreeSet<PathBuf> = BTreeSet::new();
                candidates.insert(current_path.to_path_buf());
                {
                    let known = self
                        .known_files
                        .read()
                        .unwrap_or_else(|poison| poison.into_inner());
                    for (path, language) in known.iter() {
                        if language == &language_id {
                            candidates.insert(path.clone());
                        }
                    }
                }
                for path in self.stubs.file_paths_for_language(&language_id) {
                    candidates.insert(path);
                }
                const MAX_REFERENCE_CANDIDATE_FILES: usize = 256;
                if expected_text.is_some() {
                    verify_rename_declarations(current_file, targets, name)?;
                }
                for candidate in candidates.into_iter().take(MAX_REFERENCE_CANDIDATE_FILES) {
                    if cancel.is_cancelled() {
                        return Err(PsiError::Cancelled);
                    }
                    if candidate == current_path {
                        collect_occurrences_in_file(
                            provider,
                            current_file,
                            current_text,
                            current_path,
                            name,
                            targets,
                            include_declaration,
                            &mut out,
                            cancel,
                        )?;
                        continue;
                    }
                    let Some(candidate_text) = self.source_text(&candidate) else {
                        continue;
                    };
                    let candidate_language = self
                        .known_language(&candidate)
                        .or_else(|| self.stubs.tree_for(&candidate).map(|tree| tree.language_id))
                        .unwrap_or_else(|| language_id.clone());
                    if candidate_language != language_id {
                        continue;
                    }
                    let Ok(document) = self.build_document(
                        provider,
                        &candidate,
                        &language_id,
                        0,
                        &candidate_text,
                        cancel,
                    ) else {
                        continue;
                    };
                    let before = out.len();
                    collect_occurrences_in_file(
                        provider,
                        &document.file,
                        &candidate_text,
                        &candidate,
                        name,
                        targets,
                        include_declaration,
                        &mut out,
                        cancel,
                    )?;
                    if let Some(expected_text) = expected_text.as_deref_mut()
                        && (verify_rename_declarations(&document.file, targets, name)?
                            || out.len() != before)
                    {
                        expected_text.insert(candidate, candidate_text);
                    }
                }
                Ok(out.into_values().collect())
            }
        }
    }

    pub fn invalidate(&self, path: &Path) -> bool {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let removed = cache.entries.remove(path).is_some();
        if removed {
            cache.order.retain(|candidate| candidate != path);
            self.stamps.bump_file(path);
        }
        removed
    }

    /// 移除单文件全部 PSI 状态（缓存/Stub/overlay/已知文件），用于删除或失效事件。
    pub fn remove_file(&self, path: &Path) -> bool {
        let cache_removed = self.invalidate(path);
        let stub_removed = self.stubs.remove_file(path);
        let known_removed = self
            .known_files
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(path)
            .is_some();
        let overlay_removed = self
            .overlays
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(path)
            .is_some();
        if stub_removed {
            self.stamps.bump_index();
        }
        cache_removed || stub_removed || known_removed || overlay_removed
    }

    pub fn clear(&self) -> usize {
        let removed = {
            let mut cache = self
                .cache
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let removed = cache.entries.len();
            cache.entries.clear();
            cache.order.clear();
            removed
        };
        let stubs_removed = self.stubs.clear();
        self.known_files
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        self.overlays
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        if stubs_removed > 0 {
            self.stamps.bump_index();
        }
        removed
    }
}

struct AnalyzedReference {
    name: Option<String>,
    resolve: PsiResolveResult,
    origin: ReferenceOrigin,
}

impl AnalyzedReference {
    fn none(name: Option<String>) -> Self {
        Self {
            name,
            resolve: PsiResolveResult {
                targets: Vec::new(),
                is_soft: true,
                is_poly_variant: false,
            },
            origin: ReferenceOrigin::None,
        }
    }

    fn global(name: String, targets: Vec<PsiTarget>) -> Self {
        if targets.is_empty() {
            return Self::none(Some(name));
        }
        let resolve = if targets.len() == 1 {
            PsiResolveResult::resolved(targets[0].clone())
        } else {
            PsiResolveResult {
                targets: targets.clone(),
                is_soft: false,
                is_poly_variant: true,
            }
        };
        Self {
            name: Some(name.clone()),
            resolve,
            origin: ReferenceOrigin::Global { name, targets },
        }
    }
}

enum ReferenceOrigin {
    Local {
        target: PsiTarget,
        definition_index: usize,
    },
    Global {
        name: String,
        targets: Vec<PsiTarget>,
    },
    None,
}

fn target_from_symbol(path: &Path, symbol: &crate::language::psi::PsiSymbol) -> PsiTarget {
    PsiTarget {
        path: path.to_path_buf(),
        range: symbol.range,
        selection_range: symbol.selection_range,
        name: symbol.name.clone(),
        kind: symbol.kind,
        definition_kind: None,
    }
}

fn target_from_local_definition(
    path: &Path,
    definition: &crate::language::psi::PsiLocalDefinition,
) -> PsiTarget {
    PsiTarget {
        path: path.to_path_buf(),
        range: definition.range,
        selection_range: definition.range,
        name: definition.name.clone(),
        kind: outline_kind_for_local(&definition.kind),
        definition_kind: Some(definition.kind.clone()),
    }
}

fn outline_kind_for_local(kind: &str) -> OutlineKind {
    if kind.contains("parameter") || kind.contains("variable") || kind == "var" {
        OutlineKind::Variable
    } else if kind.contains("method") {
        OutlineKind::Method
    } else if kind.contains("function") {
        OutlineKind::Function
    } else if kind.contains("type") {
        OutlineKind::Type
    } else if kind.contains("namespace") {
        OutlineKind::Namespace
    } else if kind.contains("macro") {
        OutlineKind::Macro
    } else if kind.contains("field") {
        OutlineKind::Field
    } else {
        OutlineKind::Other
    }
}

fn resolve_local_definition(
    file: &PsiFile,
    reference: &crate::language::psi::PsiLocalReference,
) -> Option<usize> {
    let mut scope = reference
        .scope
        .or_else(|| file.innermost_scope_at(reference.range.start));
    let mut guard = 0usize;
    while let Some(scope_index) = scope {
        let mut best: Option<(usize, usize)> = None;
        for (index, definition) in file.local_definitions.iter().enumerate() {
            if definition.name != reference.name
                || definition.scope != Some(scope_index)
                || definition.range.start > reference.range.start
            {
                continue;
            }
            if best.is_none_or(|(start, _)| definition.range.start >= start) {
                best = Some((definition.range.start, index));
            }
        }
        if let Some((_, index)) = best {
            return Some(index);
        }
        scope = file
            .scopes
            .get(scope_index as usize)
            .and_then(|scope| scope.parent);
        guard += 1;
        if guard > file.scopes.len().saturating_add(1) {
            break;
        }
    }
    // 无作用域信息的极简 provider：退化为同文件内同名字、位于引用之前且最近的声明。
    if file.scopes.is_empty() {
        return file
            .local_definitions
            .iter()
            .enumerate()
            .filter(|(_, definition)| {
                definition.name == reference.name && definition.range.start <= reference.range.start
            })
            .max_by_key(|(_, definition)| definition.range.start)
            .map(|(index, _)| index);
    }
    None
}

/// Stub declarations are index candidates, not authoritative byte ranges for rename.
fn verify_rename_declarations(
    file: &PsiFile,
    targets: &[PsiTarget],
    name: &str,
) -> Result<bool, PsiError> {
    let mut contains_target = false;
    for target in targets.iter().filter(|target| target.path == file.path) {
        contains_target = true;
        if !file
            .symbols
            .iter()
            .any(|symbol| symbol.name == name && symbol.selection_range == target.selection_range)
        {
            return Err(PsiError::Parse(format!(
                "重命名声明的索引已过期: {}",
                file.path.display()
            )));
        }
    }
    Ok(contains_target)
}

#[allow(clippy::too_many_arguments)]
fn collect_occurrences_in_file(
    provider: &Arc<dyn PsiLanguageProvider>,
    file: &PsiFile,
    text: &str,
    path: &Path,
    name: &str,
    targets: &[PsiTarget],
    include_declaration: bool,
    out: &mut BTreeMap<(PathBuf, usize, usize), PsiReferenceMatch>,
    cancel: &CancelToken,
) -> Result<(), PsiError> {
    let ranges = provider
        .reference_ranges_in_file(file, text, name)
        .unwrap_or_else(|| default_reference_ranges(file, text, name));
    for range in ranges {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        if range.slice(text) != Some(name) {
            continue;
        }
        let is_target_declaration = targets
            .iter()
            .any(|target| target.path == path && target.selection_range == range);
        let is_symbol_declaration = file
            .symbols
            .iter()
            .any(|symbol| symbol.selection_range == range);
        if is_symbol_declaration {
            if include_declaration && is_target_declaration {
                out.insert(
                    (path.to_path_buf(), range.start, range.end),
                    PsiReferenceMatch {
                        path: path.to_path_buf(),
                        range,
                        name: name.to_string(),
                    },
                );
            }
            continue;
        }
        if file
            .local_definitions
            .iter()
            .any(|definition| definition.range == range && definition.name == name)
        {
            if include_declaration && is_target_declaration {
                out.insert(
                    (path.to_path_buf(), range.start, range.end),
                    PsiReferenceMatch {
                        path: path.to_path_buf(),
                        range,
                        name: name.to_string(),
                    },
                );
            }
            continue;
        }
        if let Some(reference) = file
            .local_references
            .iter()
            .find(|reference| reference.range == range && reference.name == name)
            && resolve_local_definition(file, reference).is_some()
        {
            continue;
        }
        if is_target_declaration && !include_declaration {
            continue;
        }
        out.insert(
            (path.to_path_buf(), range.start, range.end),
            PsiReferenceMatch {
                path: path.to_path_buf(),
                range,
                name: name.to_string(),
            },
        );
    }
    Ok(())
}

fn default_reference_ranges(file: &PsiFile, text: &str, name: &str) -> Vec<PsiByteRange> {
    let mut ranges: Vec<PsiByteRange> = file
        .nodes
        .iter()
        .filter(|node| node.children.is_empty() && node.range.slice(text) == Some(name))
        .map(|node| node.range)
        .collect();
    ranges.extend(
        file.local_references
            .iter()
            .filter(|reference| reference.name == name)
            .map(|reference| reference.range),
    );
    ranges.sort_by_key(|range| (range.start, range.end));
    ranges.dedup();
    ranges
}

fn identifier_range_at(text: &str, offset: usize) -> Option<PsiByteRange> {
    let is_identifier = |ch: char| ch.is_alphanumeric() || ch == '_';
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let mut anchor = offset;
    let starts_identifier = text[anchor..].chars().next().is_some_and(is_identifier);
    if !starts_identifier {
        if anchor == 0 {
            return None;
        }
        let previous = text[..anchor].chars().next_back()?;
        if !is_identifier(previous) {
            return None;
        }
        anchor -= previous.len_utf8();
    }
    let mut start = anchor;
    while start > 0 {
        let previous = text[..start].chars().next_back()?;
        if is_identifier(previous) {
            start -= previous.len_utf8();
        } else {
            break;
        }
    }
    let mut end = anchor;
    while end < text.len() {
        let next = text[end..].chars().next()?;
        if is_identifier(next) {
            end += next.len_utf8();
        } else {
            break;
        }
    }
    (start < end).then_some(PsiByteRange::new(start, end))
}

pub(super) fn normalize_outcome(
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
    range: PsiByteRange,
    named: bool,
) -> crate::language::psi::PsiNode {
    crate::language::psi::PsiNode {
        id,
        kind: kind.into(),
        parent,
        children,
        range,
        named,
    }
}
