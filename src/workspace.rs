//! 根视图：把标题栏、边缘竖条、停靠区、状态栏拼成一个窗口，并负责布局存档的读写时机。
//!
//! 布局内容本身在 `dock::layout`，存档细节在 `dock::persistence`，这里只管
//! "什么时候读、什么时候写、读坏了怎么办"。

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dock::{DockArea, DockAreaState, DockEvent, DockSkin};
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{ActiveTheme, Icon, IconName, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Hsla, Image, InteractiveElement as _,
    IntoElement, ObjectFit, ParentElement as _, Pixels, ReadGlobal as _, Render, Size, Styled as _,
    StyledImage as _, Subscription, Task, Window, anchored, deferred, div, img, px,
};

use crate::action::{expanded_menu::ExpandedMenu, palette};
use crate::chrome;
use crate::dock::{self, layout, persistence, tool_windows};
use crate::plugin::Registry;
use crate::settings_entry_menu::SettingsEntryMenu;

/// 布局变化后等多久落盘：拖拽过程中会连续触发，没必要每次写文件。
const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// 主停靠区的标识与版本。版本改动见 CONVENTIONS.md §5。
const DOCK_AREA_ID: &str = "keyide-main";

struct CachedGradient {
    background: Hsla,
    center: Hsla,
    right_width: Pixels,
    fade_height: Pixels,
    left_width: Pixels,
    image: Arc<Image>,
}

/// 通用动作弹层（工具窗口 `⋮` / 插件菜单载体）：一个隶属于根视图的 PopupMenu + 锚点。
pub(crate) struct ActionPopup {
    pub(crate) popup: Entity<gpui_kit::component::menu::PopupMenu>,
    pub(crate) origin: gpui_kit::Point<Pixels>,
    pub(crate) previous_focus: Option<FocusHandle>,
    pub(crate) _dismiss: Subscription,
}

pub struct Workspace {
    /// 根节点自己的焦点位。`Window::dispatch_action` 从**当前焦点节点**往上冒泡，
    /// 没有焦点时只走 dispatch tree 的根，挂在后代的 `on_action` 一律收不到；
    /// 建窗时若窗口没有焦点就落在这里，竖条和快捷键才有稳定的落点。
    pub(crate) focus_handle: FocusHandle,
    pub(crate) dock_area: Entity<DockArea>,
    /// 常驻菜单栏的载体。内容不在这里算——`action::carrier::install_bar` 把
    /// `tree(Place::MainMenu)` 投影进 kit 的快照并建条，之后由 `carrier::watch` 订阅
    /// `action::state` 的版本号重算；dock 的 `LayoutChanged` 是首个生产 bump 点
    /// （工具窗口开合会改面板集合，菜单快照得跟上）。
    app_menu_bar: Entity<AppMenuBar>,
    /// 汉堡展开的顶部菜单（`ExpandableMenu`）：点 ☰ 后盖在标题栏 headerContent 上，
    /// 自动打开第一组菜单，关闭后通知 `Workspace` 重画回汉堡态。
    pub(crate) expanded_menu: Entity<ExpandedMenu>,
    /// 设置入口弹出菜单（P7.4）：点标题栏齿轮先弹出 IDEA 式菜单（`设置…` 等），
    /// 面板由 `deferred(anchored)` 挂在本窗口最上层。
    pub(crate) settings_entry_menu: Entity<SettingsEntryMenu>,
    /// 命令面板宿主（12·2）。平时不出现在树上，`GotoAction` 落下来才以对话框内容挂上。
    pub(crate) palette: Entity<palette::Palette>,
    last_saved: Option<DockAreaState>,
    last_saved_layout: Option<Vec<tool_windows::SavedToolWindowState>>,
    /// 根背景渐变图按令牌缓存，窗口拖动重绘时不重新生成 697×300 PNG。
    gradient_cache: Option<CachedGradient>,
    /// 当前打开的动作弹层（工具窗 `⋮` 菜单等）；由根视图 deferred/anchored 挂到最上层。
    pub(crate) action_popup: Option<ActionPopup>,
    /// 只为保活：Task 一旦 drop 就取消，防抖保存必须活得比这次渲染久。
    _save_task: Option<Task<()>>,
    /// 通用对话框宿主（INF-P1.5c）：消费平台 DialogService 并在本窗口呈现 AlertDialog。
    dialog_runtime: Entity<keyide_ui::dialogs::DialogRuntime>,
    /// 平台窗口会话 id（INF-P2.1a）：绑定工程/几何并随重启恢复。
    pub(crate) window_session_id: Option<keyide_platform::window_sessions::WindowId>,
    /// 本窗口独立工作区运行时（INF-P2.1b）：工程/会话实体/窗口会话均按窗口隔离。
    pub(crate) runtime: Entity<crate::workspace_runtime::WorkspaceRuntime>,
}

