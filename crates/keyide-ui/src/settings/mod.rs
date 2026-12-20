//! 设置框架（UIF-5）：`SettingsCatalog` / `Configurable` / `SettingsSession` /
//! `OptionsEditorContext` / `SettingsDialog` / `SettingsNonModalDialog` / `ShowSettingsUtil` /
//! `SettingsEditor` / `ConfigurableWrapper`。
//!
//! 对应 IntelliJ `Configurable`/`ConfigurableEP`/`SettingsDialog`/`SettingsTreeView`/
//! `OptionsEditorContext`/`OptionsEditorColleague`；不出现产品目录数据/页面名。

pub mod entry_menu;
pub mod options;
pub mod providers;
pub mod schema;
pub mod ui;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use gpui_kit::{AnyElement, App, IntoElement as _, Window};

use keyide_platform::application::Application;
use keyide_platform::settings::SettingScope;
use keyide_platform::settings_pages::{self, SettingsField};
use keyide_platform::ui::dialog::ValidationInfo;
use keyide_platform::ui::settings::{
    APPLICATION_CONFIGURABLE_EP, ConfigurableEP, ConfigurableGroupDescriptor, ConfigurablePageKind,
    PROJECT_CONFIGURABLE_EP, SEARCHABLE_OPTION_CONTRIBUTOR_EP, SETTINGS_EDITOR_EP,
    SETTINGS_GROUP_EP, SettingsEditorDescriptor, SettingsOptionDescriptor,
};

/// 设置页节点种类（仅描述，不绑定产品页面实现）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsNodeKind {
    Group,
    Schema,
    Custom,
    Legacy,
}

/// 设置分类树节点。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsTreeNode {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub path: String,
    pub kind: SettingsNodeKind,
    pub scope: Option<SettingScope>,
    pub lazy: bool,
    pub icon: Option<String>,
    pub help_link: Option<String>,
    pub fields: Vec<SettingsField>,
    pub options: Vec<SettingsOptionDescriptor>,
    pub children: Vec<SettingsTreeNode>,
}

impl SettingsTreeNode {
    pub fn is_group(&self) -> bool {
        self.kind == SettingsNodeKind::Group
    }
}

/// 设置页描述符（目录中可打开的页）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsPageDescriptor {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub path: String,
    pub kind: SettingsNodeKind,
    pub scope: SettingScope,
    pub lazy: bool,
    pub fields: Vec<SettingsField>,
    pub options: Vec<SettingsOptionDescriptor>,
    pub icon: Option<String>,
    pub help_link: Option<String>,
    pub plugin: Option<String>,
    pub editor_id: Option<String>,
}

/// 搜索命中。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchHit {
    pub page_id: String,
    pub title: String,
    pub description: String,
    pub path: String,
    /// 命中选项 id（选项级搜索命中时给出）。
    pub option_id: Option<String>,
}

/// 设置目录（由 EP/旧设置页/产品树构建；可搜索/查询）。
#[derive(Clone, Default)]
pub struct SettingsCatalog {
    roots: Vec<SettingsTreeNode>,
    pages: BTreeMap<String, SettingsPageDescriptor>,
    parents: BTreeMap<String, String>,
    search_options: BTreeMap<String, Vec<String>>,
    editors: Vec<SettingsEditorDescriptor>,
    icons: BTreeMap<String, Option<String>>,
}

