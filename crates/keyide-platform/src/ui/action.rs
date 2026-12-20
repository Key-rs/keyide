//! UI 动作系统（UIF-1）：`AnAction` / `ActionGroup` / `Presentation` / `AnActionEvent` /
//! `ActionManager` / `ActionToolbar` / `ActionPopupMenu` / `ActionPlaces` / `ActionPromoter` /
//! `ActionUpdateThread` 与声明式贡献 DTO。
//!
//! 本模块只含中性契约，不出现 gpui-kit/gpui 类型；实现见 `keyide-ui::actions`。
//! 语义对齐 IntelliJ：
//! - 模板 `Presentation` 与每个 place 的副本分离，`update` 改副本；
//! - `action_performed` 执行动作；`action_update_thread` 默认 `Background`；
//! - `ActionGroup` 是带子项的 `AnAction`；组树由 `ActionGroupContribution`/`ActionRef` 声明；
//! - 声明式动作/组通过 `ContributionPipeline` 的 Action sink 注册到 `ACTION_EP`/`ACTION_GROUP_EP`，
//!   旧 `COMMAND_EP` 继续兼容。

use std::any::Any;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use crate::application::{Application, Project};
use crate::commands::{CommandPlace, CommandToggle};
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

use super::data::{
    APPLICATION, DataContext, DataContextExt, DataKey, DataSnapshot, PROJECT, UiDataProvider,
};

/// 动作 id（全局唯一，字符串与旧 `CommandContribution.id`/键位表一致）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActionId(String);

impl ActionId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for ActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for ActionId {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for ActionId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl AsRef<str> for ActionId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// 动作状态更新线程：默认/优先后台，仅依赖 UI 状态的动作用 `Ui`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActionUpdateThread {
    #[default]
    Background,
    Ui,
}

/// 动作更新线程能力（可独立于 `AnAction` 查询）。
pub trait ActionUpdateThreadAware {
    fn action_update_thread(&self) -> ActionUpdateThread;
}

impl ActionUpdateThreadAware for dyn AnAction {
    fn action_update_thread(&self) -> ActionUpdateThread {
        AnAction::action_update_thread(self)
    }
}

/// 动作快捷键集合（显示/绑定语义；实际键位表由 `KeymapService`/`KEYMAP_EP` 管）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShortcutSet {
    pub keystrokes: Vec<String>,
}

impl ShortcutSet {
    pub fn new(keystrokes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            keystrokes: keystrokes.into_iter().map(Into::into).collect(),
        }
    }

    pub fn single(keystrokes: impl Into<String>) -> Self {
        Self {
            keystrokes: vec![keystrokes.into()],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.keystrokes.is_empty()
    }

    pub fn push(&mut self, keystroke: impl Into<String>) {
        self.keystrokes.push(keystroke.into());
    }

    /// 归一化每个键串（`Ctrl+Shift+K` → `ctrl-shift-k`）；非法键串原样保留以便诊断。
    pub fn normalized_keystrokes(&self) -> Vec<String> {
        self.keystrokes
            .iter()
            .map(|keystroke| {
                crate::keymap::normalize_keystrokes(keystroke)
                    .unwrap_or_else(|_| keystroke.trim().to_lowercase())
            })
            .collect()
    }

    /// 两个快捷键集合是否共享至少一个归一化键串。
    pub fn conflicts_with(&self, other: &ShortcutSet) -> Vec<String> {
        let mine = self.normalized_keystrokes();
        let theirs = other.normalized_keystrokes();
        mine.into_iter()
            .filter(|keystroke| theirs.contains(keystroke))
            .collect()
    }
}

/// 动作呈现（模板与每个 place 的副本同型）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub text: Option<String>,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub enabled: bool,
    pub visible: bool,
    pub checked: bool,
    pub toggle: CommandToggle,
    pub popup: bool,
    pub shortcut: Option<ShortcutSet>,
}

impl Default for Presentation {
    fn default() -> Self {
        Self {
            text: None,
            description: None,
            icon: None,
            enabled: true,
            visible: true,
            checked: false,
            toggle: CommandToggle::None,
            popup: false,
            shortcut: None,
        }
    }
}

impl Presentation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn with_checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn with_toggle(mut self, toggle: CommandToggle) -> Self {
        self.toggle = toggle;
        self
    }

    pub fn with_popup(mut self, popup: bool) -> Self {
        self.popup = popup;
        self
    }

    pub fn with_shortcut(mut self, shortcut: ShortcutSet) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = Some(text.into());
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    pub fn set_checked(&mut self, checked: bool) {
        self.checked = checked;
    }

    pub fn text_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.text.as_deref().unwrap_or(fallback)
    }
}

/// 后台可执行更新函数（只读 `Send` 安全快照；见 `keyide-ui::actions::ActionUpdateSession`）。
pub type BackgroundUpdateFn = Arc<dyn Fn(&dyn DataContext) -> Presentation + Send + Sync>;

