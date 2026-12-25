//! 统一设置目录装配（Batch 1）：平台 `SettingsSnapshot` 是唯一目录模型，
//! 内置平台页面 + 应用扩展点贡献（插件/Extension Host）+ 插件注册的 provider/工厂
//! 统一经 `assemble_settings_snapshot` 装配后投影为 UI `TreeNode`。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use keyide_platform::application::Application;
use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{
    ConfigurableEP, ConfigurablePageKind, RegisteredGroup, RegisteredPage, SettingsAssemblyInput,
    SettingsFilterContext, SettingsNode, SettingsProviders, SettingsSnapshot,
    assemble_settings_snapshot, collect_application_entries,
};

use crate::api::settings::ui::tree::{NodeKind, TreeNode};

use super::builtin;

/// `SETTINGS_PAGE_EP` 兼容渲染工厂 key（仅旧代码保留常量；新目录统一用 schema.form）。
pub const LEGACY_PLUGIN_PAGE_FACTORY_KEY: &str = "plugin.schema";

type AvailabilityProbe = Arc<dyn Fn(&SettingsFilterContext) -> bool + Send + Sync>;
type ChildrenProducer = Arc<dyn Fn(&SettingsFilterContext) -> Vec<ConfigurableEP> + Send + Sync>;

#[derive(Default)]
struct CatalogRegistry {
    providers: BTreeMap<String, AvailabilityProbe>,
    children: BTreeMap<String, ChildrenProducer>,
    factories: BTreeMap<String, ()>,
}

fn catalog_registry() -> &'static Mutex<CatalogRegistry> {
    static REGISTRY: OnceLock<Mutex<CatalogRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(CatalogRegistry::default()))
}

/// 插件/模块注册设置页 availability provider（对应 IDEA `ConfigurableProvider` 条件显示）。
pub fn register_provider(
    key: impl Into<String>,
    probe: impl Fn(&SettingsFilterContext) -> bool + Send + Sync + 'static,
) {
    catalog_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .providers
        .insert(key.into(), Arc::new(probe));
}

/// 插件/模块注册动态子页 provider（对应 IDEA `childrenEPName`/Composite 代码组装子页）。
pub fn register_children_provider(
    key: impl Into<String>,
    producer: impl Fn(&SettingsFilterContext) -> Vec<ConfigurableEP> + Send + Sync + 'static,
) {
    catalog_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .children
        .insert(key.into(), Arc::new(producer));
}

/// 插件/模块注册页面工厂 key（用于 `MissingFactory` 诊断判定）。
pub fn register_factory(factory_key: impl Into<String>) {
    catalog_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .factories
        .insert(factory_key.into(), ());
}

/// 当前目录注册表的完整 provider/factory 集（内置 + 运行期注册）。
pub fn catalog_providers() -> SettingsProviders {
    let mut providers = builtin::providers();
    let registry = catalog_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for (key, probe) in &registry.providers {
        let probe = Arc::clone(probe);
        providers.register_provider(key.clone(), move |context| probe(context));
    }
    for (key, producer) in &registry.children {
        let producer = Arc::clone(producer);
        providers.register_children_provider(key.clone(), move |context| producer(context));
    }
    for key in registry.factories.keys() {
        providers.register_factory(key.clone());
    }
    providers.register_factory(LEGACY_PLUGIN_PAGE_FACTORY_KEY);
    providers
}

/// 装配平台唯一目录快照（静态内置 + 应用扩展点；不依赖 GPUI）。
pub fn build_snapshot(application: Option<&Application>) -> SettingsSnapshot {
    let mut context = SettingsFilterContext {
        non_default_project: true,
        ..SettingsFilterContext::default()
    };
    if let Some(application) = application
        && let Ok(disabled) = application.disabled_plugin_ids()
    {
        context.disabled_plugins.extend(disabled);
    }
    let mut groups: Vec<RegisteredGroup> = builtin::registered_groups();
    let mut pages: Vec<RegisteredPage> = builtin::registered_pages();
    if let Some(application) = application {
        let legacy_ids: std::collections::BTreeSet<String> =
            keyide_platform::settings_pages::pages(application)
                .into_iter()
                .map(|entry| entry.value.id.clone())
                .collect();
        let (application_groups, mut application_pages) = collect_application_entries(application);
        for page in &mut application_pages {
            if legacy_ids.contains(&page.descriptor.id) {
                page.descriptor.id = format!("plugin:{}", page.descriptor.id);
                page.descriptor.kind = ConfigurablePageKind::custom(LEGACY_PLUGIN_PAGE_FACTORY_KEY);
                if page.descriptor.parent_id.is_none() && page.descriptor.group_id.is_none() {
                    page.descriptor.group_id =
                        Some(keyide_platform::ui::settings::OTHER_SETTINGS_GROUP_ID.to_string());
                }
            }
        }
        groups.extend(application_groups);
        pages.append(&mut application_pages);
    }
    let input = SettingsAssemblyInput {
        groups,
        pages,
        providers: catalog_providers(),
        context,
        ..SettingsAssemblyInput::default()
    };
    assemble_settings_snapshot(&input, 0)
}

