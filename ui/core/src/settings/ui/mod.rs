//! 通用设置窗口壳（F-5）：单实例设置窗口、分类树/搜索/历史/侧栏/页脚与产品页面扩展点。
//!
//! 产品目录数据由 `SettingsCatalogProvider` 注入；产品专属设置页由 `SettingsPagesProvider`
//! 创建的状态机渲染（`SettingsPagesController`）。本模块不出现产品名/生态词与产品运行时引用。

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::TitleBar;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, EntityId, Global,
    KeyDownEvent, Pixels, Subscription, TaskExt as _, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use keyide_platform::application::{Application, Project};
use keyide_platform::settings::{SettingsChanged, SettingsService, SettingsSubscription};
use keyide_platform::ui::settings::ConfigurableGroupDescriptor;

use crate::design::Settings;
use crate::settings::SettingsCatalog;
use crate::settings::ui::tree::TreeNode;

pub mod actions;
pub mod chrome;
pub mod content;
pub mod controls;
pub mod drafts;
pub mod factory;
pub mod forms;
pub mod icons;
pub mod operations;
pub mod page_module;
pub mod render;
pub mod schema_form;
pub mod sidebar;
pub mod tree;

pub use page_module::{PageInitContext, SettingsPageModule};

/// 设置目录提供者（产品包实现：静态分类树 + 插件页合并）。
pub trait SettingsCatalogProvider: 'static {
    fn build_tree(&self, application: Option<&Application>) -> Vec<TreeNode>;
}

struct SettingsCatalogState(Option<Rc<dyn SettingsCatalogProvider>>);

impl Global for SettingsCatalogState {}

/// 安装设置目录提供者（产品安装时由组合根调用；覆盖已有实现）。
pub fn install_settings_catalog_provider(cx: &mut App, provider: Rc<dyn SettingsCatalogProvider>) {
    cx.set_global(SettingsCatalogState(Some(provider)));
}

/// 当前设置目录提供者；未安装返回 `None`。
pub fn settings_catalog_provider(cx: &App) -> Option<Rc<dyn SettingsCatalogProvider>> {
    cx.try_global::<SettingsCatalogState>()
        .and_then(|state| state.0.clone())
}

/// 当前产品的设置分类树；未安装提供者时返回空树（显式降级为空态）。
pub fn catalog_tree(cx: &App, application: Option<&Application>) -> Vec<TreeNode> {
    settings_catalog_provider(cx)
        .map(|provider| provider.build_tree(application))
        .unwrap_or_else(|| crate::settings::catalog::build_tree(application))
}

/// 设置页搜索命中（Search Everywhere 的设置类别消费）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchHit {
    pub page_id: String,
    pub title: String,
    pub description: String,
    pub path: String,
}

/// 搜索设置分类树（标题/关键词/描述/路径），空查询不返回结果。
pub fn search_tree(tree: &[TreeNode], query: &str, limit: usize) -> Vec<SettingsSearchHit> {
    tree::search(tree, query, limit)
        .into_iter()
        .map(|entry| SettingsSearchHit {
            page_id: entry.id,
            title: entry.title,
            description: entry.description,
            path: entry.path,
        })
        .collect()
}

/// 按当前已安装的产品目录 provider 搜索设置页。
pub fn search(
    cx: &App,
    application: Option<&Application>,
    query: &str,
    limit: usize,
) -> Vec<SettingsSearchHit> {
    let tree = catalog_tree(cx, application);
    search_tree(&tree, query, limit)
}

