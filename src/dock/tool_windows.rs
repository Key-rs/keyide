//! 工具窗口布局状态：CLion 的每边主组 + split 组模型。
//!
//! 每块贡献按 `anchor`（左/右/底）、`is_split`（副组）与 `order` 落在最多两个组里；
//! 一个组内同时只显示一个工具窗口（`visible` 决定），其余面板在渲染层隐藏，避免一个组里
//! 出现多枚 tab chip。主组与副组同时可见时，布局构建器把它们放进同一个 split。

use std::collections::BTreeSet;

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{App, Global, ReadGlobal as _};
use serde::{Deserialize, Serialize};

use crate::plugin::{PanelName, Registry, ToolWindowContribution};
use crate::workspace_runtime::WorkspaceHandle;

/// 一块工具窗口的当前布局状态。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolWindowState {
    pub name: PanelName,
    pub anchor: DockPlacement,
    pub order: u32,
    pub is_split: bool,
    pub visible: bool,
}

/// 落盘用的可序列化形状（`PanelName` 是 `&'static str`，磁盘上写 String）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedToolWindowState {
    pub name: String,
    pub anchor: DockPlacement,
    pub order: u32,
    pub is_split: bool,
    pub visible: bool,
}

#[derive(Clone, Default)]
struct ToolWindowLayout {
    entries: Vec<ToolWindowState>,
}

impl Global for ToolWindowLayout {}

fn current_layout_handle(cx: &App) -> Option<WorkspaceHandle> {
    crate::workspace_runtime::current_runtime(cx).map(|runtime| runtime.read(cx).handle.clone())
}

fn entries_for_handle(handle: &WorkspaceHandle, cx: &App) -> Vec<ToolWindowState> {
    handle
        .tool_layout()
        .unwrap_or_else(|| default_states(Registry::global(cx)))
}

fn install_layout_in(
    handle: Option<&WorkspaceHandle>,
    entries: Vec<ToolWindowState>,
    cx: &mut App,
) {
    match handle {
        Some(handle) => handle.set_tool_layout(entries),
        None => cx.set_global(ToolWindowLayout { entries }),
    }
}

fn ensure_layout_in(handle: Option<&WorkspaceHandle>, cx: &mut App) -> Vec<ToolWindowState> {
    let entries = match handle {
        Some(handle) => entries_for_handle(handle, cx),
        None => entries(cx),
    };
    install_layout_in(handle, entries.clone(), cx);
    entries
}

/// 面板是否可见：按指定窗口句柄布局读取；未安装布局时一律可见（无头夹具行为不变）。
pub fn is_visible_in(handle: Option<&WorkspaceHandle>, cx: &App, name: PanelName) -> bool {
    let entries = match handle {
        Some(handle) => handle.tool_layout(),
        None => cx
            .try_global::<ToolWindowLayout>()
            .map(|layout| layout.entries.clone()),
    };
    entries
        .and_then(|entries| {
            entries
                .into_iter()
                .find(|entry| entry.name == name)
                .map(|entry| entry.visible)
        })
        .unwrap_or(true)
}

/// 面板是否可见。读取当前活动运行时窗口的布局；无运行时映射时退回旧全局/默认可见。
#[cfg(test)]
pub fn is_visible(cx: &App, name: PanelName) -> bool {
    is_visible_in(current_layout_handle(cx).as_ref(), cx, name)
}

pub fn saved_snapshot(cx: &App) -> Vec<SavedToolWindowState> {
    saved_snapshot_entries(entries(cx))
}

pub fn saved_snapshot_for(handle: &WorkspaceHandle, cx: &App) -> Vec<SavedToolWindowState> {
    saved_snapshot_entries(entries_for_handle(handle, cx))
}

