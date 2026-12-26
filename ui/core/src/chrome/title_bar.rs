//! 标题栏：三态（汉堡 `ShowMode.TOOLBAR` / 合并 `TOOLBAR_WITH_MENU` / Home 无工程）+ 左端
//! Islands 渐变 + 自绘窗口按钮。窗口装饰，不参与停靠布局（PLAN §2.1、§2.5 第 16 档）。
//!
//! 尺寸、颜色与渐变参数来自通用主题令牌快照；品牌/图标 key/文案来自产品安装的
//! `ProductBrand`/`TitleBarContent`，本文件不硬编码产品数据。
//! ☰ 的点击派发 [`ToggleMainMenu`]，由 `Workspace` 消费并切换 `action::expanded_menu`
//! 的展开菜单覆盖层；`menu_overlay` 挂上时左簇隐藏、右簇留在 60% 遮罩下（平台 ExpandableMenu）。

pub mod dropdown;
mod widgets;

use crate::design::{current_ide_theme, current_title_bar_content};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Action, AnyElement, App, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, div,
};

pub use crate::actions::builtin::ToggleMainMenu;
pub use dropdown::{
    TitleBarDropdown, TitleBarDropdownEvent, TitleBarDropdownItem, TitleBarDropdownKind,
    TitleBarProjectEntry, TitleBarProjectMenu, default_title_bar_dropdown_items,
    fallback_dropdown_items,
};

/// 标题栏的三态。`project == None` 时强制按 [`TitleBarMode::Home`] 画。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBarMode {
    /// 设置项「主菜单 = 隐藏至汉堡按钮」（IDEA 默认）；工程/分支 widget 跟在汉堡右侧。
    Hamburger,
    /// 设置项「主菜单 = 显示合并到主工具栏」；12 个菜单标题占左簇，工程/分支 widget 不画。
    Merged,
    /// 无工程：logo → 汉堡 → 房子 + `IntelliJ IDEA Home ▾`；右簇只有搜索/设置/窗口按钮。
    Home,
}

/// 标题栏中具备交互状态的控件（IDEA-SHELL-01；含仅在运行态出现的停止与 Home 组合框）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleBarControl {
    Menu,
    Project,
    Branch,
    Home,
    Profile,
    RunConfig,
    Build,
    Run,
    Debug,
    Stop,
    More,
    NewChat,
    NewChatMenu,
    Search,
    Settings,
}

impl TitleBarControl {
    /// 全部控件（稳定顺序与 Tab 顺序一致；`TitleBarFocus` 索引按此排列）。
    pub const ALL: [TitleBarControl; 15] = [
        TitleBarControl::Menu,
        TitleBarControl::Project,
        TitleBarControl::Branch,
        TitleBarControl::Home,
        TitleBarControl::Profile,
        TitleBarControl::RunConfig,
        TitleBarControl::Build,
        TitleBarControl::Run,
        TitleBarControl::Debug,
        TitleBarControl::Stop,
        TitleBarControl::More,
        TitleBarControl::NewChat,
        TitleBarControl::NewChatMenu,
        TitleBarControl::Search,
        TitleBarControl::Settings,
    ];

    /// 控件元素 id（`TestWindowExt::find` 与动作派发使用同一 id）。
    pub fn id(self) -> &'static str {
        match self {
            TitleBarControl::Menu => "titlebar-menu",
            TitleBarControl::Project => "titlebar-project",
            TitleBarControl::Branch => "titlebar-branch",
            TitleBarControl::Home => "titlebar-home",
            TitleBarControl::Profile => "titlebar-profile",
            TitleBarControl::RunConfig => "titlebar-run-config",
            TitleBarControl::Build => "titlebar-build",
            TitleBarControl::Run => "titlebar-run",
            TitleBarControl::Debug => "titlebar-debug",
            TitleBarControl::Stop => "titlebar-stop",
            TitleBarControl::More => "titlebar-more",
            TitleBarControl::NewChat => "titlebar-new-chat",
            TitleBarControl::NewChatMenu => "titlebar-new-chat-menu",
            TitleBarControl::Search => "titlebar-search",
            TitleBarControl::Settings => "titlebar-settings",
        }
    }

    /// 可访问名称（随控件自身/图标提示一致）。
    pub fn label(self) -> &'static str {
        match self {
            TitleBarControl::Menu => "主菜单",
            TitleBarControl::Project => "工程选择器",
            TitleBarControl::Branch => "分支选择器",
            TitleBarControl::Home => "主页菜单",
            TitleBarControl::Profile => "配置选择器",
            TitleBarControl::RunConfig => "运行配置选择器",
            TitleBarControl::Build => "构建",
            TitleBarControl::Run => "运行",
            TitleBarControl::Debug => "调试",
            TitleBarControl::Stop => "停止",
            TitleBarControl::More => "更多",
            TitleBarControl::NewChat => "新建会话",
            TitleBarControl::NewChatMenu => "新建会话选项",
            TitleBarControl::Search => "搜索",
            TitleBarControl::Settings => "设置",
        }
    }

    const fn index(self) -> usize {
        match self {
            TitleBarControl::Menu => 0,
            TitleBarControl::Project => 1,
            TitleBarControl::Branch => 2,
            TitleBarControl::Home => 3,
            TitleBarControl::Profile => 4,
            TitleBarControl::RunConfig => 5,
            TitleBarControl::Build => 6,
            TitleBarControl::Run => 7,
            TitleBarControl::Debug => 8,
            TitleBarControl::Stop => 9,
            TitleBarControl::More => 10,
            TitleBarControl::NewChat => 11,
            TitleBarControl::NewChatMenu => 12,
            TitleBarControl::Search => 13,
            TitleBarControl::Settings => 14,
        }
    }
}

