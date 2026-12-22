//! 统一设置目录装配（SET-1）：收集分组/描述符/旧页投影，解析放置与槽位、展开
//! `children`/`children_provider`、按 owner/插件禁用/非默认工程/动态可用性过滤，
//! 排序输出不可变 [`SettingsSnapshot`]，并提供可观察的 [`SettingsDirectory`] 变更通知。
//!
//! 平台层只含中性算法与 DTO；不含 gpui 类型与产品页面名。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use crate::application::Application;
use crate::settings::SettingScope;
use crate::settings_pages::{self, Configurable as LegacyConfigurable, SettingsField};

use super::{
    APPLICATION_CONFIGURABLE_EP, ConfigurableEP, ConfigurableGroupDescriptor, ConfigurablePageKind,
    PROJECT_CONFIGURABLE_EP, SETTINGS_GROUP_EP, SettingsOptionDescriptor, SettingsOwner,
    SettingsPlacement,
};

/// 未知父页/孤儿节点归入的合成分组 id。
pub const OTHER_SETTINGS_GROUP_ID: &str = "group.other";
/// 归入“其他设置”分组的默认标题。
pub const DEFAULT_OTHER_GROUP_TITLE: &str = "其他设置";
/// 未显式指明插件 owner 的编程式/内置描述符默认模块名。
pub const DEFAULT_BUILTIN_MODULE: &str = "builtin";
/// 合成“其他设置”分组的 owner 模块名。
pub const PLATFORM_SETTINGS_MODULE: &str = "platform";
/// 节点安全上限：防止异常 provider 无限产出新 id。
const MAX_SETTINGS_NODES: usize = 4096;

/// 目录装配时的过滤上下文。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsFilterContext {
    /// 当前工程是否为非默认工程（拥有内容根）。为 `false` 时标记 `non_default_project`
    /// 的页面被过滤（对应 IDEA `nonDefaultProject`）。
    pub non_default_project: bool,
    /// 额外禁用的插件 id（与 `Application::disabled_plugin_ids()` 合并）；
    /// owner 为这些插件的分组/页面（含子页）全部过滤。
    pub disabled_plugins: BTreeSet<String>,
}

type AvailabilityProbe = Rc<dyn Fn(&SettingsFilterContext) -> bool>;
type ChildrenProducer = Rc<dyn Fn(&SettingsFilterContext) -> Vec<ConfigurableEP>>;
type SnapshotListener = Rc<dyn Fn(&SettingsSnapshot)>;

/// 动态可用性 / 复合页子页 provider / 页面工厂登记表。
#[derive(Clone, Default)]
pub struct SettingsProviders {
    availability: BTreeMap<String, AvailabilityProbe>,
    children: BTreeMap<String, ChildrenProducer>,
    factories: BTreeSet<String>,
}

impl SettingsProviders {
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册 `provider` 可用性（返回 false 时页面从目录过滤；未注册则产生缺失诊断）。
    pub fn register_provider(
        &mut self,
        key: impl Into<String>,
        is_available: impl Fn(&SettingsFilterContext) -> bool + 'static,
    ) {
        self.availability.insert(key.into(), Rc::new(is_available));
    }

    /// 注册 `children_provider`：复合页动态产出子页描述符。
    pub fn register_children_provider(
        &mut self,
        key: impl Into<String>,
        children: impl Fn(&SettingsFilterContext) -> Vec<ConfigurableEP> + 'static,
    ) {
        self.children.insert(key.into(), Rc::new(children));
    }

    /// 注册已知页面工厂 key（Custom 页面解析缺失时产生缺失工厂诊断）。
    pub fn register_factory(&mut self, factory_key: impl Into<String>) {
        self.factories.insert(factory_key.into());
    }

    pub fn availability(&self, key: &str, context: &SettingsFilterContext) -> Option<bool> {
        self.availability.get(key).map(|probe| probe(context))
    }

    pub fn children_of(
        &self,
        key: &str,
        context: &SettingsFilterContext,
    ) -> Option<Vec<ConfigurableEP>> {
        self.children.get(key).map(|produce| produce(context))
    }

    pub fn has_factory(&self, key: &str) -> bool {
        self.factories.contains(key)
    }

    pub fn factory_keys(&self) -> &BTreeSet<String> {
        &self.factories
    }
}

/// 带 owner 的已注册分组。
#[derive(Clone, Debug)]
pub struct RegisteredGroup {
    pub owner: SettingsOwner,
    pub descriptor: ConfigurableGroupDescriptor,
}

/// 带 owner 的已注册设置页描述符。
#[derive(Clone)]
pub struct RegisteredPage {
    pub owner: SettingsOwner,
    pub descriptor: ConfigurableEP,
}

/// 目录装配输入。
#[derive(Clone)]
pub struct SettingsAssemblyInput {
    pub groups: Vec<RegisteredGroup>,
    pub pages: Vec<RegisteredPage>,
    pub providers: SettingsProviders,
    pub context: SettingsFilterContext,
    pub other_group_id: String,
    pub other_group_title: String,
}

impl Default for SettingsAssemblyInput {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            pages: Vec::new(),
            providers: SettingsProviders::default(),
            context: SettingsFilterContext::default(),
            other_group_id: OTHER_SETTINGS_GROUP_ID.to_string(),
            other_group_title: DEFAULT_OTHER_GROUP_TITLE.to_string(),
        }
    }
}

/// 目录诊断种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SettingsDiagnosticKind {
    DuplicateId,
    Orphan,
    Cycle,
    MissingFactory,
    MissingProvider,
    MissingContent,
    SlotMismatch,
    InvalidDescriptor,
}

/// 一条目录诊断。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsDiagnostic {
    pub kind: SettingsDiagnosticKind,
    pub id: String,
    pub message: String,
}

impl SettingsDiagnostic {
    pub fn new(
        kind: SettingsDiagnosticKind,
        id: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            id: id.into(),
            message: message.into(),
        }
    }
}

/// 不可变目录树节点快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsNode {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub icon: Option<String>,
    pub help_link: Option<String>,
    pub scope: Option<SettingScope>,
    pub owner: SettingsOwner,
    pub placement: SettingsPlacement,
    pub kind: ConfigurablePageKind,
    pub factory_key: Option<String>,
    pub slot: Option<String>,
    pub weight: i32,
    pub lazy: bool,
    pub searchable_in_actions: bool,
    pub children_ep_name: Option<String>,
    pub children_provider: Option<String>,
    pub provider: Option<String>,
    /// 是否来自 `ConfigurableEP` 页面（`false` 表示纯分组描述符）。
    pub is_page: bool,
    pub fields: Vec<SettingsField>,
    pub options: Vec<SettingsOptionDescriptor>,
    pub path: String,
    pub children: Vec<SettingsNode>,
}

impl SettingsNode {
    pub fn is_group(&self) -> bool {
        matches!(self.kind, ConfigurablePageKind::Group)
    }

    pub fn find(&self, id: &str) -> Option<&SettingsNode> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }
}

/// 不可变目录树快照：根节点、诊断与修订号。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsSnapshot {
    pub revision: u64,
    pub roots: Vec<SettingsNode>,
    pub diagnostics: Vec<SettingsDiagnostic>,
}

impl SettingsSnapshot {
    pub fn find(&self, id: &str) -> Option<&SettingsNode> {
        self.roots.iter().find_map(|root| root.find(id))
    }