impl SettingsCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_application(application: &Application) -> Self {
        let mut catalog = Self::new();
        catalog.merge_application(application);
        catalog
    }

    /// 合并应用上的 `ConfigurableEP`/`ConfigurableGroup`/`search.optionContributor`/`settingsEditor`
    /// 以及旧 `SETTINGS_PAGE_EP`（旧页投影到同一目录模型）。
    pub fn merge_application(&mut self, application: &Application) {
        for entry in application.extensions().items(&SETTINGS_GROUP_EP) {
            let group = &*entry.value;
            self.roots.push(SettingsTreeNode {
                id: group.id.clone(),
                title: group.title.clone(),
                description: String::new(),
                keywords: group.keywords.clone(),
                path: String::new(),
                kind: SettingsNodeKind::Group,
                scope: None,
                lazy: false,
                icon: group.icon.clone(),
                help_link: None,
                fields: Vec::new(),
                options: Vec::new(),
                children: Vec::new(),
            });
        }
        for entry in application.extensions().items(&APPLICATION_CONFIGURABLE_EP) {
            self.add_ep_page(&entry.value, Some(entry.plugin.0.to_string()));
        }
        for entry in application.extensions().items(&PROJECT_CONFIGURABLE_EP) {
            self.add_ep_page(&entry.value, Some(entry.plugin.0.to_string()));
        }
        for entry in application
            .extensions()
            .items(&SEARCHABLE_OPTION_CONTRIBUTOR_EP)
        {
            let options = self
                .search_options
                .entry(entry.value.configurable_id.clone())
                .or_default();
            options.extend(entry.value.keywords.iter().cloned());
            options.extend(entry.value.options.iter().cloned());
        }
        for entry in application.extensions().items(&SETTINGS_EDITOR_EP) {
            self.editors.push((*entry.value).clone());
        }
        for entry in settings_pages::pages(application) {
            let page = &entry.value;
            if self.pages.contains_key(&page.id) {
                continue;
            }
            let node = SettingsTreeNode {
                id: page.id.clone(),
                title: page.title.clone(),
                description: page.description.clone(),
                keywords: page.keywords.clone(),
                path: String::new(),
                kind: SettingsNodeKind::Legacy,
                scope: Some(page.scope),
                lazy: page.lazy,
                icon: None,
                help_link: None,
                fields: page.fields.clone(),
                options: Vec::new(),
                children: Vec::new(),
            };
            self.insert_page_node(
                node,
                Some(entry.plugin.0.to_string()),
                page.parent.as_deref(),
            );
        }
        self.rebuild_paths_and_sort();
    }

    pub fn add_group(&mut self, group: ConfigurableGroupDescriptor) {
        if let Some(parent) = &group.parent_id {
            self.parents.insert(group.id.clone(), parent.clone());
        }
        self.icons.insert(group.id.clone(), group.icon.clone());
        self.roots.push(SettingsTreeNode {
            id: group.id,
            title: group.title,
            description: String::new(),
            keywords: group.keywords,
            path: String::new(),
            kind: SettingsNodeKind::Group,
            scope: None,
            lazy: false,
            icon: group.icon,
            help_link: None,
            fields: Vec::new(),
            options: Vec::new(),
            children: Vec::new(),
        });
        self.rebuild_paths_and_sort();
    }

    pub fn add_page(&mut self, ep: &ConfigurableEP, plugin: Option<String>) {
        self.add_ep_page(ep, plugin);
        self.rebuild_paths_and_sort();
    }

    pub fn add_legacy_page(&mut self, page: &settings_pages::Configurable, plugin: Option<String>) {
        let node = SettingsTreeNode {
            id: page.id.clone(),
            title: page.title.clone(),
            description: page.description.clone(),
            keywords: page.keywords.clone(),
            path: String::new(),
            kind: SettingsNodeKind::Legacy,
            scope: Some(page.scope),
            lazy: page.lazy,
            icon: None,
            help_link: None,
            fields: page.fields.clone(),
            options: Vec::new(),
            children: Vec::new(),
        };
        self.insert_page_node(node, plugin, page.parent.as_deref());
        self.rebuild_paths_and_sort();
    }

    fn ep_to_node(ep: &ConfigurableEP) -> SettingsTreeNode {
        let kind = match ep.kind {
            ConfigurablePageKind::Schema => SettingsNodeKind::Schema,
            ConfigurablePageKind::Custom => SettingsNodeKind::Custom,
        };
        SettingsTreeNode {
            id: ep.id.clone(),
            title: ep.display_name.clone(),
            description: ep.description.clone(),
            keywords: ep.keywords.clone(),
            path: String::new(),
            kind,
            scope: Some(ep.scope),
            lazy: ep.lazy,
            icon: None,
            help_link: ep.help_link.clone(),
            fields: ep.fields.clone(),
            options: ep.options.clone(),
            children: ep.children.iter().map(Self::ep_to_node).collect(),
        }
    }

    fn add_ep_page(&mut self, ep: &ConfigurableEP, plugin: Option<String>) {
        // 动态 EP 子页可多层嵌套；一次性递归转换后交给插入栈逐节点登记。
        let node = Self::ep_to_node(ep);
        let parent = ep.parent_id.as_deref().or(ep.group_id.as_deref());
        self.insert_page_node(node, plugin, parent);
    }

    fn insert_page_node(
        &mut self,
        node: SettingsTreeNode,
        plugin: Option<String>,
        parent: Option<&str>,
    ) {
        let mut stack = vec![(node, parent.map(str::to_string))];
        while let Some((current, parent_id)) = stack.pop() {
            let editor_id = self
                .editors
                .iter()
                .find(|editor| editor.configurable_id == current.id)
                .map(|editor| editor.id.clone());
            if let Some(parent_id) = &parent_id {
                self.parents.insert(current.id.clone(), parent_id.clone());
            }
            self.pages.insert(
                current.id.clone(),
                SettingsPageDescriptor {
                    id: current.id.clone(),
                    title: current.title.clone(),
                    description: current.description.clone(),
                    keywords: current.keywords.clone(),
                    path: current.path.clone(),
                    kind: current.kind,
                    scope: current.scope.unwrap_or(SettingScope::Application),
                    lazy: current.lazy,
                    fields: current.fields.clone(),
                    options: current.options.clone(),
                    icon: current.icon.clone(),
                    help_link: current.help_link.clone(),
                    plugin: plugin.clone(),
                    editor_id,
                },
            );
            let mut children = current.children.clone();
            children.reverse();
            for child in children {
                stack.push((child, Some(current.id.clone())));
            }
        }
    }

    fn rebuild_paths_and_sort(&mut self) {
        let existing_roots = std::mem::take(&mut self.roots);
        let mut nodes: BTreeMap<String, SettingsTreeNode> = BTreeMap::new();
        for group in existing_roots {
            nodes.insert(
                group.id.clone(),
                SettingsTreeNode {
                    children: Vec::new(),
                    ..group
                },
            );
        }
        for page in self.pages.values() {
            nodes.insert(
                page.id.clone(),
                SettingsTreeNode {
                    id: page.id.clone(),
                    title: page.title.clone(),
                    description: page.description.clone(),
                    keywords: page.keywords.clone(),
                    path: String::new(),
                    kind: page.kind,
                    scope: Some(page.scope),
                    lazy: page.lazy,
                    icon: page.icon.clone(),
                    help_link: page.help_link.clone(),
                    fields: page.fields.clone(),
                    options: page.options.clone(),
                    children: Vec::new(),
                },
            );
        }
        let mut children_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (child, parent) in &self.parents {
            if nodes.contains_key(parent) && parent != child {
                children_map
                    .entry(parent.clone())
                    .or_default()
                    .push(child.clone());
            }
        }
        for ids in children_map.values_mut() {
            ids.sort_by(|a, b| {
                let a_title = nodes.get(a).map(|n| n.title.clone()).unwrap_or_default();
                let b_title = nodes.get(b).map(|n| n.title.clone()).unwrap_or_default();
                a_title.cmp(&b_title).then_with(|| a.cmp(b))
            });
        }
        let child_ids: BTreeSet<String> = self.parents.keys().cloned().collect();
        let root_ids: Vec<String> = nodes
            .keys()
            .filter(|id| !child_ids.contains(*id))
            .cloned()
            .collect();
        fn finalize(
            id: &str,
            nodes: &mut BTreeMap<String, SettingsTreeNode>,
            children_map: &BTreeMap<String, Vec<String>>,
            prefix: &str,
        ) -> Option<SettingsTreeNode> {
            let mut node = nodes.remove(id)?;
            let path = if prefix.is_empty() {
                node.title.clone()
            } else {
                format!("{prefix} / {}", node.title)
            };
            node.path = path.clone();
            let child_ids = children_map.get(id).cloned().unwrap_or_default();
            node.children = child_ids
                .iter()
                .filter_map(|child_id| finalize(child_id, nodes, children_map, &path))
                .collect();
            Some(node)
        }
        let mut roots: Vec<SettingsTreeNode> = root_ids
            .iter()
            .filter_map(|id| finalize(id, &mut nodes, &children_map, ""))
            .collect();
        roots.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.id.cmp(&b.id)));
        fn collect_paths(nodes: &[SettingsTreeNode], out: &mut BTreeMap<String, String>) {
            for node in nodes {
                out.insert(node.id.clone(), node.path.clone());
                collect_paths(&node.children, out);
            }
        }
        let mut paths = BTreeMap::new();
        collect_paths(&roots, &mut paths);
        for (id, path) in paths {
            if let Some(page) = self.pages.get_mut(&id) {
                page.path = path;
            }
        }
        self.roots = roots;
    }

    pub fn roots(&self) -> &[SettingsTreeNode] {
        &self.roots
    }

    pub fn pages(&self) -> Vec<&SettingsPageDescriptor> {
        self.pages.values().collect()
    }

    pub fn page(&self, id: &str) -> Option<&SettingsPageDescriptor> {
        self.pages.get(id)
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn editor_for(&self, page_id: &str) -> Option<&SettingsEditorDescriptor> {
        self.editors
            .iter()
            .find(|editor| editor.configurable_id == page_id)
    }

    /// 页面的选项级描述（来自 `ConfigurableEP.options`）。
    pub fn options_for(&self, page_id: &str) -> &[SettingsOptionDescriptor] {
        self.pages
            .get(page_id)
            .map(|page| page.options.as_slice())
            .unwrap_or(&[])
    }

    /// 节点/分组图标标识（`ConfigurableGroupDescriptor.icon`）。
    pub fn icon_for(&self, id: &str) -> Option<&str> {
        self.find(id)
            .and_then(|node| node.icon.as_deref())
            .or_else(|| self.icons.get(id).and_then(|icon| icon.as_deref()))
    }

    /// 作用域标记（设置树行右图标语义：应用级/工程级）。
    pub fn scope_badge(scope: SettingScope) -> &'static str {
        match scope {
            SettingScope::Application => "application",
            SettingScope::Project => "project",
            SettingScope::Workspace => "workspace",
        }
    }

    pub fn find(&self, id: &str) -> Option<&SettingsTreeNode> {
        fn walk<'a>(nodes: &'a [SettingsTreeNode], id: &str) -> Option<&'a SettingsTreeNode> {
            for node in nodes {
                if node.id == id {
                    return Some(node);
                }
                if let Some(found) = walk(&node.children, id) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.roots, id)
    }

    pub fn path_of(&self, id: &str) -> Option<String> {
        fn walk(nodes: &[SettingsTreeNode], id: &str, prefix: &str) -> Option<String> {
            for node in nodes {
                let path = if prefix.is_empty() {
                    node.title.clone()
                } else {
                    format!("{prefix} / {}", node.title)
                };
                if node.id == id {
                    return Some(path);
                }
                if let Some(found) = walk(&node.children, id, &path) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.roots, id, "")
    }

    pub fn first_page(&self) -> Option<&SettingsPageDescriptor> {
        self.roots
            .iter()
            .find_map(|node| {
                if self.pages.contains_key(&node.id) {
                    self.pages.get(&node.id)
                } else {
                    node.children
                        .iter()
                        .find_map(|child| self.pages.get(&child.id))
                }
            })
            .or_else(|| self.pages.values().next())
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<SettingsSearchHit> {
        let tokens: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut hits: Vec<SettingsSearchHit> = self
            .pages
            .values()
            .filter_map(|page| {
                let path = self.path_of(&page.id).unwrap_or_else(|| page.title.clone());
                let mut option_hit = None;
                let mut option_text = String::new();
                for option in &page.options {
                    let text = option.search_text();
                    if option_hit.is_none()
                        && !tokens.is_empty()
                        && tokens
                            .iter()
                            .all(|token| text.to_lowercase().contains(token))
                    {
                        option_hit = Some(option.id.clone());
                    }
                    option_text.push(' ');
                    option_text.push_str(&text);
                }
                let mut haystack = format!(
                    "{} {} {} {} {}{}",
                    page.id,
                    page.title,
                    page.description,
                    page.keywords.join(" "),
                    path,
                    option_text
                );
                if let Some(options) = self.search_options.get(&page.id) {
                    haystack.push(' ');
                    haystack.push_str(&options.join(" "));
                }
                let lower = haystack.to_lowercase();
                if tokens.iter().all(|token| lower.contains(token)) {
                    Some(SettingsSearchHit {
                        page_id: page.id.clone(),
                        title: page.title.clone(),
                        description: page.description.clone(),
                        path,
                        option_id: option_hit,
                    })
                } else {
                    None
                }
            })
            .collect();
        hits.sort_by(|a, b| {
            a.title
                .cmp(&b.title)
                .then_with(|| a.page_id.cmp(&b.page_id))
        });
        hits.truncate(limit);
        hits
    }
}

/// 设置页组件契约（对应 IntelliJ `Configurable`；gpui-kit 视图由实现提供）。
pub trait Configurable {
    fn create_component(&self, _window: &mut Window, _cx: &mut App) -> AnyElement {
        gpui_kit::div().into_any_element()
    }
    fn is_modified(&self) -> bool {
        false
    }
    fn apply(&self) -> Result<(), ValidationInfo> {
        Ok(())
    }
    fn reset(&self) {}
    fn dispose_ui_resources(&self) {}
    fn display_name(&self) -> String;
    fn preferred_focused_component(&self) -> Option<String> {
        None
    }
    fn validate(&self) -> Option<ValidationInfo> {
        None
    }
}

/// 包装 EP/旧页与 Configurable 实现（对应 `ConfigurableWrapper`）。
pub struct ConfigurableWrapper {
    pub page_id: String,
    pub configurable: Rc<dyn Configurable>,
}

impl ConfigurableWrapper {
    pub fn new(page_id: impl Into<String>, configurable: Rc<dyn Configurable>) -> Self {
        Self {
            page_id: page_id.into(),
            configurable,
        }
    }

    pub fn is_modified(&self) -> bool {
        self.configurable.is_modified()
    }

    pub fn validate(&self) -> Option<ValidationInfo> {
        self.configurable.validate()
    }

    pub fn apply(&self) -> Result<(), ValidationInfo> {
        if let Some(error) = self.configurable.validate() {
            return Err(error);
        }
        self.configurable.apply()
    }

    pub fn reset(&self) {
        self.configurable.reset();
    }

    pub fn dispose_ui_resources(&self) {
        self.configurable.dispose_ui_resources();
    }
}

/// 选项编辑器监听器（对应 `OptionsEditorColleague`）。
pub trait OptionsEditorColleague {
    fn on_selection_changed(&self, _page_id: Option<&str>) {}
    fn on_modified_changed(&self, _page_id: &str, _modified: bool) {}
    fn on_errors_changed(&self, _page_id: &str, _error: Option<&str>) {}
}

type ColleagueRef = Rc<dyn OptionsEditorColleague>;

struct OptionsInner {
    current_page: Option<String>,
    modified: BTreeSet<String>,
    errors: BTreeMap<String, String>,
    parent_map: BTreeMap<String, String>,
    colleagues: Vec<ColleagueRef>,
}

/// 选项编辑器上下文（对应 `OptionsEditorContext`）：当前页/修改集合/错误集合/父子映射/事件。
#[derive(Clone)]
pub struct OptionsEditorContext {
    inner: Rc<RefCell<OptionsInner>>,
}

impl Default for OptionsEditorContext {
    fn default() -> Self {
        Self::new()
    }
}

impl OptionsEditorContext {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(OptionsInner {
                current_page: None,
                modified: BTreeSet::new(),
                errors: BTreeMap::new(),
                parent_map: BTreeMap::new(),
                colleagues: Vec::new(),
            })),
        }
    }

    pub fn add_colleague(&self, colleague: Rc<dyn OptionsEditorColleague>) {
        self.inner.borrow_mut().colleagues.push(colleague);
    }

    pub fn set_parent(&self, child: impl Into<String>, parent: impl Into<String>) {
        self.inner
            .borrow_mut()
            .parent_map
            .insert(child.into(), parent.into());
    }

    pub fn parent_of(&self, child: &str) -> Option<String> {
        self.inner.borrow().parent_map.get(child).cloned()
    }

    pub fn current_page(&self) -> Option<String> {
        self.inner.borrow().current_page.clone()
    }

    pub fn select(&self, page_id: Option<&str>) {
        let colleagues: Vec<ColleagueRef> = {
            let mut inner = self.inner.borrow_mut();
            inner.current_page = page_id.map(str::to_string);
            inner.colleagues.clone()
        };
        for colleague in colleagues {
            colleague.on_selection_changed(page_id);
        }
    }

    pub fn set_modified(&self, page_id: &str, modified: bool) {
        let colleagues: Vec<ColleagueRef> = {
            let mut inner = self.inner.borrow_mut();
            if modified {
                inner.modified.insert(page_id.to_string());
            } else {
                inner.modified.remove(page_id);
            }
            inner.colleagues.clone()
        };
        for colleague in colleagues {
            colleague.on_modified_changed(page_id, modified);
        }
    }

    pub fn is_modified(&self, page_id: &str) -> bool {
        self.inner.borrow().modified.contains(page_id)
    }

    pub fn modified_pages(&self) -> Vec<String> {
        self.inner.borrow().modified.iter().cloned().collect()
    }

    pub fn set_error(&self, page_id: &str, error: Option<&str>) {
        let colleagues: Vec<ColleagueRef> = {
            let mut inner = self.inner.borrow_mut();
            match error {
                Some(message) => {
                    inner
                        .errors
                        .insert(page_id.to_string(), message.to_string());
                }
                None => {
                    inner.errors.remove(page_id);
                }
            }
            inner.colleagues.clone()
        };
        for colleague in colleagues {
            colleague.on_errors_changed(page_id, error);
        }
    }

    pub fn error(&self, page_id: &str) -> Option<String> {
        self.inner.borrow().errors.get(page_id).cloned()
    }

    pub fn errors(&self) -> BTreeMap<String, String> {
        self.inner.borrow().errors.clone()
    }
}

