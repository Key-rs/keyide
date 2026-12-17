//! 边缘竖条：CLion 的工具窗口按钮条（主题里叫 stripe）。
//!
//! gpui-kit 没有这个部件——`Sidebar` 是"整条侧栏收成图标宽"的应用导航，而 CLion 的竖条
//! 永远在，收起的是它旁边那块工具窗口，归 `DockArea` 管（PLAN §2.2）。尺寸与配色全部取自
//! `theme::stripe`，点击一律发 [`FocusToolWindow`]，与快捷键共用同一个处理函数。
//! 格子内容读**注册表** `plugin::Registry::rail`，不是"当前打开了哪些面板"——CLion 下组摆了 7 枚
//! 按钮，底下同时打开的工具窗口并没有 7 块。
//!
//! 竖条**只有左右两条**，不是一条独立横条：底部工具窗口主组的按钮排在左竖条末端，
//! split 组（底部右半区）的按钮排在右竖条末端。依据是 platform 源码
//! `ToolWindowPaneNewButtonManager.getStripeFor`
//! （`BOTTOM -> if (isSplit) right else left`）。

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::Icon;
use gpui_kit::component::Selectable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockPlacement};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, ClickEvent, Div, ElementId, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, ReadGlobal as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::dock::dnd::{self, ToolWindowDrag, ToolWindowDragPreview};
use crate::dock::{FocusToolWindow, locator, tool_windows};
use crate::plugin::{PanelName, Registry};
use crate::theme::{self, Stripe};

/// 左竖条：上组是左侧工具窗口（主组 + split 上下），下组是底部工具窗口主组。
pub fn left_rail(area: &Entity<DockArea>, window: &Window, cx: &App) -> impl IntoElement {
    column(
        area,
        DockPlacement::Left,
        Some((DockPlacement::Bottom, false)),
        window,
        cx,
    )
}

/// 右竖条：上组是右侧工具窗口（主组 + split 上下），下组是底部工具窗口 split 组。
pub fn right_rail(area: &Entity<DockArea>, window: &Window, cx: &App) -> impl IntoElement {
    column(
        area,
        DockPlacement::Right,
        Some((DockPlacement::Bottom, true)),
        window,
        cx,
    )
}

/// 竖条盒自己的元素 id。渲染路径用不上，是给测试量盒宽留的落点
/// （见 `the_rail_box_is_exactly_the_stripe_width`）。
const RAIL_LEFT_ID: &str = "keyide-rail-left";
const RAIL_RIGHT_ID: &str = "keyide-rail-right";

fn column(
    area: &Entity<DockArea>,
    top: DockPlacement,
    bottom: Option<(DockPlacement, bool)>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let rail = theme::stripe(cx);
    let state = area.read(cx);
    let strip = div().h_full().flex().flex_col();

    let top_section = section(area, top, None, slots_in(cx, top), rail, state, window, cx).flex_1();
    let strip = match bottom {
        Some((bottom, fixed_split)) => strip.child(top_section).child(section(
            area,
            bottom,
            Some(fixed_split),
            slots_in_group(cx, bottom, fixed_split),
            rail,
            state,
            window,
            cx,
        )),
        None => strip.child(top_section),
    };
    strip
        .id(match top {
            DockPlacement::Left => RAIL_LEFT_ID,
            DockPlacement::Right => RAIL_RIGHT_ID,
            DockPlacement::Bottom | DockPlacement::Center => RAIL_LEFT_ID,
        })
        .test_support()
}

/// 竖条上一格画什么：按钮格子，还是分隔线格子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Panel(PanelName),
    Separator,
}

/// 一条竖条的格子序列 = 注册表按 `order` 排好的顺序 + 分隔线按 `split` 插进去。
///
/// 分隔线在平台侧是**占一格高度的组件**，不是叠在按钮上画一线：`StripeButtonSeparator`
/// 的首选尺寸就是 32×11，它后面的格子整体下移（PLAN §2.5 第 6 档）。所以这里把它排进序列，
/// 而不是在画按钮时顺手画一笔——那样算不出真实的累计偏移。
fn slots_from(entries: impl IntoIterator<Item = (PanelName, bool)>) -> Vec<Slot> {
    let mut out = Vec::new();
    let mut split_started = false;
    for (name, is_split) in entries {
        if is_split && !split_started {
            out.push(Slot::Separator);
            split_started = true;
        }
        out.push(Slot::Panel(name));
    }
    out
}

#[cfg(test)]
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

fn slots_in(cx: &App, anchor: DockPlacement) -> Vec<Slot> {
    slots_from(tool_windows::rail_slots(cx, anchor))
}

fn slots_in_group(cx: &App, anchor: DockPlacement, is_split: bool) -> Vec<Slot> {
    slots_in_group_from(tool_windows::rail_slots(cx, anchor), is_split)
}

