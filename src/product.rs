//! 产品边界（P5.5）：产品描述符（id/显示名/Home 标题/logo/内置插件表）与标题栏品牌注入。
//!
//! 默认产品是 IDEA 参考产品，logo 字节、Home 标题与插件表保持原样；第二产品 `minimal`
//! 只带自己的独立插件单元（真实项目树 + 通知面板），不装载 IDEA/CMake 专属单元。
//! 启动时由 `app::bootstrap` 按活动产品选择插件表，并把描述符放进 GPUI `Global` 供标题栏读取。

use std::rc::Rc;

use gpui_kit::{App, Global};
use keyide_platform::plugin::Plugin;

use crate::plugins;
use crate::plugins::minimal::MinimalPlugin;

/// 一个可启动产品的描述符。`logo` 是标题栏左上角 16×16 SVG 字节；`plugins` 是随产品
/// 装载的插件集合（核心编辑区、命令面板、设置页、动作/键位与通知是产品核心共享能力）。
pub struct ProductProfile {
    pub id: &'static str,
    pub display_name: &'static str,
    pub home_title: &'static str,
    pub logo: &'static [u8],
    pub plugins: &'static [&'static dyn Plugin],
}

/// 最小产品独立插件表：不加载 platform/cmake/git/terminal/vcs-github 等 IDEA 专属单元。
pub const MINIMAL_PLUGINS: &[&dyn Plugin] = &[&MinimalPlugin];

/// 默认 IDEA 参考产品：logo、Home 标题与内置插件表与 P1–P4 完全一致。
pub const IDEA: ProductProfile = ProductProfile {
    id: keyide_product_idea::ID,
    display_name: keyide_product_idea::DISPLAY_NAME,
    home_title: keyide_product_idea::HOME_TITLE,
    logo: keyide_product_idea::LOGO_SVG,
    plugins: plugins::BUILTIN_PLUGINS,
};

/// 第二产品：最小 IDE（真实文件树 + 多标签编辑器 + 核心命令面板/设置/通知/工具窗口）。
pub const MINIMAL: ProductProfile = ProductProfile {
    id: keyide_product_minimal::ID,
    display_name: keyide_product_minimal::DISPLAY_NAME,
    home_title: keyide_product_minimal::HOME_TITLE,
    logo: keyide_product_minimal::LOGO_SVG,
    plugins: MINIMAL_PLUGINS,
};

/// 按 id 查产品描述符（测试与显式装配用）。
pub fn by_id(id: &str) -> Option<&'static ProductProfile> {
    match id.trim().to_ascii_lowercase().as_str() {
        "idea" => Some(&IDEA),
        "minimal" => Some(&MINIMAL),
        _ => None,
    }
}

impl ProductProfile {
    /// 产品工作台配置（UIF-3/UIF-7）：委托产品包构造 `WorkbenchConfig`（品牌/标题/logo/
    /// 面板工厂 key），IDEA 与 minimal 复用同一 `Workbench` 框架。
    pub fn workbench_config(&self) -> keyide_ui::api::workbench::WorkbenchConfig {
        if self.id == MINIMAL.id {
            keyide_product_minimal::workbench_config()
        } else {
            keyide_product_idea::workbench_config()
        }
    }

    /// 产品欢迎屏 provider（UIF-6/UIF-7）：由产品包提供数据，经 `keyide.welcomeScreen` EP
    /// 进入通用 `WelcomeScreenManager`。
    pub fn welcome_provider(
        &self,
    ) -> keyide_platform::ui::welcome::WelcomeScreenProviderDescriptor {
        if self.id == MINIMAL.id {
            keyide_product_minimal::welcome_provider()
        } else {
            keyide_product_idea::welcome_provider()
        }
    }

    /// 产品通知分组数据（UIF-6/UIF-7）：由产品包提供，经 `keyide.notificationGroup` EP 贡献。
    pub fn notification_groups(
        &self,
    ) -> Vec<keyide_platform::ui::notifications::NotificationGroupDescriptor> {
        if self.id == MINIMAL.id {
            keyide_product_minimal::notification_groups()
        } else {
            keyide_product_idea::notification_groups()
        }
    }

