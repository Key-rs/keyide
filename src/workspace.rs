//! 根视图：把标题栏、边缘竖条、停靠区、状态栏拼成一个窗口，并负责布局存档的读写时机。
//!
//! 布局内容本身在 `dock::layout`，存档细节在 `dock::persistence`，这里只管
//! "什么时候读、什么时候写、读坏了怎么办"。

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::PathPromptOptions;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dock::{DockArea, DockAreaState, DockEvent, DockSkin};
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{ActiveTheme, Icon, IconName, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, DismissEvent, Entity, FocusHandle, Focusable as _, Hsla, Image,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Pixels, ReadGlobal as _,
    Render, Size, Styled as _, StyledImage as _, Subscription, Task, Window, anchored, deferred,
    div, img, point, px,
};

use crate::action::{
    ActionContext, ActionId, ActionRegistry, InvokePluginAction, Place,
    expanded_menu::ExpandedMenu, palette,
};
use crate::build_actions::{BuildProjectAction, CleanProjectAction, RebuildProjectAction};
use crate::chrome;
use crate::chrome::title_bar::ToggleMainMenu;
use crate::debug_actions::{
    DebugActiveAction, DebugContinueAction, DebugStepInAction, DebugStepOutAction,
    DebugStepOverAction, ToggleLineBreakpointAction,
};
use crate::dock::{self, HideToolWindow, layout, locator, persistence, tool_windows};
use crate::plugin::Registry;
use crate::run_actions::{RunActiveConfigAction, StopActiveRunAction};
use crate::settings_actions::{ShowSettingsAction, ToggleSettingsEntryMenuAction};
use crate::settings_entry_menu::SettingsEntryMenu;
use crate::test_actions::RunTestsAction;
use crate::vcs_actions::ShowDiffAction;
use crate::workspace_actions::{OpenFolderAction, SaveAllAction, ShowLocalHistoryAction};
use keyide_platform::external_system::BuildAction;

/// 布局变化后等多久落盘：拖拽过程中会连续触发，没必要每次写文件。
const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// 主停靠区的标识与版本。版本改动见 CONVENTIONS.md §5。
const DOCK_AREA_ID: &str = "keyide-main";

/// 标题栏占位数据：工程模型（CLion 工程名、git 分支、运行配置）还没有数据源，
/// 先按真值图 `user-9c8b5e67.png` 的文字常量做视觉对齐（PLAN §2.1）。
const TITLE_PROJECT: chrome::title_bar::TitleBarProject<'static> =
    chrome::title_bar::TitleBarProject {
        name: "keyide",
        branch: "main",
        profile: "dev",
        run_configuration: "Run keyide",
    };

struct CachedGradient {
    background: Hsla,
    center: Hsla,
    right_width: Pixels,
    fade_height: Pixels,
    left_width: Pixels,
    image: Arc<Image>,
}

/// 通用动作弹层（工具窗口 `⋮` / 插件菜单载体）：一个隶属于根视图的 PopupMenu + 锚点。
struct ActionPopup {
    popup: Entity<gpui_kit::component::menu::PopupMenu>,
    origin: gpui_kit::Point<Pixels>,
    previous_focus: Option<FocusHandle>,
    _dismiss: Subscription,
}

pub struct Workspace {
    /// 根节点自己的焦点位。`Window::dispatch_action` 从**当前焦点节点**往上冒泡，
    /// 没有焦点时只走 dispatch tree 的根，挂在后代的 `on_action` 一律收不到；
    /// 建窗时若窗口没有焦点就落在这里，竖条和快捷键才有稳定的落点。
    focus_handle: FocusHandle,
    dock_area: Entity<DockArea>,
    /// 常驻菜单栏的载体。内容不在这里算——`action::carrier::install_bar` 把
    /// `tree(Place::MainMenu)` 投影进 kit 的快照并建条，之后由 `carrier::watch` 订阅
    /// `action::state` 的版本号重算；dock 的 `LayoutChanged` 是首个生产 bump 点
    /// （工具窗口开合会改面板集合，菜单快照得跟上）。
    app_menu_bar: Entity<AppMenuBar>,
    /// 汉堡展开的顶部菜单（`ExpandableMenu`）：点 ☰ 后盖在标题栏 headerContent 上，
    /// 自动打开第一组菜单，关闭后通知 `Workspace` 重画回汉堡态。
    expanded_menu: Entity<ExpandedMenu>,
    /// 设置入口弹出菜单（P7.4）：点标题栏齿轮先弹出 CLion 式菜单（`设置…` 等），
    /// 面板由 `deferred(anchored)` 挂在本窗口最上层。
    settings_entry_menu: Entity<SettingsEntryMenu>,
    /// 命令面板宿主（12·2）。平时不出现在树上，`GotoAction` 落下来才以对话框内容挂上。
    palette: Entity<palette::Palette>,
    last_saved: Option<DockAreaState>,
    last_saved_layout: Option<Vec<tool_windows::SavedToolWindowState>>,
    /// 根背景渐变图按令牌缓存，窗口拖动重绘时不重新生成 697×300 PNG。
    gradient_cache: Option<CachedGradient>,
    /// 当前打开的动作弹层（工具窗 `⋮` 菜单等）；由根视图 deferred/anchored 挂到最上层。
    action_popup: Option<ActionPopup>,
    /// 只为保活：Task 一旦 drop 就取消，防抖保存必须活得比这次渲染久。
    _save_task: Option<Task<()>>,
    /// 通用对话框宿主（INF-P1.5c）：消费平台 DialogService 并在本窗口呈现 AlertDialog。
    dialog_runtime: Entity<keyide_ui::dialogs::DialogRuntime>,
    /// 平台窗口会话 id（INF-P2.1a）：绑定工程/几何并随重启恢复。
    window_session_id: Option<keyide_platform::window_sessions::WindowId>,
}