fn saved_snapshot_entries(entries: Vec<ToolWindowState>) -> Vec<SavedToolWindowState> {
    entries
        .into_iter()
        .map(|entry| SavedToolWindowState {
            name: entry.name.0.to_string(),
            anchor: entry.anchor,
            order: entry.order,
            is_split: entry.is_split,
            visible: entry.visible,
        })
        .collect()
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

/// 当前布局状态；没有安装全局时按注册表默认现算（无头夹具行为不变）。
pub fn entries(cx: &App) -> Vec<ToolWindowState> {
    let handle = current_layout_handle(cx);
    if let Some(handle) = handle {
        return entries_for_handle(&handle, cx);
    }
    cx.try_global::<ToolWindowLayout>()
        .map(|layout| layout.entries.clone())
        .unwrap_or_else(|| default_states(Registry::global(cx)))
}

pub fn install_layout(entries: Vec<ToolWindowState>, cx: &mut App) {
    let handle = current_layout_handle(cx);
    install_layout_in(handle.as_ref(), entries, cx);
}

pub fn install_layout_for(handle: &WorkspaceHandle, entries: Vec<ToolWindowState>) {
    handle.set_tool_layout(entries);
}

pub fn install_default_layout(registry: &Registry, cx: &mut App) {
    install_layout(default_states(registry), cx);
}

pub fn install_default_layout_for(handle: &WorkspaceHandle, registry: &Registry) {
    handle.set_tool_layout(default_states(registry));
}

fn restored_entries(saved: Vec<SavedToolWindowState>, registry: &Registry) -> Vec<ToolWindowState> {
    let mut entries: Vec<ToolWindowState> = saved
        .into_iter()
        .filter_map(|state| {
            if state.anchor == DockPlacement::Center {
                return None;
            }
            let contribution = registry
                .tool_windows()
                .iter()
                .find(|contribution| contribution.name.0 == state.name)?;
            Some(ToolWindowState {
                name: contribution.name,
                anchor: state.anchor,
                order: state.order,
                is_split: state.is_split,
                visible: state.visible,
            })
        })
        .collect();
    for fallback in default_states(registry) {
        if !entries.iter().any(|entry| entry.name == fallback.name) {
            entries.push(fallback);
        }
    }
    entries
}

/// 同上，但恢复进指定窗口句柄的布局状态。
pub fn restore_layout_for(
    handle: &WorkspaceHandle,
    saved: Vec<SavedToolWindowState>,
    registry: &Registry,
) {
    handle.set_tool_layout(restored_entries(saved, registry));
}

fn anchor_of_in(
    handle: Option<&WorkspaceHandle>,
    cx: &App,
    registry: &Registry,
    name: PanelName,
) -> Option<DockPlacement> {
    let entries = match handle {
        Some(handle) => handle.tool_layout(),
        None => cx
            .try_global::<ToolWindowLayout>()
            .map(|layout| layout.entries.clone()),
    };
    if let Some(entries) = entries {
        return entries
            .into_iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.anchor);
    }
    registry.anchor_of(name)
}

pub fn anchor_of(cx: &App, registry: &Registry, name: PanelName) -> Option<DockPlacement> {
    anchor_of_in(current_layout_handle(cx).as_ref(), cx, registry, name)
}

pub fn anchor_of_for(
    handle: &WorkspaceHandle,
    cx: &App,
    registry: &Registry,
    name: PanelName,
) -> Option<DockPlacement> {
    anchor_of_in(Some(handle), cx, registry, name)
}

fn is_split_in(
    handle: Option<&WorkspaceHandle>,
    cx: &App,
    registry: &Registry,
    name: PanelName,
) -> bool {
    let entries = match handle {
        Some(handle) => handle.tool_layout(),
        None => cx
            .try_global::<ToolWindowLayout>()
            .map(|layout| layout.entries.clone()),
    };
    if let Some(entries) = entries {
        return entries
            .into_iter()
            .find(|entry| entry.name == name)
            .is_some_and(|entry| entry.is_split);
    }
    registry
        .find(name)
        .is_some_and(|contribution| contribution.split)
}

pub fn is_split(cx: &App, registry: &Registry, name: PanelName) -> bool {
    is_split_in(current_layout_handle(cx).as_ref(), cx, registry, name)
}

pub fn is_split_for(
    handle: &WorkspaceHandle,
    cx: &App,
    registry: &Registry,
    name: PanelName,
) -> bool {
    is_split_in(Some(handle), cx, registry, name)
}

/// 某条竖条的按钮顺序：主组按 order 在前，split 组在后（分隔线插在 split 组前）。
pub fn rail_slots(cx: &App, anchor: DockPlacement) -> Vec<(PanelName, bool)> {
    rail_slots_in(current_layout_handle(cx).as_ref(), cx, anchor)
}

pub fn rail_slots_for(
    handle: &WorkspaceHandle,
    cx: &App,
    anchor: DockPlacement,
) -> Vec<(PanelName, bool)> {
    rail_slots_in(Some(handle), cx, anchor)
}

fn rail_slots_in(
    handle: Option<&WorkspaceHandle>,
    cx: &App,
    anchor: DockPlacement,
) -> Vec<(PanelName, bool)> {
    let registry = Registry::global(cx);
    let entries = match handle {
        Some(handle) => handle.tool_layout(),
        None => cx
            .try_global::<ToolWindowLayout>()
            .map(|layout| layout.entries.clone()),
    };
    let Some(entries) = entries else {
        let mut slots: Vec<_> = registry
            .rail(anchor)
            .into_iter()
            .map(|contribution| (contribution.name, contribution.split))
            .collect();
        slots.sort_by_key(|(name, split)| {
            (*split, registry.find(*name).map_or(u32::MAX, |c| c.order))
        });
        return slots;
    };
    let mut slots: Vec<(PanelName, bool, u32)> = entries
        .iter()
        .filter(|entry| entry.anchor == anchor)
        .filter(|entry| registry.find(entry.name).is_some_and(|c| c.icon.is_some()))
        .map(|entry| (entry.name, entry.is_split, entry.order))
        .collect();
    slots.sort_by_key(|(_, is_split, order)| (*is_split, *order));
    slots
        .into_iter()
        .map(|(name, is_split, _)| (name, is_split))
        .collect()
}