    /// 产品动作目录提供者（F-4）：IDEA 完整目录 / minimal 最小目录。
    pub fn action_catalog_provider(
        &self,
    ) -> std::rc::Rc<dyn keyide_ui::api::actions::kernel::ActionCatalogProvider> {
        if self.id == MINIMAL.id {
            keyide_product_minimal::action_catalog::provider()
        } else {
            keyide_product_idea::action_catalog::provider()
        }
    }

    /// 产品设置目录提供者（F-5）：IDEA 完整分类树 / minimal 最小分类树。
    pub fn settings_catalog_provider(
        &self,
    ) -> Rc<dyn keyide_ui::api::settings::ui::SettingsCatalogProvider> {
        if self.id == MINIMAL.id {
            keyide_product_minimal::settings_catalog::provider()
        } else {
            keyide_product_idea::settings_pages::catalog_provider()
        }
    }

    /// 产品设置页提供者（F-5）：IDEA 完整产品页 / minimal 通用空实现。
    pub fn settings_pages_provider(
        &self,
    ) -> Rc<dyn keyide_ui::api::settings::ui::SettingsPagesProvider> {
        if self.id == MINIMAL.id {
            Rc::new(keyide_ui::api::settings::ui::EmptySettingsPagesProvider)
        } else {
            keyide_product_idea::settings_pages::provider()
        }
    }

    /// 核心扩展点声明式数据（F-10：由组合根交给 `keyide_ui::api::setup`）。
    pub(crate) fn extension_data(&self) -> keyide_ui::api::setup::ProductExtensionData {
        keyide_ui::api::setup::ProductExtensionData {
            action_catalog: self.action_catalog_provider(),
            theme_metadata: keyide_product_idea::theme::ui_theme_metadata(),
            notification_groups: self.notification_groups(),
            welcome_provider: self.welcome_provider(),
        }
    }
}

/// 当前启动产品：环境变量 `KEYIDE_PRODUCT=minimal` 选第二产品，否则默认 IDEA。
pub fn active() -> &'static ProductProfile {
    std::env::var("KEYIDE_PRODUCT")
        .ok()
        .and_then(|value| by_id(&value))
        .unwrap_or(&IDEA)
}

/// 已安装产品的 GPUI `Global`。标题栏品牌只从这里读，不在控件里硬编码产品名/logo。
pub struct ProductState {
    #[allow(dead_code)]
    pub profile: &'static ProductProfile,
}

impl Global for ProductState {}

