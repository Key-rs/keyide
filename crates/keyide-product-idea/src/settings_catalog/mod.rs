//! IDEA Community 设置分类目录（SET-2）：由 [`crate::settings_builtin`] 真实描述符表经
//! 平台统一 `SettingsCatalog` 装配算法生成不可变目录树快照，再投影为当前 UI 层
//! `TreeNode`；运行期 `SETTINGS_PAGE_EP` 插件页仍合并到父分组或“其他设置”。
//!
//! 真实 Community 分类树根顺序按描述符权重：外观与行为(70) → 按键映射(65) →
//! 编辑器(60) → 插件(55) → 版本控制(45) → 构建/执行/部署(30) → 语言和框架(20)
//! → AI(15) → 工具(10) → Backup and Sync(5) → 高级设置(0) → 其他设置(-10)。

pub mod tree;

use keyide_platform::application::Application;
use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{
    APPLICATION_CONFIGURABLE_EP, PROJECT_CONFIGURABLE_EP, RegisteredGroup, RegisteredPage,
    SETTINGS_GROUP_EP, SettingsAssemblyInput, SettingsFilterContext, SettingsNode, SettingsOwner,
    assemble_settings_snapshot,
};
use keyide_ui::settings::ui::tree::{NodeKind, TreeNode};

use crate::settings_builtin;

const DESC_OTHER: &str = "与非捆绑的自定义插件相关并且未被分配给任何其他类别的设置";
/// `SETTINGS_PAGE_EP` 兼容插件页的 UI 页面工厂 key。
pub const LEGACY_PLUGIN_PAGE_FACTORY_KEY: &str = "plugin.schema";

/// 收集应用扩展点注册的统一配置页/分组（插件 crate 与 Extension Host 贡献）。
fn application_unified_entries(
    application: &Application,
) -> (Vec<RegisteredGroup>, Vec<RegisteredPage>) {
    let extensions = application.extensions();
    let groups = extensions
        .items(&SETTINGS_GROUP_EP)
        .into_iter()
        .map(|entry| RegisteredGroup {
            owner: SettingsOwner::plugin(entry.plugin.0.to_string()),
            descriptor: (*entry.value).clone(),
        })
        .collect();
    let mut pages = Vec::new();
    for entry in extensions.items(&APPLICATION_CONFIGURABLE_EP) {
        pages.push(RegisteredPage {
            owner: SettingsOwner::plugin(entry.plugin.0.to_string()),
            descriptor: (*entry.value).clone(),
        });
    }
    for entry in extensions.items(&PROJECT_CONFIGURABLE_EP) {
        let mut descriptor = (*entry.value).clone();
        if descriptor.scope == SettingScope::Application {
            descriptor.scope = SettingScope::Project;
        }
        pages.push(RegisteredPage {
            owner: SettingsOwner::plugin(entry.plugin.0.to_string()),
            descriptor,
        });
    }
    (groups, pages)
}

/// 平台目录节点 -> UI 树节点（只保留 Group/Page + factory_key/scope/owner 与描述信息）。
fn tree_node_from_snapshot(node: &SettingsNode) -> TreeNode {
    // `AutoImportOptionsConfigurable` is `projectConfigurable` but implements
    // `VariableProjectAppLevel` with `isProjectLevel() == false`: the tree keeps
    // Project scope for context/search, while header/sidebar show no scope icon.
    let project_scoped = matches!(
        node.scope,
        Some(SettingScope::Project | SettingScope::Workspace)
    ) && node.id != "editor.general.import";
    let kind = if node.kind.is_group() {
        NodeKind::Group
    } else {
        NodeKind::Page
    };
    let mut tree_node = TreeNode::leaf_with(&node.id, &node.title, &node.description, kind);
    tree_node.keywords = node.keywords.clone();
    tree_node.factory_key = node.factory_key.clone();
    tree_node.scope = node.scope;
    tree_node.owner = Some(node.owner.clone());
    tree_node.fields = node.fields.clone();
    tree_node.options = node.options.clone();
    tree_node.plugin = node.owner.plugin_id().map(str::to_string);
    tree_node.project_scoped = project_scoped;
    tree_node.children = node.children.iter().map(tree_node_from_snapshot).collect();
    tree_node
}