/// 动作更新/执行事件：绑定 place、只读上下文、可修改的 Presentation 副本与宿主句柄。
pub struct AnActionEvent<'a> {
    place: &'a str,
    presentation: Presentation,
    data_context: &'a dyn DataContext,
    native_host: Option<&'a dyn Any>,
    native_host_mut: Option<&'a mut dyn Any>,
}

impl<'a> AnActionEvent<'a> {
    pub fn new(
        place: &'a str,
        data_context: &'a dyn DataContext,
        presentation: Presentation,
    ) -> Self {
        Self {
            place,
            presentation,
            data_context,
            native_host: None,
            native_host_mut: None,
        }
    }

    pub fn with_native_host(mut self, host: &'a dyn Any) -> Self {
        self.native_host = Some(host);
        self
    }

    pub fn with_native_host_mut(mut self, host: &'a mut dyn Any) -> Self {
        self.native_host_mut = Some(host);
        self
    }

    pub fn place(&self) -> &'a str {
        self.place
    }

    pub fn presentation(&self) -> &Presentation {
        &self.presentation
    }

    pub fn presentation_mut(&mut self) -> &mut Presentation {
        &mut self.presentation
    }

    pub fn into_presentation(self) -> Presentation {
        self.presentation
    }

    pub fn data_context(&self) -> &'a dyn DataContext {
        self.data_context
    }

    pub fn data<T: 'static>(&self, key: DataKey<T>) -> Option<&T> {
        self.data_context.data(key)
    }

    pub fn value<T: Clone + 'static>(&self, key: DataKey<T>) -> Option<T> {
        self.data_context.value(key)
    }

    pub fn project(&self) -> Option<&Project> {
        self.data(PROJECT)
    }

    pub fn application(&self) -> Option<&Application> {
        self.data(APPLICATION)
    }

    /// 只读宿主句柄（例如产品 UI 的只读上下文）。
    pub fn native_host<T: 'static>(&self) -> Option<&T> {
        self.native_host
            .and_then(|host| host.downcast_ref::<T>())
            .or_else(|| {
                self.native_host_mut
                    .as_deref()
                    .and_then(|host| host.downcast_ref::<T>())
            })
    }

    /// 可写宿主句柄（仅 `action_performed` 等执行阶段可用）。
    pub fn native_host_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.native_host_mut.as_deref_mut()?.downcast_mut::<T>()
    }

    /// 可写宿主句柄的类型擦除形式（供旧 `CommandContext::native_app_mut` 透传）。
    pub fn native_host_any_mut(&mut self) -> Option<&mut dyn Any> {
        self.native_host_mut.as_deref_mut()
    }
}

/// 动作契约（对象安全；实现可来自可信编译期插件/产品包）。
pub trait AnAction {
    /// 模板呈现（不含 place 约束；每次 `update` 前复制一份）。
    fn template_presentation(&self) -> Presentation {
        Presentation::default()
    }

    /// 按当前 place/上下文更新呈现副本。
    fn update(&self, _event: &mut AnActionEvent<'_>) {}

    /// 执行动作。
    fn action_performed(&self, _event: &mut AnActionEvent<'_>) {}

    /// 默认后台更新；仅依赖 UI 状态的动作覆盖为 `Ui`。
    fn action_update_thread(&self) -> ActionUpdateThread {
        ActionUpdateThread::Background
    }

    /// 是否可在索引/导入等未就绪状态下运行。
    fn is_dumb_aware(&self) -> bool {
        false
    }

    /// 可选的 `Send` 安全后台更新函数；后台更新会话优先用它。
    fn background_update(&self) -> Option<BackgroundUpdateFn> {
        None
    }
}

/// 动作引用：按 id 引用动作/组，或分隔线。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionRef {
    Action(ActionId),
    Group(ActionId),
    Separator,
}

/// 动作组契约：带子项的动作（`getChildren` / `isPopup` / `canBePerformed`）。
pub trait ActionGroup: AnAction {
    fn children(&self, _event: &AnActionEvent<'_>) -> Vec<ActionRef> {
        Vec::new()
    }

    fn is_popup(&self) -> bool {
        true
    }

    fn can_be_performed(&self) -> bool {
        false
    }
}

/// 动态组子项提供器（对应 `ActionGroup` 按上下文动态 `getChildren`）。
pub type DynamicChildrenFn = Rc<dyn Fn(&AnActionEvent<'_>) -> Vec<ActionRef>>;

/// 默认动作组实现（可动态增删/注入子项）。
pub struct DefaultActionGroup {
    presentation: Presentation,
    popup: bool,
    children: std::cell::RefCell<Vec<ActionRef>>,
    dynamic_children: std::cell::RefCell<Vec<DynamicChildrenFn>>,
}

impl DefaultActionGroup {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            presentation: Presentation::default().with_text(title),
            popup: true,
            children: std::cell::RefCell::new(Vec::new()),
            dynamic_children: std::cell::RefCell::new(Vec::new()),
        }
    }

    pub fn with_popup(mut self, popup: bool) -> Self {
        self.popup = popup;
        self.presentation.popup = popup;
        self
    }

    pub fn add(&self, member: ActionRef) -> &Self {
        self.children.borrow_mut().push(member);
        self
    }

