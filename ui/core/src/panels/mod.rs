//! 通用面板框架（UIF-6）：通用面板描述符/注册表与状态模型（空态/加载/内容/错误、
//! 过滤、选择、工具栏动作、折叠），供通用工具窗内容迁移到 `keyide-ui` 时复用。
//!
//! 产品专属面板（构建/提交/目标/差异等）与具体像素渲染继续由产品包提供。

pub mod console;
pub mod console_service;
pub mod debug;
pub mod debug_service;
pub mod editor;
pub mod editor_services;
pub mod factories;
pub mod notifications;
pub mod placeholder;
pub mod problems;
pub mod search;
pub mod structure;
pub mod targets_service;
pub mod terminal;
pub mod tree;

pub use console::ConsolePanel;
pub use debug::DebugPanel;
pub use factories::{
    PanelFactoryTable, console_factory, debug_factory, default_general_panel_factory,
    general_factory_table, general_panel_factory, general_panel_factory_builder,
    notifications_factory, problems_factory, project_tree_factory, structure_factory,
    terminal_factory,
};
pub use notifications::NotificationsPanel;
pub use placeholder::{PlaceholderPanel, placeholder_factory};
pub use problems::ProblemsPanel;
pub use structure::StructurePanel;
pub use terminal::TerminalPanel;
pub use tree::ProjectTreePanel;

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use gpui_kit::component::dock::BasePanelView;
use gpui_kit::{App, BorrowAppContext as _, Context, Entity, Global, Subscription, Window};
use keyide_platform::Application;
use keyide_platform::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use keyide_platform::plugin::PluginHost;

/// 一块面板的身份（UIF-7 阶段 3h 起由通用 UI 框架提供，供产品/插件面板共用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelName(pub &'static str);

/// 面板自己必须随身带着的静态事实。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelFacts {
    pub name: PanelName,
    pub title: &'static str,
    pub hint: &'static str,
    pub closable: bool,
}

/// 造一块面板的带外观句柄。
pub type PanelFactory = Arc<dyn Fn(&mut Window, &mut App) -> Arc<dyn BasePanelView>>;
/// 按静态事实构造面板工厂的插件 UI 注册回调。
pub type PanelFactoryBuilder = fn(PanelFacts) -> PanelFactory;

struct PluginPanelFactories(RefCell<HashMap<String, PanelFactoryBuilder>>);

impl Global for PluginPanelFactories {}

/// 注册插件提供的面板工厂（产品组合根在启动时调用；按面板名优先于产品默认表）。
pub fn register_panel_factory(cx: &mut App, key: impl Into<String>, builder: PanelFactoryBuilder) {
    if cx.try_global::<PluginPanelFactories>().is_none() {
        cx.set_global(PluginPanelFactories(RefCell::new(HashMap::new())));
    }
    cx.update_global::<PluginPanelFactories, _>(|registry, _| {
        registry.0.borrow_mut().insert(key.into(), builder);
    });
}

/// 按面板名取插件注册的面板工厂。
pub fn plugin_panel_factory(cx: &App, key: &str, facts: PanelFacts) -> Option<PanelFactory> {
    cx.try_global::<PluginPanelFactories>()
        .and_then(|registry| {
            registry
                .0
                .borrow()
                .get(key)
                .copied()
                .map(|builder| builder(facts))
        })
}

/// 插件/产品贡献面板工厂的统一扩展点（声明顺序即注册顺序，按面板名解析）。
pub const PANEL_FACTORY_EP: ExtensionPoint<PanelFactoryContribution> =
    ExtensionPoint::new("keyide.ui.panelFactory", ExtensionArea::Application);

/// 一条面板工厂扩展贡献：面板 key + 工厂构造器。
#[derive(Clone)]
pub struct PanelFactoryContribution {
    key: String,
    builder: PanelFactoryBuilder,
}

