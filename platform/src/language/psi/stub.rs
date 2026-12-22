//! PSI Stub 树与 StubIndex（PSI-2）：只保存外部可见声明，供非打开文件/跨文件符号
//! 定位、workspace symbols 与后续引用解析使用；对应 IntelliJ `StubTree`/`StubIndex`。
//!
//! 轻量实现选择：stub 由 provider 直接从 CST + tags 查询生成（`LightStubBuilder` 等价），
//! 不构建完整 PSI arena；索引按名字路由到候选文件，文件更新/删除自动重建该文件贡献。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::language::OutlineKind;

use super::types::{PsiByteRange, PsiFile};
use super::view::PsiFileView;

/// 稳定内容 hash（FNV-1a 64-bit，仅用于缓存/失效标识，不作安全用途）。
pub fn stable_content_hash(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 单条外部可见声明 stub（无行为 bean，对应 IntelliJ `StubElement` 的最小字段集）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiStub {
    pub language_id: String,
    pub kind: OutlineKind,
    pub name: String,
    pub range: PsiByteRange,
    pub selection_range: PsiByteRange,
    #[serde(default)]
    pub detail: Option<String>,
    /// 直接容器名（函数/结构体/命名空间等）；顶层为 None。
    #[serde(default)]
    pub container: Option<String>,
    /// provider 计算的限定名（语言特定分隔符由 provider 决定）。
    #[serde(default)]
    pub qualified_name: Option<String>,
    /// 注入片段符号的来源语言（宿主 stub 为 `None`，注入 stub 为片段语言如 `"rust"`）。
    #[serde(default)]
    pub source_language: Option<String>,
}

impl PsiStub {
    pub fn new(
        language_id: impl Into<String>,
        kind: OutlineKind,
        name: impl Into<String>,
        range: PsiByteRange,
        selection_range: PsiByteRange,
    ) -> Self {
        Self {
            language_id: language_id.into(),
            kind,
            name: name.into(),
            range,
            selection_range,
            detail: None,
            container: None,
            qualified_name: None,
            source_language: None,
        }
    }

    pub fn with_detail(mut self, detail: Option<String>) -> Self {
        self.detail = detail;
        self
    }

    pub fn with_container(mut self, container: Option<String>) -> Self {
        self.container = container;
        self
    }

    pub fn with_qualified_name(mut self, qualified_name: Option<String>) -> Self {
        self.qualified_name = qualified_name;
        self
    }

    pub fn with_source_language(mut self, source_language: Option<String>) -> Self {
        self.source_language = source_language;
        self
    }
}

/// 单文件 stub 树（对应 IntelliJ StubTree；带内容 hash/provider revision 便于失效）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiStubTree {
    pub path: PathBuf,
    pub language_id: String,
    pub content_hash: u64,
    pub provider_revision: u64,
    pub stubs: Vec<PsiStub>,
}

impl PsiStubTree {
    pub fn empty(
        path: impl Into<PathBuf>,
        language_id: impl Into<String>,
        text: &str,
        provider_revision: u64,
    ) -> Self {
        Self {
            path: path.into(),
            language_id: language_id.into(),
            content_hash: stable_content_hash(text),
            provider_revision,
            stubs: Vec::new(),
        }
    }

    pub fn new(
        path: impl Into<PathBuf>,
        language_id: impl Into<String>,
        text: &str,
        provider_revision: u64,
        stubs: Vec<PsiStub>,
    ) -> Self {
        Self {
            path: path.into(),
            language_id: language_id.into(),
            content_hash: stable_content_hash(text),
            provider_revision,
            stubs,
        }
    }

    /// 轻量从已解析 PSI 文件派生 stub 树（provider 未覆盖专用 stub 查询时的默认回退）。
    /// 只保留 `PsiFile::symbols` 中的外部可见声明与容器/限定名。
    pub fn from_psi_file(file: &PsiFile, text: &str) -> Self {
        let stubs = stubs_for_file(file, |range| range);
        Self::new(
            file.path.clone(),
            file.language_id.clone(),
            text,
            file.provider_revision,
            stubs,
        )
    }

    /// 从文件视图派生 stub 树：宿主声明 + 注入片段声明（注入符号范围映射回宿主字节、
    /// `source_language`/`detail` 标记来源语言，根语言保持宿主以匹配 provider revision 校验）。
    pub fn from_file_view(view: &PsiFileView, host_text: &str) -> Self {
        let mut stubs = stubs_for_file(&view.host, |range| range);
        for injection in &view.injections {
            let mut injected = stubs_for_file(&injection.file, |range| {
                injection.local_to_host_range(range)
            });
            let prefix = format!("[{}]", injection.language_id);
            for stub in &mut injected {
                stub.language_id = view.host_language_id.clone();
                stub.source_language = Some(injection.language_id.clone());
                stub.detail = Some(match stub.detail.as_deref() {
                    Some(detail) if !detail.is_empty() => format!("{prefix} {detail}"),
                    _ => prefix.clone(),
                });
            }
            stubs.extend(injected);
        }
        Self::new(
            view.path.clone(),
            view.host_language_id.clone(),
            host_text,
            view.host.provider_revision,
            stubs,
        )
    }

