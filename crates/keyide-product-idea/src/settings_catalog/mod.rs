//! IDEA 2026.3 设置分类目录（P7.1）：根列表装配、插件页合并与节点头构建助手。
//!
//! 各区域数据拆在 `catalog_ide` / `catalog_build` / `catalog_language` /
//! `catalog_tools`；标题/说明取自 IDEA 2026.3 安装包注册与 `localization-zh`
//! 中文资源。截图口径的根列表把 `ai` 组显示为“MCP 服务器”，页内保留
//! Air / MCP 服务器 / 技能三页。

mod catalog_build;
mod catalog_ide;
mod catalog_language;
mod catalog_tools;
pub mod tree;

use keyide_platform::Application;

use self::tree::{NodeKind, TreeNode};

const DESC_OTHER: &str = "与非捆绑的自定义插件相关并且未被分配给任何其他类别的设置";
const DESC_KEYMAP: &str = "配置键盘快捷键和按键映射方案。";
const DESC_PLUGINS: &str = "管理已安装的插件并浏览插件市场。";
const DESC_BACKUP: &str = "配置 IDE 设置的备份与同步。";
const DESC_ADVANCED: &str = "配置 IDE 的高级选项。";

pub fn group(id: &str, title: &str, description: &str, children: Vec<TreeNode>) -> TreeNode {
    TreeNode::group(id, title, description, children)
}

pub fn leaf(id: &str, title: &str) -> TreeNode {
    TreeNode::leaf(id, title)
}

pub fn live(id: &str, title: &str, description: &str, kind: NodeKind, keywords: &str) -> TreeNode {
    TreeNode::leaf_with(id, title, description, kind).with_keywords(keywords)
}

/// 静态分类树 + 运行期 `SETTINGS_PAGE_EP` 插件页（归入“其他设置”）。
fn tr_owned(application: Option<&Application>, key: &str) -> String {
    application
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
}

