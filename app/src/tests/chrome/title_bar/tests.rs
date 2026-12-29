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
    use keyide_ui::api::chrome::title_bar::{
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
fn hamburger_controls_dispatch_real_actions_and_new_chat_is_inert(cx: &mut TestAppContext) {
    use gpui_kit::{FocusHandle, InteractiveElement as _, ParentElement as _, Styled as _};
    use keyide_ui::api::actions::builtin::{
        BuildProjectAction, OpenToolwindowMenu, SearchEverywhereAction,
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
                .on_action(cx.listener(|this, _: &SearchEverywhereAction, _, cx| {
                    this.log("search", cx);
                }))
                .on_action(cx.listener(|this, _: &OpenToolwindowMenu, _, cx| {
                    this.log("more", cx);
                }))
                .on_action(cx.listener(
                    |this,
                     action: &keyide_ui::api::actions::builtin::OpenTitleBarDropdown,
                     _,
                     cx| {
                        this.log(format!("dropdown:{}", action.menu), cx);
                    },
                ))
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
        assert_eq!(
            window.find("titlebar-new-chat").disabled(),
            Some(true),
            "无会话后端时新建会话按 IDEA 禁用态（不派发占位通知）"
        );
        window.click("titlebar-project", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let entries = log.borrow().clone();
    assert!(entries.contains(&"build".to_string()), "{entries:?}");
    assert!(entries.contains(&"search".to_string()), "{entries:?}");
    assert!(entries.contains(&"more".to_string()), "{entries:?}");
    assert!(
        entries
            .iter()
            .all(|entry| !entry.starts_with("placeholder:")),
        "不再派发占位通知：{entries:?}"
    );
    assert!(
        entries.iter().any(|entry| entry == "dropdown:project"),
        "工程组合框点击应打开下拉弹层：{entries:?}"
    );
}

#[gpui_kit::test]
fn title_bar_controls_are_tab_focusable_and_keyboard_activated(cx: &mut TestAppContext) {
    use gpui_kit::{
        FocusHandle, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
        Styled as _,
    };
    use keyide_ui::api::actions::builtin::BuildProjectAction;
    use keyide_ui::api::chrome::title_bar::{
        TitleBarControl, TitleBarDisabled, TitleBarFocus, TitleBarState, title_bar_with_state,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    struct FocusHarness {
        menu: Entity<AppMenuBar>,
        root: FocusHandle,
        focus: TitleBarFocus,
        disabled: TitleBarDisabled,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Render for FocusHarness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .tab_group()
                .track_focus(&self.root)
                .on_action(cx.listener(|this, _: &ToggleMainMenu, _, cx| {
                    this.log.borrow_mut().push("menu".into());
                    cx.notify();
                }))
                .on_action(cx.listener(|this, _: &BuildProjectAction, _, cx| {
                    this.log.borrow_mut().push("build".into());
                    cx.notify();
                }))
                .on_action(cx.listener(
                    |this,
                     action: &keyide_ui::api::actions::builtin::OpenTitleBarDropdown,
                     _,
                     cx| {
                        this.log
                            .borrow_mut()
                            .push(format!("dropdown:{}", action.menu));
                        cx.notify();
                    },
                ))
                .child(title_bar_with_state(
                    Some(TitleBarProject {
                        name: "keyide",
                        branch: "main",
                        profile: "dev",
                        run_configuration: "Run keyide",
                    }),
                    TitleBarMode::Hamburger,
                    self.menu.clone(),
                    None,
                    None,
                    TitleBarState {
                        focus: Some(&self.focus),
                        disabled: self.disabled,
                        ..TitleBarState::default()
                    },
                    cx,
                ))
        }
    }

    cx.update(crate::app::init);
    let menu = cx.update(crate::action::carrier::install_bar);
    let root = cx.update(|cx| cx.focus_handle());
    let focus = cx.update(|cx| TitleBarFocus::new(cx));
    let build_handle = focus.handle(TitleBarControl::Build);
    let run_handle = focus.handle(TitleBarControl::Run);
    let focus_for_window = focus;
    let root_for_window = root.clone();
    let disabled = TitleBarDisabled::none()
        .with(TitleBarControl::Menu)
        .with(TitleBarControl::Run);
    let log = Rc::new(RefCell::new(Vec::new()));
    let log_for_window = log.clone();
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(160.)), move |window, cx| {
            let view = cx.new(|_| FocusHarness {
                menu,
                root: root_for_window,
                focus: focus_for_window,
                disabled,
                log: log_for_window,
            });
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.update_window(handle, |_, window, cx| {
        window.activate_window();
        root.focus(window, cx);
        window.render_frame(cx);
        // Tab 跳过禁用控件（Menu），首个可聚焦控件是工程选择器。
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("titlebar-project").focused(),
            Some(true),
            "Tab 应跳过禁用控件落到工程选择器"
        );
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            log.borrow().iter().any(|entry| entry == "dropdown:project"),
            "Enter 应激活组合框下拉：{:?}",
            log.borrow()
        );

        // 直接聚焦构建按钮：Enter 与 Space 都派发真实 BuildProjectAction。
        build_handle.focus(window, cx);
        window.render_frame(cx);
        assert_eq!(window.find("titlebar-build").focused(), Some(true));
        window.press("enter", cx);
        window.press("space", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let builds = log
            .borrow()
            .iter()
            .filter(|entry| entry.as_str() == "build")
            .count();
        assert_eq!(builds, 2, "Enter/Space 各派发一次构建：{:?}", log.borrow());

        // 禁用的运行按钮：即使被聚焦/点击也不派发动作，且暴露 disabled 语义。
        assert_eq!(window.find("titlebar-run").disabled(), Some(true));
        assert_ne!(window.find("titlebar-build").disabled(), Some(true));
        window.click("titlebar-run", cx);
        run_handle.focus(window, cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        !log.borrow()
            .iter()
            .any(|entry| entry == "dropdown:run-config"),
        "禁用运行控件不应触发点击/键盘动作"
    );
}

#[gpui_kit::test]
fn title_bar_dropdown_renders_items_keyboard_selection_and_dismiss(cx: &mut TestAppContext) {
    use gpui_kit::{
        Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
        StatefulInteractiveElement as _, Styled as _, div,
    };
    use keyide_ui::api::chrome::title_bar::{
        TitleBarControl, TitleBarDropdown, TitleBarDropdownEvent, TitleBarDropdownItem,
        TitleBarDropdownKind, TitleBarFocus, TitleBarState, title_bar_with_state,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    struct DropdownHarness {
        menu: Entity<AppMenuBar>,
        root: FocusHandle,
        focus: TitleBarFocus,
        dropdown: Entity<TitleBarDropdown>,
        items: Vec<TitleBarDropdownItem>,
    }

    impl Render for DropdownHarness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            use gpui_kit::base::TestSupportExt as _;
            let items = self.items.clone();
            div()
                .id("dropdown-outside")
                .test_support()
                .size_full()
                .tab_group()
                .track_focus(&self.root)
                .on_action(cx.listener(
                    move |this,
                          action: &keyide_ui::api::actions::builtin::OpenTitleBarDropdown,
                          window,
                          cx| {
                        let Some(kind) = TitleBarDropdownKind::from_key(&action.menu) else {
                            return;
                        };
                        this.dropdown.update(cx, |dropdown, cx| {
                            dropdown.open(kind, px(action.anchor_x), items.clone(), window, cx);
                        });
                        cx.notify();
                    },
                ))
                .child(title_bar_with_state(
                    Some(TitleBarProject {
                        name: "keyide",
                        branch: "main",
                        profile: "dev",
                        run_configuration: "Run keyide",
                    }),
                    TitleBarMode::Hamburger,
                    self.menu.clone(),
                    None,
                    None,
                    TitleBarState {
                        focus: Some(&self.focus),
                        ..TitleBarState::default()
                    },
                    cx,
                ))
                .child(self.dropdown.clone())
        }
    }

    cx.update(crate::app::init);
    let menu = cx.update(crate::action::carrier::install_bar);
    let root_focus = cx.update(|cx| cx.focus_handle());
    let focus = cx.update(|cx| TitleBarFocus::new(cx));
    let root_for_window = root_focus.clone();
    let items = vec![
        TitleBarDropdownItem::new("current", "Dev").checked(true),
        TitleBarDropdownItem::new("release", "Release"),
        TitleBarDropdownItem::new("placeholder", "编辑运行配置…")
            .disabled(true)
            .hint("禁用示例"),
    ];
    let log = Rc::new(RefCell::new(Vec::new()));
    let log_for_window = log.clone();
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(300.)), move |_, cx| {
            let dropdown = cx.new(TitleBarDropdown::new);
            let log_sub = log_for_window.clone();
            cx.subscribe(
                &dropdown,
                move |_, _, event: &TitleBarDropdownEvent, _| match event {
                    TitleBarDropdownEvent::Selected { kind, id } => log_sub
                        .borrow_mut()
                        .push(format!("selected:{}:{}", kind.key(), id)),
                    TitleBarDropdownEvent::Closed => log_sub.borrow_mut().push("closed".into()),
                },
            )
            .detach();
            DropdownHarness {
                menu,
                root: root_for_window,
                focus,
                dropdown,
                items,
            }
        })
        .into();
    cx.update_window(handle, |_, window, cx| {
        root_focus.focus(window, cx);
        window.render_frame(cx);
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let panel = window.find("titlebar-dropdown").bounds();
        let run_config = window.find("titlebar-run-config").bounds();
        assert_eq!(f32::from(panel.origin.y), 42.0, "弹层贴标题栏下缘 2px");
        let click_x = f32::from(run_config.origin.x) + f32::from(run_config.size.width) / 2.0;
        assert!(
            (f32::from(panel.origin.x) - click_x).abs() <= 2.0,
            "弹层锚定到触发点击位置（panel x={}, click x={click_x}）",
            f32::from(panel.origin.x)
        );
        assert_eq!(f32::from(panel.size.width), 260.0);
        assert_eq!(
            window.find("titlebar-dropdown-item-current").label(),
            Some("Dev")
        );
        assert_eq!(
            window.find("titlebar-dropdown-item-placeholder").disabled(),
            Some(true),
            "禁用占位项暴露 disabled 语义"
        );
        // 初始选中首项；Down 跳过禁用项落到 Release；Enter 选择并关闭。
        window.press("down", cx);
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_none(), "选择后关闭");
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        log.borrow()
            .iter()
            .any(|entry| entry == "selected:run-config:release"),
        "{:?}",
        log.borrow()
    );

    // 再次打开：Esc 关闭并恢复焦点。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_some());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("titlebar-dropdown").is_none(),
            "Esc 关闭弹层"
        );

        // 再次打开：点击外部关闭。
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_some());
        window.click("dropdown-outside", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("titlebar-dropdown").is_none(),
            "外点关闭弹层"
        );
    })
    .unwrap();
    let _ = log;
}

