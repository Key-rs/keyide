//! 竖条渲染与拖拽占位序列回归测试。

use super::*;
use crate::dock::{dnd, locator};
use crate::plugin::{
    PanelFacts, PanelName, Registry, ToolWindowAnchor, ToolWindowContribution,
    ToolWindowDescriptor, ToolWindowExtensions,
};
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, Window, div, px, size,
};

/// 产品注册表按 `order` 排出的竖条格子序列（仅测试辅助）。
fn slots(registry: &Registry, anchor: DockPlacement) -> Vec<Slot> {
    let mut entries: Vec<_> = registry
        .rail(anchor)
        .into_iter()
        .map(|contribution| (contribution.name, contribution.split))
        .collect();
    entries.sort_by_key(|(name, is_split)| {
        (
            *is_split,
            registry.find(*name).map_or(u32::MAX, |c| c.order),
        )
    });
    slots_from(entries)
}

/// 只装一条竖条的最小窗口。生产入口是 `Workspace`，但这条契约只要"竖条在窗口里画过一帧"。
struct RailHarness {
    area: Entity<DockArea>,
    more: Entity<RailMoreMenu>,
    focus: gpui_kit::FocusHandle,
}

impl Render for RailHarness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::InteractiveElement as _;
        use keyide_ui::api::actions::builtin::FocusToolWindow;
        div()
            .size_full()
            .flex()
            .flex_row()
            .tab_group()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, action: &FocusToolWindow, window, cx| {
                this.area
                    .update(cx, |area, cx| locator::reveal(area, action.0, window, cx));
                cx.notify();
            }))
            .child(left_rail(&self.area, &self.more, window, cx))
            .child(div().flex_1())
            .child(right_rail(&self.area, &self.more, window, cx))
            .child(self.more.clone())
    }
}

fn open_rails(cx: &mut TestAppContext) -> AnyWindowHandle {
    open_rails_with_area(cx).0
}

fn open_rails_with_area(
    cx: &mut TestAppContext,
) -> (AnyWindowHandle, Entity<DockArea>, gpui_kit::FocusHandle) {
    cx.update(crate::app::init);
    let mut area = None;
    let mut focus = None;
    let window = cx.open_window(size(px(900.), px(600.)), |window, cx| {
        let this = cx.new(|cx| {
            DockArea::new(
                "rail-test",
                Some(crate::dock::persistence::LAYOUT_VERSION),
                window,
                cx,
            )
        });
        // 句柄要留一份给测试自己用，`RailHarness` 那份是给渲染的，不能 `take()` 掉。
        area = Some(this.clone());
        let more = cx.new(RailMoreMenu::new);
        let handle = cx.focus_handle();
        focus = Some(handle.clone());
        RailHarness {
            area: this,
            more,
            focus: handle,
        }
    });
    (
        window.into(),
        area.expect("上面刚建好"),
        focus.expect("焦点句柄"),
    )
}

fn open_rails_sized(
    cx: &mut TestAppContext,
    window_size: gpui_kit::Size<gpui_kit::Pixels>,
) -> (
    AnyWindowHandle,
    Entity<RailMoreMenu>,
    Entity<DockArea>,
    gpui_kit::FocusHandle,
) {
    cx.update(crate::app::init);
    let mut more = None;
    let mut area = None;
    let mut focus = None;
    let window = cx.open_window(window_size, |window, cx| {
        let this = cx.new(|cx| {
            DockArea::new(
                "rail-test",
                Some(crate::dock::persistence::LAYOUT_VERSION),
                window,
                cx,
            )
        });
        let menu = cx.new(RailMoreMenu::new);
        let handle = cx.focus_handle();
        focus = Some(handle.clone());
        more = Some(menu.clone());
        area = Some(this.clone());
        RailHarness {
            area: this,
            more: menu,
            focus: handle,
        }
    });
    (
        window.into(),
        more.expect("更多菜单句柄"),
        area.expect("停靠区"),
        focus.expect("焦点句柄"),
    )
}

/// 平台契约里的假插件工具窗口描述（运行时注册走这个）。
fn fake_descriptor() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("fake", "假面板", ToolWindowAnchor::Left, 9)
        .with_hint("测试用的贡献。")
        .with_icon(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>")
}

