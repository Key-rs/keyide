//! keymap 设置页动作树数据：按 IDEA `ActionTreeGroupUtil.createMainGroup` 的 12 个顶级组
//! 分组真实 `ActionRegistry` 动作（纯数据，不依赖 gpui 视图/状态）。
//!
//! IDEA 依据：`_ref/intellij-community/platform/.../keymap/impl/ui/ActionTreeGroupUtil.kt`
//! 的组顺序（Editor Actions、Main Menu、Tool Windows、Version Control Systems、External Tools、
//! External Build Systems、Debugger Actions、Macros、Intentions、Quick Lists、Plugins、Other）；
//! 中文标题取官方 `messages/KeyMapBundle`（`editor.actions.group.title` 等，见
//! `.scratch/specs/keymap.md` §1.3/§1.5）。
//!
//! 数据来源只有 `ActionRegistry`（`entries()` / `groups()`）与 `crate::menu_data::MENUS`：
//! 动作标题、`live`、参考快捷键分别来自 `Entry.text`/`Entry.kind`/`Entry.shortcut`（`shortcut`
//! 只作参考展示，不是当前绑定）；查不到条目的 id 直接丢弃，绝不补假标题。
//! External Tools、External Build Systems、Macros、Intentions、Quick Lists、Plugins 六组当前
//! 没有真实注册动作/插件归属数据，保留组标题但 children 为空（未接线，不编造条目）。

use std::collections::HashSet;

use crate::api::actions::kernel::{ActionId, ActionRegistry, Entry, Group, Kind, Member};