/// 设置会话（Apply 事务/校验/重置/Cancel；驱动 `OptionsEditorContext`）。
pub struct SettingsSession {
    context: OptionsEditorContext,
    configurables: RefCell<BTreeMap<String, Rc<dyn Configurable>>>,
}

impl SettingsSession {
    pub fn new(context: OptionsEditorContext) -> Self {
        Self {
            context,
            configurables: RefCell::new(BTreeMap::new()),
        }
    }

    pub fn context(&self) -> &OptionsEditorContext {
        &self.context
    }

    pub fn register(&self, page_id: impl Into<String>, configurable: Rc<dyn Configurable>) {
        self.configurables
            .borrow_mut()
            .insert(page_id.into(), configurable);
    }

    pub fn configurable(&self, page_id: &str) -> Option<Rc<dyn Configurable>> {
        self.configurables.borrow().get(page_id).cloned()
    }

    pub fn refresh_modified(&self, page_id: &str) -> bool {
        let modified = self
            .configurable(page_id)
            .is_some_and(|configurable| configurable.is_modified());
        self.context.set_modified(page_id, modified);
        modified
    }

    pub fn modified_pages(&self) -> Vec<String> {
        self.context.modified_pages()
    }

    /// 应用所有脏页；失败时记录错误并切到失败页，保留未提交的脏状态。
    pub fn apply_all(&self) -> Result<Vec<String>, (String, ValidationInfo)> {
        let pages = self.context.modified_pages();
        let mut applied = Vec::new();
        for page_id in pages {
            let Some(configurable) = self.configurable(&page_id) else {
                self.context.set_modified(&page_id, false);
                continue;
            };
            if let Some(error) = configurable.validate() {
                self.context.set_error(&page_id, Some(&error.message));
                self.context.select(Some(&page_id));
                return Err((page_id, error));
            }
            if let Err(error) = configurable.apply() {
                self.context.set_error(&page_id, Some(&error.message));
                self.context.select(Some(&page_id));
                return Err((page_id, error));
            }
            self.context.set_error(&page_id, None);
            self.context.set_modified(&page_id, false);
            applied.push(page_id);
        }
        Ok(applied)
    }