    pub fn add_action(&self, id: impl Into<ActionId>) -> &Self {
        self.add(ActionRef::Action(id.into()))
    }

    pub fn add_group(&self, id: impl Into<ActionId>) -> &Self {
        self.add(ActionRef::Group(id.into()))
    }

    pub fn add_separator(&self) -> &Self {
        self.add(ActionRef::Separator)
    }

    /// 追加动态子项来源（每次 `children(event)` 现算）。
    pub fn add_dynamic(&self, provider: DynamicChildrenFn) -> &Self {
        self.dynamic_children.borrow_mut().push(provider);
        self
    }

    pub fn remove(&self, target: &ActionRef) -> bool {
        let mut children = self.children.borrow_mut();
        let Some(index) = children.iter().position(|member| member == target) else {
            return false;
        };
        children.remove(index);
        true
    }

    pub fn len(&self) -> usize {
        self.children.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.children.borrow().is_empty()
    }
}

impl AnAction for DefaultActionGroup {
    fn template_presentation(&self) -> Presentation {
        self.presentation.clone()
    }
}

impl ActionGroup for DefaultActionGroup {
    fn children(&self, event: &AnActionEvent<'_>) -> Vec<ActionRef> {
        let mut out = self.children.borrow().clone();
        for provider in self.dynamic_children.borrow().iter() {
            out.extend(provider(event));
        }
        out
    }

    fn is_popup(&self) -> bool {
        self.popup
    }
}

/// 包装动作：覆盖模板 Presentation / 更新线程，其余委托给被包装动作。
pub struct AnActionWrapper {
    action: Rc<dyn AnAction>,
    template: Option<Presentation>,
    update_thread: Option<ActionUpdateThread>,
}

impl AnActionWrapper {
    pub fn new(action: Rc<dyn AnAction>) -> Self {
        Self {
            action,
            template: None,
            update_thread: None,
        }
    }

    pub fn with_template_presentation(mut self, presentation: Presentation) -> Self {
        self.template = Some(presentation);
        self
    }

    pub fn with_update_thread(mut self, update_thread: ActionUpdateThread) -> Self {
        self.update_thread = Some(update_thread);
        self
    }
}

impl AnAction for AnActionWrapper {
    fn template_presentation(&self) -> Presentation {
        self.template
            .clone()
            .unwrap_or_else(|| self.action.template_presentation())
    }

    fn update(&self, event: &mut AnActionEvent<'_>) {
        self.action.update(event);
    }

    fn action_performed(&self, event: &mut AnActionEvent<'_>) {
        self.action.action_performed(event);
    }

    fn action_update_thread(&self) -> ActionUpdateThread {
        self.update_thread
            .unwrap_or_else(|| self.action.action_update_thread())
    }

    fn is_dumb_aware(&self) -> bool {
        self.action.is_dumb_aware()
    }

    fn background_update(&self) -> Option<BackgroundUpdateFn> {
        self.action.background_update()
    }
}

/// 动作提升器：对弹出/工具栏动作排序/提升（EP `keyide.actionPromoter`）。
pub trait ActionPromoter {
    fn promote(
        &self,
        place: &str,
        context: &dyn DataContext,
        actions: Vec<ActionId>,
    ) -> Vec<ActionId>;
}

/// 动作树节点（中性模型；载体实现投影为菜单/工具栏）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionNode {
    Separator,
    Action {
        id: ActionId,
        presentation: Presentation,
    },
    Submenu {
        id: ActionId,
        presentation: Presentation,
        children: Vec<ActionNode>,
    },
}

impl ActionNode {
    pub fn id(&self) -> Option<&ActionId> {
        match self {
            Self::Separator => None,
            Self::Action { id, .. } | Self::Submenu { id, .. } => Some(id),
        }
    }

    pub fn presentation(&self) -> Option<&Presentation> {
        match self {
            Self::Separator => None,
            Self::Action { presentation, .. } | Self::Submenu { presentation, .. } => {
                Some(presentation)
            }
        }
    }
}

/// 工具栏契约（中性；组件渲染由 `keyide-ui` 载体负责）。
pub trait ActionToolbar {
    fn place(&self) -> &str;
    fn group_id(&self) -> &ActionId;
    fn update_actions(&self, context: &dyn DataContext);
    fn items(&self, context: &dyn DataContext) -> Vec<ActionNode>;
}

/// 弹出菜单契约（中性）。
pub trait ActionPopupMenu {
    fn place(&self) -> &str;
    fn group_id(&self) -> &ActionId;
    fn items(&self, context: &dyn DataContext) -> Vec<ActionNode>;
}

/// 动作管理器契约：注册/替换/查找动作；按 group + place 创建工具栏/弹出菜单。
pub trait ActionManager {
    fn action(&self, id: &ActionId) -> Option<Rc<dyn AnAction>>;
    fn register_action(&self, id: ActionId, action: Rc<dyn AnAction>) -> Result<(), String>;
    fn replace_action(
        &self,
        id: ActionId,
        action: Rc<dyn AnAction>,
    ) -> Result<Option<Rc<dyn AnAction>>, String>;
    fn unregister_action(&self, id: &ActionId) -> bool;
    fn action_ids(&self) -> Vec<ActionId>;
    fn create_toolbar(&self, place: &str, group: &ActionId) -> Rc<dyn ActionToolbar>;
    fn create_popup_menu(&self, place: &str, group: &ActionId) -> Rc<dyn ActionPopupMenu>;
}