impl PanelFactoryContribution {
    pub fn new(key: impl Into<String>, builder: PanelFactoryBuilder) -> Self {
        Self {
            key: key.into(),
            builder,
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn builder(&self) -> PanelFactoryBuilder {
        self.builder
    }

    pub fn build(&self, facts: PanelFacts) -> PanelFactory {
        (self.builder)(facts)
    }
}

/// 声明面板工厂扩展点（核心启动装配时调用）。
pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&PANEL_FACTORY_EP)
}

/// 插件宿主贡献面板工厂的入口（经统一扩展点登记，随插件作用域撤回）。
pub fn contribute_panel_factory(
    host: &mut PluginHost<'_>,
    order: i32,
    key: impl Into<String>,
    builder: PanelFactoryBuilder,
) {
    host.register_extension(
        &PANEL_FACTORY_EP,
        order,
        PanelFactoryContribution::new(key, builder),
    );
}

/// 把当前应用的 `PANEL_FACTORY_EP` 贡献投影进 GPUI 插件面板工厂表。
pub fn install_panel_factory_contributions(cx: &mut App, application: &Application) {
    for entry in application.extensions().items(&PANEL_FACTORY_EP) {
        register_panel_factory(cx, entry.value.key().to_string(), entry.value.builder());
    }
}

type PanelVisibilityFn = std::rc::Rc<dyn Fn(&App, PanelName) -> bool>;

struct PanelVisibilityProvider(Option<PanelVisibilityFn>);

impl Global for PanelVisibilityProvider {}

/// 安装面板可见性查询回调（产品宿主注入；未安装时默认可见）。
pub fn install_panel_visibility_provider(
    cx: &mut App,
    provider: impl Fn(&App, PanelName) -> bool + 'static,
) {
    cx.set_global(PanelVisibilityProvider(Some(std::rc::Rc::new(provider))));
}

/// 查询面板在宿主当前布局下是否可见。
pub fn is_panel_visible(cx: &App, name: PanelName) -> bool {
    cx.try_global::<PanelVisibilityProvider>()
        .and_then(|provider| provider.0.as_ref().map(|f| f(cx, name)))
        .unwrap_or(true)
}

struct PanelServices(RefCell<HashMap<TypeId, Box<dyn Any>>>);

impl Global for PanelServices {}

type NamedServiceMap = HashMap<(&'static str, TypeId), Box<dyn Any>>;

struct NamedPanelServices(RefCell<NamedServiceMap>);

impl Global for NamedPanelServices {}

/// 打开文件回调（产品注入）。
pub type OpenFileCallback = std::rc::Rc<dyn Fn(&std::path::Path, &mut Window, &mut App)>;
/// 信息通知回调（产品注入）。
pub type NotifyInfoCallback = std::rc::Rc<dyn Fn(&mut Window, &mut App, &str, String)>;
/// 确认对话框回调（产品注入）。
pub type ConfirmCallback =
    std::rc::Rc<dyn Fn(&mut App, &str, &str, &str, &str, bool, Box<dyn FnOnce(&mut App)>)>;

/// 面板宿主回调（产品注入：打开文件、通知、确认框等跨层能力，供插件/通用面板调用）。
pub struct PanelHostCallbacks {
    pub open_file: OpenFileCallback,
    pub notify_info: NotifyInfoCallback,
    pub confirm: ConfirmCallback,
}

struct PanelHostState(Option<std::rc::Rc<PanelHostCallbacks>>);

impl Global for PanelHostState {}

pub fn install_panel_host(cx: &mut App, callbacks: PanelHostCallbacks) {
    cx.set_global(PanelHostState(Some(std::rc::Rc::new(callbacks))));
}

pub fn panel_host(cx: &App) -> Option<std::rc::Rc<PanelHostCallbacks>> {
    cx.try_global::<PanelHostState>()
        .and_then(|state| state.0.clone())
}

/// 注册当前窗口/会话的面板运行时服务（按类型取用；产品会话切换时覆盖）。
pub fn register_panel_service<T: Clone + 'static>(cx: &mut App, value: T) {
    if cx.try_global::<PanelServices>().is_none() {
        cx.set_global(PanelServices(RefCell::new(HashMap::new())));
    }
    cx.update_global::<PanelServices, _>(|services, _| {
        services
            .0
            .borrow_mut()
            .insert(TypeId::of::<T>(), Box::new(value));
    });
}

