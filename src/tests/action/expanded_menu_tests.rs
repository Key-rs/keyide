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
            window.find("keyide-menu-popup").bounds(),
        )
    });
    assert_eq!(f32::from(strip.origin.x), 44.);
    assert!((f32::from(popup.origin.x) - 44.).abs() <= 1.);
    assert_eq!(f32::from(popup.origin.y), 39.);
    // 弹出菜单开着时悬停另一个顶层标题：切到那一组，不能把整条收起。
    cx.simulate_mouse_move(point(px(120.), px(20.)), None, Modifiers::default());
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    cx.update(|_, cx| {
        assert!(menu.read(cx).is_expanded());
        assert_eq!(menu.read(cx).selected_index(), Some(1));
    });
    let second = cx.update(|window, _| window.find("keyide-menu-popup").bounds());
    // 12px 菜单字号：第 2 项（编辑）左缘在 headless 字体度量下约 x92（13px 时为 95.5）。
    assert!((f32::from(second.origin.x) - 92.).abs() <= 1.);
    assert_eq!(f32::from(second.origin.y), 39.);
    // 点遮罩（右侧空白区）关闭，与 ExpandableMenu 的 ShadowComponent 一致。
    click(&mut cx, 1200., 300.);
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded()));
}

#[gpui_kit::test]
fn expanded_menu_overlay_geometry_and_escape_close_restores_toolbar(cx: &mut TestAppContext) {
    let (mut cx, menu) = open(cx);
    click(&mut cx, 59., 20.);
    let (overlay, strip, settings, right_controls) = cx.update(|window, _| {
        (
            window.find("keyide-expanded-overlay").bounds(),
            window.find("keyide-expanded-menu").bounds(),
            window.try_find("titlebar-settings").is_some(),
            window.try_find("titlebar-close").is_some(),
        )
    });
    assert_eq!(f32::from(overlay.origin.x), 44.);
    assert_eq!(f32::from(overlay.size.width), 1384. - 44.);
    assert_eq!(f32::from(overlay.origin.y), 0.);
    assert_eq!(f32::from(overlay.size.height), 40.);
    assert_eq!(f32::from(strip.origin.x), 44.);
    assert!(settings, "展开时右簇仍在遮罩下保留");
    assert!(right_controls, "展开时窗口键仍在遮罩下保留");

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(!menu.read(cx).is_expanded(), "Esc 应收起展开菜单");
        assert!(
            window.try_find("keyide-expanded-overlay").is_none(),
            "收起后遮罩消失"
        );
        assert!(
            window.try_find("keyide-menu-popup").is_none(),
            "弹出菜单应关闭"
        );
        assert!(
            window.try_find("titlebar-menu").is_some(),
            "收起后汉堡按钮恢复"
        );
    });
}

#[gpui_kit::test]
fn expanded_menu_popup_matches_idea_geometry_rows_and_dismisses(cx: &mut TestAppContext) {
    // 实测真值（.scratch/user-exp-native.png）：文件弹出菜单 257 宽（含 1px 边框）、
    // 顶边 y=39、底边 y=626（高 588）；行高 26、分隔条 3、上下内边距 5、两行
    // 「修复 IDE\n使缓存失效…」占 52；展开态隐藏「新建会话」整组。
    let (mut cx, menu) = open(cx);
    click(&mut cx, 59., 20.);
    let (popup, open_row, settings_row, export_row, exit_row, new_chat, run_config) =
        cx.update(|window, _| {
            (
                window.find("keyide-menu-popup").bounds(),
                window.find("keyide-menu-row-main-1").bounds(),
                window.find("keyide-menu-row-main-7").bounds(),
                window.find("keyide-menu-row-main-24").bounds(),
                window.find("keyide-menu-row-main-29").bounds(),
                window.try_find("titlebar-new-chat").is_some(),
                window.try_find("titlebar-run-config").is_some(),
            )
        });
    assert_eq!(f32::from(popup.origin.x), 44.);
    assert_eq!(f32::from(popup.origin.y), 39.);
    assert_eq!(f32::from(popup.size.width), 257.);
    assert_eq!(f32::from(popup.size.height), 588.);
    assert_eq!(f32::from(open_row.origin.y), 71.);
    assert_eq!(f32::from(settings_row.origin.y), 181.);
    assert_eq!(f32::from(export_row.origin.y), 511.);
    assert_eq!(f32::from(exit_row.origin.y), 595.);
    assert!(!new_chat, "展开态隐藏新建会话（实测右簇让出菜单条宽度）");
    assert!(run_config, "运行配置下拉在遮罩下保留");

    let center = |b: gpui_kit::Bounds<gpui_kit::Pixels>| {
        (
            f32::from(b.origin.x) + f32::from(b.size.width) / 2.,
            f32::from(b.origin.y) + f32::from(b.size.height) / 2.,
        )
    };
    // 悬停弹层内行：hover 状态应跟随（行号 7 = 设置(T)…）。
    let (sx, sy) = center(settings_row);
    cx.simulate_mouse_move(point(px(sx), px(sy)), None, Modifiers::default());
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    cx.update(|_, cx| assert_eq!(menu.read(cx).hovered_index(), Some(7)));
    // 灰置 Stub 行（退出）点击不关闭、不派发。
    let (ex, ey) = center(exit_row);
    click(&mut cx, ex, ey);
    cx.update(|_, cx| assert!(menu.read(cx).is_expanded(), "点禁用行不关闭菜单"));
    // 悬停「导出」：二级子菜单出现，首项「将文件或选区导出到 HTML(H)…」。
    let (ex2, ey2) = center(export_row);
    cx.simulate_mouse_move(point(px(ex2), px(ey2)), None, Modifiers::default());
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    cx.update(|_, cx| {
        assert_eq!(
            menu.read(cx).hovered_index(),
            Some(24),
            "悬停应落在导出行（x={ex2}, y={ey2}）"
        );
        assert_eq!(menu.read(cx).open_submenu_index(), Some(24));
    });
    cx.update(|window, _| {
        let sub = window.find("keyide-menu-submenu-popup").bounds();
        assert_eq!(f32::from(sub.origin.y), 511.);
        assert_eq!(f32::from(sub.size.width), 257.);
        assert_eq!(
            window.find("keyide-menu-row-sub-0").label(),
            Some("将文件或选区导出到 HTML(H)…")
        );
    });
    // 移回 Live 行「打开」并点击：派发动作并收起菜单。
    let (ox, oy) = center(open_row);
    cx.simulate_mouse_move(point(px(ox), px(oy)), None, Modifiers::default());
    click(&mut cx, ox, oy);
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded(), "点 Live 行后收起"));
}
