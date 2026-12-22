//! 设置分类树模型（P7.1）：节点种类、查找/路径与搜索命中。
//!
//! 静态分类由 `catalog.rs` 构建；插件页在 `catalog::build_tree` 里合并到
//! “其他设置”分组。渲染只消费这里的节点与查询结果，不直接读 catalog。

use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::SettingsOwner;

/// 设置树节点类型：只区分分组总览与普通设置页（页面内容由 `factory_key` 选择工厂）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// 分组或复合父页：显示标题/说明 + 子页链接总览。
    Group,
    /// 页面节点：由 `factory_key` 解析 `GroupOverview`/`SchemaForm`/`Custom(factory_key)`。
    Page,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeNode {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub kind: NodeKind,
    /// 页面内容工厂 key（Group 节点为 None）；对应统一目录节点的 `factory_key`。
    pub factory_key: Option<String>,
    /// 页面作用域（应用/工程/工作区）；纯分组为 None。
    pub scope: Option<SettingScope>,
    /// 页面/分组 owner（IDE 模块或插件）；由目录装配写入，UI 仅透传用于诊断/工厂。
    pub owner: Option<SettingsOwner>,
    /// SchemaForm 页面的可选 schema 字段/选项描述（由目录描述符提供）。
    pub fields: Vec<keyide_platform::settings_pages::SettingsField>,
    pub options: Vec<keyide_platform::ui::settings::SettingsOptionDescriptor>,
    pub plugin: Option<String>,
    pub children: Vec<TreeNode>,
    /// 工程级作用域页面标记（设置树行右显示项目范围图标）。
    pub project_scoped: bool,
}

impl TreeNode {
    pub fn group(id: &str, title: &str, description: &str, children: Vec<TreeNode>) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            description: description.to_string(),
            keywords: Vec::new(),
            kind: NodeKind::Group,
            factory_key: None,
            scope: None,
            owner: None,
            fields: Vec::new(),
            options: Vec::new(),
            plugin: None,
            children,
            project_scoped: false,
        }
    }

    pub fn leaf(id: &str, title: &str) -> Self {
        let mut node = Self::leaf_with(
            id,
            title,
            &format!("配置“{title}”相关选项。"),
            NodeKind::Page,
        );
        // 可搜索关键词：id 各段（如 build.custom-compiler → build/custom/compiler）
        // + 标题，保证设置搜索能按页面标识段命中。
        let mut keywords = Vec::new();
        for part in id.split(['.', '-', '_']).filter(|part| !part.is_empty()) {
            if !keywords.iter().any(|keyword| keyword == part) {
                keywords.push(part.to_string());
            }
        }
        if !keywords.iter().any(|keyword| keyword == title) {
            keywords.push(title.to_string());
        }
        node.keywords = keywords;
        node
    }

    pub fn leaf_with(id: &str, title: &str, description: &str, kind: NodeKind) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            description: description.to_string(),
            keywords: Vec::new(),
            kind,
            factory_key: None,
            scope: None,
            owner: None,
            fields: Vec::new(),
            options: Vec::new(),
            plugin: None,
            children: Vec::new(),
            project_scoped: false,
        }
    }

    pub fn project_scoped(mut self) -> Self {
        self.project_scoped = true;
        self.scope = Some(SettingScope::Project);
        self
    }

    pub fn in_scope(mut self, scope: SettingScope) -> Self {
        self.scope = Some(scope);
        self.project_scoped = matches!(scope, SettingScope::Project | SettingScope::Workspace);
        self
    }

    pub fn with_factory_key(mut self, factory_key: impl Into<String>) -> Self {
        self.factory_key = Some(factory_key.into());
        self
    }

    pub fn with_owner(mut self, owner: SettingsOwner) -> Self {
        self.owner = Some(owner);
        self
    }

    pub fn with_fields(
        mut self,
        fields: impl IntoIterator<Item = keyide_platform::settings_pages::SettingsField>,
    ) -> Self {
        self.fields = fields.into_iter().collect();
        self
    }

    pub fn with_options(
        mut self,
        options: impl IntoIterator<Item = keyide_platform::ui::settings::SettingsOptionDescriptor>,
    ) -> Self {
        self.options = options.into_iter().collect();
        self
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

pub fn query_tokens(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|token| token.to_lowercase())
        .collect()
}

pub fn find<'a>(roots: &'a [TreeNode], id: &str) -> Option<&'a TreeNode> {
    roots.iter().find_map(|node| find_in(node, id))
}

fn find_in<'a>(node: &'a TreeNode, id: &str) -> Option<&'a TreeNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_in(child, id))
}

