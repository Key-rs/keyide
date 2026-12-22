//! 设置框架（UIF-5）：`SettingsCatalog` / `Configurable` / `SettingsSession` /
//! `OptionsEditorContext` / `SettingsDialog` / `SettingsNonModalDialog` / `ShowSettingsUtil` /
//! `SettingsEditor` / `ConfigurableWrapper`。
//!
//! `SettingsCatalog` 由平台统一 `SettingsDirectory` 目录快照投影；`Configurable` 契约对应
//! 平台设置描述符；不出现产品目录数据/页面名。

pub mod builtin;
pub mod catalog;
pub mod entry_menu;
pub mod options;
pub mod pages;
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
    ConfigurableEP, ConfigurableGroupDescriptor, ConfigurablePageKind,
    SEARCHABLE_OPTION_CONTRIBUTOR_EP, SETTINGS_EDITOR_EP, SettingsDiagnostic, SettingsDirectory,
    SettingsEditorDescriptor, SettingsFilterContext, SettingsNode, SettingsOptionDescriptor,
    SettingsOwner, SettingsPlacement, SettingsSnapshot, SettingsSnapshotSubscription,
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
    pub owner: SettingsOwner,
    pub placement: SettingsPlacement,
    pub factory_key: Option<String>,
    pub slot: Option<String>,
    pub weight: i32,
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
    pub owner: SettingsOwner,
    pub placement: SettingsPlacement,
    pub factory_key: Option<String>,
    pub slot: Option<String>,
    pub weight: i32,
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

/// 设置目录（由平台统一目录快照投影；可搜索/查询/订阅）。
#[derive(Clone, Default)]
pub struct SettingsCatalog {
    directory: SettingsDirectory,
    snapshot: Rc<SettingsSnapshot>,
    roots: Vec<SettingsTreeNode>,
    pages: BTreeMap<String, SettingsPageDescriptor>,
    search_options: BTreeMap<String, Vec<String>>,
    editors: Vec<SettingsEditorDescriptor>,
    application: Option<Application>,
}

fn settings_node_kind(kind: &ConfigurablePageKind) -> SettingsNodeKind {
    match kind {
        ConfigurablePageKind::Group => SettingsNodeKind::Group,
        ConfigurablePageKind::Schema => SettingsNodeKind::Schema,
        ConfigurablePageKind::Custom { .. } => SettingsNodeKind::Custom,
    }
}