    /// 取消所有修改并重置各页。
    pub fn cancel_all(&self) {
        for (page_id, configurable) in self.configurables.borrow().iter() {
            configurable.reset();
            self.context.set_modified(page_id, false);
            self.context.set_error(page_id, None);
        }
    }

    pub fn reset_page(&self, page_id: &str) -> bool {
        let Some(configurable) = self.configurable(page_id) else {
            return false;
        };
        configurable.reset();
        self.context.set_modified(page_id, false);
        self.context.set_error(page_id, None);
        true
    }
}

/// 设置对话框（对应 `SettingsDialog`）：目录/搜索/历史/侧栏/会话。
pub struct SettingsDialog {
    pub id: String,
    pub catalog: SettingsCatalog,
    pub session: SettingsSession,
    pub search_query: String,
    history: Vec<String>,
    history_index: usize,
    sidebar_visible: bool,
    pinned: bool,
    open: bool,
}

impl SettingsDialog {
    pub fn new(id: impl Into<String>, catalog: SettingsCatalog) -> Self {
        let context = OptionsEditorContext::new();
        Self {
            id: id.into(),
            catalog,
            session: SettingsSession::new(context),
            search_query: String::new(),
            history: Vec::new(),
            history_index: 0,
            sidebar_visible: true,
            pinned: false,
            open: true,
        }
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn selected_page(&self) -> Option<String> {
        self.session.context().current_page()
    }

    pub fn select_page(&mut self, page_id: &str) -> bool {
        if self.catalog.page(page_id).is_none() {
            return false;
        }
        self.session.context().select(Some(page_id));
        self.history.truncate(self.history_index.saturating_add(1));
        if self.history.last().map(String::as_str) != Some(page_id) {
            self.history.push(page_id.to_string());
            self.history_index = self.history.len().saturating_sub(1);
        }
        true
    }

    pub fn back(&mut self) -> Option<String> {
        if self.history_index == 0 {
            return None;
        }
        self.history_index -= 1;
        let page = self.history[self.history_index].clone();
        self.session.context().select(Some(&page));
        Some(page)
    }

    pub fn forward(&mut self) -> Option<String> {
        if self.history_index + 1 >= self.history.len() {
            return None;
        }
        self.history_index += 1;
        let page = self.history[self.history_index].clone();
        self.session.context().select(Some(&page));
        Some(page)
    }

    pub fn set_search_query(&mut self, query: impl Into<String>) {
        self.search_query = query.into();
    }

    pub fn search(&self, limit: usize) -> Vec<SettingsSearchHit> {
        self.catalog.search(&self.search_query, limit)
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
    }

    pub fn sidebar_visible(&self) -> bool {
        self.sidebar_visible
    }

    pub fn pin(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    pub fn is_pinned(&self) -> bool {
        self.pinned
    }

    pub fn apply(&mut self) -> Result<Vec<String>, (String, ValidationInfo)> {
        self.session.apply_all()
    }

    pub fn cancel(&mut self) {
        self.session.cancel_all();
        self.open = false;
    }
}

/// 模态设置窗口工厂（产品包可覆盖 open service）。
pub trait SettingsDialogFactory {
    fn create_dialog(&self, catalog: SettingsCatalog) -> SettingsDialog;
}

/// 默认模态设置窗口工厂。
#[derive(Clone, Copy, Default)]
pub struct DefaultSettingsDialogFactory;

impl SettingsDialogFactory for DefaultSettingsDialogFactory {
    fn create_dialog(&self, catalog: SettingsCatalog) -> SettingsDialog {
        SettingsDialog::new("settings-dialog", catalog)
    }
}

/// 非模态设置窗口工厂。
pub trait SettingsNonModalDialogFactory {
    fn create_non_modal_dialog(&self, catalog: SettingsCatalog) -> SettingsNonModalDialog;
}

/// 非模态设置窗口。
pub struct SettingsNonModalDialog {
    pub dialog: SettingsDialog,
}

impl SettingsNonModalDialog {
    pub fn new(dialog: SettingsDialog) -> Self {
        Self { dialog }
    }
}

#[derive(Clone, Copy, Default)]
pub struct DefaultSettingsNonModalDialogFactory;

impl SettingsNonModalDialogFactory for DefaultSettingsNonModalDialogFactory {
    fn create_non_modal_dialog(&self, catalog: SettingsCatalog) -> SettingsNonModalDialog {
        SettingsNonModalDialog::new(SettingsDialog::new("settings-non-modal", catalog))
    }
}

/// 设置窗口入口（对应 `ShowSettingsUtil`）：可覆盖 factory、单实例复用。
pub struct ShowSettingsUtil {
    factory: Rc<dyn SettingsDialogFactory>,
    current: Rc<RefCell<Option<SettingsDialog>>>,
}

impl ShowSettingsUtil {
    pub fn new(factory: Rc<dyn SettingsDialogFactory>) -> Self {
        Self {
            factory,
            current: Rc::new(RefCell::new(None)),
        }
    }

    pub fn default_factory() -> Self {
        Self::new(Rc::new(DefaultSettingsDialogFactory))
    }

    pub fn set_factory(&mut self, factory: Rc<dyn SettingsDialogFactory>) {
        self.factory = factory;
    }

    /// 打开设置窗口：已有且打开则复用，否则新建。
    pub fn open(&self, catalog: SettingsCatalog) -> String {
        let mut current = self.current.borrow_mut();
        if let Some(dialog) = current.as_mut()
            && dialog.is_open()
        {
            return dialog.id.clone();
        }
        let dialog = self.factory.create_dialog(catalog);
        let id = dialog.id.clone();
        *current = Some(dialog);
        id
    }

    pub fn with_current<R>(&self, f: impl FnOnce(&mut SettingsDialog) -> R) -> Option<R> {
        self.current.borrow_mut().as_mut().map(f)
    }

    pub fn current_id(&self) -> Option<String> {
        self.current
            .borrow()
            .as_ref()
            .map(|dialog| dialog.id.clone())
    }

    pub fn close(&self) {
        if let Some(dialog) = self.current.borrow_mut().as_mut() {
            dialog.close();
        }
    }
}

/// 自定义设置页编辑器（对应 `SettingsEditor`）。
pub trait SettingsEditor {
    fn id(&self) -> &str;
    fn render(&self, _window: &mut Window, _cx: &mut App) -> AnyElement {
        gpui_kit::div().into_any_element()
    }
}

/// 自定义设置页编辑器注册表。
#[derive(Default)]
pub struct SettingsEditorRegistry {
    editors: BTreeMap<String, Rc<dyn SettingsEditor>>,
}

impl SettingsEditorRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, editor: Rc<dyn SettingsEditor>) -> bool {
        self.editors
            .insert(editor.id().to_string(), editor)
            .is_none()
    }