/// 直接操作产品投影注册表的测试夹具（与平台描述同字段 + 占位工厂）。
fn fake_contribution() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("fake"),
        title: "假面板",
        hint: "测试用的贡献。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Left,
        icon: Some(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
        closable: facts.closable,
        split: false,
        order: 9,
        plugin: "fake",
        factory: crate::dock::panels::placeholder_factory(facts),
        extensions: ToolWindowExtensions::NONE,
    }
}

#[gpui_kit::test]
fn the_rail_box_is_exactly_the_stripe_width(cx: &mut TestAppContext) {
    // 盒宽必须等于令牌宽度：外沿加一条 border 就把它撑成 42，整块停靠区跟着右移 1 像素，
    // 而 IDEA 的竖条与工具窗口是直接相邻的（无损图 x41 = 面板底色，没有亮线）。
    let handle = open_rails(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let want = f32::from(crate::theme::stripe(cx).width);
        for id in [RAIL_LEFT_ID, RAIL_RIGHT_ID] {
            let got = f32::from(window.find(id).bounds().size.width);
            assert_eq!(got, want, "{id} 的盒宽被描边撑大了");
        }
    })
    .unwrap();
}

#[test]
fn the_separator_takes_a_slot_of_its_own() {
    // 分隔线不是叠在按钮上画一线，它是**占一格高度**的插入式组件（`StripeButtonSeparator`
    // 的首选尺寸 32×11），它后面的格子整体下移。落点必须先建模成序列才数得对。
    let registry = crate::plugins::full_registry();
    assert_eq!(
        slots(&registry, DockPlacement::Left),
        [
            Slot::Panel(PanelName("project")),
            Slot::Panel(PanelName("commit")),
            Slot::Panel(PanelName("search")),
            Slot::Panel(PanelName("pull-requests")),
            Slot::Separator,
            Slot::Panel(PanelName("structure")),
        ]
    );
}

#[test]
fn bottom_primary_and_split_buttons_go_to_opposite_stripes() {
    let entries = vec![
        (PanelName("build"), false),
        (PanelName("database"), true),
        (PanelName("terminal"), false),
        (PanelName("problems"), false),
    ];
    assert_eq!(
        slots_in_group_from(entries.clone(), false),
        [
            Slot::Panel(PanelName("build")),
            Slot::Panel(PanelName("terminal")),
            Slot::Panel(PanelName("problems")),
        ],
        "底部主组按钮在左竖条末端"
    );
    assert_eq!(
        slots_in_group_from(entries, true),
        [Slot::Panel(PanelName("database"))],
        "底部 split 组按钮在右竖条末端"
    );
}

#[test]
fn drop_preview_inserts_placeholder_at_target_order_and_keeps_separator() {
    let base = vec![
        Slot::Panel(PanelName("project")),
        Slot::Panel(PanelName("commit")),
        Slot::Separator,
        Slot::Panel(PanelName("structure")),
    ];
    let primary = with_drop_preview(
        base.clone(),
        dnd::DropTarget {
            anchor: DockPlacement::Left,
            is_split: false,
            order: 1,
        },
        None,
    );
    assert_eq!(
        primary,
        [
            Slot::Panel(PanelName("project")),
            Slot::DropPlaceholder,
            Slot::Panel(PanelName("commit")),
            Slot::Separator,
            Slot::Panel(PanelName("structure")),
        ]
    );
    let split = with_drop_preview(
        base,
        dnd::DropTarget {
            anchor: DockPlacement::Left,
            is_split: true,
            order: 0,
        },
        None,
    );
    assert_eq!(
        split,
        [
            Slot::Panel(PanelName("project")),
            Slot::Panel(PanelName("commit")),
            Slot::Separator,
            Slot::DropPlaceholder,
            Slot::Panel(PanelName("structure")),
        ]
    );
    let no_separator = vec![Slot::Panel(PanelName("targets"))];
    let new_split = with_drop_preview(
        no_separator.clone(),
        dnd::DropTarget {
            anchor: DockPlacement::Right,
            is_split: true,
            order: 0,
        },
        None,
    );
    assert_eq!(
        new_split,
        [
            Slot::Panel(PanelName("targets")),
            Slot::Separator,
            Slot::DropPlaceholder,
        ],
        "split 落点即使还没有 split 按钮也要出现蓝色分隔线与占位块"
    );
    let new_primary = with_drop_preview(
        no_separator,
        dnd::DropTarget {
            anchor: DockPlacement::Right,
            is_split: false,
            order: 1,
        },
        None,
    );
    assert_eq!(
        new_primary,
        [
            Slot::Panel(PanelName("targets")),
            Slot::DropPlaceholder,
            Slot::Separator,
        ]
    );
    let bottom = with_drop_preview(
        vec![],
        dnd::DropTarget {
            anchor: DockPlacement::Bottom,
            is_split: true,
            order: 0,
        },
        Some(true),
    );
    assert_eq!(bottom, [Slot::DropPlaceholder]);
}

