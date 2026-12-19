//! 根包产品注册表下的默认状态/移动回归（布局真源算法测试在 keyide-ui）。

use super::*;
use crate::plugin::PanelName;

#[test]
fn default_states_light_up_project_plus_structure_split_and_right_placeholders() {
    let registry = crate::plugins::full_registry();
    let states = default_states(&registry);
    let visible: Vec<&str> = states
        .iter()
        .filter(|state| state.visible)
        .map(|state| state.name.0)
        .collect();
    assert!(visible.contains(&"project"));
    assert!(visible.contains(&"structure"));
    assert!(visible.contains(&"build"));
    assert!(visible.contains(&"targets"));
    for hidden in [
        "commit",
        "pull-requests",
        "terminal",
        "problems",
        "notifications",
        "database",
        "python-console",
        "rust",
    ] {
        assert!(!visible.contains(&hidden), "{hidden} 不该默认可见");
    }
    let structure = states
        .iter()
        .find(|state| state.name == PanelName("structure"))
        .expect("structure 状态");
    assert_eq!(
        structure.anchor,
        gpui_kit::component::dock::DockPlacement::Left
    );
    assert!(structure.is_split);
    assert!(structure.visible);
    let right_names: Vec<&str> = group_contributions(
        &registry,
        gpui_kit::component::dock::DockPlacement::Right,
        false,
    )
    .into_iter()
    .map(|contribution| contribution.name.0)
    .collect();
    assert_eq!(
        right_names,
        [
            "notifications",
            "database",
            "python-console",
            "rust",
            "targets"
        ]
    );
}

#[test]
fn moving_a_tool_window_reanchors_reorders_and_switches_visibility() {
    use gpui_kit::component::dock::DockPlacement;

    let registry = crate::plugins::full_registry();
    let mut entries = default_states(&registry);
    assert!(apply_move(
        &mut entries,
        PanelName("structure"),
        DockPlacement::Right,
        1,
        false
    ));
    let moved = entries
        .iter()
        .find(|entry| entry.name == PanelName("structure"))
        .expect("structure 仍在状态里");
    assert_eq!(moved.anchor, DockPlacement::Right);
    assert_eq!(moved.order, 1);
    assert!(!moved.is_split);
    assert!(moved.visible);
    for hidden in [
        "notifications",
        "database",
        "python-console",
        "rust",
        "targets",
    ] {
        let entry = entries
            .iter()
            .find(|entry| entry.name == PanelName(hidden))
            .expect("右侧占位");
        assert!(!entry.visible, "{hidden} 应让位给拖入的工具窗");
    }
    let right_names: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.anchor == DockPlacement::Right && !entry.is_split)
        .map(|entry| entry.name.0)
        .collect();
    assert_eq!(
        right_names.len(),
        6,
        "结构移入后右侧原 5 枚 + 结构仍在同一组"
    );
    let left_primary: Vec<u32> = entries
        .iter()
        .filter(|entry| entry.anchor == DockPlacement::Left && !entry.is_split)
        .map(|entry| entry.order)
        .collect();
    assert_eq!(left_primary, [0, 1, 2]);
}

#[test]
fn moving_within_the_same_group_reorders_orders() {
    use gpui_kit::component::dock::DockPlacement;

    let registry = crate::plugins::full_registry();
    let mut entries = default_states(&registry);
    assert!(apply_move(
        &mut entries,
        PanelName("pull-requests"),
        DockPlacement::Left,
        0,
        false
    ));
    let ordered: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.anchor == DockPlacement::Left && !entry.is_split)
        .map(|entry| entry.name.0)
        .collect();
    assert_eq!(ordered.len(), 3);
    let pull = entries
        .iter()
        .find(|entry| entry.name == PanelName("pull-requests"))
        .unwrap();
    assert_eq!(pull.order, 0);
    assert!(pull.visible);
    assert!(
        !entries
            .iter()
            .find(|entry| entry.name == PanelName("project"))
            .unwrap()
            .visible
    );
}
