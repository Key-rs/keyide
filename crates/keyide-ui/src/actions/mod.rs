//! 动作系统实现（UIF-1）：`ActionManagerImpl` / `ActionToolbarImpl` / `ActionPopupMenuImpl` /
//! `ActionPromoterImpl` 与动作树模型（`MenuModel`/`ToolbarModel`）。
//!
//! 默认只用 gpui-kit；本模块不依赖 gpui。产品通过 `ActionRegistration` 注册动作、通过
//! `ActionGroupContribution` 声明组树；插件声明式动作/组与旧 `COMMAND_EP` 经
//! `ingest_action_contributions`/`ingest_legacy_commands` 并入同一管理器。

pub mod builtin;
pub mod carrier;
pub mod carriers;
pub mod expanded_menu;
pub mod kernel;
pub mod keymap;
pub mod legacy;
pub mod palette;
pub mod rules;
pub mod search;
pub mod show_diff;
pub mod state;
pub mod tree;
pub mod update;
pub mod views;

pub use show_diff::ShowDiffAction;

use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::commands::{COMMAND_EP, CommandPlace, CommandToggle};
use keyide_platform::readiness::ReadinessKind;
use keyide_platform::ui::action::{
    ACTION_EP, ACTION_GROUP_EP, ACTION_PROMOTER_EP, ActionAnchor, ActionContribution,
    ActionGroupContribution, ActionId, ActionManager, ActionMember, ActionNode, ActionPopupMenu,
    ActionPromoter, ActionToolbar, AddToGroup, AnAction, AnActionEvent, Presentation,
};
use keyide_platform::ui::data::{DataContext, DataContextExt, PROJECT, READINESS};

pub use legacy::{DeclarativeAction, LegacyCommandAction, legacy_command_action};
pub use update::{ActionUpdateSession, SendDataContext};

/// 动作注册信息：动作实现 + 该动作在载体上的元数据。
#[derive(Clone)]
pub struct ActionRegistration {
    pub action: Rc<dyn AnAction>,
    pub places: Vec<String>,
    pub toggle: CommandToggle,
    pub icon: Option<String>,
    pub text: Option<String>,
    pub description: Option<String>,
    pub readiness: Option<ReadinessKind>,
    pub searchable: bool,
}

impl ActionRegistration {
    pub fn new(action: Rc<dyn AnAction>) -> Self {
        Self {
            action,
            places: Vec::new(),
            toggle: CommandToggle::None,
            icon: None,
            text: None,
            description: None,
            readiness: None,
            searchable: true,
        }
    }

    pub fn with_place(mut self, place: impl Into<String>) -> Self {
        self.places.push(place.into());
        self
    }

    pub fn with_places(mut self, places: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.places.extend(places.into_iter().map(Into::into));
        self
    }

    pub fn with_command_places(mut self, places: &[CommandPlace]) -> Self {
        self.places
            .extend(places.iter().map(|place| place.action_place().to_string()));
        self
    }