#[test]
fn a_stripe_without_a_split_cell_draws_no_separator() {
    // V2 默认表只给 `Structure` 设了 `isSplit`，其余竖条全是普通按钮格子。
    let registry = crate::plugins::full_registry();
    for anchor in [DockPlacement::Right, DockPlacement::Bottom] {
        assert!(
            slots(&registry, anchor)
                .iter()
                .all(|slot| matches!(slot, Slot::Panel(_))),
            "{anchor:?} 竖条上冒出了分隔线"
        );
    }
}

#[test]
fn the_panel_slots_keep_the_registry_order() {
    let registry = crate::plugins::full_registry();
    for anchor in [
        DockPlacement::Left,
        DockPlacement::Bottom,
        DockPlacement::Right,
    ] {
        let names = slots(&registry, anchor)
            .iter()
            .filter_map(|slot| match slot {
                Slot::Panel(name) => Some(*name),
                Slot::Separator | Slot::DropPlaceholder => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            registry
                .rail(anchor)
                .into_iter()
                .map(|contribution| contribution.name)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_plugin_contribution_takes_a_rail_slot_without_touching_the_core() {
    let mut registry = crate::plugins::full_registry();
    registry
        .accept(fake_contribution())
        .expect("假插件的贡献不该被拒");
    let names = slots(&registry, DockPlacement::Left)
        .iter()
        .filter_map(|slot| match slot {
            Slot::Panel(name) => Some(name.0),
            Slot::Separator | Slot::DropPlaceholder => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "project",
            "commit",
            "search",
            "pull-requests",
            "fake",
            "structure",
        ],
        "非 split 组按 order 排在前面，split 组在分隔线之后"
    );
    // 默认布局是框架自己的定表（平台的 defaultToolWindowlayoutProvider），
    // 插件面板不会被自动打开——要靠竖条按钮或 reveal 显出来。
    assert!(
        !crate::dock::layout::panels_of(DockPlacement::Left).contains(&PanelName("fake")),
        "插件面板不该凭空出现在默认布局里"
    );
}

#[gpui_kit::test]
fn rail_overflow_moves_tail_panels_into_more_menu_and_selection_reveals_panel(
    cx: &mut TestAppContext,
) {
    // 380 高窗口：内容区 = 380 - 标题栏 40 - 状态栏 32 = 308；底部左组占 3 格，
    // 左竖条上组只放得下前两格 + 一格“更多”按钮。
    let (handle, more, area, focus) = open_rails_sized(cx, size(px(900.), px(340.)));
    cx.update_window(handle, |_, window, cx| {
        focus.focus(window, cx);
        window.render_frame(cx);
        assert!(
            window.try_find("rail-more-left").is_some(),
            "溢出时显示更多按钮"
        );
        assert!(window.try_find("rail-cell-project").is_some());
        assert!(window.try_find("rail-cell-commit").is_some());
        assert!(
            window.try_find("rail-cell-search").is_none(),
            "溢出的搜索按钮不直接绘制在竖条上"
        );
        assert!(
            window.try_find("rail-cell-pull-requests").is_none(),
            "溢出的 PR 按钮不直接绘制在竖条上"
        );
        assert!(window.try_find("rail-cell-structure").is_none());
        let more_bounds = window.find("rail-more-left").bounds();
        let rail_bounds = window.find(RAIL_LEFT_ID).bounds();
        assert!(
            (f32::from(more_bounds.size.width) - f32::from(rail_bounds.size.width)).abs() <= 1.0,
            "更多按钮与竖条同宽"
        );
        window.click("rail-more-left", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(more.read(cx).is_open(), "点击更多按钮打开溢出菜单");
        assert_eq!(more.read(cx).placement(), Some(DockPlacement::Left));
        let ids: Vec<_> = more.read(cx).items().iter().map(|i| i.name.0).collect();
        assert_eq!(ids, vec!["search", "pull-requests", "structure"]);
        let menu = window.find("rail-more-menu").bounds();
        assert_eq!(f32::from(menu.size.width), 220.0);
        assert!(
            window.try_find("rail-more-item-pull-requests").is_some(),
            "溢出菜单列出被收入的面板"
        );
        assert!(window.try_find("rail-more-item-search").is_some());
        assert!(window.try_find("rail-more-item-structure").is_some());
        // 键盘 Down + Down + Enter 选择第三项（structure）→ 展开左栏并聚焦。
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!more.read(cx).is_open(), "选择后关闭溢出菜单");
        assert!(window.try_find("rail-more-menu").is_none());
        assert!(
            locator::panel_id_for(
                area.read(cx),
                PanelName("structure"),
                crate::workspace_runtime::host_window_id(window),
                cx,
            )
            .is_some(),
            "选择溢出项后 structure 面板展开"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn disabled_rail_panel_is_inert_and_exposed_as_disabled(cx: &mut TestAppContext) {
    struct DisableCommit;
    impl RailAvailability for DisableCommit {
        fn is_enabled(&self, name: PanelName, _cx: &gpui_kit::App) -> bool {
            name != PanelName("commit")
        }
    }

    let (handle, area, focus) = open_rails_with_area(cx);
    cx.update(|cx| install_rail_availability(cx, std::rc::Rc::new(DisableCommit)));
    cx.update_window(handle, |_, window, cx| {
        focus.focus(window, cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("rail-cell-commit").disabled(),
            Some(true),
            "禁用面板暴露 disabled 语义"
        );
        assert_ne!(
            window.find("rail-cell-project").disabled(),
            Some(true),
            "可用面板不标记 disabled"
        );
        assert!(
            locator::panel_id_for(
                area.read(cx),
                PanelName("commit"),
                crate::workspace_runtime::host_window_id(window),
                cx
            )
            .is_none()
        );
        window.click("rail-cell-commit", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            locator::panel_id_for(
                area.read(cx),
                PanelName("commit"),
                crate::workspace_runtime::host_window_id(window),
                cx,
            )
            .is_none(),
            "禁用面板点击不展开"
        );
        window.click("rail-cell-project", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            locator::panel_id_for(
                area.read(cx),
                PanelName("project"),
                crate::workspace_runtime::host_window_id(window),
                cx,
            )
            .is_some(),
            "可用面板点击正常展开"
        );
    })
    .unwrap();
    cx.update(clear_rail_availability);
}

#[gpui_kit::test]
fn a_runtime_plugin_panel_can_be_revealed(cx: &mut TestAppContext) {
    let (handle, area, _) = open_rails_with_area(cx);
    cx.update(|cx| {
        let application = keyide_ui::api::host::current_application(cx)
            .expect("内核已装配")
            .clone();
        let contribution = fake_descriptor();
        let order = i32::try_from(contribution.order).unwrap_or(i32::MAX);
        application
            .extensions()
            .register(
                &crate::plugin::TOOL_WINDOW_EP,
                keyide_platform::plugin::PluginId("fake"),
                order,
                contribution,
            )
            .expect("假插件的贡献被拒了");
        let (registry, failures) = crate::plugin::Registry::from_extensions(&application);
        assert!(failures.is_empty(), "{failures:?}");
        cx.set_global(registry);
    });
    cx.update_window(handle, |_, window, cx| {
        let name = PanelName("fake");
        assert!(
            locator::panel_id_for(
                area.read(cx),
                name,
                crate::workspace_runtime::host_window_id(window),
                cx
            )
            .is_none(),
            "假面板不该凭空出现在布局里"
        );
        area.update(cx, |area, cx| locator::reveal(area, name, window, cx));
        assert!(
            locator::panel_id_for(
                area.read(cx),
                name,
                crate::workspace_runtime::host_window_id(window),
                cx
            )
            .is_some(),
            "reveal 之后假面板应当落进左栏"
        );
    })
    .unwrap();
}