/// 标题栏控件的焦点句柄集：每控件独立 `FocusHandle`（Tab 可达 + focus-visible 环）。
/// 由窗口（Workspace）持有并跨帧复用，保证键盘焦点身份稳定。
pub struct TitleBarFocus {
    handles: [FocusHandle; 15],
}

impl TitleBarFocus {
    pub fn new(cx: &App) -> Self {
        let handles = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
        Self { handles }
    }

    pub fn handle(&self, control: TitleBarControl) -> FocusHandle {
        self.handles[control.index()].clone()
    }
}

/// 标题栏控件禁用位集（真实禁用态：阻断点击/键盘激活、退出 Tab 顺序、`a11y_disabled`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TitleBarDisabled(u16);

impl TitleBarDisabled {
    pub fn none() -> Self {
        Self(0)
    }

    pub fn with(self, control: TitleBarControl) -> Self {
        Self(self.0 | (1 << control.index()))
    }

    pub fn contains(self, control: TitleBarControl) -> bool {
        self.0 & (1 << control.index()) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// 标题栏动态状态（最大化/运行态/焦点句柄/禁用位集）。
#[derive(Clone, Copy)]
pub struct TitleBarState<'a> {
    pub maximized: bool,
    pub running: bool,
    pub focus: Option<&'a TitleBarFocus>,
    pub disabled: TitleBarDisabled,
}

impl Default for TitleBarState<'_> {
    fn default() -> Self {
        Self {
            maximized: false,
            running: false,
            focus: None,
            disabled: TitleBarDisabled::none(),
        }
    }
}

/// 标题栏工具按钮/组合框的统一状态矩阵（IDEA-SHELL-01）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBarControlState {
    Default,
    Hover,
    Active,
    Focus,
    Disabled,
}

/// 状态解析结果：背景/前景/焦点描边/不透明度与可交互语义（全部取标题栏令牌）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleBarControlStyle {
    pub background: Option<Hsla>,
    pub foreground: Hsla,
    pub border: Option<Hsla>,
    pub opacity: f32,
    pub interactive: bool,
}

/// 把标题栏控件状态映射到标题栏令牌；不硬编码颜色。
pub fn control_state_style(
    bar: &crate::design::TitleBar,
    state: TitleBarControlState,
) -> TitleBarControlStyle {
    match state {
        TitleBarControlState::Default => TitleBarControlStyle {
            background: None,
            foreground: bar.icon,
            border: None,
            opacity: 1.0,
            interactive: true,
        },
        TitleBarControlState::Hover => TitleBarControlStyle {
            background: Some(bar.hover),
            foreground: bar.icon,
            border: None,
            opacity: 1.0,
            interactive: true,
        },
        TitleBarControlState::Active => TitleBarControlStyle {
            background: Some(bar.pressed),
            foreground: bar.foreground,
            border: Some(bar.pressed),
            opacity: 1.0,
            interactive: true,
        },
        TitleBarControlState::Focus => TitleBarControlStyle {
            background: None,
            foreground: bar.foreground,
            border: Some(bar.foreground),
            opacity: 1.0,
            interactive: true,
        },
        TitleBarControlState::Disabled => TitleBarControlStyle {
            background: None,
            foreground: bar.icon,
            border: None,
            opacity: 0.4,
            interactive: false,
        },
    }
}

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = run, no_json)]
pub(crate) struct RunFromWidget;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub(crate) struct DebugFromWidget;

/// Project and widget labels supplied by the workbench.
#[derive(Clone, Copy, Debug)]
pub struct TitleBarProject<'a> {
    pub name: &'a str,
    pub branch: &'a str,
    pub profile: &'a str,
    pub run_configuration: &'a str,
}

