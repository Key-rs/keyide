//! IDEA 产品包（UIF-7）：品牌、主题/图标资产、默认工作台配置、欢迎屏 provider、
//! 通知分组与产品面板 key 数据。
//!
//! 依赖边界：正式依赖只允许 `keyide-ui` + `keyide-platform`；不直接依赖 `gpui-kit`/`gpui`，
//! 产品所需视图/接口由 `keyide-ui` 暴露（当前数据层不需要视图类型）。

pub mod action_catalog;
pub mod appearance;
pub mod chrome;
pub mod gradient;
pub mod i18n;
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

use keyide_platform::i18n::MessageBundle;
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

/// 内置界面语言包（zh-CN/en-US）：产品专属本地化文案；通用 i18n 服务/EP 契约在平台。
pub fn i18n_bundles() -> Vec<MessageBundle> {
    fn pair(key: &str, text: &str) -> (String, String) {
        (key.to_string(), text.to_string())
    }
    let zh = MessageBundle::new("zh-CN").with_messages([
        pair("settings.appearance.title", "外观"),
        pair(
            "settings.appearance.description",
            "自定义界面主题、编辑器语法配色方案、图标主题与界面语言。",
        ),
        pair("settings.appearance.group", "界面外观"),
        pair("settings.appearance.theme", "主题"),
        pair(
            "settings.appearance.theme.description",
            "切换深色/浅色 IDEA Islands 主题令牌（默认外观保持 IDEA Islands Dark）。",
        ),
        pair("settings.appearance.syntax", "语法配色方案"),
        pair(
            "settings.appearance.syntax.description",
            "编辑器关键字/字符串/注释/数字/函数/类型配色；可独立于界面主题。",
        ),
        pair("settings.appearance.syntax.follow", "跟随界面主题"),
        pair(
            "settings.appearance.syntax.follow_detail",
            "使用当前界面主题自带的语法配色",
        ),
        pair("settings.appearance.icon_theme", "图标主题"),
        pair(
            "settings.appearance.icon_theme.description",
            "工具栏/状态栏/设置窗口等图标集；可跟随界面明暗或选独立图标主题。",
        ),
        pair("settings.appearance.icon_theme.follow", "跟随界面主题"),
        pair("settings.appearance.icon_theme.dark", "深色图标"),
        pair("settings.appearance.icon_theme.light", "浅色图标"),
        pair("settings.appearance.language", "界面语言"),
        pair(
            "settings.appearance.language.description",
            "切换内置界面文案语言；插件可通过 I18N_BUNDLE_EP 补充译文。",
        ),
        pair("settings.appearance.language.zh", "简体中文"),
        pair("settings.appearance.language.en", "English"),
        pair("settings.keymap.title", "按键映射方案"),
        pair("settings.keymap.actions", "动作"),
        pair("settings.keymap.shortcut", "快捷键"),
        pair("settings.keymap.status", "状态"),
        pair("settings.keymap.conflict", "冲突"),
        pair("settings.keymap.unbound", "未绑定"),
        pair(
            "settings.keymap.hint",
            "在列表中选择一个动作以查看或编辑快捷键。",
        ),
        pair("settings.keymap.add", "添加键盘快捷键"),
        pair("settings.keymap.remove", "移除快捷键"),
        pair("settings.keymap.reset", "重置"),
        pair("settings.keymap.confirm", "确定"),
        pair("settings.keymap.cancel", "取消"),
        pair(
            "settings.keymap.input_placeholder",
            "按下组合键或输入（如 Ctrl+Alt+K）",
        ),
        pair("settings.keymap.updated", "快捷键已更新"),
        pair("settings.keymap.cancelled", "已取消修改"),
        pair("settings.keymap.conflict_remove", "移除冲突快捷键"),
        pair("settings.keymap.conflict_keep", "保留"),
        pair("settings.keymap.default", "默认"),
        pair("settings.keymap.current", "当前"),
        pair("settings.keymap.none", "无"),
        pair(
            "settings.keymap.selected_missing",
            "选中的动作已不在注册表中。",
        ),
        pair(
            "settings.keymap.no_kernel",
            "没有应用内核，无法读取键位设置",
        ),
        pair("settings.keymap.default_description", "具有 Windows 和 Linux 原始 IntelliJ 快捷键的默认按键映射"),
        pair("settings.keymap.reference_prefix", "IDEA 默认参考"),
        pair("settings.required_plugins.title_line_2", "如果缺少必需插件或需要更新，IntelliJ IDEA 将通知您。"),
        pair("settings.shared_config_message", "共享配置存储在 .idea 目录中，其他团队成员可以通过 VCS 使用。"),
        pair("settings.language_region.help_url", "https://www.jetbrains.com/help/idea/region-settings.html"),
        pair("settings.language_region.hint_line_1", "选择一个区域以确保许可、JetBrains Marketplace 和"),
        pair("settings.updates.toolbox_line", "Toolbox App: https://www.jetbrains.com/toolbox-app/"),
        pair("settings.updates.promo_line", "了解其他 JetBrains 产品等"),
        pair("settings.privacy.url_data_collection", "https://www.jetbrains.com/legal/docs/terms/product_data_collection/"),
        pair("settings.privacy.url_ai_policy", "https://www.jetbrains.com/help/ai/data-collection-and-use-policy.html"),
        pair("settings.privacy.url_privacy_policy", "https://www.jetbrains.com/company/privacy.html"),
        pair("settings.privacy.copy.1", "帮助塑造 JetBrains 产品的未来。通过共享您的数据和使用统计信息，"),
        pair("settings.privacy.copy.2", "适用于所有已安装的 JetBrains 产品"),
        pair("settings.privacy.copy.3", "To measure and improve integration with JetBrains AI, we can "),
        pair("settings.privacy.copy.4", "This option enables or disables the detailed data collection by JetBrains AI in all"),
        pair("settings.privacy.copy.5", "on JetBrains servers. If you work on a project where you don't want to share"),
        pair("settings.privacy.copy.6", "Allow detailed data collection by JetBrains AI"),
        pair("settings.privacy.copy.7", "By subscribing, I understand JetBrains s.r.o. will process my email address for"),
        pair("settings.privacy.copy.8", "consent at any time in privacy settings in the JetBrains account."),
        pair("settings.editor_import.java_title", "Java"),
        pair("settings.editor_import.static_comment", "示例: 'java.util.Objects' 或 'java.util.Objects.requireNonNull'。使用 '-' 排除，例如: '-java.util.Objects.requireNonNull'"),
        pair("settings.editor_folding.collapse_closures_label", "\"闭包\" (在 Java 8 前，实现一个方法的匿名类)"),
        pair("settings.editor_folding.java_group_title", "Java"),
        pair("settings.breadcrumbs.lang.0", "HTML"),
        pair("settings.breadcrumbs.lang.1", "Java"),
        pair("settings.breadcrumbs.lang.2", "JSON"),
        pair("settings.breadcrumbs.lang.3", "Markdown"),
        pair("settings.breadcrumbs.lang.4", "XHTML"),
        pair("settings.breadcrumbs.lang.5", "XML"),
        pair("settings.breadcrumbs.lang.6", "YAML"),
        pair("settings.presentation_assistant.keymap.alt_5", "Eclipse"),
        pair("settings.menus_toolbars.menu_git", "Git"),
        pair("settings.completion_inline.no_plugins", "您没有启用任何 JetBrains 内联代码补全插件:"),
        pair("settings.completion_inline.ai_assistant", "JetBrains AI Assistant"),
        pair("keyide.accessibility.color-blindness.help", "颜色觉缺陷校准会使用色盲友好配色方案，应用后需要重新启动。"),
        pair("keyide.accessibility.sound.preview", "已预览声音信号"),
        pair("keyide.settings.group.appearance", "外观与行为"),
        pair("keyide.settings.group.editor", "编辑器"),
        pair("keyide.settings.group.build", "构建、执行、部署"),
        pair("keyide.settings.group.language", "语言和框架"),
        pair("keyide.settings.group.ai", "AI"),
        pair("keyide.settings.group.tools", "工具"),
        pair("keyide.settings.group.other", "其他设置"),
        pair("keyide.settings.group.proofread", "拼写检查"),
        pair("keyide.settings.group.external-resources", "外部资源"),
        pair("keyide.plugins.filter.all", "全部"),
        pair("keyide.plugins.filter.enabled", "已启用"),
        pair("keyide.plugins.filter.disabled", "已禁用"),
        pair("settings.completion_popup.command_title", "命令补全"),
        pair("settings.completion_popup.command_enabled", "启用命令补全"),
        pair("settings.completion_popup.command_group", "在单独的组中显示命令补全"),
        pair("settings.completion_popup.command_read_only", "在只读文件中启用命令补全"),
        pair("settings.completion_popup.command_help", "在支持的场景中，可从补全弹窗执行操作。"),
        pair("settings.completion_popup.html_auto", "在 HTML 文本中键入时弹出标签名建议"),
        pair("settings.completion_popup.excluded_classes", "配置不参与补全的类"),
        pair("keyide.plugins.bundled", "内置"),
        pair("keyide.plugins.runtime", "运行时"),
        pair("keyide.plugins.no_match", "未找到匹配的插件"),
    ]);
    let en = MessageBundle::new("en-US").with_messages([
        pair("settings.appearance.title", "Appearance"),
        pair(
            "settings.appearance.description",
            "Customize the UI theme, editor color scheme, icon theme and interface language.",
        ),
        pair("settings.appearance.group", "UI Appearance"),
        pair("settings.appearance.theme", "Theme"),
        pair(
            "settings.appearance.theme.description",
            "Switch between dark/light IDEA Islands design tokens.",
        ),
        pair("settings.appearance.syntax", "Color Scheme"),
        pair(
            "settings.appearance.syntax.description",
            "Editor colors for keywords, strings, comments, numbers, functions and types.",
        ),
        pair("settings.appearance.syntax.follow", "Follow UI Theme"),
        pair(
            "settings.appearance.syntax.follow_detail",
            "Use the syntax palette bundled with the active UI theme",
        ),
        pair("settings.appearance.icon_theme", "Icon Theme"),
        pair(
            "settings.appearance.icon_theme.description",
            "Icon set for toolbars, status bar and settings; follow the UI theme or pick one.",
        ),
        pair("settings.appearance.icon_theme.follow", "Follow UI Theme"),
        pair("settings.appearance.icon_theme.dark", "Dark Icons"),
        pair("settings.appearance.icon_theme.light", "Light Icons"),
        pair("settings.appearance.language", "Language"),
        pair(
            "settings.appearance.language.description",
            "Switch the built-in UI language; plugins can add translations via I18N_BUNDLE_EP.",
        ),
        pair("settings.appearance.language.zh", "简体中文"),
        pair("settings.appearance.language.en", "English"),
        pair("settings.keymap.title", "Keymap"),
        pair("settings.keymap.actions", "Action"),
        pair("settings.keymap.shortcut", "Shortcut"),
        pair("settings.keymap.status", "Status"),
        pair("settings.keymap.conflict", "Conflict"),
        pair("settings.keymap.unbound", "Unbound"),
        pair(
            "settings.keymap.hint",
            "Select an action in the list to view or edit its shortcut.",
        ),
        pair("settings.keymap.add", "Add Keyboard Shortcut"),
        pair("settings.keymap.remove", "Remove Shortcut"),
        pair("settings.keymap.reset", "Reset"),
        pair("settings.keymap.confirm", "OK"),
        pair("settings.keymap.cancel", "Cancel"),
        pair(
            "settings.keymap.input_placeholder",
            "Press a shortcut or type one (e.g. Ctrl+Alt+K)",
        ),
        pair("settings.keymap.updated", "Shortcut updated"),
        pair("settings.keymap.cancelled", "Changes cancelled"),
        pair(
            "settings.keymap.conflict_remove",
            "Remove Conflicting Shortcuts",
        ),
        pair("settings.keymap.conflict_keep", "Keep"),
        pair("settings.keymap.default", "Default"),
        pair("settings.keymap.current", "Current"),
        pair("settings.keymap.none", "None"),
        pair(
            "settings.keymap.selected_missing",
            "The selected action is no longer registered.",
        ),
        pair(
            "settings.keymap.no_kernel",
            "Application kernel is unavailable; keymap cannot be loaded.",
        ),
        pair("settings.keymap.default_description", "Default keymap with original IntelliJ shortcuts for Windows and Linux"),
        pair("settings.keymap.reference_prefix", "IDEA Default Reference"),
        pair("settings.required_plugins.title_line_2", "You will be notified if required plugins are missing or need to be updated."),
        pair("settings.shared_config_message", "Shared configurations are stored in the .idea directory and can be shared via VCS."),
        pair("settings.language_region.help_url", "https://www.jetbrains.com/help/idea/region-settings.html"),
        pair("settings.language_region.hint_line_1", "Select a region to ensure licenses, JetBrains Marketplace and"),
        pair("settings.updates.toolbox_line", "Toolbox App: https://www.jetbrains.com/toolbox-app/"),
        pair("settings.updates.promo_line", "Discover other JetBrains products"),
        pair("settings.privacy.url_data_collection", "https://www.jetbrains.com/legal/docs/terms/product_data_collection/"),
        pair("settings.privacy.url_ai_policy", "https://www.jetbrains.com/help/ai/data-collection-and-use-policy.html"),
        pair("settings.privacy.url_privacy_policy", "https://www.jetbrains.com/company/privacy.html"),
        pair("settings.privacy.copy.1", "Help shape the future of JetBrains products. By sharing your data and usage statistics,"),
        pair("settings.privacy.copy.2", "Applies to all installed JetBrains products"),
        pair("settings.privacy.copy.3", "To measure and improve integration with JetBrains AI, we can "),
        pair("settings.privacy.copy.4", "This option enables or disables the detailed data collection by JetBrains AI in all"),
        pair("settings.privacy.copy.5", "on JetBrains servers. If you work on a project where you don't want to share"),
        pair("settings.privacy.copy.6", "Allow detailed data collection by JetBrains AI"),
        pair("settings.privacy.copy.7", "By subscribing, I understand JetBrains s.r.o. will process my email address for"),
        pair("settings.privacy.copy.8", "consent at any time in privacy settings in the JetBrains account."),
        pair("settings.editor_import.java_title", "Java"),
        pair("settings.editor_import.static_comment", "Example: 'java.util.Objects' or 'java.util.Objects.requireNonNull'. Prefix with '-' to exclude, e.g. '-java.util.Objects.requireNonNull'"),
        pair("settings.editor_folding.collapse_closures_label", "\"Closures\" (anonymous classes implementing a method prior to Java 8)"),
        pair("settings.editor_folding.java_group_title", "Java"),
        pair("settings.breadcrumbs.lang.0", "HTML"),
        pair("settings.breadcrumbs.lang.1", "Java"),
        pair("settings.breadcrumbs.lang.2", "JSON"),
        pair("settings.breadcrumbs.lang.3", "Markdown"),
        pair("settings.breadcrumbs.lang.4", "XHTML"),
        pair("settings.breadcrumbs.lang.5", "XML"),
        pair("settings.breadcrumbs.lang.6", "YAML"),
        pair("settings.presentation_assistant.keymap.alt_5", "Eclipse"),
        pair("settings.menus_toolbars.menu_git", "Git"),
        pair("settings.completion_inline.no_plugins", "You do not have any JetBrains inline code completion plugins enabled:"),
        pair("settings.completion_inline.ai_assistant", "JetBrains AI Assistant"),
        pair("keyide.accessibility.color-blindness.help", "Color vision calibration uses a color-blind-friendly palette. A restart is required."),
        pair("keyide.accessibility.sound.preview", "Previewed sound signal"),
        pair("keyide.settings.group.appearance", "Appearance & Behavior"),
        pair("keyide.settings.group.editor", "Editor"),
        pair("keyide.settings.group.build", "Build, Execution, Deployment"),
        pair("keyide.settings.group.language", "Languages & Frameworks"),
        pair("keyide.settings.group.ai", "AI"),
        pair("keyide.settings.group.tools", "Tools"),
        pair("keyide.settings.group.other", "Other"),
        pair("keyide.settings.group.proofread", "Proofreading"),
        pair("keyide.settings.group.external-resources", "External Resources"),
        pair("keyide.plugins.filter.all", "All"),
        pair("keyide.plugins.filter.enabled", "Enabled"),
        pair("keyide.plugins.filter.disabled", "Disabled"),
        pair("keyide.plugins.bundled", "Bundled"),
        pair("keyide.plugins.runtime", "Runtime"),
        pair("keyide.plugins.no_match", "No matching plugins"),
        pair("settings.completion_popup.command_title", "Command Completion"),
        pair("settings.completion_popup.command_enabled", "Enable command completion"),
        pair("settings.completion_popup.command_group", "Show command completion as a separate group"),
        pair("settings.completion_popup.command_read_only", "Enable command completion for read-only files"),
        pair("settings.completion_popup.command_help", "Command completion lets you run actions from the completion popup in supported contexts."),
        pair("settings.completion_popup.html_auto", "Show tag name suggestions while typing in HTML text"),
        pair("settings.completion_popup.excluded_classes", "Configure classes excluded from completion"),
    ]);
    vec![zh, en]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_keyide_locales_have_matching_keys_and_english_values() {
        let bundles = i18n_bundles();
        let zh = bundles
            .iter()
            .find(|bundle| bundle.locale == "zh-CN")
            .unwrap();
        let en = bundles
            .iter()
            .find(|bundle| bundle.locale == "en-US")
            .unwrap();
        let zh_keys: std::collections::BTreeSet<_> = zh.messages.keys().collect();
        let en_keys: std::collections::BTreeSet<_> = en.messages.keys().collect();
        assert_eq!(zh_keys, en_keys);
        assert!(
            en.messages
                .iter()
                .filter(|(key, _)| key.as_str() != "settings.appearance.language.zh")
                .all(|(_, value)| !value.chars().any(is_han))
        );
    }

    fn is_han(ch: char) -> bool {
        matches!(ch as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff)
    }

    #[test]
    fn community_english_bundle_uses_original_bundle_names_and_keys() {
        let i18n = keyide_platform::i18n::I18nService::new();
        for bundle in crate::i18n::community_bundles() {
            i18n.merge_bundle(bundle);
        }
        i18n.set_locale("en-US");
        assert_eq!(
            i18n.text_in_bundle(Some("messages.IdeBundle"), "accessibility.group.vision")
                .as_deref(),
            Some("Vision")
        );
        assert_eq!(
            i18n.text_in_bundle(Some("messages.UIBundle"), "color.blindness.checkbox.text")
                .as_deref(),
            Some("Adjust colors for red-green vision deficiency")
        );
        assert_eq!(
            i18n.text_in_bundle(Some("messages.IdeBundle"), "color.blindness.checkbox.text"),
            None
        );
    }

    #[test]
    fn idea_locale_xml_compatibility_preserves_other_components() {
        let root = std::env::temp_dir().join(format!(
            "keyide-idea-locale-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let options = root.join("options");
        std::fs::create_dir_all(&options).unwrap();
        std::fs::write(
            options.join("ide.general.xml"),
            "<application><component name=\"Other\"><option name=\"keep\" value=\"yes\" /></component></application>",
        )
        .unwrap();
        crate::i18n::save_idea_locale(&root, "en-US").unwrap();
        let xml = std::fs::read_to_string(options.join("ide.general.xml")).unwrap();
        assert!(xml.contains("<option name=\"keep\" value=\"yes\" />"));
        assert!(xml.contains("<option name=\"selectedLocale\" value=\"en\" />"));
        assert_eq!(
            crate::i18n::read_idea_locale(&root).as_deref(),
            Some("en-US")
        );
        crate::i18n::save_idea_locale(&root, "zh-CN").unwrap();
        assert_eq!(
            crate::i18n::read_idea_locale(&root).as_deref(),
            Some("zh-CN")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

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

        let bundles = i18n_bundles();
        assert_eq!(bundles.len(), 2);
        assert_eq!(bundles[0].locale, "zh-CN");
        assert_eq!(bundles[1].locale, "en-US");
        assert_eq!(
            bundles[0]
                .messages
                .get("settings.appearance.title")
                .map(String::as_str),
            Some("外观")
        );
        assert_eq!(
            bundles[1]
                .messages
                .get("settings.appearance.title")
                .map(String::as_str),
            Some("Appearance")
        );
    }
}
