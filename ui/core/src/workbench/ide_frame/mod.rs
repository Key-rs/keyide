//! 工作区 IDE Frame（F-6）：把标题栏、边缘竖条、停靠区、状态栏拼成一个窗口，
//! 负责布局默认/恢复/保存时机、会话持久化触发与窗口内动作派发。
//!
//! 具体工程/运行时数据由组合根安装的 [`FrameHost`] 提供；本模块不引用根产品或领域运行时。

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockAreaState, DockEvent, DockSkin};
use gpui_kit::component::menu::{AppMenuBar, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Icon, IconName, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, DismissEvent, Entity, FocusHandle,
    Focusable as _, Global, Image, InteractiveElement as _, IntoElement, KeyDownEvent,
    ModifiersChangedEvent, ObjectFit, ParentElement as _, Pixels, Point, ReadGlobal as _, Render,
    Size, Styled as _, StyledImage as _, Subscription, Task, Window, anchored, deferred, div, img,
    px,
};
use keyide_platform::commands::CommandPlace as Place;
use keyide_platform::settings::SettingsStore;
use keyide_platform::ui::host::HostWindowId;
use keyide_platform::window_sessions::WindowId;

use crate::actions::ShowDiffAction;
use crate::actions::builtin::{
    BuildProjectAction, CheckForUpdatesAction, CleanProjectAction, CloseProjectAction,
    DebugActiveAction, DebugContinueAction, DebugStepInAction, DebugStepOutAction,
    DebugStepOverAction, EditRunConfigurationsAction, FindInPathAction, FocusToolWindow,
    GotoAction, HideToolWindow, HighlightUsagesInFileAction, OpenFolderAction,
    OpenTitleBarDropdown, OpenToolwindowMenu, RebuildProjectAction, RenameSymbolAction,
    ReplaceInPathAction, ResetToolWindowLayoutAction, RunActiveConfigAction, RunTestsAction,
    SaveAllAction, SearchEverywhereAction, ShowLocalHistoryAction, ShowParameterInfoAction,
    ShowPluginsAction, ShowSettingsAction, StopActiveRunAction, ToggleLineBreakpointAction,
    ToggleMainMenu, ToggleSettingsEntryMenuAction, ToggleViewModeAction, UndoWorkspaceEditAction,
};
use crate::actions::carrier;
use crate::actions::expanded_menu::ExpandedMenu;
use crate::actions::kernel::{ActionContext, ActionId, ActionRegistry, InvokePluginAction};
use crate::actions::palette::{Palette, SearchEverywhereTab, SearchInTab};
use crate::chrome::{rail, status_bar, title_bar};
use crate::design::{current_ide_theme, current_title_bar_content};
use crate::dialogs::DialogRuntime;
use crate::host::{current_product_brand, host_services};
use crate::panels::PanelName;
use crate::settings::entry_menu::SettingsEntryMenu;
use crate::tool_windows::dock;
use crate::tool_windows::dock::dnd;
use crate::tool_windows::dock::layout;
use crate::tool_windows::dock::layout_state as tool_windows;
use crate::tool_windows::dock::locator;
use crate::tool_windows::dock::persistence;
use crate::tool_windows::dock::skin::KeyideDock;
use crate::tool_windows::dock::window_id;
use crate::tool_windows::registry::Registry;

pub(crate) mod home;

/// 布局变化后等多久落盘：拖拽过程中会连续触发，没必要每次写文件。
const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);
/// 主停靠区的标识与版本。
const DOCK_AREA_ID: &str = "keyide-main";
/// 主菜单显示模式持久化 key（`hamburger` / `merged`，IDEA `ShowMode`）。
const VIEW_MODE_KEY: &str = "view-mode";
/// 默认窗口客户区尺寸（宽 × 高）。
pub const DEFAULT_WORKSPACE_WIDTH: f32 = 1384.;
pub const DEFAULT_WORKSPACE_HEIGHT: f32 = 992.;

/// CLion 2026.3 实测：标题栏内容仍按 40px 居中，面板区从 y=43 起，多出 3px 通透顶边。
const DOCK_TOP_INSET: Pixels = px(3.);

/// CLion 2026.3 实测右竖条 40px（左竖条 41px）；右竖条收 1px，中心区才与面板边界同时对齐。
const RIGHT_RAIL_WIDTH_ADJUST: Pixels = px(1.);

/// 主窗口最小尺寸（宽 × 高）。
pub const MIN_WORKSPACE_WIDTH: f32 = 360.;
pub const MIN_WORKSPACE_HEIGHT: f32 = 240.;

pub fn default_workspace_size() -> Size<Pixels> {
    Size {
        width: px(DEFAULT_WORKSPACE_WIDTH),
        height: px(DEFAULT_WORKSPACE_HEIGHT),
    }
}

/// 生产入口与跨窗口打开共用的工作区窗口选项。
///
/// 每次启动都以默认尺寸居中作为还原边界，并直接进入最大化（铺满当前显示器工作区）；
/// 用户从最大化还原时窗口仍回到屏幕中央，而不是沿用旧会话的偏移位置。
pub fn workspace_window_options(cx: &App) -> gpui_kit::WindowOptions {
    let mut options = gpui_kit::component::TitleBar::window_options();
    options.window_bounds = Some(gpui_kit::WindowBounds::Maximized(
        gpui_kit::Bounds::centered(None, default_workspace_size(), cx),
    ));
    options.window_min_size = Some(Size {
        width: px(MIN_WORKSPACE_WIDTH),
        height: px(MIN_WORKSPACE_HEIGHT),
    });
    options
}

/// 宿主在窗口构造阶段返回的会话绑定信息。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameWindowInit {
    pub window_session_id: Option<WindowId>,
    pub restored_size: Option<Size<Pixels>>,
    pub home: Option<FrameHome>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameHome {
    pub recent_project: Option<PathBuf>,
}

#[derive(Clone, Copy)]
pub struct FrameProjectTrust {
    pub trusted: bool,
    pub chinese: bool,
}

/// 需要交还组合根处理的产品领域动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameAction {
    RenameSymbol,
    UndoWorkspaceEdit,
    ShowParameterInfo,
    HighlightUsages,
    OpenFolder,
    CloseProject,
    SaveAll,
    RunActive,
    EditRunConfigurations,
    StopRun,
    RunTests,
    Build,
    Rebuild,
    Clean,
    DebugActive,
    ToggleBreakpoint,
    DebugContinue,
    DebugStepOver,
    DebugStepIn,
    DebugStepOut,
    ShowDiff,
    ShowLocalHistory,
    ShowSettings,
}