pub fn install(cx: &mut App, profile: &'static ProductProfile) {
    cx.set_global(ProductState { profile });
    keyide_ui::api::host::install_product_brand(
        cx,
        keyide_ui::api::host::ProductBrand::new(
            profile.id,
            profile.display_name,
            profile.home_title,
        )
        .with_logo(profile.logo),
    );
    keyide_ui::api::actions::kernel::install_action_catalog_provider(
        cx,
        profile.action_catalog_provider(),
    );
    keyide_ui::api::settings::ui::install_settings_pages_provider(
        cx,
        profile.settings_pages_provider(),
    );
    keyide_ui::api::settings::ui::install_settings_catalog_provider(
        cx,
        profile.settings_catalog_provider(),
    );
    if profile.id == MINIMAL.id {
        keyide_ui::api::design::install_title_bar_content(
            cx,
            keyide_product_minimal::chrome::title_bar_content(),
        );
        keyide_ui::api::design::install_status_bar_content(
            cx,
            keyide_product_minimal::chrome::status_bar_content(),
        );
        keyide_ui::api::design::install_title_bar_gradient_provider(
            cx,
            std::rc::Rc::new(keyide_ui::api::design::SolidTitleBarGradientProvider),
        );
    } else {
        keyide_ui::api::design::install_title_bar_content(
            cx,
            keyide_product_idea::chrome::title_bar_content(),
        );
        keyide_ui::api::design::install_status_bar_content(
            cx,
            keyide_product_idea::chrome::status_bar_content(),
        );
        keyide_ui::api::design::install_title_bar_gradient_provider(
            cx,
            keyide_product_idea::chrome::title_bar_gradient_provider(),
        );
    }
    keyide_ui::api::setup::install_workbench_config(cx, profile.workbench_config());
    keyide_ui::api::design::install_file_icon_provider(
        cx,
        std::sync::Arc::new(keyide_product_idea::tree_panel::file_icon_for_path),
    );
    keyide_ui::api::design::install_file_icon_color_provider(
        cx,
        std::sync::Arc::new(|_cx, path| keyide_product_idea::tree_panel::file_color_for_path(path)),
    );
    keyide_ui::api::runtime::workspace::install_runtime_options_provider(
        cx,
        Rc::new(keyide_product_idea::runtime_options::workspace_runtime_options),
    );
    keyide_ui::api::host::install_product_hooks(
        cx,
        keyide_ui::api::host::ProductHooks {
            install_panel_services: Rc::new(|cx, session| {
                keyide_product_idea::tree_panel::install(
                    cx,
                    session.tree().clone(),
                    Some(session.editor().clone()),
                );
            }),
            install_settings_entry_menu: Rc::new(keyide_product_idea::settings_entry_menu::install),
            register_panel_factories: Rc::new(move |cx| {
                crate::plugins::register_panel_factories(cx, profile);
            }),
            local_history_open: Rc::new(|file, window, cx| {
                let scope = file
                    .map(keyide_product_idea::local_history::LocalHistoryScope::File)
                    .unwrap_or(keyide_product_idea::local_history::LocalHistoryScope::Project);
                keyide_product_idea::local_history::open(scope, window, cx);
            }),
            health_check: Rc::new(keyide_product_idea::theme::health_check),
        },
    );
}

