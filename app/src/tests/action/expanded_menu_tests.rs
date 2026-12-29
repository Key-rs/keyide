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
    // 项目窗口保留工程相关条目；修复与清除缓存是独立的 26px 行。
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
    assert_eq!(f32::from(popup.size.width), 289.);
    assert_eq!(f32::from(popup.size.height), 608.);
    assert_eq!(f32::from(open_row.origin.y), 71.);
    assert_eq!(f32::from(settings_row.origin.y), 181.);
    assert_eq!(f32::from(export_row.origin.y), 531.);
    assert_eq!(f32::from(exit_row.origin.y), 615.);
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
        assert_eq!(f32::from(sub.origin.x), 331.);
        assert_eq!(f32::from(sub.origin.y), 531.);
        assert!(sub.size.width >= px(152.));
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

// ---------------- R2-07：递归多级子菜单 / 键盘 / 裁切 / 禁用态 ----------------

use gpui_kit::ReadGlobal as _;
use keyide_ui::api::actions::builtin::{MENU_SEARCH, SaveAllAction};
use keyide_ui::api::actions::kernel::{
    ActionCatalogProvider, ActionId, Entry, Group, Member, install_action_catalog_provider,
};
use std::rc::Rc;

fn center_of(bounds: gpui_kit::Bounds<gpui_kit::Pixels>) -> (f32, f32) {
    (
        f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.,
        f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.,
    )
}

fn find_bounds(cx: &mut VisualTestContext, id: &'static str) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.update(|window, _| window.find(id).bounds())
}

fn hover_at(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
}

fn hover_id(cx: &mut VisualTestContext, id: &'static str) {
    let b = find_bounds(cx, id);
    let (x, y) = center_of(b);
    hover_at(cx, x, y);
}

struct FixtureCatalog;

impl ActionCatalogProvider for FixtureCatalog {
    fn entries(&self) -> Vec<(ActionId, Entry)> {
        vec![
            (
                ActionId::new("FixtureLeaf"),
                Entry::live("叶子动作", MENU_SEARCH, || Box::new(SaveAllAction)),
            ),
            (
                ActionId::new("FixtureDisabled"),
                Entry::stub("禁用动作", MENU_SEARCH),
            ),
            (
                ActionId::new("Level2Leaf"),
                Entry::stub("二级动作", MENU_SEARCH),
            ),
            (
                ActionId::new("Level1Leaf"),
                Entry::live("一级动作", MENU_SEARCH, || Box::new(SaveAllAction)),
            ),
            (
                ActionId::new("SecondItem"),
                Entry::live("第二项", MENU_SEARCH, || Box::new(SaveAllAction)),
            ),
        ]
    }

    fn top_level(&self, _window_members: Vec<Member>) -> Vec<Group> {
        vec![Group::new(
            ActionId::new("FixtureMenu"),
            "测试(X)",
            true,
            vec![
                Member::Group(Group::new(
                    ActionId::new("Level1"),
                    "一级",
                    true,
                    vec![
                        Member::Group(Group::new(
                            ActionId::new("Level2"),
                            "二级",
                            true,
                            vec![
                                Member::Group(Group::new(
                                    ActionId::new("Level3"),
                                    "三级",
                                    true,
                                    vec![
                                        Member::Action(ActionId::new("FixtureLeaf")),
                                        Member::Separator,
                                        Member::Action(ActionId::new("FixtureDisabled")),
                                    ],
                                )),
                                Member::Action(ActionId::new("Level2Leaf")),
                            ],
                        )),
                        Member::Action(ActionId::new("Level1Leaf")),
                    ],
                )),
                Member::Separator,
                Member::Action(ActionId::new("SecondItem")),
            ],
        )]
    }
}

struct LongCatalog;

impl ActionCatalogProvider for LongCatalog {
    fn entries(&self) -> Vec<(ActionId, Entry)> {
        (0..40)
            .map(|ix| {
                let title = format!("长菜单项 {ix}");
                let entry = if ix == 0 || ix == 39 {
                    Entry::live(title, MENU_SEARCH, || Box::new(SaveAllAction))
                } else {
                    Entry::stub(title, MENU_SEARCH)
                };
                (ActionId::new(format!("LongItem{ix}")), entry)
            })
            .collect()
    }

