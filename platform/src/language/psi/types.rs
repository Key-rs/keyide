//! 轻量 PSI 核心类型（PSI-1，参考 IntelliJ Community PSI 设计）：
//! 不可变文件快照、节点 arena、中性符号/诊断 side table 与 `PsiElementRef` 视图。
//!
//! 平台不依赖 tree-sitter/lsp-types/GPUI；语言相关节点 kind、符号、诊断由静态受信
//! `PsiLanguageProvider` 贡献，消费者只读写这些中性 DTO。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::language::OutlineKind;

/// 文件内节点 id（arena 下标，不跨版本持久化）。
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct PsiNodeId(pub u32);

impl PsiNodeId {
    pub const ROOT: Self = Self(0);

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// UTF-8 字节区间（端点均落在字符边界；跨语言位置换算由调用方完成）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PsiByteRange {
    pub start: usize,
    pub end: usize,
}

impl PsiByteRange {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub const fn empty(offset: usize) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    pub const fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    pub fn contains_offset(&self, offset: usize) -> bool {
        offset >= self.start && offset < self.end
    }

    pub fn slice<'a>(&self, text: &'a str) -> Option<&'a str> {
        if self.start > self.end || self.end > text.len() {
            return None;
        }
        text.get(self.start..self.end)
    }
}

/// PSI 树节点（CST/AST 之上的一层不可变快照；父子/子节点用 arena id 表示）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiNode {
    pub id: PsiNodeId,
    pub kind: String,
    pub parent: Option<PsiNodeId>,
    pub children: Vec<PsiNodeId>,
    pub range: PsiByteRange,
    pub named: bool,
}

/// 符号（对应 IntelliJ 的 `PsiNamedElement` 声明语义；平铺 side table + parent 链）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiSymbol {
    pub name: String,
    pub kind: OutlineKind,
    pub range: PsiByteRange,
    pub selection_range: PsiByteRange,
    pub detail: Option<String>,
    /// 父符号在 `PsiFile::symbols` 中的下标；顶层为 `None`。
    pub parent: Option<u32>,
    /// 对应 PSI 节点（若 provider 能关联到具体节点）。
    pub node: Option<PsiNodeId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PsiSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

/// 作用域节点（由 locals 查询的 `@local.scope` 捕获；`parent` 为外层作用域下标）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiScope {
    pub range: PsiByteRange,
    pub parent: Option<u32>,
}

/// 本地声明（参数/局部变量/局部类型等；对应 IntelliJ 的局部 `PsiNamedElement`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiLocalDefinition {
    pub name: String,
    /// 捕获后缀，例如 `variable.parameter` / `variable.mutable` / `type`。
    pub kind: String,
    pub range: PsiByteRange,
    pub scope: Option<u32>,
    pub node: Option<PsiNodeId>,
}

/// 本地引用（对应 `PsiReference` 的局部解析候选，range 为标识符节点范围）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiLocalReference {
    pub name: String,
    pub range: PsiByteRange,
    pub scope: Option<u32>,
    pub node: Option<PsiNodeId>,
}

/// PSI 解析目标（供定义跳转/引用/重命名/路由统一消费）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiTarget {
    pub path: PathBuf,
    pub range: PsiByteRange,
    pub selection_range: PsiByteRange,
    pub name: String,
    pub kind: OutlineKind,
    pub definition_kind: Option<String>,
}

impl PsiTarget {
    pub fn matches_location(&self, path: &Path, range: PsiByteRange) -> bool {
        self.path == path && self.selection_range == range
    }
}

/// 引用解析结果（对应 IntelliJ `PsiReference.resolve` / `multiResolve` + soft 标记）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiResolveResult {
    pub targets: Vec<PsiTarget>,
    /// soft reference：找不到目标不视为错误。
    pub is_soft: bool,
    /// 多候选/歧义（对应 `PsiPolyVariantReference`）。
    pub is_poly_variant: bool,
}

impl PsiResolveResult {
    pub fn resolved(target: PsiTarget) -> Self {
        Self {
            targets: vec![target],
            is_soft: false,
            is_poly_variant: false,
        }
    }

    pub fn single(&self) -> Option<&PsiTarget> {
        (self.targets.len() == 1).then(|| &self.targets[0])
    }

    pub fn is_resolved(&self) -> bool {
        !self.targets.is_empty()
    }
}

/// 引用搜索结果条目（定义处或引用处）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiReferenceMatch {
    pub path: PathBuf,
    pub range: PsiByteRange,
    pub name: String,
}

impl PsiReferenceMatch {
    pub fn location(&self) -> (&Path, PsiByteRange) {
        (&self.path, self.range)
    }
}

/// PSI 本地重命名/编辑产生的字节范围编辑；后续由 DocumentService 校验版本并原子应用。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiTextEdit {
    pub path: PathBuf,
    pub range: PsiByteRange,
    pub new_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiRenamePlan {
    pub target: PsiTarget,
    pub edits: Vec<PsiTextEdit>,
    /// Exact text used to determine byte ranges for every edited file.
    pub expected_text: BTreeMap<PathBuf, String>,
    /// 当前只基于本地缓存/引用解析，不含跨文件完整搜索时为 true。
    pub is_local_only: bool,
}

/// 语法解析阶段诊断（后续由 LSP 路由与语义诊断合并/去重）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiDiagnostic {
    pub range: PsiByteRange,
    pub severity: PsiSeverity,
    pub message: String,
    pub code: Option<String>,
}