pub fn group_entries(cx: &App, anchor: DockPlacement, is_split: bool) -> Vec<ToolWindowState> {
    group_entries_in(current_layout_handle(cx).as_ref(), cx, anchor, is_split)
}

pub fn group_entries_for(
    handle: &WorkspaceHandle,
    cx: &App,
    anchor: DockPlacement,
    is_split: bool,
) -> Vec<ToolWindowState> {
    group_entries_in(Some(handle), cx, anchor, is_split)
}

fn group_entries_in(
    handle: Option<&WorkspaceHandle>,
    cx: &App,
    anchor: DockPlacement,
    is_split: bool,
) -> Vec<ToolWindowState> {
    let entries = match handle {
        Some(handle) => entries_for_handle(handle, cx),
        None => entries(cx),
    };
    let mut out: Vec<ToolWindowState> = entries
        .into_iter()
        .filter(|entry| entry.anchor == anchor && entry.is_split == is_split)
        .collect();
    out.sort_by_key(|entry| entry.order);
    out
}

/// 在 `anchor` / `is_split` 组里只显示 `keep`，其余工具窗口隐藏。
pub fn show_in_group(
    registry: &Registry,
    anchor: DockPlacement,
    is_split: bool,
    keep: PanelName,
    cx: &mut App,
) {
    let handle = current_layout_handle(cx);
    show_in_group_in(handle.as_ref(), registry, anchor, is_split, keep, cx);
}

/// 同上，但作用于指定窗口句柄的布局。
pub fn show_in_group_for(
    handle: &WorkspaceHandle,
    registry: &Registry,
    anchor: DockPlacement,
    is_split: bool,
    keep: PanelName,
    cx: &mut App,
) {
    show_in_group_in(Some(handle), registry, anchor, is_split, keep, cx);
}

fn show_in_group_in(
    handle: Option<&WorkspaceHandle>,
    registry: &Registry,
    anchor: DockPlacement,
    is_split: bool,
    keep: PanelName,
    cx: &mut App,
) {
    let mut entries = ensure_layout_in(handle, cx);
    if !entries.iter().any(|entry| entry.name == keep) {
        let order = entries
            .iter()
            .filter(|entry| entry.anchor == anchor && entry.is_split == is_split)
            .count() as u32;
        entries.push(ToolWindowState {
            name: keep,
            anchor,
            order,
            is_split,
            visible: true,
        });
    }
    for entry in &mut entries {
        if entry.anchor == anchor && entry.is_split == is_split {
            entry.visible = entry.name == keep;
        }
    }
    // 注册表里有但布局状态里还没有的运行时贡献补进来并隐藏。
    for contribution in registry.tool_windows() {
        if contribution.anchor == DockPlacement::Center {
            continue;
        }
        if !entries.iter().any(|entry| entry.name == contribution.name) {
            let visible = contribution.name == keep;
            entries.push(ToolWindowState {
                name: contribution.name,
                anchor: contribution.anchor,
                order: contribution.order,
                is_split: contribution.split,
                visible,
            });
        }
    }
    install_layout_in(handle, entries, cx);
}

pub fn set_hidden(name: PanelName, hidden: bool, cx: &mut App) {
    let handle = current_layout_handle(cx);
    set_hidden_in(handle.as_ref(), name, hidden, cx);
}

pub fn set_hidden_for(handle: &WorkspaceHandle, name: PanelName, hidden: bool, cx: &mut App) {
    set_hidden_in(Some(handle), name, hidden, cx);
}

fn set_hidden_in(handle: Option<&WorkspaceHandle>, name: PanelName, hidden: bool, cx: &mut App) {
    let mut entries = ensure_layout_in(handle, cx);
    if let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) {
        entry.visible = !hidden;
    }
    install_layout_in(handle, entries, cx);
}

fn normalize_orders(entries: &mut [ToolWindowState], anchor: DockPlacement, is_split: bool) {
    let mut group: Vec<PanelName> = entries
        .iter()
        .filter(|entry| entry.anchor == anchor && entry.is_split == is_split)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    group.sort_by_key(|name| {
        entries
            .iter()
            .find(|entry| entry.name == *name)
            .map_or(u32::MAX, |entry| entry.order)
    });
    for (index, name) in group.into_iter().enumerate() {
        if let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) {
            entry.order = index as u32;
        }
    }
}

