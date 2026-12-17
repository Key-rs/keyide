//! 默认布局：哪些面板落在哪块区域、占多宽。
//!
//! 这里没有文件路径，也没有存档概念——只回答"首次启动长什么样"和
//! "存档不可用时退回哪里"。

use gpui_kit::component::dock::{DockArea, DockLayout, DockPlacement};
use gpui_kit::{App, Entity, Pixels, ReadGlobal as _, Size, Window, px};

use crate::dock::panels;
use crate::plugin::{PanelName, Registry};

/// 区域划分本身：数组顺序就是标签顺序。
pub const CENTER: [PanelName; 1] = [PanelName("editor")];
pub const LEFT: [PanelName; 2] = [PanelName("project"), PanelName("structure")];
pub const RIGHT: [PanelName; 1] = [PanelName("targets")];
pub const BOTTOM: [PanelName; 2] = [PanelName("build"), PanelName("terminal")];

/// 停靠区的默认**占比**，不是像素。
///
/// 平台侧从来没存过"左栏 240 像素"这类常量：`ToolWindowPane.setWeight` 拿
/// `rootPane.width`（LEFT/RIGHT）或 `rootPane.height`（TOP/BOTTOM）乘 weight 当 splitter
/// 首尺寸（`ToolWindowPane.kt:364-369`），weight 本身来自 V2 默认表的 `weight = 0.25f`
/// 与 `WindowInfoImpl.DEFAULT_WEIGHT = 0.33f`。用户拖动后 weight 会被实测比例覆盖并存档，
/// 那是运行态，本表只取默认那一档。
pub fn dock_weight(placement: DockPlacement) -> f32 {
    match placement {
        DockPlacement::Left | DockPlacement::Right => 0.25,
        DockPlacement::Bottom => 0.33,
        DockPlacement::Center => 0.,
    }
}

/// 按窗口内容尺寸把占比换算成该区域的默认尺寸。中心区没有独立尺寸，取零。
///
/// 截断而不是四舍五入，跟平台那句 `.toInt()` 保持一致。
pub fn dock_size_for(placement: DockPlacement, content: Size<Pixels>) -> Pixels {
    let axis = match placement {
        DockPlacement::Left | DockPlacement::Right => content.width,
        DockPlacement::Bottom => content.height,
        DockPlacement::Center => return px(0.),
    };
    px((f32::from(axis) * dock_weight(placement)).floor())
}

/// 默认布局在某区域**打开**的面板。注意这跟"某区域竖条上有几格"不是一回事——后者读
/// [`crate::plugin::Registry::rail`]，CLion 的竖条格子比打开的面板多（实测下组 7 枚，见 PLAN §2.5 第 4 档）。
pub fn panels_of(placement: DockPlacement) -> &'static [PanelName] {
    match placement {
        DockPlacement::Center => &CENTER,
        DockPlacement::Left => &LEFT,
        DockPlacement::Right => &RIGHT,
        DockPlacement::Bottom => &BOTTOM,
    }
}

/// 侧边停靠区按左、下、右铺开，中心区不在此列。
pub const DOCK_PLACEMENTS: [DockPlacement; 3] = [
    DockPlacement::Left,
    DockPlacement::Bottom,
    DockPlacement::Right,
];

/// 面板归属的竖条/中心区。出处只有注册表一处，这里只是转发，免得布局与注册表各存一份。
///
/// 与 [`panels_of`] 是两件事：注册表说这块面板属于底部竖条，不代表默认布局就把它打开了。
/// 没注册的名字没有归属，返回 `None`。
pub fn placement_of(registry: &Registry, name: PanelName) -> Option<DockPlacement> {
    registry.anchor_of(name)
}

/// 一块区域内的面板排成一个标签组：M2 不做区域内分栏。
fn group(placement: DockPlacement, window: &mut Window, cx: &mut App) -> DockLayout {
    panels_of(placement)
        .iter()
        .fold(DockLayout::tabs(), |layout, name| {
            match panels::handle(*name, window, cx) {
                Some(view) => layout.panel_view(view, cx),
                None => {
                    eprintln!("keyide: 默认布局里的面板 {} 没有注册，已跳过", name.0);
                    layout
                }
            }
        })
}

