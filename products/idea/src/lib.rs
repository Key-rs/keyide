//! IDEA 产品包（UIF-7）：品牌、主题/图标资产、默认工作台配置、欢迎屏 provider、
//! 通知分组与产品面板 key 数据。
//!
//! 依赖边界：正式依赖只允许 `keyide-ui` + `keyide-platform`；不直接依赖 `gpui-kit`/`gpui`，
//! 产品所需视图/接口由 `keyide-ui` 暴露（当前数据层不需要视图类型）。

pub mod action_catalog;
pub mod appearance;
pub mod chrome;
pub mod gradient;
pub mod icon_table;
pub mod icons;
pub mod language;
pub mod language_pack;
pub mod local_history;
pub mod menu_data;
pub mod placeholders;
pub mod product_conventions;
pub mod runtime_options;
pub mod settings_data;
pub mod settings_entry_menu;
pub mod theme;
pub mod tree_panel;
pub mod workspace_policy;

use keyide_platform::ui::notifications::{NotificationDisplayType, NotificationGroupDescriptor};
use keyide_platform::ui::theme::IconSource;
use keyide_platform::ui::welcome::{
    OnboardingStepDescriptor, WelcomeActionDescriptor, WelcomeScreenProviderDescriptor,
};
use keyide_ui::api::workbench::WorkbenchConfig;

pub const ID: &str = "idea";
pub const DISPLAY_NAME: &str = "IDEA";
pub const HOME_TITLE: &str = "IntelliJ IDEA Home";
/// IDEA 产品装载的插件 ID 清单（产品只决定加载哪些插件，不写死插件内部实现）。
pub const PLUGIN_IDS: &[&str] = &["platform", "vcs", "vcs-github", "terminal", "cmake", "git"];

/// 16×16 产品 logo（随产品包编译）。
pub const LOGO_SVG: &[u8] = include_bytes!("../assets/icons/idea_16.svg");
/// 内置深/浅主题 JSON（产品资产，随产品包编译）。
pub const THEME_DARK_JSON: &str = include_str!("../assets/themes/idea-islands-dark.json");
pub const THEME_LIGHT_JSON: &str = include_str!("../assets/themes/idea-islands-light.json");
pub const THEME_DARK_PATH: &str = "products/idea/assets/themes/idea-islands-dark.json";
pub const THEME_LIGHT_PATH: &str = "products/idea/assets/themes/idea-islands-light.json";

/// 产品默认启用的专属面板工厂 key（`build` 已归通用面板描述符，不在此重复）。
pub const PRODUCT_PANEL_KEYS: &[&str] = &["editor", "commit", "targets", "diff"];

/// 默认工作台配置：品牌/标题/logo + 通用面板与产品专属面板工厂 key。
pub fn workbench_config() -> WorkbenchConfig {
    let mut config = WorkbenchConfig::new(ID, DISPLAY_NAME, HOME_TITLE)
        .with_logo(IconSource::bytes(LOGO_SVG.to_vec()));
    for descriptor in keyide_ui::api::panels::builtin_general_panels() {
        config = config.with_panel_factory_key(descriptor.factory_key);
    }
    for key in PRODUCT_PANEL_KEYS {
        config = config.with_panel_factory_key(*key);
    }
    config
}

/// 产品欢迎屏 provider（经 `keyide.welcomeScreen` EP 注册）。
pub fn welcome_provider() -> WelcomeScreenProviderDescriptor {
    WelcomeScreenProviderDescriptor::new(format!("{ID}.welcome"), HOME_TITLE)
        .with_priority(100)
        .with_factory_key(format!("{ID}.welcome"))
        .with_recent_projects_limit(10)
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
            OnboardingStepDescriptor::new("product.open", "打开或创建项目")
                .with_description("从本地目录或版本控制开始。")
                .with_command("OpenFolder")
                .with_weight(1),
            OnboardingStepDescriptor::new("product.toolchain", "配置工具链")
                .with_description("确认构建工具链与运行配置。")
                .with_command("Build.Configure")
                .with_weight(2),
            OnboardingStepDescriptor::new("product.run", "构建并运行")
                .with_description("使用运行配置启动并查看输出。")
                .with_command("Run")
                .with_weight(3),
        ])
}

/// 产品通知分组数据（经 `keyide.notificationGroup` EP 注册）。
pub fn notification_groups() -> Vec<NotificationGroupDescriptor> {
    vec![
        NotificationGroupDescriptor::new(format!("{ID}.product"), format!("{DISPLAY_NAME} 产品"))
            .with_display_type(NotificationDisplayType::Balloon)
            .with_weight(200),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_identity_assets_and_theme_json_are_packaged() {
        assert_eq!(ID, "idea");
        assert_eq!(DISPLAY_NAME, "IDEA");
        assert_eq!(HOME_TITLE, "IntelliJ IDEA Home");
        assert_eq!(
            PLUGIN_IDS,
            ["platform", "vcs", "vcs-github", "terminal", "cmake", "git"]
        );
        let logo = std::str::from_utf8(LOGO_SVG).expect("logo 是 UTF-8 SVG");
        assert!(logo.starts_with("<svg"));
        assert!(logo.contains("</svg>"));
        assert!(THEME_DARK_JSON.contains("IDEA Islands Dark"));
        assert!(THEME_LIGHT_JSON.contains("IDEA Islands Light"));
        assert!(THEME_DARK_PATH.ends_with("idea-islands-dark.json"));
        assert!(THEME_LIGHT_PATH.ends_with("idea-islands-light.json"));
    }

    #[test]
    fn workbench_config_contains_general_and_product_panel_keys() {
        let config = workbench_config();
        assert!(config.validate().is_ok());
        assert_eq!(config.product_id, "idea");
        for descriptor in keyide_ui::api::panels::builtin_general_panels() {
            assert!(config.panel_factory_keys.contains(&descriptor.factory_key));
        }
        for key in PRODUCT_PANEL_KEYS {
            assert!(config.panel_factory_keys.contains(&(*key).to_string()));
        }
    }

    #[test]
    fn welcome_provider_and_notification_groups_validate() {
        let welcome = welcome_provider();
        assert!(welcome.validate().is_ok());
        assert_eq!(welcome.id, "idea.welcome");
        assert_eq!(welcome.priority, 100);
        assert_eq!(welcome.onboarding_steps.len(), 3);
        assert!(welcome.actions.iter().any(|action| action.primary));
        let groups = notification_groups();
        assert_eq!(groups.len(), 1);
        assert!(groups[0].validate().is_ok());
        assert_eq!(groups[0].id.as_str(), "idea.product");
        assert!(groups[0].display_name.contains("产品"));
    }
}
