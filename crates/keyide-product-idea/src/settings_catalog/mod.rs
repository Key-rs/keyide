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
        catalog_ide::mcp(),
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
