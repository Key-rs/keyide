//! 产品边界（P5.5）：产品描述符（id/显示名/Home 标题/logo/内置插件表）与标题栏品牌注入。
//!
//! 默认产品是 CLion 参考产品，logo 字节、Home 标题与插件表保持原样；第二产品 `minimal`
//! 只带自己的独立插件单元（真实项目树 + 通知面板），不装载 CLion/CMake 专属单元。
//! 启动时由 `app::bootstrap` 按活动产品选择插件表，并把描述符放进 GPUI `Global` 供标题栏读取。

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

/// 最小产品自绘 logo：非 JetBrains 资产，蓝色圆角方块 + 白色折线（`product.rs` 内联 SVG）。
pub const MINIMAL_LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="1" y="1" width="14" height="14" rx="3" fill="#2F6FED"/><path d="M4.5 11.5V4.5l7 7v-7" fill="none" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// 最小产品独立插件表：不加载 platform/cmake/git/terminal/vcs-github 等 CLion 专属单元。
pub const MINIMAL_PLUGINS: &[&dyn Plugin] = &[&MinimalPlugin];

/// 默认 CLion 参考产品：logo、Home 标题与内置插件表与 P1–P4 完全一致。
pub const CLION: ProductProfile = ProductProfile {
    id: "clion",
    display_name: "CLion",
    home_title: "IntelliJ IDEA Home",
    logo: include_bytes!("assets/icons/clion_16.svg"),
    plugins: plugins::BUILTIN_PLUGINS,
};

/// 第二产品：最小 IDE（真实文件树 + 多标签编辑器 + 核心命令面板/设置/通知/工具窗口）。
pub const MINIMAL: ProductProfile = ProductProfile {
    id: "minimal",
    display_name: "Keyide Minimal",
    home_title: "Keyide Minimal Home",
    logo: MINIMAL_LOGO,
    plugins: MINIMAL_PLUGINS,
};

/// 按 id 查产品描述符（测试与显式装配用）。
pub fn by_id(id: &str) -> Option<&'static ProductProfile> {
    match id.trim().to_ascii_lowercase().as_str() {
        "clion" => Some(&CLION),
        "minimal" => Some(&MINIMAL),
        _ => None,
    }
}

impl ProductProfile {
    /// 产品工作台配置（UIF-3）：CLion/minimal 复用同一 `Workbench` 框架，只提供自己的
    /// 品牌/标题/logo 与面板工厂 key 子集。
    pub fn workbench_config(&self) -> keyide_ui::workbench::WorkbenchConfig {
        let mut config =
            keyide_ui::workbench::WorkbenchConfig::new(self.id, self.display_name, self.home_title)
                .with_logo(keyide_platform::ui::theme::IconSource::bytes(
                    self.logo.to_vec(),
                ));
        let all_keys = crate::dock::panels::default_factory_table().keys();
        if self.id == MINIMAL.id {
            for key in ["editor", "project", "notifications"] {
                config = config.with_panel_factory_key(key);
            }
        } else {
            for key in all_keys {
                config = config.with_panel_factory_key(key);
            }
        }
        config
    }

    /// 产品欢迎屏 provider（UIF-6）：CLion/minimal 各自贡献品牌标题、动作与 onboarding 步骤，
    /// 由 `keyide.welcomeScreen` EP 进入通用 `WelcomeScreenManager`。
    pub fn welcome_provider(
        &self,
    ) -> keyide_platform::ui::welcome::WelcomeScreenProviderDescriptor {
        use keyide_platform::ui::welcome::{
            OnboardingStepDescriptor, WelcomeActionDescriptor, WelcomeScreenProviderDescriptor,
        };
        let steps = if self.id == MINIMAL.id {
            vec![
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
            ]
        } else {
            vec![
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
            ]
        };
        WelcomeScreenProviderDescriptor::new(format!("{}.welcome", self.id), self.home_title)
            .with_priority(if self.id == MINIMAL.id { 50 } else { 100 })
            .with_factory_key(format!("{}.welcome", self.id))
            .with_recent_projects_limit(if self.id == MINIMAL.id { 5 } else { 10 })
            .with_actions([
                WelcomeActionDescriptor::new("open", "打开")
                    .with_command("OpenFolder")
                    .primary()
                    .with_weight(1),
                WelcomeActionDescriptor::new("new", "新建")
                    .with_command("NewProject")
                    .with_weight(2),
            ])
            .with_onboarding_steps(steps)
    }

    /// 产品通知分组数据（UIF-6）：经 `keyide.notificationGroup` EP 贡献到通知服务。
    pub fn notification_groups(
        &self,
    ) -> Vec<keyide_platform::ui::notifications::NotificationGroupDescriptor> {
        use keyide_platform::ui::notifications::{
            NotificationDisplayType, NotificationGroupDescriptor,
        };
        vec![
            NotificationGroupDescriptor::new(
                format!("{}.product", self.id),
                format!("{} 产品", self.display_name),
            )
            .with_display_type(NotificationDisplayType::Balloon)
            .with_weight(200),
        ]
    }
}

/// 当前启动产品：环境变量 `KEYIDE_PRODUCT=minimal` 选第二产品，否则默认 CLion。
pub fn active() -> &'static ProductProfile {
    std::env::var("KEYIDE_PRODUCT")
        .ok()
        .and_then(|value| by_id(&value))
        .unwrap_or(&CLION)
}

/// 已安装产品的 GPUI `Global`。标题栏品牌只从这里读，不在控件里硬编码产品名/logo。
pub struct ProductState {
    pub profile: &'static ProductProfile,
}

