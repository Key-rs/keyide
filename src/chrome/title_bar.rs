//! 标题栏：三态（汉堡 `ShowMode.TOOLBAR` / 合并 `TOOLBAR_WITH_MENU` / Home 无工程）+ 左端
//! Islands 渐变 + 自绘窗口按钮。窗口装饰，不参与停靠布局（PLAN §2.1、§2.5 第 16 档）。
//!
//! 尺寸、颜色与渐变参数来自通用主题令牌快照；品牌/图标 key/文案来自产品安装的
//! `ProductBrand`/`TitleBarContent`，本文件不硬编码产品数据。
//! ☰ 的点击派发 [`ToggleMainMenu`]，由 `Workspace` 消费并切换 `action::expanded_menu`
//! 的展开菜单覆盖层；`menu_overlay` 挂上时左簇隐藏、右簇留在 60% 遮罩下（平台 ExpandableMenu）。

mod widgets;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Action, AnyElement, App, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, div,
};
use keyide_ui::design::{TitleBarContent, current_ide_theme, current_title_bar_content};

/// 点 ☰：展开/收起顶部菜单面板（由 `Workspace` 消费，改 `ExpandedMenu` 状态）。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = chrome, no_json)]
pub struct ToggleMainMenu;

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

/// 标题栏需要的工程事实。当前没有工程模型，调用方按真值截图给占位常量
/// （`keyide` / `main` / `dev` / `Run keyide`）；接真实数据源时只换这里。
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
    let Some(theme) = current_ide_theme(cx) else {
        return div().size_full().into_any_element();
    };
    let bar = &theme.active.title_bar;
    let chrome = &theme.active.chrome;
    let product = keyide_ui::host::current_product_brand(cx).unwrap_or_default();
    let content = current_title_bar_content(cx);
    let height = chrome.title_bar_height;
    let home = project.is_none();
    let mode = if home { TitleBarMode::Home } else { mode };
    let expanded = menu_overlay.is_some();
    let overlay_left = bar.logo_inset + bar.logo_size + bar.header_gap;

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
                            .child(menu_bar),
                    )
                    .child(right_cluster(
                        bar, project, home, maximized, running, &content, cx,
                    ))
                })
                .when(mode != TitleBarMode::Merged, |this| {
                    this.when(!expanded, |this| {
                        this.child(
                            div()
                                .ml(bar.header_gap)
                                .child(widgets::hamburger(bar, &content, cx)),
                        )
                        .child(
                            div()
                                .ml(bar.toolbar_inset_left)
                                .h_full()
                                .pt(bar.toolbar_top_pad)
                                .flex()
                                .items_center()
                                .when(home, |this| {
                                    this.child(widgets::home_combo(
                                        bar,
                                        &product.home_title,
                                        &content,
                                        cx,
                                    ))
                                })
                                .when(!home, |this| {
                                    this.when_some(project, |this, project| {
                                        this.child(widgets::project_combo(
                                            bar,
                                            project.name,
                                            &content,
                                            cx,
                                        ))
                                        .child(
                                            div().ml(bar.combo_gap).child(widgets::branch_combo(
                                                bar,
                                                project.branch,
                                                &content,
                                                cx,
                                            )),
                                        )
                                    })
                                }),
                        )
                    })
                    .child(div().flex_1())
                    .child(right_cluster(
                        bar, project, home, maximized, running, &content, cx,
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
#[allow(clippy::too_many_arguments)]
fn right_cluster(
    bar: &keyide_ui::design::TitleBar,
    project: Option<TitleBarProject<'_>>,
    home: bool,
    maximized: bool,
    running: bool,
    content: &TitleBarContent,
    cx: &App,
) -> impl IntoElement {
    let plugin_toolbar: Vec<_> = crate::action::carrier::toolbar_items(cx)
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
                        this.child(widgets::profile_combo(bar, project.profile, content, cx))
                            .child(div().ml(bar.profile_gap).child(widgets::run_config_combo(
                                bar,
                                project.run_configuration,
                                content,
                                cx,
                            )))
                    })
                    .child(
                        div()
                            .ml(bar.button_gap)
                            .child(widgets::build_button(bar, content, cx)),
                    )
                    .child(
                        div()
                            .ml(bar.button_gap)
                            .child(widgets::run_button(bar, running, content, cx)),
                    )
                    .when(running, |this| {
                        this.child(
                            div()
                                .ml(bar.button_gap)
                                .child(widgets::debug_button(bar, content, cx)),
                        )
                        .child(
                            div()
                                .ml(bar.button_gap)
                                .child(widgets::stop_button(bar, content, cx)),
                        )
                    })
                    .when(!running, |this| {
                        this.child(
                            div()
                                .ml(bar.button_gap)
                                .child(widgets::debug_button(bar, content, cx)),
                        )
                    })
                    .child(
                        div()
                            .ml(bar.button_gap)
                            .child(widgets::more_button(bar, content, cx)),
                    )
                    .children(plugin_toolbar)
                    .child(
                        div()
                            .ml(bar.run_newchat_gap)
                            .child(widgets::new_chat_button(
                                bar,
                                content.new_chat_title,
                                content,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .ml(bar.newchat_search_gap)
                            .child(widgets::search_button(bar, content, cx)),
                    )
                })
                .when(home, |this| {
                    this.child(widgets::search_button(bar, content, cx))
                })
                .child(
                    div()
                        .ml(bar.toolbar_gap)
                        .child(widgets::settings_button(bar, content, cx)),
                ),
        )
        .child(
            div()
                .ml(bar.controls_gap)
                .h_full()
                .flex()
                .child(widgets::window_controls(bar, maximized, content, cx)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AnyWindowHandle, AppContext as _, Context, Render, TestAppContext, Window, px, size,
    };

    struct Harness {
        menu: Entity<AppMenuBar>,
        mode: TitleBarMode,
        running: bool,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let project = (self.mode != TitleBarMode::Home).then_some(TitleBarProject {
                name: "keyide",
                branch: "main",
                profile: "dev",
                run_configuration: "Run keyide",
            });
            title_bar(
                project,
                self.mode,
                self.menu.clone(),
                None,
                false,
                self.running,
                cx,
            )
        }
    }

    fn open(mode: TitleBarMode, cx: &mut TestAppContext) -> AnyWindowHandle {
        open_running(mode, false, cx)
    }

    fn open_running(mode: TitleBarMode, running: bool, cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(crate::app::init);
        let menu = cx.update(crate::action::carrier::install_bar);
        cx.open_window(size(px(1384.), px(120.)), move |_, _| Harness {
            menu,
            mode,
            running,
        })
        .into()
    }

    #[gpui_kit::test]
    fn all_modes_fit_the_window_width_and_keep_the_window_buttons_at_the_edge(
        cx: &mut TestAppContext,
    ) {
        // 合并态的菜单栏内容比窗口宽时，不能把右簇/窗口按钮顶出窗口（曾因 #bar 的 min-content
        // 把整条栏撑到 1449px；现在内容层绝对定位吃满栏宽，超出部分裁掉）。
        for mode in [
            TitleBarMode::Hamburger,
            TitleBarMode::Merged,
            TitleBarMode::Home,
        ] {
            let handle = open(mode, cx);
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                let root = window.find("keyide-title-bar").bounds();
                let right = window.find("keyide-title-bar-right").bounds();
                let minimize = window.find("titlebar-minimize").bounds();
                let maximize = window.find("titlebar-maximize").bounds();
                let close = window.find("titlebar-close").bounds();
                assert_eq!(f32::from(root.size.width), 1384., "{mode:?}");
                assert_eq!(f32::from(root.size.height), 40., "{mode:?}");
                assert_eq!(f32::from(right.right()), 1384., "{mode:?}");
                for (name, bounds) in [
                    ("minimize", minimize),
                    ("maximize", maximize),
                    ("close", close),
                ] {
                    assert_eq!(f32::from(bounds.size.width), 47., "{mode:?} {name} 宽");
                    assert_eq!(
                        f32::from(bounds.size.height),
                        40.,
                        "{mode:?} {name} 必须吃满标题栏高，hover 底才是整块"
                    );
                    assert_eq!(f32::from(bounds.size.height), f32::from(root.size.height));
                }
                assert_eq!(f32::from(minimize.right()), f32::from(maximize.origin.x));
                assert_eq!(f32::from(maximize.right()), f32::from(close.origin.x));
                assert_eq!(f32::from(close.right()), 1384., "{mode:?}");
            })
            .unwrap();
        }
    }

    #[gpui_kit::test]
    fn home_title_and_logo_follow_the_installed_product_profile(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.update(|cx| crate::product::install(cx, &crate::product::MINIMAL));
        let menu = cx.update(crate::action::carrier::install_bar);
        let handle: AnyWindowHandle = cx
            .open_window(size(px(1384.), px(120.)), move |_, _| Harness {
                menu,
                mode: TitleBarMode::Home,
                running: false,
            })
            .into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.find("titlebar-logo").visible(),
                "标题栏 logo 来自已安装产品"
            );
            assert_eq!(
                window.find("titlebar-home").label(),
                Some("Keyide Minimal Home"),
                "Home 标题来自已安装产品描述符"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn running_state_swaps_the_run_button_for_rerun_and_stop(cx: &mut TestAppContext) {
        let idle = open_running(TitleBarMode::Hamburger, false, cx);
        cx.update_window(idle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("titlebar-run").is_some());
            assert!(window.try_find("titlebar-stop").is_none());
        })
        .unwrap();

        let running = open_running(TitleBarMode::Hamburger, true, cx);
        cx.update_window(running, |_, window, cx| {
            window.render_frame(cx);
            let run = window.find("titlebar-run").bounds();
            let stop = window.find("titlebar-stop").bounds();
            assert_eq!(f32::from(run.size.width), 30.);
            assert_eq!(f32::from(run.size.height), 30.);
            assert_eq!(f32::from(stop.size.width), 30.);
            assert_eq!(f32::from(stop.size.height), 30.);
            assert!(stop.origin.x > run.origin.x);
        })
        .unwrap();
    }
}