/// 把产品分类树与插件/EP 页投影为通用 `keyide_ui::settings::SettingsCatalog`。
pub fn generic_catalog(application: Option<&Application>, tree: &[TreeNode]) -> SettingsCatalog {
    use keyide_platform::ui::settings::ConfigurableEP;
    let mut catalog = match application {
        Some(application) => SettingsCatalog::from_application(application),
        None => SettingsCatalog::new(),
    };
    fn add_nodes(nodes: &[TreeNode], parent: Option<&str>, catalog: &mut SettingsCatalog) {
        for node in nodes {
            if node.has_children() {
                let mut group =
                    ConfigurableGroupDescriptor::new(node.id.clone(), node.title.clone())
                        .with_keywords(node.keywords.iter().cloned());
                if let Some(parent) = parent {
                    group = group.with_parent(parent);
                }
                if catalog.find(&node.id).is_none() {
                    catalog.add_group(group);
                }
                add_nodes(&node.children, Some(&node.id), catalog);
            } else {
                let page_id = node
                    .id
                    .strip_prefix("plugin:")
                    .map(str::to_string)
                    .unwrap_or_else(|| node.id.clone());
                if catalog.page(&page_id).is_some() {
                    continue;
                }
                let mut ep = ConfigurableEP::new(page_id.clone(), node.title.clone())
                    .with_description(node.description.clone())
                    .with_keywords(node.keywords.iter().cloned())
                    .as_custom();
                if let Some(parent) = parent {
                    ep = ep.with_parent(parent).with_group(parent);
                }
                catalog.add_page(&ep, node.plugin.clone());
            }
        }
    }
    add_nodes(tree, None, &mut catalog);
    catalog
}

/// 产品设置页初始化上下文（由通用壳构造，产品提供者消费）。
pub struct SettingsPageInit {
    pub application: Option<Application>,
    pub project: Option<Project>,
    pub settings_service: Option<SettingsService>,
    pub parent_window: Option<AnyWindowHandle>,
    pub window: AnyWindowHandle,
    pub view: WeakEntity<SettingsView>,
}

/// 应用设置时的上下文（事务/运行时重载所需）。
pub struct SettingsApplyContext {
    pub application: Option<Application>,
    pub project: Option<Project>,
    pub parent_window: Option<AnyWindowHandle>,
    pub window: AnyWindowHandle,
}

/// Optional controls in the page header and layout for pages with their own scroll regions.
#[derive(Default)]
pub struct SettingsPageChrome {
    pub toolbar: Option<AnyElement>,
    pub owns_scrolling: bool,
}

/// 产品设置页状态机：草稿脏态/渲染/应用/设置事件消费。
pub trait SettingsPagesController: 'static {
    fn as_any(&self) -> &dyn std::any::Any;

    fn default_page(&self) -> Option<String> {
        None
    }

    fn inputs(&self, cx: &App) -> Vec<Entity<InputState>> {
        let _ = cx;
        Vec::new()
    }

    fn is_dirty(&self, cx: &App) -> bool;
    fn page_dirty(&self, page_id: &str, cx: &App) -> bool;

    /// 页面内容最小宽度（px）：内容超过视口时内容区显示横向 7px 滚动条。
    fn page_content_width(&self, _page_id: &str) -> Option<f32> {
        None
    }

    fn page_chrome(&self, _page_id: &str, _style: &Settings, _cx: &mut App) -> SettingsPageChrome {
        SettingsPageChrome::default()
    }

    fn validate(&self, cx: &App) -> Result<(), (String, String)> {
        let _ = cx;
        Ok(())
    }

    fn apply(
        &mut self,
        cx: &mut App,
        context: &SettingsApplyContext,
    ) -> Result<(), (String, String)>;

    fn mark_saved(&mut self, cx: &mut App);

    /// 放弃某页未保存草稿并恢复为已持久化的值（BHV-06 离开未保存页确认）。
    fn discard_page(&mut self, _page_id: &str, _window: &mut Window, _cx: &mut App) {}

    fn consume_settings_events(
        &mut self,
        window: &mut Window,
        cx: &mut App,
        events: &[SettingsChanged],
    );

    /// 设置目录/扩展贡献变化后由通用壳回调：产品页宿主据此同步动态页（通用页/旧插件页）。
    fn on_catalog_changed(&mut self, _tree: &[TreeNode], _window: &mut Window, _cx: &mut App) {}

    fn render_page(
        &self,
        page_id: &str,
        factory_key: &str,
        node: &TreeNode,
        style: &Settings,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement>;

    fn on_key_down(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        let _ = (event, window, cx);
        false
    }
}