/// 把默认布局写进停靠区。首次启动、存档损坏、用户选择重置都走这里。
///
/// `content` 是算占比时用的那份内容尺寸，**不读 `window.bounds()`**：建窗之后我们还会把窗口
/// 改成默认尺寸，而那次改尺寸是异步的（`Window::resize` 只是往执行器丢一个 `SetWindowPos`），
/// 此刻实测值仍是系统给的初值。平台侧同一个位置靠"尺寸没定就推迟重试"绕开这个问题
/// （`ToolWindowPane.kt:345-362` 的 `runOnceWhenResized`），这里改成由调用方把目标尺寸递进来。
pub fn apply_default(
    dock_area: &Entity<DockArea>,
    content: Size<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    dock_area.update(cx, |area, cx| {
        area.set_center(group(DockPlacement::Center, window, cx), window, cx);
        for placement in DOCK_PLACEMENTS {
            // 该侧没有已注册的默认面板时（例如 minimal 产品没有 terminal/build/targets），
            // 不建空停靠区，中心区直接占满剩余空间；默认 CLion 表三侧都非空，外观不变。
            let present = panels_of(placement)
                .iter()
                .any(|name| Registry::global(cx).find(*name).is_some());
            if !present {
                continue;
            }
            area.set_dock(placement, group(placement, window, cx), window, cx);
            area.set_dock_size(placement, dock_size_for(placement, content), window, cx);
            // 三块侧栏都要能收起来，否则竖条按钮点"收起"会被停靠区拒绝。
            area.set_dock_collapsible(placement, true, window, cx);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_open_panel_lands_in_exactly_one_region() {
        // 口径从"注册表全集"收窄成"默认打开的子集"：注册了但没打开的面板照样上竖条，
        // 只是不该在标签组里凭空多出一格。
        let placed = DOCK_PLACEMENTS
            .iter()
            .flat_map(|placement| panels_of(*placement))
            .chain(&CENTER)
            .copied()
            .collect::<Vec<_>>();
        assert!(!placed.is_empty());
        for name in &placed {
            assert_eq!(
                placed.iter().filter(|placed| *placed == name).count(),
                1,
                "{} 在默认布局里出现次数不对",
                name.0
            );
        }
    }

    #[test]
    fn the_center_holds_nothing_but_the_editor() {
        // 中心区一旦掺进侧栏面板，关闭编辑区时布局就没有落点了。
        assert_eq!(CENTER, [PanelName("editor")]);
    }

    #[test]
    fn the_anchor_weights_are_the_platform_defaults() {
        // 出处不是像素而是比例：V2 默认表把 LEFT/RIGHT 每条都写成 `weight = 0.25f`
        // （`defaultToolWindowlayoutProvider.kt:277-300`），BOTTOM 那五条没写 weight，
        // 于是落 `WindowInfoImpl.DEFAULT_WEIGHT = 0.33f`（`WindowInfoImpl.kt:35`）。
        assert_eq!(dock_weight(DockPlacement::Left), 0.25);
        assert_eq!(dock_weight(DockPlacement::Right), 0.25);
        assert_eq!(dock_weight(DockPlacement::Bottom), 0.33);
        assert_eq!(dock_weight(DockPlacement::Center), 0.);
    }

    #[test]
    fn side_docks_take_a_fraction_of_the_matching_window_axis() {
        // `ToolWindowPane.setWeight`：LEFT/RIGHT 乘 `rootPane.width`、TOP/BOTTOM 乘
        // `rootPane.height`，再 `.toInt()` 截断（`ToolWindowPane.kt:364-369`）。
        // 轴选错或四舍五入都会在这里红：905 × 0.33 = 298.65，截断是 298 而不是 299。
        let content = Size {
            width: px(1200.),
            height: px(900.),
        };
        assert_eq!(dock_size_for(DockPlacement::Left, content), px(300.));
        assert_eq!(dock_size_for(DockPlacement::Right, content), px(300.));
        assert_eq!(dock_size_for(DockPlacement::Bottom, content), px(297.));
        assert_eq!(dock_size_for(DockPlacement::Center, content), px(0.));

        let taller = Size {
            width: px(1200.),
            height: px(905.),
        };
        assert_eq!(dock_size_for(DockPlacement::Bottom, taller), px(298.));
    }

    #[test]
    fn side_docks_have_a_usable_width() {
        let content = Size {
            width: px(1200.),
            height: px(900.),
        };
        for placement in DOCK_PLACEMENTS {
            assert!(f32::from(dock_size_for(placement, content)) > 100.);
        }
        assert_eq!(f32::from(dock_size_for(DockPlacement::Center, content)), 0.);
    }

    #[test]
    fn every_panel_maps_back_to_the_region_it_sits_in() {
        let registry = crate::plugins::full_registry();
        for placement in DOCK_PLACEMENTS {
            for name in panels_of(placement) {
                assert_eq!(placement_of(&registry, *name), Some(placement));
            }
        }
        assert_eq!(
            placement_of(&registry, PanelName("editor")),
            Some(DockPlacement::Center),
            "编辑区不在三块侧栏里，只能落回中心区"
        );
        // is_none 而不是 assert_eq!(.., None)：后者会被 clippy 判成告警，门禁是 -D warnings。
        assert!(
            placement_of(&registry, PanelName("nope")).is_none(),
            "没注册的名字没有归属"
        );
    }
}
