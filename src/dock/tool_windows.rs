//! 工具窗口状态：CLion 的每边主组 + split 组模型。
//!
//! 每块贡献按 `anchor`（左/右/底）与 `split`（副组）落在最多两个组里；一个组内同时只显示
//! 一个工具窗口（活动索引决定），其余面板通过全局隐藏集合在渲染层过滤掉，避免一个组里
//! 出现多枚 tab chip。主组与副组同时可见时，布局构建器把它们放进同一个 split。

use std::collections::BTreeSet;

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{App, Global};

use crate::plugin::{PanelName, Registry, ToolWindowContribution};

/// 一块工具窗口的当前布局状态。`visible` 表示它在所属组里是否为当前显示的那一块。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolWindowState {
    pub name: PanelName,
    pub anchor: DockPlacement,
    pub order: u32,
    pub is_split: bool,
    pub visible: bool,
}

#[derive(Default)]
struct HiddenToolWindows(BTreeSet<String>);

impl Global for HiddenToolWindows {}

/// 面板是否可见。没有安装隐藏集合时（无头夹具直接建 DockArea）一律可见。
pub fn is_visible(cx: &App, name: PanelName) -> bool {
    cx.try_global::<HiddenToolWindows>()
        .is_none_or(|hidden| !hidden.0.contains(name.0))
}

/// 当前隐藏集合的快照，用于持久化与比较。
pub fn hidden_snapshot(cx: &App) -> Vec<String> {
    cx.try_global::<HiddenToolWindows>()
        .map(|hidden| hidden.0.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn install_hidden<S: Into<String>>(names: impl IntoIterator<Item = S>, cx: &mut App) {
    let hidden = names.into_iter().map(Into::into).collect();
    cx.set_global(HiddenToolWindows(hidden));
}

pub fn set_hidden(name: PanelName, hidden: bool, cx: &mut App) {
    let mut set = cx
        .try_global::<HiddenToolWindows>()
        .map(|current| current.0.clone())
        .unwrap_or_default();
    if hidden {
        set.insert(name.0.to_string());
    } else {
        set.remove(name.0);
    }
    cx.set_global(HiddenToolWindows(set));
}

/// 同一竖条、同一个 split 组里的贡献，按 `order` 排好。
pub fn group_contributions(
    registry: &Registry,
    anchor: DockPlacement,
    is_split: bool,
) -> Vec<&ToolWindowContribution> {
    let mut out: Vec<_> = registry
        .tool_windows()
        .iter()
        .filter(|contribution| {
            contribution.anchor == anchor
                && contribution.split == is_split
                && anchor != DockPlacement::Center
        })
        .collect();
    out.sort_by_key(|contribution| contribution.order);
    out
}

fn preferred_name(anchor: DockPlacement, is_split: bool) -> Option<&'static str> {
    match (anchor, is_split) {
        (DockPlacement::Left, false) => Some("project"),
        (DockPlacement::Left, true) => Some("structure"),
        (DockPlacement::Bottom, false) => Some("build"),
        (DockPlacement::Bottom, true) => None,
        (DockPlacement::Right, false) => Some("targets"),
        (DockPlacement::Right, true) => None,
        _ => None,
    }
}

/// 一个组默认显示哪一块：优先平台/产品默认表里的那块，否则取组里第一块有竖条图标的。
pub fn default_visible_in_group(
    registry: &Registry,
    anchor: DockPlacement,
    is_split: bool,
) -> Option<PanelName> {
    let group = group_contributions(registry, anchor, is_split);
    let preferred = preferred_name(anchor, is_split);
    group
        .iter()
        .find(|contribution| Some(contribution.name.0) == preferred)
        .or_else(|| {
            group
                .iter()
                .find(|contribution| contribution.icon.is_some())
                .or_else(|| group.first())
        })
        .map(|contribution| contribution.name)
}

/// 注册表投影出的默认工具窗口状态（含默认可见项）。
pub fn default_states(registry: &Registry) -> Vec<ToolWindowState> {
    let mut states = Vec::new();
    for anchor in [
        DockPlacement::Left,
        DockPlacement::Bottom,
        DockPlacement::Right,
    ] {
        for is_split in [false, true] {
            let group = group_contributions(registry, anchor, is_split);
            let visible = default_visible_in_group(registry, anchor, is_split);
            for contribution in group {
                states.push(ToolWindowState {
                    name: contribution.name,
                    anchor,
                    order: contribution.order,
                    is_split,
                    visible: Some(contribution.name) == visible,
                });
            }
        }
    }
    states
}

/// 给默认布局用：所有不在默认可见集合里的工具窗口初始隐藏。
pub fn install_default_hidden(registry: &Registry, cx: &mut App) {
    let hidden: Vec<String> = default_states(registry)
        .into_iter()
        .filter(|state| !state.visible)
        .map(|state| state.name.0.to_string())
        .collect();
    install_hidden(hidden, cx);
}

/// 把 `anchor` 的 `split` 组里除 `keep` 以外的工具窗口都隐藏，并显示 `keep`。
pub fn show_in_group(
    registry: &Registry,
    anchor: DockPlacement,
    is_split: bool,
    keep: PanelName,
    cx: &mut App,
) {
    let mut set = cx
        .try_global::<HiddenToolWindows>()
        .map(|current| current.0.clone())
        .unwrap_or_default();
    for contribution in group_contributions(registry, anchor, is_split) {
        if contribution.name == keep {
            set.remove(contribution.name.0);
        } else {
            set.insert(contribution.name.0.to_string());
        }
    }
    set.remove(keep.0);
    cx.set_global(HiddenToolWindows(set));
}

/// 从已加载的 DockArea 树里算出默认隐藏集合：每个 tags 节点的活动面板可见，其余隐藏。
pub fn hidden_from_area(
    area: &gpui_kit::component::dock::DockArea,
    registry: &Registry,
    cx: &App,
) -> Vec<String> {
    let mut visible = BTreeSet::new();
    for anchor in [
        DockPlacement::Left,
        DockPlacement::Bottom,
        DockPlacement::Right,
        DockPlacement::Center,
    ] {
        let Some(tree) = area.layout(anchor) else {
            continue;
        };
        for node in tree.node_ids() {
            let Some(node) = tree.find_node(node) else {
                continue;
            };
            if let gpui_kit::component::dock::PaneRef::Tabs { panels, active_ix } = node.kind()
                && let Some(id) = panels.get(active_ix)
                && let Some(panel) = area.panel(*id)
            {
                visible.insert(panel.panel_name(cx).to_string());
            }
        }
    }
    registry
        .tool_windows()
        .iter()
        .filter(|contribution| contribution.anchor != DockPlacement::Center)
        .filter(|contribution| !visible.contains(contribution.name.0))
        .map(|contribution| contribution.name.0.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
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
        assert_eq!(structure.anchor, DockPlacement::Left);
        assert!(structure.is_split);
        assert!(structure.visible);
        let database = states
            .iter()
            .find(|state| state.name == PanelName("database"))
            .expect("database 状态");
        assert_eq!(database.anchor, DockPlacement::Right);
        assert!(!database.is_split);
        assert!(!database.visible);
        let right_names: Vec<&str> = group_contributions(&registry, DockPlacement::Right, false)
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
}