/// 动作位置常量（与旧 `CommandPlace` 一一对应）。
pub struct ActionPlaces;

impl ActionPlaces {
    pub const MAIN_MENU: &'static str = "MainMenu";
    pub const MAIN_TOOLBAR: &'static str = "MainToolbar";
    pub const ACTION_SEARCH: &'static str = "ActionSearch";
    pub const EDITOR_POPUP: &'static str = "EditorPopup";
    pub const TOOLWINDOW_POPUP: &'static str = "ToolwindowPopup";
}

impl CommandPlace {
    pub fn action_place(self) -> &'static str {
        match self {
            Self::MainMenu => ActionPlaces::MAIN_MENU,
            Self::MainToolbar => ActionPlaces::MAIN_TOOLBAR,
            Self::ActionSearch => ActionPlaces::ACTION_SEARCH,
            Self::EditorPopup => ActionPlaces::EDITOR_POPUP,
            Self::ToolwindowPopup => ActionPlaces::TOOLWINDOW_POPUP,
        }
    }

    pub fn from_action_place(place: &str) -> Option<Self> {
        match place {
            ActionPlaces::MAIN_MENU => Some(Self::MainMenu),
            ActionPlaces::MAIN_TOOLBAR => Some(Self::MainToolbar),
            ActionPlaces::ACTION_SEARCH => Some(Self::ActionSearch),
            ActionPlaces::EDITOR_POPUP => Some(Self::EditorPopup),
            ActionPlaces::TOOLWINDOW_POPUP => Some(Self::ToolwindowPopup),
            _ => None,
        }
    }

    pub fn from_legacy_place(place: Option<CommandPlace>) -> &'static str {
        place.map_or(ActionPlaces::MAIN_MENU, CommandPlace::action_place)
    }
}

/// `add-to-group` 锚点。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActionAnchor {
    First,
    #[default]
    Last,
    Before,
    After,
}

/// 把动作/组挂到目标组的声明（`<add-to-group>`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddToGroup {
    pub group: ActionId,
    pub anchor: ActionAnchor,
    pub relative_to: Option<ActionId>,
}

impl AddToGroup {
    pub fn new(group: impl Into<ActionId>) -> Self {
        Self {
            group: group.into(),
            anchor: ActionAnchor::Last,
            relative_to: None,
        }
    }

    pub fn with_anchor(mut self, anchor: ActionAnchor) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn before(relative_to: impl Into<ActionId>) -> Self {
        Self {
            group: ActionId::new(""),
            anchor: ActionAnchor::Before,
            relative_to: Some(relative_to.into()),
        }
    }

    pub fn after(relative_to: impl Into<ActionId>) -> Self {
        Self {
            group: ActionId::new(""),
            anchor: ActionAnchor::After,
            relative_to: Some(relative_to.into()),
        }
    }

    pub fn with_group(mut self, group: impl Into<ActionId>) -> Self {
        self.group = group.into();
        self
    }

    pub fn with_relative_to(mut self, relative_to: impl Into<ActionId>) -> Self {
        self.relative_to = Some(relative_to.into());
        self
    }
}

/// 兼容别名：动作/组挂载声明。
pub type ActionPlacement = AddToGroup;

/// 动作声明 DTO（`plugin.xml <action>` 等价）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionContribution {
    pub id: ActionId,
    pub text: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub places: Vec<String>,
    pub toggle: CommandToggle,
    pub update_thread: ActionUpdateThread,
    pub dumb_aware: bool,
    pub searchable: bool,
    pub stub: bool,
    pub hidden: bool,
    pub override_existing: bool,
    pub add_to_groups: Vec<AddToGroup>,
}

impl ActionContribution {
    pub fn new(id: impl Into<ActionId>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            description: None,
            icon: None,
            places: Vec::new(),
            toggle: CommandToggle::None,
            update_thread: ActionUpdateThread::Background,
            dumb_aware: false,
            searchable: true,
            stub: false,
            hidden: false,
            override_existing: false,
            add_to_groups: Vec::new(),
        }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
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

    pub fn with_update_thread(mut self, thread: ActionUpdateThread) -> Self {
        self.update_thread = thread;
        self
    }

    pub fn with_dumb_aware(mut self, dumb_aware: bool) -> Self {
        self.dumb_aware = dumb_aware;
        self
    }

    pub fn with_searchable(mut self, searchable: bool) -> Self {
        self.searchable = searchable;
        self
    }

    pub fn as_stub(mut self) -> Self {
        self.stub = true;
        self
    }

    /// 隐藏已有动作（不注册自身；`ingest` 时记入隐藏集合）。
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// 覆盖同 id 已有动作（允许跨插件替换实现与呈现）。
    pub fn override_existing(mut self) -> Self {
        self.override_existing = true;
        self
    }