    pub fn with_toggle(mut self, toggle: CommandToggle) -> Self {
        self.toggle = toggle;
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_readiness(mut self, readiness: ReadinessKind) -> Self {
        self.readiness = Some(readiness);
        self
    }

    pub fn with_searchable(mut self, searchable: bool) -> Self {
        self.searchable = searchable;
        self
    }
}

/// 声明式 `add-to-group` 记录：待插入成员 + 目标组/锚点。
#[derive(Clone)]
struct PlacementEntry {
    member: ActionMember,
    placement: AddToGroup,
}

struct ActionManagerInner {
    actions: HashMap<ActionId, ActionRegistration>,
    top_level: Vec<ActionId>,
    groups: HashMap<ActionId, ActionGroupContribution>,
    placements: Vec<PlacementEntry>,
    promoters: Vec<Rc<dyn ActionPromoter>>,
    revision: u64,
}

impl ActionManagerInner {
    fn new() -> Self {
        Self {
            actions: HashMap::new(),
            top_level: Vec::new(),
            groups: HashMap::new(),
            placements: Vec::new(),
            promoters: Vec::new(),
            revision: 0,
        }
    }
}

/// 动作管理器实现（内部共享 `Rc<RefCell<...>>`，可克隆给工具栏/弹出菜单持有）。
#[derive(Clone)]
pub struct ActionManagerImpl {
    inner: Rc<RefCell<ActionManagerInner>>,
}

impl Default for ActionManagerImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl ActionManagerImpl {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(ActionManagerInner::new())),
        }
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    pub fn len(&self) -> usize {
        self.inner.borrow().actions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.borrow().actions.is_empty()
    }

    pub fn contains(&self, id: &ActionId) -> bool {
        self.inner.borrow().actions.contains_key(id)
    }

    pub fn contains_group(&self, id: &ActionId) -> bool {
        self.inner.borrow().groups.contains_key(id)
    }

    pub fn add_action(&self, id: ActionId, registration: ActionRegistration) -> Result<(), String> {
        let mut inner = self.inner.borrow_mut();
        if inner.actions.contains_key(&id) {
            return Err(format!("动作 id 重复登记: {id}"));
        }
        inner.actions.insert(id, registration);
        inner.revision = inner.revision.saturating_add(1);
        Ok(())
    }

    /// 注册声明式动作贡献；同时记录 `add-to-group` 挂载点。
    pub fn add_contribution(
        &self,
        contribution: &ActionContribution,
        action: Rc<dyn AnAction>,
    ) -> Result<(), String> {
        let registration = ActionRegistration::new(action)
            .with_places(contribution.places.iter().cloned())
            .with_toggle(contribution.toggle)
            .with_text(contribution.text.clone())
            .with_searchable(contribution.searchable);
        let registration = if let Some(icon) = &contribution.icon {
            registration.with_icon(icon.clone())
        } else {
            registration
        };
        let registration = if let Some(description) = &contribution.description {
            registration.with_description(description.clone())
        } else {
            registration
        };
        let id = contribution.id.clone();
        self.add_action(id.clone(), registration)?;
        for placement in &contribution.add_to_groups {
            self.add_placement(ActionMember::Action(id.clone()), placement.clone());
        }
        Ok(())
    }

    pub fn add_group(&self, group: ActionGroupContribution) -> Result<(), String> {
        let mut inner = self.inner.borrow_mut();
        let id = group.id.clone();
        if inner.groups.contains_key(&id) {
            return Err(format!("动作组 id 重复登记: {id}"));
        }
        let mut nested = Vec::new();
        collect_nested_groups(&group, &mut nested);
        for nested_group in nested {
            if nested_group.id != id {
                if inner.groups.contains_key(&nested_group.id) {
                    return Err(format!("动作组 id 重复登记: {}", nested_group.id));
                }
                inner.groups.insert(nested_group.id.clone(), nested_group);
            }
        }
        for placement in &group.add_to_groups {
            inner.placements.push(PlacementEntry {
                member: ActionMember::GroupRef(id.clone()),
                placement: placement.clone(),
            });
        }
        inner.groups.insert(id.clone(), group);
        inner.top_level.push(id);
        inner.revision = inner.revision.saturating_add(1);
        Ok(())
    }

    pub fn add_promoter(&self, promoter: Rc<dyn ActionPromoter>) {
        let mut inner = self.inner.borrow_mut();
        if inner
            .promoters
            .iter()
            .any(|existing| Rc::ptr_eq(existing, &promoter))
        {
            return;
        }
        inner.promoters.push(promoter);
        inner.revision = inner.revision.saturating_add(1);
    }

    pub fn add_placement(&self, member: ActionMember, placement: AddToGroup) {
        let mut inner = self.inner.borrow_mut();
        inner.placements.push(PlacementEntry { member, placement });
        inner.revision = inner.revision.saturating_add(1);
    }

    /// 合并 `Application` 上的声明式动作/组/提升器 EP（静态插件/产品/运行时统一 DTO）。
    pub fn ingest_action_contributions(&self, application: &Application) -> Vec<String> {
        let mut failures = Vec::new();
        for entry in application.extensions().items(&ACTION_EP) {
            let contribution = &*entry.value;
            let id = contribution.id.clone();
            if self.contains(&id) {
                continue;
            }
            let action: Rc<dyn AnAction> = Rc::new(DeclarativeAction::new(contribution.clone()));
            if let Err(error) = self.add_contribution(contribution, action) {
                failures.push(error);
            }
        }
        for entry in application.extensions().items(&ACTION_GROUP_EP) {
            if self.contains_group(&entry.value.id) {
                continue;
            }
            if let Err(error) = self.add_group((*entry.value).clone()) {
                failures.push(error);
            }
        }
        for entry in application.extensions().items(&ACTION_PROMOTER_EP) {
            self.add_promoter((*entry.value).clone());
        }
        failures
    }

    /// 把旧 `COMMAND_EP` 命令并入动作模型（已存在同 id 动作时跳过，保持产品适配优先）。
    pub fn ingest_legacy_commands(&self, application: &Application) -> Vec<String> {
        let mut failures = Vec::new();
        for entry in application.extensions().items(&COMMAND_EP) {
            let contribution = &*entry.value;
            let id = ActionId::new(contribution.id.clone());
            if self.contains(&id) {
                continue;
            }
            let action = legacy_command_action(contribution.clone());
            let mut registration = ActionRegistration::new(action)
                .with_command_places(contribution.places)
                .with_toggle(contribution.toggle)
                .with_text(contribution.text.clone());
            if let Some(icon) = &contribution.icon {
                registration = registration.with_icon(icon.clone());
            }
            if let Err(error) = self.add_action(id, registration) {
                failures.push(error);
            }
        }
        failures
    }

    /// 同时并入新动作/组 DTO 与旧命令 EP。
    pub fn ingest_application(&self, application: &Application) -> Vec<String> {
        let mut failures = self.ingest_action_contributions(application);
        failures.extend(self.ingest_legacy_commands(application));
        failures
    }

    /// 计算某动作在某 place 的呈现；未登记 id 返回隐藏禁用（文本回退 id）。
    pub fn presentation(
        &self,
        id: &ActionId,
        place: &str,
        context: &dyn DataContext,
        native_host: Option<&dyn Any>,
    ) -> Presentation {
        let registration = {
            let inner = self.inner.borrow();
            inner.actions.get(id).cloned()
        };
        match registration {
            None => Presentation::default()
                .with_text(id.as_str())
                .with_visible(false)
                .with_enabled(false),
            Some(registration) => {
                compute_presentation(&registration, id, place, context, native_host)
            }
        }
    }

    pub fn presentation_on_ui(
        &self,
        id: &ActionId,
        place: &str,
        context: &dyn DataContext,
    ) -> Presentation {
        self.presentation(id, place, context, None)
    }

    /// 在动作支持 `background_update` 时经 `ActionUpdateSession` 后台更新；否则返回 `false`。
    pub fn spawn_background_update<F>(
        &self,
        id: &ActionId,
        place: &str,
        context: &crate::context::UiContext,
        session: &mut ActionUpdateSession,
        snapshot: SendDataContext,
        on_result: F,
    ) -> bool
    where
        F: FnOnce(Presentation) + 'static,
    {
        let registration = {
            let inner = self.inner.borrow();
            inner.actions.get(id).cloned()
        };
        let Some(registration) = registration else {
            return false;
        };
        let action = registration.action.clone();
        let id = id.clone();
        let place = place.to_string();
        let context = context.clone();
        let place_for_update = place.clone();
        session.spawn_action_update(action.as_ref(), &place_for_update, snapshot, move |p| {
            on_result(finalize_presentation(
                &registration,
                &id,
                &place,
                &context,
                p,
            ));
        })
    }

    /// 执行动作（`action_performed`）；找不到动作返回 `false`。
    pub fn perform(
        &self,
        id: &ActionId,
        place: &str,
        context: &dyn DataContext,
        host: Option<&mut dyn Any>,
    ) -> bool {
        let registration = {
            let inner = self.inner.borrow();
            inner.actions.get(id).cloned()
        };
        let Some(registration) = registration else {
            return false;
        };
        let template = template_presentation(&registration);
        let mut event = AnActionEvent::new(place, context, template);
        if let Some(host) = host {
            event = event.with_native_host_mut(host);
        }
        registration.action.action_performed(&mut event);
        true
    }

    /// 构建某 place 的完整菜单模型（顶层组 + 未挂组动作）。
    pub fn menu_for_place(
        &self,
        place: &str,
        context: &dyn DataContext,
        native_host: Option<&dyn Any>,
    ) -> Vec<ActionNode> {
        let (top_level, groups, placements) = self.snapshot_tree();
        let mut nodes = Vec::new();
        for id in &top_level {
            if let Some(group) = groups.get(id) {
                nodes.extend(build_inline_group(
                    self,
                    group,
                    place,
                    context,
                    native_host,
                    &groups,
                    &placements,
                    true,
                ));
            }
        }
        if matches!(
            place,
            "ActionSearch" | "MainToolbar" | "EditorPopup" | "ToolwindowPopup"
        ) {
            let mut seen = HashSet::new();
            collect_seen_ids(&nodes, &mut seen);
            let mut unattached: Vec<ActionId> = {
                let inner = self.inner.borrow();
                inner
                    .actions
                    .keys()
                    .filter(|id| !seen.contains(*id))
                    .cloned()
                    .collect()
            };
            unattached.sort();
            for id in unattached {
                let presentation = self.presentation(&id, place, context, native_host);
                if presentation.visible {
                    nodes.push(ActionNode::Action { id, presentation });
                }
            }
        }
        nodes
    }

    /// 构建某组的子项模型（工具栏/弹出菜单按 group 创建）。
    pub fn group_menu(
        &self,
        place: &str,
        group_id: &ActionId,
        context: &dyn DataContext,
        native_host: Option<&dyn Any>,
    ) -> Vec<ActionNode> {
        let (_top_level, groups, placements) = self.snapshot_tree();
        let Some(group) = groups.get(group_id) else {
            return Vec::new();
        };
        build_members(
            self,
            &group.children,
            Some(group_id),
            place,
            context,
            native_host,
            &groups,
            &placements,
        )
    }

    pub fn toolbar_model(
        &self,
        place: &str,
        group_id: &ActionId,
        context: &dyn DataContext,
        native_host: Option<&dyn Any>,
    ) -> ToolbarModel {
        ToolbarModel {
            items: self.group_menu(place, group_id, context, native_host),
        }
    }

    pub fn promote_actions(
        &self,
        place: &str,
        context: &dyn DataContext,
        actions: Vec<ActionId>,
    ) -> Vec<ActionId> {
        let promoters = self.inner.borrow().promoters.clone();
        let mut current = actions;
        for promoter in promoters {
            current = promoter.as_ref().promote(place, context, current);
        }
        current
    }

    fn snapshot_tree(
        &self,
    ) -> (
        Vec<ActionId>,
        HashMap<ActionId, ActionGroupContribution>,
        Vec<PlacementEntry>,
    ) {
        let inner = self.inner.borrow();
        (
            inner.top_level.clone(),
            inner.groups.clone(),
            inner.placements.clone(),
        )
    }
}