use crate::api::actions::menu_model::{MenuNode, TopMenu};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeymapActionNode {
    pub id: String,
    pub title: String,
    pub live: bool,
    pub reference_shortcut: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapTreeEntry {
    Group {
        id: String,
        title: String,
        children: Vec<KeymapTreeEntry>,
    },
    Action(KeymapActionNode),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeymapGroup {
    pub id: &'static str,
    pub title: &'static str,
    pub children: Vec<KeymapTreeEntry>,
}

/// 12 个 IDEA Keymap 顶级组（顺序固定：编辑器操作、主菜单、工具窗口、版本控制系统、外部工具、
/// 外部构建系统、调试器操作、宏、意图、快速列表、插件、其他）。只使用 ActionRegistry 已登记动作；
/// 缺失 id 直接丢弃不补假标题；未接线组 children 为空。
pub fn build_keymap_groups(
    registry: &ActionRegistry,
    menus: &'static [TopMenu],
) -> Vec<KeymapGroup> {
    let editor_children = flat_action_children(registry, editor_action_ids(menus));
    let main_menu_children = main_menu_children(registry);
    let tool_window_children = tool_window_children(registry);
    let vcs_children = flat_action_children(registry, vcs_action_ids(menus));
    let debugger_children = flat_action_children(registry, debugger_action_ids(menus));

    let mut covered = HashSet::new();
    collect_tree_action_ids(&editor_children, &mut covered);
    collect_tree_action_ids(&main_menu_children, &mut covered);
    collect_tree_action_ids(&tool_window_children, &mut covered);
    collect_tree_action_ids(&vcs_children, &mut covered);
    collect_tree_action_ids(&debugger_children, &mut covered);
    let other_children = other_children(registry, &covered);

    vec![
        KeymapGroup {
            id: "editor-actions",
            title: "编辑器操作",
            children: editor_children,
        },
        KeymapGroup {
            id: "main-menu",
            title: "主菜单",
            children: main_menu_children,
        },
        KeymapGroup {
            id: "tool-windows",
            title: "工具窗口",
            children: tool_window_children,
        },
        KeymapGroup {
            id: "version-control-systems",
            title: "版本控制系统",
            children: vcs_children,
        },
        KeymapGroup {
            id: "external-tools",
            title: "外部工具",
            children: Vec::new(),
        },
        KeymapGroup {
            id: "external-build-systems",
            title: "外部构建系统",
            children: Vec::new(),
        },
        KeymapGroup {
            id: "debugger-actions",
            title: "调试器操作",
            children: debugger_children,
        },
        KeymapGroup {
            id: "macros",
            title: "宏",
            children: Vec::new(),
        },
        KeymapGroup {
            id: "intentions",
            title: "意图",
            children: Vec::new(),
        },
        KeymapGroup {
            id: "quick-lists",
            title: "快速列表",
            children: Vec::new(),
        },
        KeymapGroup {
            id: "plugins",
            title: "插件",
            children: Vec::new(),
        },
        KeymapGroup {
            id: "other",
            title: "其他",
            children: other_children,
        },
    ]
}

fn action_node_from_entry(id: &str, entry: &Entry) -> KeymapActionNode {
    KeymapActionNode {
        id: id.to_string(),
        title: entry.text.to_string(),
        live: matches!(entry.kind, Kind::Live { .. }),
        reference_shortcut: entry.shortcut.as_ref().map(|shortcut| shortcut.to_string()),
    }
}

fn action_node_for_action_id(registry: &ActionRegistry, id: &ActionId) -> Option<KeymapActionNode> {
    let entry = registry.entry(id.clone())?;
    Some(action_node_from_entry(id.as_str(), entry))
}

fn action_node_for_str(registry: &ActionRegistry, id: &str) -> Option<KeymapActionNode> {
    let action_id = ActionId::new(id);
    let entry = registry.entry(action_id)?;
    Some(action_node_from_entry(id, entry))
}

fn sort_action_nodes(actions: &mut [KeymapActionNode]) {
    actions.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
}

fn flat_action_children(
    registry: &ActionRegistry,
    ids: impl IntoIterator<Item = &'static str>,
) -> Vec<KeymapTreeEntry> {
    let mut seen = HashSet::new();
    let mut actions = Vec::new();
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        if let Some(action) = action_node_for_str(registry, id) {
            actions.push(action);
        }
    }
    sort_action_nodes(&mut actions);
    actions.into_iter().map(KeymapTreeEntry::Action).collect()
}

fn find_top_menu(menus: &'static [TopMenu], id: &str) -> Option<&'static TopMenu> {
    menus.iter().find(|menu| menu.id == id)
}

fn collect_menu_leaves(nodes: &'static [MenuNode], out: &mut Vec<&'static str>) {
    for node in nodes {
        match node {
            MenuNode::Item(item) => out.push(item.id),
            MenuNode::Submenu { children, .. } => collect_menu_leaves(children, out),
            MenuNode::Separator => {}
        }
    }
}

fn collect_editor_view_ids(nodes: &'static [MenuNode], out: &mut Vec<&'static str>) {
    for node in nodes {
        match node {
            MenuNode::Item(item) => {
                if item.id.starts_with("Editor") {
                    out.push(item.id);
                }
            }
            MenuNode::Submenu { id, children, .. } => {
                if matches!(
                    *id,
                    "EditorToggleActions" | "EditorAssistGroup" | "EditorBidiTextDirection"
                ) {
                    collect_menu_leaves(children, out);
                } else {
                    collect_editor_view_ids(children, out);
                }
            }
            MenuNode::Separator => {}
        }
    }
}

fn editor_action_ids(menus: &'static [TopMenu]) -> Vec<&'static str> {
    let mut ids = Vec::new();
    if let Some(menu) = find_top_menu(menus, "EditMenu") {
        collect_menu_leaves(menu.children, &mut ids);
    }
    if let Some(menu) = find_top_menu(menus, "CodeMenu") {
        collect_menu_leaves(menu.children, &mut ids);
    }
    if let Some(menu) = find_top_menu(menus, "ViewMenu") {
        collect_editor_view_ids(menu.children, &mut ids);
    }
    ids.extend([
        "GoToDefinition",
        "RenameSymbolAction",
        "ShowParameterInfoAction",
        "HighlightUsagesInFileAction",
    ]);
    ids
}

fn vcs_action_ids(menus: &'static [TopMenu]) -> Vec<&'static str> {
    let mut ids = Vec::new();
    if let Some(menu) = find_top_menu(menus, "VcsGroups") {
        collect_menu_leaves(menu.children, &mut ids);
    }
    ids
}

fn debugger_action_ids(menus: &'static [TopMenu]) -> Vec<&'static str> {
    let mut ids = Vec::new();
    if let Some(menu) = find_top_menu(menus, "RunMenu") {
        for node in menu.children {
            match node {
                MenuNode::Item(item)
                    if matches!(
                        item.id,
                        "ViewBreakpoints" | "ChooseDebugConfiguration" | "editRunConfigurations"
                    ) =>
                {
                    ids.push(item.id);
                }
                MenuNode::Submenu { id, children, .. }
                    if matches!(*id, "DebuggingActionsGroup" | "BreakpointActionsGroup") =>
                {
                    collect_menu_leaves(children, &mut ids);
                }
                _ => {}
            }
        }
    }
    ids.extend([
        "DebugActiveAction",
        "ToggleLineBreakpointAction",
        "DebugContinueAction",
        "DebugStepOverAction",
        "DebugStepInAction",
        "DebugStepOutAction",
    ]);
    ids
}

fn main_menu_children(registry: &ActionRegistry) -> Vec<KeymapTreeEntry> {
    registry
        .groups()
        .iter()
        .map(|group| {
            let children: Vec<KeymapTreeEntry> = group
                .children
                .iter()
                .filter_map(|member| convert_member(registry, member))
                .collect();
            KeymapTreeEntry::Group {
                id: group.id.as_str().to_string(),
                title: group.title.to_string(),
                children,
            }
        })
        .collect()
}

fn convert_member(registry: &ActionRegistry, member: &Member) -> Option<KeymapTreeEntry> {
    match member {
        Member::Action(id) => action_node_for_action_id(registry, id).map(KeymapTreeEntry::Action),
        Member::Group(group) => convert_group(registry, group),
        Member::Separator => None,
    }
}

fn convert_group(registry: &ActionRegistry, group: &Group) -> Option<KeymapTreeEntry> {
    let children: Vec<KeymapTreeEntry> = group
        .children
        .iter()
        .filter_map(|member| convert_member(registry, member))
        .collect();
    if children.is_empty() {
        return None;
    }
    Some(KeymapTreeEntry::Group {
        id: group.id.as_str().to_string(),
        title: group.title.to_string(),
        children,
    })
}

fn tool_window_children(registry: &ActionRegistry) -> Vec<KeymapTreeEntry> {
    let mut actions = Vec::new();
    for (entry_id, entry) in registry.entries() {
        let id = entry_id.as_str();
        if id.starts_with("Activate") && id.ends_with("ToolWindow") {
            actions.push(action_node_from_entry(id, entry));
        }
    }
    actions.sort_by(|left, right| {
        left.title
            .cmp(&right.title)
            .then_with(|| left.id.cmp(&right.id))
    });
    actions.into_iter().map(KeymapTreeEntry::Action).collect()
}

fn collect_tree_action_ids(entries: &[KeymapTreeEntry], out: &mut HashSet<String>) {
    for entry in entries {
        match entry {
            KeymapTreeEntry::Action(action) => {
                out.insert(action.id.clone());
            }
            KeymapTreeEntry::Group { children, .. } => collect_tree_action_ids(children, out),
        }
    }
}

fn other_children(registry: &ActionRegistry, covered: &HashSet<String>) -> Vec<KeymapTreeEntry> {
    let mut actions = Vec::new();
    for (entry_id, entry) in registry.entries() {
        let id = entry_id.as_str();
        if covered.contains(id) {
            continue;
        }
        actions.push(action_node_from_entry(id, entry));
    }
    sort_action_nodes(&mut actions);
    actions.into_iter().map(KeymapTreeEntry::Action).collect()
}
