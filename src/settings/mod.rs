//! 设置窗口（P7.1）：CLion 式独立模态窗口，左侧分类树 + 右侧总览/占位/已接通页面。
//!
//! 保存仍只走 `RunRuntime` / Project settings / `DebugRuntime` / `TestRuntime`；
//! 本模块不碰文件系统。

mod actions;
mod appearance;
mod catalog;
mod catalog_build;
mod catalog_ide;
mod catalog_language;
mod catalog_tools;
mod chrome;
mod content;
mod drafts;
mod forms;
mod icons;
mod keymap;
mod language_servers;
mod operations_page;
mod plugin_page;
mod plugins_page;
mod render;
mod sidebar;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_apply;
mod tree;

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::TitleBar;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Global, Pixels, Subscription,
    TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions, point, px,
    size,
};
use keyide_platform::application::{Application, Project};
use keyide_platform::settings::{SettingsChanged, SettingsSubscription};

use crate::language::runtime::LanguageRuntime;
use crate::theme::Settings;
use drafts::{DebugDraft, RunDraft, TestDraft};
use language_servers::LanguageServersDraft;
use tree::TreeNode;

pub(super) const DEFAULT_PAGE: &str = "run";

#[derive(Default)]
struct SettingsWindowSlot(Option<AnyWindowHandle>);

impl Global for SettingsWindowSlot {}

/// 打开设置窗口时的一次性初始定位请求（Search Everywhere 的 `OpenSettings` 动作）。
#[derive(Default)]
struct SettingsInitialRequest(RefCell<Option<(Option<String>, Option<String>)>>);

impl Global for SettingsInitialRequest {}

/// 设置页搜索命中（Search Everywhere 的设置类别消费）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchHit {
    pub page_id: String,
    pub title: String,
    pub description: String,
    pub path: String,
}