pub fn build_tree(application: Option<&Application>) -> Vec<TreeNode> {
    let mut context = SettingsFilterContext {
        non_default_project: true,
        ..SettingsFilterContext::default()
    };
    if let Some(application) = application
        && let Ok(disabled) = application.disabled_plugin_ids()
    {
        context.disabled_plugins.extend(disabled);
    }
    let mut groups = settings_builtin::registered_groups();
    let mut pages = settings_builtin::registered_pages();
    if let Some(application) = application {
        let (application_groups, mut application_pages) = application_unified_entries(application);
        groups.extend(application_groups);
        pages.append(&mut application_pages);
    }
    let input = SettingsAssemblyInput {
        groups,
        pages,
        providers: settings_builtin::providers(),
        context,
        ..SettingsAssemblyInput::default()
    };
    let snapshot = assemble_settings_snapshot(&input, 0);
    let mut roots: Vec<TreeNode> = snapshot.roots.iter().map(tree_node_from_snapshot).collect();
    if let Some(application) = application {
        let mut plugin_pages = Vec::new();
        for entry in keyide_platform::settings_pages::pages(application) {
            let page = &entry.value;
            let node = TreeNode::leaf_with(
                &format!("plugin:{}", page.id),
                &page.title,
                &page.description,
                NodeKind::Page,
            )
            .with_keywords(&format!("{} {} 插件 设置", page.id, page.search_keywords()))
            .with_plugin(entry.plugin.0)
            .with_factory_key(LEGACY_PLUGIN_PAGE_FACTORY_KEY)
            .in_scope(page.scope)
            .with_owner(SettingsOwner::plugin(entry.plugin.0.to_string()))
            .with_fields(page.fields.clone());
            let parent = page
                .parent
                .as_deref()
                .filter(|parent| *parent != "group.other");
            if let Some(parent) = parent
                && let Some(group) = find_group_mut(&mut roots, parent)
            {
                group.children.push(node);
            } else {
                plugin_pages.push(node);
            }
        }
        if !plugin_pages.is_empty() {
            if let Some(group) = find_group_mut(&mut roots, "group.other") {
                group.children.extend(plugin_pages);
            } else {
                roots.push(group("group.other", "其他设置", DESC_OTHER, plugin_pages));
            }
        }
    }
    localize_appearance(&mut roots, application);
    roots
}

fn group(id: &str, title: &str, description: &str, children: Vec<TreeNode>) -> TreeNode {
    TreeNode::group(id, title, description, children)
}

fn find_group_mut<'a>(nodes: &'a mut [TreeNode], id: &str) -> Option<&'a mut TreeNode> {
    for node in nodes {
        if node.id == id && node.kind == NodeKind::Group {
            return Some(node);
        }
        if let Some(found) = find_group_mut(&mut node.children, id) {
            return Some(found);
        }
    }
    None
}