/// 工作区宿主：工程会话、领域动作、窗口会话、持久化目录与对话框宿主。
pub trait FrameHost: 'static {
    fn init_window(
        &self,
        cx: &mut App,
        window: &mut Window,
        host_window: HostWindowId,
    ) -> FrameWindowInit;
    fn observe_frame(
        &self,
        _cx: &mut Context<Workspace>,
        _window: &Window,
        _host_window: HostWindowId,
    ) {
    }
    fn project_trust(&self, _cx: &App, _host_window: HostWindowId) -> Option<FrameProjectTrust> {
        None
    }
    fn request_project_trust(
        &self,
        _cx: &mut App,
        _window: &mut Window,
        _host_window: HostWindowId,
        _trusted: bool,
    ) {
    }
    fn project_name(&self, cx: &App, host_window: HostWindowId) -> Option<String> {
        let _ = (cx, host_window);
        None
    }
    fn is_running(&self, cx: &App, host_window: HostWindowId) -> bool {
        let _ = (cx, host_window);
        false
    }
    fn title_bar_run_configuration(&self, _cx: &App, _host_window: HostWindowId) -> Option<String> {
        None
    }
    fn invoke_title_bar_run_action(
        &self,
        frame: &mut Workspace,
        action: FrameAction,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.invoke_action(frame, action, window, cx);
    }
    /// 标题栏真实禁用位集（例如无运行配置时禁用运行/调试）；默认无禁用。
    fn title_bar_disabled(
        &self,
        cx: &App,
        host_window: HostWindowId,
    ) -> title_bar::TitleBarDisabled {
        let _ = (cx, host_window);
        title_bar::TitleBarDisabled::none()
    }
    /// 标题栏下拉弹层条目；返回空时由 Workspace 回退到中性默认模型。
    fn title_bar_dropdown_items(
        &self,
        cx: &App,
        host_window: HostWindowId,
        kind: title_bar::TitleBarDropdownKind,
    ) -> Vec<title_bar::TitleBarDropdownItem> {
        let _ = (cx, host_window, kind);
        Vec::new()
    }
    /// 通用项目切换器的完整模型；None 时退回旧的扁平条目实现。
    fn title_bar_project_menu(
        &self,
        cx: &App,
        host_window: HostWindowId,
    ) -> Option<title_bar::TitleBarProjectMenu> {
        let _ = (cx, host_window);
        None
    }
    /// 下拉弹层选中条目后的宿主路由（真实动作/持久化）。
    fn on_title_bar_dropdown_select(
        &self,
        frame: &mut Workspace,
        kind: title_bar::TitleBarDropdownKind,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let _ = (frame, kind, id, window, cx);
    }
    fn state_dir(&self, cx: &App, host_window: HostWindowId) -> Option<PathBuf> {
        let _ = (cx, host_window);
        None
    }
    fn restore_project_session(
        &self,
        _cx: &mut App,
        _window: &mut Window,
        _host_window: HostWindowId,
    ) {
    }
    fn update_window_geometry(
        &self,
        cx: &App,
        window: &Window,
        host_window: HostWindowId,
        session: Option<WindowId>,
    ) {
        let _ = (cx, window, host_window, session);
    }
    fn activate_window(
        &self,
        cx: &mut App,
        window: AnyWindowHandle,
        host_window: HostWindowId,
        session: Option<WindowId>,
    ) {
        let _ = (cx, window, host_window, session);
    }
    fn before_quit(&self, cx: &mut App, host_window: HostWindowId) {
        let _ = (cx, host_window);
    }
    fn notify_workspace_warning(&self, window: &mut Window, cx: &mut App, message: String) {
        let _ = (window, cx, message);
    }
    fn log_error(&self, message: &str);
    fn window_title(&self, cx: &App) -> String {
        current_product_brand(cx)
            .map(|brand| brand.display_name)
            .unwrap_or_else(|| "IDE".to_string())
    }
    fn dialog_runtime(
        &self,
        cx: &mut Context<Workspace>,
        host_window: HostWindowId,
    ) -> Entity<DialogRuntime>;
    fn switch_folder(
        &self,
        frame: &mut Workspace,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    );
    fn invoke_action(
        &self,
        frame: &mut Workspace,
        action: FrameAction,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    );
}

struct FrameHostState(Option<Rc<dyn FrameHost>>);

impl Global for FrameHostState {}

/// 安装工作区宿主（组合根 bootstrap 阶段调用；覆盖已有实现）。
pub fn install_frame_host(cx: &mut App, host: Rc<dyn FrameHost>) {
    cx.set_global(FrameHostState(Some(host)));
}

/// 当前工作区宿主；未安装返回 `None`。
pub fn frame_host(cx: &App) -> Option<Rc<dyn FrameHost>> {
    cx.try_global::<FrameHostState>()
        .and_then(|state| state.0.clone())
}

struct DefaultFrameHost;

impl FrameHost for DefaultFrameHost {
    fn init_window(
        &self,
        _cx: &mut App,
        _window: &mut Window,
        _host_window: HostWindowId,
    ) -> FrameWindowInit {
        FrameWindowInit::default()
    }

    fn log_error(&self, _message: &str) {}

    fn dialog_runtime(
        &self,
        cx: &mut Context<Workspace>,
        _host_window: HostWindowId,
    ) -> Entity<DialogRuntime> {
        cx.new(|cx| DialogRuntime::new(Default::default(), None, cx))
    }

    fn switch_folder(
        &self,
        _frame: &mut Workspace,
        _path: &Path,
        _window: &mut Window,
        _cx: &mut Context<Workspace>,
    ) {
    }

    fn invoke_action(
        &self,
        _frame: &mut Workspace,
        _action: FrameAction,
        _window: &mut Window,
        _cx: &mut Context<Workspace>,
    ) {
    }
}

struct CachedGradient {
    params: crate::design::TitleBarGradientParams,
    image: Arc<Image>,
}

/// 通用动作弹层（工具窗口 `⋮` / 插件菜单载体）：一个隶属于根视图的 PopupMenu + 锚点。
pub struct ActionPopup {
    pub popup: Entity<gpui_kit::component::menu::PopupMenu>,
    pub origin: Point<Pixels>,
    pub previous_focus: Option<FocusHandle>,
    pub _dismiss: Subscription,
}

