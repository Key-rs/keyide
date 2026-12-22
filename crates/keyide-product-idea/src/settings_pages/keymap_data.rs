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

use keyide_ui::api::actions::kernel::{ActionId, ActionRegistry, Entry, Group, Kind, Member};

use crate::menu_data::{MENUS, MenuNode, TopMenu};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct KeymapActionNode {
    pub id: String,
    pub title: String,
    pub live: bool,
    pub reference_shortcut: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum KeymapTreeEntry {
    Group {
        id: String,
        title: String,
        children: Vec<KeymapTreeEntry>,
    },
    Action(KeymapActionNode),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct KeymapGroup {
    pub id: &'static str,
    pub title: &'static str,
    pub children: Vec<KeymapTreeEntry>,
}

/// 12 个 IDEA Keymap 顶级组（顺序固定：编辑器操作、主菜单、工具窗口、版本控制系统、外部工具、
/// 外部构建系统、调试器操作、宏、意图、快速列表、插件、其他）。只使用 ActionRegistry 已登记动作；
/// 缺失 id 直接丢弃不补假标题；未接线组 children 为空。
pub(super) fn build_keymap_groups(registry: &ActionRegistry) -> Vec<KeymapGroup> {
    let editor_children = flat_action_children(registry, editor_action_ids());
    let main_menu_children = main_menu_children(registry);
    let tool_window_children = tool_window_children(registry);
    let vcs_children = flat_action_children(registry, vcs_action_ids());
    let debugger_children = flat_action_children(registry, debugger_action_ids());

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

fn find_top_menu(id: &str) -> Option<&'static TopMenu> {
    MENUS.iter().find(|menu| menu.id == id)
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

fn editor_action_ids() -> Vec<&'static str> {
    let mut ids = Vec::new();
    if let Some(menu) = find_top_menu("EditMenu") {
        collect_menu_leaves(menu.children, &mut ids);
    }
    if let Some(menu) = find_top_menu("CodeMenu") {
        collect_menu_leaves(menu.children, &mut ids);
    }
    if let Some(menu) = find_top_menu("ViewMenu") {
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

fn vcs_action_ids() -> Vec<&'static str> {
    let mut ids = Vec::new();
    if let Some(menu) = find_top_menu("VcsGroups") {
        collect_menu_leaves(menu.children, &mut ids);
    }
    ids
}

fn debugger_action_ids() -> Vec<&'static str> {
    let mut ids = Vec::new();
    if let Some(menu) = find_top_menu("RunMenu") {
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

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_TOOL_WINDOWS: [(&str, &str); 15] = [
        ("ActivateProjectToolWindow", "项目"),
        ("ActivateStructureToolWindow", "结构"),
        ("ActivateBuildToolWindow", "构建"),
        ("ActivateCommitToolWindow", "提交"),
        ("ActivateDatabaseToolWindow", "数据库"),
        ("ActivateDebugToolWindow", "调试"),
        ("ActivateDiffToolWindow", "差异"),
        ("ActivateNotificationsToolWindow", "通知"),
        ("ActivateProblemsToolWindow", "问题"),
        ("ActivatePullRequestsToolWindow", "拉取请求"),
        ("ActivatePythonConsoleToolWindow", "Python 控制台"),
        ("ActivateRunToolWindow", "运行"),
        ("ActivateRustToolWindow", "Rust"),
        ("ActivateTargetsToolWindow", "目标"),
        ("ActivateTerminalToolWindow", "终端"),
    ];

    /// 构造与默认 IDEA 装配同形的注册表：526 条静态目录 + 15 条真实工具窗条目
    /// （id/标题与 `views::entries` 一致；测试侧用真实动作体代替 `FocusToolWindow`）+ 12 组主菜单。
    fn full_registry() -> ActionRegistry {
        let mut registry = ActionRegistry::default();
        for (entry_id, entry) in crate::action_catalog::entries() {
            let failure = registry.register(entry_id.clone(), entry);
            assert!(
                failure.is_none(),
                "登记失败 {}: {failure:?}",
                entry_id.as_str()
            );
        }
        for (entry_id, title) in REAL_TOOL_WINDOWS {
            let failure = registry.register(
                ActionId::new(entry_id),
                Entry::live(title, crate::action_catalog::MENU_SEARCH, || {
                    Box::new(keyide_ui::api::actions::builtin::GotoAction)
                }),
            );
            assert!(failure.is_none(), "登记失败 {entry_id}: {failure:?}");
        }
        let mut window_members: Vec<Member> = REAL_TOOL_WINDOWS
            .iter()
            .map(|(entry_id, _)| Member::Action(ActionId::new(*entry_id)))
            .collect();
        window_members.push(Member::Separator);
        window_members.push(Member::Action(ActionId::new("ResetToolWindowLayout")));
        for group in crate::action_catalog::top_level(window_members) {
            let failure = registry.contribute(group);
            assert!(failure.is_none(), "贡献组失败: {failure:?}");
        }
        registry
    }

    fn registry_with_ids(ids: &[&str]) -> ActionRegistry {
        let wanted: HashSet<&str> = ids.iter().copied().collect();
        let mut registry = ActionRegistry::default();
        let mut registered = 0;
        for (entry_id, entry) in crate::action_catalog::entries() {
            if wanted.contains(entry_id.as_str()) {
                let failure = registry.register(entry_id, entry);
                assert!(failure.is_none(), "登记失败: {failure:?}");
                registered += 1;
            }
        }
        assert_eq!(registered, ids.len(), "夹具 id 必须都来自真实静态目录");
        registry
    }

    fn group<'a>(groups: &'a [KeymapGroup], id: &str) -> &'a KeymapGroup {
        groups
            .iter()
            .find(|group| group.id == id)
            .unwrap_or_else(|| panic!("缺少分组 {id}"))
    }

    fn collect_action_nodes<'a>(
        entries: &'a [KeymapTreeEntry],
        out: &mut Vec<&'a KeymapActionNode>,
    ) {
        for entry in entries {
            match entry {
                KeymapTreeEntry::Action(action) => out.push(action),
                KeymapTreeEntry::Group { children, .. } => collect_action_nodes(children, out),
            }
        }
    }

    fn action_nodes(entries: &[KeymapTreeEntry]) -> Vec<&KeymapActionNode> {
        let mut out = Vec::new();
        collect_action_nodes(entries, &mut out);
        out
    }

    #[test]
    fn twelve_groups_are_in_idea_order_with_expected_titles_and_empty_unwired_groups() {
        let registry = full_registry();
        let groups = build_keymap_groups(&registry);

        let order: Vec<(&str, &str)> = groups.iter().map(|group| (group.id, group.title)).collect();
        assert_eq!(
            order,
            [
                ("editor-actions", "编辑器操作"),
                ("main-menu", "主菜单"),
                ("tool-windows", "工具窗口"),
                ("version-control-systems", "版本控制系统"),
                ("external-tools", "外部工具"),
                ("external-build-systems", "外部构建系统"),
                ("debugger-actions", "调试器操作"),
                ("macros", "宏"),
                ("intentions", "意图"),
                ("quick-lists", "快速列表"),
                ("plugins", "插件"),
                ("other", "其他"),
            ],
            "12 个顶级组必须按 IDEA ActionTreeGroupUtil 顺序与 KeyMapBundle 中文标题排列"
        );

        for group_id in [
            "external-tools",
            "external-build-systems",
            "macros",
            "intentions",
            "quick-lists",
            "plugins",
        ] {
            assert!(
                group(&groups, group_id).children.is_empty(),
                "未接线组 {group_id} 必须为空，不编造条目"
            );
        }

        assert_eq!(
            action_nodes(&group(&groups, "editor-actions").children).len(),
            152,
            "编辑器操作 = EditMenu + CodeMenu + ViewMenu 编辑器项 + 4 条显式 Live extra"
        );
        let main_menu = action_nodes(&group(&groups, "main-menu").children);
        assert_eq!(
            group(&groups, "main-menu").children.len(),
            12,
            "主菜单保留注册表的 12 个顶层菜单组"
        );
        assert_eq!(
            main_menu
                .iter()
                .map(|node| node.id.as_str())
                .collect::<HashSet<_>>()
                .len(),
            456,
            "运行期主菜单唯一动作数（Window 与 View 的工具窗动态成员同源）"
        );
        assert_eq!(
            main_menu.len(),
            475,
            "主菜单保留重复路径与两处动态工具窗成员的出现数"
        );
        assert_eq!(
            action_nodes(&group(&groups, "tool-windows").children).len(),
            15
        );
        assert_eq!(
            action_nodes(&group(&groups, "version-control-systems").children).len(),
            54
        );
        assert_eq!(
            action_nodes(&group(&groups, "debugger-actions").children).len(),
            36
        );
        assert_eq!(action_nodes(&group(&groups, "other").children).len(), 75);
    }

    #[test]
    fn all_action_nodes_reference_registered_actions_and_cover_registry() {
        let registry = full_registry();
        assert_eq!(
            registry.entry_count(),
            541,
            "夹具覆盖默认 IDEA 装配：526 静态目录 + 15 工具窗"
        );
        let groups = build_keymap_groups(&registry);

        let mut seen = HashSet::new();
        for group in &groups {
            for node in action_nodes(&group.children) {
                let entry = registry
                    .entry(ActionId::new(node.id.as_str()))
                    .unwrap_or_else(|| panic!("分组 {} 引用了未登记动作 {}", group.id, node.id));
                assert_eq!(
                    node.title,
                    entry.text.to_string(),
                    "标题必须来自 Entry.text ({})",
                    node.id
                );
                assert_eq!(
                    node.live,
                    matches!(entry.kind, Kind::Live { .. }),
                    "live 必须来自 Entry.kind ({})",
                    node.id
                );
                assert_eq!(
                    node.reference_shortcut,
                    entry.shortcut.as_ref().map(|shortcut| shortcut.to_string()),
                    "参考快捷键必须来自 Entry.shortcut ({})",
                    node.id
                );
                seen.insert(node.id.clone());
            }
        }

        for (entry_id, _) in registry.entries() {
            assert!(
                seen.contains(entry_id.as_str()),
                "注册表动作 {} 未被任何分组覆盖",
                entry_id.as_str()
            );
        }
        assert_eq!(
            seen.len(),
            registry.entry_count(),
            "全部已登记动作应恰好被分组并集覆盖（去重后）"
        );
    }

    #[test]
    fn editor_debugger_vcs_groups_use_only_real_registered_titles() {
        let registry = full_registry();
        let groups = build_keymap_groups(&registry);

        let editor = action_nodes(&group(&groups, "editor-actions").children);
        let editor_ids: HashSet<&str> = editor.iter().map(|node| node.id.as_str()).collect();
        assert!(editor_ids.contains("GoToDefinition"));
        assert!(editor_ids.contains("$Undo"));
        assert!(!editor_ids.contains("CheckinProject"));
        assert!(!editor_ids.contains("DebugContinueAction"));
        let goto = editor
            .iter()
            .find(|node| node.id == "GoToDefinition")
            .expect("GoToDefinition 应在编辑器操作组");
        assert_eq!(goto.title, "转到定义");
        assert!(goto.live);
        assert_eq!(goto.reference_shortcut, None);

        let debugger = action_nodes(&group(&groups, "debugger-actions").children);
        let debugger_ids: HashSet<&str> = debugger.iter().map(|node| node.id.as_str()).collect();
        assert!(debugger_ids.contains("DebugContinueAction"));
        assert!(debugger_ids.contains("StepOver"));
        assert!(!debugger_ids.contains("GoToDefinition"));
        let continue_debug = debugger
            .iter()
            .find(|node| node.id == "DebugContinueAction")
            .expect("DebugContinueAction 应在调试器操作组");
        assert_eq!(continue_debug.title, "继续运行");
        assert!(continue_debug.live);

        let vcs = action_nodes(&group(&groups, "version-control-systems").children);
        let vcs_ids: HashSet<&str> = vcs.iter().map(|node| node.id.as_str()).collect();
        assert!(vcs_ids.contains("CheckinProject"));
        assert!(vcs_ids.contains("Annotate"));
        let checkin = vcs
            .iter()
            .find(|node| node.id == "CheckinProject")
            .expect("CheckinProject 应在版本控制系统组");
        assert_eq!(checkin.title, "提交(U)…");
        assert_eq!(checkin.reference_shortcut.as_deref(), Some("Ctrl+K"));

        let main_menu = action_nodes(&group(&groups, "main-menu").children);
        assert!(
            main_menu
                .iter()
                .any(|node| node.id == "SaveAll" && node.title == "全部保存(S)")
        );
        assert!(
            main_menu
                .iter()
                .any(|node| node.id == "OpenFile" && node.title == "打开(O)…")
        );

        for node in editor.iter().chain(&debugger).chain(&vcs) {
            let entry = registry
                .entry(ActionId::new(node.id.as_str()))
                .unwrap_or_else(|| panic!("出现了未登记动作 id: {}", node.id));
            assert_eq!(
                node.title,
                entry.text.to_string(),
                "标题只能来自真实 Entry.text ({})",
                node.id
            );
        }
    }

    #[test]
    fn missing_entries_are_dropped_instead_of_fabricating_titles() {
        let registry = registry_with_ids(&[
            "SaveAll",
            "GoToDefinition",
            "DebugContinueAction",
            "CheckinProject",
        ]);
        let groups = build_keymap_groups(&registry);

        let editor = action_nodes(&group(&groups, "editor-actions").children);
        assert_eq!(
            editor
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["GoToDefinition"],
            "未登记的 EditMenu/CodeMenu/ViewMenu 叶子必须丢弃，只保留存在的显式 extra"
        );

        let debugger = action_nodes(&group(&groups, "debugger-actions").children);
        assert_eq!(
            debugger
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["DebugContinueAction"]
        );

        let vcs = action_nodes(&group(&groups, "version-control-systems").children);
        assert_eq!(
            vcs.iter().map(|node| node.id.as_str()).collect::<Vec<_>>(),
            ["CheckinProject"]
        );

        assert!(action_nodes(&group(&groups, "tool-windows").children).is_empty());
        assert!(action_nodes(&group(&groups, "main-menu").children).is_empty());

        let other = action_nodes(&group(&groups, "other").children);
        assert_eq!(
            other
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["SaveAll"],
            "未贡献主菜单组时已登记动作仍应落「其他」，不被吞掉"
        );
        let save_all = other[0];
        assert_eq!(save_all.title, "全部保存(S)");
        assert_eq!(save_all.reference_shortcut.as_deref(), Some("Ctrl+S"));
        assert!(save_all.live);
    }
}