    fn top_level(&self, _window_members: Vec<Member>) -> Vec<Group> {
        let children = (0..40)
            .map(|ix| Member::Action(ActionId::new(format!("LongItem{ix}"))))
            .collect();
        vec![Group::new(
            ActionId::new("LongMenu"),
            "长菜单(L)",
            true,
            children,
        )]
    }
}

fn open_fixture(
    cx: &mut TestAppContext,
    provider: Rc<dyn ActionCatalogProvider>,
) -> (VisualTestContext, Entity<ExpandedMenu>) {
    cx.update(crate::app::init);
    cx.update(|cx| {
        install_action_catalog_provider(cx, provider);
        keyide_ui::api::actions::kernel::install(cx);
    });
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

#[gpui_kit::test]
fn fixture_multi_level_hover_click_disabled_and_outside_close(cx: &mut TestAppContext) {
    let (mut cx, menu) = open_fixture(cx, Rc::new(FixtureCatalog));
    click(&mut cx, 59., 20.);
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).selected_index(), Some(0));
        assert!(menu.read(cx).hover_path().is_empty());
    });
    let root = find_bounds(&mut cx, "keyide-menu-popup");
    assert_eq!(f32::from(root.origin.y), 39.);
    assert_eq!(f32::from(root.size.width), 257.);

    // 一级子菜单：锚在父项右侧、纵向对齐触发行。
    hover_id(&mut cx, "keyide-menu-row-main-0");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0]);
        assert_eq!(menu.read(cx).open_submenu_index(), Some(0));
        assert_eq!(menu.read(cx).open_submenu_depth(), 1);
        assert_eq!(menu.read(cx).submenu_hovered_index(), Some(0));
    });
    let sub1 = find_bounds(&mut cx, "keyide-menu-submenu-popup");
    assert_eq!(
        f32::from(sub1.origin.x),
        f32::from(root.origin.x) + 257. - 2.
    );
    assert_eq!(f32::from(sub1.origin.y), 39. + 1. + 5.);
    cx.update(|window, _| {
        assert_eq!(
            window.find("keyide-menu-submenu-popup").label(),
            Some("一级")
        );
        assert_eq!(window.find("keyide-menu-row-sub-0").label(), Some("二级"));
    });

    // 二级 -> 三级子菜单：同一套锚定/行渲染递归下去。
    hover_id(&mut cx, "keyide-menu-row-sub-0");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0, 0]);
        assert_eq!(menu.read(cx).open_submenu_depth(), 2);
    });
    let sub2 = find_bounds(&mut cx, "keyide-menu-submenu-popup-2");
    assert_eq!(
        f32::from(sub2.origin.x),
        f32::from(sub1.origin.x) + 257. - 2.
    );
    assert_eq!(f32::from(sub2.origin.y), f32::from(sub1.origin.y) + 1. + 5.);
    cx.update(|window, _| {
        assert_eq!(
            window.find("keyide-menu-submenu-popup-2").label(),
            Some("二级")
        );
        assert_eq!(window.find("keyide-menu-row-sub2-0").label(), Some("三级"));
    });

    hover_id(&mut cx, "keyide-menu-row-sub2-0");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0, 0, 0]);
        assert_eq!(menu.read(cx).open_submenu_depth(), 3);
    });
    let sub3 = find_bounds(&mut cx, "keyide-menu-submenu-popup-3");
    assert_eq!(
        f32::from(sub3.origin.x),
        f32::from(sub2.origin.x) + 257. - 2.
    );
    cx.update(|window, _| {
        assert_eq!(
            window.find("keyide-menu-submenu-popup-3").label(),
            Some("三级")
        );
        assert_eq!(
            window.find("keyide-menu-row-sub3-0").label(),
            Some("叶子动作")
        );
        // Level3 行序：[叶子 idx0, 分隔线 idx1, 禁用动作 idx2]；禁用行仍带稳定 id 渲染。
        assert_eq!(
            window.find("keyide-menu-row-sub3-2").label(),
            Some("禁用动作")
        );
    });

    // 点禁用行：不派发、不关闭、所有层级保留。
    let (dx, dy) = center_of(find_bounds(&mut cx, "keyide-menu-row-sub3-2"));
    click(&mut cx, dx, dy);
    cx.update(|_, cx| {
        assert!(menu.read(cx).is_expanded(), "点禁用行不关闭菜单");
        assert_eq!(menu.read(cx).open_submenu_depth(), 3);
    });

    // 点启用叶子：派发真实动作并收起全部层级。
    let (ex, ey) = center_of(find_bounds(&mut cx, "keyide-menu-row-sub3-0"));
    click(&mut cx, ex, ey);
    cx.update(|window, cx| {
        assert!(!menu.read(cx).is_expanded(), "点 Live 叶子后关闭整条菜单");
        for id in [
            "keyide-menu-popup",
            "keyide-menu-submenu-popup",
            "keyide-menu-submenu-popup-2",
            "keyide-menu-submenu-popup-3",
        ] {
            assert!(window.try_find(id).is_none(), "{id} 应随菜单一起消失");
        }
    });

    // 外点关闭（即使三级子菜单全开）。
    click(&mut cx, 59., 20.);
    hover_id(&mut cx, "keyide-menu-row-main-0");
    hover_id(&mut cx, "keyide-menu-row-sub-0");
    hover_id(&mut cx, "keyide-menu-row-sub2-0");
    cx.update(|_, cx| assert_eq!(menu.read(cx).open_submenu_depth(), 3));
    click(&mut cx, 1100., 300.);
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded(), "外点关闭全部层级"));
}