fn tree_node_from_snapshot(node: &SettingsNode, application: Option<&Application>) -> TreeNode {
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
    let source = crate::settings::builtin::BUILTIN_PAGES
        .iter()
        .find(|descriptor| descriptor.id == node.id);
    let localized_title = application
        .filter(|application| application.i18n().locale() == "en-US")
        .and_then(|application| {
            source
                .and_then(|descriptor| descriptor.bundle.zip(descriptor.key))
                .and_then(|(bundle, key)| {
                    let title = application.i18n().text_in_bundle(Some(bundle), key)?;
                    (title != key).then_some(title)
                })
        })
        .or_else(|| {
            application
                .filter(|application| application.i18n().locale() == "en-US")
                .and_then(|application| {
                    let key = match node.id.as_str() {
                        "group.appearance" => Some("keyide.settings.group.appearance"),
                        "group.editor" => Some("keyide.settings.group.editor"),
                        "group.build" => Some("keyide.settings.group.build"),
                        "group.language" => Some("keyide.settings.group.language"),
                        "group.ai" => Some("keyide.settings.group.ai"),
                        "group.tools" => Some("keyide.settings.group.tools"),
                        "group.other" => Some("keyide.settings.group.other"),
                        "group.editor.proofread" => Some("keyide.settings.group.proofread"),
                        "language.external-resources" => {
                            Some("keyide.settings.group.external-resources")
                        }
                        _ => None,
                    }?;
                    let title = application.i18n().text_or_key(key);
                    (title != key).then_some(title)
                })
        })
        .unwrap_or_else(|| node.title.clone());
    let mut tree_node = TreeNode::leaf_with(&node.id, &localized_title, &node.description, kind);
    tree_node.keywords = node.keywords.clone();
    if !tree_node.keywords.contains(&localized_title) {
        tree_node.keywords.push(localized_title);
    }
    tree_node.factory_key = match &node.factory_key {
        Some(key) => Some(key.clone()),
        None if node.kind.is_schema() => {
            Some(keyide_platform::ui::settings::SCHEMA_FORM_FACTORY_KEY.to_string())
        }
        None => None,
    };
    tree_node.scope = node.scope;
    tree_node.owner = Some(node.owner.clone());
    tree_node.fields = node.fields.clone();
    tree_node.options = node.options.clone();
    tree_node.plugin = node.owner.plugin_id().map(str::to_string);
    tree_node.project_scoped = project_scoped;
    tree_node.children = node
        .children
        .iter()
        .map(|child| tree_node_from_snapshot(child, application))
        .collect();
    tree_node
}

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