impl Workspace {
    fn remembered_gradient(&mut self, bar: &crate::theme::TitleBar) -> Arc<Image> {
        let cache_hit = self.gradient_cache.as_ref().filter(|cache| {
            cache.background == bar.background
                && cache.center == bar.open_gradient
                && cache.right_width == bar.gradient_width
                && cache.fade_height == bar.gradient_height
                && cache.left_width == bar.open_gradient_left
        });
        if let Some(cache) = cache_hit {
            return cache.image.clone();
        }
        let image = Arc::new(crate::theme::gradient::image(
            bar.background,
            bar.open_gradient,
            bar.gradient_width,
            bar.gradient_height,
            bar.gradient_height,
            bar.open_gradient_left,
        ));
        self.gradient_cache = Some(CachedGradient {
            background: bar.background,
            center: bar.open_gradient,
            right_width: bar.gradient_width,
            fade_height: bar.gradient_height,
            left_width: bar.open_gradient_left,
            image: image.clone(),
        });
        image
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let window_session = crate::window_sessions::attach_window(window, cx);
        let window_session_id = window_session.as_ref().map(|binding| binding.window_id);
        let restored_geometry = window_session
            .as_ref()
            .and_then(|binding| binding.restored_geometry);
        cx.observe_window_bounds(window, move |_, window, cx| {
            if let Some(window_id) = window_session_id {
                crate::window_sessions::update_geometry(window_id, window, cx);
            }
        })
        .detach();
        // 皮肤手工装配而不用 `DockSkin::dock_area`：那个便捷入口把库自己的 `DockSkin` 直接当
        // 渲染器装上，没留包一层的位置，而面板头那条带必须换掉（见 `dock::skin`）。
        // `DockSkin::new` 要 `DockArea` 自己的弱句柄，所以这圈舞只能在这一步跳。
        //
        // 先前的两条开关在这里一起删掉，不是漏了：`close_button_visible` 的唯一读点是
        // `tab_panel.rs:651`，`toggle_button_visible` 的读点是 `dock_toggle_button`，只被
        // `render_title`（:451）和 `render_tabs`（:562）调——全在接管后不再走的那条路径里。
        // 也就是说自绘的这条带本来就不画 ×，也不画 gpui-kit 自加的"收起相邻停靠区"箭头
        // （CLion 没有这个东西，开合一律走边缘竖条，PLAN §2.1）。× 要不要按 hover 补回来，
        // 记在 PLAN 的缺口里，等有出处再做。
        let mut dock_skin = None;
        let dock_area = cx.new(|cx| {
            let skin = DockSkin::new(cx);
            dock_skin = Some(skin.clone());
            // 渲染器要问"这个组落在哪块区域"才能定底线画不画，而强句柄这时候还不存在，
            // 只能在这里取自身弱句柄一并递进去（见 `dock::skin::KeyideDock`）。
            let weak = cx.weak_entity();
            DockArea::new(DOCK_AREA_ID, Some(persistence::LAYOUT_VERSION), window, cx)
                .with_renderer(Rc::new(dock::skin::KeyideDock::new(skin, weak)))
        });
        // 本应用有自己的竖条按钮开关工具窗口；关闭的底栏不再保留 29px 折叠条。
        if let Some(skin) = dock_skin {
            skin.set_collapsed_tab_bar_visible(false, cx);
        }
        // P8.3：CLion 2026.3 的底栏横跨左右工具窗下方；开关为运行时布局选项，不进入持久化。
        dock_area.update(cx, |area, cx| area.set_bottom_dock_spans_sides(true, cx));

        cx.subscribe_in(
            &dock_area,
            window,
            |this, dock_area, event: &DockEvent, window, cx| {
                if matches!(event, DockEvent::LayoutChanged) {
                    if crate::debug_log::enabled() {
                        let area = dock_area.read(cx);
                        crate::debug_log!(
                            "layout changed left_open={} bottom_open={} right_open={} bounds={:?}",
                            area.is_dock_open(gpui_kit::component::dock::DockPlacement::Left),
                            area.is_dock_open(gpui_kit::component::dock::DockPlacement::Bottom),
                            area.is_dock_open(gpui_kit::component::dock::DockPlacement::Right),
                            area.bounds()
                        );
                    }
                    this.schedule_save(dock_area, window, cx);
                    // 竖条按钮的选中态要看侧栏实际开合与当前标签，布局一变就得重画。
                    cx.notify();
                    // 布局变了，动作状态跟着变：版本号 +1，`carrier::watch` 的观察者回调重算菜单快照。
                    crate::action::state::bump(cx);
                }
            },
        )
        .detach();

        cx.on_app_quit({
            let dock_area = dock_area.clone();
            move |_, cx| {
                crate::window_sessions::persist(cx);
                let state = dock_area.read(cx).dump(cx);
                let layout = tool_windows::saved_snapshot(cx);
                let config_dir = Self::state_dir(cx);
                cx.background_executor().spawn(async move {
                    if let Err(err) = persistence::save_in(&config_dir, &state) {
                        crate::debug_log::error(format!("退出前保存布局失败: {err}"));
                    }
                    if let Err(err) = persistence::save_tool_window_layout_in(&config_dir, &layout)
                    {
                        crate::debug_log::error(format!("退出前保存工具窗口布局失败: {err}"));
                    }
                })
            }
        })
        .detach();

        // 默认窗口尺寸只能在建窗之后落：Windows 建窗时 `window_bounds` 不参与（见 `app::default_size`）。
        // 已有窗口会话几何时先恢复其尺寸与布局分数，否则用默认客户区；已经一样就不重复 resize。
        let default_content = crate::app::default_size();
        let content = restored_geometry
            .as_ref()
            .and_then(crate::window_sessions::restored_size)
            .unwrap_or(default_content);
        if window.bounds().size != content {
            window.resize(content);
        }
        // 原生窗口标题按已安装产品显示名（标题栏本身是自绘的，品牌由 ProductState 注入）。
        window.set_window_title(crate::product::current(cx).display_name);

        Self::install_layout(&dock_area, content, window, cx);
        Self::restore_project_session(window, cx);
        // 装载布局时停靠区可能已经把焦点交给某块面板；只有窗口空着才补上根焦点。
        if window.focused(cx).is_none() {
            window.focus(&focus_handle, cx);
        }

        // 常驻菜单栏在建窗时就灌一次：内容全部现算（`action::tree::tree`），此处只负责
        // 把快照交给 kit。`cx` 这里虽是 `Context<Self>`，`Context` 有到 `App` 的 deref_mut，
        // 故直接递下去，不为它改 `install_bar` 的签名。
        let app_menu_bar = crate::action::carrier::install_bar(cx);
        // 订阅 `action::state`：之后谁 bump，快照就重算一次（订阅随窗口活，丢了等于不重算）。
        crate::action::carrier::watch(cx, &app_menu_bar).detach();

        // 汉堡展开的菜单读同一份 `GlobalState::app_menus()` 快照；它自己收起时要让根视图
        // 重画（否则标题栏还挂着覆盖层），所以挂一条 observe。
        let expanded_menu = ExpandedMenu::new(cx);
        cx.observe(&expanded_menu, |_, _, cx| cx.notify()).detach();
        let settings_entry_menu = cx.new(SettingsEntryMenu::new);
        cx.observe(&settings_entry_menu, |_, _, cx| cx.notify())
            .detach();
        // 状态栏左侧读活动文件/VCS 分支：这两个运行时变化时重画根视图。
        if let Some(editor) = crate::workspace_session::editor(cx) {
            cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        }
        if let Some(vcs) = crate::workspace_session::vcs(cx) {
            cx.observe(&vcs, |_, _, cx| cx.notify()).detach();
        }
        // 标题栏运行态按钮跟随 RunRuntime 状态刷新。
        if let Some(run) = crate::workspace_session::run(cx) {
            cx.observe(&run, |_, _, cx| cx.notify()).detach();
        }
        // 状态栏任务区跟随 TaskStatusRuntime 刷新。
        if let Some(tasks) = crate::workspace_session::task_status(cx) {
            cx.observe(&tasks, |_, _, cx| cx.notify()).detach();
        }

        // 命令面板只建不渲染：`Palette::open` 时才作为对话框内容挂上来。
        let palette = cx.new(|cx| palette::Palette::new(window, cx));
        let dialog_service = crate::kernel::application(cx)
            .map(|application| (*application.dialogs()).clone())
            .unwrap_or_default();
        let dialog_runtime = cx.new(|cx| {
            keyide_ui::dialogs::DialogRuntime::new(
                dialog_service,
                Some(Rc::new(crate::dialogs::handle_outcome)),
                cx,
            )
        });

        Self {
            focus_handle,
            dock_area,
            app_menu_bar,
            expanded_menu,
            settings_entry_menu,
            palette,
            last_saved: None,
            last_saved_layout: None,
            gradient_cache: None,
            action_popup: None,
            _save_task: None,
            dialog_runtime,
            window_session_id,
        }
    }

