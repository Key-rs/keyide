
use super::*;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, Render, TestAppContext, Window,
    px, size,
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