/// 唯一设置目录入口：返回 UI 树投影（产品包不得再自行构建 `TreeNode`）。
pub fn build_tree(application: Option<&Application>) -> Vec<TreeNode> {
    let snapshot = build_snapshot(application);
    let mut roots: Vec<TreeNode> = snapshot
        .roots
        .iter()
        .map(|node| tree_node_from_snapshot(node, application))
        .collect();
    localize_appearance(&mut roots, application);
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use keyide_platform::settings::SettingScope;
    use keyide_platform::ui::settings::{
        ConfigurableGroupDescriptor, SettingsOwner, SettingsPlacement,
    };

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
    fn core_tree_roots_and_weights_match_real_descriptors() {
        let tree = build_tree(None);
        let root_ids: Vec<&str> = tree.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            root_ids,
            vec![
                "group.appearance",
                "keymap",
                "group.editor",
                "plugins",
                "group.build",
                "group.language",
                "group.ai",
                "group.tools",
                "advanced-settings",
                "group.other",
            ],
            "VCS hub 由 vcs 插件贡献，核心目录不静态内置"
        );
        assert_eq!(tree[0].title, "外观与行为");
        assert_eq!(
            tree.iter()
                .find(|node| node.id == "group.other")
                .unwrap()
                .title,
            "其他设置"
        );
        let appearance_ids: Vec<&str> = tree
            .iter()
            .find(|n| n.id == "group.appearance")
            .unwrap()
            .children
            .iter()
            .map(|n| n.id.as_str())
            .collect();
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
    fn core_tree_contains_real_editor_and_factory_pages() {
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
                "editor.inlay-hints",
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
        assert_eq!(keys.children.len(), 4, "智能键应有 4 个语言子页");
        let completion = find(&tree, "editor.code.completion").unwrap();
        let completion_ids: Vec<&str> = completion.children.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            completion_ids,
            vec![
                "editor.code.completion.popup",
                "editor.code.completion.inline"
            ]
        );
        assert!(
            find(&tree, "vcs").is_none(),
            "未加载 vcs 插件时核心树不含版本控制 hub"
        );
        assert_eq!(
            path_titles(&tree, "look-feel").as_deref(),
            Some("外观与行为 / 外观")
        );
        assert_eq!(
            path_titles(&tree, "system-settings.updates").as_deref(),
            Some("外观与行为 / 系统设置 / 更新")
        );
        for (id, factory_key) in [
            ("look-feel", Some("look-feel")),
            ("keymap", Some("keymap")),
            ("plugins", Some("plugins")),
            ("advanced-settings", Some("advanced-settings")),
            (
                "editor.general.appearance",
                Some("editor.general.appearance"),
            ),
            ("editor.general.tabs", Some("editor.general.tabs")),
            (
                "editor.general.gutter-icons",
                Some("editor.general.gutter-icons"),
            ),
            ("editor.code.postfix", Some("editor.code.postfix")),
            ("editor.code-editing", Some("editor.code-editing")),
            ("editor.font", Some("editor.font")),
            ("editor.code-style", Some("editor.code-style")),
            ("editor.inspections", Some("editor.inspections")),
            ("editor.templates", Some("editor.templates")),
            ("editor.encoding", Some("editor.encoding")),
            ("editor.file-types", Some("editor.file-types")),
            ("editor.inlay-hints", Some("editor.inlay-hints")),
            ("editor.intentions", Some("editor.intentions")),
            (
                "editor.language-injection",
                Some("editor.language-injection"),
            ),
            ("build.tools", Some("build.tools")),
            ("build.debugger", Some("build.debugger")),
            ("build.run-widget", Some("build.run-widget")),
            (
                "language.default-exclusions",
                Some("language.default-exclusions"),
            ),
            (
                "language.template-data-languages",
                Some("language.template-data-languages"),
            ),
            (
                "tools.external-diff-tools",
                Some("tools.external-diff-tools"),
            ),
            ("tools.startup-tasks", Some("tools.startup-tasks")),
            (
                "tools.web-browsers.live-preview",
                Some("tools.web-browsers.live-preview"),
            ),
        ] {
            let node = find(&tree, id).unwrap_or_else(|| panic!("缺少节点 {id}"));
            assert_eq!(node.kind, NodeKind::Page);
            assert_eq!(node.factory_key.as_deref(), factory_key);
        }
        let general = find(&tree, "editor.general").unwrap();
        assert_eq!(general.kind, NodeKind::Group);
        assert_eq!(general.factory_key, None);
        assert!(find(&tree, "look-feel").unwrap().owner.is_some());
        assert!(
            find(&tree, "editor.general.import").is_some_and(|node| node.scope
                == Some(SettingScope::Project)
                && !node.project_scoped),
            "Auto Import 保持 Project scope 但树显示为应用级"
        );
    }

    #[test]
    fn core_tree_has_unique_ids_no_removed_pages_and_empty_diagnostics() {
        let tree = build_tree(None);
        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        let unique: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        assert_eq!(unique.len(), ids.len(), "目录 id 不得重复");
        let registered = builtin::registered_pages();
        let expected_pages = registered.len();
        assert!(
            registered.iter().all(|page| {
                page.descriptor.kind.factory_key() != Some(builtin::GENERIC_PAGE_FACTORY_KEY)
            }),
            "核心目录不得为页面自动生成通用设置表单"
        );
        assert!(
            unique.len() >= expected_pages,
            "分组+页面节点应覆盖全部核心描述符"
        );
        for removed in [
            "run",
            "debug",
            "test",
            "build.debugger.dap",
            "build.debugger.server",
            "build.debugger.profiles",
            "build.clouds",
            "build.run-targets",
            "language.servers",
            "backup-sync",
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
            "language.mermaid",
            "ai.mcp-server",
            "ai.mcp-server.tools",
        ] {
            assert!(
                !unique.contains(removed),
                "已移除/非目标的 keyide 自有/幻影/Java 生态/未实现插件页不应进入核心树: {removed}"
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
            "build.debugger",
            "tools.external-diff-tools",
            "tools.startup-tasks",
            "tools.web-browsers.live-preview",
            "language.default-exclusions",
            "language.template-data-languages",
            "advanced-settings",
            "language.external-resources",
            "language.default-xml-schemas",
            "language.json-schema",
            "language.json-schema.remote",
            "language.xml.catalog",
            "group.editor.proofread",
            "editor.spelling",
            "editor.grazi",
            "editor.code.smart-keys.html-css",
            "editor.code.smart-keys.json",
            "editor.code.smart-keys.markdown",
            "editor.code.smart-keys.yaml",
        ] {
            assert!(unique.contains(required), "缺少核心页面: {required}");
        }
        let snapshot = build_snapshot(None);
        assert!(
            snapshot.diagnostics.is_empty(),
            "核心目录不应有诊断: {:?}",
            snapshot.diagnostics
        );
    }

    #[test]
    fn core_tree_scopes_owners_placements_and_keyword_search_match_descriptors() {
        let tree = build_tree(None);
        for id in [
            "file-colors",
            "scopes",
            "system-settings",
            "editor.code-style",
            "editor.language-injection",
            "language.template-data-languages",
            "build.run-widget",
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
        ] {
            assert!(
                find(&tree, id).is_some_and(|node| !node.project_scoped),
                "{id} 应为应用级页面"
            );
        }
        for (query, expected) in [
            ("嵌入提示", "editor.inlay-hints"),
            ("外部差异工具", "tools.external-diff-tools"),
            ("Live Preview", "tools.web-browsers.live-preview"),
            ("默认排除", "language.default-exclusions"),
            ("智能键", "editor.code.smart-keys"),
            ("外观", "look-feel"),
        ] {
            let hits = crate::api::settings::ui::tree::search(&tree, query, 16);
            assert!(
                hits.iter().any(|hit| hit.id == expected),
                "搜索 {query:?} 应命中 {expected}: {hits:?}"
            );
        }
        for removed_query in ["Maven 导入", "Kotlin 脚本", "注解处理器"] {
            assert!(
                crate::api::settings::ui::tree::search(&tree, removed_query, 16).is_empty(),
                "已移除/非目标页面不应被搜索命中: {removed_query}"
            );
        }
        let snapshot = build_snapshot(None);
        assert_eq!(
            snapshot.find("file-colors").unwrap().scope,
            Some(SettingScope::Project)
        );
        assert_eq!(
            snapshot.find("look-feel").unwrap().scope,
            Some(SettingScope::Application)
        );
        assert_eq!(
            snapshot.find("look-feel").unwrap().owner,
            SettingsOwner::ide("platform.ide.impl")
        );
        assert!(snapshot.find("vcs").is_none());
        assert_eq!(
            snapshot.find("system-settings.updates").unwrap().placement,
            SettingsPlacement::Page {
                parent_id: "system-settings".to_string(),
            }
        );
    }

    #[test]
    fn core_tree_preserves_parent_child_hierarchy_slots_and_ordering() {
        let snapshot = build_snapshot(None);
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
                "editor.code.completion.popup",
                "editor.code.completion.inline",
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
        assert_eq!(
            snapshot
                .find("editor.general")
                .unwrap()
                .children_ep_name
                .as_deref(),
            Some("platform.editorOptionsProvider")
        );
        let popup = snapshot.find("editor.code.completion.popup").unwrap();
        assert_eq!(
            popup.factory_key.as_deref(),
            Some("editor.code.completion.popup")
        );
        assert_eq!(
            popup.placement,
            SettingsPlacement::Slot {
                parent_id: "editor.code.completion".to_string(),
                slot: "editorCompletionConfigurable".to_string(),
            }
        );
        assert_eq!(
            snapshot.find("editor.general.tabs").unwrap().placement,
            SettingsPlacement::Slot {
                parent_id: "editor.general".to_string(),
                slot: "platform.editorOptionsProvider".to_string(),
            }
        );
        assert_eq!(
            snapshot.find("system-settings.updates").unwrap().placement,
            SettingsPlacement::Page {
                parent_id: "system-settings".to_string(),
            }
        );
        assert!(
            snapshot.diagnostics.is_empty(),
            "真实父子层级不应产生孤儿/缺父诊断: {:?}",
            snapshot.diagnostics
        );
    }

    #[test]
    fn plugin_configurables_get_plugin_owner_and_respect_disabled_state() {
        use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
        use keyide_platform::settings_pages::SettingsField;
        use keyide_platform::ui::settings::{
            ConfigurableEP, SCHEMA_FORM_FACTORY_KEY, contribute_application_configurable,
            contribute_project_configurable, contribute_settings_group, declare_extensions,
        };

        struct PluginPagesPlugin;
        impl Plugin for PluginPagesPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("vendor.demo", "Demo Plugin", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                contribute_settings_group(
                    host,
                    ConfigurableGroupDescriptor::new("vcs", "版本控制").with_weight(45),
                );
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
        let application = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-plugin-catalog-{}", std::process::id())),
        );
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
        let hits = crate::api::settings::ui::tree::search(&tree, "vendor.demo", 8);
        assert!(
            hits.iter()
                .any(|hit| hit.id == "runtime.vendor.demo.settings")
        );
        assert!(
            find(&tree, "tools.terminal").is_none(),
            "核心树不得内置插件专属页"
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
    fn legacy_plugin_pages_merge_under_other_group_with_compat_factory() {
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
        let application = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-legacy-catalog-{}", std::process::id())),
        );
        keyide_platform::settings_pages::declare_extensions(&application).expect("声明旧页 EP");
        let report = application.load_plugins(&[&PluginSettingsPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let tree = build_tree(Some(&application));
        let page = find(&tree, "plugin:plugin.settings").expect("旧插件页归入其他设置");
        assert_eq!(
            page.factory_key.as_deref(),
            Some(super::LEGACY_PLUGIN_PAGE_FACTORY_KEY)
        );
        let other = find(&tree, "group.other").unwrap();
        assert!(
            other
                .children
                .iter()
                .any(|node| node.id == "plugin:plugin.settings")
        );
    }

    #[test]
    fn catalog_registry_applies_provider_conditions_and_dynamic_children() {
        use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
        use keyide_platform::ui::settings::{
            ConfigurableEP, contribute_project_configurable, declare_extensions,
        };

        let available = Arc::new(AtomicBool::new(false));
        let probe_flag = Arc::clone(&available);
        register_provider("vendor.dynamic.available", move |_| {
            probe_flag.load(Ordering::SeqCst)
        });
        register_children_provider("vendor.dynamic.children", |_| {
            vec![
                ConfigurableEP::new("vendor.dynamic.child", "动态子页")
                    .with_description("由 children provider 生成")
                    .in_scope(SettingScope::Project)
                    .with_parent("vendor.dynamic")
                    .with_factory_key("generic.page"),
            ]
        });
        register_factory("generic.page");

        struct DynamicPlugin;
        impl Plugin for DynamicPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("vendor.dynamic", "Dynamic", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                contribute_project_configurable(
                    host,
                    ConfigurableEP::new("vendor.dynamic", "动态分组")
                        .in_scope(SettingScope::Project)
                        .as_group()
                        .dynamic()
                        .with_group_weight(-2000)
                        .with_provider("vendor.dynamic.available")
                        .with_children_provider("vendor.dynamic.children"),
                );
            }
        }

        let application = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-provider-catalog-{}", std::process::id())),
        );
        declare_extensions(&application).expect("声明统一设置 EP");
        let report = application.load_plugins(&[&DynamicPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let hidden = build_tree(Some(&application));
        assert!(
            find(&hidden, "vendor.dynamic").is_none(),
            "availability provider 为 false 时整个节点隐藏"
        );
        assert!(find(&hidden, "vendor.dynamic.child").is_none());

        available.store(true, Ordering::SeqCst);
        let visible = build_tree(Some(&application));
        assert!(find(&visible, "vendor.dynamic").is_some());
        assert!(
            find(&visible, "vendor.dynamic.child").is_some(),
            "children provider 在可见时动态产出子页"
        );
        let snapshot = build_snapshot(Some(&application));
        assert!(
            snapshot.diagnostics.is_empty(),
            "动态 provider 组装的节点不应有诊断: {:?}",
            snapshot.diagnostics
        );
    }
}
