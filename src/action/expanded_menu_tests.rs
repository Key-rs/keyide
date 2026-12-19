use super::*;
use crate::chrome::title_bar::{TitleBarMode, TitleBarProject, ToggleMainMenu, title_bar};
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point,
    px, size,
};

struct Harness {
    menu: Entity<ExpandedMenu>,
    app_bar: Entity<AppMenuBar>,
    focus: FocusHandle,
}

impl Harness {
    fn on_toggle(&mut self, _: &ToggleMainMenu, window: &mut Window, cx: &mut Context<Self>) {
        self.menu.update(cx, |menu, cx| menu.toggle(window, cx));
        cx.notify();
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlay = self
            .menu
            .read(cx)
            .is_expanded()
            .then(|| self.menu.clone().into_any_element());
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_toggle))
            .child(title_bar(
                Some(TitleBarProject {
                    name: "keyide",
                    branch: "main",
                    profile: "dev",
                    run_configuration: "Run keyide",
                }),
                TitleBarMode::Hamburger,
                self.app_bar.clone(),
                overlay,
                false,
                false,
                cx,
            ))
    }
}

fn open(cx: &mut TestAppContext) -> (VisualTestContext, Entity<ExpandedMenu>) {
    cx.update(crate::app::init);
    let menu = cx.update(ExpandedMenu::new);
    let app_bar = cx.update(crate::action::carrier::install_bar);
    let focus = cx.update(|cx| cx.focus_handle());
    let focus_for_harness = focus.clone();
    let menu_for_harness = menu.clone();
    let window = cx.open_window(size(px(1384.), px(700.)), move |_, _| Harness {
        menu: menu_for_harness,
        app_bar,
        focus: focus_for_harness,
    });
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.update(|window, cx| {
        focus.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    (vcx, menu)
}

fn click(cx: &mut VisualTestContext, x: f32, y: f32) {
    let at = point(px(x), px(y));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
}

#[gpui_kit::test]
fn clicking_the_hamburger_expands_the_menu_and_opens_file(cx: &mut TestAppContext) {
    let (mut cx, menu) = open(cx);
    click(&mut cx, 59., 20.);
    cx.update(|_, cx| {
        assert!(menu.read(cx).is_expanded());
        assert_eq!(menu.read(cx).selected_index(), Some(0));
    });
    let (strip, popup) = cx.update(|window, _| {
        (
            window.find("keyide-expanded-menu").bounds(),
            window.find("popup-menu").bounds(),
        )
    });
    assert_eq!(f32::from(strip.origin.x), 44.);
    assert!((f32::from(popup.origin.x) - 44.).abs() <= 1.);
    assert_eq!(f32::from(popup.origin.y), 35.);
    // 弹出菜单开着时悬停另一个顶层标题：切到那一组，不能把整条收起。
    cx.simulate_mouse_move(point(px(120.), px(20.)), None, Modifiers::default());
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    cx.update(|_, cx| {
        assert!(menu.read(cx).is_expanded());
        assert_eq!(menu.read(cx).selected_index(), Some(1));
    });
    let second = cx.update(|window, _| window.find("popup-menu").bounds());
    // 12px 菜单字号：第 2 项（编辑）左缘在 headless 字体度量下约 x92（13px 时为 95.5）。
    assert!((f32::from(second.origin.x) - 92.).abs() <= 1.);
    assert_eq!(f32::from(second.origin.y), 35.);
    // 点遮罩（右侧空白区）关闭，与 ExpandableMenu 的 ShadowComponent 一致。
    click(&mut cx, 1200., 300.);
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded()));
}