/// 按类型读取当前面板运行时服务。
pub fn panel_service<T: Clone + 'static>(cx: &App) -> Option<T> {
    cx.try_global::<PanelServices>().and_then(|services| {
        services
            .0
            .borrow()
            .get(&TypeId::of::<T>())
            .and_then(|any| any.downcast_ref::<T>().cloned())
    })
}

/// 注册按面板名区分的运行时服务（同类型可服务多块面板，如 build/run 控制台）。
pub fn register_named_panel_service<T: Clone + 'static>(
    cx: &mut App,
    name: &'static str,
    value: T,
) {
    if cx.try_global::<NamedPanelServices>().is_none() {
        cx.set_global(NamedPanelServices(RefCell::new(HashMap::new())));
    }
    cx.update_global::<NamedPanelServices, _>(|services, _| {
        services
            .0
            .borrow_mut()
            .insert((name, TypeId::of::<T>()), Box::new(value));
    });
}

/// 按面板名与类型读取运行时服务。
pub fn named_panel_service<T: Clone + 'static>(cx: &App, name: &'static str) -> Option<T> {
    cx.try_global::<NamedPanelServices>().and_then(|services| {
        services
            .0
            .borrow()
            .get(&(name, TypeId::of::<T>()))
            .and_then(|any| any.downcast_ref::<T>().cloned())
    })
}

/// 通用面板数据变更信号：宿主持有底层订阅并在数据变化时 `notify`，插件面板 `observe` 后重绘。
pub struct PanelDataSignal {
    revision: u64,
    subscriptions: Vec<Subscription>,
}