fn slots_in_group_from(
    entries: impl IntoIterator<Item = (PanelName, bool)>,
    is_split: bool,
) -> Vec<Slot> {
    entries
        .into_iter()
        .filter(|(_, split)| *split == is_split)
        .map(|(name, _)| Slot::Panel(name))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn drop_indicator_offset(
    slots: &[Slot],
    rail: &Stripe,
    target: dnd::DropTarget,
    fixed_split: Option<bool>,
) -> Pixels {
    let mut y = px(0.);
    let mut in_split = fixed_split.unwrap_or(false);
    let mut index = 0usize;
    for slot in slots {
        match slot {
            Slot::Separator => {
                if fixed_split.is_none() {
                    in_split = true;
                }
                y += rail.separator_box_height;
            }
            Slot::Panel(_) => {
                if in_split == target.is_split && index == target.order as usize {
                    return y;
                }
                if in_split == target.is_split {
                    index += 1;
                }
                y += rail.cell_height;
            }
        }
    }
    y
}

#[allow(clippy::too_many_arguments)]
fn section(
    area: &Entity<DockArea>,
    anchor: DockPlacement,
    fixed_split: Option<bool>,
    slots: Vec<Slot>,
    rail: &Stripe,
    state: &DockArea,
    window: &Window,
    cx: &App,
) -> gpui_kit::Stateful<Div> {
    let matches_target = move |target: dnd::DropTarget| {
        target.anchor == anchor && fixed_split.is_none_or(|fixed| target.is_split == fixed)
    };
    let drop_target = dnd::feedback(cx).and_then(|(target, _)| {
        matches_target(target).then_some((
            target,
            drop_indicator_offset(&slots, rail, target, fixed_split),
        ))
    });
    let section_ix = anchor as usize * 2 + usize::from(fixed_split == Some(true));
    let mut section = div()
        .id(("rail-section", section_ix))
        .relative()
        .flex()
        .flex_col();
    for slot in slots {
        match slot {
            Slot::Separator => section = section.child(separator(rail)),
            Slot::Panel(name) => {
                if let Some(cell) = cell(name, rail, state, window, cx) {
                    section = section.child(cell);
                }
            }
        }
    }
    if let Some((_target, top)) = drop_target {
        section = section.child(
            div()
                .id(("rail-drop-indicator", section_ix))
                .test_support()
                .absolute()
                .left_0()
                .top(top)
                .right_0()
                .h(px(2.))
                .bg(theme::settings(cx).link),
        );
    }
    let drop_area = area.clone();
    section
        .on_drag_move::<ToolWindowDrag>(move |drag, _window, cx| {
            dnd::update_rail_section_feedback(
                cx,
                anchor,
                fixed_split,
                drag.bounds,
                drag.event.position,
            );
        })
        .on_drop::<ToolWindowDrag>(move |drag, window, cx| {
            let target = dnd::feedback(cx)
                .map(|(target, _)| target)
                .filter(|target| matches_target(*target))
                .unwrap_or_else(|| {
                    let is_split = fixed_split.unwrap_or(false);
                    let order = if fixed_split.is_some() {
                        tool_windows::group_entries(cx, anchor, is_split).len() as u32
                    } else {
                        0
                    };
                    dnd::DropTarget {
                        anchor,
                        is_split,
                        order,
                    }
                });
            dnd::commit_move(&drop_area, drag.name, target, window, cx);
        })
}

/// 一格分隔线：盒宽吃满竖条、盒高取 `separator-box-height`，线段 24×1 在盒内居中。
///
/// 居中跟平台算法等价：源码是 `padding.left + (paintAreaWidth - 24) / 2`，而左右 padding 相等，
/// 所以在整盒里居中得到的仍是 x8.5..32.5（实测 x8..31，PLAN §2.5 第 6 档）。
fn separator(rail: &Stripe) -> impl IntoElement {
    div()
        .w(rail.width)
        .h(rail.separator_box_height)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(rail.separator_width)
                .h(rail.separator_height)
                .bg(rail.separator),
        )
}