/// 当前窗口所属产品；未装配时退回默认 IDEA 描述符，保证测试/孤立渲染不崩。
#[allow(dead_code)]
pub fn current(cx: &App) -> &'static ProductProfile {
    cx.try_global::<ProductState>()
        .map(|state| state.profile)
        .unwrap_or(&IDEA)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::PanelName;
    use gpui_kit::component::dock::DockPlacement;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
        ReadGlobal as _, Render, Styled as _, TestAppContext, Window, div, px, size,
    };
    use std::path::PathBuf;

    fn plugin_ids(profile: &ProductProfile) -> Vec<&'static str> {
        profile
            .plugins
            .iter()
            .map(|plugin| plugin.descriptor().id.0)
            .collect()
    }

    #[test]
    fn product_workbench_configs_are_valid_and_minimal_uses_subset_of_factories() {
        let idea = IDEA.workbench_config();
        assert!(idea.validate().is_ok());
        assert_eq!(idea.product_id, "idea");
        assert!(idea.panel_factory_keys.contains(&"terminal".to_string()));
        assert!(idea.panel_factory_keys.contains(&"editor".to_string()));
        let minimal = MINIMAL.workbench_config();
        assert!(minimal.validate().is_ok());
        assert_eq!(minimal.product_id, "minimal");
        assert_eq!(
            minimal.panel_factory_keys,
            vec![
                "editor".to_string(),
                "project".to_string(),
                "notifications".to_string()
            ]
        );
        assert!(!minimal.panel_factory_keys.contains(&"terminal".to_string()));
        let idea_workbench =
            keyide_ui::api::workbench::Workbench::new(idea.clone()).expect("IDEA 工作台");
        let minimal_workbench =
            keyide_ui::api::workbench::Workbench::new(minimal.clone()).expect("minimal 工作台");
        assert_eq!(idea_workbench.config().product_id, "idea");
        assert_eq!(minimal_workbench.config().product_id, "minimal");
        let _ = idea_workbench.open_frame("IDEA", None);
        let _ = minimal_workbench.open_frame("Minimal", None);
    }

    #[test]
    fn product_welcome_provider_and_notification_groups_are_product_specific_and_valid() {
        let idea_welcome = IDEA.welcome_provider();
        let minimal_welcome = MINIMAL.welcome_provider();
        assert!(idea_welcome.validate().is_ok());
        assert!(minimal_welcome.validate().is_ok());
        assert_eq!(idea_welcome.id, "idea.welcome");
        assert_eq!(minimal_welcome.id, "minimal.welcome");
        assert_ne!(idea_welcome.display_name, minimal_welcome.display_name);
        assert!(idea_welcome.priority > minimal_welcome.priority);
        assert_eq!(idea_welcome.actions.len(), 2);
        assert!(idea_welcome.actions.iter().any(|action| action.primary));
        assert_eq!(idea_welcome.onboarding_steps.len(), 3);
        assert_eq!(minimal_welcome.onboarding_steps.len(), 3);
        assert!(
            idea_welcome
                .onboarding_steps
                .iter()
                .all(|step| step.command.is_some())
        );

        // 通用 WelcomeScreenManager 消费产品 provider 描述符。
        let mut manager = keyide_ui::api::welcome::WelcomeScreenManager::new();
        assert!(
            manager
                .register_descriptor(idea_welcome.clone())
                .expect("注册产品欢迎屏")
        );
        let context = keyide_ui::api::welcome::WelcomeContext::new(
            IDEA.id,
            IDEA.display_name,
            IDEA.home_title,
        )
        .with_recent_projects(["demo"]);
        let screen = manager.open(&context).expect("打开产品欢迎屏");
        assert!(screen.is_open());
        assert!(screen.is_non_modal());
        assert_eq!(screen.title, IDEA.home_title);
        assert_eq!(screen.total_steps(), 3);
        assert_eq!(screen.factory_key.as_deref(), Some("idea.welcome"));

        for group in IDEA
            .notification_groups()
            .into_iter()
            .chain(MINIMAL.notification_groups())
        {
            assert!(group.validate().is_ok(), "{group:?}");
            assert!(group.display_name.contains("产品"));
        }
    }

    #[test]
    fn default_product_is_the_idea_reference_and_keeps_its_brand_assets_unchanged() {
        assert_eq!(IDEA.id, "idea");
        assert_eq!(IDEA.display_name, "IDEA");
        assert_eq!(IDEA.home_title, "IntelliJ IDEA Home");
        assert_eq!(IDEA.logo, keyide_product_idea::LOGO_SVG);
        let mut idea_keys = IDEA.workbench_config().panel_factory_keys;
        idea_keys.sort();
        let mut expected = keyide_ui::api::panels::general_factory_table().keys();
        expected.extend(
            keyide_product_idea::PRODUCT_PANEL_KEYS
                .iter()
                .map(|key| (*key).to_string()),
        );
        expected.sort_unstable();
        assert_eq!(idea_keys, expected);
        assert_eq!(
            plugin_ids(&IDEA),
            plugin_ids(&ProductProfile {
                plugins: crate::plugins::BUILTIN_PLUGINS,
                ..IDEA
            })
        );
        assert_eq!(
            plugin_ids(&IDEA),
            ["platform", "vcs-github", "terminal", "cmake", "git"]
        );
        assert_eq!(by_id("idea").map(|profile| profile.id), Some("idea"));
        assert_eq!(by_id("unknown").map(|profile| profile.id), None);
    }

    #[test]
    fn minimal_product_has_its_own_inline_logo_and_independent_plugin_table() {
        assert_eq!(MINIMAL.id, "minimal");
        assert_ne!(MINIMAL.display_name, IDEA.display_name);
        assert_ne!(MINIMAL.home_title, IDEA.home_title);
        assert_ne!(MINIMAL.logo, IDEA.logo);
        let logo = std::str::from_utf8(MINIMAL.logo).expect("内联 logo 是 UTF-8 SVG");
        assert!(logo.starts_with("<svg"));
        assert!(logo.contains("</svg>"));
        assert!(logo.contains("#2F6FED"), "自绘 logo 带自有主色");
        assert_eq!(plugin_ids(&MINIMAL), ["minimal"]);
        for excluded in ["vcs-github", "terminal", "cmake", "git", "platform"] {
            assert!(
                !plugin_ids(&MINIMAL).contains(&excluded),
                "最小产品不该加载 {excluded}"
            );
        }
        assert_eq!(by_id("minimal").map(|profile| profile.id), Some("minimal"));
        assert_eq!(
            by_id(" MINIMAL ").map(|profile| profile.id),
            Some("minimal")
        );
    }

    #[gpui_kit::test]
    fn product_state_global_defaults_to_idea_and_reads_installed_profile(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(current(cx).id, "idea");
            install(cx, &MINIMAL);
            assert_eq!(current(cx).id, "minimal");
            assert_eq!(current(cx).home_title, "Keyide Minimal Home");
            install(cx, &IDEA);
            assert_eq!(current(cx).id, "idea");
        });
    }

    #[gpui_kit::test]
    fn product_install_mirrors_chrome_content_and_minimal_stays_independent(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| crate::product::install(cx, &IDEA));
        cx.read(|cx| {
            let title = keyide_ui::api::design::current_title_bar_content(cx);
            assert_eq!(title.new_chat_title, "新建会话");
            assert_eq!(title.default_project_name, "keyide");
            assert_eq!(title.icons.run_configuration, "rust@20x20");
            let status = keyide_ui::api::design::current_status_bar_content(cx);
            assert_eq!(status.default_project_name, "keyide");
            assert_eq!(status.product_items.len(), 1);
            assert_eq!(status.product_items[0].text, "Cargo Check");
        });
        cx.update(|cx| crate::product::install(cx, &MINIMAL));
        cx.read(|cx| {
            let title = keyide_ui::api::design::current_title_bar_content(cx);
            assert_eq!(title.default_project_name, "Minimal");
            assert_ne!(title.icons.run_configuration, "rust@20x20");
            let status = keyide_ui::api::design::current_status_bar_content(cx);
            assert_eq!(status.default_project_name, "Minimal");
            assert!(status.product_items.is_empty());
        });
    }

    struct TreeHost(Entity<crate::dock::tree::ProjectTreePanel>);

    impl Render for TreeHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }

    fn temp_base(tag: &str) -> PathBuf {
        let base =
            std::env::temp_dir().join(format!("keyide-product-{}-{tag}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        std::fs::create_dir_all(&base).expect("建临时目录");
        base
    }

    #[gpui_kit::test]
    fn minimal_product_assembles_only_minimal_panels_and_keeps_the_default_registry(
        cx: &mut TestAppContext,
    ) {
        // 默认参考产品仍是完整 13 块面板（含 IDEA/CMake 专属单元与核心编辑区）。
        let default_names = crate::plugins::full_registry()
            .tool_windows()
            .iter()
            .map(|contribution| contribution.name.0)
            .collect::<Vec<_>>();
        assert_eq!(default_names.len(), 16);
        assert!(default_names.contains(&"targets"));
        assert!(default_names.contains(&"terminal"));
        assert!(default_names.contains(&"diff"));

        let base = temp_base("minimal");
        let root = base.join("minimal-demo");
        let config = base.join("config");
        std::fs::create_dir_all(&root).expect("建工程目录");
        std::fs::write(root.join("README.md"), "# minimal demo\n").expect("写 README");

        cx.update(|cx| {
            crate::app::init_with_folder_in_product(cx, &root, config.clone(), &MINIMAL, &[])
                .expect("以 minimal 产品装配");
        });
        cx.run_until_parked();

        cx.update(|cx| {
            assert_eq!(current(cx).id, "minimal");
            let registry = crate::plugin::Registry::global(cx);
            let mut names = registry
                .tool_windows()
                .iter()
                .map(|contribution| contribution.name.0)
                .collect::<Vec<_>>();
            names.sort_unstable();
            assert_eq!(names, ["editor", "notifications", "project"]);
            let mut owners = registry
                .tool_windows()
                .iter()
                .map(|contribution| (contribution.name.0, contribution.plugin))
                .collect::<Vec<_>>();
            owners.sort_unstable();
            assert_eq!(
                owners,
                [
                    ("editor", "core"),
                    ("notifications", "minimal"),
                    ("project", "minimal")
                ]
            );
            assert_eq!(
                registry.anchor_of(PanelName("project")),
                Some(DockPlacement::Left)
            );
            assert_eq!(
                registry.anchor_of(PanelName("notifications")),
                Some(DockPlacement::Right)
            );
            // 命令面板与设置入口仍由产品核心共享提供，不依赖 IDEA 单元。
            let show_settings = crate::action::present(
                crate::action::ActionId::new("ShowSettings"),
                crate::action::Place::ActionSearch,
                cx,
            );
            assert!(show_settings.visible);
            assert!(show_settings.enabled);
            assert!(
                !crate::action::tree::tree(crate::action::Place::ActionSearch, cx).is_empty(),
                "命令面板应有共享动作候选"
            );
            // minimal 组合不加载 IDEA/CMake/Git/platform 静态插件，因此不出现 GDB/CMake/VCS/命令测试
            // 等 IDEA 专属能力；核心语言包、设置页、编辑器、文件树与通知仍由共享核心提供。
            let application = keyide_ui::api::host::current_application(cx).expect("Application");
            assert!(
                keyide_platform::debugger::adapters(&application).is_empty(),
                "minimal 不应贡献平台默认 GDB 适配器"
            );
            assert!(
                application
                    .extensions()
                    .items(&keyide_platform::test_runner::TEST_RUNNER_PROVIDER_EP)
                    .is_empty(),
                "minimal 不应贡献命令测试 runner 提供者"
            );
            assert!(
                application
                    .extensions()
                    .items(&keyide_platform::vcs::VCS_EP)
                    .is_empty(),
                "minimal 不应贡献 Git VCS 提供者"
            );
            assert!(
                application
                    .extensions()
                    .items(&keyide_platform::external_system::EXTERNAL_SYSTEM_EP)
                    .is_empty(),
                "minimal 不应贡献 CMake 外部系统"
            );
            assert!(
                crate::language::descriptor_for_path(cx, std::path::Path::new("src/main.rs"))
                    .is_some(),
                "核心语言包随共享核心可用"
            );
        });

        // 真实文件夹可打开并进入多标签编辑器：真实项目树双击 README 打开标签，再编辑。
        let facts = crate::plugin::PanelFacts {
            name: PanelName("project"),
            title: "项目",
            hint: "",
            closable: false,
        };
        let window = cx.open_window(size(px(360.), px(480.)), |_, cx| {
            TreeHost(cx.new(|cx| crate::dock::tree::ProjectTreePanel::new(facts, cx)))
        });
        let window: AnyWindowHandle = window.into();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.double_click(("tree-row", 1usize), cx);
        })
        .expect("双击 README");
        cx.read(|cx| {
            let session = crate::workspace_session::editor(cx).expect("编辑器会话");
            let session = session.read(cx);
            assert_eq!(session.tabs().len(), 1);
            assert_eq!(session.tabs()[0].name(), "README.md");
            assert_eq!(session.tabs()[0].document().text(), "# minimal demo\n");
        });
        let editor = cx.read(|cx| {
            crate::workspace_session::editor(cx)
                .expect("会话")
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .clone()
        });
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |state, cx| {
                state.insert("edited\n", window, cx);
            });
        })
        .expect("编辑 README");
        cx.read(|cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let session = session.read(cx);
            assert!(session.tabs()[0].is_dirty());
            assert_eq!(
                session.tabs()[0].document().text(),
                "edited\n# minimal demo\n"
            );
        });

        let _ = &root;
        std::fs::remove_dir_all(&base).ok();
    }
}