    pub fn path_of(&self, id: &str) -> Option<&str> {
        fn walk<'a>(nodes: &'a [SettingsNode], id: &str) -> Option<&'a str> {
            for node in nodes {
                if node.id == id {
                    return Some(node.path.as_str());
                }
                if let Some(found) = walk(&node.children, id) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.roots, id)
    }

    pub fn pages(&self) -> Vec<&SettingsNode> {
        fn walk<'a>(nodes: &'a [SettingsNode], out: &mut Vec<&'a SettingsNode>) {
            for node in nodes {
                if node.is_page {
                    out.push(node);
                }
                walk(&node.children, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.roots, &mut out);
        out
    }

    pub fn page_count(&self) -> usize {
        self.pages().len()
    }

    pub fn first_page(&self) -> Option<&SettingsNode> {
        fn walk(nodes: &[SettingsNode]) -> Option<&SettingsNode> {
            for node in nodes {
                if node.is_page {
                    return Some(node);
                }
                if let Some(found) = walk(&node.children) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.roots)
    }

    pub fn has_diagnostics(&self) -> bool {
        !self.diagnostics.is_empty()
    }

    pub fn diagnostics_of(&self, kind: SettingsDiagnosticKind) -> Vec<&SettingsDiagnostic> {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.kind == kind)
            .collect()
    }
}

/// 旧 `SETTINGS_PAGE_EP`（[`settings_pages::Configurable`]）到统一 [`ConfigurableEP`] 的兼容投影。
pub fn project_legacy_page(page: &LegacyConfigurable) -> ConfigurableEP {
    let mut ep = ConfigurableEP::new(page.id.clone(), page.title.clone())
        .with_description(page.description.clone())
        .with_keywords(page.keywords.clone())
        .in_scope(page.scope)
        .with_fields(page.fields.clone());
    ep.parent_id = page.parent.clone();
    ep.lazy = page.lazy;
    ep.validate = page.validate;
    ep.reset = page.reset;
    ep.kind = ConfigurablePageKind::Schema;
    ep
}

impl From<&LegacyConfigurable> for ConfigurableEP {
    fn from(page: &LegacyConfigurable) -> Self {
        project_legacy_page(page)
    }
}

/// 从应用扩展点收集分组与页面（含旧 `SETTINGS_PAGE_EP` 投影）。
/// 顺序：分组、应用级页、工程级页（scope 缺省归一为 Project）、旧页投影。
pub fn collect_application_entries(
    application: &Application,
) -> (Vec<RegisteredGroup>, Vec<RegisteredPage>) {
    let extensions = application.extensions();
    let groups = extensions
        .items(&SETTINGS_GROUP_EP)
        .into_iter()
        .map(|entry| RegisteredGroup {
            owner: SettingsOwner::plugin(entry.plugin.0.to_string()),
            descriptor: (*entry.value).clone(),
        })
        .collect();
    let mut pages = Vec::new();
    for entry in extensions.items(&APPLICATION_CONFIGURABLE_EP) {
        pages.push(RegisteredPage {
            owner: SettingsOwner::plugin(entry.plugin.0.to_string()),
            descriptor: (*entry.value).clone(),
        });
    }
    for entry in extensions.items(&PROJECT_CONFIGURABLE_EP) {
        let mut descriptor = (*entry.value).clone();
        if descriptor.scope == SettingScope::Application {
            descriptor.scope = SettingScope::Project;
        }
        pages.push(RegisteredPage {
            owner: SettingsOwner::plugin(entry.plugin.0.to_string()),
            descriptor,
        });
    }
    for entry in settings_pages::pages(application) {
        pages.push(RegisteredPage {
            owner: SettingsOwner::plugin(entry.plugin.0.to_string()),
            descriptor: project_legacy_page(&entry.value),
        });
    }
    (groups, pages)
}

#[derive(Clone)]
struct RawNode {
    id: String,
    title: String,
    description: String,
    keywords: Vec<String>,
    icon: Option<String>,
    help_link: Option<String>,
    scope: Option<SettingScope>,
    owner: SettingsOwner,
    kind: ConfigurablePageKind,
    is_page: bool,
    parent_hint: Option<String>,
    slot: Option<String>,
    weight: i32,
    lazy: bool,
    searchable_in_actions: bool,
    children_ep_name: Option<String>,
    children_provider: Option<String>,
    provider: Option<String>,
    fields: Vec<SettingsField>,
    options: Vec<SettingsOptionDescriptor>,
}

fn owner_disabled(owner: &SettingsOwner, context: &SettingsFilterContext) -> bool {
    owner
        .plugin_id()
        .is_some_and(|plugin_id| context.disabled_plugins.contains(plugin_id))
}

fn validate_node_content(ep: &ConfigurableEP, diagnostics: &mut Vec<SettingsDiagnostic>) {
    match &ep.kind {
        ConfigurablePageKind::Group => {}
        ConfigurablePageKind::Schema => {
            if ep.fields.is_empty() && ep.options.is_empty() {
                diagnostics.push(SettingsDiagnostic::new(
                    SettingsDiagnosticKind::MissingContent,
                    ep.id.clone(),
                    format!("设置页 {} 为 Schema 类型但未声明任何字段或选项", ep.id),
                ));
            }
        }
        ConfigurablePageKind::Custom { factory_key } => {
            if factory_key.trim().is_empty() {
                diagnostics.push(SettingsDiagnostic::new(
                    SettingsDiagnosticKind::MissingFactory,
                    ep.id.clone(),
                    format!("设置页 {} 的自定义页面缺少 factory_key", ep.id),
                ));
            }
        }
    }
}

fn page_provider_available(
    ep: &ConfigurableEP,
    providers: &SettingsProviders,
    context: &SettingsFilterContext,
    diagnostics: &mut Vec<SettingsDiagnostic>,
) -> bool {
    let Some(provider) = ep.provider.as_deref() else {
        return true;
    };
    match providers.availability(provider, context) {
        Some(true) => true,
        Some(false) => false,
        None => {
            diagnostics.push(SettingsDiagnostic::new(
                SettingsDiagnosticKind::MissingProvider,
                ep.id.clone(),
                format!("设置页 {} 引用了未注册的 provider {provider}", ep.id),
            ));
            false
        }
    }
}

fn collect_group(
    registered: &RegisteredGroup,
    input: &SettingsAssemblyInput,
    nodes: &mut BTreeMap<String, RawNode>,
    diagnostics: &mut Vec<SettingsDiagnostic>,
) {
    let group = &registered.descriptor;
    if owner_disabled(&registered.owner, &input.context) {
        return;
    }
    if let Err(message) = group.validate() {
        diagnostics.push(SettingsDiagnostic::new(
            SettingsDiagnosticKind::InvalidDescriptor,
            group.id.clone(),
            message,
        ));
        return;
    }
    if nodes.contains_key(&group.id) {
        diagnostics.push(SettingsDiagnostic::new(
            SettingsDiagnosticKind::DuplicateId,
            group.id.clone(),
            format!("设置项 id 重复: {}（保留先注册者）", group.id),
        ));
        return;
    }
    nodes.insert(
        group.id.clone(),
        RawNode {
            id: group.id.clone(),
            title: group.title.clone(),
            description: group.description.clone(),
            keywords: group.keywords.clone(),
            icon: group.icon.clone(),
            help_link: None,
            scope: None,
            owner: registered.owner.clone(),
            kind: ConfigurablePageKind::Group,
            is_page: false,
            parent_hint: group.parent_id.clone(),
            slot: None,
            weight: group.weight,
            lazy: false,
            searchable_in_actions: true,
            children_ep_name: group.children_ep_name.clone(),
            children_provider: None,
            provider: None,
            fields: Vec::new(),
            options: Vec::new(),
        },
    );
}