fn collect_nested_groups(group: &ActionGroupContribution, out: &mut Vec<ActionGroupContribution>) {
    for member in &group.children {
        if let ActionMember::Group(child) = member {
            out.push((**child).clone());
            collect_nested_groups(child, out);
        }
    }
}

fn compute_presentation(
    registration: &ActionRegistration,
    id: &ActionId,
    place: &str,
    context: &dyn DataContext,
    native_host: Option<&dyn Any>,
) -> Presentation {
    let template = template_presentation(registration);
    let mut event = AnActionEvent::new(place, context, template);
    if let Some(host) = native_host {
        event = event.with_native_host(host);
    }
    registration.action.update(&mut event);
    finalize_presentation(registration, id, place, context, event.into_presentation())
}

fn template_presentation(registration: &ActionRegistration) -> Presentation {
    let mut template = registration.action.template_presentation();
    if template.text.is_none() {
        template.text = registration.text.clone();
    }
    if template.icon.is_none() {
        template.icon = registration.icon.clone();
    }
    if template.description.is_none() {
        template.description = registration.description.clone();
    }
    if registration.toggle != CommandToggle::None {
        template.toggle = registration.toggle;
    }
    template
}

fn finalize_presentation(
    registration: &ActionRegistration,
    _id: &ActionId,
    place: &str,
    context: &dyn DataContext,
    mut presentation: Presentation,
) -> Presentation {
    if registration.toggle != CommandToggle::None {
        presentation.toggle = registration.toggle;
    }
    presentation.visible = registration
        .places
        .iter()
        .any(|candidate| candidate == place)
        && presentation.visible;
    if let Some(required) = registration.readiness {
        presentation.enabled = presentation.enabled && readiness_allows(context, required);
    }
    presentation
}

