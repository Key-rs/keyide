//! 根包产品注册表下的默认布局区域归属回归（通用布局算法测试在 keyide-ui）。

use super::*;
use crate::plugin::PanelName;
use gpui_kit::component::dock::DockPlacement;

#[test]
fn every_panel_maps_back_to_the_region_it_sits_in() {
    let registry = crate::plugins::full_registry();
    for placement in [
        DockPlacement::Left,
        DockPlacement::Right,
        DockPlacement::Bottom,
    ] {
        for name in panels_of(placement) {
            assert_eq!(placement_of(&registry, *name), Some(placement));
        }
    }
    assert_eq!(
        placement_of(&registry, PanelName("editor")),
        Some(DockPlacement::Center),
        "编辑区不在三块侧栏里，只能落回中心区"
    );
    assert!(
        placement_of(&registry, PanelName("nope")).is_none(),
        "没注册的名字没有归属"
    );
}