/// 画一整条标题栏。`menu_bar` 只在 [`TitleBarMode::Merged`] 挂到树上；`menu_overlay` 是汉堡
/// 展开态（`ExpandableMenu`）的覆盖层，从 logo 右侧 44 起盖满 headerContent，挂上时隐藏汉堡与
/// 左簇工具控件、保留右簇在遮罩下（平台 ExpandableMenu 覆盖 headerContent 的同一形状）。
pub fn title_bar(
    project: Option<TitleBarProject<'_>>,
    mode: TitleBarMode,
    menu_bar: Entity<AppMenuBar>,
    menu_overlay: Option<AnyElement>,
    maximized: bool,
    running: bool,
    cx: &App,
) -> AnyElement {
    title_bar_with_state(
        project,
        mode,
        menu_bar,
        None,
        menu_overlay,
        TitleBarState {
            maximized,
            running,
            ..TitleBarState::default()
        },
        cx,
    )
}

/// 带显式状态（焦点句柄集 + 禁用位集）绘制标题栏；Workspace 持有 `TitleBarFocus`
/// 以保证焦点身份跨帧稳定，未提供时按次创建中性句柄（点击路径仍可用）。
/// `merged_menu` 为 `Some` 时合并态使用自绘像素菜单条（12 组标题 + 自绘弹出菜单），
/// 为 `None` 时退回 gpui-kit `AppMenuBar`（兼容不带合并菜单实体的纯标题栏测试）。
pub fn title_bar_with_state(
    project: Option<TitleBarProject<'_>>,
    mode: TitleBarMode,
    menu_bar: Entity<AppMenuBar>,
    merged_menu: Option<Entity<crate::actions::expanded_menu::ExpandedMenu>>,
    menu_overlay: Option<AnyElement>,
    state: TitleBarState<'_>,
    cx: &App,
) -> AnyElement {
    title_bar_with_actions(
        project,
        mode,
        menu_bar,
        merged_menu,
        menu_overlay,
        state,
        false,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn title_bar_with_actions(
    project: Option<TitleBarProject<'_>>,
    mode: TitleBarMode,
    menu_bar: Entity<AppMenuBar>,
    merged_menu: Option<Entity<crate::actions::expanded_menu::ExpandedMenu>>,
    menu_overlay: Option<AnyElement>,
    state: TitleBarState<'_>,
    workspace_actions: bool,
    cx: &App,
) -> AnyElement {
    let Some(theme) = current_ide_theme(cx) else {
        return div().size_full().into_any_element();
    };
    let bar = &theme.active.title_bar;
    let chrome = &theme.active.chrome;
    let product = crate::host::current_product_brand(cx).unwrap_or_default();
    let content = current_title_bar_content(cx);
    let height = chrome.title_bar_height;
    let home = project.is_none();
    let mode = if home { TitleBarMode::Home } else { mode };
    let expanded = menu_overlay.is_some();
    let overlay_left = bar.logo_inset + bar.logo_size + bar.header_gap;
    let owned_focus = state.focus.is_none().then(|| TitleBarFocus::new(cx));
    let focus = state
        .focus
        .or(owned_focus.as_ref())
        .expect("title bar focus handles are always available");
    let ctx = widgets::WidgetCtx {
        bar,
        content: &content,
        focus,
        disabled: state.disabled,
        workspace_actions,
        cx,
    };

    TitleBar::new()
        .window_controls(false)
        .relative()
        .h(height)
        .pl_0()
        .border_b_0()
        .bg(Hsla::transparent_black())
        .child(
            // 绝对定位吃满 `#title-bar`（TitleBar 被我们设成 relative）：菜单栏内容再宽也不会把
            // #bar 撑出窗口，合并态下右簇与窗口按钮仍贴右边；超出部分由 overflow_hidden 裁掉。
            div()
                .id("keyide-title-bar")
                .test_support()
                .absolute()
                .left_0()
                .top_0()
                .size_full()
                .min_w_0()
                .flex()
                .items_center()
                .overflow_hidden()
                .child(
                    div()
                        .id("titlebar-logo")
                        .test_support()
                        .ml(bar.logo_inset)
                        .flex_none()
                        .child(widgets::logo(product.logo.unwrap_or(&[]), bar.logo_size)),
                )
                .when(mode == TitleBarMode::Merged, |this| {
                    this.child(
                        div()
                            .id("keyide-title-bar-menu")
                            .test_support()
                            .ml(bar.header_gap)
                            .w_0()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .h_full()
                            .child(match merged_menu {
                                Some(merged) => merged.into_any_element(),
                                None => menu_bar.into_any_element(),
                            }),
                    )
                    .child(right_cluster(
                        ctx,
                        project,
                        home,
                        state.maximized,
                        state.running,
                        expanded || mode == TitleBarMode::Merged,
                    ))
                })
                .when(mode != TitleBarMode::Merged, |this| {
                    this.when(!expanded, |this| {
                        this.child(div().ml(bar.header_gap).child(widgets::hamburger(ctx)))
                            .child(
                                div()
                                    .ml(bar.toolbar_inset_left)
                                    .h_full()
                                    .pt(bar.toolbar_top_pad)
                                    .flex()
                                    .items_center()
                                    .when(home, |this| {
                                        this.child(widgets::home_combo(ctx, &product.home_title))
                                    })
                                    .when(!home, |this| {
                                        this.when_some(project, |this, project| {
                                            this.child(widgets::project_combo(ctx, project.name))
                                                .child(div().ml(bar.combo_gap).child(
                                                    widgets::branch_combo(ctx, project.branch),
                                                ))
                                        })
                                    }),
                            )
                    })
                    .child(div().flex_1())
                    .child(right_cluster(
                        ctx,
                        project,
                        home,
                        state.maximized,
                        state.running,
                        expanded,
                    ))
                })
                .when_some(menu_overlay, |this, overlay| {
                    this.child(
                        div()
                            .absolute()
                            .top_0()
                            .left(overlay_left)
                            .right_0()
                            .h_full()
                            .child(overlay),
                    )
                }),
        )
        .into_any_element()
}

/// 右侧工具组。打开工程：`dev ▾` → 运行配置 ▾ → 构建/运行/调试/⋮ → 新建会话分裂按钮 →
/// 搜索 → 设置 → 窗口按钮；Home：只有搜索/设置/窗口按钮（AI 图标按用户裁定暂缓）。
///
/// 汉堡展开态（`expanded`，`ExpandableMenu`）：平台在展开时隐藏「新建会话」整组，
/// 右簇整体右移让出菜单条宽度，右侧控件留在 60% 遮罩下可见。
fn right_cluster(
    ctx: widgets::WidgetCtx<'_>,
    project: Option<TitleBarProject<'_>>,
    home: bool,
    maximized: bool,
    running: bool,
    expanded: bool,
) -> impl IntoElement {
    let bar = ctx.bar;
    let cx = ctx.cx;
    let plugin_toolbar: Vec<_> = crate::actions::carrier::toolbar_items(cx)
        .into_iter()
        .map(|item| div().ml(bar.button_gap).child(item))
        .collect();
    div()
        .id("keyide-title-bar-right")
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .h_full()
        .child(
            div()
                .h_full()
                .pt(bar.toolbar_top_pad)
                .flex()
                .items_center()
                .when(!home, |this| {
                    this.when_some(project, |this, project| {
                        this.child(widgets::profile_combo(ctx, project.profile))
                            .child(
                                div().ml(bar.profile_gap).child(widgets::run_config_combo(
                                    ctx,
                                    project.run_configuration,
                                )),
                            )
                    })
                    .child(div().ml(bar.button_gap).child(widgets::build_button(ctx)))
                    .child(
                        div()
                            .ml(bar.button_gap)
                            .child(widgets::run_button(ctx, running)),
                    )
                    .when(running, |this| {
                        this.child(div().ml(bar.button_gap).child(widgets::debug_button(ctx)))
                            .child(div().ml(bar.button_gap).child(widgets::stop_button(ctx)))
                    })
                    .when(!running, |this| {
                        this.child(div().ml(bar.button_gap).child(widgets::debug_button(ctx)))
                    })
                    .child(div().ml(bar.button_gap).child(widgets::more_button(ctx)))
                    .children(plugin_toolbar)
                    .when(!expanded, |this| {
                        this.child(
                            div()
                                .ml(bar.run_newchat_gap)
                                .child(widgets::new_chat_button(
                                    ctx,
                                    current_title_bar_content(cx).new_chat_title,
                                )),
                        )
                    })
                    .child(
                        div()
                            .ml(if expanded {
                                bar.run_newchat_gap
                            } else {
                                bar.newchat_search_gap
                            })
                            .child(widgets::search_button(ctx)),
                    )
                })
                .when(home, |this| this.child(widgets::search_button(ctx)))
                .child(
                    div()
                        .ml(bar.toolbar_gap)
                        .child(widgets::settings_button(ctx)),
                ),
        )
        .child(
            div()
                .ml(bar.controls_gap)
                .h_full()
                .flex()
                .child(widgets::window_controls(ctx, maximized)),
        )
}