/// 纯状态移动：把 `name` 移到 `target_anchor` / `target_split` 的第 `insert_order` 位，
/// 在目标组里显示它并隐藏其他人，然后重排两组 order。返回是否有变化。
pub fn apply_move(
    entries: &mut [ToolWindowState],
    name: PanelName,
    target_anchor: DockPlacement,
    insert_order: u32,
    target_split: bool,
) -> bool {
    let Some(index) = entries.iter().position(|entry| entry.name == name) else {
        return false;
    };
    let old = entries[index];
    if old.anchor == target_anchor && old.is_split == target_split && old.order == insert_order {
        return false;
    }
    let source_anchor = old.anchor;
    let source_split = old.is_split;

    let mut target_names: Vec<PanelName> = entries
        .iter()
        .filter(|entry| {
            entry.anchor == target_anchor && entry.is_split == target_split && entry.name != name
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    let mut target_pairs: Vec<(u32, PanelName)> = target_names
        .drain(..)
        .map(|panel| {
            let order = entries
                .iter()
                .find(|entry| entry.name == panel)
                .map_or(u32::MAX, |entry| entry.order);
            (order, panel)
        })
        .collect();
    target_pairs.sort_by_key(|(order, _)| *order);
    let mut target_names: Vec<PanelName> = target_pairs.into_iter().map(|(_, n)| n).collect();
    let insert_at = (insert_order as usize).min(target_names.len());
    target_names.insert(insert_at, name);
    for (order, panel) in target_names.iter().enumerate() {
        if *panel == name {
            continue;
        }
        if let Some(entry) = entries.iter_mut().find(|entry| entry.name == *panel) {
            entry.order = order as u32;
        }
    }
    if let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) {
        entry.anchor = target_anchor;
        entry.is_split = target_split;
        entry.order = insert_at as u32;
        entry.visible = true;
    }
    for entry in entries.iter_mut() {
        if entry.anchor == target_anchor && entry.is_split == target_split && entry.name != name {
            entry.visible = false;
        }
    }
    normalize_orders(entries, target_anchor, target_split);
    normalize_orders(entries, source_anchor, source_split);
    true
}

pub fn move_tool_window(
    name: PanelName,
    target_anchor: DockPlacement,
    insert_order: u32,
    target_split: bool,
    cx: &mut App,
) -> bool {
    let handle = current_layout_handle(cx);
    move_tool_window_in(
        handle.as_ref(),
        name,
        target_anchor,
        insert_order,
        target_split,
        cx,
    )
}

pub fn move_tool_window_for(
    handle: &WorkspaceHandle,
    name: PanelName,
    target_anchor: DockPlacement,
    insert_order: u32,
    target_split: bool,
    cx: &mut App,
) -> bool {
    move_tool_window_in(
        Some(handle),
        name,
        target_anchor,
        insert_order,
        target_split,
        cx,
    )
}

fn move_tool_window_in(
    handle: Option<&WorkspaceHandle>,
    name: PanelName,
    target_anchor: DockPlacement,
    insert_order: u32,
    target_split: bool,
    cx: &mut App,
) -> bool {
    let mut entries = ensure_layout_in(handle, cx);
    let changed = apply_move(
        &mut entries,
        name,
        target_anchor,
        insert_order,
        target_split,
    );
    if changed {
        install_layout_in(handle, entries, cx);
    }
    changed
}

/// 从已加载的 DockArea 树推导布局状态（旧存档没有单独状态文件时的降级路径）。
pub fn layout_from_area(
    registry: &Registry,
    area: &gpui_kit::component::dock::DockArea,
    cx: &App,
) -> Vec<ToolWindowState> {
    let mut active = BTreeSet::new();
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
                active.insert(panel.panel_name(cx).to_string());
            }
        }
    }
    default_states(registry)
        .into_iter()
        .map(|mut entry| {
            entry.visible = active.contains(entry.name.0);
            entry
        })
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

    #[test]
    fn moving_a_tool_window_reanchors_reorders_and_switches_visibility() {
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
            .collect::<Vec<_>>()
            .into_iter()
            .map(|entry| entry.name.0)
            .collect();
        assert_eq!(
            right_names.len(),
            6,
            "结构移入后右侧原 5 枚 + 结构仍在同一组"
        );
        // 左侧 split 组已空，左侧主组 order 重新连续。
        let left_primary: Vec<u32> = entries
            .iter()
            .filter(|entry| entry.anchor == DockPlacement::Left && !entry.is_split)
            .map(|entry| entry.order)
            .collect();
        assert_eq!(left_primary, [0, 1, 2]);
    }

    #[test]
    fn moving_within_the_same_group_reorders_orders() {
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
            .collect::<Vec<_>>()
            .into_iter()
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
}