/// 根到目标节点的 id 路径（含目标）；找不到返回 `None`。
pub fn path_ids(roots: &[TreeNode], id: &str) -> Option<Vec<String>> {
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
pub fn ancestor_ids(roots: &[TreeNode], id: &str) -> Vec<String> {
    let mut path = path_ids(roots, id).unwrap_or_default();
    path.pop();
    path
}

/// 目标节点的直接父节点 id（根节点返回 `None`）。
pub fn parent_id(roots: &[TreeNode], id: &str) -> Option<String> {
    fn walk(node: &TreeNode, id: &str) -> Option<String> {
        if node.id == id {
            return None;
        }
        for child in &node.children {
            if child.id == id {
                return Some(node.id.clone());
            }
            if let Some(found) = walk(child, id) {
                return Some(found);
            }
        }
        None
    }
    roots.iter().find_map(|root| walk(root, id))
}

fn flatten_ids(nodes: &[TreeNode], out: &mut Vec<String>) {
    for node in nodes {
        out.push(node.id.clone());
        flatten_ids(&node.children, out);
    }
}

fn is_usable_fallback(node: &TreeNode, tokens: &[String]) -> bool {
    node.id != "settings-empty" && node_visible(node, tokens)
}

/// 目录刷新后原选中页消失时的回退目标：
/// 1. 旧树中的父页（父分组/复合页）若仍存在且未被搜索过滤；
/// 2. 旧树中距离最近的前后相邻节点（按前序遍历），要求存在且可见；
/// 3. 空（调用方继续回退到默认页/首个可见页）。
pub fn fallback_after_removal(
    old_roots: &[TreeNode],
    old_selected: &str,
    new_roots: &[TreeNode],
    tokens: &[String],
) -> Option<String> {
    if let Some(parent) = parent_id(old_roots, old_selected)
        && let Some(node) = find(new_roots, &parent)
        && is_usable_fallback(node, tokens)
    {
        return Some(parent);
    }
    let mut order = Vec::new();
    flatten_ids(old_roots, &mut order);
    let pos = order.iter().position(|id| id == old_selected)?;
    for offset in 1..=order.len() {
        let before = pos.checked_sub(offset).and_then(|index| order.get(index));
        let after = order.get(pos + offset);
        for candidate in [before, after].into_iter().flatten() {
            if let Some(node) = find(new_roots, candidate)
                && is_usable_fallback(node, tokens)
            {
                return Some(candidate.clone());
            }
        }
    }
    None
}

/// 过滤模式下某个节点当前是否应显示。
pub fn node_visible(node: &TreeNode, tokens: &[String]) -> bool {
    node.visible_tokens(tokens)
}

/// 查询下第一个可见节点；无命中返回 `None`。
pub fn first_visible<'a>(roots: &'a [TreeNode], tokens: &[String]) -> Option<&'a TreeNode> {
    roots
        .iter()
        .find_map(|root| root.first_visible_node(tokens))
}

/// 查询下首个命中的非分组页；没有叶子命中时退回首个可见节点。
pub fn first_match<'a>(roots: &'a [TreeNode], tokens: &[String]) -> Option<&'a TreeNode> {
    roots
        .iter()
        .find_map(|root| root.first_matching_leaf(tokens))
        .or_else(|| first_visible(roots, tokens))
}

/// Search Everywhere 用的设置条目命中。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchEntry {
    pub id: String,
    pub title: String,
    pub description: String,
    pub path: String,
}

/// 按标题/关键词/描述/路径检索设置分类树，按标题匹配优先排序并截断。
pub fn search(roots: &[TreeNode], query: &str, limit: usize) -> Vec<SearchEntry> {
    let tokens = query_tokens(query);
    if tokens.is_empty() || limit == 0 {
        return Vec::new();
    }
    let needle = query.trim().to_lowercase();
    let mut scored: Vec<(u8, String, SearchEntry)> = Vec::new();
    for root in roots {
        collect_search(root, &mut Vec::new(), &tokens, &needle, &mut scored);
    }
    scored.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.cmp(&right.1))
            .then_with(|| left.2.id.cmp(&right.2.id))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, entry)| entry)
        .collect()
}

fn collect_search(
    node: &TreeNode,
    path_titles: &mut Vec<String>,
    tokens: &[String],
    needle: &str,
    out: &mut Vec<(u8, String, SearchEntry)>,
) {
    path_titles.push(node.title.clone());
    if node.matches_tokens(tokens) {
        let title = node.title.to_lowercase();
        let keyword_hit = node
            .keywords
            .iter()
            .any(|keyword| keyword.to_lowercase().contains(needle))
            || node.description.to_lowercase().contains(needle);
        let rank = if title == needle {
            0
        } else if title.starts_with(needle) {
            1
        } else if title.contains(needle) {
            2
        } else if keyword_hit {
            3
        } else {
            4
        };
        let path = path_titles.join(" > ");
        out.push((
            rank,
            path.clone(),
            SearchEntry {
                id: node.id.clone(),
                title: node.title.clone(),
                description: node.description.clone(),
                path,
            },
        ));
    }
    for child in &node.children {
        collect_search(child, path_titles, tokens, needle, out);
    }
    path_titles.pop();
}