#[gpui_kit::test]
fn fixture_keyboard_traverses_levels_escape_backs_out_and_space_activates(cx: &mut TestAppContext) {
    let (mut cx, menu) = open_fixture(cx, Rc::new(FixtureCatalog));
    click(&mut cx, 59., 20.);

    // Down → 一级行；Right 展开一级（二级子菜单行）→ Down 到一级动作 → Up 回来。
    cx.simulate_keystrokes("down");
    cx.update(|_, cx| assert_eq!(menu.read(cx).hover_path(), &[0]));
    cx.simulate_keystrokes("right");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0]);
        assert_eq!(menu.read(cx).open_submenu_depth(), 1);
    });
    cx.simulate_keystrokes("down");
    cx.update(|_, cx| assert_eq!(menu.read(cx).hover_path(), &[0, 1]));
    cx.simulate_keystrokes("up");
    cx.update(|_, cx| assert_eq!(menu.read(cx).hover_path(), &[0, 0]));

    // 逐级 Right 打开二级、三级菜单，Enter 激活启用叶子并关闭。
    cx.simulate_keystrokes("right");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0, 0]);
        assert_eq!(menu.read(cx).open_submenu_depth(), 2);
    });
    cx.simulate_keystrokes("right");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0, 0, 0]);
        assert_eq!(menu.read(cx).open_submenu_depth(), 3);
    });
    cx.simulate_keystrokes("down");
    cx.update(|_, cx| {
        // 禁用的第二行被跳过（仍停在唯一可选叶子）。
        assert_eq!(menu.read(cx).hover_path(), &[0, 0, 0, 0]);
    });
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded(), "Enter 激活后关闭"));

    // Space 同样激活启用行（跳过分隔线到第二项）。
    click(&mut cx, 59., 20.);
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("down");
    cx.update(|_, cx| assert_eq!(menu.read(cx).hover_path(), &[2]));
    cx.simulate_keystrokes("space");
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded(), "Space 激活后关闭"));

    // Esc / Left 逐级返回上级并最终关闭。
    click(&mut cx, 59., 20.);
    hover_id(&mut cx, "keyide-menu-row-main-0");
    hover_id(&mut cx, "keyide-menu-row-sub-0");
    hover_id(&mut cx, "keyide-menu-row-sub2-0");
    cx.update(|_, cx| assert_eq!(menu.read(cx).open_submenu_depth(), 3));
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0, 0]);
        assert_eq!(menu.read(cx).open_submenu_depth(), 2);
    });
    cx.simulate_keystrokes("left");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0, 0]);
        assert_eq!(menu.read(cx).open_submenu_depth(), 1);
    });
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        assert_eq!(menu.read(cx).hover_path(), &[0]);
        assert_eq!(menu.read(cx).open_submenu_index(), None);
        assert_eq!(menu.read(cx).open_submenu_depth(), 0);
        assert!(menu.read(cx).is_expanded(), "回到主弹层仍开着");
    });
    cx.simulate_keystrokes("left");
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded(), "再 Left 关闭主弹层"));
}