impl Default for PanelDataSignal {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelDataSignal {
    pub fn new() -> Self {
        Self {
            revision: 0,
            subscriptions: Vec::new(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 宿主持有底层实体观察订阅，保持信号与运行时同步。
    pub fn hold(&mut self, subscription: Subscription) {
        self.subscriptions.push(subscription);
    }

    pub fn notify(&mut self, cx: &mut Context<Self>) {
        self.revision = self.revision.wrapping_add(1);
        cx.notify();
    }
}

/// 目标面板单行（宿主投影给目标面板插件的中性视图数据）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetRowView {
    pub label: String,
    pub detail: Option<String>,
    pub target: Option<String>,
}

/// 目标面板数据快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TargetsPanelSnapshot {
    pub notice: Option<String>,
    pub rows: Vec<TargetRowView>,
    pub can_run_tests: bool,
    pub test_cases: Option<TargetTestCasesSnapshot>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TargetTestCasesSnapshot {
    pub cases: Arc<[keyide_platform::external_system::ExternalTestCase]>,
    pub selected: Option<usize>,
    pub message: Option<String>,
    pub busy: bool,
    pub available: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum TargetTestAction {
    Discover,
    Select(usize),
    Launch(keyide_platform::external_system::TestCaseLaunch),
    Cancel,
}

/// 目标面板快照提供回调（宿主注入）。
pub type TargetsSnapshotFn = Arc<dyn Fn(&App) -> TargetsPanelSnapshot>;
/// 目标选择回调（宿主注入）。
pub type SelectTargetFn = Arc<dyn Fn(&mut App, Option<&str>)>;

type RunTargetTestsFn = Arc<dyn Fn(&mut Window, &mut App)>;
type TargetTestActionFn = Arc<dyn Fn(TargetTestAction, &mut Window, &mut App)>;

/// 目标面板宿主服务：宿主提供数据快照、目标选择、测试动作及变更信号。
#[derive(Clone)]
pub struct TargetsPanelService {
    snapshot: TargetsSnapshotFn,
    select_target: SelectTargetFn,
    run_tests: RunTargetTestsFn,
    test_case_action: TargetTestActionFn,
    signal: Entity<PanelDataSignal>,
}

impl TargetsPanelService {
    pub fn new(
        snapshot: impl Fn(&App) -> TargetsPanelSnapshot + 'static,
        select_target: impl Fn(&mut App, Option<&str>) + 'static,
        run_tests: impl Fn(&mut Window, &mut App) + 'static,
        test_case_action: impl Fn(TargetTestAction, &mut Window, &mut App) + 'static,
        signal: Entity<PanelDataSignal>,
    ) -> Self {
        Self {
            snapshot: Arc::new(snapshot),
            select_target: Arc::new(select_target),
            run_tests: Arc::new(run_tests),
            test_case_action: Arc::new(test_case_action),
            signal,
        }
    }

    pub fn snapshot(&self, cx: &App) -> TargetsPanelSnapshot {
        (self.snapshot)(cx)
    }

    pub fn select_target(&self, cx: &mut App, target: Option<&str>) {
        (self.select_target)(cx, target);
    }

    pub fn run_tests(&self, window: &mut Window, cx: &mut App) {
        (self.run_tests)(window, cx);
    }

    pub fn test_case_action(&self, action: TargetTestAction, window: &mut Window, cx: &mut App) {
        (self.test_case_action)(action, window, cx);
    }

    pub fn signal(&self) -> Entity<PanelDataSignal> {
        self.signal.clone()
    }
}

/// 通用面板类别（不绑定具体产品名称）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PanelKind {
    Run,
    Debug,
    Terminal,
    Problems,
    Structure,
    Notifications,
    ProjectTree,
    Build,
    Search,
}

impl PanelKind {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Debug => "debug",
            Self::Terminal => "terminal",
            Self::Problems => "problems",
            Self::Structure => "structure",
            Self::Notifications => "notifications",
            Self::ProjectTree => "project",
            Self::Build => "build",
            Self::Search => "search",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Run => "运行",
            Self::Debug => "调试",
            Self::Terminal => "终端",
            Self::Problems => "问题",
            Self::Structure => "结构",
            Self::Notifications => "通知",
            Self::ProjectTree => "项目",
            Self::Build => "构建",
            Self::Search => "搜索",
        }
    }
}

/// 通用面板声明（工具窗内容/工厂 key 的中性描述）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneralPanelDescriptor {
    pub id: String,
    pub title: String,
    pub kind: PanelKind,
    pub factory_key: String,
    pub closable: bool,
    pub weight: i32,
    pub default_visible: bool,
}

impl GeneralPanelDescriptor {
    pub fn new(id: impl Into<String>, title: impl Into<String>, kind: PanelKind) -> Self {
        let id = id.into();
        let factory_key = id.clone();
        Self {
            id,
            title: title.into(),
            kind,
            factory_key,
            closable: true,
            weight: 0,
            default_visible: true,
        }
    }

    pub fn with_factory_key(mut self, key: impl Into<String>) -> Self {
        self.factory_key = key.into();
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    pub fn with_weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }

    pub fn hidden_by_default(mut self) -> Self {
        self.default_visible = false;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.title.trim().is_empty() {
            return Err("GeneralPanelDescriptor id/title 不能为空".to_string());
        }
        if self.factory_key.trim().is_empty() {
            return Err(format!(
                "GeneralPanelDescriptor {} 的 factory_key 不能为空",
                self.id
            ));
        }
        Ok(())
    }
}

