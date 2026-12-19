//! 轻量 PSI 核心类型（PSI-1，参考 IntelliJ Community PSI 设计）：
//! 不可变文件快照、节点 arena、中性符号/诊断 side table 与 `PsiElementRef` 视图。
//!
//! 平台不依赖 tree-sitter/lsp-types/GPUI；语言相关节点 kind、符号、诊断由静态受信
//! `PsiLanguageProvider` 贡献，消费者只读写这些中性 DTO。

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