/// 产品设置页提供者（组合根/产品包安装；未安装时所有页面退化为占位）。
pub trait SettingsPagesProvider: 'static {
    fn create(
        &self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        init: &SettingsPageInit,
    ) -> Box<dyn SettingsPagesController>;
}

struct SettingsPagesProviderState(Option<Rc<dyn SettingsPagesProvider>>);

impl Global for SettingsPagesProviderState {}

/// 安装产品设置页提供者（覆盖已有实现）。
pub fn install_settings_pages_provider(cx: &mut App, provider: Rc<dyn SettingsPagesProvider>) {
    cx.set_global(SettingsPagesProviderState(Some(provider)));
}

/// 当前产品设置页提供者；未安装返回 `None`。
pub fn settings_pages_provider(cx: &App) -> Option<Rc<dyn SettingsPagesProvider>> {
    cx.try_global::<SettingsPagesProviderState>()
        .and_then(|state| state.0.clone())
}

struct EmptySettingsPages;

impl SettingsPagesController for EmptySettingsPages {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn is_dirty(&self, _: &App) -> bool {
        false
    }

    fn page_dirty(&self, _: &str, _: &App) -> bool {
        false
    }

    fn apply(&mut self, _: &mut App, _: &SettingsApplyContext) -> Result<(), (String, String)> {
        Ok(())
    }

    fn mark_saved(&mut self, _: &mut App) {}

    fn consume_settings_events(&mut self, _: &mut Window, _: &mut App, _: &[SettingsChanged]) {}

    fn render_page(
        &self,
        _: &str,
        _: &str,
        _: &TreeNode,
        _: &Settings,
        _: &mut Window,
        _: &mut App,
    ) -> Option<AnyElement> {
        None
    }
}

/// 无产品设置页提供者时使用的空实现（所有页面退化为通用占位）。
pub struct EmptySettingsPagesProvider;

impl SettingsPagesProvider for EmptySettingsPagesProvider {
    fn create(
        &self,
        _: &mut Window,
        _: &mut Context<SettingsView>,
        _: &SettingsPageInit,
    ) -> Box<dyn SettingsPagesController> {
        Box::new(EmptySettingsPages)
    }
}

#[derive(Default)]
struct SettingsWindowSlot(Option<AnyWindowHandle>);

impl Global for SettingsWindowSlot {}

/// 打开设置窗口时的一次性初始定位请求（Search Everywhere 的 `OpenSettings` 动作）。
type SettingsInitialRequestData = (AnyWindowHandle, Option<String>, Option<String>);

#[derive(Default)]
struct SettingsInitialRequest(RefCell<Option<SettingsInitialRequestData>>);

impl Global for SettingsInitialRequest {}