    pub fn is_empty(&self) -> bool {
        self.stubs.is_empty()
    }
}

fn stubs_for_file(
    file: &PsiFile,
    map_range: impl Fn(PsiByteRange) -> PsiByteRange,
) -> Vec<PsiStub> {
    let mut qualified: Vec<Option<String>> = Vec::with_capacity(file.symbols.len());
    let mut stubs = Vec::with_capacity(file.symbols.len());
    for symbol in &file.symbols {
        let parent = symbol
            .parent
            .and_then(|parent| usize::try_from(parent).ok())
            .and_then(|parent| file.symbols.get(parent));
        let container = parent.map(|parent| parent.name.clone());
        let parent_qualified = symbol
            .parent
            .and_then(|parent| usize::try_from(parent).ok())
            .and_then(|parent| qualified.get(parent).cloned().flatten());
        let qualified_name = match parent_qualified {
            Some(prefix) if !prefix.is_empty() => Some(format!("{prefix}::{}", symbol.name)),
            _ => Some(symbol.name.clone()),
        };
        qualified.push(qualified_name.clone());
        stubs.push(
            PsiStub::new(
                file.language_id.clone(),
                symbol.kind,
                symbol.name.clone(),
                map_range(symbol.range),
                map_range(symbol.selection_range),
            )
            .with_detail(symbol.detail.clone())
            .with_container(container)
            .with_qualified_name(qualified_name),
        );
    }
    stubs
}

/// 索引查询结果：文件路径 + stub 条目。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiStubRef {
    pub path: PathBuf,
    pub stub: PsiStub,
}

impl PsiStubRef {
    pub fn location(&self) -> (&Path, PsiByteRange) {
        (&self.path, self.stub.selection_range)
    }
}

#[derive(Default)]
struct StubIndexInner {
    files: BTreeMap<PathBuf, PsiStubTree>,
    by_name: BTreeMap<String, BTreeSet<PathBuf>>,
    generation: u64,
}

/// 可克隆、线程安全的 Project 级 Stub 索引（名字 → 候选文件 → stub 条目）。
#[derive(Clone, Default)]
pub struct PsiStubIndex {
    inner: Arc<RwLock<StubIndexInner>>,
}

impl std::fmt::Debug for PsiStubIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PsiStubIndex")
            .field("files", &self.file_count())
            .field("stubs", &self.stub_count())
            .field("generation", &self.generation())
            .finish()
    }
}