const DOUBLE_SHIFT_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
struct DoubleShiftState {
    shift_down: bool,
    shift_clean: bool,
    last_shift_tap: Option<Instant>,
}

pub struct Workspace {
    focus_handle: FocusHandle,
    double_shift: DoubleShiftState,
    home: Option<home::HomeView>,
    project_operation: Option<keyide_platform::tasks::CancelToken>,
    /// 主停靠区（公开给宿主与组合根的布局持久化/恢复使用）。
    pub dock_area: Entity<DockArea>,
    app_menu_bar: Entity<AppMenuBar>,
    expanded_menu: Entity<ExpandedMenu>,
    merged_menu_bar: Entity<ExpandedMenu>,
    settings_entry_menu: Entity<SettingsEntryMenu>,
    titlebar_focus: title_bar::TitleBarFocus,
    titlebar_dropdown: Entity<title_bar::TitleBarDropdown>,
    rail_more_menu: Entity<rail::RailMoreMenu>,
    palette: Entity<Palette>,
    last_saved: Option<DockAreaState>,
    last_saved_layout: Option<Vec<tool_windows::SavedToolWindowState>>,
    gradient_cache: Option<CachedGradient>,
    action_popup: Option<ActionPopup>,
    _save_task: Option<Task<()>>,
    dialog_runtime: Entity<DialogRuntime>,
    window_session_id: Option<WindowId>,
    host_window: HostWindowId,
    host: Rc<dyn FrameHost>,
    /// 主菜单显示模式（IDEA `ShowMode`）：汉堡态（默认）或合并到主工具栏，持久化在 `view-mode`。
    view_mode: title_bar::TitleBarMode,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        if let Some(operation) = self.project_operation.take() {
            operation.cancel();
        }
    }
}

impl Workspace {
    pub fn host_window_id(&self) -> HostWindowId {
        self.host_window
    }

    pub fn window_session_id(&self) -> Option<WindowId> {
        self.window_session_id
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    /// 本窗口布局真源的显式键。
    pub fn layout_window_id(&self) -> HostWindowId {
        self.host_window
    }

    pub fn state_dir(&self, cx: &App) -> PathBuf {
        self.host
            .state_dir(cx, self.host_window)
            .unwrap_or_default()
    }

    fn trust_button(&self, id: &'static str, label: &'static str, trusted: bool) -> Button {
        let host = self.host.clone();
        let host_window = self.host_window;
        Button::new(id)
            .label(label)
            .accessibility_label(label)
            .on_click(move |_, window, cx| {
                host.request_project_trust(cx, window, host_window, trusted);
            })
    }

    fn restricted_banner(&self, chinese: bool, cx: &App) -> impl IntoElement {
        let (heading, detail, action) = if chinese {
            (
                "受限模式",
                "运行、构建及其他执行项目代码的功能已禁用。",
                "信任此项目…",
            )
        } else {
            (
                "Restricted Mode",
                "Running, building, and other features that execute project code are disabled.",
                "Trust This Project…",
            )
        };
        div()
            .id("workspace-restricted-mode-banner")
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(5.))
            .bg(cx.theme().warning.opacity(0.14))
            .text_color(cx.theme().foreground)
            .border_b_1()
            .border_color(cx.theme().warning.opacity(0.6))
            .child(
                Icon::new(IconName::CircleAlert)
                    .size(px(16.))
                    .text_color(cx.theme().warning),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .child(
                        div()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(heading),
                    )
                    .child(detail),
            )
            .child(
                self.trust_button("workspace-trust-project", action, true)
                    .flex_none(),
            )
    }

    fn project_status_bar(
        &self,
        trust: Option<FrameProjectTrust>,
        cx: &App,
        chrome: &crate::design::Chrome,
    ) -> gpui_kit::AnyElement {
        let status_bar = status_bar::status_bar(cx, self.host_window);
        let Some(trust) = trust.filter(|trust| trust.trusted) else {
            return status_bar;
        };
        let label = if trust.chinese {
            "撤销项目的信任"
        } else {
            "Revoke Project Trust"
        };
        div()
            .flex()
            .flex_none()
            .h(chrome.status_bar_height)
            .bg(chrome.status_bar_background)
            .child(div().flex_1().min_w_0().overflow_hidden().child(status_bar))
            .child(
                self.trust_button("workspace-revoke-project-trust", label, false)
                    .ghost()
                    .rounded(px(0.))
                    .h_full()
                    .text_size(px(12.))
                    .border_t(chrome.status_bar_top_border_width)
                    .border_color(cx.theme().status_bar_border),
            )
            .into_any_element()
    }

    fn remembered_gradient(
        &mut self,
        params: crate::design::TitleBarGradientParams,
        cx: &App,
    ) -> Arc<Image> {
        if let Some(cache) = &self.gradient_cache
            && cache.params == params
        {
            return cache.image.clone();
        }
        let image = Arc::new(crate::design::current_title_bar_gradient(cx, params));
        self.gradient_cache = Some(CachedGradient {
            params,
            image: image.clone(),
        });
        image
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_inner(window, cx, true)
    }

    /// 启动/新窗口入口：窗口选项已经决定居中和最大化，不再用旧会话尺寸覆盖窗口边界。
    pub fn new_startup(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_inner(window, cx, false)
    }