pub struct SettingsView {
    pub(crate) window: AnyWindowHandle,
    pub(crate) parent_window: Option<AnyWindowHandle>,
    pub(crate) application: Option<Application>,
    pub(crate) project: Option<Project>,
    #[allow(dead_code)]
    pub(crate) root: Option<PathBuf>,
    pub(crate) search: Entity<InputState>,
    pub(crate) tree: Vec<TreeNode>,
    pub(crate) selected: String,
    pub(crate) expanded: HashSet<String>,
    pub(crate) history: Vec<String>,
    pub(crate) history_index: usize,
    pub(crate) sidebar_visible: bool,
    /// 分类树滚动句柄（R3-02 余项：新增页后树可滚动并显示 7px 滑块）。
    pub(crate) sidebar_scroll: gpui_kit::ScrollHandle,
    /// 内容区双向滚动句柄（逐页像素：纵向/横向 7px 滑块叠在内容区右/下缘）。
    pub(crate) content_scroll: gpui_kit::ScrollHandle,
    pub(crate) pinned: bool,
    pub(crate) pages: Rc<RefCell<Box<dyn SettingsPagesController>>>,
    pub(crate) schema_forms: schema_form::SchemaFormRegistry,
    pub(crate) message: Option<String>,
    pub(crate) message_is_error: bool,
    pub(crate) error_page: Option<String>,
    /// 离开未保存页面时待确认切换的目标页 id（BHV-06）。
    pub(crate) pending_switch: Option<String>,
    pub(crate) settings_events: Rc<RefCell<Vec<SettingsChanged>>>,
    _settings_subscription: Option<SettingsSubscription>,
    /// 目录输入（插件/扩展贡献/禁用状态）变化标记；渲染前按需重建树快照。
    pub(crate) catalog_dirty: bool,
    /// 上次构建目录快照时的应用扩展注册表修订号。
    pub(crate) extensions_revision: u64,
    _subscriptions: Vec<Subscription>,
    _input_subscriptions: Vec<(EntityId, Subscription)>,
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let window_handle = window.window_handle();
        let pending = cx
            .try_global::<SettingsInitialRequest>()
            .and_then(|slot| slot.0.borrow_mut().take());
        let (parent_window, pending_page, pending_query) = match pending {
            Some((parent, page, query)) => (Some(parent), page, query),
            None => (None, None, None),
        };
        let window_host = parent_window.and_then(|parent| crate::host::host_window(cx, parent));
        let application = window_host
            .as_ref()
            .map(|host| host.application())
            .or_else(|| crate::host::host_application(cx));
        let project = window_host
            .as_ref()
            .map(|host| host.project())
            .or_else(|| crate::host::host_project(cx));
        let root = project
            .as_ref()
            .and_then(|project| project.root().map(Path::to_path_buf));
        let tree = catalog_tree(cx, application.as_ref());
        let requested_page = pending_page
            .as_deref()
            .and_then(|page| tree::find(&tree, page))
            .map(|node| node.id.clone());
        let settings_service = project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        let search = cx.new(|cx| InputState::new(window, cx));
        if let Some(query) = pending_query.clone() {
            search.update(cx, |input, cx| input.set_value(query, window, cx));
        }
        let view_weak = cx.weak_entity();
        let init = SettingsPageInit {
            application: application.clone(),
            project: project.clone(),
            settings_service: settings_service.clone(),
            parent_window,
            window: window_handle,
            view: view_weak.clone(),
        };
        let pages = settings_pages_provider(cx)
            .map(|provider| provider.create(window, cx, &init))
            .unwrap_or_else(|| crate::settings::pages::provider().create(window, cx, &init));
        let pages = Rc::new(RefCell::new(pages));
        let selected = requested_page
            .or_else(|| {
                pending_query
                    .as_deref()
                    .and_then(|query| tree::first_match(&tree, &tree::query_tokens(query)))
                    .map(|node| node.id.clone())
            })
            .or_else(|| {
                pages
                    .borrow()
                    .default_page()
                    .filter(|page| tree::find(&tree, page).is_some())
            })
            .or_else(|| tree::first_visible(&tree, &[]).map(|node| node.id.clone()))
            .unwrap_or_default();
        let expanded: HashSet<String> = tree::ancestor_ids(&tree, &selected).into_iter().collect();
        let settings_events = Rc::new(RefCell::new(Vec::new()));
        let settings_subscription = settings_service.as_ref().map(|service| {
            let events = Rc::clone(&settings_events);
            service.subscribe(move |event| events.borrow_mut().push(event.clone()))
        });
        let schema_forms =
            schema_form::SchemaFormRegistry::new(&tree, settings_service.as_ref(), window, cx);
        let mut subscriptions = Vec::new();
        subscriptions.push(watch_search(&search, cx));
        let mut input_subscriptions = Vec::new();
        for input in pages
            .borrow()
            .inputs(cx)
            .into_iter()
            .chain(schema_forms.inputs())
        {
            let id = input.entity_id();
            if input_subscriptions
                .iter()
                .any(|(watched, _): &(EntityId, Subscription)| *watched == id)
            {
                continue;
            }
            input_subscriptions.push((id, watch_input(&input, cx)));
        }
        if let Some(host) = crate::host::settings_host(cx) {
            let language_on_change: Rc<dyn Fn(&mut App)> = {
                let weak = view_weak.clone();
                Rc::new(move |cx| {
                    let _ = weak.update(cx, |_, cx| cx.notify());
                })
            };
            if let Some(subscription) =
                host.subscribe_language(cx, parent_window, language_on_change)
            {
                subscriptions.push(subscription);
            }
            let host_on_change: Rc<dyn Fn(&mut App)> = {
                let weak = view_weak.clone();
                Rc::new(move |cx| {
                    let _ = weak.update(cx, |view, cx| {
                        view.catalog_dirty = true;
                        cx.notify();
                    });
                })
            };
            if let Some(subscription) = host.subscribe_extension_host(cx, host_on_change) {
                subscriptions.push(subscription);
            }
        }
        let history = vec![selected.clone()];
        let extensions_revision = application
            .as_ref()
            .map(Application::extensions_revision)
            .unwrap_or(0);
        Self {
            window: window_handle,
            parent_window,
            application,
            project,
            root,
            search,
            tree,
            selected,
            expanded,
            history,
            history_index: 0,
            sidebar_visible: true,
            sidebar_scroll: gpui_kit::ScrollHandle::new(),
            content_scroll: gpui_kit::ScrollHandle::new(),
            pinned: false,
            pages,
            schema_forms,
            message: None,
            message_is_error: false,
            error_page: None,
            pending_switch: None,
            settings_events,
            _settings_subscription: settings_subscription,
            catalog_dirty: false,
            extensions_revision,
            _subscriptions: subscriptions,
            _input_subscriptions: input_subscriptions,
        }
    }

    pub fn application(&self) -> Option<&Application> {
        self.application.as_ref()
    }

    pub fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }

    pub fn parent_window(&self) -> Option<AnyWindowHandle> {
        self.parent_window
    }

    pub fn pages_controller(&self) -> Rc<RefCell<Box<dyn SettingsPagesController>>> {
        self.pages.clone()
    }

    /// 搜索输入框（供测试/宿主驱动搜索）。
    pub fn search_input(&self) -> Entity<InputState> {
        self.search.clone()
    }

    /// 当前产品目录树快照。
    pub fn tree(&self) -> &[TreeNode] {
        &self.tree
    }

    /// 当前选中的设置页 id。
    pub fn selected_page(&self) -> &str {
        &self.selected
    }

    /// 页脚消息（`None` 表示无消息）。
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// 页脚消息是否为错误。
    pub fn message_is_error(&self) -> bool {
        self.message_is_error
    }

    /// 校验失败时定位的设置页 id。
    pub fn error_page(&self) -> Option<&str> {
        self.error_page.as_deref()
    }

    pub fn set_message(&mut self, message: Option<String>, is_error: bool) {
        self.message = message;
        self.message_is_error = is_error;
    }

    pub fn set_error_page(&mut self, page: Option<String>) {
        self.error_page = page;
    }

    pub fn update_page_metadata(&mut self, id: &str, title: &str, description: &str) {
        fn walk(nodes: &mut [TreeNode], id: &str, title: &str, description: &str) {
            for node in nodes {
                if node.id == id {
                    node.title = title.to_string();
                    node.description = description.to_string();
                    return;
                }
                walk(&mut node.children, id, title, description);
            }
        }
        walk(&mut self.tree, id, title, description);
    }

    /// 搜索词（小写、去首尾空白），供过滤树与自动选中使用。
    pub(crate) fn query_text(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_lowercase()
    }

    /// 当前实际显示的页面：选中的节点若被搜索过滤掉，退回首个可见节点。
    pub(crate) fn active_node<'a>(&'a self, tokens: &[String]) -> Option<&'a TreeNode> {
        tree::find(&self.tree, &self.selected)
            .filter(|node| tree::node_visible(node, tokens))
            .or_else(|| tree::first_match(&self.tree, tokens))
    }
}

