//! minimal 第二产品包（UIF-7）：独立品牌/资产、工作台配置、欢迎屏与通知分组数据，
//! 复用 `keyide-ui`/`keyide-platform`，不依赖 IDEA 产品包。
//!
//! 依赖边界：正式依赖只允许 `keyide-ui` + `keyide-platform`；不直接依赖 `gpui-kit`/`gpui`。

pub mod action_catalog;
pub mod chrome;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};
use keyide_platform::ui::notifications::{NotificationDisplayType, NotificationGroupDescriptor};
use keyide_platform::ui::theme::IconSource;
use keyide_platform::ui::welcome::{
    OnboardingStepDescriptor, WelcomeActionDescriptor, WelcomeScreenProviderDescriptor,
};
use keyide_ui::api::workbench::WorkbenchConfig;

pub const ID: &str = "minimal";
pub const DISPLAY_NAME: &str = "Keyide Minimal";
pub const HOME_TITLE: &str = "Keyide Minimal Home";
/// minimal 产品装载的插件 ID 清单（不加载 IDEA 插件）。
pub const PLUGIN_IDS: &[&str] = &["minimal"];
pub const LOGO_SVG: &[u8] = include_bytes!("../assets/icons/minimal_16.svg");

/// minimal 产品启用的面板工厂 key 子集（共享核心编辑区/项目树/通知）。
pub const PANEL_FACTORY_KEYS: &[&str] = &["editor", "project", "notifications"];

pub fn workbench_config() -> WorkbenchConfig {
    let mut config = WorkbenchConfig::new(ID, DISPLAY_NAME, HOME_TITLE)
        .with_logo(IconSource::bytes(LOGO_SVG.to_vec()));
    for key in PANEL_FACTORY_KEYS {
        config = config.with_panel_factory_key(*key);
    }
    config
}

pub fn welcome_provider() -> WelcomeScreenProviderDescriptor {
    WelcomeScreenProviderDescriptor::new(format!("{ID}.welcome"), HOME_TITLE)
        .with_priority(50)
        .with_factory_key(format!("{ID}.welcome"))
        .with_recent_projects_limit(5)
        .with_actions([
            WelcomeActionDescriptor::new("open", "打开")
                .with_command("OpenFolder")
                .primary()
                .with_weight(1),
            WelcomeActionDescriptor::new("new", "新建")
                .with_command("NewProject")
                .with_weight(2),
        ])
        .with_onboarding_steps([
            OnboardingStepDescriptor::new("minimal.open", "打开文件夹")
                .with_description("选择一个本地文件夹开始编辑。")
                .with_command("OpenFolder")
                .with_weight(1),
            OnboardingStepDescriptor::new("minimal.edit", "编辑文件")
                .with_description("在项目树双击文件打开多标签编辑器。")
                .with_command("File.Open")
                .with_weight(2),
            OnboardingStepDescriptor::new("minimal.settings", "调整设置")
                .with_description("通过设置窗口配置编辑器与通知。")
                .with_command("ShowSettings")
                .with_weight(3),
        ])
}

pub fn notification_groups() -> Vec<NotificationGroupDescriptor> {
    vec![
        NotificationGroupDescriptor::new(format!("{ID}.product"), format!("{DISPLAY_NAME} 产品"))
            .with_display_type(NotificationDisplayType::Balloon)
            .with_weight(200),
    ]
}

const PROJECT_ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20"><path fill="#CED0D6" d="M3 5.5A1.5 1.5 0 0 1 4.5 4h3.6l1.6 2h5.8A1.5 1.5 0 0 1 17 7.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 3 14.5z"/></svg>"##;

const NOTIFICATIONS_ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20"><path fill="#CED0D6" d="M10 3a4 4 0 0 0-4 4v3l-1.5 2h11L14 10V7a4 4 0 0 0-4-4zm0 14a2 2 0 0 0 2-2H8a2 2 0 0 0 2 2z"/></svg>"##;

/// minimal 产品插件（UIF-7 阶段 3 起迁入 minimal 产品包）：只贡献项目树与通知两个最小工具窗。
pub struct MinimalPlugin;

impl Plugin for MinimalPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("minimal", "Minimal", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        for contribution in [project(), notifications()] {
            contribute_tool_window(host, contribution);
        }
    }
}

fn project() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("project", "项目", ToolWindowAnchor::Left, 0)
        .with_hint("真实工程文件树。")
        .with_icon(PROJECT_ICON)
}

fn notifications() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("notifications", "通知", ToolWindowAnchor::Right, 0)
        .with_hint("通知中心：共享通知能力的最小工具窗口。")
        .with_icon(NOTIFICATIONS_ICON)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_product_data_is_independent_and_valid() {
        assert_eq!(ID, "minimal");
        assert_eq!(DISPLAY_NAME, "Keyide Minimal");
        assert_eq!(HOME_TITLE, "Keyide Minimal Home");
        assert_eq!(PLUGIN_IDS, ["minimal"]);
        let logo = std::str::from_utf8(LOGO_SVG).expect("logo 是 UTF-8 SVG");
        assert!(logo.starts_with("<svg"));
        assert!(logo.contains("#2F6FED"));

        let config = workbench_config();
        assert!(config.validate().is_ok());
        assert_eq!(config.product_id, "minimal");
        assert_eq!(
            config.panel_factory_keys,
            vec![
                "editor".to_string(),
                "project".to_string(),
                "notifications".to_string()
            ]
        );
        assert!(!config.panel_factory_keys.contains(&"terminal".to_string()));

        let welcome = welcome_provider();
        assert!(welcome.validate().is_ok());
        assert_eq!(welcome.id, "minimal.welcome");
        assert_eq!(welcome.priority, 50);
        assert_eq!(welcome.onboarding_steps.len(), 3);
        let groups = notification_groups();
        assert!(groups[0].validate().is_ok());
        assert_eq!(groups[0].id.as_str(), "minimal.product");
    }

    #[test]
    fn minimal_uses_shared_platform_catalog_without_idea_plugin_pages() {
        fn contains(nodes: &[keyide_ui::api::settings::ui::tree::TreeNode], id: &str) -> bool {
            nodes
                .iter()
                .any(|node| node.id == id || contains(&node.children, id))
        }
        let tree = keyide_ui::api::settings::catalog::build_tree(None);
        for expected in ["look-feel", "keymap", "notifications", "group.other"] {
            assert!(contains(&tree, expected), "minimal 共享目录缺少 {expected}");
        }
        for idea_only in ["vcs", "vcs.git", "tools.terminal", "ai.mcp-server"] {
            assert!(
                !contains(&tree, idea_only),
                "minimal 不应加载 IDEA 插件专属页 {idea_only}"
            );
        }
    }

    #[test]
    fn minimal_plugin_contributes_only_project_and_notifications_tool_windows() {
        let application = keyide_platform::Application::new(std::env::temp_dir().join(format!(
            "keyide-product-minimal-plugin-{}",
            std::process::id()
        )));
        keyide_platform::tool_windows::declare_extensions(&application).expect("声明工具窗 EP");
        let report = application.load_plugins(&[&MinimalPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let entries = application
            .extensions()
            .items(&keyide_platform::tool_windows::TOOL_WINDOW_EP);
        let mut ids: Vec<_> = entries
            .iter()
            .map(|entry| entry.value.id.to_string())
            .collect();
        ids.sort();
        assert_eq!(ids, ["notifications", "project"]);
    }
}