    pub fn unregister(&mut self, id: &str) -> bool {
        self.editors.remove(id).is_some()
    }

    pub fn get(&self, id: &str) -> Option<Rc<dyn SettingsEditor>> {
        self.editors.get(id).cloned()
    }

    pub fn len(&self) -> usize {
        self.editors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.editors.is_empty()
    }
}

/// Schema 页的简单 Configurable 实现（字段值读写；由产品设置服务注入读写回调）。
pub struct SchemaConfigurable {
    ep: ConfigurableEP,
    values: RefCell<BTreeMap<String, String>>,
    initial: RefCell<BTreeMap<String, String>>,
}

impl SchemaConfigurable {
    pub fn new(ep: ConfigurableEP) -> Self {
        Self {
            ep,
            values: RefCell::new(BTreeMap::new()),
            initial: RefCell::new(BTreeMap::new()),
        }
    }

    pub fn set_value(&self, key: impl Into<String>, value: impl Into<String>) {
        self.values.borrow_mut().insert(key.into(), value.into());
    }

    pub fn value(&self, key: &str) -> Option<String> {
        self.values.borrow().get(key).cloned()
    }

    pub fn mark_saved(&self) {
        *self.initial.borrow_mut() = self.values.borrow().clone();
    }

    pub fn fields(&self) -> &[SettingsField] {
        &self.ep.fields
    }
}