/// 内置通用面板声明（对应通用工具窗内容集合）。
pub fn builtin_general_panels() -> Vec<GeneralPanelDescriptor> {
    vec![
        GeneralPanelDescriptor::new("run", "运行", PanelKind::Run).with_weight(10),
        GeneralPanelDescriptor::new("debug", "调试", PanelKind::Debug).with_weight(20),
        GeneralPanelDescriptor::new("terminal", "终端", PanelKind::Terminal).with_weight(30),
        GeneralPanelDescriptor::new("problems", "问题", PanelKind::Problems).with_weight(40),
        GeneralPanelDescriptor::new("structure", "结构", PanelKind::Structure).with_weight(50),
        GeneralPanelDescriptor::new("notifications", "通知", PanelKind::Notifications)
            .with_weight(60),
        GeneralPanelDescriptor::new("project", "项目", PanelKind::ProjectTree).with_weight(70),
        GeneralPanelDescriptor::new("build", "构建", PanelKind::Build).with_weight(75),
        GeneralPanelDescriptor::new("search", "搜索", PanelKind::Search).with_weight(80),
    ]
}

/// 通用面板注册表（按 id 注册/注销，按 weight 排序）。
#[derive(Clone, Debug, Default)]
pub struct GeneralPanelRegistry {
    descriptors: BTreeMap<String, GeneralPanelDescriptor>,
}

impl GeneralPanelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn builtin() -> Self {
        let mut registry = Self::new();
        for descriptor in builtin_general_panels() {
            let _ = registry.register(descriptor);
        }
        registry
    }

    /// 注册面板；校验失败或重复 id 返回错误。
    pub fn register(&mut self, descriptor: GeneralPanelDescriptor) -> Result<(), String> {
        descriptor.validate()?;
        if self.descriptors.contains_key(&descriptor.id) {
            return Err(format!("通用面板 {} 已注册", descriptor.id));
        }
        self.descriptors.insert(descriptor.id.clone(), descriptor);
        Ok(())
    }

    pub fn unregister(&mut self, id: &str) -> bool {
        self.descriptors.remove(id).is_some()
    }

    pub fn get(&self, id: &str) -> Option<&GeneralPanelDescriptor> {
        self.descriptors.get(id)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.descriptors.contains_key(id)
    }

    /// 全部面板描述符（weight 升序、id 次序）。
    pub fn descriptors(&self) -> Vec<&GeneralPanelDescriptor> {
        let mut entries: Vec<_> = self.descriptors.values().collect();
        entries.sort_by(|a, b| a.weight.cmp(&b.weight).then_with(|| a.id.cmp(&b.id)));
        entries
    }

    pub fn for_kind(&self, kind: PanelKind) -> Option<&GeneralPanelDescriptor> {
        self.descriptors
            .values()
            .find(|descriptor| descriptor.kind == kind)
    }

    pub fn len(&self) -> usize {
        self.descriptors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
    }
}

/// 面板内容状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PanelState {
    #[default]
    Empty,
    Loading,
    Ready,
    Error(String),
}

impl PanelState {
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    pub fn error_message(&self) -> Option<&str> {
        match self {
            Self::Error(message) => Some(message),
            _ => None,
        }
    }
}

/// 面板工具栏动作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelToolbarAction {
    pub id: String,
    pub label: String,
    pub enabled: bool,
}

impl PanelToolbarAction {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            enabled: true,
        }
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

/// 通用面板列表项（运行会话/问题/结构/搜索命中/通知条目等）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelListItem {
    pub id: String,
    pub label: String,
    pub detail: Option<String>,
    pub badge: Option<String>,
    pub selected: bool,
}

impl PanelListItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            badge: None,
            selected: false,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn with_badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    pub fn selected(mut self) -> Self {
        self.selected = true;
        self
    }
}

/// 通用面板状态模型（过滤/选择/动作/折叠/内容状态）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneralPanelModel {
    descriptor: GeneralPanelDescriptor,
    state: PanelState,
    filter: String,
    items: Vec<PanelListItem>,
    selected_id: Option<String>,
    actions: Vec<PanelToolbarAction>,
    collapsed: bool,
}