fn collect_page(
    ep: &ConfigurableEP,
    owner: &SettingsOwner,
    implicit_parent: Option<String>,
    input: &SettingsAssemblyInput,
    nodes: &mut BTreeMap<String, RawNode>,
    diagnostics: &mut Vec<SettingsDiagnostic>,
    provider_queue: &mut VecDeque<String>,
) {
    if let Err(message) = ep.validate() {
        diagnostics.push(SettingsDiagnostic::new(
            SettingsDiagnosticKind::InvalidDescriptor,
            ep.id.clone(),
            message,
        ));
        return;
    }
    if owner_disabled(owner, &input.context) {
        return;
    }
    if ep.non_default_project && !input.context.non_default_project {
        return;
    }
    if !page_provider_available(ep, &input.providers, &input.context, diagnostics) {
        return;
    }
    if nodes.contains_key(&ep.id) {
        diagnostics.push(SettingsDiagnostic::new(
            SettingsDiagnosticKind::DuplicateId,
            ep.id.clone(),
            format!("设置页 id 重复: {}（保留先注册者）", ep.id),
        ));
        return;
    }
    if nodes.len() >= MAX_SETTINGS_NODES {
        diagnostics.push(SettingsDiagnostic::new(
            SettingsDiagnosticKind::InvalidDescriptor,
            ep.id.clone(),
            format!("设置节点数量超过上限 {MAX_SETTINGS_NODES}，忽略 {}", ep.id),
        ));
        return;
    }
    validate_node_content(ep, diagnostics);
    if let ConfigurablePageKind::Custom { factory_key } = &ep.kind
        && !factory_key.trim().is_empty()
        && !input.providers.has_factory(factory_key)
    {
        diagnostics.push(SettingsDiagnostic::new(
            SettingsDiagnosticKind::MissingFactory,
            ep.id.clone(),
            format!("设置页 {} 缺少可用的页面工厂 {factory_key}", ep.id),
        ));
    }
    let parent_hint = ep
        .parent_id
        .clone()
        .or_else(|| ep.group_id.clone())
        .or(implicit_parent);
    nodes.insert(
        ep.id.clone(),
        RawNode {
            id: ep.id.clone(),
            title: ep.display_name.clone(),
            description: ep.description.clone(),
            keywords: ep.keywords.clone(),
            icon: None,
            help_link: ep.help_link.clone(),
            scope: Some(ep.scope),
            owner: owner.clone(),
            kind: ep.kind.clone(),
            is_page: true,
            parent_hint,
            slot: ep.slot.clone(),
            weight: ep.group_weight,
            lazy: ep.lazy,
            searchable_in_actions: ep.searchable_in_actions,
            children_ep_name: ep.children_ep_name.clone(),
            children_provider: ep.children_provider.clone(),
            provider: ep.provider.clone(),
            fields: ep.fields.clone(),
            options: ep.options.clone(),
        },
    );
    if ep
        .children_provider
        .as_deref()
        .is_some_and(|key| !key.trim().is_empty())
    {
        provider_queue.push_back(ep.id.clone());
    }
    for child in &ep.children {
        collect_page(
            child,
            owner,
            Some(ep.id.clone()),
            input,
            nodes,
            diagnostics,
            provider_queue,
        );
    }
}

fn expand_children_providers(
    input: &SettingsAssemblyInput,
    nodes: &mut BTreeMap<String, RawNode>,
    diagnostics: &mut Vec<SettingsDiagnostic>,
    provider_queue: &mut VecDeque<String>,
) {
    let mut processed = BTreeSet::new();
    while let Some(page_id) = provider_queue.pop_front() {
        if !processed.insert(page_id.clone()) {
            continue;
        }
        let Some((key, owner)) = nodes.get(&page_id).and_then(|raw| {
            raw.children_provider
                .clone()
                .map(|key| (key, raw.owner.clone()))
        }) else {
            continue;
        };
        if key.trim().is_empty() {
            continue;
        }
        let Some(children) = input.providers.children_of(&key, &input.context) else {
            diagnostics.push(SettingsDiagnostic::new(
                SettingsDiagnosticKind::MissingProvider,
                page_id.clone(),
                format!("设置页 {page_id} 引用了未注册的 children_provider {key}"),
            ));
            continue;
        };
        for child in children {
            collect_page(
                &child,
                &owner,
                Some(page_id.clone()),
                input,
                nodes,
                diagnostics,
                provider_queue,
            );
        }
    }
}

fn detect_cycles(
    parent_map: &mut BTreeMap<String, String>,
    fallback_other: &mut BTreeSet<String>,
    diagnostics: &mut Vec<SettingsDiagnostic>,
) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Visit {
        Unvisited,
        Visiting,
        Done,
    }
    let starts: Vec<String> = parent_map.keys().cloned().collect();
    let mut states: BTreeMap<String, Visit> = BTreeMap::new();
    for start in starts {
        if states.get(&start).copied().unwrap_or(Visit::Unvisited) != Visit::Unvisited {
            continue;
        }
        let mut path = Vec::new();
        let mut current = Some(start.clone());
        while let Some(id) = current {
            match states.get(&id).copied().unwrap_or(Visit::Unvisited) {
                Visit::Done => break,
                Visit::Visiting => {
                    let position = path.iter().position(|item| item == &id).unwrap_or(0);
                    let cycle: Vec<String> = path[position..].to_vec();
                    let description = cycle.join(" -> ");
                    for member in cycle {
                        states.insert(member.clone(), Visit::Done);
                        parent_map.remove(&member);
                        fallback_other.insert(member.clone());
                        diagnostics.push(SettingsDiagnostic::new(
                            SettingsDiagnosticKind::Cycle,
                            member.clone(),
                            format!("设置页父子关系存在循环: {}", description),
                        ));
                    }
                    break;
                }
                Visit::Unvisited => {
                    states.insert(id.clone(), Visit::Visiting);
                    path.push(id.clone());
                    current = parent_map.get(&id).cloned();
                }
            }
        }
        for id in path {
            states.insert(id, Visit::Done);
        }
    }
}

fn sort_sibling_ids(ids: &mut [String], nodes: &BTreeMap<String, RawNode>) {
    ids.sort_by(|left, right| {
        let left_node = &nodes[left];
        let right_node = &nodes[right];
        right_node
            .weight
            .cmp(&left_node.weight)
            .then_with(|| left_node.title.cmp(&right_node.title))
            .then_with(|| left_node.id.cmp(&right_node.id))
    });
}