    pub fn add_to_group(mut self, placement: AddToGroup) -> Self {
        self.add_to_groups.push(placement);
        self
    }
}

/// 组成员（动作引用 / 组引用 / 内联子组 / 分隔线）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionMember {
    Action(ActionId),
    GroupRef(ActionId),
    Group(Box<ActionGroupContribution>),
    Separator,
}

/// 动作组声明 DTO（`plugin.xml <group>` 等价）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionGroupContribution {
    pub id: ActionId,
    pub text: String,
    pub popup: bool,
    pub places: Vec<String>,
    pub children: Vec<ActionMember>,
    pub hidden: bool,
    pub dynamic: bool,
    pub add_to_groups: Vec<AddToGroup>,
}

impl ActionGroupContribution {
    pub fn new(id: impl Into<ActionId>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            popup: true,
            places: Vec::new(),
            children: Vec::new(),
            hidden: false,
            dynamic: false,
            add_to_groups: Vec::new(),
        }
    }

    /// 隐藏已有动作组。
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// 动态组标记：子项可由运行时追加/替换（`set_dynamic_members`）。
    pub fn dynamic(mut self) -> Self {
        self.dynamic = true;
        self
    }

    pub fn with_popup(mut self, popup: bool) -> Self {
        self.popup = popup;
        self
    }

    pub fn with_place(mut self, place: impl Into<String>) -> Self {
        self.places.push(place.into());
        self
    }

    pub fn with_children(mut self, children: impl IntoIterator<Item = ActionMember>) -> Self {
        self.children = children.into_iter().collect();
        self
    }

    pub fn add_action(mut self, id: impl Into<ActionId>) -> Self {
        self.children.push(ActionMember::Action(id.into()));
        self
    }

    pub fn add_group_ref(mut self, id: impl Into<ActionId>) -> Self {
        self.children.push(ActionMember::GroupRef(id.into()));
        self
    }

    pub fn add_group(mut self, group: ActionGroupContribution) -> Self {
        self.children.push(ActionMember::Group(Box::new(group)));
        self
    }

    pub fn add_separator(mut self) -> Self {
        self.children.push(ActionMember::Separator);
        self
    }

    pub fn add_to_group(mut self, placement: AddToGroup) -> Self {
        self.add_to_groups.push(placement);
        self
    }
}

/// 动作贡献扩展点（应用级）。
pub const ACTION_EP: ExtensionPoint<ActionContribution> =
    ExtensionPoint::new("keyide.action", ExtensionArea::Application);
/// 动作组贡献扩展点（应用级）。
pub const ACTION_GROUP_EP: ExtensionPoint<ActionGroupContribution> =
    ExtensionPoint::new("keyide.actionGroup", ExtensionArea::Application);
/// 动作提升器扩展点（应用级）。
pub const ACTION_PROMOTER_EP: ExtensionPoint<Rc<dyn ActionPromoter>> =
    ExtensionPoint::new("keyide.actionPromoter", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&ACTION_EP)?;
    application.extensions().declare(&ACTION_GROUP_EP)?;
    application.extensions().declare(&ACTION_PROMOTER_EP)
}

pub fn contribute_action(host: &mut PluginHost<'_>, contribution: ActionContribution) {
    host.register_extension(&ACTION_EP, 0, contribution);
}

pub fn contribute_group(host: &mut PluginHost<'_>, contribution: ActionGroupContribution) {
    host.register_extension(&ACTION_GROUP_EP, 0, contribution);
}

pub fn contribute_promoter(host: &mut PluginHost<'_>, promoter: Rc<dyn ActionPromoter>) {
    host.register_extension(&ACTION_PROMOTER_EP, 0, promoter);
}

const ACTION_CONTRIBUTION_ORDER: i32 = 100;

struct ActionSink;