    fn new_inner(window: &mut Window, cx: &mut Context<Self>, restore_window_size: bool) -> Self {
        let focus_handle = cx.focus_handle();
        let host_window = window_id(window);
        let host = frame_host(cx).unwrap_or_else(|| Rc::new(DefaultFrameHost));
        let init = host.init_window(cx, window, host_window);
        let window_session_id = init.window_session_id;

        cx.observe_window_bounds(window, {
            let host = host.clone();
            move |_, window, cx| {
                host.update_window_geometry(cx, window, host_window, window_session_id);
            }
        })
        .detach();
        cx.observe_window_activation(window, {
            let host = host.clone();
            move |_, window, cx| {
                if window.is_window_active() {
                    host.activate_window(
                        cx,
                        window.window_handle(),
                        host_window,
                        window_session_id,
                    );
                }
            }
        })
        .detach();

        let mut dock_skin = None;
        let dock_area = cx.new(|cx| {
            let skin = DockSkin::new(cx);
            dock_skin = Some(skin.clone());
            let weak = cx.weak_entity();
            DockArea::new(DOCK_AREA_ID, Some(persistence::LAYOUT_VERSION), window, cx)
                .with_renderer(Rc::new(KeyideDock::new(skin, weak)))
        });
        if let Some(skin) = dock_skin {
            skin.set_collapsed_tab_bar_visible(false, cx);
            skin.set_split_divider_line_visible(false, cx);
        }
        dock_area.update(cx, |area, cx| area.set_bottom_dock_spans_sides(true, cx));

        cx.subscribe_in(
            &dock_area,
            window,
            |this, dock_area, event: &DockEvent, window, cx| {
                if matches!(event, DockEvent::LayoutChanged) {
                    if this.home.is_none() {
                        this.schedule_save(dock_area, window, cx);
                    }
                    cx.notify();
                    crate::actions::state::bump(cx);
                }
            },
        )
        .detach();

        cx.on_app_quit({
            let dock_area = dock_area.clone();
            let host = host.clone();
            move |_window, cx| {
                let state_dir = host.state_dir(cx, host_window);
                host.before_quit(cx, host_window);
                let flush = state_dir.map(|config_dir| {
                    let state = dock_area.read(cx).dump(cx);
                    let layout = tool_windows::saved_snapshot_for(host_window, cx);
                    cx.background_executor().spawn(async move {
                        if let Err(err) = persistence::save_in(&config_dir, &state) {
                            eprintln!("退出前保存布局失败: {err}");
                        }
                        if let Err(err) =
                            persistence::save_tool_window_layout_in(&config_dir, &layout)
                        {
                            eprintln!("退出前保存工具窗口布局失败: {err}");
                        }
                    })
                });
                async move {
                    if let Some(flush) = flush {
                        flush.await;
                    }
                }
            }
        })
        .detach();

        let content = if restore_window_size {
            init.restored_size.unwrap_or_else(default_workspace_size)
        } else {
            default_workspace_size()
        };
        if restore_window_size && window.bounds().size != content {
            window.resize(content);
        }
        let title = if init.home.is_some() {
            home::title(cx)
        } else {
            host.window_title(cx)
        };
        window.set_window_title(&title);

        let state_dir = host.state_dir(cx, host_window);
        let persisted_view_mode = state_dir
            .as_ref()
            .and_then(|dir| {
                SettingsStore::new(dir)
                    .load_json::<String>(VIEW_MODE_KEY)
                    .ok()
                    .flatten()
            })
            .map(|value| {
                if value == "merged" {
                    title_bar::TitleBarMode::Merged
                } else {
                    title_bar::TitleBarMode::Hamburger
                }
            })
            .unwrap_or(title_bar::TitleBarMode::Hamburger);
        if init.home.is_none() {
            Self::install_layout(&dock_area, content, state_dir, window, cx);
            host.restore_project_session(cx, window, host_window);
        }
        if window.focused(cx).is_none() {
            window.focus(&focus_handle, cx);
        }

        let app_menu_bar = carrier::install_bar(cx);
        carrier::watch(cx, &app_menu_bar).detach();

        let expanded_menu = ExpandedMenu::new(cx);
        cx.observe(&expanded_menu, |_, _, cx| cx.notify()).detach();
        let merged_menu_bar = ExpandedMenu::new_merged(cx);
        cx.observe(&merged_menu_bar, |_, _, cx| cx.notify())
            .detach();
        let settings_entry_menu = cx.new(SettingsEntryMenu::new);
        cx.observe(&settings_entry_menu, |_, _, cx| cx.notify())
            .detach();
        let titlebar_focus = title_bar::TitleBarFocus::new(cx);
        let titlebar_dropdown = cx.new(title_bar::TitleBarDropdown::new);
        cx.observe(&titlebar_dropdown, |_, _, cx| cx.notify())
            .detach();
        let rail_more_menu = cx.new(rail::RailMoreMenu::new);
        cx.observe(&rail_more_menu, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &titlebar_dropdown,
            window,
            |this, _, event: &title_bar::TitleBarDropdownEvent, window, cx| {
                if let title_bar::TitleBarDropdownEvent::Selected { kind, id } = event {
                    let host = this.host.clone();
                    host.on_title_bar_dropdown_select(this, *kind, id, window, cx);
                    cx.notify();
                }
            },
        )
        .detach();
        host.observe_frame(cx, window, host_window);

        let palette = cx.new(|cx| Palette::new(window, cx));
        let dialog_runtime = host.dialog_runtime(cx, host_window);
        let home = init
            .home
            .map(|state| home::HomeView::new(state, window, cx));
        if home.is_some() {
            let frame = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let _ = frame.update(cx, |frame, cx| {
                    home::restore_standalone_drafts(frame, window, cx);
                });
            });
        }

        Self {
            focus_handle,
            double_shift: DoubleShiftState::default(),
            home,
            project_operation: None,
            dock_area,
            app_menu_bar,
            expanded_menu,
            merged_menu_bar,
            settings_entry_menu,
            titlebar_focus,
            titlebar_dropdown,
            rail_more_menu,
            palette,
            last_saved: None,
            last_saved_layout: None,
            gradient_cache: None,
            action_popup: None,
            _save_task: None,
            dialog_runtime,
            window_session_id,
            host_window,
            host,
            view_mode: persisted_view_mode,
        }
    }

    /// 有存档就用存档，没有或坏了就退回默认布局，两种降级都要让用户看见。
    fn install_layout(
        dock_area: &Entity<DockArea>,
        content: Size<Pixels>,
        state_dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(config_dir) = state_dir else {
            layout::apply_default(dock_area, content, window, cx);
            return;
        };
        let host_window = window_id(window);
        let state = match persistence::load_in(&config_dir) {
            persistence::LoadOutcome::Missing => {
                layout::apply_default(dock_area, content, window, cx);
                return;
            }
            persistence::LoadOutcome::Corrupt(reason) => {
                Self::notify_later(
                    format!("布局存档不可用，已退回默认布局（{reason}）"),
                    window,
                    cx,
                );
                layout::apply_default(dock_area, content, window, cx);
                return;
            }
            persistence::LoadOutcome::Current(state) => state,
            persistence::LoadOutcome::Stale(state) => {
                Self::ask_reset_or_keep(dock_area, window, cx);
                state
            }
        };

        let result = dock_area.update(cx, |area, cx| area.load(state, window, cx));
        if result.is_err() {
            Self::notify_later("恢复布局失败，已退回默认布局".to_string(), window, cx);
            layout::apply_default(dock_area, content, window, cx);
            return;
        }
        let registry = Registry::global(cx).clone();
        if let Some(saved) = persistence::load_tool_window_layout_in(&config_dir) {
            tool_windows::restore_layout_for(host_window, saved, &registry, cx);
        } else {
            let entries = {
                let area = dock_area.read(cx);
                tool_windows::layout_from_area(&registry, area, cx)
            };
            tool_windows::install_layout_for(host_window, entries, cx);
        }
    }

    fn ask_reset_or_keep(
        dock_area: &Entity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock_area = dock_area.clone();
        window.defer(cx, move |window, cx| {
            window.open_alert_dialog(cx, move |alert, _, cx| {
                let dock_area = dock_area.clone();
                alert
                    .icon(Icon::new(IconName::CircleAlert).text_color(cx.theme().warning))
                    .title("默认布局已经更新")
                    .description("存档的布局版本比当前程序旧。\n重置会丢弃现有布局改动，保留则继续用旧存档。")
                    .confirm()
                    .ok_text("重置为默认布局")
                    .ok_variant(ButtonVariant::Danger)
                    .cancel_text("保留旧布局")
                    .on_ok(move |_, window, cx| {
                        layout::apply_default(&dock_area, window.bounds().size, window, cx);
                        true
                    })
            });
        });
    }

    fn notify_later(message: String, window: &mut Window, cx: &mut Context<Self>) {
        let host = self_host_from_ctx(cx);
        host.log_error(&message);
        window.defer(cx, move |window, cx| {
            if let Some(host) = frame_host(cx) {
                host.notify_workspace_warning(window, cx, message);
            } else if let Some(services) = host_services(cx) {
                services.log_warn(&message);
            }
        });
    }

    pub fn schedule_save(
        &mut self,
        dock_area: &Entity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = self.host.clone();
        let dock_area = dock_area.clone();
        self._save_task = Some(cx.spawn_in(window, async move |this, window| {
            window.background_executor().timer(SAVE_DEBOUNCE).await;

            let result = this.update_in(window, |this, window, cx| {
                host.update_window_geometry(cx, window, this.host_window, this.window_session_id);
                this.save_layout(&dock_area, window, cx);
            });

            if let Err(err) = result {
                host.log_error(&format!("布局落盘任务未能执行: {err}"));
            }
        }));
    }

    fn save_layout(&mut self, dock_area: &Entity<DockArea>, window: &mut Window, cx: &mut App) {
        let Some(config_dir) = self.host.state_dir(cx, self.host_window) else {
            return;
        };
        let state = dock_area.read(cx).dump(cx);
        let layout = tool_windows::saved_snapshot_for(self.host_window, cx);
        if self.last_saved.as_ref() == Some(&state)
            && self.last_saved_layout.as_ref() == Some(&layout)
        {
            return;
        }
        self.last_saved = Some(state.clone());
        self.last_saved_layout = Some(layout.clone());
        if let Err(err) = persistence::save_in(&config_dir, &state) {
            self.host.log_error(&format!("保存布局失败: {err}"));
            self.host
                .notify_workspace_warning(window, cx, format!("布局存档写入失败：{err}"));
        }
        if let Err(err) = persistence::save_tool_window_layout_in(&config_dir, &layout) {
            self.host.log_error(&format!("保存工具窗口布局失败: {err}"));
            self.host
                .notify_workspace_warning(window, cx, format!("布局存档写入失败：{err}"));
        }
    }

    pub(crate) fn save_before_project_close(&mut self, window: &mut Window, cx: &mut App) {
        self._save_task = None;
        self.save_layout(&self.dock_area.clone(), window, cx);
    }

    pub(crate) fn enter_home(
        &mut self,
        recent_project: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.home = Some(home::HomeView::new(
            FrameHome { recent_project },
            window,
            cx,
        ));
        self.last_saved = None;
        self.last_saved_layout = None;
        self.action_popup = None;
        window.set_window_title(&home::title(cx));
        cx.notify();
    }

    pub(crate) fn leave_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.home.take().is_some() {
            window.set_window_title(&self.host.window_title(cx));
            Self::install_layout(
                &self.dock_area,
                window.bounds().size,
                self.host.state_dir(cx, self.host_window),
                window,
                cx,
            );
        }
    }

    pub fn switch_folder(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.host.clone();
        host.switch_folder(self, path, window, cx);
    }

    pub(crate) fn dispatch_host_action(
        &mut self,
        action: FrameAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = self.host.clone();
        host.invoke_action(self, action, window, cx);
    }

    pub(crate) fn reveal_tool_window(
        &mut self,
        name: PanelName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        crate::runtime::workspace::with_window_context(cx, window.window_handle(), |cx| {
            self.dock_area
                .update(cx, |area, cx| locator::reveal(area, name, window, cx));
        });
        cx.notify();
    }

    /// 竖条按钮与快捷键走同一件事：隐藏/显示对应工具窗口；同一组里的其他工具窗口自动隐藏。
    pub fn on_focus_tool_window(
        &mut self,
        action: &FocusToolWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = action.0;
        if layout::placement_of(Registry::global(cx), name).is_none() {
            return;
        }
        let decision = {
            let area = self.dock_area.read(cx);
            let shown = locator::is_shown_for(area, name, self.host_window, cx);
            dock::click_semantics(shown)
        };
        self.dock_area.update(cx, |area, cx| match decision {
            dock::Click::Hide => locator::hide(area, name, window, cx),
            dock::Click::Show => locator::reveal(area, name, window, cx),
        });
        crate::actions::state::bump(cx);
        let dock_area = self.dock_area.clone();
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    /// 打开通用动作弹层（工具窗口 `⋮` 菜单）：挂到根视图焦点上下文并按 Esc/外点关闭。
    pub fn open_action_popup(
        &mut self,
        place: Place,
        panel: Option<PanelName>,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut extra = Vec::new();
        if let Some(panel) = panel
            && place == Place::ToolwindowPopup
        {
            extra.push(PopupMenuItem::new("隐藏").action(Box::new(HideToolWindow(panel))));
        }
        let popup =
            carrier::build_place_popup(place, extra, Some(self.focus_handle.clone()), window, cx);
        let previous_focus = window.focused(cx);
        let focus_handle = popup.read(cx).focus_handle(cx);
        let dismiss = cx.subscribe_in(&popup, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_action_popup(window, cx);
            cx.notify();
        });
        focus_handle.focus(window, cx);
        self.action_popup = Some(ActionPopup {
            popup,
            origin,
            previous_focus,
            _dismiss: dismiss,
        });
    }

    pub fn close_action_popup(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(popup) = self.action_popup.take()
            && let Some(focus) = popup.previous_focus
            && !focus.contains_focused(window, cx)
        {
            window.focus(&focus, cx);
        }
    }

    pub fn on_open_toolwindow_menu(
        &mut self,
        action: &OpenToolwindowMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let anchor = cx
            .try_global::<dock::ToolwindowMenuAnchor>()
            .copied()
            .unwrap_or(dock::ToolwindowMenuAnchor { x: 320., y: 72. });
        self.open_action_popup(
            Place::ToolwindowPopup,
            Some(action.0),
            Point::new(px(anchor.x), px(anchor.y)),
            window,
            cx,
        );
        cx.notify();
    }

    pub fn on_hide_tool_window(
        &mut self,
        action: &HideToolWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dock_area.update(cx, |area, cx| {
            locator::hide(area, action.0, window, cx);
        });
        crate::actions::state::bump(cx);
        let dock_area = self.dock_area.clone();
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    pub fn on_reset_tool_window_layout(
        &mut self,
        _: &ResetToolWindowLayoutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock_area = self.dock_area.clone();
        layout::apply_default(&dock_area, window.bounds().size, window, cx);
        crate::actions::state::bump(cx);
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    pub fn on_toggle_main_menu(
        &mut self,
        _: &ToggleMainMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.expanded_menu
            .update(cx, |menu, cx| menu.toggle(window, cx));
        cx.notify();
    }

    pub fn on_toggle_settings_entry_menu(
        &mut self,
        _: &ToggleSettingsEntryMenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_entry_menu
            .update(cx, |menu, cx| menu.toggle(window, cx));
    }

    /// 切换主菜单显示模式（☰ 汉堡态 ↔ 合并到主工具栏）并落盘 `view-mode`。
    pub fn on_toggle_view_mode(
        &mut self,
        _: &ToggleViewModeAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.view_mode = match self.view_mode {
            title_bar::TitleBarMode::Merged => title_bar::TitleBarMode::Hamburger,
            _ => title_bar::TitleBarMode::Merged,
        };
        if let Some(dir) = self.host.state_dir(cx, self.host_window) {
            let value = if self.view_mode == title_bar::TitleBarMode::Merged {
                "merged"
            } else {
                "hamburger"
            };
            if let Err(error) = SettingsStore::new(dir).save_json(VIEW_MODE_KEY, &value.to_string())
            {
                crate::host::log_warn(cx, format!("保存视图模式失败: {error}"));
            }
        }
        cx.notify();
    }

    pub fn view_mode(&self) -> title_bar::TitleBarMode {
        self.view_mode
    }

    /// 打开标题栏下拉弹层：条目优先取宿主真实数据，缺失时回退中性默认模型。
    pub fn on_open_titlebar_dropdown(
        &mut self,
        action: &OpenTitleBarDropdown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = title_bar::TitleBarDropdownKind::from_key(&action.menu) else {
            return;
        };
        if matches!(
            kind,
            title_bar::TitleBarDropdownKind::Project | title_bar::TitleBarDropdownKind::Home
        ) && let Some(menu) = self.host.title_bar_project_menu(cx, self.host_window)
        {
            self.titlebar_dropdown.update(cx, |dropdown, cx| {
                dropdown.open_project(kind, menu, window, cx);
            });
            cx.notify();
            return;
        }
        let content = current_title_bar_content(cx);
        let project_name = self
            .host
            .project_name(cx, self.host_window)
            .unwrap_or_else(|| content.default_project_name.to_string());
        let mut items = self
            .host
            .title_bar_dropdown_items(cx, self.host_window, kind);
        if items.is_empty() {
            items = title_bar::default_title_bar_dropdown_items(kind, &content, &project_name);
        }
        if items.is_empty() {
            return;
        }
        self.titlebar_dropdown.update(cx, |dropdown, cx| {
            dropdown.open(kind, px(action.anchor_x), items, window, cx);
        });
        cx.notify();
    }

    pub fn on_invoke_plugin_action(
        &mut self,
        action: &InvokePluginAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = ActionId::new(action.0.clone());
        let command = ActionRegistry::global(cx).plugin_command(&id);
        if let Some(command) = command {
            let mut context = ActionContext::for_window(window, cx);
            command.execute(&mut context);
        }
    }

    pub fn on_search_everywhere(
        &mut self,
        _: &SearchEverywhereAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        Palette::open(&self.palette, window, cx);
    }

    pub fn on_goto_action(&mut self, _: &GotoAction, window: &mut Window, cx: &mut Context<Self>) {
        Palette::open_in_tab(&self.palette, SearchEverywhereTab::Actions, window, cx);
    }

    pub fn on_check_for_updates(
        &mut self,
        _: &CheckForUpdatesAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(application) = crate::host::current_application(cx) {
            crate::api::settings::ui::operations::check_for_updates_in_background(cx, &application);
        }
        crate::settings::ui::open_at(window, cx, Some("system-settings.updates"), None);
    }

    fn open_search_everywhere(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Palette::open(&self.palette, window, cx);
    }

    fn note_shift_press(&mut self, now: Instant, window: &mut Window, cx: &mut Context<Self>) {
        if self.double_shift.shift_down {
            return;
        }
        self.double_shift.shift_down = true;
        self.double_shift.shift_clean = true;
        if let Some(last) = self.double_shift.last_shift_tap.take()
            && now.duration_since(last) <= DOUBLE_SHIFT_INTERVAL
        {
            // The open dialog steals focus before the second Shift release
            // arrives, so clear the tap state before opening.
            self.double_shift.shift_down = false;
            self.double_shift.shift_clean = false;
            self.open_search_everywhere(window, cx);
        }
    }

    fn note_shift_release(&mut self, now: Instant) {
        if !self.double_shift.shift_down {
            return;
        }
        self.double_shift.shift_down = false;
        self.double_shift.last_shift_tap = self.double_shift.shift_clean.then_some(now);
        self.double_shift.shift_clean = false;
    }

    fn reset_double_shift(&mut self) {
        self.double_shift.shift_down = false;
        self.double_shift.shift_clean = false;
        self.double_shift.last_shift_tap = None;
    }

    fn plain_shift(modifiers: gpui_kit::Modifiers) -> bool {
        modifiers.shift
            && !modifiers.control
            && !modifiers.alt
            && !modifiers.platform
            && !modifiers.function
    }

    /// Double Shift: two clean Shift taps within `DOUBLE_SHIFT_INTERVAL` open Search Everywhere.
    fn on_double_shift_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = cx.background_executor().now();
        let modifiers = event.modifiers;
        if Self::plain_shift(modifiers) {
            self.note_shift_press(now, window, cx);
        } else if !modifiers.modified() {
            self.note_shift_release(now);
        } else {
            self.reset_double_shift();
        }
    }

    fn on_double_shift_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "shift" {
            let modifiers = event.keystroke.modifiers;
            if !modifiers.control && !modifiers.alt && !modifiers.platform && !modifiers.function {
                let now = cx.background_executor().now();
                self.note_shift_press(now, window, cx);
            } else {
                self.reset_double_shift();
            }
            return;
        }
        // Any other keystroke breaks the double-Shift gesture.
        self.double_shift.shift_clean = false;
        self.double_shift.last_shift_tap = None;
    }

    fn on_double_shift_key_up(
        &mut self,
        event: &gpui_kit::KeyUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "shift" {
            let now = cx.background_executor().now();
            self.note_shift_release(now);
        }
    }

    pub fn on_rename_symbol(
        &mut self,
        _: &RenameSymbolAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::RenameSymbol, window, cx);
    }

    fn on_undo_workspace_edit(
        &mut self,
        _: &UndoWorkspaceEditAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::UndoWorkspaceEdit, window, cx);
    }

    fn open_search_in_files(
        &mut self,
        replacement: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = PanelName("search");
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, panel, window, cx);
        });
        if let Some(controller) = crate::runtime::workspace::search_controller(cx, self.host_window)
        {
            controller.update(cx, |controller, cx| {
                controller.open(replacement, window, cx);
            });
        }
        let dock_area = self.dock_area.clone();
        self.schedule_save(&dock_area, window, cx);
        crate::actions::state::bump(cx);
        cx.notify();
    }

    pub fn on_find_in_path(
        &mut self,
        _: &FindInPathAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_search_in_files(false, window, cx);
    }

    pub fn on_replace_in_path(
        &mut self,
        _: &ReplaceInPathAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_search_in_files(true, window, cx);
    }

    pub fn on_show_parameter_info(
        &mut self,
        _: &ShowParameterInfoAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::ShowParameterInfo, window, cx);
    }

    pub fn on_highlight_usages(
        &mut self,
        _: &HighlightUsagesInFileAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::HighlightUsages, window, cx);
    }

    pub fn on_open_folder(
        &mut self,
        _: &OpenFolderAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::OpenFolder, window, cx);
    }

    fn on_close_project(
        &mut self,
        _: &CloseProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::CloseProject, window, cx);
    }

    pub fn on_save_all(&mut self, _: &SaveAllAction, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch_host_action(FrameAction::SaveAll, window, cx);
    }

    pub fn on_run_active(
        &mut self,
        _: &RunActiveConfigAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::RunActive, window, cx);
    }

    pub fn on_edit_run_configurations(
        &mut self,
        _: &EditRunConfigurationsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::EditRunConfigurations, window, cx);
    }

    pub fn on_stop_run(
        &mut self,
        _: &StopActiveRunAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::StopRun, window, cx);
    }

    pub fn on_run_tests(
        &mut self,
        _: &RunTestsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::RunTests, window, cx);
    }

    pub fn on_build_project(
        &mut self,
        _: &BuildProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::Build, window, cx);
    }

    pub fn on_rebuild_project(
        &mut self,
        _: &RebuildProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::Rebuild, window, cx);
    }

    pub fn on_clean_project(
        &mut self,
        _: &CleanProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::Clean, window, cx);
    }

    pub fn on_debug_active(
        &mut self,
        _: &DebugActiveAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::DebugActive, window, cx);
    }

    pub fn on_show_settings(
        &mut self,
        _: &ShowSettingsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::ShowSettings, window, cx);
    }

    pub fn on_toggle_breakpoint(
        &mut self,
        _: &ToggleLineBreakpointAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::ToggleBreakpoint, window, cx);
    }

    pub fn on_debug_continue(
        &mut self,
        _: &DebugContinueAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::DebugContinue, window, cx);
    }

    pub fn on_debug_step_over(
        &mut self,
        _: &DebugStepOverAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::DebugStepOver, window, cx);
    }

    pub fn on_debug_step_in(
        &mut self,
        _: &DebugStepInAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::DebugStepIn, window, cx);
    }

    pub fn on_debug_step_out(
        &mut self,
        _: &DebugStepOutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::DebugStepOut, window, cx);
    }

    pub fn on_show_diff(
        &mut self,
        _: &ShowDiffAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::ShowDiff, window, cx);
    }

    pub fn on_show_local_history(
        &mut self,
        _: &ShowLocalHistoryAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_host_action(FrameAction::ShowLocalHistory, window, cx);
    }
}

