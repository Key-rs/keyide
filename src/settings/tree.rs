//! 设置分类树模型（P7.1）：节点种类、查找/路径与搜索命中。
//!
//! 静态分类由 `catalog.rs` 构建；插件页在 `catalog::build_tree` 里合并到
//! “其他设置”分组。渲染只消费这里的节点与查询结果，不直接读 catalog。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeKind {
    /// 分组或带子页的复合配置页：点击显示说明 + 子页链接总览。
    Group,
    /// 未实现的普通页面：显示占位说明。
    Placeholder,
    Run,
    Debug,
    Test,
    Plugin,
}

#[derive(Clone, Debug)]
pub(super) struct TreeNode {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub kind: NodeKind,
    pub plugin: Option<String>,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn group(id: &str, title: &str, description: &str, children: Vec<TreeNode>) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            description: description.to_string(),
            keywords: Vec::new(),
            kind: NodeKind::Group,
            plugin: None,
            children,
        }
    }

    pub fn leaf(id: &str, title: &str) -> Self {
        Self::leaf_with(
            id,
            title,
            &format!("配置“{title}”相关选项。"),
            NodeKind::Placeholder,
        )
    }

    pub fn leaf_with(id: &str, title: &str, description: &str, kind: NodeKind) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            description: description.to_string(),
            keywords: Vec::new(),
            kind,
            plugin: None,
            children: Vec::new(),
        }
    }

    pub fn with_keywords(mut self, keywords: &str) -> Self {
        self.keywords = keywords.split_whitespace().map(str::to_string).collect();
        self
    }

    pub fn with_description(mut self, description: &str, keywords: &str) -> Self {
        self.description = description.to_string();
        self.with_keywords(keywords)
    }

    pub fn with_plugin(mut self, plugin: &str) -> Self {
        self.plugin = Some(plugin.to_string());
        self
    }

    pub fn has_children(&self) -> bool {
        !self.children.is_empty()
    }

    fn haystack(&self) -> String {
        format!(
            "{} {} {} {}",
            self.id,
            self.title,
            self.description,
            self.keywords.join(" ")
        )
        .to_lowercase()
    }

    fn matches_tokens(&self, tokens: &[String]) -> bool {
        if tokens.is_empty() {
            return true;
        }
        let haystack = self.haystack();
        tokens.iter().all(|token| haystack.contains(token))
    }

    fn visible_tokens(&self, tokens: &[String]) -> bool {
        if tokens.is_empty() {
            return true;
        }
        self.matches_tokens(tokens)
            || self
                .children
                .iter()
                .any(|child| child.visible_tokens(tokens))
    }

    fn first_matching_leaf<'a>(&'a self, tokens: &[String]) -> Option<&'a TreeNode> {
        if !self.visible_tokens(tokens) {
            return None;
        }
        if self.kind != NodeKind::Group && self.matches_tokens(tokens) {
            return Some(self);
        }
        self.children
            .iter()
            .find_map(|child| child.first_matching_leaf(tokens))
    }

    fn first_visible_node<'a>(&'a self, tokens: &[String]) -> Option<&'a TreeNode> {
        if !self.visible_tokens(tokens) {
            return None;
        }
        if tokens.is_empty() || self.matches_tokens(tokens) {
            return Some(self);
        }
        self.children
            .iter()
            .find_map(|child| child.first_visible_node(tokens))
    }
}

pub(super) fn query_tokens(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|token| token.to_lowercase())
        .collect()
}

pub(super) fn find<'a>(roots: &'a [TreeNode], id: &str) -> Option<&'a TreeNode> {
    roots.iter().find_map(|node| find_in(node, id))
}

fn find_in<'a>(node: &'a TreeNode, id: &str) -> Option<&'a TreeNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_in(child, id))
}

/// 根到目标节点的 id 路径（含目标）；找不到返回 `None`。
pub(super) fn path_ids(roots: &[TreeNode], id: &str) -> Option<Vec<String>> {
    for root in roots {
        let mut path = Vec::new();
        if collect_path(root, id, &mut path) {
            return Some(path);
        }
    }
    None
}

fn collect_path(node: &TreeNode, id: &str, path: &mut Vec<String>) -> bool {
    path.push(node.id.clone());
    if node.id == id {
        return true;
    }
    if node
        .children
        .iter()
        .any(|child| collect_path(child, id, path))
    {
        return true;
    }
    path.pop();
    false
}

/// 路径上的祖先 id（不含目标自身），用于展开到可见行。
pub(super) fn ancestor_ids(roots: &[TreeNode], id: &str) -> Vec<String> {
    let mut path = path_ids(roots, id).unwrap_or_default();
    path.pop();
    path
}

/// 过滤模式下某个节点当前是否应显示。
pub(super) fn node_visible(node: &TreeNode, tokens: &[String]) -> bool {
    node.visible_tokens(tokens)
}

/// 查询下第一个可见节点；无命中返回 `None`。
pub(super) fn first_visible<'a>(roots: &'a [TreeNode], tokens: &[String]) -> Option<&'a TreeNode> {
    roots
        .iter()
        .find_map(|root| root.first_visible_node(tokens))
}

/// 查询下首个命中的非分组页；没有叶子命中时退回首个可见节点。
pub(super) fn first_match<'a>(roots: &'a [TreeNode], tokens: &[String]) -> Option<&'a TreeNode> {
    roots
        .iter()
        .find_map(|root| root.first_matching_leaf(tokens))
        .or_else(|| first_visible(roots, tokens))
}
