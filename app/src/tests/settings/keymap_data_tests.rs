//! 从原 `keyide_product_idea::settings_pages::keymap_data` 模块迁移的 4 条真实数据测试。
//! keymap 组数据仍来自产品动作目录与菜单模型，供 Keymap 设置页分组树使用。

use std::collections::HashSet;

use keyide_product_idea::action_catalog;
use keyide_product_idea::menu_data::MENUS;
use keyide_ui::api::actions::builtin::GotoAction;
use keyide_ui::api::actions::kernel::{ActionId, ActionRegistry, Entry, Kind, Member};
use keyide_ui::api::settings::pages::keymap_data::{
    KeymapActionNode, KeymapGroup, KeymapTreeEntry, build_keymap_groups,
};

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

/// 构造与默认 IDEA 装配同形的注册表：静态目录和真实工具窗条目
/// （id/标题与 `views::entries` 一致；测试侧用真实动作体代替 `FocusToolWindow`）+ 12 组主菜单。
fn full_registry() -> ActionRegistry {
    let mut registry = ActionRegistry::default();
    for (entry_id, entry) in keyide_product_idea::action_catalog::entries() {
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
            Entry::live(
                title,
                keyide_product_idea::action_catalog::MENU_SEARCH,
                || Box::new(GotoAction),
            ),
        );
        assert!(failure.is_none(), "登记失败 {entry_id}: {failure:?}");
    }
    let mut window_members: Vec<Member> = REAL_TOOL_WINDOWS
        .iter()
        .map(|(entry_id, _)| Member::Action(ActionId::new(*entry_id)))
        .collect();
    window_members.push(Member::Separator);
    window_members.push(Member::Action(ActionId::new("ResetToolWindowLayout")));
    for group in keyide_product_idea::action_catalog::top_level(window_members) {
        let failure = registry.contribute(group);
        assert!(failure.is_none(), "贡献组失败: {failure:?}");
    }
    registry
}

fn registry_with_ids(ids: &[&str]) -> ActionRegistry {
    let wanted: HashSet<&str> = ids.iter().copied().collect();
    let mut registry = ActionRegistry::default();
    let mut registered = 0;
    for (entry_id, entry) in keyide_product_idea::action_catalog::entries() {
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

fn collect_action_nodes<'a>(entries: &'a [KeymapTreeEntry], out: &mut Vec<&'a KeymapActionNode>) {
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
    let groups = build_keymap_groups(&registry, MENUS);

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

    assert!(
        action_nodes(&group(&groups, "editor-actions").children)
            .iter()
            .any(|node| node.id == "FindUsages")
    );
    let main_menu = action_nodes(&group(&groups, "main-menu").children);
    assert_eq!(
        group(&groups, "main-menu").children.len(),
        12,
        "主菜单保留注册表的 12 个顶层菜单组"
    );
    assert!(
        main_menu
            .iter()
            .any(|node| node.id == "RestoreDefaultLayout")
    );
    assert_eq!(
        main_menu
            .iter()
            .filter(|node| node.id == "ActivateTerminalToolWindow")
            .count(),
        1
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
    assert!(
        action_nodes(&group(&groups, "other").children)
            .iter()
            .any(|node| node.id == "UndoWorkspaceEdit")
    );
}

#[test]
fn all_action_nodes_reference_registered_actions_and_cover_registry() {
    let registry = full_registry();
    assert_eq!(
        registry.entry_count(),
        keyide_product_idea::action_catalog::entries().len() + REAL_TOOL_WINDOWS.len(),
        "夹具覆盖默认 IDEA 装配的所有静态动作和工具窗"
    );
    let groups = build_keymap_groups(&registry, MENUS);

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
    let groups = build_keymap_groups(&registry, MENUS);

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
    let groups = build_keymap_groups(&registry, MENUS);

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
