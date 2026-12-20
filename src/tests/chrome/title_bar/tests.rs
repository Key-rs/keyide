use super::*;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, Render, TestAppContext, Window,
    div, px, size,
};

struct Harness {
    menu: Entity<AppMenuBar>,
    mode: TitleBarMode,
    running: bool,
    maximized: bool,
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
            self.maximized,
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
        maximized: false,
    })
    .into()
}

#[gpui_kit::test]
fn all_modes_fit_the_window_width_and_keep_the_window_buttons_at_the_edge(cx: &mut TestAppContext) {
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
            maximized: false,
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

#[gpui_kit::test]
fn hamburger_controls_cover_all_visible_widgets_with_expected_geometry(cx: &mut TestAppContext) {
    let handle = open(TitleBarMode::Hamburger, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let root = window.find("keyide-title-bar").bounds();
        for id in [
            "titlebar-menu",
            "titlebar-project",
            "titlebar-branch",
            "titlebar-profile",
            "titlebar-run-config",
            "titlebar-build",
            "titlebar-run",
            "titlebar-debug",
            "titlebar-more",
            "titlebar-new-chat",
            "titlebar-new-chat-menu",
            "titlebar-search",
            "titlebar-settings",
        ] {
            let bounds = window.find(id).bounds();
            assert!(f32::from(bounds.size.width) > 0.0, "{id} 宽度必须为正");
            assert!(f32::from(bounds.size.height) > 0.0, "{id} 高度必须为正");
            assert!(
                bounds.origin.x >= root.origin.x && bounds.right() <= root.right(),
                "{id} 必须位于标题栏内"
            );
        }
        let menu = window.find("titlebar-menu").bounds();
        let project = window.find("titlebar-project").bounds();
        let search = window.find("titlebar-search").bounds();
        let settings = window.find("titlebar-settings").bounds();
        assert!(menu.right() <= project.origin.x, "汉堡在工程控件左侧");
        assert!(project.right() <= search.origin.x, "工程控件在右簇左侧");
        assert!(search.right() <= settings.origin.x, "搜索在设置左侧");
        assert_eq!(f32::from(menu.size.width), 30.);
        assert_eq!(f32::from(menu.size.height), 30.);
    })
    .unwrap();
}

#[gpui_kit::test]
fn title_bar_control_state_matrix_uses_title_bar_tokens(cx: &mut TestAppContext) {
    use keyide_ui::chrome::title_bar::{
        TitleBarControlState, TitleBarControlStyle, control_state_style,
    };

    cx.update(crate::app::init);
    cx.read(|cx| {
        let bar = crate::theme::title_bar(cx);
        let default = control_state_style(bar, TitleBarControlState::Default);
        assert_eq!(default.background, None);
        assert_eq!(default.foreground, bar.icon);
        assert!(default.interactive);
        let hover = control_state_style(bar, TitleBarControlState::Hover);
        assert_eq!(hover.background, Some(bar.hover));
        let active = control_state_style(bar, TitleBarControlState::Active);
        assert_eq!(active.background, Some(bar.pressed));
        let focus = control_state_style(bar, TitleBarControlState::Focus);
        assert_eq!(focus.border, Some(bar.foreground));
        let disabled = control_state_style(bar, TitleBarControlState::Disabled);
        assert!(!disabled.interactive);
        assert!(disabled.opacity < default.opacity);
        assert_eq!(
            disabled,
            TitleBarControlStyle {
                background: None,
                foreground: bar.icon,
                border: None,
                opacity: 0.4,
                interactive: false,
            }
        );
    });
}