impl Workspace {
    /// 本窗口独立工作区运行时（测试/多窗口诊断入口查询）。
    #[cfg(test)]
    pub(crate) fn runtime_entity(&self) -> Entity<crate::workspace_runtime::WorkspaceRuntime> {
        self.runtime.clone()
    }

    pub(crate) fn project(&self, cx: &App) -> Option<keyide_platform::Project> {
        Some(self.runtime.read(cx).project())
    }

    pub(crate) fn session(&self, cx: &App) -> crate::workspace_session::WorkspaceSession {
        self.runtime.read(cx).session.clone()
    }

    pub(crate) fn application(&self, cx: &App) -> keyide_platform::Application {
        self.runtime.read(cx).application()
    }

    /// 本窗口布局真源的显式键（`keyide_ui::tool_windows::dock`）。
    pub(crate) fn layout_window_id(&self, cx: &App) -> keyide_platform::ui::host::HostWindowId {
        crate::workspace_runtime::layout_window_id(&self.runtime.read(cx).handle)
    }

    fn state_dir(&self, cx: &App) -> std::path::PathBuf {
        self.runtime.read(cx).project().state_dir().to_path_buf()
    }
    fn remembered_gradient(&mut self, bar: &keyide_ui::design::TitleBar, cx: &App) -> Arc<Image> {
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
        let params = keyide_ui::design::open_gradient_params(bar, bar.gradient_height);
        let image = Arc::new(keyide_ui::design::current_title_bar_gradient(cx, params));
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
        let runtime = crate::workspace_runtime::acquire_runtime_for_window(cx, window);
        let window_handle = window.window_handle();
        crate::workspace_runtime::register_window(cx, window_handle, &runtime);
        let window_session = crate::window_sessions::attach_window(window, &runtime, cx);
        let window_session_id = window_session.as_ref().map(|binding| binding.window_id);
        let restored_geometry = window_session
            .as_ref()
            .and_then(|binding| binding.restored_geometry);
        let application = runtime.read(cx).application();
        let session = runtime.read(cx).session.clone();
        cx.observe_window_bounds(window, {
            let application = application.clone();
            move |_, window, _cx| {
                if let Some(window_id) = window_session_id {
                    crate::window_sessions::update_geometry(&application, window_id, window);
                }
            }
        })
        .detach();
        cx.observe_window_activation(window, {
            let runtime = runtime.clone();
            move |_, window, cx| {
                if window.is_window_active() {
                    crate::workspace_runtime::activate_window_runtime(cx, window_handle, &runtime);
                }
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
        // （IDEA 没有这个东西，开合一律走边缘竖条，PLAN §2.1）。× 要不要按 hover 补回来，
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
        // P8.3：IDEA 2026.3 的底栏横跨左右工具窗下方；开关为运行时布局选项，不进入持久化。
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
            let runtime = runtime.clone();
            move |_, cx| {
                let application = runtime.read(cx).application();
                crate::extension_host_runtime::shutdown_all(cx);
                crate::window_sessions::persist(&application);
                let state = dock_area.read(cx).dump(cx);
                let layout = tool_windows::saved_snapshot_for(
                    crate::workspace_runtime::layout_window_id(&runtime.read(cx).handle),
                    cx,
                );
                let config_dir = runtime.read(cx).project().state_dir().to_path_buf();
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

        let state_dir = runtime.read(cx).project().state_dir().to_path_buf();
        Self::install_layout(&dock_area, content, state_dir, &runtime, window, cx);
        Self::restore_project_session(&runtime, window, cx);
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
        cx.observe(&session.editor, |_, _, cx| cx.notify()).detach();
        cx.observe(&session.vcs, |_, _, cx| cx.notify()).detach();
        // 标题栏运行态按钮跟随 RunRuntime 状态刷新。
        cx.observe(&session.run, |_, _, cx| cx.notify()).detach();
        // 状态栏任务区跟随 TaskStatusRuntime 刷新。
        cx.observe(&session.task_status, |_, _, cx| cx.notify())
            .detach();

        // 命令面板只建不渲染：`Palette::open` 时才作为对话框内容挂上来。
        let palette = cx.new(|cx| palette::Palette::new(window, cx));
        let dialog_service = (*application.dialogs()).clone();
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
            runtime,
        }
    }

    /// 从当前工程会话恢复文件树选中项与编辑器标签/最近文件。
    pub(crate) fn restore_project_session(
        runtime: &Entity<crate::workspace_runtime::WorkspaceRuntime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (project, session) = {
            let runtime = runtime.read(cx);
            (runtime.project(), runtime.session.clone())
        };
        session
            .tree
            .update(cx, |tree, cx| tree.restore_session(&project, cx));
        session
            .editor
            .update(cx, |editor, cx| editor.restore_session(window, cx));
    }

    /// 有存档就用存档，没有或坏了就退回默认布局，两种降级都要让用户看见。
    ///
    /// `content` 是默认布局算占比用的尺寸，理由见 `layout::apply_default`。
    fn install_layout(
        dock_area: &Entity<DockArea>,
        content: Size<Pixels>,
        state_dir: std::path::PathBuf,
        runtime: &Entity<crate::workspace_runtime::WorkspaceRuntime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let config_dir = state_dir;
        let layout_window_id = crate::workspace_runtime::layout_window_id(&runtime.read(cx).handle);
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
            tool_windows::restore_layout_for(layout_window_id, saved, &registry, cx);
        } else {
            let entries = {
                let area = dock_area.read(cx);
                tool_windows::layout_from_area(&registry, area, cx)
            };
            tool_windows::install_layout_for(layout_window_id, entries, cx);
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

    pub(crate) fn schedule_save(
        &mut self,
        dock_area: &Entity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let application = self.application(cx);
        let window_id = self.window_session_id;
        let dock_area = dock_area.clone();
        self._save_task = Some(cx.spawn_in(window, async move |this, window| {
            window.background_executor().timer(SAVE_DEBOUNCE).await;

            // 写盘放在 update_in 里：失败时手上正好有 `&mut Window`，
            // 能把坏消息直接推到通知层，不用为此多存一份窗口句柄。
            let result = this.update_in(window, |this, window, cx| {
                if let Some(window_id) = window_id {
                    crate::window_sessions::update_geometry(&application, window_id, window);
                }
                let layout_window_id = this.layout_window_id(cx);
                let state = dock_area.read(cx).dump(cx);
                let layout = tool_windows::saved_snapshot_for(layout_window_id, cx);
                if this.last_saved.as_ref() == Some(&state)
                    && this.last_saved_layout.as_ref() == Some(&layout)
                {
                    return;
                }
                this.last_saved = Some(state.clone());
                this.last_saved_layout = Some(layout.clone());
                let config_dir = this.state_dir(cx);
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
        let Some(theme) = keyide_ui::design::current_ide_theme(cx) else {
            return div().size_full().into_any_element();
        };
        let menu_overlay = self
            .expanded_menu
            .read(cx)
            .is_expanded()
            .then(|| self.expanded_menu.clone().into_any_element());
        let content = keyide_ui::design::current_title_bar_content(cx);
        // 展示名取本窗口工程作用域；无工程名时退回产品提供的占位默认值。
        let project_name = self
            .project(cx)
            .map(|project| project.name().to_string())
            .unwrap_or_else(|| content.default_project_name.to_string());
        let project = chrome::title_bar::TitleBarProject {
            name: project_name.as_str(),
            branch: content.default_branch,
            profile: content.default_profile,
            run_configuration: content.default_run_configuration,
        };
        let running = self.session(cx).run.read(cx).is_running();
        // 竖条贴在窗口边缘、停靠区之外，这才对得上 IDEA：竖条永远在，收起的是它旁边的工具窗口。
        let bar = theme.active.title_bar.clone();
        let gradient = self.remembered_gradient(&bar, cx);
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
            .child(chrome::status_bar::status_bar(
                cx,
                crate::workspace_runtime::host_window_id(window),
            ))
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
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tool_window_tests;