/// UIF-5：把 CLion 目录树与插件/EP 页投影为通用 `keyide_ui::settings::SettingsCatalog`。
pub fn generic_catalog(application: Option<&Application>) -> keyide_ui::settings::SettingsCatalog {
    use keyide_platform::ui::settings::{ConfigurableEP, ConfigurableGroupDescriptor};
    let mut catalog = match application {
        Some(application) => keyide_ui::settings::SettingsCatalog::from_application(application),
        None => keyide_ui::settings::SettingsCatalog::new(),
    };
    fn add_nodes(
        nodes: &[TreeNode],
        parent: Option<&str>,
        catalog: &mut keyide_ui::settings::SettingsCatalog,
    ) {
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
    add_nodes(&catalog::build_tree(application), None, &mut catalog);
    catalog
}

/// 搜索设置分类树（标题/关键词/描述/路径），空查询不返回结果。
pub fn search(
    application: Option<&Application>,
    query: &str,
    limit: usize,
) -> Vec<SettingsSearchHit> {
    let tree = catalog::build_tree(application);
    tree::search(&tree, query, limit)
        .into_iter()
        .map(|entry| SettingsSearchHit {
            page_id: entry.id,
            title: entry.title,
            description: entry.description,
            path: entry.path,
        })
        .collect()
}

#[derive(Default)]
struct SettingsTargetRuntime(RefCell<Option<Entity<crate::workspace_runtime::WorkspaceRuntime>>>);

impl Global for SettingsTargetRuntime {}

pub struct SettingsView {
    project: Option<Project>,
    runtime: Option<Entity<crate::workspace_runtime::WorkspaceRuntime>>,
    #[allow(dead_code)]
    root: Option<PathBuf>,
    search: Entity<InputState>,
    tree: Vec<TreeNode>,
    selected: String,
    expanded: HashSet<String>,
    history: Vec<String>,
    history_index: usize,
    sidebar_visible: bool,
    pinned: bool,
    run: RunDraft,
    debug: DebugDraft,
    test: TestDraft,
    language_servers: LanguageServersDraft,
    language_runtime: Option<Entity<LanguageRuntime>>,
    keymap: keymap::KeymapState,
    plugin_pages: plugin_page::PluginPagesDraft,
    message: Option<String>,
    message_is_error: bool,
    error_page: Option<String>,
    settings_events: Rc<RefCell<Vec<SettingsChanged>>>,
    _settings_subscription: Option<SettingsSubscription>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let target_runtime = cx
            .try_global::<SettingsTargetRuntime>()
            .and_then(|slot| slot.0.borrow_mut().take())
            .or_else(|| crate::workspace_runtime::current_runtime(cx));
        let (application, project, language_runtime) = if let Some(runtime) = &target_runtime {
            let runtime = runtime.read(cx);
            (
                Some(runtime.application()),
                Some(runtime.project()),
                Some(runtime.session.language.clone()),
            )
        } else {
            (
                crate::kernel::application(cx).cloned(),
                crate::kernel::project(cx).cloned(),
                crate::workspace_session::language(cx),
            )
        };
        let root = project
            .as_ref()
            .and_then(|project| project.root().map(Path::to_path_buf));
        let pending = cx
            .try_global::<SettingsInitialRequest>()
            .and_then(|slot| slot.0.borrow_mut().take());
        let tree = catalog::build_tree(application.as_ref());
        // UIF-5：通用设置目录投影（新设置框架/插件 EP 消费者；旧目录渲染保持兼容）。
        let _generic_catalog = generic_catalog(application.as_ref());
        let requested_page = pending
            .as_ref()
            .and_then(|(page, _)| page.as_deref())
            .and_then(|page| tree::find(&tree, page))
            .map(|node| node.id.clone());
        let pending_query = pending.and_then(|(_, query)| query);
        let settings_service = project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        let selected = requested_page
            .or_else(|| {
                pending_query
                    .as_deref()
                    .and_then(|query| tree::first_match(&tree, &tree::query_tokens(query)))
                    .map(|node| node.id.clone())
            })
            .or_else(|| tree::find(&tree, DEFAULT_PAGE).map(|node| node.id.clone()))
            .or_else(|| tree::first_visible(&tree, &[]).map(|node| node.id.clone()))
            .unwrap_or_default();
        let expanded: HashSet<String> = tree::ancestor_ids(&tree, &selected).into_iter().collect();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索设置"));
        if let Some(query) = pending_query {
            search.update(cx, |input, cx| input.set_value(query, window, cx));
        }
        let settings_events = Rc::new(RefCell::new(Vec::new()));
        let settings_subscription = settings_service.as_ref().map(|service| {
            let events = Rc::clone(&settings_events);
            service.subscribe(move |event| events.borrow_mut().push(event.clone()))
        });
        let run = RunDraft::new(window, cx, project.as_ref());
        let debug = DebugDraft::new(window, cx, project.as_ref());
        let test = TestDraft::new(window, cx, project.as_ref());
        let language_servers = LanguageServersDraft::new(window, cx, project.as_ref());
        let keymap = keymap::KeymapState::new(window, cx);
        let plugin_pages = plugin_page::PluginPagesDraft::new(
            window,
            cx,
            application.as_ref(),
            project.as_ref(),
            settings_service.as_ref(),
        );
        let mut subscriptions = Vec::new();
        subscriptions.push(watch_search(&search, cx));
        subscriptions.push(keymap::watch_input(&keymap.input, cx));
        // 运行时插件启停/崩溃后刷新设置页（插件页状态、动态插件设置页）。
        subscriptions.push(
            cx.observe_global::<crate::extension_host_runtime::ExtensionHostRuntime>(|_, cx| {
                cx.notify()
            }),
        );
        if let Some(runtime) = language_runtime.clone() {
            subscriptions.push(cx.observe(&runtime, |_, _, cx| cx.notify()));
        }
        let mut inputs = Vec::new();
        inputs.extend(run.inputs());
        inputs.extend(debug.inputs());
        inputs.extend(test.inputs());
        inputs.extend(language_servers.inputs());
        inputs.extend(plugin_pages.inputs());
        for input in inputs {
            subscriptions.push(watch_input(&input, cx));
        }
        let history = vec![selected.clone()];
        Self {
            project,
            runtime: target_runtime,
            root,
            search,
            tree,
            selected,
            expanded,
            history,
            history_index: 0,
            sidebar_visible: true,
            pinned: false,
            run,
            debug,
            test,
            language_servers,
            language_runtime,
            keymap,
            plugin_pages,
            message: None,
            message_is_error: false,
            error_page: None,
            settings_events,
            _settings_subscription: settings_subscription,
            _subscriptions: subscriptions,
        }
    }

    /// 搜索词（小写、去首尾空白），供过滤树与自动选中使用。
    fn query_text(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_lowercase()
    }

    /// 当前实际显示的页面：选中的节点若被搜索过滤掉，退回首个可见节点。
    fn active_node<'a>(&'a self, tokens: &[String]) -> Option<&'a TreeNode> {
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

/// 设置窗口标题（目标截图口径 `设置 - keyide`）；主窗口 CLion 参考品牌保持冻结。
pub(super) fn window_title() -> &'static str {
    "设置 - keyide"
}

/// 独立设置窗口：自绘深色标题栏（`TitleBar`，标题 `设置 - keyide`）、`WindowKind::Dialog`
/// 挂在主窗、默认 1040×700 并居中，最小 900×700（对齐 SettingsDialog 的 900×700 下限）。
/// 窗口仍设置系统标题供任务栏/切换器显示，客户区内用 `TitleBar` 画深色标题栏避免
/// Windows 标题栏强调色破坏 Islands 深色外观。
pub(super) fn settings_window_options(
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
    options.window_min_size = Some(size(px(900.), px(700.)));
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
    cx.set_global(SettingsInitialRequest(RefCell::new(Some((
        page.map(str::to_string),
        query.map(str::to_string),
    )))));
    cx.set_global(SettingsTargetRuntime(RefCell::new(
        crate::workspace_runtime::runtime_for_window(parent, cx),
    )));
    let settings = crate::theme::settings(cx).clone();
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
mod ep_bridge_tests {
    use super::*;

    #[test]
    fn generic_catalog_projects_builtin_tree_and_search() {
        let catalog = generic_catalog(None);
        assert!(catalog.roots().len() >= 10, "CLion 顶层分组应进入通用目录");
        assert!(catalog.page_count() > 100, "213 节点目录应投影为通用设置页");
        assert!(catalog.page("keymap").is_some());
        assert!(catalog.find("keymap").is_some());
        assert!(catalog.path_of("keymap").is_some());
        let hits = catalog.search("按键映射", 5);
        assert!(hits.iter().any(|hit| hit.page_id == "keymap"));
    }
}