#[gpui_kit::test]
fn workspace_title_bar_disables_run_without_configuration_and_uses_real_run_configs(
    cx: &mut TestAppContext,
) {
    use keyide_platform::execution::{RunConfiguration, RunConfigurationList};

    let base = std::env::temp_dir().join(format!("keyide-titlebar-host-{}", std::process::id()));
    let root = base.join("project");
    let config = base.join("config");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).expect("建工程目录");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(700.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("titlebar-run").disabled(),
            Some(true),
            "无运行配置时运行按钮真实禁用"
        );
        assert_eq!(window.find("titlebar-debug").disabled(), Some(true));
        assert_ne!(window.find("titlebar-build").disabled(), Some(true));
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_some());
        assert_eq!(
            window
                .find("titlebar-dropdown-item-run-config-empty")
                .disabled(),
            Some(true)
        );
        assert!(
            window
                .find("titlebar-dropdown-item-run-config-empty")
                .label()
                .is_some_and(|label| label.contains("没有运行配置"))
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_none());
    })
    .unwrap();

    // 写入真实运行配置 → 刷新后运行/调试启用，下拉列出配置并可切换活动配置并持久化。
    cx.update(|cx| {
        let project = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone();
        let run = crate::workspace_session::run(cx).expect("运行运行时");
        let list = RunConfigurationList {
            configurations: vec![
                RunConfiguration::new("dev", "Dev Run", "echo"),
                RunConfiguration::new("release", "Release Run", "echo"),
            ],
            active: None,
        };
        run.update(cx, |run, cx| {
            run.save_configurations(&project, list, cx)
                .expect("保存运行配置")
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_ne!(window.find("titlebar-run").disabled(), Some(true));
        assert_ne!(window.find("titlebar-debug").disabled(), Some(true));
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("titlebar-dropdown-item-config:dev").label(),
            Some("Dev Run")
        );
        assert_eq!(
            window.find("titlebar-dropdown-item-config:release").label(),
            Some("Release Run")
        );
        window.click("titlebar-dropdown-item-config:release", cx);
        window.render_frame(cx);
        assert!(window.try_find("titlebar-dropdown").is_none());
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("titlebar-run-config").label(),
            Some("Release Run")
        );
    })
    .unwrap();
    cx.update(|cx| {
        let project = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone();
        let run = crate::workspace_session::run(cx).expect("运行运行时");
        let active = run.read(cx).active_configuration().map(|c| c.id.clone());
        assert_eq!(active.as_deref(), Some("release"), "选择下拉项切换活动配置");
        let saved = project.run_manager().reload().expect("重读运行配置");
        assert_eq!(saved.active.as_deref(), Some("release"), "活动配置已持久化");
    });
    let _ = std::fs::remove_dir_all(&base);
}