impl GeneralPanelModel {
    pub fn new(descriptor: GeneralPanelDescriptor) -> Self {
        Self {
            descriptor,
            state: PanelState::Empty,
            filter: String::new(),
            items: Vec::new(),
            selected_id: None,
            actions: Vec::new(),
            collapsed: false,
        }
    }

    pub fn descriptor(&self) -> &GeneralPanelDescriptor {
        &self.descriptor
    }

    pub fn state(&self) -> &PanelState {
        &self.state
    }

    pub fn set_state(&mut self, state: PanelState) {
        self.state = state;
    }

    pub fn set_filter(&mut self, filter: impl Into<String>) {
        self.filter = filter.into();
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn set_items(&mut self, items: impl IntoIterator<Item = PanelListItem>) {
        self.items = items.into_iter().collect();
        if self
            .selected_id
            .as_ref()
            .is_some_and(|selected| !self.items.iter().any(|item| &item.id == selected))
        {
            self.selected_id = None;
        }
        if self.selected_id.is_none() {
            self.selected_id = self
                .items
                .iter()
                .find(|item| item.selected)
                .map(|item| item.id.clone());
        }
    }

    pub fn items(&self) -> &[PanelListItem] {
        &self.items
    }

    /// 按过滤词（大小写不敏感匹配 label/detail/badge）筛选后的项。
    pub fn visible_items(&self) -> Vec<&PanelListItem> {
        let tokens: Vec<String> = self
            .filter
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if tokens.is_empty() {
            return self.items.iter().collect();
        }
        self.items
            .iter()
            .filter(|item| {
                let haystack = format!(
                    "{} {} {}",
                    item.label,
                    item.detail.as_deref().unwrap_or(""),
                    item.badge.as_deref().unwrap_or("")
                )
                .to_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .collect()
    }

    pub fn select(&mut self, id: &str) -> bool {
        if self.items.iter().any(|item| item.id == id) {
            self.selected_id = Some(id.to_string());
            true
        } else {
            false
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected_id = None;
    }

    pub fn selected_id(&self) -> Option<&str> {
        self.selected_id.as_deref()
    }

    pub fn selected_item(&self) -> Option<&PanelListItem> {
        let selected = self.selected_id.as_deref()?;
        self.items.iter().find(|item| item.id == selected)
    }

    pub fn set_actions(&mut self, actions: impl IntoIterator<Item = PanelToolbarAction>) {
        self.actions = actions.into_iter().collect();
    }

    pub fn actions(&self) -> &[PanelToolbarAction] {
        &self.actions
    }

    pub fn action(&self, id: &str) -> Option<&PanelToolbarAction> {
        self.actions.iter().find(|action| action.id == id)
    }

    pub fn set_action_enabled(&mut self, id: &str, enabled: bool) -> bool {
        let Some(action) = self.actions.iter_mut().find(|action| action.id == id) else {
            return false;
        };
        action.enabled = enabled;
        true
    }

    pub fn set_collapsed(&mut self, collapsed: bool) {
        self.collapsed = collapsed;
    }

    pub fn toggle_collapsed(&mut self) {
        self.collapsed = !self.collapsed;
    }

    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_general_panels_validate_and_registry_dedupes() {
        let builtin = builtin_general_panels();
        assert_eq!(builtin.len(), 9);
        for descriptor in &builtin {
            assert!(descriptor.validate().is_ok(), "{descriptor:?}");
        }
        let mut registry = GeneralPanelRegistry::builtin();
        assert_eq!(registry.len(), 9);
        assert!(registry.contains("run"));
        assert!(registry.contains("project"));
        assert!(registry.contains("build"));
        assert!(registry.contains("search"));
        assert_eq!(
            registry
                .descriptors()
                .iter()
                .map(|descriptor| descriptor.kind.as_key())
                .collect::<Vec<_>>(),
            [
                "run",
                "debug",
                "terminal",
                "problems",
                "structure",
                "notifications",
                "project",
                "build",
                "search"
            ]
        );
        assert_eq!(
            registry
                .for_kind(PanelKind::ProjectTree)
                .map(|descriptor| descriptor.factory_key.as_str()),
            Some("project")
        );
        let custom = GeneralPanelDescriptor::new("custom", "自定义", PanelKind::Run)
            .with_factory_key("custom.factory")
            .hidden_by_default()
            .closable(false)
            .with_weight(-1);
        assert!(custom.validate().is_ok());
        registry.register(custom).expect("注册");
        assert_eq!(registry.descriptors()[0].id, "custom");
        assert!(
            registry
                .register(GeneralPanelDescriptor::new("run", "重复", PanelKind::Run))
                .is_err()
        );
        assert!(
            registry
                .register(GeneralPanelDescriptor::new("", "空", PanelKind::Run))
                .is_err()
        );
        assert!(
            GeneralPanelDescriptor::new("x", "X", PanelKind::Run)
                .with_factory_key(" ")
                .validate()
                .is_err()
        );
        assert!(registry.unregister("custom"));
        assert!(!registry.unregister("custom"));
        assert_eq!(registry.len(), 9);
        assert!(GeneralPanelRegistry::new().is_empty());
    }

    #[test]
    fn panel_model_handles_states_filter_selection_actions_and_collapse() {
        let descriptor = GeneralPanelDescriptor::new("problems", "问题", PanelKind::Problems);
        let mut model = GeneralPanelModel::new(descriptor.clone());
        assert!(model.state().is_empty());
        model.set_state(PanelState::Loading);
        assert!(model.state().is_loading());
        model.set_state(PanelState::Error("加载失败".to_string()));
        assert_eq!(model.state().error_message(), Some("加载失败"));
        model.set_state(PanelState::Ready);

        model.set_items([
            PanelListItem::new("p1", "未使用变量")
                .with_detail("src/lib.rs:10")
                .with_badge("警告"),
            PanelListItem::new("p2", "类型不匹配")
                .with_detail("src/main.rs:3")
                .with_badge("错误")
                .selected(),
            PanelListItem::new("p3", "未使用导入").with_badge("警告"),
        ]);
        assert_eq!(model.selected_id(), Some("p2"));
        assert_eq!(
            model.selected_item().map(|item| item.id.as_str()),
            Some("p2")
        );
        assert_eq!(model.visible_items().len(), 3);
        model.set_filter("main.rs 错误");
        let visible = model.visible_items();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, "p2");
        model.set_filter("警告");
        assert_eq!(model.visible_items().len(), 2);
        model.set_filter("  ");
        assert_eq!(model.visible_items().len(), 3);

        assert!(model.select("p1"));
        assert!(!model.select("missing"));
        assert_eq!(model.selected_id(), Some("p1"));
        model.clear_selection();
        assert!(model.selected_id().is_none());
        model.set_items([PanelListItem::new("only", "唯一")]);
        assert!(model.selected_id().is_none());

        model.set_actions([
            PanelToolbarAction::new("rerun", "重新运行"),
            PanelToolbarAction::new("export", "导出").disabled(),
        ]);
        assert_eq!(model.actions().len(), 2);
        assert!(!model.action("export").expect("导出动作").enabled);
        assert!(model.action("missing").is_none());
        assert!(model.set_action_enabled("export", true));
        assert!(model.action("export").expect("导出动作").enabled);
        assert!(!model.set_action_enabled("missing", false));
        assert!(!model.is_collapsed());
        model.toggle_collapsed();
        assert!(model.is_collapsed());
        model.set_collapsed(false);
        assert!(!model.is_collapsed());
        assert_eq!(model.filter(), "  ");
        assert_eq!(model.descriptor(), &descriptor);
        assert_eq!(model.items().len(), 1);
    }
}
