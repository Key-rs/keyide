//! 默认布局：哪些面板落在哪块区域、占多宽。
//!
//! 这里没有文件路径，也没有存档概念——只回答"首次启动长什么样"和
//! "存档不可用时退回哪里"。

use gpui_kit::component::dock::{DockArea, DockLayout, DockPlacement};
use gpui_kit::{App, Entity, Pixels, Window, px};

use crate::dock::panels;

/// 区域划分本身：数组顺序就是标签顺序。
pub const CENTER: [panels::PanelKind; 1] = [panels::PanelKind::Editor];
pub const LEFT: [panels::PanelKind; 2] = [panels::PanelKind::Project, panels::PanelKind::Structure];
pub const RIGHT: [panels::PanelKind; 1] = [panels::PanelKind::Targets];
pub const BOTTOM: [panels::PanelKind; 2] = [panels::PanelKind::Build, panels::PanelKind::Terminal];

/// 三块可停靠区的默认宽度；中心区没有独立宽度，故取零。
pub fn dock_size(placement: DockPlacement) -> Pixels {
    match placement {
        DockPlacement::Left => px(240.),
        DockPlacement::Right => px(220.),
        DockPlacement::Bottom => px(180.),
        DockPlacement::Center => px(0.),
    }
}

/// 默认布局在某区域**打开**的面板。注意这跟"某区域竖条上有几格"不是一回事——后者读
/// [`panels::rail`]，CLion 的竖条格子比打开的面板多（实测下组 7 枚，见 PLAN §2.5 第 4 档）。
pub fn panels_of(placement: DockPlacement) -> &'static [panels::PanelKind] {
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
pub fn placement_of(kind: panels::PanelKind) -> DockPlacement {
    kind.anchor()
}

/// 一块区域内的面板排成一个标签组：M2 不做区域内分栏。
fn group(placement: DockPlacement, cx: &mut App) -> DockLayout {
    panels_of(placement)
        .iter()
        .fold(DockLayout::tabs(), |layout, kind| {
            layout.panel_view(panels::handle(*kind, cx), cx)
        })
}

/// 把默认布局写进停靠区。首次启动、存档损坏、用户选择重置都走这里。
pub fn apply_default(dock_area: &Entity<DockArea>, window: &mut Window, cx: &mut App) {
    dock_area.update(cx, |area, cx| {
        area.set_center(group(DockPlacement::Center, cx), window, cx);
        for placement in DOCK_PLACEMENTS {
            area.set_dock(placement, group(placement, cx), window, cx);
            area.set_dock_size(placement, dock_size(placement), window, cx);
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
        for kind in &placed {
            assert_eq!(
                placed.iter().filter(|placed| *placed == kind).count(),
                1,
                "{kind:?} 在默认布局里出现次数不对"
            );
        }
    }

    #[test]
    fn the_center_holds_nothing_but_the_editor() {
        // 中心区一旦掺进侧栏面板，关闭编辑区时布局就没有落点了。
        assert_eq!(CENTER, [panels::PanelKind::Editor]);
    }

    #[test]
    fn side_docks_have_a_usable_width() {
        for placement in DOCK_PLACEMENTS {
            assert!(f32::from(dock_size(placement)) > 100.);
        }
        assert_eq!(f32::from(dock_size(DockPlacement::Center)), 0.);
    }

    #[test]
    fn every_panel_maps_back_to_the_region_it_sits_in() {
        for placement in DOCK_PLACEMENTS {
            for kind in panels_of(placement) {
                assert_eq!(placement_of(*kind), placement);
            }
        }
        assert_eq!(
            placement_of(panels::PanelKind::Editor),
            DockPlacement::Center,
            "编辑区不在三块侧栏里，只能落回中心区"
        );
    }
}