impl PsiStubIndex {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, StubIndexInner> {
        self.inner
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, StubIndexInner> {
        self.inner
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn remove_file_from(inner: &mut StubIndexInner, path: &Path) -> bool {
        let Some(old) = inner.files.remove(path) else {
            return false;
        };
        for stub in &old.stubs {
            let empty = if let Some(paths) = inner.by_name.get_mut(&stub.name) {
                paths.remove(path);
                paths.is_empty()
            } else {
                false
            };
            if empty {
                inner.by_name.remove(&stub.name);
            }
        }
        true
    }

    /// 写入/替换单文件 stub 树（文件内容或 provider revision 变化时替换并清理旧名字路由）。
    pub fn update(&self, tree: PsiStubTree) -> u64 {
        let path = tree.path.clone();
        let mut inner = self.write();
        Self::remove_file_from(&mut inner, &path);
        for stub in &tree.stubs {
            inner
                .by_name
                .entry(stub.name.clone())
                .or_default()
                .insert(path.clone());
        }
        inner.files.insert(path, tree);
        inner.generation = inner.generation.wrapping_add(1).max(1);
        inner.generation
    }

    pub fn remove_file(&self, path: &Path) -> bool {
        let mut inner = self.write();
        let removed = Self::remove_file_from(&mut inner, path);
        if removed {
            inner.generation = inner.generation.wrapping_add(1).max(1);
        }
        removed
    }

    pub fn clear(&self) -> usize {
        let mut inner = self.write();
        let removed = inner.files.len();
        inner.files.clear();
        inner.by_name.clear();
        if removed > 0 {
            inner.generation = inner.generation.wrapping_add(1).max(1);
        }
        removed
    }

    pub fn generation(&self) -> u64 {
        self.read().generation
    }

    pub fn file_count(&self) -> usize {
        self.read().files.len()
    }

    pub fn stub_count(&self) -> usize {
        self.read()
            .files
            .values()
            .map(|tree| tree.stubs.len())
            .sum()
    }

    pub fn tree_for(&self, path: &Path) -> Option<PsiStubTree> {
        self.read().files.get(path).cloned()
    }

    pub fn stubs_in_file(&self, path: &Path) -> Vec<PsiStub> {
        self.read()
            .files
            .get(path)
            .map(|tree| tree.stubs.clone())
            .unwrap_or_default()
    }

    /// 指定语言的全部已索引 stub 文件路径（引用/重命名候选文件扫描使用）。
    pub fn file_paths_for_language(&self, language_id: &str) -> Vec<PathBuf> {
        let language_id = language_id.trim();
        self.read()
            .files
            .iter()
            .filter(|(_, tree)| tree.language_id == language_id)
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// 精确名字查找候选声明（按路径/stub 顺序稳定排序）。
    pub fn lookup_exact(&self, name: &str) -> Vec<PsiStubRef> {
        let inner = self.read();
        let Some(paths) = inner.by_name.get(name) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for path in paths {
            if let Some(tree) = inner.files.get(path) {
                for stub in &tree.stubs {
                    if stub.name == name {
                        out.push(PsiStubRef {
                            path: path.clone(),
                            stub: stub.clone(),
                        });
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            a.stub
                .name
                .cmp(&b.stub.name)
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| {
                    a.stub
                        .selection_range
                        .start
                        .cmp(&b.stub.selection_range.start)
                })
        });
        out
    }

    /// 按名字与语言精确查找 stub 候选（workspace symbol/PSI 解析使用）。
    pub fn lookup_exact_for_language(&self, name: &str, language_id: &str) -> Vec<PsiStubRef> {
        let language_id = language_id.trim();
        self.lookup_exact(name)
            .into_iter()
            .filter(|entry| entry.stub.language_id == language_id)
            .collect()
    }

    /// 名称子串搜索（大小写不敏感；空查询返回全部，默认按名字/路径/位置排序并去重）。
    pub fn search(&self, query: &str) -> Vec<PsiStubRef> {
        self.search_filtered(query, None, usize::MAX)
    }

    /// 按语言过滤的名称搜索，带结果上限（新消费者/workspace symbol 查询使用）。
    pub fn search_for_language(
        &self,
        query: &str,
        language_id: &str,
        limit: usize,
    ) -> Vec<PsiStubRef> {
        self.search_filtered(query, Some(language_id.trim()), limit)
    }

    fn search_filtered(
        &self,
        query: &str,
        language_id: Option<&str>,
        limit: usize,
    ) -> Vec<PsiStubRef> {
        if limit == 0 {
            return Vec::new();
        }
        let needle = query.trim().to_lowercase();
        let inner = self.read();
        let mut out = Vec::new();
        for (path, tree) in &inner.files {
            for stub in &tree.stubs {
                if language_id.is_some_and(|language| stub.language_id != language) {
                    continue;
                }
                if needle.is_empty() || stub.name.to_lowercase().contains(&needle) {
                    out.push(PsiStubRef {
                        path: path.clone(),
                        stub: stub.clone(),
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            a.stub
                .name
                .cmp(&b.stub.name)
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| {
                    a.stub
                        .selection_range
                        .start
                        .cmp(&b.stub.selection_range.start)
                })
        });
        out.dedup_by(|a, b| {
            a.path == b.path
                && a.stub.selection_range == b.stub.selection_range
                && a.stub.name == b.stub.name
        });
        out
    }
}

#[derive(Default)]
struct StampState {
    project: u64,
    provider: u64,
    index: u64,
    files: BTreeMap<PathBuf, u64>,
}

/// PSI 版本戳（对应 IntelliJ `PsiModificationTracker`/`CachedValue` 依赖戳）：
/// 解析/引用/重命名缓存按文件、provider、索引 generation 判断有效性。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PsiStampSnapshot {
    pub project: u64,
    pub provider: u64,
    pub index: u64,
}

#[derive(Clone, Default)]
pub struct PsiStamps {
    inner: Arc<RwLock<StampState>>,
}

impl std::fmt::Debug for PsiStamps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PsiStamps")
            .field("project", &self.project_stamp())
            .field("provider", &self.provider_stamp())
            .field("index", &self.index_stamp())
            .finish()
    }
}

impl PsiStamps {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bump_file(&self, path: &Path) -> u64 {
        let mut inner = self.write();
        let stamp = inner
            .files
            .get(path)
            .copied()
            .unwrap_or(0)
            .wrapping_add(1)
            .max(1);
        inner.files.insert(path.to_path_buf(), stamp);
        inner.project = inner.project.wrapping_add(1).max(1);
        inner.project
    }

    pub fn file_stamp(&self, path: &Path) -> u64 {
        self.read().files.get(path).copied().unwrap_or(0)
    }

    pub fn bump_provider(&self) -> u64 {
        let mut inner = self.write();
        inner.provider = inner.provider.wrapping_add(1).max(1);
        inner.project = inner.project.wrapping_add(1).max(1);
        inner.provider
    }

    pub fn provider_stamp(&self) -> u64 {
        self.read().provider
    }

    pub fn bump_index(&self) -> u64 {
        let mut inner = self.write();
        inner.index = inner.index.wrapping_add(1).max(1);
        inner.project = inner.project.wrapping_add(1).max(1);
        inner.index
    }

    pub fn index_stamp(&self) -> u64 {
        self.read().index
    }

    pub fn project_stamp(&self) -> u64 {
        self.read().project
    }

    pub fn snapshot(&self) -> PsiStampSnapshot {
        let inner = self.read();
        PsiStampSnapshot {
            project: inner.project,
            provider: inner.provider,
            index: inner.index,
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, StampState> {
        self.inner
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, StampState> {
        self.inner
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}