impl Configurable for SchemaConfigurable {
    fn is_modified(&self) -> bool {
        *self.values.borrow() != *self.initial.borrow()
    }

    fn apply(&self) -> Result<(), ValidationInfo> {
        if let Some(error) = self.validate() {
            return Err(error);
        }
        self.mark_saved();
        Ok(())
    }

    fn reset(&self) {
        *self.values.borrow_mut() = self.initial.borrow().clone();
    }

    fn display_name(&self) -> String {
        self.ep.display_name.clone()
    }

    fn validate(&self) -> Option<ValidationInfo> {
        if let Some(validate) = self.ep.validate
            && let Err(message) = validate()
        {
            return Some(ValidationInfo::new(message));
        }
        for field in &self.ep.fields {
            if let Some(value) = self.values.borrow().get(&field.key)
                && matches!(field.kind, settings_pages::SettingsFieldKind::Integer)
                && value.parse::<i64>().is_err()
            {
                return Some(ValidationInfo::new(format!(
                    "字段“{}”需要整数，当前为 {value:?}",
                    field.label
                )));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::ui::settings::{
        SearchableOptionContribution, contribute_application_configurable,
        contribute_project_configurable, contribute_searchable_options, contribute_settings_editor,
        contribute_settings_group, declare_extensions,
    };
    use std::cell::Cell;

    struct PagePlugin;
    impl Plugin for PagePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("settings-plugin", "Settings Plugin", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_settings_group(
                host,
                ConfigurableGroupDescriptor::new("group.appearance", "外观"),
            );
            contribute_application_configurable(
                host,
                ConfigurableEP::new("app.page", "应用页")
                    .with_group("group.appearance")
                    .with_description("应用设置")
                    .with_keywords(["alpha"])
                    .with_field(SettingsField::integer("app.count", "数量")),
            );
            contribute_project_configurable(
                host,
                ConfigurableEP::new("project.page", "工程页")
                    .in_scope(SettingScope::Project)
                    .as_custom(),
            );
            contribute_searchable_options(
                host,
                SearchableOptionContribution::new("app.page").with_option("隐藏选项"),
            );
            contribute_settings_editor(
                host,
                SettingsEditorDescriptor::new("editor.keymap", "keymap", "keymap.factory"),
            );
        }
    }

    fn app() -> Application {
        let app = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-settings-{}", std::process::id())),
        );
        declare_extensions(&app).expect("声明设置 EP");
        let report = app.load_plugins(&[&PagePlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        app
    }

    #[test]
    fn catalog_ingests_eps_groups_legacy_pages_search_options_and_editors() {
        let app = app();
        let legacy = settings_pages::Configurable::new("legacy.page", "旧页")
            .with_parent("group.appearance")
            .with_keywords(&["legacy"])
            .with_field(SettingsField::text("legacy.value", "值"));
        let mut catalog = SettingsCatalog::from_application(&app);
        catalog.add_legacy_page(&legacy, Some("legacy-plugin".to_string()));
        assert_eq!(catalog.page_count(), 3);
        assert!(catalog.page("app.page").is_some());
        assert_eq!(
            catalog.page("project.page").unwrap().scope,
            SettingScope::Project
        );
        assert_eq!(
            catalog.page("legacy.page").unwrap().plugin.as_deref(),
            Some("legacy-plugin")
        );
        assert_eq!(catalog.editor_for("app.page"), None);
        assert_eq!(
            catalog
                .editor_for("keymap")
                .map(|editor| editor.factory_key.as_str()),
            Some("keymap.factory")
        );
        assert!(catalog.find("app.page").is_some());
        assert!(catalog.path_of("app.page").is_some());
        assert!(catalog.first_page().is_some());
        let hits = catalog.search("alpha", 10);
        assert!(hits.iter().any(|hit| hit.page_id == "app.page"));
        assert!(
            catalog
                .search("隐藏选项", 10)
                .iter()
                .any(|hit| hit.page_id == "app.page")
        );
        assert!(
            catalog
                .search("legacy", 10)
                .iter()
                .any(|hit| hit.page_id == "legacy.page")
        );
        assert!(catalog.search("", 10).is_empty());
    }

    struct FakeConfigurable {
        name: &'static str,
        modified: Rc<Cell<bool>>,
        applied: Rc<Cell<u32>>,
        reset: Rc<Cell<u32>>,
        error: Rc<RefCell<Option<ValidationInfo>>>,
    }

    impl Configurable for FakeConfigurable {
        fn is_modified(&self) -> bool {
            self.modified.get()
        }
        fn apply(&self) -> Result<(), ValidationInfo> {
            if let Some(error) = self.error.borrow().clone() {
                return Err(error);
            }
            self.applied.set(self.applied.get() + 1);
            self.modified.set(false);
            Ok(())
        }
        fn reset(&self) {
            self.reset.set(self.reset.get() + 1);
            self.modified.set(false);
        }
        fn display_name(&self) -> String {
            self.name.to_string()
        }
        fn validate(&self) -> Option<ValidationInfo> {
            self.error.borrow().clone()
        }
    }

    struct Colleague(Rc<RefCell<Vec<String>>>);
    impl OptionsEditorColleague for Colleague {
        fn on_selection_changed(&self, page_id: Option<&str>) {
            self.0
                .borrow_mut()
                .push(format!("select:{}", page_id.unwrap_or("none")));
        }
        fn on_modified_changed(&self, page_id: &str, modified: bool) {
            self.0
                .borrow_mut()
                .push(format!("modified:{page_id}:{modified}"));
        }
        fn on_errors_changed(&self, page_id: &str, error: Option<&str>) {
            self.0
                .borrow_mut()
                .push(format!("error:{page_id}:{}", error.unwrap_or("none")));
        }
    }

    #[test]
    fn session_apply_all_failure_selects_page_and_keeps_dirty_then_cancel_resets() {
        let context = OptionsEditorContext::new();
        let events = Rc::new(RefCell::new(Vec::new()));
        context.add_colleague(Rc::new(Colleague(Rc::clone(&events))));
        let session = SettingsSession::new(context.clone());
        let modified = Rc::new(Cell::new(true));
        let applied = Rc::new(Cell::new(0));
        let reset = Rc::new(Cell::new(0));
        let error = Rc::new(RefCell::new(Some(ValidationInfo::new("校验失败"))));
        session.register(
            "bad",
            Rc::new(FakeConfigurable {
                name: "坏页",
                modified: Rc::clone(&modified),
                applied: Rc::clone(&applied),
                reset: Rc::clone(&reset),
                error: Rc::clone(&error),
            }),
        );
        context.set_modified("bad", true);
        let (page, info) = session.apply_all().expect_err("校验失败");
        assert_eq!(page, "bad");
        assert_eq!(info.message, "校验失败");
        assert_eq!(context.current_page().as_deref(), Some("bad"));
        assert_eq!(context.error("bad").as_deref(), Some("校验失败"));
        assert!(context.is_modified("bad"));
        *error.borrow_mut() = None;
        let applied_pages = session.apply_all().expect("应用成功");
        assert_eq!(applied_pages, vec!["bad".to_string()]);
        assert_eq!(applied.get(), 1);
        assert!(!context.is_modified("bad"));
        assert!(context.error("bad").is_none());
        context.set_modified("bad", true);
        session.cancel_all();
        assert_eq!(reset.get(), 1);
        assert!(!context.is_modified("bad"));
        assert!(events.borrow().iter().any(|event| event == "select:bad"));
        assert!(
            events
                .borrow()
                .iter()
                .any(|event| event == "modified:bad:true")
        );
    }

    #[test]
    fn dialog_navigation_search_sidebar_pin_apply_cancel_and_show_settings_util() {
        let app = app();
        let catalog = SettingsCatalog::from_application(&app);
        let mut dialog = SettingsDialog::new("d1", catalog.clone());
        assert!(dialog.is_open());
        assert!(dialog.select_page("app.page"));
        assert!(dialog.select_page("project.page"));
        assert_eq!(dialog.back().as_deref(), Some("app.page"));
        assert_eq!(dialog.forward().as_deref(), Some("project.page"));
        assert!(!dialog.select_page("missing"));
        dialog.set_search_query("alpha");
        assert_eq!(dialog.search(10).len(), 1);
        dialog.toggle_sidebar();
        assert!(!dialog.sidebar_visible());
        dialog.pin(true);
        assert!(dialog.is_pinned());

        let schema = Rc::new(SchemaConfigurable::new(
            ConfigurableEP::new("app.page", "应用页")
                .with_field(SettingsField::integer("app.count", "数量")),
        ));
        schema.mark_saved();
        schema.set_value("app.count", "3");
        assert!(schema.is_modified());
        dialog.session.register("app.page", schema.clone());
        dialog.session.context().set_modified("app.page", true);
        let applied = dialog.apply().expect("应用");
        assert_eq!(applied, vec!["app.page".to_string()]);
        assert!(!schema.is_modified());
        schema.set_value("app.count", "bad");
        dialog.session.context().set_modified("app.page", true);
        let (page, error) = dialog.apply().expect_err("整数校验失败");
        assert_eq!(page, "app.page");
        assert!(error.message.contains("整数"));
        dialog.cancel();
        assert!(!dialog.is_open());

        let util = ShowSettingsUtil::default_factory();
        let first = util.open(catalog.clone());
        let second = util.open(catalog.clone());
        assert_eq!(first, second, "单实例复用");
        assert_eq!(util.current_id().as_deref(), Some(first.as_str()));
        util.close();
        let reopened = util.open(catalog);
        assert_eq!(reopened, first);
        let custom = ShowSettingsUtil::new(Rc::new(CustomFactory));
        assert_eq!(custom.open(SettingsCatalog::new()), "custom-dialog");
    }

    struct CustomFactory;
    impl SettingsDialogFactory for CustomFactory {
        fn create_dialog(&self, catalog: SettingsCatalog) -> SettingsDialog {
            SettingsDialog::new("custom-dialog", catalog)
        }
    }

    #[test]
    fn configurable_wrapper_and_editor_registry_delegate() {
        let modified = Rc::new(Cell::new(true));
        let applied = Rc::new(Cell::new(0));
        let reset = Rc::new(Cell::new(0));
        let wrapper = ConfigurableWrapper::new(
            "page",
            Rc::new(FakeConfigurable {
                name: "页",
                modified: Rc::clone(&modified),
                applied: Rc::clone(&applied),
                reset: Rc::clone(&reset),
                error: Rc::new(RefCell::new(None)),
            }),
        );
        assert!(wrapper.is_modified());
        wrapper.apply().unwrap();
        assert_eq!(applied.get(), 1);
        wrapper.reset();
        assert_eq!(reset.get(), 1);
        wrapper.dispose_ui_resources();

        struct FakeEditor(&'static str);
        impl SettingsEditor for FakeEditor {
            fn id(&self) -> &str {
                self.0
            }
        }
        let mut registry = SettingsEditorRegistry::new();
        assert!(registry.register(Rc::new(FakeEditor("keymap"))));
        assert!(!registry.register(Rc::new(FakeEditor("keymap"))));
        assert_eq!(registry.len(), 1);
        assert!(registry.get("keymap").is_some());
        assert!(registry.unregister("keymap"));
        assert!(registry.is_empty());
        let _ = gpui_kit::div();
        let _: Option<AnyElement> = None;
    }

    struct OptionTreePlugin;
    impl Plugin for OptionTreePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("option-tree-plugin", "Option Tree Plugin", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            use keyide_platform::ui::settings::{
                SettingsOptionControl, SettingsOptionDescriptor, SettingsOptionValue,
            };
            contribute_settings_group(
                host,
                ConfigurableGroupDescriptor::new("group.tree", "树分组")
                    .with_icon("settings.general"),
            );
            contribute_application_configurable(
                host,
                ConfigurableEP::new("tree.page", "树设置页")
                    .with_group("group.tree")
                    .with_help_link("settings://tree")
                    .with_keywords(["tree-root"])
                    .with_option(
                        SettingsOptionDescriptor::new(
                            "proxy",
                            "代理开关",
                            SettingsOptionControl::CheckBox,
                            SettingsOptionValue::Bool(false),
                        )
                        .with_keywords(["network"]),
                    )
                    .with_option(
                        SettingsOptionDescriptor::new(
                            "proxy.host",
                            "代理主机",
                            SettingsOptionControl::Text,
                            SettingsOptionValue::Text(String::new()),
                        )
                        .with_description("上游代理地址")
                        .with_keywords(["upstream", "endpoint"])
                        .linked_to("proxy"),
                    )
                    .with_child(
                        ConfigurableEP::new("tree.page.editor", "编辑器子页")
                            .with_option(SettingsOptionDescriptor::new(
                                "soft_wrap",
                                "自动换行",
                                SettingsOptionControl::CheckBox,
                                SettingsOptionValue::Bool(true),
                            ))
                            .with_child(
                                ConfigurableEP::new("tree.page.editor.advanced", "高级子页")
                                    .with_help_link("settings://tree/editor/advanced"),
                            ),
                    ),
            );
        }
    }

    #[test]
    fn catalog_option_level_search_dynamic_nested_subpages_icons_and_help_links() {
        let app = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-settings-tree-{}", std::process::id())),
        );
        declare_extensions(&app).expect("声明设置 EP");
        let report = app.load_plugins(&[&OptionTreePlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let catalog = SettingsCatalog::from_application(&app);
        // 动态 EP 子页多层递归投影
        assert!(catalog.page("tree.page").is_some());
        assert!(catalog.page("tree.page.editor").is_some());
        let advanced = catalog.page("tree.page.editor.advanced").expect("三级子页");
        assert_eq!(advanced.path, "树分组 / 树设置页 / 编辑器子页 / 高级子页");
        assert_eq!(
            advanced.help_link.as_deref(),
            Some("settings://tree/editor/advanced")
        );
        assert_eq!(
            catalog.page("tree.page").unwrap().help_link.as_deref(),
            Some("settings://tree")
        );
        // 分组图标与范围标记
        assert_eq!(catalog.icon_for("group.tree"), Some("settings.general"));
        assert_eq!(catalog.icon_for("tree.page"), None);
        assert_eq!(
            SettingsCatalog::scope_badge(SettingScope::Project),
            "project"
        );
        assert_eq!(
            SettingsCatalog::scope_badge(SettingScope::Application),
            "application"
        );
        // 选项级搜索命中并返回 option_id
        assert_eq!(catalog.options_for("tree.page").len(), 2);
        let hits = catalog.search("upstream endpoint", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page_id, "tree.page");
        assert_eq!(hits[0].option_id.as_deref(), Some("proxy.host"));
        let page_hits = catalog.search("tree-root", 10);
        assert_eq!(page_hits.len(), 1);
        assert_eq!(page_hits[0].option_id, None);
        let child_hits = catalog.search("自动换行", 10);
        assert_eq!(child_hits.len(), 1);
        assert_eq!(child_hits[0].page_id, "tree.page.editor");
        assert_eq!(child_hits[0].option_id.as_deref(), Some("soft_wrap"));
    }
}