/// 不可变 PSI 文件快照（`Arc<PsiFile>` 跨后台任务共享；编辑生成新版本）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsiFile {
    pub path: PathBuf,
    pub language_id: String,
    pub document_version: u64,
    pub provider_revision: u64,
    pub text_len: usize,
    pub root: PsiNodeId,
    pub nodes: Vec<PsiNode>,
    pub symbols: Vec<PsiSymbol>,
    #[serde(default)]
    pub scopes: Vec<PsiScope>,
    #[serde(default)]
    pub local_definitions: Vec<PsiLocalDefinition>,
    #[serde(default)]
    pub local_references: Vec<PsiLocalReference>,
    pub diagnostics: Vec<PsiDiagnostic>,
    pub has_errors: bool,
}

impl PsiFile {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        path: impl Into<PathBuf>,
        language_id: impl Into<String>,
        document_version: u64,
        provider_revision: u64,
        text_len: usize,
        root: PsiNode,
        nodes: Vec<PsiNode>,
    ) -> Self {
        Self {
            path: path.into(),
            language_id: language_id.into(),
            document_version,
            provider_revision,
            text_len,
            root: root.id,
            nodes,
            symbols: Vec::new(),
            scopes: Vec::new(),
            local_definitions: Vec::new(),
            local_references: Vec::new(),
            diagnostics: Vec::new(),
            has_errors: false,
        }
    }

    pub fn node(&self, id: PsiNodeId) -> Option<&PsiNode> {
        self.nodes.get(id.index())
    }

    pub fn root_node(&self) -> Option<&PsiNode> {
        self.node(self.root)
    }

    /// 构造带文件句柄的 PSI 元素引用；id 越界返回 `None`。
    pub fn element(self: &Arc<Self>, id: PsiNodeId) -> Option<PsiElementRef> {
        self.node(id)?;
        Some(PsiElementRef {
            file: Arc::clone(self),
            id,
        })
    }

    pub fn root_element(self: &Arc<Self>) -> Option<PsiElementRef> {
        self.element(self.root)
    }

    /// 查找包含指定字节偏移的最深命名节点（对应 `PsiFile.findElementAt(offset)`）。
    pub fn node_at_offset(&self, offset: usize) -> Option<PsiNodeId> {
        let mut current = self.root;
        loop {
            let node = self.node(current)?;
            if !node.range.contains_offset(offset) {
                return None;
            }
            let child = node.children.iter().copied().find(|child_id| {
                self.node(*child_id)
                    .is_some_and(|child| child.range.contains_offset(offset))
            });
            match child {
                Some(child_id) => current = child_id,
                None => return Some(current),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 返回包含指定字节偏移的最内层作用域下标。
    pub fn innermost_scope_at(&self, offset: usize) -> Option<u32> {
        self.scopes
            .iter()
            .enumerate()
            .filter(|(_, scope)| {
                offset >= scope.range.start && offset < scope.range.end.max(scope.range.start + 1)
            })
            .min_by_key(|(_, scope)| scope.range.len())
            .map(|(index, _)| u32::try_from(index).unwrap_or(u32::MAX))
    }

    pub fn local_definition_at(&self, offset: usize) -> Option<(usize, &PsiLocalDefinition)> {
        self.local_definitions
            .iter()
            .enumerate()
            .find(|(_, definition)| definition.range.contains_offset(offset))
    }

    pub fn local_reference_at(&self, offset: usize) -> Option<(usize, &PsiLocalReference)> {
        self.local_references
            .iter()
            .enumerate()
            .find(|(_, reference)| reference.range.contains_offset(offset))
    }
}

/// `PsiFile` 的轻量元素引用：持有不可变文件快照与节点 id，模拟 IntelliJ `PsiElement`
/// 的 parent/children/containingFile 访问。
#[derive(Clone)]
pub struct PsiElementRef {
    file: Arc<PsiFile>,
    id: PsiNodeId,
}

impl PsiElementRef {
    pub fn id(&self) -> PsiNodeId {
        self.id
    }

    pub fn file(&self) -> &Arc<PsiFile> {
        &self.file
    }

    pub fn containing_file(&self) -> &Arc<PsiFile> {
        &self.file
    }

    pub fn node(&self) -> Option<&PsiNode> {
        self.file.node(self.id)
    }

    pub fn kind(&self) -> Option<&str> {
        self.node().map(|node| node.kind.as_str())
    }

    pub fn range(&self) -> Option<PsiByteRange> {
        self.node().map(|node| node.range)
    }

    pub fn named(&self) -> bool {
        self.node().is_some_and(|node| node.named)
    }

    pub fn parent(&self) -> Option<PsiElementRef> {
        let parent = self.node()?.parent?;
        self.file.element(parent)
    }

    pub fn children(&self) -> Vec<PsiElementRef> {
        let Some(node) = self.node() else {
            return Vec::new();
        };
        node.children
            .iter()
            .filter_map(|child| self.file.element(*child))
            .collect()
    }

    pub fn text<'a>(&self, text: &'a str) -> Option<&'a str> {
        self.range()?.slice(text)
    }
}

impl std::fmt::Debug for PsiElementRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PsiElementRef")
            .field("path", &self.file.path)
            .field("id", &self.id)
            .field("kind", &self.kind())
            .field("range", &self.range())
            .finish()
    }
}