fn exercise_run_widget_process_promotion(cx: &mut TestAppContext, promote_new: bool) {
    use keyide_platform::execution::{RunConfiguration, RunConfigurationList};
    use keyide_platform::serde_json::json;
    use keyide_platform::settings::SettingScope;
    use keyide_ui::api::actions::builtin::RunActiveConfigAction;
    use keyide_ui::api::runtime::run::RunStatus;

    let base = std::env::temp_dir().join(format!(
        "keyide-titlebar-run-widget-{}-{promote_new}",
        std::process::id()
    ));
    let root = base.join("project");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).unwrap();
    let run = cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, base.join("config"), &[]).unwrap();
        let project = crate::workspace_runtime::active_project(cx).unwrap();
        let run = crate::workspace_session::run(cx).unwrap();
        #[cfg(windows)]
        let (primary_program, primary_args, secondary_program, secondary_args) = (
            "cmd",
            ["/C", "echo primary-process"],
            "ping",
            ["-n", "20", "127.0.0.1"],
        );
        #[cfg(not(windows))]
        let (primary_program, primary_args, secondary_program, secondary_args) =
            ("sh", ["-c", "echo primary-process"], "sleep", ["20"]);
        run.update(cx, |run, cx| {
            run.save_configurations(
                &project,
                RunConfigurationList {
                    configurations: vec![
                        RunConfiguration::new("primary", "Primary", primary_program)
                            .with_args(primary_args),
                        RunConfiguration::new("secondary", "Secondary", secondary_program)
                            .with_args(secondary_args),
                    ],
                    active: Some("primary".into()),
                },
                cx,
            )
            .unwrap();
        });
        for (key, value) in [
            (
                "idea.settings.build.run-widget.update_main_by_selected",
                false,
            ),
            (
                "idea.settings.build.run-widget.move_new_on_top",
                promote_new,
            ),
        ] {
            project
                .settings_service()
                .set_raw(key, SettingScope::Project, json!(value))
                .unwrap();
        }
        run
    });
    cx.run_until_parked();
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(700.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("titlebar-run-config").label(), Some("Primary"));
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("titlebar-dropdown-item-process:run")
                .is_none()
        );
        window.click("titlebar-dropdown-item-config:secondary", cx);
        window.render_frame(cx);
        assert_eq!(window.find("titlebar-run-config").label(), Some("Primary"));
        window.click("titlebar-run", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        let run = run.read(cx);
        assert_eq!(run.active_configuration().unwrap().id, "secondary");
        assert!(matches!(
            run.status(),
            RunStatus::Exited { config_name, code: Some(0) } if config_name == "Primary"
        ));
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("titlebar-dropdown-item-process:run")
                .label()
                .is_some_and(|label| label.ends_with("Primary"))
        );
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        let root = window.root::<gpui_kit::base::Root>().flatten().unwrap();
        let frame = root
            .read(cx)
            .view()
            .clone()
            .downcast::<crate::workspace::Workspace>()
            .ok()
            .unwrap();
        window.focus(&frame.read(cx).focus_handle(), cx);
        window.render_frame(cx);
        // The normal action still launches the selected configuration, not the widget's main.
        window.dispatch_action(Box::new(RunActiveConfigAction), cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let status = run.read(cx).status();
        assert!(
            matches!(status, RunStatus::Running { config_name, pid } if config_name == "Secondary" && *pid != 0),
            "expected the selected configuration to launch: {status:?}"
        );
        let primary = if promote_new { "Secondary" } else { "Primary" };
        assert_eq!(window.find("titlebar-run-config").label(), Some(primary));
        assert_eq!(window.try_find("titlebar-stop").is_some(), promote_new);
        window.click("titlebar-run-config", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let item = "titlebar-dropdown-item-process:run";
        let process = window.find(item);
        assert!(
            process
                .label()
                .is_some_and(|label| label.ends_with("Secondary"))
        );
        assert_eq!(
            process.bounds().origin.y
                < window
                    .find("titlebar-dropdown-item-config:primary")
                    .bounds()
                    .origin
                    .y,
            promote_new
        );
        window.click(item, cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("titlebar-run-config").label(),
            Some("Secondary")
        );
        assert_ne!(window.find("titlebar-stop").disabled(), Some(true));
        window.click("titlebar-stop", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| assert!(matches!(run.read(cx).status(), RunStatus::Stopped { .. })));
    let _ = std::fs::remove_dir_all(base);
}

#[gpui_kit::test]
fn run_widget_keeps_main_when_new_process_promotion_is_off(cx: &mut TestAppContext) {
    exercise_run_widget_process_promotion(cx, false);
}

#[gpui_kit::test]
fn run_widget_promotes_started_process_even_when_follow_selection_is_off(cx: &mut TestAppContext) {
    exercise_run_widget_process_promotion(cx, true);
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