impl Global for ProductState {}

pub fn install(cx: &mut App, profile: &'static ProductProfile) {
    cx.set_global(ProductState { profile });
}

/// 当前窗口所属产品；未装配时退回默认 CLion 描述符，保证测试/孤立渲染不崩。
pub fn current(cx: &App) -> &'static ProductProfile {
    cx.try_global::<ProductState>()
        .map(|state| state.profile)
        .unwrap_or(&CLION)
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
        let clion = CLION.workbench_config();
        assert!(clion.validate().is_ok());
        assert_eq!(clion.product_id, "clion");
        assert!(clion.panel_factory_keys.contains(&"terminal".to_string()));
        assert!(clion.panel_factory_keys.contains(&"editor".to_string()));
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
        let clion_workbench =
            keyide_ui::workbench::Workbench::new(clion.clone()).expect("CLion 工作台");
        let minimal_workbench =
            keyide_ui::workbench::Workbench::new(minimal.clone()).expect("minimal 工作台");
        assert_eq!(clion_workbench.config().product_id, "clion");
        assert_eq!(minimal_workbench.config().product_id, "minimal");
        let _ = clion_workbench.open_frame("CLion", None);
        let _ = minimal_workbench.open_frame("Minimal", None);
    }

    #[test]
    fn product_welcome_provider_and_notification_groups_are_product_specific_and_valid() {
        let clion_welcome = CLION.welcome_provider();
        let minimal_welcome = MINIMAL.welcome_provider();
        assert!(clion_welcome.validate().is_ok());
        assert!(minimal_welcome.validate().is_ok());
        assert_eq!(clion_welcome.id, "clion.welcome");
        assert_eq!(minimal_welcome.id, "minimal.welcome");
        assert_ne!(clion_welcome.display_name, minimal_welcome.display_name);
        assert!(clion_welcome.priority > minimal_welcome.priority);
        assert_eq!(clion_welcome.actions.len(), 2);
        assert!(clion_welcome.actions.iter().any(|action| action.primary));
        assert_eq!(clion_welcome.onboarding_steps.len(), 3);
        assert_eq!(minimal_welcome.onboarding_steps.len(), 3);
        assert!(
            clion_welcome
                .onboarding_steps
                .iter()
                .all(|step| step.command.is_some())
        );

        // 通用 WelcomeScreenManager 消费产品 provider 描述符。
        let mut manager = keyide_ui::welcome::WelcomeScreenManager::new();
        assert!(
            manager
                .register_descriptor(clion_welcome.clone())
                .expect("注册产品欢迎屏")
        );
        let context =
            keyide_ui::welcome::WelcomeContext::new(CLION.id, CLION.display_name, CLION.home_title)
                .with_recent_projects(["demo"]);
        let screen = manager.open(&context).expect("打开产品欢迎屏");
        assert!(screen.is_open());
        assert!(screen.is_non_modal());
        assert_eq!(screen.title, CLION.home_title);
        assert_eq!(screen.total_steps(), 3);
        assert_eq!(screen.factory_key.as_deref(), Some("clion.welcome"));

        for group in CLION
            .notification_groups()
            .into_iter()
            .chain(MINIMAL.notification_groups())
        {
            assert!(group.validate().is_ok(), "{group:?}");
            assert!(group.display_name.contains("产品"));
        }
    }

    #[test]
    fn default_product_is_the_clion_reference_and_keeps_its_brand_assets_unchanged() {
        assert_eq!(CLION.id, "clion");
        assert_eq!(CLION.display_name, "CLion");
        assert_eq!(CLION.home_title, "IntelliJ IDEA Home");
        assert_eq!(CLION.logo, include_bytes!("assets/icons/clion_16.svg"));
        assert_eq!(
            plugin_ids(&CLION),
            plugin_ids(&ProductProfile {
                plugins: crate::plugins::BUILTIN_PLUGINS,
                ..CLION
            })
        );
        assert_eq!(
            plugin_ids(&CLION),
            ["platform", "vcs-github", "terminal", "cmake", "git"]
        );
        assert_eq!(by_id("clion").map(|profile| profile.id), Some("clion"));
        assert_eq!(by_id("unknown").map(|profile| profile.id), None);
    }

    #[test]
    fn minimal_product_has_its_own_inline_logo_and_independent_plugin_table() {
        assert_eq!(MINIMAL.id, "minimal");
        assert_ne!(MINIMAL.display_name, CLION.display_name);
        assert_ne!(MINIMAL.home_title, CLION.home_title);
        assert_ne!(MINIMAL.logo, CLION.logo);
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
    fn product_state_global_defaults_to_clion_and_reads_installed_profile(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(current(cx).id, "clion");
            install(cx, &MINIMAL);
            assert_eq!(current(cx).id, "minimal");
            assert_eq!(current(cx).home_title, "Keyide Minimal Home");
            install(cx, &CLION);
            assert_eq!(current(cx).id, "clion");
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
        // 默认参考产品仍是完整 13 块面板（含 CLion/CMake 专属单元与核心编辑区）。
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
            // 命令面板与设置入口仍由产品核心共享提供，不依赖 CLion 单元。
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
            // minimal 组合不加载 CLion/CMake/Git/platform 静态插件，因此不出现 GDB/CMake/VCS/命令测试
            // 等 CLion 专属能力；核心语言包、设置页、编辑器、文件树与通知仍由共享核心提供。
            let application = crate::kernel::application(cx).expect("Application");
            assert!(
                keyide_platform::debugger::adapters(application).is_empty(),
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