fn watch_search(search: &Entity<InputState>, cx: &mut Context<SettingsView>) -> Subscription {
    cx.subscribe(search, |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            this.sync_selection_to_search(cx);
            cx.notify();
        }
    })
}

fn watch_input(input: &Entity<InputState>, cx: &mut Context<SettingsView>) -> Subscription {
    cx.subscribe(input, |_, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
}

/// 设置窗口标题（目标截图口径 `设置 - keyide`）；主窗口品牌保持产品快照。
pub fn window_title() -> &'static str {
    "设置 - keyide"
}

/// 独立设置窗口：自绘深色标题栏、`WindowKind::Dialog` 挂在主窗，默认内容区 884×692
/// （对齐 IDEA 2026.3 Settings 实拍：外框 900×700、Windows 8px 透明边后客户区 884×692），
/// 最小 884×692。
pub fn settings_window_options(
    parent: Bounds<Pixels>,
    title: String,
    settings: &Settings,
) -> WindowOptions {
    let origin = point(
        parent.origin.x + px(f32::from(parent.size.width - settings.width) / 2.0),
        parent.origin.y + px(f32::from(parent.size.height - settings.height) / 2.0),
    );
    let mut options = TitleBar::window_options();
    options.window_bounds = Some(WindowBounds::Windowed(Bounds {
        origin,
        size: size(settings.width, settings.height),
    }));
    options.titlebar = Some(TitlebarOptions {
        title: Some(title.into()),
        appears_transparent: true,
        traffic_light_position: Some(point(px(9.), px(9.))),
    });
    options.kind = WindowKind::Dialog;
    options.window_min_size = Some(size(px(884.), px(692.)));
    options
}