fn map_settings_node(
    node: &SettingsNode,
    editor_ids: &BTreeMap<String, String>,
    pages: &mut BTreeMap<String, SettingsPageDescriptor>,
) -> SettingsTreeNode {
    if node.is_page {
        pages.insert(
            node.id.clone(),
            SettingsPageDescriptor {
                id: node.id.clone(),
                title: node.title.clone(),
                description: node.description.clone(),
                keywords: node.keywords.clone(),
                path: node.path.clone(),
                kind: settings_node_kind(&node.kind),
                scope: node.scope.unwrap_or(SettingScope::Application),
                lazy: node.lazy,
                fields: node.fields.clone(),
                options: node.options.clone(),
                icon: node.icon.clone(),
                help_link: node.help_link.clone(),
                plugin: node.owner.plugin_id().map(str::to_string),
                editor_id: editor_ids.get(&node.id).cloned(),
                owner: node.owner.clone(),
                placement: node.placement.clone(),
                factory_key: node.factory_key.clone(),
                slot: node.slot.clone(),
                weight: node.weight,
            },
        );
    }
    SettingsTreeNode {
        id: node.id.clone(),
        title: node.title.clone(),
        description: node.description.clone(),
        keywords: node.keywords.clone(),
        path: node.path.clone(),
        kind: settings_node_kind(&node.kind),
        scope: node.scope,
        lazy: node.lazy,
        icon: node.icon.clone(),
        help_link: node.help_link.clone(),
        owner: node.owner.clone(),
        placement: node.placement.clone(),
        factory_key: node.factory_key.clone(),
        slot: node.slot.clone(),
        weight: node.weight,
        fields: node.fields.clone(),
        options: node.options.clone(),
        children: node
            .children
            .iter()
            .map(|child| map_settings_node(child, editor_ids, pages))
            .collect(),
    }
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

    /// 合并应用上的设置分组/描述符/旧页以及搜索选项/编辑器元数据。
    pub fn merge_application(&mut self, application: &Application) {
        self.application = Some(application.clone());
        self.directory.merge_application(application);
        self.refresh_application_metadata();
        self.sync_from_snapshot();
    }

    fn refresh_application_metadata(&mut self) {
        self.search_options.clear();
        self.editors.clear();
        let Some(application) = self.application.clone() else {
            return;
        };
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
    }

    fn sync_from_snapshot(&mut self) {
        self.snapshot = self.directory.snapshot();
        let editor_ids: BTreeMap<String, String> = self
            .editors
            .iter()
            .map(|editor| (editor.configurable_id.clone(), editor.id.clone()))
            .collect();
        let mut pages = BTreeMap::new();
        let roots = self
            .snapshot
            .roots
            .iter()
            .map(|root| map_settings_node(root, &editor_ids, &mut pages))
            .collect();
        self.roots = roots;
        self.pages = pages;
    }

    pub fn add_group(&mut self, group: ConfigurableGroupDescriptor) {
        self.directory.add_group(group);
        self.sync_from_snapshot();
    }

    pub fn add_page(&mut self, ep: &ConfigurableEP, plugin: Option<String>) {
        self.directory.add_page(ep.clone(), plugin);
        self.sync_from_snapshot();
    }

    pub fn add_legacy_page(&mut self, page: &settings_pages::Configurable, plugin: Option<String>) {
        self.directory.add_legacy_page(page.clone(), plugin);
        self.sync_from_snapshot();
    }

    pub fn register_builtin_page(&mut self, owner: SettingsOwner, ep: ConfigurableEP) {
        self.directory.add_page_with_owner(owner, ep);
        self.sync_from_snapshot();
    }

    pub fn register_builtin_group(
        &mut self,
        owner: SettingsOwner,
        group: ConfigurableGroupDescriptor,
    ) {
        self.directory.add_group_with_owner(owner, group);
        self.sync_from_snapshot();
    }

    pub fn set_filter_context(&mut self, context: SettingsFilterContext) {
        self.directory.set_filter_context(context);
        self.sync_from_snapshot();
    }

    pub fn set_non_default_project(&mut self, flag: bool) {
        self.directory.set_non_default_project(flag);
        self.sync_from_snapshot();
    }

    pub fn set_disabled_plugins(&mut self, ids: impl IntoIterator<Item = String>) {
        self.directory.set_disabled_plugins(ids);
        self.sync_from_snapshot();
    }

    pub fn register_provider(
        &mut self,
        key: impl Into<String>,
        f: impl Fn(&SettingsFilterContext) -> bool + 'static,
    ) {
        self.directory.register_provider(key, f);
        self.sync_from_snapshot();
    }

    pub fn register_children_provider(
        &mut self,
        key: impl Into<String>,
        f: impl Fn(&SettingsFilterContext) -> Vec<ConfigurableEP> + 'static,
    ) {
        self.directory.register_children_provider(key, f);
        self.sync_from_snapshot();
    }

    pub fn register_factory(&mut self, key: impl Into<String>) {
        self.directory.register_factory(key);
        self.sync_from_snapshot();
    }

    pub fn refresh(&mut self) {
        self.directory.refresh();
        self.refresh_application_metadata();
        self.sync_from_snapshot();
    }

    pub fn snapshot(&self) -> &SettingsSnapshot {
        self.snapshot.as_ref()
    }

    pub fn diagnostics(&self) -> &[SettingsDiagnostic] {
        self.snapshot.diagnostics.as_slice()
    }

    pub fn revision(&self) -> u64 {
        self.snapshot.revision
    }

    pub fn subscribe_changes(
        &self,
        listener: impl Fn(&SettingsSnapshot) + 'static,
    ) -> SettingsSnapshotSubscription {
        self.directory.subscribe(listener)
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
        self.find(id).and_then(|node| node.icon.as_deref())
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
        self.find(id).map(|node| node.path.clone())
    }

    pub fn first_page(&self) -> Option<&SettingsPageDescriptor> {
        fn walk<'a>(
            nodes: &'a [SettingsTreeNode],
            pages: &'a BTreeMap<String, SettingsPageDescriptor>,
        ) -> Option<&'a SettingsPageDescriptor> {
            for node in nodes {
                if let Some(page) = pages.get(&node.id) {
                    return Some(page);
                }
                if let Some(found) = walk(&node.children, pages) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.roots, &self.pages).or_else(|| self.pages.values().next())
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
mod tests;