    fn config_dir(cx: &App) -> std::path::PathBuf {
        crate::kernel::application(cx)
            .map(|application| application.config_dir().to_path_buf())
            .unwrap_or_else(keyide_platform::paths::config_dir)
    }

    /// 工程会话状态目录：有工程时用 `config/projects/<project-id>`；无内核时退回应用配置根。
    fn state_dir(cx: &App) -> std::path::PathBuf {
        crate::kernel::project(cx)
            .map(|project| project.state_dir().to_path_buf())
            .unwrap_or_else(|| Self::config_dir(cx))
    }

    /// 从当前工程会话恢复文件树选中项与编辑器标签/最近文件。
    fn restore_project_session(window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = crate::kernel::project(cx).cloned() else {
            return;
        };
        if let Some(tree) = crate::workspace_session::tree(cx) {
            tree.update(cx, |tree, cx| tree.restore_session(&project, cx));
        }
        if let Some(editor) = crate::workspace_session::editor(cx) {
            editor.update(cx, |editor, cx| editor.restore_session(window, cx));
        }
    }

    /// 有存档就用存档，没有或坏了就退回默认布局，两种降级都要让用户看见。
    ///
    /// `content` 是默认布局算占比用的尺寸，理由见 `layout::apply_default`。
    fn install_layout(
        dock_area: &Entity<DockArea>,
        content: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let config_dir = Self::state_dir(cx);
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
                // 旧数据先照常加载，再问要不要重置；用户选"保留"就不动它（CONVENTIONS.md §5）。
                Self::ask_reset_or_keep(dock_area, window, cx);
                state
            }
        };

        let result = dock_area.update(cx, |area, cx| area.load(state, window, cx));
        if result.is_err() {
            // `load` 中途失败会留下半套布局，重建一遍是唯一可靠的恢复手段。
            Self::notify_later("恢复布局失败，已退回默认布局".to_string(), window, cx);
            layout::apply_default(dock_area, content, window, cx);
            return;
        }
        let registry = Registry::global(cx).clone();
        if let Some(saved) = persistence::load_tool_window_layout_in(&config_dir) {
            tool_windows::restore_layout(saved, &registry, cx);
        } else {
            let entries = {
                let area = dock_area.read(cx);
                tool_windows::layout_from_area(&registry, area, cx)
            };
            tool_windows::install_layout(entries, cx);
        }
    }

    /// 存档版本比程序旧时的二选一。默认按钮是危险操作，所以用 `Danger` 样式。
    fn ask_reset_or_keep(
        dock_area: &Entity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock_area = dock_area.clone();
        Self::defer(window, cx, move |window, cx| {
            window.open_alert_dialog(cx, move |alert, _, cx| {
                // 构建闭包是 `Fn`：浮层重建时它会再跑一遍，所以每次都要递一份新的句柄。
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
                        // 这里不递默认尺寸：用户点这个按钮时窗口早就落定了，实测值就是该用的值。
                        layout::apply_default(&dock_area, window.bounds().size, window, cx);
                        true
                    })
            });
        });
    }

    /// 通知层的降级提示。
    fn notify_later(message: String, window: &mut Window, cx: &mut Context<Self>) {
        crate::debug_log::warn(message.clone());
        Self::defer(window, cx, move |window, cx| {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                message,
            );
        });
    }

    /// 浮层要排到首帧之后：`open_window` 是在本视图构造完之后才装上 Root 的，
    /// 构造期直接开对话框或通知会撞上缺失 Root 的断言。
    fn defer(
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Window, &mut App) + 'static,
    ) {
        window.defer(cx, f);
    }

    /// 竖条按钮与快捷键走同一件事：隐藏/显示对应工具窗口；同一组里的其他工具窗口自动隐藏。
    fn on_focus_tool_window(
        &mut self,
        action: &dock::FocusToolWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = action.0;
        if layout::placement_of(Registry::global(cx), name).is_none() {
            return;
        }
        let decision = {
            let area = self.dock_area.read(cx);
            let shown = locator::is_shown(area, name, cx);
            crate::debug_log!(
                "FocusToolWindow name={} shown={} focused={:?}",
                name.0,
                shown,
                window.focused(cx).map(|handle| format!("{handle:?}"))
            );
            dock::click_semantics(shown)
        };
        self.dock_area.update(cx, |area, cx| match decision {
            dock::Click::Hide => locator::hide(area, name, window, cx),
            dock::Click::Show => locator::reveal(area, name, window, cx),
        });
        crate::action::state::bump(cx);
        let dock_area = self.dock_area.clone();
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    /// 打开通用动作弹层（工具窗口 `⋮` 菜单）：挂到根视图焦点上下文并按 Esc/外点关闭。
    fn open_action_popup(
        &mut self,
        place: Place,
        panel: Option<crate::plugin::PanelName>,
        origin: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::component::menu::PopupMenuItem;
        let mut extra = Vec::new();
        if let Some(panel) = panel
            && place == Place::ToolwindowPopup
        {
            extra.push(PopupMenuItem::new("隐藏").action(Box::new(HideToolWindow(panel))));
        }
        let popup = crate::action::carrier::build_place_popup(
            place,
            extra,
            Some(self.focus_handle.clone()),
            window,
            cx,
        );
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

    fn close_action_popup(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(popup) = self.action_popup.take()
            && let Some(focus) = popup.previous_focus
            && !focus.contains_focused(window, cx)
        {
            window.focus(&focus, cx);
        }
    }

    fn on_open_toolwindow_menu(
        &mut self,
        action: &dock::OpenToolwindowMenu,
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
            point(px(anchor.x), px(anchor.y)),
            window,
            cx,
        );
        cx.notify();
    }

    fn on_hide_tool_window(
        &mut self,
        action: &HideToolWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dock_area.update(cx, |area, cx| {
            locator::hide(area, action.0, window, cx);
        });
        crate::action::state::bump(cx);
        let dock_area = self.dock_area.clone();
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    fn on_reset_tool_window_layout(
        &mut self,
        _: &dock::ResetToolWindowLayoutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock_area = self.dock_area.clone();
        layout::apply_default(&dock_area, window.bounds().size, window, cx);
        crate::action::state::bump(cx);
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    /// 点标题栏 ☰：切换展开菜单（第一组菜单会自动打开，见 `ExpandedMenu::toggle`）。
    fn on_toggle_main_menu(
        &mut self,
        _: &ToggleMainMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.expanded_menu
            .update(cx, |menu, cx| menu.toggle(window, cx));
        cx.notify();
    }

    /// 插件动作入口：按 id 取平台命令贡献，用产品适配的 `ActionContext` 执行。
    fn on_invoke_plugin_action(
        &mut self,
        action: &InvokePluginAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = ActionId::new(action.0.clone());
        let command = ActionRegistry::global(cx).plugin_command(&id);
        if let Some(command) = command {
            let mut context = ActionContext::new(cx);
            command.execute(&mut context);
        }
    }

    /// 命令面板入口：`GotoAction` 不驮数据，落下来就开面板。
    fn on_goto_action(
        &mut self,
        _: &palette::GotoAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        palette::Palette::open(&self.palette, window, cx);
    }

    /// `Shift+F6`：对活动编辑器光标处符号启动重命名弹层。
    fn on_rename_symbol(
        &mut self,
        _: &crate::editor_actions::RenameSymbolAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = crate::workspace_session::editor(cx) else {
            return;
        };
        editor.update(cx, |session, cx| {
            session.begin_rename(window, cx);
        });
    }

    /// `Ctrl+P`：请求并显示当前光标处的参数信息。
    fn on_show_parameter_info(
        &mut self,
        _: &crate::editor_actions::ShowParameterInfoAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = crate::workspace_session::editor(cx) else {
            return;
        };
        editor.update(cx, |session, cx| session.request_signature_help(cx));
    }

    /// `Ctrl+Shift+F7`：在文件中高亮当前符号的全部用法。
    fn on_highlight_usages(
        &mut self,
        _: &crate::editor_actions::HighlightUsagesInFileAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = crate::workspace_session::editor(cx) else {
            return;
        };
        editor.update(cx, |session, cx| session.request_document_highlights(cx));
    }

    /// `文件 → 打开(O)…`：弹出原生文件夹选择器，选中后切换工程根目录。
    fn on_open_folder(
        &mut self,
        _: &OpenFolderAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let has_dirty = crate::workspace_session::editor(cx)
            .map(|editor| editor.read(cx).has_dirty())
            .unwrap_or(false)
            || crate::kernel::project(cx)
                .is_some_and(|project| project.documents().has_unsaved_changes());
        if has_dirty {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                "有未保存的更改，请先保存后再打开其他文件夹",
            );
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("打开".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = this.update_in(cx, |this, window, cx| {
                            this.switch_folder(&path, window, cx);
                        });
                    }
                }
                Ok(Err(err)) => {
                    let _ = this.update_in(cx, |_, window, cx| {
                        crate::notifications::warning(
                            window,
                            cx,
                            keyide_platform::notifications::WORKSPACE_GROUP,
                            format!("无法打开文件夹选择器：{err}"),
                        );
                    });
                }
                _ => {}
            }
        })
        .detach();
    }

    /// `文件 → 全部保存(S)` / `Ctrl+S`：把所有脏文档写回磁盘，失败逐条通知。
    fn on_save_all(&mut self, _: &SaveAllAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(vfs) = crate::kernel::project(cx).map(|project| project.vfs().clone()) else {
            return;
        };
        let Some(editor) = crate::workspace_session::editor(cx) else {
            return;
        };
        let results = editor.update(cx, |session, cx| session.save_all(&vfs, cx));
        let saved_any = results.iter().any(Result::is_ok);
        let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
        if !failures.is_empty() {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                format!("保存失败：{}", failures.join("；")),
            );
        }
        if saved_any && let Some(vcs) = crate::workspace_session::vcs(cx) {
            vcs.update(cx, |vcs, cx| vcs.refresh(cx));
        }
    }

    /// 切换到新文件夹工程：建 Project、替换内核全局、旧工程 dispose、持久化 last-folder、重置会话。
    fn switch_folder(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(application) = crate::kernel::application(cx).cloned() else {
            return;
        };
        let project = match application.open_folder(path) {
            Ok(project) => project,
            Err(err) => {
                crate::notifications::warning(
                    window,
                    cx,
                    keyide_platform::notifications::WORKSPACE_GROUP,
                    format!("打开文件夹失败：{err}"),
                );
                return;
            }
        };
        let Some(root) = project.root().map(Path::to_path_buf) else {
            return;
        };
        if let Some(editor) = crate::workspace_session::editor(cx) {
            editor.update(cx, |editor, cx| {
                editor.save_session(cx);
                editor.clear(cx);
            });
        }
        crate::kernel::replace_project(cx, project.clone());
        crate::window_sessions::rebind_project(self.window_session_id, window, cx);
        crate::app::remember_last_folder(&application, &root);
        if let Some(language) = crate::workspace_session::language(cx) {
            language.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(index) = crate::workspace_session::index(cx) {
            index.update(cx, |index, cx| {
                index.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(tree) = crate::workspace_session::tree(cx) {
            tree.update(cx, |tree, cx| tree.open_folder(&root, &project, cx));
        }
        if let Some(import) = crate::workspace_session::import(cx) {
            import.update(cx, |import, cx| {
                import.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(build) = crate::workspace_session::build(cx) {
            build.update(cx, |build, cx| {
                build.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(run) = crate::workspace_session::run(cx) {
            run.update(cx, |run, cx| {
                run.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(debug) = crate::workspace_session::debug(cx) {
            debug.update(cx, |debug, cx| {
                debug.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(vcs) = crate::workspace_session::vcs(cx) {
            vcs.update(cx, |vcs, cx| {
                vcs.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(tests) = crate::workspace_session::tests(cx) {
            tests.update(cx, |tests, cx| {
                tests.open_project(Some(root.clone()), &project, cx);
            });
        }
        if let Some(terminal) = crate::workspace_session::terminal(cx) {
            terminal.update(cx, |terminal, cx| {
                terminal.open_project(Some(root.clone()), cx);
            });
        }
        // 旧标签清空后焦点可能落在已丢弃的编辑器上；先把焦点收回工作区根，
        // 再由会话恢复决定是否聚焦新工程的标签。
        window.focus(&self.focus_handle, cx);
        Self::restore_project_session(window, cx);
        crate::action::state::bump(cx);
        cx.notify();
    }

    /// 运行活动配置：启动失败提示原因，随后把 Run 面板显示出来看控制台。
    fn on_run_active(
        &mut self,
        _: &RunActiveConfigAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let error = crate::workspace_session::run(cx)
            .and_then(|run| run.update(cx, |run, cx| run.start_active(cx).err()));
        if let Some(error) = error {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::RUN_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("run"), window, cx);
        });
        cx.notify();
    }

    fn on_stop_run(&mut self, _: &StopActiveRunAction, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(run) = crate::workspace_session::run(cx) {
            run.update(cx, |run, cx| run.stop(cx));
        }
        if let Some(tests) = crate::workspace_session::tests(cx) {
            tests.update(cx, |tests, cx| tests.cancel(cx));
        }
    }

    /// 运行全部测试：结果写入 Run 控制台并显示 Run 面板；无 runner/无套件/已有运行进程时通知原因。
    fn on_run_tests(&mut self, _: &RunTestsAction, window: &mut Window, cx: &mut Context<Self>) {
        let error = match crate::workspace_session::tests(cx) {
            Some(tests) => tests.update(cx, |tests, cx| tests.run_tests(cx).err()),
            None => Some("测试运行时未装配".to_string()),
        };
        if let Some(error) = error {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::TEST_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("run"), window, cx);
        });
        cx.notify();
    }

    /// 构建/重新构建/清理当前目标：结果写入平台构建服务与 Build 面板。
    fn on_build_project(
        &mut self,
        _: &BuildProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_build_action(BuildAction::Build, window, cx);
    }

    fn on_rebuild_project(
        &mut self,
        _: &RebuildProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_build_action(BuildAction::Rebuild, window, cx);
    }

    fn on_clean_project(
        &mut self,
        _: &CleanProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_build_action(BuildAction::Clean, window, cx);
    }

    fn run_build_action(
        &mut self,
        action: BuildAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = crate::kernel::project(cx).cloned();
        let result = match (project, crate::workspace_session::build(cx)) {
            (Some(project), Some(build)) => {
                build.update(cx, |runtime, cx| runtime.run_action(&project, action, cx))
            }
            (_, None) => Err("构建运行时未装配".to_string()),
            (None, _) => Err("当前没有打开的工程".to_string()),
        };
        if let Some(error) = result.err() {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::BUILD_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("build"), window, cx);
        });
        cx.notify();
    }

    /// 调试活动运行配置：无配置/启动失败提示，并把 Debug 面板显示出来。
    fn on_debug_active(
        &mut self,
        _: &DebugActiveAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let config = crate::workspace_session::run(cx)
            .and_then(|run| run.read(cx).active_configuration().cloned());
        let error = match (crate::workspace_session::debug(cx), config) {
            (Some(debug), Some(config)) => {
                debug.update(cx, |debug, cx| debug.start_debug(&config, cx).err())
            }
            (_, None) => Some("当前工程没有可用于调试的运行配置".to_string()),
            _ => Some("调试运行时未装配".to_string()),
        };
        if let Some(error) = error {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::DEBUG_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("debug"), window, cx);
        });
        cx.notify();
    }

    /// 打开设置对话框（命令面板/菜单 `ShowSettings`、`Ctrl+Alt+S` 直接进入）。
    fn on_show_settings(
        &mut self,
        _: &ShowSettingsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        crate::settings::open(window, cx);
    }

    /// 点标题栏齿轮：先弹出 CLion 式设置入口菜单（`设置…` 再打开设置窗口）。
    fn on_toggle_settings_entry_menu(
        &mut self,
        _: &ToggleSettingsEntryMenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_entry_menu
            .update(cx, |menu, cx| menu.toggle(window, cx));
    }

    /// Ctrl+F8：在活动编辑器光标行切换断点并持久化，同时显示 Debug 面板。
    fn on_toggle_breakpoint(
        &mut self,
        _: &ToggleLineBreakpointAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let location = crate::workspace_session::editor(cx)
            .and_then(|editor| editor.read(cx).active_cursor_location(cx));
        if let Some((path, line)) = location
            && let Some(debug) = crate::workspace_session::debug(cx)
        {
            debug.update(cx, |debug, cx| debug.toggle_breakpoint(&path, line, cx));
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("debug"), window, cx);
        });
        cx.notify();
    }

    fn on_debug_continue(
        &mut self,
        _: &DebugContinueAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(debug) = crate::workspace_session::debug(cx) {
            debug.update(cx, |debug, cx| debug.resume(cx));
        }
    }

    fn on_debug_step_over(
        &mut self,
        _: &DebugStepOverAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(debug) = crate::workspace_session::debug(cx) {
            debug.update(cx, |debug, cx| debug.step_over(cx));
        }
    }

    fn on_debug_step_in(&mut self, _: &DebugStepInAction, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(debug) = crate::workspace_session::debug(cx) {
            debug.update(cx, |debug, cx| debug.step_in(cx));
        }
    }

    fn on_debug_step_out(
        &mut self,
        _: &DebugStepOutAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(debug) = crate::workspace_session::debug(cx) {
            debug.update(cx, |debug, cx| debug.step_out(cx));
        }
    }

    /// 在提交面板选中文件后显示差异面板。
    fn on_show_diff(&mut self, _: &ShowDiffAction, window: &mut Window, cx: &mut Context<Self>) {
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("diff"), window, cx);
        });
        cx.notify();
    }

    /// `File > 本地历史记录(U)`：打开本地历史窗口，优先显示当前活动文件的历史，
    /// 没有活动文件时显示工程最近更改。
    fn on_show_local_history(
        &mut self,
        _: &ShowLocalHistoryAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scope = crate::workspace_session::editor(cx)
            .and_then(|editor| {
                editor.read(cx).active_tab().map(|tab| {
                    crate::local_history::LocalHistoryScope::File(tab.path().to_path_buf())
                })
            })
            .unwrap_or(crate::local_history::LocalHistoryScope::Project);
        crate::local_history::open(scope, window, cx);
    }

    fn schedule_save(
        &mut self,
        dock_area: &Entity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock_area = dock_area.clone();
        self._save_task = Some(cx.spawn_in(window, async move |this, window| {
            window.background_executor().timer(SAVE_DEBOUNCE).await;

            // 写盘放在 update_in 里：失败时手上正好有 `&mut Window`，
            // 能把坏消息直接推到通知层，不用为此多存一份窗口句柄。
            let result = this.update_in(window, |this, window, cx| {
                if let Some(window_id) = this.window_session_id {
                    crate::window_sessions::update_geometry(window_id, window, cx);
                }
                let state = dock_area.read(cx).dump(cx);
                let layout = tool_windows::saved_snapshot(cx);
                if this.last_saved.as_ref() == Some(&state)
                    && this.last_saved_layout.as_ref() == Some(&layout)
                {
                    return;
                }
                this.last_saved = Some(state.clone());
                this.last_saved_layout = Some(layout.clone());
                let config_dir = Self::state_dir(cx);
                if let Err(err) = persistence::save_in(&config_dir, &state) {
                    crate::debug_log::error(format!("保存布局失败: {err}"));
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::WORKSPACE_GROUP,
                        format!("布局存档写入失败：{err}"),
                    );
                }
                if let Err(err) = persistence::save_tool_window_layout_in(&config_dir, &layout) {
                    crate::debug_log::error(format!("保存工具窗口布局失败: {err}"));
                }
            });

            // 只有实体随窗口一起释放才会失败：那时既没地方弹通知，也没人看得见。
            if let Err(err) = result {
                crate::debug_log::error(format!("布局落盘任务未能执行: {err}"));
            }
        }));
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu_overlay = self
            .expanded_menu
            .read(cx)
            .is_expanded()
            .then(|| self.expanded_menu.clone().into_any_element());
        // 展示名取当前工程作用域；无内核时退回真值常量。值仍是 keyide，外观不变。
        let project_name = crate::kernel::project(cx)
            .map(|project| project.name().to_string())
            .unwrap_or_else(|| TITLE_PROJECT.name.to_string());
        let project = chrome::title_bar::TitleBarProject {
            name: project_name.as_str(),
            ..TITLE_PROJECT
        };
        let running =
            crate::workspace_session::run(cx).is_some_and(|run| run.read(cx).is_running());
        // 竖条贴在窗口边缘、停靠区之外，这才对得上 CLion：竖条永远在，收起的是它旁边的工具窗口。
        let bar = crate::theme::title_bar(cx);
        let gradient = self.remembered_gradient(bar);
        div()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_focus_tool_window))
            .on_action(cx.listener(Self::on_open_toolwindow_menu))
            .on_action(cx.listener(Self::on_hide_tool_window))
            .on_action(cx.listener(Self::on_reset_tool_window_layout))
            .on_action(cx.listener(Self::on_goto_action))
            .on_action(cx.listener(Self::on_rename_symbol))
            .on_action(cx.listener(Self::on_show_parameter_info))
            .on_action(cx.listener(Self::on_highlight_usages))
            .on_action(cx.listener(Self::on_open_folder))
            .on_action(cx.listener(Self::on_save_all))
            .on_action(cx.listener(Self::on_run_active))
            .on_action(cx.listener(Self::on_stop_run))
            .on_action(cx.listener(Self::on_run_tests))
            .on_action(cx.listener(Self::on_build_project))
            .on_action(cx.listener(Self::on_rebuild_project))
            .on_action(cx.listener(Self::on_clean_project))
            .on_action(cx.listener(Self::on_debug_active))
            .on_action(cx.listener(Self::on_show_settings))
            .on_action(cx.listener(Self::on_toggle_settings_entry_menu))
            .on_action(cx.listener(Self::on_toggle_breakpoint))
            .on_action(cx.listener(Self::on_debug_continue))
            .on_action(cx.listener(Self::on_debug_step_over))
            .on_action(cx.listener(Self::on_debug_step_in))
            .on_action(cx.listener(Self::on_debug_step_out))
            .on_action(cx.listener(Self::on_show_diff))
            .on_action(cx.listener(Self::on_show_local_history))
            .on_action(cx.listener(Self::on_toggle_main_menu))
            .on_action(cx.listener(Self::on_invoke_plugin_action))
            .on_drag_move::<crate::dock::dnd::ToolWindowDrag>(move |event, _, cx| {
                crate::dock::dnd::clear_stale_feedback(cx, event.event.position);
            })
            .on_drop::<crate::dock::dnd::ToolWindowDrag>(move |_, _, cx| {
                crate::dock::dnd::clear_feedback(cx);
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
                    .w(bar.open_gradient_left + bar.gradient_width)
                    .h(bar.gradient_height)
                    .object_fit(ObjectFit::Fill),
            )
            .child(chrome::title_bar::title_bar(
                Some(project),
                chrome::title_bar::TitleBarMode::Hamburger,
                self.app_menu_bar.clone(),
                menu_overlay,
                window.is_maximized(),
                running,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(chrome::rail::left_rail(&self.dock_area, window, cx))
                    .child(div().flex_1().min_w_0().child(self.dock_area.clone()))
                    .child(chrome::rail::right_rail(&self.dock_area, window, cx)),
            )
            .child(chrome::status_bar::status_bar(cx))
            .child(self.dialog_runtime.clone())
            .child(self.settings_entry_menu.clone())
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
            .when_some(crate::dock::dnd::region_highlight(cx), |this, highlight| {
                this.child(highlight)
            })
            .when_some(crate::dock::dnd::tooltip(cx), |this, tooltip| {
                this.child(tooltip)
            })
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tool_window_tests;