pub fn build_tree(application: Option<&Application>) -> Vec<TreeNode> {
    let mut roots = vec![
        catalog_ide::appearance(),
        live(
            "keymap",
            "按键映射",
            DESC_KEYMAP,
            NodeKind::Keymap,
            "keymap 快捷键 键盘",
        ),
        catalog_ide::editor(),
        live(
            "plugins",
            "插件",
            DESC_PLUGINS,
            NodeKind::Plugins,
            "plugin 插件 市场 扩展 宿主",
        ),
        catalog_ide::vcs(),
        catalog_build::build(),
        catalog_language::language(),
        catalog_tools::tools(),
        leaf("backup-sync", "Backup and Sync")
            .with_description(DESC_BACKUP, "backup sync 备份 同步 设置"),
        live(
            "advanced-settings",
            "高级设置",
            DESC_ADVANCED,
            NodeKind::Operations,
            "advanced 高级 安全 凭据 遥测 更新 崩溃 远程",
        ),
    ];
    let mut plugin_pages = Vec::new();
    if let Some(application) = application {
        for entry in keyide_platform::settings_pages::pages(application) {
            let page = &entry.value;
            let node = TreeNode::leaf_with(
                &format!("plugin:{}", page.id),
                &page.title,
                &page.description,
                NodeKind::Plugin,
            )
            .with_keywords(&format!("{} {} 插件 设置", page.id, page.search_keywords()))
            .with_plugin(entry.plugin.0);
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
    }
    if !plugin_pages.is_empty() {
        roots.push(group("group.other", "其他设置", DESC_OTHER, plugin_pages));
    }
    localize_appearance(&mut roots, application);
    roots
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

/// 外观页标题/说明走 i18n（默认 zh-CN 与静态文案逐字一致；en-US 可在新开设置窗看到）。
fn localize_appearance(roots: &mut [TreeNode], application: Option<&Application>) {
    fn visit(nodes: &mut [TreeNode], application: Option<&Application>) {
        for node in nodes {
            if node.id == "look-feel" {
                node.title = tr_owned(application, "settings.appearance.title");
                node.description = tr_owned(application, "settings.appearance.description");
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

    fn count(nodes: &[TreeNode]) -> (usize, usize, usize) {
        let mut total = 0;
        let mut leaves = 0;
        let mut groups = 0;
        for node in nodes {
            total += 1;
            if node.has_children() {
                groups += 1;
                let (t, l, g) = count(&node.children);
                total += t;
                leaves += l;
                groups += g;
            } else {
                leaves += 1;
            }
        }
        (total, leaves, groups)
    }

    fn flat_ids(nodes: &[TreeNode], out: &mut Vec<String>) {
        for node in nodes {
            out.push(node.id.clone());
            flat_ids(&node.children, out);
        }
    }

    #[test]
    fn community_tree_prunes_unbundled_pages_and_keeps_observed_order() {
        // R3-02：对拍 `.scratch/idea-ref/settings/` 的 IDEA Community 2026.3 实机截图与
        // 本机 OSS 插件目录（无 CMake/Python/Rust/C++/Docker/Database/AI Assistant 等插件）。
        let tree = build_tree(None);
        let roots: Vec<&str> = tree.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            roots,
            vec![
                "group.appearance",
                "keymap",
                "group.editor",
                "plugins",
                "vcs",
                "group.build",
                "group.language",
                "group.tools",
                "backup-sync",
                "advanced-settings",
            ]
        );
        let appearance: Vec<&str> = tree[0]
            .children
            .iter()
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(
            appearance,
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
        let vcs = tree.iter().find(|node| node.id == "vcs").expect("vcs 组");
        let vcs_children: Vec<&str> = vcs.children.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(vcs_children.len(), 11);
        assert_eq!(vcs_children.last(), Some(&"vcs.gitlab"));
        assert!(!vcs_children.contains(&"vcs.perforce"));

        let mut ids = Vec::new();
        flat_ids(&tree, &mut ids);
        for forbidden in [
            "group.mcp",
            "ai.air",
            "ai.mcp-server",
            "ai.skills",
            "vcs.perforce",
            "build.cmake",
            "build.docker",
            "build.dynamic-analysis",
            "build.embedded",
            "build.tools",
            "build.toolchains",
            "build.deploy",
            "build.mesonic",
            "build.meson",
            "build.compiledb",
            "build.makefile",
            "build.custom-targets",
            "build.python-interpreter",
            "build.python-console",
            "build.toolchains",
            "tools.ai-assistant",
            "group.tools.database",
            "language.cpp",
            "language.rust",
            "language.python",
            "language.devicetree",
            "language.qml",
            "language.javascript",
            "language.typescript",
            "language.js-runtime",
            "language.nodejs",
            "language.platformio",
            "language.sql-dialects",
            "language.sql-scopes",
            "language.xslt",
            "language.xslt-assoc",
            "language.stylesheets",
        ] {
            assert!(
                !ids.iter().any(|id| id == forbidden),
                "非 IDEA Community 页面 {forbidden} 不应留在目录"
            );
        }
        assert!(
            ids.iter().any(|id| id == "language.default-xml-schemas"),
            "实机 HTTP 搜索树可见的 Default XML Schemas 页应登记"
        );
        // R3-02 补齐 Community 捆绑的 Java/Kotlin/Groovy/Maven/Gradle/HTML/XML/JSON/YAML/TOML、
        // Editor General 与 Editor Code 子页及项目作用域标记。
        for expected in [
            "language.java",
            "language.java.jvm-logging",
            "language.kotlin",
            "language.kotlin.scripting",
            "language.groovy",
            "language.html",
            "language.xml",
            "language.xml.catalog",
            "language.json",
            "language.yaml",
            "language.toml",
            "build.maven",
            "build.maven.importing",
            "build.maven.test-running",
            "build.gradle",
            "build.gradle.xdl",
            "build.compiler",
            "build.compiler.annotation-processors",
            "build.compiler.kotlin",
            "build.remote-jar-repositories",
            "editor.general.tabs",
            "editor.general.tabs.appearance",
            "editor.code.smart-keys",
            "editor.code.soft-wraps",
            "editor.code.folding",
        ] {
            assert!(
                ids.iter().any(|id| id == expected),
                "缺少 Community 页面 {expected}"
            );
        }
        let scoped = |id: &str| {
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
            find(&tree, id).is_some_and(|node| node.project_scoped)
        };
        assert!(scoped("run") && scoped("debug") && scoped("test"));
        assert!(scoped("vcs.git") && scoped("language.kotlin"));
        assert!(!scoped("look-feel") && !scoped("vcs.log"));
        let (total, leaves, groups) = count(&tree);
        assert_eq!((total, leaves, groups), (144, 124, 20));
    }
}