/// 打开设置窗口（标题栏齿轮 / 命令面板 `ShowSettings` / `Ctrl+Alt+S` 共用入口）。
/// 已有设置窗口时只激活它，保持单实例。
pub fn open(parent: &mut Window, cx: &mut App) {
    open_at(parent, cx, None, None);
}

/// 打开设置窗口并可选预选页面 / 预填搜索词（Search Everywhere 的 `OpenSettings` 动作）。
/// 已有设置窗口时只激活它，保持单实例。
pub fn open_at(parent: &mut Window, cx: &mut App, page: Option<&str>, query: Option<&str>) {
    if let Some(slot) = cx.try_global::<SettingsWindowSlot>()
        && let Some(handle) = slot.0
        && cx.windows().contains(&handle)
    {
        let _ = handle.update(cx, |_, window, _| window.activate_window());
        return;
    }
    let parent_handle = parent.window_handle();
    cx.set_global(SettingsInitialRequest(RefCell::new(Some((
        parent_handle,
        page.map(str::to_string),
        query.map(str::to_string),
    )))));
    let Some(settings) = crate::design::current_settings(cx) else {
        return;
    };
    let title = window_title().to_string();
    let options = settings_window_options(parent.bounds(), title, &settings);
    gpui_kit::open_window(options, cx, move |window, cx| {
        let handle = window.window_handle();
        cx.set_global(SettingsWindowSlot(Some(handle)));
        cx.new(|cx| SettingsView::new(window, cx))
    })
    .detach_and_log_err(cx);
}

#[cfg(test)]
mod tests;