#[gpui_kit::test]
fn long_menu_is_clamped_to_the_viewport_instead_of_overflowing(cx: &mut TestAppContext) {
    let (mut cx, menu) = open_fixture(cx, Rc::new(LongCatalog));
    click(&mut cx, 59., 20.);
    let popup = find_bounds(&mut cx, "keyide-menu-popup");
    let top = f32::from(popup.origin.y);
    let height = f32::from(popup.size.height);
    let bottom = top + height;
    // 700 高窗口：顶 y=39，离底留 8 ⇒ 最大高度 653；40 行自然高度 1064 必须被限高并滚动。
    assert_eq!(top, 39.);
    assert_eq!(height, 653.);
    assert!(bottom <= 700. - 8., "弹层底边不得越过窗口安全边距");
    assert!(
        cx.update(|window, _| window.try_find("keyide-menu-row-main-39").is_some()),
        "超长菜单 40 行都保留在可滚动弹层里，不截断数据"
    );
    cx.simulate_keystrokes("up");
    cx.update(|window, cx| {
        window.render_frame(cx);
        let last = window.find("keyide-menu-row-main-39").bounds();
        assert!(last.origin.y + last.size.height <= popup.origin.y + popup.size.height);
        assert_eq!(menu.read(cx).hovered_index(), Some(39));
    });
    cx.simulate_keystrokes("down");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("keyide-menu-row-main-0").bounds().origin.y >= popup.origin.y);
        assert_eq!(menu.read(cx).hovered_index(), Some(0));
    });
}

#[gpui_kit::test]
fn project_still_opens_git_from_the_menu_bar(cx: &mut TestAppContext) {
    let (mut visual, _) = open(cx);
    click(&mut visual, 59., 20.);
    hover_id(&mut visual, "keyide-main-menu-title-9");
    visual.update(|window, _| {
        let popup = window.find("keyide-menu-popup");
        assert!(popup.label().is_some_and(|label| label.starts_with("Git")));
        assert!(popup.bounds().size.width >= px(225.));
    });
}

#[gpui_kit::test]
fn closing_expanded_menu_restores_focus_so_hamburger_reopens(cx: &mut TestAppContext) {
    let (mut cx, menu) = open(cx);
    click(&mut cx, 59., 20.);
    cx.update(|_, cx| assert!(menu.read(cx).is_expanded()));
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| assert!(!menu.read(cx).is_expanded()));
    click(&mut cx, 59., 20.);
    cx.update(|window, cx| {
        assert!(
            menu.read(cx).is_expanded(),
            "Esc 关闭后焦点归还，点汉堡能再次展开"
        );
        assert!(window.try_find("keyide-expanded-overlay").is_some());
    });
}

#[gpui_kit::test]
fn debug_click_other_title(cx: &mut TestAppContext) {
    let (mut cx, menu) = open(cx);
    click(&mut cx, 59., 20.);
    click(&mut cx, 120., 20.);
    cx.update(|window, cx| {
        eprintln!(
            "selected={:?} expanded={} popup={:?}",
            menu.read(cx).selected_index(),
            menu.read(cx).is_expanded(),
            window.try_find("keyide-menu-popup").is_some()
        );
    });
}