impl ContributionSink for ActionSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::Action
    }

    fn validate(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let existing_actions = application.extensions().items(&ACTION_EP);
        let existing_groups = application.extensions().items(&ACTION_GROUP_EP);
        let mut ids = std::collections::BTreeSet::new();
        for action in &batch.actions {
            if action.id.as_str().trim().is_empty() {
                return Err("动作 id 不能为空".to_string());
            }
            if action.text.trim().is_empty() {
                return Err(format!("动作 {} 的文本不能为空", action.id));
            }
            if !ids.insert(action.id.as_str().to_string()) {
                return Err(format!("动作/组 id 重复: {}", action.id));
            }
            if !action.override_existing
                && existing_actions
                    .iter()
                    .any(|entry| entry.value.id == action.id && entry.plugin != owner.plugin)
            {
                return Err(format!("动作 id 已存在: {}", action.id));
            }
        }
        for group in &batch.action_groups {
            if group.id.as_str().trim().is_empty() {
                return Err("动作组 id 不能为空".to_string());
            }
            if group.hidden {
                continue;
            }
            if !ids.insert(group.id.as_str().to_string()) {
                return Err(format!("动作/组 id 重复: {}", group.id));
            }
            if existing_groups
                .iter()
                .any(|entry| entry.value.id == group.id && entry.plugin != owner.plugin)
            {
                return Err(format!("动作组 id 已存在: {}", group.id));
            }
        }
        Ok(())
    }

    fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        for action in &batch.actions {
            application
                .extensions()
                .register(
                    &ACTION_EP,
                    owner.plugin,
                    ACTION_CONTRIBUTION_ORDER,
                    action.clone(),
                )
                .map_err(|error| error.to_string())?;
        }
        for group in &batch.action_groups {
            application
                .extensions()
                .register(
                    &ACTION_GROUP_EP,
                    owner.plugin,
                    ACTION_CONTRIBUTION_ORDER,
                    group.clone(),
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize {
        application
            .extensions()
            .remove_plugin_from(&ACTION_EP, owner.plugin)
            + application
                .extensions()
                .remove_plugin_from(&ACTION_GROUP_EP, owner.plugin)
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(Rc::new(ActionSink));
}

/// 以空上下文构造只读数据快照（测试/默认实现用）。
pub fn empty_context() -> DataSnapshot {
    DataSnapshot::empty()
}

/// 轻量 `UiDataProvider` 的单条数据写入闭包。
type DataProviderEntry = Box<dyn Fn(&mut super::data::DataSink)>;

/// 轻量 `UiDataProvider`：把固定数据填入 sink（测试/组合辅助）。
pub struct StaticDataProvider {
    entries: Vec<DataProviderEntry>,
}

impl StaticDataProvider {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn with<T: Clone + 'static>(mut self, key: DataKey<T>, value: T) -> Self {
        self.entries
            .push(Box::new(move |sink| sink.put(key, value.clone())));
        self
    }
}

impl Default for StaticDataProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl UiDataProvider for StaticDataProvider {
    fn ui_data_snapshot(&self, sink: &mut super::data::DataSink) {
        for entry in &self.entries {
            entry(sink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contribution::ContributionBatch;
    use crate::plugin::{Plugin, PluginDescriptor, PluginId};
    use crate::ui::data::SELECTION;
    use std::cell::Cell;

    struct ProbeAction {
        text: String,
        thread: ActionUpdateThread,
        updates: Rc<Cell<u32>>,
    }

    impl AnAction for ProbeAction {
        fn template_presentation(&self) -> Presentation {
            Presentation::default()
                .with_text(self.text.clone())
                .with_toggle(CommandToggle::Checkbox)
        }

        fn update(&self, event: &mut AnActionEvent<'_>) {
            self.updates.set(self.updates.get() + 1);
            let enabled = event.place() == ActionPlaces::MAIN_MENU;
            event.presentation_mut().set_checked(true);
            event.presentation_mut().set_enabled(enabled);
        }

        fn action_performed(&self, _event: &mut AnActionEvent<'_>) {}

        fn action_update_thread(&self) -> ActionUpdateThread {
            self.thread
        }
    }

    #[test]
    fn presentation_builder_and_text_fallback() {
        let p = Presentation::default()
            .with_text("运行")
            .with_icon("run.svg")
            .with_toggle(CommandToggle::Radio)
            .with_checked(true);
        assert!(p.enabled && p.visible);
        assert_eq!(p.text_or("fallback"), "运行");
        assert_eq!(Presentation::new().text_or("fallback"), "fallback");
    }

    #[test]
    fn action_event_reads_typed_data_and_updates_presentation_copy() {
        let mut provider = StaticDataProvider::new();
        provider = provider.with(SELECTION, "hello".to_string());
        let mut sink = crate::ui::data::DataSink::new();
        sink.ui_data_snapshot(&provider);
        let snapshot = sink.snapshot();
        let updates = Rc::new(Cell::new(0));
        let action = ProbeAction {
            text: "探测".into(),
            thread: ActionUpdateThread::Background,
            updates: Rc::clone(&updates),
        };
        let template = action.template_presentation();
        let mut event = AnActionEvent::new(ActionPlaces::MAIN_MENU, &snapshot, template.clone());
        assert_eq!(event.data(SELECTION).map(String::as_str), Some("hello"));
        action.update(&mut event);
        let presentation = event.into_presentation();
        assert_eq!(updates.get(), 1);
        assert!(presentation.checked);
        assert!(presentation.enabled);
        assert!(!template.checked, "模板不被 update 修改");
        assert_eq!(
            AnAction::action_update_thread(&action),
            ActionUpdateThread::Background
        );
        let dynamic: &dyn AnAction = &action;
        assert_eq!(
            ActionUpdateThreadAware::action_update_thread(dynamic),
            ActionUpdateThread::Background
        );
    }

    #[test]
    fn default_action_group_collects_children_and_is_popup() {
        let group = DefaultActionGroup::new("文件");
        group.add_action("Open");
        group.add_separator();
        group.add_group("Recent");
        assert_eq!(group.len(), 3);
        let snapshot = DataSnapshot::empty();
        let event = AnActionEvent::new(
            ActionPlaces::MAIN_MENU,
            &snapshot,
            group.template_presentation(),
        );
        assert_eq!(
            ActionGroup::children(&group, &event),
            vec![
                ActionRef::Action(ActionId::new("Open")),
                ActionRef::Separator,
                ActionRef::Group(ActionId::new("Recent")),
            ]
        );
        assert!(ActionGroup::is_popup(&group));
        assert!(!ActionGroup::can_be_performed(&group));
    }

    #[test]
    fn wrapper_overrides_template_and_update_thread() {
        let inner: Rc<dyn AnAction> = Rc::new(ProbeAction {
            text: "inner".into(),
            thread: ActionUpdateThread::Background,
            updates: Rc::new(Cell::new(0)),
        });
        let wrapper = AnActionWrapper::new(inner)
            .with_template_presentation(Presentation::default().with_text("outer"))
            .with_update_thread(ActionUpdateThread::Ui);
        assert_eq!(
            wrapper.template_presentation().text.as_deref(),
            Some("outer")
        );
        assert_eq!(
            AnAction::action_update_thread(&wrapper),
            ActionUpdateThread::Ui
        );
    }

    #[test]
    fn command_place_round_trips_action_places() {
        for place in [
            CommandPlace::MainMenu,
            CommandPlace::MainToolbar,
            CommandPlace::ActionSearch,
            CommandPlace::EditorPopup,
            CommandPlace::ToolwindowPopup,
        ] {
            assert_eq!(
                CommandPlace::from_action_place(place.action_place()),
                Some(place)
            );
        }
        assert_eq!(CommandPlace::from_action_place("Unknown"), None);
    }

    struct ActionPlugin;
    impl Plugin for ActionPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("action-plugin", "Action Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_action(
                host,
                ActionContribution::new("Plugin.Run", "运行插件")
                    .with_command_places(&[CommandPlace::MainMenu, CommandPlace::ActionSearch])
                    .with_icon("run.svg")
                    .with_toggle(CommandToggle::Checkbox),
            );
            contribute_group(
                host,
                ActionGroupContribution::new("Plugin.Menu", "插件")
                    .add_action("Plugin.Run")
                    .add_separator(),
            );
        }
    }

    #[test]
    fn action_contributions_apply_through_pipeline_and_withdraw_by_owner() {
        let base = std::env::temp_dir().join(format!(
            "keyide-platform-ui-action-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let app = Application::new(base);
        declare_extensions(&app).expect("声明动作 EP");
        let plugin = ActionPlugin;
        let report = app.load_plugins(&[&plugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(app.extensions().items(&ACTION_EP).len(), 1);
        assert_eq!(app.extensions().items(&ACTION_GROUP_EP).len(), 1);
        assert_eq!(app.extensions().items(&ACTION_PROMOTER_EP).len(), 0);

        // 通过统一贡献流水线注册（同 owner 可覆盖/撤回），走 Action sink。
        let pipeline = crate::contribution::ContributionPipeline::new();
        install_contribution_sink(&pipeline);
        let owner = ContributionOwner::new(PluginId("pipeline-action"), "Pipeline Action");
        let batch = ContributionBatch {
            actions: vec![ActionContribution::new("Pipeline.Action", "流水线动作")],
            action_groups: vec![
                ActionGroupContribution::new("Pipeline.Group", "流水线组")
                    .add_action("Pipeline.Action"),
            ],
            ..ContributionBatch::default()
        };
        let receipt = pipeline.apply(&app, &owner, &batch).expect("应用动作贡献");
        assert!(receipt.contains(ContributionKind::Action));
        assert!(app.extensions().items(&ACTION_EP).iter().any(|entry| {
            entry.value.id == ActionId::new("Pipeline.Action")
                && entry.plugin == PluginId("pipeline-action")
        }));
        assert_eq!(
            app.extensions()
                .items(&ACTION_GROUP_EP)
                .iter()
                .filter(|entry| entry.plugin == PluginId("pipeline-action"))
                .count(),
            1
        );
        let removed = app
            .extensions()
            .remove_plugin_from(&ACTION_EP, PluginId("pipeline-action"))
            + app
                .extensions()
                .remove_plugin_from(&ACTION_GROUP_EP, PluginId("pipeline-action"));
        assert_eq!(removed, 2);
        assert!(
            app.extensions()
                .items(&ACTION_EP)
                .iter()
                .all(|entry| entry.plugin != PluginId("pipeline-action"))
        );
    }

    #[test]
    fn action_sink_rejects_duplicate_ids_and_empty_text() {
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-platform-ui-action-validation-{}",
            std::process::id()
        )));
        declare_extensions(&app).expect("声明动作 EP");
        let pipeline = crate::contribution::ContributionPipeline::new();
        install_contribution_sink(&pipeline);
        let owner = ContributionOwner::new(PluginId("bad"), "Bad");
        let duplicate = ContributionBatch {
            actions: vec![
                ActionContribution::new("Same", "一"),
                ActionContribution::new("Same", "二"),
            ],
            ..ContributionBatch::default()
        };
        let error = pipeline
            .apply(&app, &owner, &duplicate)
            .expect_err("重复 id 应拒绝");
        assert_eq!(error.kind, Some(ContributionKind::Action));
        let empty_text = ContributionBatch {
            actions: vec![ActionContribution::new("Empty", "   ")],
            ..ContributionBatch::default()
        };
        assert!(pipeline.apply(&app, &owner, &empty_text).is_err());
        assert!(app.extensions().items(&ACTION_EP).is_empty());
    }

    #[test]
    fn shortcut_sets_normalize_and_detect_conflicts_and_dynamic_groups_expand_per_event() {
        let a = ShortcutSet::new(["Ctrl+Shift+K", "Alt+F1"]);
        let b = ShortcutSet::new(["ctrl-shift-k", "Ctrl+1"]);
        assert_eq!(
            a.normalized_keystrokes(),
            vec!["ctrl-shift-k".to_string(), "alt-f1".to_string()]
        );
        assert_eq!(a.conflicts_with(&b), vec!["ctrl-shift-k".to_string()]);
        assert!(a.conflicts_with(&ShortcutSet::single("Ctrl+9")).is_empty());
        let mut c = ShortcutSet::default();
        assert!(c.is_empty());
        c.push("Ctrl+L");
        assert_eq!(c.keystrokes, vec!["Ctrl+L".to_string()]);

        let group = DefaultActionGroup::new("动态");
        group.add_action("Static.A");
        let dynamic: DynamicChildrenFn = Rc::new(|event| {
            if event.place() == ActionPlaces::MAIN_MENU {
                vec![ActionRef::Action(ActionId::new("Dyn.Menu"))]
            } else {
                vec![ActionRef::Action(ActionId::new("Dyn.Other"))]
            }
        });
        group.add_dynamic(dynamic);
        let snapshot = DataSnapshot::empty();
        let menu_event = AnActionEvent::new(
            ActionPlaces::MAIN_MENU,
            &snapshot,
            group.template_presentation(),
        );
        let menu_children = ActionGroup::children(&group, &menu_event);
        assert_eq!(menu_children.len(), 2);
        assert_eq!(
            menu_children[1],
            ActionRef::Action(ActionId::new("Dyn.Menu"))
        );
        let popup_event = AnActionEvent::new(
            ActionPlaces::EDITOR_POPUP,
            &snapshot,
            group.template_presentation(),
        );
        assert_eq!(
            ActionGroup::children(&group, &popup_event),
            vec![
                ActionRef::Action(ActionId::new("Static.A")),
                ActionRef::Action(ActionId::new("Dyn.Other")),
            ]
        );
        assert!(group.remove(&ActionRef::Action(ActionId::new("Static.A"))));
        assert!(!group.remove(&ActionRef::Action(ActionId::new("Static.A"))));
        assert_eq!(ActionGroup::children(&group, &menu_event).len(), 1);

        let hidden = ActionContribution::new("Old", "旧").hidden();
        assert!(hidden.hidden && !hidden.override_existing);
        let overridden = ActionContribution::new("Old", "新").override_existing();
        assert!(overridden.override_existing);
        let group = ActionGroupContribution::new("G", "组").hidden().dynamic();
        assert!(group.hidden && group.dynamic);
    }

    #[test]
    fn action_sink_allows_override_existing_and_hidden_without_duplicate_failure() {
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-platform-ui-action-override-{}",
            std::process::id()
        )));
        declare_extensions(&app).expect("声明动作 EP");
        let pipeline = crate::contribution::ContributionPipeline::new();
        install_contribution_sink(&pipeline);
        let owner_a = ContributionOwner::new(PluginId("base"), "Base");
        let owner_b = ContributionOwner::new(PluginId("ext"), "Ext");
        pipeline
            .apply(
                &app,
                &owner_a,
                &ContributionBatch {
                    actions: vec![ActionContribution::new("Shared.Action", "基础")],
                    ..ContributionBatch::default()
                },
            )
            .expect("基础动作");
        // 未声明 override 的同 id 冲突仍拒绝
        let clash = pipeline.apply(
            &app,
            &owner_b,
            &ContributionBatch {
                actions: vec![ActionContribution::new("Shared.Action", "冲突")],
                ..ContributionBatch::default()
            },
        );
        assert!(clash.is_err());
        // 声明 override_existing 与 hidden 允许通过
        let accepted = pipeline.apply(
            &app,
            &owner_b,
            &ContributionBatch {
                actions: vec![
                    ActionContribution::new("Shared.Action", "覆盖").override_existing(),
                    ActionContribution::new("Shared.Hidden", "隐藏").hidden(),
                ],
                action_groups: vec![
                    ActionGroupContribution::new("Shared.Group", "隐藏组").hidden(),
                ],
                ..ContributionBatch::default()
            },
        );
        assert!(accepted.is_ok(), "{accepted:?}");
        let ids: Vec<String> = app
            .extensions()
            .items(&ACTION_EP)
            .iter()
            .map(|entry| entry.value.id.as_str().to_string())
            .collect();
        assert!(ids.contains(&"Shared.Action".to_string()));
        assert!(ids.contains(&"Shared.Hidden".to_string()));
    }
}