fn readiness_allows(context: &dyn DataContext, required: ReadinessKind) -> bool {
    if let Some(readiness) = context.data(READINESS) {
        return readiness.allows(required);
    }
    context
        .data(PROJECT)
        .is_none_or(|project| project.readiness().allows(required))
}

#[allow(clippy::too_many_arguments)]
fn build_inline_group(
    manager: &ActionManagerImpl,
    group: &ActionGroupContribution,
    place: &str,
    context: &dyn DataContext,
    native_host: Option<&dyn Any>,
    groups: &HashMap<ActionId, ActionGroupContribution>,
    placements: &[PlacementEntry],
    is_top_level: bool,
) -> Vec<ActionNode> {
    if group.popup {
        let children = build_members(
            manager,
            &group.children,
            Some(&group.id),
            place,
            context,
            native_host,
            groups,
            placements,
        );
        let table_empty_top_slot = group.children.is_empty() && place == "MainMenu" && is_top_level;
        if children.is_empty() && !table_empty_top_slot {
            return Vec::new();
        }
        let enabled = group
            .children
            .iter()
            .any(|member| !matches!(member, ActionMember::Separator));
        let presentation = Presentation::default()
            .with_text(group.text.clone())
            .with_popup(true)
            .with_enabled(enabled);
        vec![ActionNode::Submenu {
            id: group.id.clone(),
            presentation,
            children,
        }]
    } else {
        build_members(
            manager,
            &group.children,
            Some(&group.id),
            place,
            context,
            native_host,
            groups,
            placements,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn build_members(
    manager: &ActionManagerImpl,
    members: &[ActionMember],
    group_id: Option<&ActionId>,
    place: &str,
    context: &dyn DataContext,
    native_host: Option<&dyn Any>,
    groups: &HashMap<ActionId, ActionGroupContribution>,
    placements: &[PlacementEntry],
) -> Vec<ActionNode> {
    let mut expanded = members.to_vec();
    if let Some(group_id) = group_id {
        for entry in placements {
            if entry.placement.group == *group_id {
                insert_member(&mut expanded, entry.member.clone(), &entry.placement);
            }
        }
    }
    let tidied = tidy_members(&expanded);
    let mut nodes = Vec::new();
    for member in tidied {
        match member {
            ActionMember::Separator => nodes.push(ActionNode::Separator),
            ActionMember::Action(id) => {
                let presentation = manager.presentation(&id, place, context, native_host);
                if presentation.visible {
                    nodes.push(ActionNode::Action {
                        id: id.clone(),
                        presentation,
                    });
                }
            }
            ActionMember::GroupRef(id) => {
                if let Some(group) = groups.get(&id) {
                    nodes.extend(build_inline_group(
                        manager,
                        group,
                        place,
                        context,
                        native_host,
                        groups,
                        placements,
                        false,
                    ));
                }
            }
            ActionMember::Group(child) => {
                nodes.extend(build_inline_group(
                    manager,
                    &child,
                    place,
                    context,
                    native_host,
                    groups,
                    placements,
                    false,
                ));
            }
        }
    }
    tidy_nodes(nodes)
}

fn member_key(member: &ActionMember) -> Option<ActionId> {
    match member {
        ActionMember::Action(id) | ActionMember::GroupRef(id) => Some(id.clone()),
        ActionMember::Group(group) => Some(group.id.clone()),
        ActionMember::Separator => None,
    }
}

fn insert_member(members: &mut Vec<ActionMember>, member: ActionMember, placement: &AddToGroup) {
    let key = member_key(&member);
    if let Some(key) = &key
        && members
            .iter()
            .any(|existing| member_key(existing).as_ref() == Some(key))
    {
        return;
    }
    match placement.anchor {
        ActionAnchor::First => members.insert(0, member),
        ActionAnchor::Last => members.push(member),
        ActionAnchor::Before | ActionAnchor::After => {
            let relative = placement.relative_to.as_ref();
            let position = relative.and_then(|relative| {
                members
                    .iter()
                    .position(|existing| member_key(existing).as_ref() == Some(relative))
            });
            match (position, placement.anchor) {
                (Some(index), ActionAnchor::Before) => members.insert(index, member),
                (Some(index), ActionAnchor::After) => members.insert(index + 1, member),
                _ => members.push(member),
            }
        }
    }
}

fn tidy_members(members: &[ActionMember]) -> Vec<ActionMember> {
    let mut out: Vec<ActionMember> = Vec::with_capacity(members.len());
    for member in members {
        if matches!(member, ActionMember::Separator)
            && (out.is_empty() || matches!(out.last(), Some(ActionMember::Separator)))
        {
            continue;
        }
        out.push(member.clone());
    }
    while matches!(out.last(), Some(ActionMember::Separator)) {
        out.pop();
    }
    out
}

fn tidy_nodes(nodes: Vec<ActionNode>) -> Vec<ActionNode> {
    let mut out: Vec<ActionNode> = Vec::with_capacity(nodes.len());
    for node in nodes {
        if matches!(node, ActionNode::Separator)
            && (out.is_empty() || matches!(out.last(), Some(ActionNode::Separator)))
        {
            continue;
        }
        out.push(node);
    }
    while matches!(out.last(), Some(ActionNode::Separator)) {
        out.pop();
    }
    out
}

fn collect_seen_ids(nodes: &[ActionNode], seen: &mut HashSet<ActionId>) {
    for node in nodes {
        match node {
            ActionNode::Separator => {}
            ActionNode::Action { id, .. } => {
                seen.insert(id.clone());
            }
            ActionNode::Submenu { id, children, .. } => {
                seen.insert(id.clone());
                collect_seen_ids(children, seen);
            }
        }
    }
}

/// 工具栏模型（载体可渲染为标题栏按钮/图标）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolbarModel {
    pub items: Vec<ActionNode>,
}

/// 菜单模型（载体可渲染为菜单/弹出项）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuModel {
    pub nodes: Vec<ActionNode>,
}

impl MenuModel {
    pub fn new(nodes: Vec<ActionNode>) -> Self {
        Self { nodes }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// 工具栏实现：绑定 manager + place + group。
pub struct ActionToolbarImpl {
    manager: ActionManagerImpl,
    place: String,
    group: ActionId,
}

impl ActionToolbarImpl {
    pub fn new(manager: ActionManagerImpl, place: impl Into<String>, group: ActionId) -> Self {
        Self {
            manager,
            place: place.into(),
            group,
        }
    }
}

impl ActionToolbar for ActionToolbarImpl {
    fn place(&self) -> &str {
        &self.place
    }

    fn group_id(&self) -> &ActionId {
        &self.group
    }

    fn update_actions(&self, context: &dyn DataContext) {
        let _ = self
            .manager
            .toolbar_model(&self.place, &self.group, context, None);
    }

    fn items(&self, context: &dyn DataContext) -> Vec<ActionNode> {
        self.manager
            .group_menu(&self.place, &self.group, context, None)
    }
}

/// 弹出菜单实现：绑定 manager + place + group。
pub struct ActionPopupMenuImpl {
    manager: ActionManagerImpl,
    place: String,
    group: ActionId,
}

impl ActionPopupMenuImpl {
    pub fn new(manager: ActionManagerImpl, place: impl Into<String>, group: ActionId) -> Self {
        Self {
            manager,
            place: place.into(),
            group,
        }
    }
}

impl ActionPopupMenu for ActionPopupMenuImpl {
    fn place(&self) -> &str {
        &self.place
    }

    fn group_id(&self) -> &ActionId {
        &self.group
    }

    fn items(&self, context: &dyn DataContext) -> Vec<ActionNode> {
        self.manager
            .group_menu(&self.place, &self.group, context, None)
    }
}

impl ActionManager for ActionManagerImpl {
    fn action(&self, id: &ActionId) -> Option<Rc<dyn AnAction>> {
        self.inner
            .borrow()
            .actions
            .get(id)
            .map(|registration| registration.action.clone())
    }

    fn register_action(&self, id: ActionId, action: Rc<dyn AnAction>) -> Result<(), String> {
        self.add_action(id, ActionRegistration::new(action))
    }

    fn replace_action(
        &self,
        id: ActionId,
        action: Rc<dyn AnAction>,
    ) -> Result<Option<Rc<dyn AnAction>>, String> {
        let mut inner = self.inner.borrow_mut();
        let replaced = inner
            .actions
            .insert(id, ActionRegistration::new(action))
            .map(|registration| registration.action);
        inner.revision = inner.revision.saturating_add(1);
        Ok(replaced)
    }

    fn unregister_action(&self, id: &ActionId) -> bool {
        let mut inner = self.inner.borrow_mut();
        let removed = inner.actions.remove(id).is_some();
        if removed {
            inner.revision = inner.revision.saturating_add(1);
        }
        removed
    }

    fn action_ids(&self) -> Vec<ActionId> {
        let mut ids: Vec<ActionId> = self.inner.borrow().actions.keys().cloned().collect();
        ids.sort();
        ids
    }

    fn create_toolbar(&self, place: &str, group: &ActionId) -> Rc<dyn ActionToolbar> {
        Rc::new(ActionToolbarImpl::new(
            self.clone(),
            place.to_string(),
            group.clone(),
        ))
    }

    fn create_popup_menu(&self, place: &str, group: &ActionId) -> Rc<dyn ActionPopupMenu> {
        Rc::new(ActionPopupMenuImpl::new(
            self.clone(),
            place.to_string(),
            group.clone(),
        ))
    }
}

/// 动作提升器实现：按顺序执行已注册提升器。
#[derive(Clone, Default)]
pub struct ActionPromoterImpl {
    promoters: Vec<Rc<dyn ActionPromoter>>,
}

impl ActionPromoterImpl {
    pub fn new(promoters: impl IntoIterator<Item = Rc<dyn ActionPromoter>>) -> Self {
        Self {
            promoters: promoters.into_iter().collect(),
        }
    }

    pub fn add(&mut self, promoter: Rc<dyn ActionPromoter>) -> &mut Self {
        self.promoters.push(promoter);
        self
    }
}

impl ActionPromoter for ActionPromoterImpl {
    fn promote(
        &self,
        place: &str,
        context: &dyn DataContext,
        actions: Vec<ActionId>,
    ) -> Vec<ActionId> {
        let mut current = actions;
        for promoter in &self.promoters {
            current = promoter.promote(place, context, current);
        }
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::ui::action::ActionPlaces;
    use keyide_platform::ui::data::{APPLICATION, DataSink, SELECTION};
    use std::cell::Cell;

    struct TestAction {
        text: String,
        enabled_in: Vec<&'static str>,
        performed: Rc<Cell<u32>>,
    }

    impl AnAction for TestAction {
        fn template_presentation(&self) -> Presentation {
            Presentation::default()
                .with_text(self.text.clone())
                .with_icon("probe.svg")
                .with_toggle(CommandToggle::Checkbox)
        }

        fn update(&self, event: &mut AnActionEvent<'_>) {
            let enabled = self.enabled_in.contains(&event.place());
            event.presentation_mut().set_enabled(enabled);
            event.presentation_mut().set_checked(enabled);
        }

        fn action_performed(&self, _event: &mut AnActionEvent<'_>) {
            self.performed.set(self.performed.get() + 1);
        }

        fn action_update_thread(&self) -> keyide_platform::ui::action::ActionUpdateThread {
            keyide_platform::ui::action::ActionUpdateThread::Ui
        }
    }

    fn context() -> crate::context::UiContext {
        let mut sink = DataSink::new();
        sink.put(SELECTION, "text".to_string());
        crate::context::UiContext::from_snapshot(sink.into_snapshot(), 1)
    }

    fn manager_with_action() -> (ActionManagerImpl, Rc<Cell<u32>>) {
        let manager = ActionManagerImpl::new();
        let performed = Rc::new(Cell::new(0));
        manager
            .add_action(
                ActionId::new("Demo.Run"),
                ActionRegistration::new(Rc::new(TestAction {
                    text: "运行".into(),
                    enabled_in: vec![ActionPlaces::MAIN_MENU],
                    performed: Rc::clone(&performed),
                }))
                .with_places([ActionPlaces::MAIN_MENU, ActionPlaces::ACTION_SEARCH])
                .with_toggle(CommandToggle::Checkbox),
            )
            .expect("登记动作");
        (manager, performed)
    }

    #[test]
    fn presentation_is_consistent_across_carriers_and_respects_places() {
        let (manager, performed) = manager_with_action();
        let context = context();
        let menu = manager.presentation(
            &ActionId::new("Demo.Run"),
            ActionPlaces::MAIN_MENU,
            &context,
            None,
        );
        let search = manager.presentation(
            &ActionId::new("Demo.Run"),
            ActionPlaces::ACTION_SEARCH,
            &context,
            None,
        );
        assert_eq!(menu.text.as_deref(), Some("运行"));
        assert_eq!(menu.icon.as_deref(), Some("probe.svg"));
        assert!(menu.visible && menu.enabled && menu.checked);
        assert_eq!(menu.toggle, CommandToggle::Checkbox);
        assert_eq!(search.text, menu.text);
        assert_eq!(search.icon, menu.icon);
        assert!(search.visible);
        assert!(!search.enabled, "不同载体位可有不同 enabled 状态");
        assert!(
            !manager
                .presentation(
                    &ActionId::new("Demo.Run"),
                    ActionPlaces::MAIN_TOOLBAR,
                    &context,
                    None
                )
                .visible
        );
        assert!(manager.perform(
            &ActionId::new("Demo.Run"),
            ActionPlaces::MAIN_MENU,
            &context,
            None
        ));
        assert_eq!(performed.get(), 1);
        assert!(!manager.perform(
            &ActionId::new("Missing"),
            ActionPlaces::MAIN_MENU,
            &context,
            None
        ));
    }

    #[test]
    fn group_menu_builds_inline_popup_separators_and_unattached_actions() {
        let (manager, _) = manager_with_action();
        manager
            .add_action(
                ActionId::new("Demo.Hidden"),
                ActionRegistration::new(Rc::new(TestAction {
                    text: "隐藏".into(),
                    enabled_in: vec![ActionPlaces::MAIN_MENU],
                    performed: Rc::new(Cell::new(0)),
                }))
                .with_place(ActionPlaces::MAIN_MENU),
            )
            .unwrap();
        manager
            .add_group(
                ActionGroupContribution::new("Root", "根")
                    .add_separator()
                    .add_action("Demo.Run")
                    .add_group(
                        ActionGroupContribution::new("Inline", "")
                            .with_popup(false)
                            .add_action("Demo.Hidden"),
                    )
                    .add_group(ActionGroupContribution::new("NestedEmpty", "嵌套空"))
                    .add_separator(),
            )
            .unwrap();
        manager
            .add_group(ActionGroupContribution::new("Empty", "空").with_popup(true))
            .unwrap();
        manager
            .add_group(ActionGroupContribution::new("Leaf", "叶").add_action("Demo.Missing"))
            .unwrap();

        let context = context();
        let nodes = manager.menu_for_place(ActionPlaces::MAIN_MENU, &context, None);
        manager
            .add_action(
                ActionId::new("Demo.SearchOnly"),
                ActionRegistration::new(Rc::new(TestAction {
                    text: "仅搜索".into(),
                    enabled_in: vec![ActionPlaces::ACTION_SEARCH],
                    performed: Rc::new(Cell::new(0)),
                }))
                .with_place(ActionPlaces::ACTION_SEARCH),
            )
            .unwrap();
        assert_eq!(
            nodes.len(),
            2,
            "空顶层槽保留；嵌套空组与无可见子项的组不进入树"
        );
        let root = nodes
            .iter()
            .find_map(|node| match node {
                ActionNode::Submenu {
                    id,
                    presentation,
                    children,
                } if id == &ActionId::new("Root") => Some((presentation, children)),
                _ => None,
            })
            .expect("Root 子菜单");
        assert_eq!(root.0.text.as_deref(), Some("根"));
        assert!(
            matches!(root.1.first(), Some(ActionNode::Action { id, .. }) if id == &ActionId::new("Demo.Run"))
        );
        assert_eq!(
            root.1
                .iter()
                .filter(|node| matches!(node, ActionNode::Separator))
                .count(),
            0,
            "首尾/连续分隔线应被整理掉"
        );
        assert!(
            nodes
                .iter()
                .any(|node| matches!(node, ActionNode::Submenu { id, children, .. } if id == &ActionId::new("Empty") && children.is_empty())),
            "MainMenu 顶层空槽照画不消失"
        );

        let search_nodes = manager.menu_for_place(ActionPlaces::ACTION_SEARCH, &context, None);
        assert!(
            search_nodes
                .iter()
                .any(|node| matches!(node, ActionNode::Action { id, .. } if id == &ActionId::new("Demo.SearchOnly"))),
            "ActionSearch 应包含未挂组的可搜索动作"
        );
        assert!(
            search_nodes
                .iter()
                .any(|node| matches!(node, ActionNode::Submenu { id, .. } if id == &ActionId::new("Root"))),
            "已挂组动作仍在组树中呈现"
        );
    }

    #[test]
    fn add_to_group_anchor_and_relative_ordering() {
        let (manager, _) = manager_with_action();
        manager
            .add_action(
                ActionId::new("Demo.Second"),
                ActionRegistration::new(Rc::new(TestAction {
                    text: "第二".into(),
                    enabled_in: vec![ActionPlaces::MAIN_MENU],
                    performed: Rc::new(Cell::new(0)),
                }))
                .with_place(ActionPlaces::MAIN_MENU),
            )
            .unwrap();
        manager
            .add_group(ActionGroupContribution::new("Menu", "菜单").add_action("Demo.Run"))
            .unwrap();
        manager.add_placement(
            ActionMember::Action(ActionId::new("Demo.Second")),
            AddToGroup::new("Menu")
                .with_anchor(ActionAnchor::After)
                .with_relative_to("Demo.Run"),
        );
        let context = context();
        let nodes = manager.menu_for_place(ActionPlaces::MAIN_MENU, &context, None);
        let ActionNode::Submenu { children, .. } = &nodes[0] else {
            panic!("子菜单");
        };
        let ids: Vec<&str> = children
            .iter()
            .filter_map(|node| node.id().map(ActionId::as_str))
            .collect();
        assert_eq!(ids, vec!["Demo.Run", "Demo.Second"]);
    }

    #[test]
    fn toolbar_and_popup_menu_traits_share_group_model() {
        let (manager, _) = manager_with_action();
        manager
            .add_action(
                ActionId::new("Bar.Run"),
                ActionRegistration::new(Rc::new(TestAction {
                    text: "栏动作".into(),
                    enabled_in: vec![ActionPlaces::MAIN_TOOLBAR, ActionPlaces::EDITOR_POPUP],
                    performed: Rc::new(Cell::new(0)),
                }))
                .with_places([ActionPlaces::MAIN_TOOLBAR, ActionPlaces::EDITOR_POPUP]),
            )
            .unwrap();
        manager
            .add_group(ActionGroupContribution::new("Bar", "栏").add_action("Bar.Run"))
            .unwrap();
        let context = context();
        let toolbar = manager.create_toolbar(ActionPlaces::MAIN_TOOLBAR, &ActionId::new("Bar"));
        toolbar.update_actions(&context);
        let items = toolbar.items(&context);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id(), Some(&ActionId::new("Bar.Run")));
        let popup = manager.create_popup_menu(ActionPlaces::EDITOR_POPUP, &ActionId::new("Bar"));
        assert_eq!(popup.place(), ActionPlaces::EDITOR_POPUP);
        assert_eq!(popup.items(&context).len(), 1);
    }

    struct PromoteFirst;
    impl ActionPromoter for PromoteFirst {
        fn promote(
            &self,
            _place: &str,
            _context: &dyn DataContext,
            mut actions: Vec<ActionId>,
        ) -> Vec<ActionId> {
            if let Some(index) = actions.iter().position(|id| id.as_str() == "B") {
                let item = actions.remove(index);
                actions.insert(0, item);
            }
            actions
        }
    }

    #[test]
    fn promoters_can_reorder_actions() {
        let manager = ActionManagerImpl::new();
        manager.add_promoter(Rc::new(PromoteFirst));
        let context = context();
        let ordered = manager.promote_actions(
            ActionPlaces::EDITOR_POPUP,
            &context,
            vec![ActionId::new("A"), ActionId::new("B")],
        );
        assert_eq!(ordered, vec![ActionId::new("B"), ActionId::new("A")]);
    }

    #[test]
    fn declared_contributions_and_legacy_commands_are_ingested() {
        let app = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-actions-ingest-{}", std::process::id())),
        );
        keyide_platform::ui::action::declare_extensions(&app).expect("声明动作 EP");
        keyide_platform::commands::declare_extensions(&app).expect("声明命令 EP");
        let plugin = keyide_platform::plugin::PluginId("plugin");
        app.extensions()
            .register(
                &ACTION_EP,
                plugin,
                0,
                ActionContribution::new("Plugin.Declared", "声明动作")
                    .with_place(ActionPlaces::MAIN_MENU)
                    .with_icon("declared.svg"),
            )
            .unwrap();
        app.extensions()
            .register(
                &ACTION_GROUP_EP,
                plugin,
                0,
                ActionGroupContribution::new("Plugin.Group", "插件组")
                    .add_action("Plugin.Declared"),
            )
            .unwrap();
        let calls = Rc::new(Cell::new(0));
        let calls_for_handler = Rc::clone(&calls);
        app.extensions()
            .register(
                &COMMAND_EP,
                plugin,
                0,
                keyide_platform::commands::CommandContribution::new(
                    "Plugin.Command",
                    "插件命令",
                    &[CommandPlace::MainMenu],
                    move |ctx| {
                        assert!(
                            ctx.application()
                                .config_dir()
                                .to_string_lossy()
                                .contains("keyide-ui-actions-ingest")
                        );
                        assert!(ctx.project().is_some());
                        assert_eq!(
                            ctx.data(keyide_platform::commands::DATA_SELECTED_PATH)
                                .as_deref(),
                            Some("a.rs")
                        );
                        calls_for_handler.set(calls_for_handler.get() + 1);
                    },
                )
                .with_icon("cmd.svg")
                .with_checkbox(),
            )
            .unwrap();

        let manager = ActionManagerImpl::new();
        let failures = manager.ingest_application(&app);
        assert!(failures.is_empty(), "{failures:?}");
        assert!(manager.contains(&ActionId::new("Plugin.Declared")));
        assert!(manager.contains(&ActionId::new("Plugin.Command")));

        let project = app.open_project("demo");
        let mut sink = DataSink::new();
        sink.put(APPLICATION, app.clone());
        sink.put(PROJECT, project.clone());
        sink.put(
            keyide_platform::ui::data::SELECTED_PATH,
            std::path::PathBuf::from("a.rs"),
        );
        let context = crate::context::UiContext::from_snapshot(sink.into_snapshot(), 1);
        let declared = manager.presentation(
            &ActionId::new("Plugin.Declared"),
            ActionPlaces::MAIN_MENU,
            &context,
            None,
        );
        assert!(declared.visible && declared.enabled);
        assert_eq!(declared.icon.as_deref(), Some("declared.svg"));

        let command = manager.presentation(
            &ActionId::new("Plugin.Command"),
            ActionPlaces::MAIN_MENU,
            &context,
            None,
        );
        assert!(command.visible && command.enabled);
        assert_eq!(command.toggle, CommandToggle::Checkbox);
        assert!(manager.perform(
            &ActionId::new("Plugin.Command"),
            ActionPlaces::MAIN_MENU,
            &context,
            None
        ));
        assert_eq!(calls.get(), 1);
        let _ = std::fs::remove_dir_all(app.config_dir());
    }
}