fn self_host_from_ctx(cx: &mut Context<Workspace>) -> Rc<dyn FrameHost> {
    frame_host(cx).unwrap_or_else(|| Rc::new(DefaultFrameHost))
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full().into_any_element();
        };
        let menu_overlay = self
            .expanded_menu
            .read(cx)
            .is_expanded()
            .then(|| self.expanded_menu.clone().into_any_element());
        let content = current_title_bar_content(cx);
        let project_name = self
            .host
            .project_name(cx, self.host_window)
            .unwrap_or_else(|| content.default_project_name.to_string());
        let run_configuration = self.host.title_bar_run_configuration(cx, self.host_window);
        let project = title_bar::TitleBarProject {
            name: project_name.as_str(),
            branch: content.default_branch,
            profile: content.default_profile,
            run_configuration: run_configuration
                .as_deref()
                .unwrap_or(content.default_run_configuration),
        };
        let running = self.host.is_running(cx, self.host_window);
        let bar = theme.active.title_bar.clone();
        let params = if self.home.is_some() {
            crate::design::home_gradient_params(&bar, bar.gradient_height)
        } else {
            crate::design::open_gradient_params(&bar, bar.gradient_height)
        };
        let gradient = self.remembered_gradient(params, cx);
        let trust = if self.home.is_none() {
            self.host.project_trust(cx, self.host_window)
        } else {
            None
        };
        let mut title_bar_disabled = self.host.title_bar_disabled(cx, self.host_window);
        if trust.is_some_and(|trust| !trust.trusted) {
            title_bar_disabled = title_bar_disabled
                .with(title_bar::TitleBarControl::Run)
                .with(title_bar::TitleBarControl::Debug);
        }
        let body = if let Some(home) = &self.home {
            home::render(home, &theme, cx)
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .when_some(trust.filter(|trust| !trust.trusted), |this, trust| {
                    this.child(self.restricted_banner(trust.chinese, cx))
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_row()
                        .child(rail::left_rail(
                            &self.dock_area,
                            &self.rail_more_menu,
                            window,
                            cx,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .pt(DOCK_TOP_INSET)
                                .child(self.dock_area.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(theme.active.stripe.width - RIGHT_RAIL_WIDTH_ADJUST)
                                .child(rail::right_rail(
                                    &self.dock_area,
                                    &self.rail_more_menu,
                                    window,
                                    cx,
                                )),
                        ),
                )
                .child(self.project_status_bar(trust, cx, &theme.active.chrome))
                .into_any_element()
        };
        div()
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_double_shift_key_down))
            .on_key_up(cx.listener(Self::on_double_shift_key_up))
            .on_modifiers_changed(cx.listener(Self::on_double_shift_modifiers))
            .on_action(cx.listener(Self::on_search_everywhere))
            .on_action(cx.listener(|this, action: &SearchInTab, window, cx| {
                Palette::open_in_tab(&this.palette, action.0, window, cx);
            }))
            .on_action(cx.listener(Self::on_check_for_updates))
            .on_action(cx.listener(Self::on_focus_tool_window))
            .on_action(cx.listener(Self::on_open_toolwindow_menu))
            .on_action(cx.listener(Self::on_hide_tool_window))
            .on_action(cx.listener(Self::on_reset_tool_window_layout))
            .on_action(cx.listener(Self::on_goto_action))
            .on_action(cx.listener(Self::on_rename_symbol))
            .on_action(cx.listener(Self::on_undo_workspace_edit))
            .on_action(cx.listener(Self::on_find_in_path))
            .on_action(cx.listener(Self::on_replace_in_path))
            .on_action(cx.listener(Self::on_show_parameter_info))
            .on_action(cx.listener(Self::on_highlight_usages))
            .on_action(cx.listener(Self::on_open_folder))
            .on_action(cx.listener(Self::on_close_project))
            .on_action(cx.listener(Self::on_save_all))
            .on_action(cx.listener(Self::on_run_active))
            .on_action(
                cx.listener(|frame, _: &title_bar::RunFromWidget, window, cx| {
                    frame.host.clone().invoke_title_bar_run_action(
                        frame,
                        FrameAction::RunActive,
                        window,
                        cx,
                    );
                }),
            )
            .on_action(
                cx.listener(|frame, _: &title_bar::DebugFromWidget, window, cx| {
                    frame.host.clone().invoke_title_bar_run_action(
                        frame,
                        FrameAction::DebugActive,
                        window,
                        cx,
                    );
                }),
            )
            .on_action(cx.listener(Self::on_stop_run))
            .on_action(cx.listener(Self::on_run_tests))
            .on_action(cx.listener(Self::on_build_project))
            .on_action(cx.listener(Self::on_rebuild_project))
            .on_action(cx.listener(Self::on_clean_project))
            .on_action(cx.listener(Self::on_debug_active))
            .on_action(cx.listener(Self::on_show_settings))
            .on_action(cx.listener(|frame, _: &ShowPluginsAction, window, cx| {
                home::plugins(frame, window, cx);
            }))
            .on_action(cx.listener(Self::on_toggle_settings_entry_menu))
            .on_action(cx.listener(Self::on_toggle_breakpoint))
            .on_action(cx.listener(Self::on_debug_continue))
            .on_action(cx.listener(Self::on_debug_step_over))
            .on_action(cx.listener(Self::on_debug_step_in))
            .on_action(cx.listener(Self::on_debug_step_out))
            .on_action(cx.listener(Self::on_show_diff))
            .on_action(cx.listener(Self::on_show_local_history))
            .on_action(cx.listener(Self::on_toggle_main_menu))
            .on_action(cx.listener(Self::on_toggle_view_mode))
            .on_action(cx.listener(Self::on_open_titlebar_dropdown))
            .on_action(cx.listener(Self::on_invoke_plugin_action))
            .on_drag_move::<dnd::ToolWindowDrag>(move |event, _, cx| {
                dnd::clear_stale_feedback(cx, event.event.position);
            })
            .on_drop::<dnd::ToolWindowDrag>(move |_, _, cx| {
                dnd::clear_feedback(cx);
            })
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(bar.background)
            .child(
                img(gradient)
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(params.left_width + params.right_width)
                    .h(params.bar_height)
                    .object_fit(ObjectFit::Fill),
            )
            .child(title_bar::title_bar_with_actions(
                self.home.is_none().then_some(project),
                self.view_mode,
                self.app_menu_bar.clone(),
                Some(self.merged_menu_bar.clone()),
                menu_overlay,
                title_bar::TitleBarState {
                    maximized: window.is_maximized(),
                    running,
                    focus: Some(&self.titlebar_focus),
                    disabled: title_bar_disabled,
                },
                run_configuration.is_some(),
                cx,
            ))
            .child(body)
            .child(self.dialog_runtime.clone())
            .child(self.settings_entry_menu.clone())
            .child(self.titlebar_dropdown.clone())
            .child(self.rail_more_menu.clone())
            .when_some(self.action_popup.as_ref(), |this, popup| {
                this.child(deferred(
                    anchored()
                        .position(popup.origin)
                        .snap_to_window_with_margin(px(8.))
                        .child(
                            div()
                                .id("workspace-action-popup")
                                .test_support()
                                .occlude()
                                .child(popup.popup.clone()),
                        ),
                ))
            })
            .when_some(dnd::region_highlight(cx), |this, highlight| {
                this.child(highlight)
            })
            .when_some(dnd::tooltip(cx), |this, tooltip| this.child(tooltip))
            .into_any_element()
    }
}