#[gpui_kit::test]
fn hamburger_controls_dispatch_real_actions_and_placeholder_notices(cx: &mut TestAppContext) {
    use gpui_kit::{FocusHandle, InteractiveElement as _, ParentElement as _, Styled as _};
    use keyide_ui::actions::builtin::{
        BuildProjectAction, GotoAction, OpenToolwindowMenu, TitleBarPlaceholderAction,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    struct LogHarness {
        menu: Entity<AppMenuBar>,
        focus: FocusHandle,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl LogHarness {
        fn log(&mut self, entry: impl Into<String>, cx: &mut Context<Self>) {
            self.log.borrow_mut().push(entry.into());
            cx.notify();
        }
    }

    impl Render for LogHarness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .track_focus(&self.focus)
                .on_action(cx.listener(|this, _: &BuildProjectAction, _, cx| {
                    this.log("build", cx);
                }))
                .on_action(cx.listener(|this, _: &GotoAction, _, cx| {
                    this.log("search", cx);
                }))
                .on_action(cx.listener(|this, _: &OpenToolwindowMenu, _, cx| {
                    this.log("more", cx);
                }))
                .on_action(
                    cx.listener(|this, action: &TitleBarPlaceholderAction, _, cx| {
                        this.log(format!("placeholder:{}", action.0), cx);
                    }),
                )
                .child(title_bar(
                    Some(TitleBarProject {
                        name: "keyide",
                        branch: "main",
                        profile: "dev",
                        run_configuration: "Run keyide",
                    }),
                    TitleBarMode::Hamburger,
                    self.menu.clone(),
                    None,
                    false,
                    false,
                    cx,
                ))
        }
    }

    cx.update(crate::app::init);
    let menu = cx.update(crate::action::carrier::install_bar);
    let focus = cx.update(|cx| cx.focus_handle());
    let focus_for_harness = focus.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let log_for_harness = log.clone();
    let window: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(120.)), move |_, _| LogHarness {
            menu,
            focus: focus_for_harness,
            log: log_for_harness,
        })
        .into();
    cx.update_window(window, |_, window, cx| {
        focus.focus(window, cx);
        window.render_frame(cx);
        window.click("titlebar-build", cx);
        window.click("titlebar-search", cx);
        window.click("titlebar-more", cx);
        window.click("titlebar-new-chat", cx);
        window.click("titlebar-project", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let entries = log.borrow().clone();
    assert!(entries.contains(&"build".to_string()), "{entries:?}");
    assert!(entries.contains(&"search".to_string()), "{entries:?}");
    assert!(entries.contains(&"more".to_string()), "{entries:?}");
    assert!(
        entries.iter().any(|entry| entry == "placeholder:新建会话"),
        "{entries:?}"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry == "placeholder:工程选择器"),
        "{entries:?}"
    );
}

#[gpui_kit::test]
fn window_controls_expose_accessible_labels_and_restore_state(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let menu = cx.update(crate::action::carrier::install_bar);
    let normal: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(120.)), move |_, _| Harness {
            menu: menu.clone(),
            mode: TitleBarMode::Hamburger,
            running: false,
            maximized: false,
        })
        .into();
    cx.update_window(normal, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("titlebar-minimize").label(), Some("最小化"));
        assert_eq!(window.find("titlebar-maximize").label(), Some("最大化"));
        assert_eq!(window.find("titlebar-close").label(), Some("关闭"));
    })
    .unwrap();

    let menu = cx.update(crate::action::carrier::install_bar);
    let maximized: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(120.)), move |_, _| Harness {
            menu,
            mode: TitleBarMode::Hamburger,
            running: false,
            maximized: true,
        })
        .into();
    cx.update_window(maximized, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("titlebar-maximize").label(), Some("还原"));
        for id in ["titlebar-minimize", "titlebar-maximize", "titlebar-close"] {
            let bounds = window.find(id).bounds();
            assert_eq!(f32::from(bounds.size.width), 47.0);
            assert_eq!(f32::from(bounds.size.height), 40.0);
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn merged_mode_renders_twelve_menu_titles_and_keeps_right_cluster_at_edge(cx: &mut TestAppContext) {
    use gpui_kit::component::GlobalState;

    cx.update(crate::app::init);
    let menu = cx.update(crate::action::carrier::install_bar);
    cx.read(|cx| {
        let names: Vec<String> = GlobalState::global(cx)
            .app_menus()
            .iter()
            .map(|menu| menu.name.to_string())
            .collect();
        assert_eq!(names.len(), 12, "合并态应渲染 12 个顶层菜单标题: {names:?}");
        assert!(names.iter().all(|name| !name.is_empty()));
        assert_eq!(names[0], "文件(F)");
    });
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(120.)), move |_, _| Harness {
            menu,
            mode: TitleBarMode::Merged,
            running: false,
            maximized: false,
        })
        .into();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let root = window.find("keyide-title-bar").bounds();
        let menu = window.find("keyide-title-bar-menu").bounds();
        let right = window.find("keyide-title-bar-right").bounds();
        assert!(f32::from(menu.size.width) > 0.0, "菜单栏应有宽度");
        assert_eq!(f32::from(menu.size.height), 40.0);
        assert!(
            f32::from(menu.right()) <= f32::from(right.origin.x) + 1.0,
            "菜单栏不得挤压/覆盖右侧工具簇"
        );
        assert_eq!(f32::from(right.right()), 1384.0);
        assert_eq!(f32::from(root.size.height), 40.0);
        for hidden in ["titlebar-menu", "titlebar-project", "titlebar-branch"] {
            assert!(window.try_find(hidden).is_none(), "合并态不应出现 {hidden}");
        }
        let close = window.find("titlebar-close").bounds();
        assert_eq!(f32::from(close.size.width), 47.0);
        assert_eq!(f32::from(close.right()), 1384.0);
    })
    .unwrap();
}

#[gpui_kit::test]
fn home_mode_shows_brand_hamburger_and_only_global_controls(cx: &mut TestAppContext) {
    let handle = open(TitleBarMode::Home, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let root = window.find("keyide-title-bar").bounds();
        assert_eq!(f32::from(root.size.height), 40.0);
        for visible in [
            "titlebar-logo",
            "titlebar-menu",
            "titlebar-home",
            "titlebar-search",
            "titlebar-settings",
            "titlebar-minimize",
            "titlebar-maximize",
            "titlebar-close",
        ] {
            assert!(
                window.try_find(visible).is_some(),
                "Home 态应显示 {visible}"
            );
        }
        for hidden in [
            "titlebar-project",
            "titlebar-branch",
            "titlebar-profile",
            "titlebar-run-config",
            "titlebar-build",
            "titlebar-run",
            "titlebar-debug",
            "titlebar-more",
            "titlebar-new-chat",
            "titlebar-new-chat-menu",
        ] {
            assert!(
                window.try_find(hidden).is_none(),
                "Home 态无工程时应隐藏 {hidden}"
            );
        }
        let hamburger = window.find("titlebar-menu").bounds();
        let home = window.find("titlebar-home").bounds();
        let search = window.find("titlebar-search").bounds();
        let settings = window.find("titlebar-settings").bounds();
        assert!(hamburger.right() <= home.origin.x, "汉堡在 Home 标题左侧");
        assert!(home.right() <= search.origin.x, "Home 标题在搜索左侧");
        assert!(search.right() <= settings.origin.x, "搜索在设置左侧");
        let controls_gap = f32::from(crate::theme::title_bar(cx).controls_gap);
        assert_eq!(
            f32::from(settings.right()),
            1384.0 - 47.0 * 3.0 - controls_gap
        );
        assert!(settings.right() <= window.find("titlebar-minimize").bounds().origin.x);
    })
    .unwrap();
}