/// 一格竖条按钮：整格接受点击，高亮是格内一枚 30×30 的圆角块（PLAN §2.5 第 5 档）。
///
/// 拆成「块 + 透明按钮」两层是不得已：gpui-kit 把按钮的状态底色铺满整个按钮盒，改颜色改不出
/// 内缩的形状。块由这里画，点击、焦点、tooltip 仍然只有 `Button` 一份，不重复派发。
///
/// 用 `custom` 而不是 `ghost`：ghost 的 hover 底色写在**状态样式**里，调用点的 `.bg()` 只进
/// base 层，顶得住 selected（selected 状态末尾会 replay 调用方样式）顶不住 hover。
/// `custom` 变体的 normal/hover/pressed 三档底色默认全是透明，形状才轮得到我们说话。
///
/// 图标落点靠内缩 padding 对齐：内容盒就是那块 30×30，`Button` 把图标在内容盒居中，
/// 于是字形中心落在格内 (20, 20)，与 CLion 实测的 x10..29 一致。
fn cell(
    name: PanelName,
    rail: &Stripe,
    area: &DockArea,
    window: &Window,
    cx: &App,
) -> Option<impl IntoElement> {
    let contribution = Registry::global(cx).find(name)?;
    // 图标是 CLion 安装包里逐字节提出的 SVG（出处见各插件单元的 `icon` 字段）。GPUI 只取
    // alpha 掩模再按 text_color 单色染——竖条字形正好是单色资产，染色即原效果；
    // 前景色仍走按钮的 foreground/text_color，selected 与 hover 不变。
    let icon = Icon::default().data(contribution.icon?);
    let shown = locator::is_shown(area, name, cx);
    let focused = shown && locator::is_focused(area, name, window, cx);
    let group = SharedString::from(format!("rail-{}", name.0));
    let fg = if shown { rail.icon_selected } else { rail.icon };
    let block_bg = if focused {
        rail.focused_bg
    } else if shown {
        rail.highlight
    } else {
        Hsla::transparent_black()
    };
    // 块在 41 宽的格里是左 5 右 6，不是左右均分，所以右边距从令牌算而不能照抄内缩。
    let inset = rail.highlight_inset;
    let block = rail.highlight_size;
    let pad_right = px(f32::from(rail.width) - f32::from(inset) - f32::from(block));
    let pad_bottom = px(f32::from(rail.cell_height) - f32::from(inset) - f32::from(block));

    let title = SharedString::from(contribution.title);
    let drag = ToolWindowDrag { name };
    Some(
        div()
            .id(("rail-cell", name.0.as_ptr() as usize))
            .relative()
            .w(rail.width)
            .h(rail.cell_height)
            .group(group.clone())
            .on_drag(drag, move |_, _, _, cx| {
                dnd::clear_feedback(cx);
                cx.new(|_| ToolWindowDragPreview::new(title.clone()))
            })
            .child(
                div()
                    .absolute()
                    .top(inset)
                    .left(inset)
                    .w(block)
                    .h(block)
                    .rounded(rail.highlight_radius)
                    .bg(block_bg)
                    .when(!shown, |this| {
                        this.group_hover(&group, |this| this.bg(rail.highlight_hover))
                    }),
            )
            .child(
                Button::new(ElementId::Name(SharedString::from(name.0)))
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(fg)
                            .hover_foreground(fg),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(rail.width)
                    .h(rail.cell_height)
                    .pt(inset)
                    .pb(pad_bottom)
                    .pl(inset)
                    .pr(pad_right)
                    .with_size(theme::button_icon_token(rail.icon_size))
                    .icon(icon)
                    .tooltip(contribution.title)
                    .selected(shown)
                    .text_color(fg)
                    .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        if crate::debug_log::enabled() {
                            let focused = window.focused(cx).map(|handle| {
                                format!("{handle:?} rendered={}", handle.is_rendered(window))
                            });
                            crate::debug_log!("rail click name={} focused={focused:?}", name.0);
                        }
                        window.dispatch_action(Box::new(FocusToolWindow(name)), cx);
                    }),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{PanelFacts, ToolWindowContribution};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AnyWindowHandle, Context, Render, TestAppContext, size};

    /// 只装一条竖条的最小窗口。生产入口是 `Workspace`，但这条契约只要"竖条在窗口里画过一帧"。
    struct RailHarness {
        area: Entity<DockArea>,
    }

    impl Render for RailHarness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_row()
                .child(left_rail(&self.area, window, cx))
                .child(div().flex_1())
                .child(right_rail(&self.area, window, cx))
        }
    }

    fn open_rails(cx: &mut TestAppContext) -> AnyWindowHandle {
        open_rails_with_area(cx).0
    }

    fn open_rails_with_area(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<DockArea>) {
        cx.update(crate::app::init);
        let mut area = None;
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
            RailHarness { area: this }
        });
        (window.into(), area.expect("上面刚建好"))
    }

    /// 缝是真的：一个测试用的假插件贡献一块面板，核心一行不改。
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
        }
    }

    #[gpui_kit::test]
    fn the_rail_box_is_exactly_the_stripe_width(cx: &mut TestAppContext) {
        // 盒宽必须等于令牌宽度：外沿加一条 border 就把它撑成 42，整块停靠区跟着右移 1 像素，
        // 而 CLion 的竖条与工具窗口是直接相邻的（无损图 x41 = 面板底色，没有亮线）。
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
                    Slot::Separator => None,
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
                Slot::Separator => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            ["project", "commit", "pull-requests", "fake", "structure"],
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
    fn a_runtime_plugin_panel_can_be_revealed(cx: &mut TestAppContext) {
        let (handle, area) = open_rails_with_area(cx);
        cx.update(|cx| {
            let application = crate::kernel::application(cx).expect("内核已装配").clone();
            let contribution = fake_contribution();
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
                locator::panel_id(area.read(cx), name, cx).is_none(),
                "假面板不该凭空出现在布局里"
            );
            area.update(cx, |area, cx| locator::reveal(area, name, window, cx));
            assert!(
                locator::panel_id(area.read(cx), name, cx).is_some(),
                "reveal 之后假面板应当落进左栏"
            );
        })
        .unwrap();
    }
}