/// 外观页标题/说明走 i18n（默认 zh-CN 与描述符逐字一致；en-US 可在新开设置窗看到）。
fn localize_appearance(roots: &mut [TreeNode], application: Option<&Application>) {
    let Some(application) = application else {
        return;
    };
    fn visit(nodes: &mut [TreeNode], application: &Application) {
        for node in nodes {
            if node.id == "look-feel" {
                node.title = application.i18n().text_or_key("settings.appearance.title");
                node.description = application
                    .i18n()
                    .text_or_key("settings.appearance.description");
                return;
            }
            visit(&mut node.children, application);
        }
    }
    visit(roots, application);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn find<'a>(nodes: &'a [TreeNode], id: &str) -> Option<&'a TreeNode> {
        for node in nodes {
            if node.id == id {
                return Some(node);
            }
            if let Some(found) = find(&node.children, id) {
                return Some(found);
            }
        }
        None
    }

    fn collect_ids(nodes: &[TreeNode], out: &mut Vec<String>) {
        for node in nodes {
            out.push(node.id.clone());
            collect_ids(&node.children, out);
        }
    }

    fn path_titles(roots: &[TreeNode], id: &str) -> Option<String> {
        fn walk(nodes: &[TreeNode], id: &str, prefix: &str) -> Option<String> {
            for node in nodes {
                let path = if prefix.is_empty() {
                    node.title.clone()
                } else {
                    format!("{prefix} / {}", node.title)
                };
                if node.id == id {
                    return Some(path);
                }
                if let Some(found) = walk(&node.children, id, &path) {
                    return Some(found);
                }
            }
            None
        }
        walk(roots, id, "")
    }

    #[test]
    fn community_tree_roots_and_weights_match_real_descriptors() {
        let tree = build_tree(None);
        let root_ids: Vec<&str> = tree.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            root_ids,
            vec![
                "group.appearance",
                "keymap",
                "group.editor",
                "plugins",
                "vcs",
                "group.build",
                "group.language",
                "group.ai",
                "group.tools",
                "backup-sync",
                "advanced-settings",
                "group.other",
            ]
        );
        assert_eq!(tree[0].title, "外观与行为");
        assert_eq!(tree[4].title, "版本控制");
        assert!(tree[4].project_scoped, "版本控制为工程级页面");
        assert_eq!(
            tree.iter()
                .find(|node| node.id == "group.other")
                .unwrap()
                .title,
            "其他设置"
        );
        let ids: Vec<TreeNode> = tree
            .iter()
            .find(|n| n.id == "group.appearance")
            .unwrap()
            .children
            .clone();
        let appearance_ids: Vec<&str> = ids.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            appearance_ids,
            vec![
                "look-feel",
                "accessibility",
                "menus-toolbars",
                "system-settings",
                "file-colors",
                "scopes",
                "notifications",
                "data-editors",
                "quick-lists",
                "required-plugins",
                "trusted-locations",
                "path-variables",
                "presentation-assistant",
            ]
        );
        let system = find(&tree, "system-settings").unwrap();
        let child_ids: Vec<&str> = system
            .children
            .iter()
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(
            child_ids,
            vec![
                "system-settings.http-proxy",
                "system-settings.passwords",
                "system-settings.privacy",
                "system-settings.date-format",
                "system-settings.updates",
                "system-settings.certificates",
                "system-settings.language-region",
            ]
        );
        assert!(system.project_scoped);
        assert!(
            !system
                .children
                .iter()
                .any(|node| node.id == "system-settings.elevation"
                    || node.id == "system-settings.trusted-hosts"),
            "幻影系统设置子页不得存在"
        );
    }

    #[test]
    fn community_tree_contains_real_editor_vcs_and_factory_pages() {
        let tree = build_tree(None);
        let editor = tree.iter().find(|node| node.id == "group.editor").unwrap();
        let editor_ids: Vec<&str> = editor.children.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            editor_ids,
            vec![
                "editor.general",
                "editor.code-editing",
                "editor.font",
                "editor.colors",
                "editor.code-style",
                "editor.inspections",
                "editor.templates",
                "editor.encoding",
                "editor.live-templates",
                "editor.file-types",
                "editor.copyright",
                "editor.inlay-hints",
                "editor.emmet",
                "editor.todo",
                "editor.textmate",
                "editor.intentions",
                "group.editor.proofread",
                "editor.language-injection",
                "editor.reader-mode",
            ]
        );
        let general = find(&tree, "editor.general").unwrap();
        let general_ids: Vec<&str> = general.children.iter().map(|n| n.id.as_str()).collect();
        for id in [
            "editor.general.import",
            "editor.general.appearance",
            "editor.general.breadcrumbs",
            "editor.code.completion",
            "editor.code.folding",
            "editor.general.console",
            "editor.general.tabs",
            "editor.general.gutter-icons",
            "editor.code.postfix",
            "editor.code.smart-keys",
            "editor.general.sticky-lines",
        ] {
            assert!(
                general_ids.contains(&id),
                "Editor General 缺少 {id}: {general_ids:?}"
            );
        }
        let keys = find(&tree, "editor.code.smart-keys").unwrap();
        let mut key_ids: Vec<&str> = keys.children.iter().map(|n| n.id.as_str()).collect();
        key_ids.sort_unstable();
        assert_eq!(
            key_ids,
            vec![
                "editor.code.smart-keys.html-css",
                "editor.code.smart-keys.json",
                "editor.code.smart-keys.markdown",
                "editor.code.smart-keys.yaml",
            ]
        );
        let completion = find(&tree, "editor.code.completion").unwrap();
        let completion_ids: Vec<&str> = completion.children.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            completion_ids,
            vec![
                "editor.code.completion.inline",
                "editor.code.completion.popup"
            ]
        );
        let vcs = find(&tree, "vcs").unwrap();
        let vcs_ids: Vec<&str> = vcs.children.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            vcs_ids,
            vec![
                "vcs.ignored-files",
                "vcs.commit",
                "vcs.shelf",
                "vcs.file-status-colors",
                "vcs.log",
                "vcs.changelist",
                "vcs.mapping",
                "vcs.confirmation",
                "vcs.issue-navigation",
                "vcs.gitlab",
            ],
            "未加载 git/github 插件时静态树只含内置与 bundled plugin 静态页"
        );
        assert_eq!(
            path_titles(&tree, "look-feel").as_deref(),
            Some("外观与行为 / 外观")
        );
        assert_eq!(
            path_titles(&tree, "system-settings.updates").as_deref(),
            Some("外观与行为 / 系统设置 / 更新")
        );
        assert_eq!(
            path_titles(&tree, "editor.code.smart-keys.json").as_deref(),
            Some("编辑器 / 常规 / 智能键 / JSON")
        );
        assert_eq!(
            path_titles(&tree, "ai.mcp-server.tools").as_deref(),
            Some("AI / MCP 服务器 / 公开的工具")
        );
        assert_eq!(
            path_titles(&tree, "language.external-resources").as_deref(),
            Some("语言和框架 / 架构和 DTD")
        );
        for (id, factory_key) in [
            ("look-feel", Some("look-feel")),
            ("keymap", Some("keymap")),
            ("plugins", Some("plugins")),
            ("advanced-settings", Some("advanced-settings")),
            ("build.debugger", Some("generic.page")),
        ] {
            let node = find(&tree, id).unwrap_or_else(|| panic!("缺少节点 {id}"));
            assert_eq!(node.kind, NodeKind::Page);
            assert_eq!(node.factory_key.as_deref(), factory_key);
        }
        let general = find(&tree, "editor.general").unwrap();
        assert_eq!(general.kind, NodeKind::Group);
        assert_eq!(general.factory_key, None);
        assert!(find(&tree, "look-feel").unwrap().owner.is_some());
        assert!(find(&tree, "vcs").unwrap().scope == Some(SettingScope::Project));
        assert!(find(&tree, "vcs").unwrap().kind == NodeKind::Group);
    }

    #[test]
    fn community_tree_has_unique_ids_no_removed_pages_and_empty_diagnostics() {
        let tree = build_tree(None);
        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        let unique: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        assert_eq!(unique.len(), ids.len(), "目录 id 不得重复");
        let expected_pages = settings_builtin::registered_pages().len();
        assert!(
            unique.len() >= expected_pages,
            "分组+页面节点应覆盖全部内置/bundled plugin 静态描述符"
        );
        for removed in [
            "run",
            "debug",
            "test",
            "build.debugger.dap",
            "build.debugger.server",
            "build.debugger.profiles",
            "language.servers",
            "system-settings.elevation",
            "system-settings.trusted-hosts",
            "editor.general.tabs.appearance",
            "editor.general.tabs.closing",
            "editor.general.tabs.management",
            "editor.code.mouse",
            "editor.code.virtual-space",
            "editor.code.soft-wraps",
            "editor.code.scrolling",
            "editor.inlay-hints.cpp",
            "editor.duplicates",
            "language.html",
            "language.xml",
            "language.json",
            "language.yaml",
            "language.toml",
            "tools.trusted-domains",
            "tools.screen-forwarding",
            "tools.ssh-agent-forwarding",
            "tools.http-client",
            "tools.rsync",
            "tools.ssh-console",
            "tools.ssh-config",
            "tools.xpath",
            "tools.feature-suggester",
            "tools.diagrams",
            "tools.remote-external-tools",
            "build.maven.importing",
            "build.gradle.xdl",
            "build.compiler.java",
            "language.java.jvm-logging",
            "language.kotlin.scripting",
            "language.groovy",
        ] {
            assert!(
                !unique.contains(removed),
                "已移除的 keyide 自有/幻影/Java 生态页不应存在: {removed}"
            );
        }
        for required in [
            "notifications",
            "quick-lists",
            "required-plugins",
            "trusted-locations",
            "path-variables",
            "presentation-assistant",
            "editor.general",
            "editor.general.console",
            "editor.general.import",
            "editor.general.breadcrumbs",
            "editor.general.sticky-lines",
            "editor.general.tabs",
            "editor.general.gutter-icons",
            "editor.general.appearance",
            "editor.code.smart-keys",
            "editor.code.completion",
            "editor.code.completion.popup",
            "editor.code.completion.inline",
            "editor.code.folding",
            "editor.code.postfix",
            "editor.code-editing",
            "editor.console-font",
            "editor.colors",
            "editor.code-style",
            "editor.inspections",
            "editor.templates",
            "editor.encoding",
            "editor.live-templates",
            "editor.file-types",
            "editor.intentions",
            "editor.language-injection",
            "editor.reader-mode",
            "editor.spelling",
            "editor.grazi",
            "vcs.ignored-files",
            "build.debugger",
            "tools.external-diff-tools",
            "tools.web-browsers.live-preview",
            "language.default-exclusions",
            "language.template-data-languages",
            "ai.mcp-server",
            "ai.mcp-server.tools",
            "backup-sync",
            "advanced-settings",
            "build.coverage",
        ] {
            assert!(
                unique.contains(required),
                "缺少真实 Community 页面: {required}"
            );
        }
        let input = SettingsAssemblyInput {
            groups: settings_builtin::registered_groups(),
            pages: settings_builtin::registered_pages(),
            providers: settings_builtin::providers(),
            context: SettingsFilterContext {
                non_default_project: true,
                ..SettingsFilterContext::default()
            },
            ..SettingsAssemblyInput::default()
        };
        let snapshot = assemble_settings_snapshot(&input, 1);
        assert!(
            snapshot.diagnostics.is_empty(),
            "内置目录不应有诊断: {:?}",
            snapshot.diagnostics
        );
    }

    #[test]
    fn community_tree_scopes_owners_placements_and_keyword_search_match_descriptors() {
        use keyide_platform::ui::settings::{SettingsOwner, SettingsPlacement};

        let tree = build_tree(None);
        for id in [
            "file-colors",
            "scopes",
            "system-settings",
            "vcs",
            "editor.code-style",
            "language.markdown",
            "language.json-schema",
            "editor.language-injection",
            "language.template-data-languages",
        ] {
            assert!(
                find(&tree, id).is_some_and(|node| node.project_scoped),
                "{id} 应为工程级页面"
            );
        }
        for id in [
            "look-feel",
            "keymap",
            "plugins",
            "notifications",
            "editor.colors",
            "build.debugger",
            "ai.mcp-server",
        ] {
            assert!(
                find(&tree, id).is_some_and(|node| !node.project_scoped),
                "{id} 应为应用级页面"
            );
        }
        for (query, expected) in [
            ("嵌入提示", "editor.inlay-hints"),
            ("MCP 服务器", "ai.mcp-server"),
            ("外部差异工具", "tools.external-diff-tools"),
            ("已忽略的文件", "vcs.ignored-files"),
            ("XML 目录", "language.xml.catalog"),
            ("Live Preview", "tools.web-browsers.live-preview"),
            ("默认排除", "language.default-exclusions"),
            ("智能键", "editor.code.smart-keys"),
        ] {
            let hits = keyide_ui::settings::ui::tree::search(&tree, query, 16);
            assert!(
                hits.iter().any(|hit| hit.id == expected),
                "搜索 {query:?} 应命中 {expected}: {hits:?}"
            );
        }
        for removed_query in ["Maven 导入", "Kotlin 脚本", "注解处理器"] {
            assert!(
                keyide_ui::settings::ui::tree::search(&tree, removed_query, 16).is_empty(),
                "已移除/非目标页面不应被搜索命中: {removed_query}"
            );
        }
        let input = SettingsAssemblyInput {
            groups: settings_builtin::registered_groups(),
            pages: settings_builtin::registered_pages(),
            providers: settings_builtin::providers(),
            context: SettingsFilterContext {
                non_default_project: true,
                ..SettingsFilterContext::default()
            },
            ..SettingsAssemblyInput::default()
        };
        let snapshot = assemble_settings_snapshot(&input, 1);
        assert_eq!(
            snapshot.find("file-colors").unwrap().scope,
            Some(SettingScope::Project)
        );
        assert_eq!(
            snapshot.find("look-feel").unwrap().scope,
            Some(SettingScope::Application)
        );
        assert_eq!(
            snapshot.find("vcs").unwrap().owner,
            SettingsOwner::ide("intellij.platform.vcs.impl")
        );
        assert!(snapshot.find("vcs").unwrap().kind.is_group());
        let json_smart_keys = snapshot
            .find("editor.code.smart-keys.json")
            .expect("JSON 智能键子页");
        assert_eq!(
            json_smart_keys.owner,
            SettingsOwner::plugin("com.intellij.modules.json")
        );
        assert_eq!(
            json_smart_keys.placement,
            SettingsPlacement::Slot {
                parent_id: "editor.code.smart-keys".to_string(),
                slot: "editorSmartKeysConfigurable".to_string(),
            }
        );
        assert_eq!(
            snapshot.find("system-settings.updates").unwrap().placement,
            SettingsPlacement::Page {
                parent_id: "system-settings".to_string(),
            }
        );
    }

    #[test]
    fn community_tree_preserves_parent_child_hierarchy_slots_ordering_and_vcs_provider_children() {
        use keyide_platform::ui::settings::SettingsPlacement;

        let input = SettingsAssemblyInput {
            groups: settings_builtin::registered_groups(),
            pages: settings_builtin::registered_pages(),
            providers: settings_builtin::providers(),
            context: SettingsFilterContext {
                non_default_project: true,
                ..SettingsFilterContext::default()
            },
            ..SettingsAssemblyInput::default()
        };
        let snapshot = assemble_settings_snapshot(&input, 1);
        let child_ids = |id: &str| -> Vec<String> {
            snapshot
                .find(id)
                .unwrap_or_else(|| panic!("缺少父节点 {id}"))
                .children
                .iter()
                .map(|node| node.id.clone())
                .collect()
        };
        assert_eq!(
            child_ids("system-settings"),
            vec![
                "system-settings.http-proxy",
                "system-settings.passwords",
                "system-settings.privacy",
                "system-settings.date-format",
                "system-settings.updates",
                "system-settings.certificates",
                "system-settings.language-region",
            ]
        );
        assert_eq!(child_ids("editor.general").len(), 11);
        assert_eq!(
            child_ids("editor.code.smart-keys"),
            vec![
                "editor.code.smart-keys.html-css",
                "editor.code.smart-keys.json",
                "editor.code.smart-keys.markdown",
                "editor.code.smart-keys.yaml",
            ]
        );
        assert_eq!(
            child_ids("editor.code.completion"),
            vec![
                "editor.code.completion.inline",
                "editor.code.completion.popup",
            ]
        );
        assert_eq!(
            child_ids("group.editor.proofread"),
            vec!["editor.spelling", "editor.grazi"]
        );
        assert_eq!(
            child_ids("language.external-resources"),
            vec![
                "language.json-schema",
                "language.xml.catalog",
                "language.json-schema.remote",
                "language.default-xml-schemas",
            ]
        );
        assert!(child_ids("editor.font").is_empty());
        assert_eq!(child_ids("editor.colors"), vec!["editor.console-font"]);
        assert_eq!(
            child_ids("tools.diff-merge"),
            vec!["tools.external-diff-tools"]
        );
        assert_eq!(
            child_ids("tools.web-browsers"),
            vec!["tools.web-browsers.live-preview"]
        );
        assert_eq!(child_ids("ai.mcp-server"), vec!["ai.mcp-server.tools"]);
        assert_eq!(
            snapshot
                .find("editor.general")
                .unwrap()
                .children_ep_name
                .as_deref(),
            Some("com.intellij.editorOptionsProvider")
        );
        assert_eq!(
            snapshot
                .find("editor.code.smart-keys.json")
                .unwrap()
                .placement,
            SettingsPlacement::Slot {
                parent_id: "editor.code.smart-keys".to_string(),
                slot: "editorSmartKeysConfigurable".to_string(),
            }
        );
        assert_eq!(
            snapshot
                .find("editor.code.completion.popup")
                .unwrap()
                .placement,
            SettingsPlacement::Slot {
                parent_id: "editor.code.completion".to_string(),
                slot: "editorCompletionConfigurable".to_string(),
            }
        );
        assert_eq!(
            snapshot.find("editor.general.tabs").unwrap().placement,
            SettingsPlacement::Slot {
                parent_id: "editor.general".to_string(),
                slot: "com.intellij.editorOptionsProvider".to_string(),
            }
        );
        assert_eq!(
            snapshot.find("system-settings.updates").unwrap().placement,
            SettingsPlacement::Page {
                parent_id: "system-settings".to_string(),
            }
        );
        assert_eq!(
            snapshot.find("vcs").unwrap().children_provider.as_deref(),
            Some("vcs.hub.children")
        );
        let vcs_children = child_ids("vcs");
        assert_eq!(
            vcs_children,
            vec![
                "vcs.ignored-files",
                "vcs.commit",
                "vcs.shelf",
                "vcs.file-status-colors",
                "vcs.log",
                "vcs.changelist",
                "vcs.mapping",
                "vcs.confirmation",
                "vcs.issue-navigation",
                "vcs.gitlab",
            ],
            "VCS hub 的 8 个代码组装子页由 children_provider 动态产出"
        );
        for id in [
            "vcs.ignored-files",
            "vcs.commit",
            "vcs.shelf",
            "vcs.file-status-colors",
            "vcs.changelist",
            "vcs.mapping",
            "vcs.confirmation",
            "vcs.issue-navigation",
        ] {
            assert_eq!(
                snapshot.find(id).unwrap().owner,
                SettingsOwner::ide("intellij.platform.vcs.impl"),
                "VCS provider 子页继承 hub owner: {id}"
            );
            assert_eq!(
                snapshot.find(id).unwrap().placement,
                SettingsPlacement::Page {
                    parent_id: "vcs".to_string()
                }
            );
        }
        assert!(
            snapshot.diagnostics.is_empty(),
            "真实父子层级不应产生孤儿/缺父诊断: {:?}",
            snapshot.diagnostics
        );
    }

    #[test]
    fn community_tree_collects_plugin_configurables_filters_disabled_and_uses_schema_form() {
        use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
        use keyide_platform::settings_pages::SettingsField;
        use keyide_platform::ui::settings::{
            ConfigurableEP, SCHEMA_FORM_FACTORY_KEY, contribute_application_configurable,
            contribute_project_configurable, declare_extensions,
        };

        struct PluginPagesPlugin;
        impl Plugin for PluginPagesPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("vendor.demo", "Demo Plugin", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                contribute_project_configurable(
                    host,
                    ConfigurableEP::new("vcs.git", "Git")
                        .with_description("配置 Git 版本控制设置。")
                        .with_keywords(["git", "版本控制"])
                        .in_scope(SettingScope::Project)
                        .with_parent("vcs")
                        .with_group_weight(-500)
                        .with_factory_key("generic.page"),
                );
                contribute_application_configurable(
                    host,
                    ConfigurableEP::new("runtime.vendor.demo.settings", "Demo 设置")
                        .with_description("插件声明式设置页")
                        .with_keywords(["demo", "vendor"])
                        .in_scope(SettingScope::Application)
                        .with_group("group.other")
                        .with_fields([SettingsField::text("vendor.demo.name", "名称")])
                        .with_factory_key(SCHEMA_FORM_FACTORY_KEY),
                );
            }
        }
        let application = Application::new(std::env::temp_dir().join(format!(
            "keyide-product-idea-plugin-catalog-{}",
            std::process::id()
        )));
        declare_extensions(&application).expect("声明统一设置 EP");
        let report = application.load_plugins(&[&PluginPagesPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let tree = build_tree(Some(&application));
        let git = find(&tree, "vcs.git").expect("插件贡献的 Git 页应进入树");
        assert_eq!(
            git.owner,
            Some(SettingsOwner::plugin("vendor.demo")),
            "owner 由扩展点注册自动带插件 id"
        );
        assert_eq!(git.factory_key.as_deref(), Some("generic.page"));
        assert_eq!(
            path_titles(&tree, "vcs.git").as_deref(),
            Some("版本控制 / Git")
        );
        let schema = find(&tree, "runtime.vendor.demo.settings").expect("SchemaForm 插件页");
        assert_eq!(schema.factory_key.as_deref(), Some(SCHEMA_FORM_FACTORY_KEY));
        assert_eq!(schema.owner, Some(SettingsOwner::plugin("vendor.demo")));
        assert_eq!(schema.fields.len(), 1);
        assert_eq!(
            path_titles(&tree, "runtime.vendor.demo.settings").as_deref(),
            Some("其他设置 / Demo 设置")
        );
        let hits = keyide_ui::settings::ui::tree::search(&tree, "vendor.demo", 8);
        assert!(
            hits.iter()
                .any(|hit| hit.id == "runtime.vendor.demo.settings")
        );
        assert!(
            find(&tree, "tools.terminal").is_none(),
            "未装载插件页不得出现在树中"
        );

        application
            .set_plugin_enabled("vendor.demo", false)
            .expect("禁用插件");
        let disabled_tree = build_tree(Some(&application));
        assert!(find(&disabled_tree, "vcs.git").is_none());
        assert!(find(&disabled_tree, "runtime.vendor.demo.settings").is_none());
        application
            .set_plugin_enabled("vendor.demo", true)
            .expect("重新启用");
        let restored = build_tree(Some(&application));
        assert!(find(&restored, "vcs.git").is_some());
        assert!(find(&restored, "runtime.vendor.demo.settings").is_some());
    }

    #[test]
    fn community_tree_merges_runtime_plugin_pages_under_parent_or_other_group() {
        use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

        struct PluginSettingsPlugin;
        impl Plugin for PluginSettingsPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("example.community-test", "Community Test", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                keyide_platform::settings_pages::contribute(
                    host,
                    keyide_platform::settings_pages::Configurable::new(
                        "plugin.settings",
                        "插件设置页",
                    )
                    .with_field(
                        keyide_platform::settings_pages::SettingsField::text("plugin.value", "值"),
                    ),
                );
            }
        }
        let application = Application::new(std::env::temp_dir().join(format!(
            "keyide-product-idea-catalog-{}",
            std::process::id()
        )));
        keyide_platform::settings_pages::declare_extensions(&application).expect("声明旧页 EP");
        let report = application.load_plugins(&[&PluginSettingsPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let tree = build_tree(Some(&application));
        assert!(
            find(&tree, "plugin:plugin.settings").is_some(),
            "外部插件设置页应归入其他设置"
        );
        let other = find(&tree, "group.other").unwrap();
        assert!(
            other
                .children
                .iter()
                .any(|node| node.id == "plugin:plugin.settings")
        );
    }
}