/// 装配不可变目录树快照（纯函数；不读写全局状态）。
pub fn assemble_settings_snapshot(
    input: &SettingsAssemblyInput,
    revision: u64,
) -> SettingsSnapshot {
    let mut diagnostics = Vec::new();
    let mut nodes: BTreeMap<String, RawNode> = BTreeMap::new();
    let mut provider_queue: VecDeque<String> = VecDeque::new();

    for group in &input.groups {
        collect_group(group, input, &mut nodes, &mut diagnostics);
    }
    for page in &input.pages {
        collect_page(
            &page.descriptor,
            &page.owner,
            None,
            input,
            &mut nodes,
            &mut diagnostics,
            &mut provider_queue,
        );
    }
    expand_children_providers(input, &mut nodes, &mut diagnostics, &mut provider_queue);

    let mut parent_map: BTreeMap<String, String> = BTreeMap::new();
    let mut fallback_other: BTreeSet<String> = BTreeSet::new();
    for (id, raw) in &nodes {
        let Some(parent_id) = &raw.parent_hint else {
            continue;
        };
        if parent_id == id {
            diagnostics.push(SettingsDiagnostic::new(
                SettingsDiagnosticKind::Cycle,
                id.clone(),
                format!("设置节点 {id} 的父节点指向自身"),
            ));
            fallback_other.insert(id.clone());
            continue;
        }
        let Some(parent) = nodes.get(parent_id) else {
            diagnostics.push(SettingsDiagnostic::new(
                SettingsDiagnosticKind::Orphan,
                id.clone(),
                format!("设置节点 {id} 的父节点 {parent_id} 不存在"),
            ));
            fallback_other.insert(id.clone());
            continue;
        };
        parent_map.insert(id.clone(), parent_id.clone());
        if let Some(slot) = &raw.slot
            && parent.children_ep_name.as_deref() != Some(slot.as_str())
        {
            let message = match &parent.children_ep_name {
                Some(expected) => format!(
                    "设置节点 {id} 的 slot {slot} 与父节点 {parent_id} 声明的槽位 {expected} 不一致"
                ),
                None => format!(
                    "设置节点 {id} 声明了 slot {slot}，但父节点 {parent_id} 未声明 children_ep_name"
                ),
            };
            diagnostics.push(SettingsDiagnostic::new(
                SettingsDiagnosticKind::SlotMismatch,
                id.clone(),
                message,
            ));
        }
    }
    detect_cycles(&mut parent_map, &mut fallback_other, &mut diagnostics);

    let other_id = input.other_group_id.clone();
    if !fallback_other.is_empty() {
        if !nodes.contains_key(&other_id) {
            nodes.insert(
                other_id.clone(),
                RawNode {
                    id: other_id.clone(),
                    title: input.other_group_title.clone(),
                    description: String::new(),
                    keywords: Vec::new(),
                    icon: None,
                    help_link: None,
                    scope: None,
                    owner: SettingsOwner::ide(PLATFORM_SETTINGS_MODULE),
                    kind: ConfigurablePageKind::Group,
                    is_page: false,
                    parent_hint: None,
                    slot: None,
                    weight: i32::MIN,
                    lazy: false,
                    searchable_in_actions: true,
                    children_ep_name: None,
                    children_provider: None,
                    provider: None,
                    fields: Vec::new(),
                    options: Vec::new(),
                },
            );
        }
        for id in &fallback_other {
            if id != &other_id && nodes.contains_key(id) {
                parent_map.insert(id.clone(), other_id.clone());
            }
        }
    }

    let mut children_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (child, parent) in &parent_map {
        if nodes.contains_key(child) && nodes.contains_key(parent) && child != parent {
            children_map
                .entry(parent.clone())
                .or_default()
                .push(child.clone());
        }
    }
    for ids in children_map.values_mut() {
        sort_sibling_ids(ids, &nodes);
    }
    let mut placements: BTreeMap<String, SettingsPlacement> = BTreeMap::new();
    for (id, raw) in &nodes {
        let placement = match parent_map.get(id) {
            None => SettingsPlacement::Root,
            Some(parent_id) => {
                if fallback_other.contains(id) && parent_id == &other_id {
                    SettingsPlacement::Group {
                        group_id: parent_id.clone(),
                    }
                } else if let Some(slot) = &raw.slot {
                    SettingsPlacement::Slot {
                        parent_id: parent_id.clone(),
                        slot: slot.clone(),
                    }
                } else if nodes.get(parent_id).is_some_and(|parent| !parent.is_page) {
                    SettingsPlacement::Group {
                        group_id: parent_id.clone(),
                    }
                } else {
                    SettingsPlacement::Page {
                        parent_id: parent_id.clone(),
                    }
                }
            }
        };
        placements.insert(id.clone(), placement);
    }

    let mut root_ids: Vec<String> = nodes
        .keys()
        .filter(|id| !parent_map.contains_key(*id))
        .cloned()
        .collect();
    sort_sibling_ids(&mut root_ids, &nodes);

    fn build_node(
        id: &str,
        prefix: &str,
        nodes: &mut BTreeMap<String, RawNode>,
        children_map: &BTreeMap<String, Vec<String>>,
        placements: &BTreeMap<String, SettingsPlacement>,
    ) -> Option<SettingsNode> {
        let raw = nodes.remove(id)?;
        let path = if prefix.is_empty() {
            raw.title.clone()
        } else {
            format!("{prefix} / {}", raw.title)
        };
        let children = children_map
            .get(id)
            .map(|ids| {
                ids.iter()
                    .filter_map(|child_id| {
                        build_node(child_id, &path, nodes, children_map, placements)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let factory_key = raw.kind.factory_key().map(str::to_string);
        let placement = placements
            .get(id)
            .cloned()
            .unwrap_or(SettingsPlacement::Root);
        Some(SettingsNode {
            id: raw.id,
            title: raw.title,
            description: raw.description,
            keywords: raw.keywords,
            icon: raw.icon,
            help_link: raw.help_link,
            scope: raw.scope,
            owner: raw.owner,
            placement,
            kind: raw.kind,
            factory_key,
            slot: raw.slot,
            weight: raw.weight,
            lazy: raw.lazy,
            searchable_in_actions: raw.searchable_in_actions,
            children_ep_name: raw.children_ep_name,
            children_provider: raw.children_provider,
            provider: raw.provider,
            is_page: raw.is_page,
            fields: raw.fields,
            options: raw.options,
            path,
            children,
        })
    }

    let roots = root_ids
        .iter()
        .filter_map(|id| build_node(id, "", &mut nodes, &children_map, &placements))
        .collect();
    SettingsSnapshot {
        revision,
        roots,
        diagnostics,
    }
}

struct DirectoryState {
    builtin_groups: Vec<RegisteredGroup>,
    builtin_pages: Vec<RegisteredPage>,
    application: Option<Application>,
    context: SettingsFilterContext,
    providers: SettingsProviders,
    other_group_id: String,
    other_group_title: String,
    revision: u64,
    snapshot: Rc<SettingsSnapshot>,
    subscribers: BTreeMap<u64, SnapshotListener>,
    next_subscriber: u64,
}

impl Default for DirectoryState {
    fn default() -> Self {
        Self {
            builtin_groups: Vec::new(),
            builtin_pages: Vec::new(),
            application: None,
            context: SettingsFilterContext::default(),
            providers: SettingsProviders::default(),
            other_group_id: OTHER_SETTINGS_GROUP_ID.to_string(),
            other_group_title: DEFAULT_OTHER_GROUP_TITLE.to_string(),
            revision: 0,
            snapshot: Rc::new(SettingsSnapshot::default()),
            subscribers: BTreeMap::new(),
            next_subscriber: 0,
        }
    }
}

/// 可观察设置目录：保存内置/编程式/应用扩展贡献与过滤上下文，每次变更重建
/// [`SettingsSnapshot`] 并通知订阅者。
#[derive(Clone, Default)]
pub struct SettingsDirectory {
    inner: Rc<RefCell<DirectoryState>>,
}

impl SettingsDirectory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> Rc<SettingsSnapshot> {
        Rc::clone(&self.inner.borrow().snapshot)
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    pub fn subscribe(
        &self,
        listener: impl Fn(&SettingsSnapshot) + 'static,
    ) -> SettingsSnapshotSubscription {
        let mut state = self.inner.borrow_mut();
        let id = state.next_subscriber;
        state.next_subscriber += 1;
        state.subscribers.insert(id, Rc::new(listener));
        SettingsSnapshotSubscription {
            inner: Rc::downgrade(&self.inner),
            id,
        }
    }

    pub fn set_application(&self, application: &Application) {
        self.inner.borrow_mut().application = Some(application.clone());
        self.rebuild();
    }

    pub fn merge_application(&self, application: &Application) {
        self.set_application(application);
    }

    pub fn clear_application(&self) {
        self.inner.borrow_mut().application = None;
        self.rebuild();
    }

    pub fn add_page(&self, ep: ConfigurableEP, plugin: Option<String>) {
        let owner = match plugin {
            Some(plugin_id) => SettingsOwner::plugin(plugin_id),
            None => SettingsOwner::ide(DEFAULT_BUILTIN_MODULE),
        };
        self.add_page_with_owner(owner, ep);
    }

    pub fn add_page_with_owner(&self, owner: SettingsOwner, ep: ConfigurableEP) {
        self.inner.borrow_mut().builtin_pages.push(RegisteredPage {
            owner,
            descriptor: ep,
        });
        self.rebuild();
    }

    pub fn add_group(&self, group: ConfigurableGroupDescriptor) {
        self.add_group_with_owner(SettingsOwner::ide(DEFAULT_BUILTIN_MODULE), group);
    }

    pub fn add_group_with_owner(&self, owner: SettingsOwner, group: ConfigurableGroupDescriptor) {
        self.inner
            .borrow_mut()
            .builtin_groups
            .push(RegisteredGroup {
                owner,
                descriptor: group,
            });
        self.rebuild();
    }

    pub fn add_legacy_page(&self, page: LegacyConfigurable, plugin: Option<String>) {
        let ep = project_legacy_page(&page);
        self.add_page(ep, plugin);
    }

    pub fn set_filter_context(&self, context: SettingsFilterContext) {
        self.inner.borrow_mut().context = context;
        self.rebuild();
    }

    pub fn set_non_default_project(&self, non_default_project: bool) {
        self.inner.borrow_mut().context.non_default_project = non_default_project;
        self.rebuild();
    }

    pub fn set_disabled_plugins(&self, plugins: impl IntoIterator<Item = String>) {
        self.inner.borrow_mut().context.disabled_plugins = plugins.into_iter().collect();
        self.rebuild();
    }

    pub fn set_providers(&self, providers: SettingsProviders) {
        self.inner.borrow_mut().providers = providers;
        self.rebuild();
    }

    pub fn providers(&self) -> SettingsProviders {
        self.inner.borrow().providers.clone()
    }

    pub fn register_provider(
        &self,
        key: impl Into<String>,
        is_available: impl Fn(&SettingsFilterContext) -> bool + 'static,
    ) {
        self.inner
            .borrow_mut()
            .providers
            .register_provider(key, is_available);
        self.rebuild();
    }

    pub fn register_children_provider(
        &self,
        key: impl Into<String>,
        children: impl Fn(&SettingsFilterContext) -> Vec<ConfigurableEP> + 'static,
    ) {
        self.inner
            .borrow_mut()
            .providers
            .register_children_provider(key, children);
        self.rebuild();
    }

    pub fn register_factory(&self, factory_key: impl Into<String>) {
        self.inner
            .borrow_mut()
            .providers
            .register_factory(factory_key);
        self.rebuild();
    }

    pub fn set_other_group(&self, id: impl Into<String>, title: impl Into<String>) {
        let mut state = self.inner.borrow_mut();
        state.other_group_id = id.into();
        state.other_group_title = title.into();
        drop(state);
        self.rebuild();
    }

    /// 重新收集应用扩展点与禁用插件状态并发布新快照。
    pub fn refresh(&self) {
        self.rebuild();
    }

    fn rebuild(&self) {
        let (groups, pages, context, providers, other_group_id, other_group_title, revision) = {
            let mut state = self.inner.borrow_mut();
            state.revision += 1;
            let revision = state.revision;
            let application = state.application.clone();
            let mut context = state.context.clone();
            if let Some(application) = &application
                && let Ok(disabled) = application.disabled_plugin_ids()
            {
                context.disabled_plugins.extend(disabled);
            }
            let mut groups = state.builtin_groups.clone();
            let mut pages = state.builtin_pages.clone();
            if let Some(application) = &application {
                let (mut app_groups, mut app_pages) = collect_application_entries(application);
                groups.append(&mut app_groups);
                pages.append(&mut app_pages);
            }
            (
                groups,
                pages,
                context,
                state.providers.clone(),
                state.other_group_id.clone(),
                state.other_group_title.clone(),
                revision,
            )
        };
        let input = SettingsAssemblyInput {
            groups,
            pages,
            providers,
            context,
            other_group_id,
            other_group_title,
        };
        let snapshot = Rc::new(assemble_settings_snapshot(&input, revision));
        let subscribers: Vec<SnapshotListener> = {
            let mut state = self.inner.borrow_mut();
            state.snapshot = Rc::clone(&snapshot);
            state.subscribers.values().cloned().collect()
        };
        for subscriber in subscribers {
            subscriber(&snapshot);
        }
    }
}

/// 目录快照订阅句柄；Drop 时取消订阅。
pub struct SettingsSnapshotSubscription {
    inner: Weak<RefCell<DirectoryState>>,
    id: u64,
}

impl Drop for SettingsSnapshotSubscription {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.upgrade()
            && let Ok(mut state) = inner.try_borrow_mut()
        {
            state.subscribers.remove(&self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor, PluginHost};
    use crate::ui::settings::{
        contribute_application_configurable, contribute_project_configurable,
        contribute_settings_group, declare_extensions as declare_ui_settings_extensions,
    };

    fn schema(id: &str, title: &str) -> ConfigurableEP {
        ConfigurableEP::new(id, title).with_field(SettingsField::text(
            format!("{}.value", id.replace(['.', '-'], "_")),
            "值",
        ))
    }

    fn page(owner: SettingsOwner, ep: ConfigurableEP) -> RegisteredPage {
        RegisteredPage {
            owner,
            descriptor: ep,
        }
    }

    fn group(owner: SettingsOwner, descriptor: ConfigurableGroupDescriptor) -> RegisteredGroup {
        RegisteredGroup { owner, descriptor }
    }

    fn ide_page(ep: ConfigurableEP) -> RegisteredPage {
        page(SettingsOwner::ide("module"), ep)
    }

    fn ids(nodes: &[SettingsNode]) -> Vec<&str> {
        nodes.iter().map(|node| node.id.as_str()).collect()
    }

    #[test]
    fn owner_and_placement_descriptor_helpers_and_validation() {
        let ide = SettingsOwner::ide("platform-appearance");
        assert_eq!(ide.module(), Some("platform-appearance"));
        assert_eq!(ide.plugin_id(), None);
        let plugin = SettingsOwner::plugin("vendor.plugin");
        assert_eq!(plugin.module(), None);
        assert_eq!(plugin.plugin_id(), Some("vendor.plugin"));

        let custom = ConfigurableEP::new("p.custom", "自定义").with_factory_key("factory.custom");
        assert_eq!(
            custom.kind,
            ConfigurablePageKind::Custom {
                factory_key: "factory.custom".to_string()
            }
        );
        assert_eq!(custom.kind.factory_key(), Some("factory.custom"));
        assert!(custom.kind.is_custom());
        let default_custom = ConfigurableEP::new("p.custom2", "自定义").as_custom();
        assert_eq!(default_custom.kind.factory_key(), Some("p.custom2"));
        assert!(
            ConfigurableEP::new("p.group", "组")
                .as_group()
                .kind
                .is_group()
        );
        assert!(ConfigurableEP::new("p.schema", "页").kind.is_schema());

        assert!(
            ConfigurableEP::new("p", "页")
                .with_slot(" ")
                .validate()
                .is_err()
        );
        assert!(
            ConfigurableEP::new("p", "页")
                .with_children_provider(" ")
                .validate()
                .is_err()
        );
        assert!(
            ConfigurableEP::new("p", "页")
                .with_factory_key(" ")
                .validate()
                .is_err()
        );
        assert!(
            ConfigurableEP::new("p", "页")
                .with_provider(" ")
                .validate()
                .is_err()
        );
        assert!(
            ConfigurableGroupDescriptor::new("g", "分组")
                .with_children_ep(" ")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn sorting_uses_weight_desc_then_title_then_id_for_roots_and_siblings() {
        let group_node = group(
            SettingsOwner::ide("m"),
            ConfigurableGroupDescriptor::new("group.main", "主分组").with_weight(50),
        );
        let mut input = SettingsAssemblyInput::default();
        input.groups.push(group_node);
        input.pages = vec![
            ide_page(schema("root.low", "Beta").with_group_weight(1)),
            ide_page(schema("root.high", "Zeta").with_group_weight(9)),
            ide_page(schema("root.same.b", "Alpha").with_group_weight(5)),
            ide_page(schema("root.same.a", "Alpha").with_group_weight(5)),
            ide_page(
                schema("child.b", "乙")
                    .with_group("group.main")
                    .with_group_weight(2),
            ),
            ide_page(
                schema("child.a", "甲")
                    .with_group_weight(3)
                    .with_group("group.main"),
            ),
            ide_page(
                schema("child.c", "丙")
                    .with_group_weight(2)
                    .with_group("group.main"),
            ),
        ];
        let snapshot = assemble_settings_snapshot(&input, 1);
        assert_eq!(
            ids(&snapshot.roots),
            vec![
                "group.main",
                "root.high",
                "root.same.a",
                "root.same.b",
                "root.low"
            ]
        );
        let main = snapshot.find("group.main").unwrap();
        assert_eq!(ids(&main.children), vec!["child.a", "child.c", "child.b"]);
        assert_eq!(main.children[0].path, "主分组 / 甲");
        assert!(
            snapshot.diagnostics.is_empty(),
            "{:?}",
            snapshot.diagnostics
        );
    }

    #[test]
    fn placement_resolves_root_group_page_slot_and_parent_precedence() {
        let mut input = SettingsAssemblyInput::default();
        input.groups.push(group(
            SettingsOwner::ide("m"),
            ConfigurableGroupDescriptor::new("group.general", "通用")
                .with_children_ep("general.children"),
        ));
        input.pages = vec![
            ide_page(schema("root.page", "根页")),
            ide_page(schema("group.page", "组内页").with_group("group.general")),
            ide_page(
                schema("composite.page", "复合页")
                    .as_group()
                    .with_group("group.general"),
            ),
            ide_page(schema("page.child", "父页子页").with_parent("composite.page")),
            ide_page(
                schema("slot.child", "槽子页")
                    .with_parent("group.general")
                    .with_slot("general.children"),
            ),
            ide_page(
                schema("precedence.page", "优先父页")
                    .with_group("missing.group")
                    .with_parent("composite.page"),
            ),
        ];
        let snapshot = assemble_settings_snapshot(&input, 7);
        assert_eq!(snapshot.revision, 7);
        assert_eq!(
            snapshot.find("root.page").unwrap().placement,
            SettingsPlacement::Root
        );
        assert_eq!(
            snapshot.find("group.page").unwrap().placement,
            SettingsPlacement::Group {
                group_id: "group.general".to_string()
            }
        );
        assert_eq!(
            snapshot.find("composite.page").unwrap().placement,
            SettingsPlacement::Group {
                group_id: "group.general".to_string()
            }
        );
        assert_eq!(
            snapshot.find("page.child").unwrap().placement,
            SettingsPlacement::Page {
                parent_id: "composite.page".to_string()
            }
        );
        assert_eq!(
            snapshot.find("slot.child").unwrap().placement,
            SettingsPlacement::Slot {
                parent_id: "group.general".to_string(),
                slot: "general.children".to_string()
            }
        );
        assert_eq!(
            snapshot.find("precedence.page").unwrap().placement,
            SettingsPlacement::Page {
                parent_id: "composite.page".to_string()
            }
        );
        assert_eq!(
            snapshot.path_of("precedence.page"),
            Some("通用 / 复合页 / 优先父页")
        );
        assert_eq!(
            snapshot.find("composite.page").unwrap().owner,
            SettingsOwner::ide("module")
        );
        assert!(
            snapshot.diagnostics.is_empty(),
            "{:?}",
            snapshot.diagnostics
        );

        let mut mismatch = SettingsAssemblyInput::default();
        mismatch.groups.push(group(
            SettingsOwner::ide("m"),
            ConfigurableGroupDescriptor::new("group.a", "甲").with_children_ep("a.children"),
        ));
        mismatch.pages.push(ide_page(
            schema("bad.slot", "错槽页")
                .with_parent("group.a")
                .with_slot("b.children"),
        ));
        let mismatch_snapshot = assemble_settings_snapshot(&mismatch, 1);
        assert_eq!(
            mismatch_snapshot
                .diagnostics_of(SettingsDiagnosticKind::SlotMismatch)
                .len(),
            1
        );
        assert!(mismatch_snapshot.find("bad.slot").is_some());
    }

    #[test]
    fn nested_children_attach_inherit_owner_and_keep_existing_paths() {
        let mut input = SettingsAssemblyInput::default();
        input.groups.push(group(
            SettingsOwner::plugin("p.group"),
            ConfigurableGroupDescriptor::new("group.tree", "树分组")
                .with_icon("settings.general")
                .with_description("树分组说明")
                .with_keywords(["tree", "group"]),
        ));
        input.pages.push(page(
            SettingsOwner::plugin("p.group"),
            schema("tree.page", "树设置页")
                .with_group("group.tree")
                .with_child(
                    schema("tree.page.editor", "编辑器子页")
                        .with_child(schema("tree.page.editor.advanced", "高级子页")),
                ),
        ));
        let snapshot = assemble_settings_snapshot(&input, 1);
        let advanced = snapshot.find("tree.page.editor.advanced").unwrap();
        assert_eq!(advanced.path, "树分组 / 树设置页 / 编辑器子页 / 高级子页");
        assert_eq!(
            advanced.placement,
            SettingsPlacement::Page {
                parent_id: "tree.page.editor".to_string()
            }
        );
        assert_eq!(advanced.owner, SettingsOwner::plugin("p.group"));
        let tree_group = snapshot.find("group.tree").unwrap();
        assert_eq!(tree_group.icon.as_deref(), Some("settings.general"));
        assert_eq!(tree_group.description, "树分组说明");
        assert_eq!(tree_group.keywords, vec!["tree", "group"]);
        assert!(!tree_group.is_page);
        assert!(snapshot.diagnostics.is_empty());
    }

    #[test]
    fn children_provider_expands_dynamic_subpages_and_missing_provider_is_diagnosed() {
        let mut providers = SettingsProviders::new();
        providers.register_children_provider("hub.builder", |_| {
            vec![
                schema("hub.dynamic.a", "动态 A"),
                schema("hub.dynamic.b", "动态 B").with_children_provider("hub.nested"),
            ]
        });
        providers.register_children_provider("hub.nested", |_| vec![schema("hub.deep", "深层")]);
        let mut input = SettingsAssemblyInput {
            providers,
            ..SettingsAssemblyInput::default()
        };
        input.pages.push(ide_page(
            schema("hub", "中枢")
                .as_group()
                .with_children_provider("hub.builder"),
        ));
        input.pages.push(ide_page(
            schema("broken.hub", "坏中枢").with_children_provider("hub.missing"),
        ));
        let snapshot = assemble_settings_snapshot(&input, 1);
        assert_eq!(snapshot.path_of("hub.dynamic.a"), Some("中枢 / 动态 A"));
        assert_eq!(snapshot.path_of("hub.deep"), Some("中枢 / 动态 B / 深层"));
        let missing = snapshot.diagnostics_of(SettingsDiagnosticKind::MissingProvider);
        assert!(
            missing
                .iter()
                .any(|diagnostic| diagnostic.id == "broken.hub"),
            "{:?}",
            snapshot.diagnostics
        );
    }

    #[test]
    fn children_provider_refresh_withdraws_and_restores_children_with_parent_availability() {
        let children_enabled = Rc::new(Cell::new(true));
        let hub_available = Rc::new(Cell::new(true));
        let children_flag = Rc::clone(&children_enabled);
        let availability_flag = Rc::clone(&hub_available);
        let directory = SettingsDirectory::new();
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&events);
        let _subscription = directory.subscribe(move |snapshot| {
            sink.borrow_mut().push((
                snapshot.revision,
                snapshot.find("hub.dynamic").is_some(),
                snapshot.page_count(),
            ));
        });
        directory.register_provider("hub.available", move |_| availability_flag.get());
        directory.register_children_provider("hub.children", move |_| {
            if children_flag.get() {
                vec![schema("hub.dynamic", "动态子页")]
            } else {
                Vec::new()
            }
        });
        directory.add_page_with_owner(
            SettingsOwner::ide("module"),
            schema("hub", "复合同页")
                .as_group()
                .with_provider("hub.available")
                .with_children_provider("hub.children"),
        );
        let snapshot = directory.snapshot();
        assert!(snapshot.find("hub.dynamic").is_some());
        assert_eq!(snapshot.path_of("hub.dynamic"), Some("复合同页 / 动态子页"));

        children_enabled.set(false);
        directory.refresh();
        let withdrawn = directory.snapshot();
        assert!(withdrawn.find("hub.dynamic").is_none());
        assert!(withdrawn.find("hub").is_some());

        children_enabled.set(true);
        directory.refresh();
        assert!(directory.snapshot().find("hub.dynamic").is_some());

        hub_available.set(false);
        directory.refresh();
        let hidden_parent = directory.snapshot();
        assert!(hidden_parent.find("hub").is_none());
        assert!(
            hidden_parent.find("hub.dynamic").is_none(),
            "父页 provider 不可用时时其动态子页一并隐藏"
        );

        hub_available.set(true);
        directory.refresh();
        let restored = directory.snapshot();
        assert!(restored.find("hub").is_some());
        assert!(restored.find("hub.dynamic").is_some());
        assert!(
            events.borrow().windows(2).all(|pair| pair[0].0 < pair[1].0),
            "每次刷新发布递增修订号通知: {:?}",
            events.borrow()
        );
    }

    #[test]
    fn provider_availability_and_non_default_project_filter_pages() {
        let available = Rc::new(Cell::new(true));
        let flag = Rc::clone(&available);
        let directory = SettingsDirectory::new();
        directory.register_provider("feature.toggle", move |_| flag.get());
        directory.register_factory("custom.factory");
        directory.add_page_with_owner(
            SettingsOwner::ide("m"),
            schema("feature.page", "特性页")
                .with_provider("feature.toggle")
                .dynamic(),
        );
        directory.add_page_with_owner(
            SettingsOwner::ide("m"),
            schema("project.only", "工程页").non_default_project(),
        );
        directory.add_page_with_owner(
            SettingsOwner::ide("m"),
            schema("missing.provider.page", "缺提供者").with_provider("feature.unknown"),
        );
        let first = directory.snapshot();
        assert!(first.find("feature.page").is_some());
        assert!(first.find("project.only").is_none());
        assert!(first.find("missing.provider.page").is_none());
        assert_eq!(
            first
                .diagnostics_of(SettingsDiagnosticKind::MissingProvider)
                .len(),
            1
        );

        available.set(false);
        directory.refresh();
        assert!(directory.snapshot().find("feature.page").is_none());
        directory.set_non_default_project(true);
        let third = directory.snapshot();
        assert!(third.find("project.only").is_some());
        assert!(third.revision > first.revision);
        assert_eq!(third.revision, directory.revision());
    }

    #[test]
    fn disabled_plugin_filter_hides_owned_groups_and_pages() {
        let directory = SettingsDirectory::new();
        directory.add_group_with_owner(
            SettingsOwner::plugin("vendor.plugin"),
            ConfigurableGroupDescriptor::new("vendor.group", "插件组"),
        );
        directory.add_page_with_owner(
            SettingsOwner::plugin("vendor.plugin"),
            schema("vendor.page", "插件页").with_group("vendor.group"),
        );
        directory.add_page_with_owner(
            SettingsOwner::plugin("other.plugin"),
            schema("other.page", "其他插件页"),
        );
        assert_eq!(directory.snapshot().page_count(), 2);
        directory.set_disabled_plugins(["vendor.plugin".to_string()]);
        let snapshot = directory.snapshot();
        assert_eq!(snapshot.page_count(), 1);
        assert!(snapshot.find("vendor.page").is_none());
        assert!(snapshot.find("vendor.group").is_none());
        assert!(snapshot.find("other.page").is_some());
        directory.set_disabled_plugins(Vec::<String>::new());
        assert_eq!(directory.snapshot().page_count(), 2);
    }

    #[test]
    fn duplicate_orphan_cycle_missing_factory_and_missing_content_are_diagnosed() {
        let input = SettingsAssemblyInput {
            pages: vec![
                ide_page(schema("dup", "先注册")),
                ide_page(schema("dup", "后注册")),
                ide_page(schema("orphan", "孤儿").with_parent("missing.parent")),
                ide_page(schema("cycle.a", "环 A").with_parent("cycle.b")),
                ide_page(schema("cycle.b", "环 B").with_parent("cycle.a")),
                ide_page(schema("self.cycle", "自环").with_parent("self.cycle")),
                ide_page(ConfigurableEP::new("empty.schema", "空表单")),
                ide_page(
                    ConfigurableEP::new("missing.factory", "缺工厂").with_factory_key("no.factory"),
                ),
            ],
            ..SettingsAssemblyInput::default()
        };
        let snapshot = assemble_settings_snapshot(&input, 1);
        assert_eq!(snapshot.find("dup").unwrap().title, "先注册");
        assert_eq!(
            snapshot
                .diagnostics_of(SettingsDiagnosticKind::DuplicateId)
                .len(),
            1
        );
        let orphan = snapshot.find("orphan").unwrap();
        assert_eq!(
            orphan.placement,
            SettingsPlacement::Group {
                group_id: OTHER_SETTINGS_GROUP_ID.to_string()
            }
        );
        assert_eq!(
            snapshot
                .diagnostics_of(SettingsDiagnosticKind::Orphan)
                .len(),
            1
        );
        assert_eq!(
            snapshot.diagnostics_of(SettingsDiagnosticKind::Cycle).len(),
            3
        );
        assert_eq!(
            snapshot
                .diagnostics_of(SettingsDiagnosticKind::MissingFactory)
                .len(),
            1
        );
        assert_eq!(
            snapshot
                .diagnostics_of(SettingsDiagnosticKind::MissingContent)
                .len(),
            1
        );
        let other = snapshot.find(OTHER_SETTINGS_GROUP_ID).unwrap();
        assert_eq!(other.title, DEFAULT_OTHER_GROUP_TITLE);
        assert_eq!(other.owner, SettingsOwner::ide(PLATFORM_SETTINGS_MODULE));
        for id in ["orphan", "cycle.a", "cycle.b", "self.cycle"] {
            assert!(snapshot.find(id).is_some(), "{id} 应归入其他设置");
        }
        assert_eq!(
            snapshot.roots.last().map(|node| node.id.as_str()),
            Some(OTHER_SETTINGS_GROUP_ID)
        );

        // 已声明的真实其他设置分组优先复用，且注册工厂后不再报缺工厂。
        let mut custom = SettingsAssemblyInput::default();
        custom.groups.push(group(
            SettingsOwner::ide("m"),
            ConfigurableGroupDescriptor::new("group.other", "其他设置"),
        ));
        custom.providers.register_factory("known.factory");
        custom.pages.push(ide_page(
            schema("known", "已知工厂").with_factory_key("known.factory"),
        ));
        custom
            .pages
            .push(ide_page(schema("lost", "丢失").with_parent("nope")));
        let custom_snapshot = assemble_settings_snapshot(&custom, 1);
        assert_eq!(
            custom_snapshot.find("group.other").unwrap().children.len(),
            1
        );
        assert!(
            custom_snapshot
                .diagnostics_of(SettingsDiagnosticKind::MissingFactory)
                .is_empty()
        );
    }

    struct LegacyPlugin;

    impl Plugin for LegacyPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("legacy.plugin", "Legacy Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            crate::settings_pages::contribute(
                host,
                LegacyConfigurable::new("legacy.page", "旧页")
                    .with_description("旧页说明")
                    .with_keywords(&["legacy", "old"])
                    .with_parent("group.legacy")
                    .in_scope(SettingScope::Project)
                    .lazy()
                    .with_field(SettingsField::text("legacy.value", "值"))
                    .with_validate(|| Ok(()))
                    .with_reset(|application| {
                        application
                            .settings()
                            .remove("legacy.value")
                            .map(|_| ())
                            .map_err(|error| error.to_string())
                    }),
            );
            contribute_settings_group(
                host,
                ConfigurableGroupDescriptor::new("group.legacy", "旧分组"),
            );
            contribute_application_configurable(host, schema("unified.app", "统一应用页"));
            contribute_project_configurable(host, schema("unified.project", "统一工程页"));
        }
    }

    #[test]
    fn legacy_settings_page_projects_to_unified_descriptor() {
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-platform-catalog-legacy-{}",
            std::process::id()
        )));
        declare_ui_settings_extensions(&app).expect("声明统一设置 EP");
        crate::settings_pages::declare_extensions(&app).expect("声明旧设置页 EP");
        let report = app.load_plugins(&[&LegacyPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let (groups, pages) = collect_application_entries(&app);
        assert_eq!(groups.len(), 1);
        let legacy = pages
            .iter()
            .find(|entry| entry.descriptor.id == "legacy.page")
            .expect("旧页投影");
        assert_eq!(legacy.owner, SettingsOwner::plugin("legacy.plugin"));
        assert_eq!(legacy.descriptor.display_name, "旧页");
        assert_eq!(legacy.descriptor.description, "旧页说明");
        assert_eq!(legacy.descriptor.keywords, vec!["legacy", "old"]);
        assert_eq!(legacy.descriptor.parent_id.as_deref(), Some("group.legacy"));
        assert_eq!(legacy.descriptor.scope, SettingScope::Project);
        assert!(legacy.descriptor.lazy);
        assert_eq!(legacy.descriptor.fields.len(), 1);
        assert_eq!(legacy.descriptor.kind, ConfigurablePageKind::Schema);
        assert!(legacy.descriptor.validate.is_some());
        assert!(legacy.descriptor.reset.is_some());

        let project = pages
            .iter()
            .find(|entry| entry.descriptor.id == "unified.project")
            .expect("工程页");
        assert_eq!(project.descriptor.scope, SettingScope::Project);

        let directory = SettingsDirectory::new();
        directory.set_application(&app);
        let snapshot = directory.snapshot();
        assert_eq!(snapshot.path_of("legacy.page"), Some("旧分组 / 旧页"));
        assert!(snapshot.find("unified.app").is_some());
        assert_eq!(
            snapshot.find("unified.project").unwrap().scope,
            Some(SettingScope::Project)
        );

        app.set_plugin_enabled("legacy.plugin", false).unwrap();
        directory.refresh();
        assert!(directory.snapshot().find("legacy.page").is_none());
        assert!(directory.snapshot().find("unified.app").is_none());
        app.set_plugin_enabled("legacy.plugin", true).unwrap();
        directory.refresh();
        assert!(directory.snapshot().find("legacy.page").is_some());
    }

    #[test]
    fn snapshot_is_immutable_and_directory_notifies_subscribers_with_revisions() {
        let directory = SettingsDirectory::new();
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&events);
        let subscription = directory.subscribe(move |snapshot| {
            sink.borrow_mut()
                .push((snapshot.revision, snapshot.page_count()));
        });
        assert_eq!(directory.snapshot().revision, 0);
        assert_eq!(directory.snapshot().page_count(), 0);

        directory.add_page_with_owner(SettingsOwner::ide("m"), schema("one", "一"));
        let after_one = directory.snapshot();
        assert_eq!(after_one.revision, 1);
        assert_eq!(after_one.page_count(), 1);

        directory.add_page_with_owner(SettingsOwner::plugin("test.plugin"), schema("two", "二"));
        let after_two = directory.snapshot();
        assert_eq!(after_two.revision, 2);
        assert_eq!(after_two.page_count(), 2);
        assert_eq!(after_one.page_count(), 1, "旧快照保持不可变");
        assert_eq!(after_one.revision, 1);
        assert_eq!(events.borrow().as_slice(), [(1, 1), (2, 2)]);
        drop(subscription);
        directory.add_page_with_owner(SettingsOwner::ide("m"), schema("three", "三"));
        assert_eq!(events.borrow().len(), 2, "退订后不再收到通知");
        assert_eq!(directory.revision(), 3);
    }
}
