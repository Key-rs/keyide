//! minimal 第二产品包（UIF-7）：独立品牌/资产、工作台配置、欢迎屏与通知分组数据，
//! 复用 `keyide-ui`/`keyide-platform`，不依赖 IDEA 产品包。
//!
//! 依赖边界：正式依赖只允许 `keyide-ui` + `keyide-platform`；不直接依赖 `gpui-kit`/`gpui`。

use keyide_platform::ui::notifications::{NotificationDisplayType, NotificationGroupDescriptor};
use keyide_platform::ui::theme::IconSource;
use keyide_platform::ui::welcome::{
    OnboardingStepDescriptor, WelcomeActionDescriptor, WelcomeScreenProviderDescriptor,
};
use keyide_ui::workbench::WorkbenchConfig;

pub const ID: &str = "minimal";
pub const DISPLAY_NAME: &str = "Keyide Minimal";
pub const HOME_TITLE: &str = "Keyide Minimal Home";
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_product_data_is_independent_and_valid() {
        assert_eq!(ID, "minimal");
        assert_eq!(DISPLAY_NAME, "Keyide Minimal");
        assert_eq!(HOME_TITLE, "Keyide Minimal Home");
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
}
