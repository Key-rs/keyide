//! 内置插件：IDEA 参考产品的功能按 jar 出处分成四个来源单元（`platform` 是其承载单元）。
//!
//! 单元边界就是"图标出自哪个 jar"——`src/dock/panels.rs` 的注册注释里都记着这个出处，
//! 切片 10 把它升格成插件边界。编辑区是框架自己的中心表面，不在这里。
//! 第二产品 `minimal` 不装载此表，由 [`crate::product::MINIMAL`] 使用自己的独立插件表。

pub mod cmake;
pub mod git;
pub mod minimal;
pub mod platform;
pub mod terminal;
pub mod vcs_github;

use keyide_platform::plugin::Plugin;

/// 启动时装的全部内置插件。注册顺序不代表竖条格序——格序由每条贡献的 `order` 决定；
/// 依赖关系由平台插件装载器拓扑排序（`platform` 先于依赖它的四个产品单元）。
pub const BUILTIN_PLUGINS: &[&dyn Plugin] = &[
    &platform::PlatformPlugin,
    &vcs_github::VcsGithubPlugin,
    &terminal::TerminalPlugin,
    &cmake::CMakePlugin,
    &git::GitPlugin,
];

/// 注册内置插件的 UI 面板工厂（组合根调用；插件 UI 代码留在各自 crate）。
/// 只注册活动产品实际装载的插件工厂，minimal 等产品不会拿到未装载插件的面板实现。
pub fn register_panel_factories(cx: &mut gpui_kit::App, profile: &crate::product::ProductProfile) {
    let loaded = |id: &str| {
        profile
            .plugins
            .iter()
            .any(|plugin| plugin.descriptor().id.0 == id)
    };
    if loaded("vcs-github") {
        keyide_ui::api::panels::register_panel_factory(
            cx,
            "pull-requests",
            vcs_github::pull_requests_factory,
        );
    }
    if loaded("git") {
        keyide_ui::api::panels::register_panel_factory(cx, "commit", git::commit_factory);
        keyide_ui::api::panels::register_panel_factory(cx, "diff", git::diff_factory);
    }
    if loaded("cmake") {
        keyide_ui::api::panels::register_panel_factory(cx, "targets", cmake::targets_factory);
    }
    if profile.id == keyide_product_idea::ID {
        for key in ["database", "python-console", "rust"] {
            keyide_ui::api::panels::register_panel_factory(
                cx,
                key,
                keyide_product_idea::placeholders::panel_factory,
            );
        }
    }
}

/// 测试用：四个内置单元 + 核心编辑区贡献装入平台扩展点后投影出的工具窗口注册表。
#[cfg(test)]
pub fn full_registry() -> crate::plugin::Registry {
    use crate::plugin::{Registry, TOOL_WINDOW_EP, declare_extensions};
    use keyide_platform::Application;
    use keyide_platform::plugin::PluginId;
    use std::path::PathBuf;

    let app = Application::new(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/full-registry"),
    );
    declare_extensions(&app).expect("声明工具窗口扩展点");
    app.extensions()
        .declare(&keyide_platform::file_types::FILE_TYPE_EP)
        .expect("声明文件类型扩展点");
    app.extensions()
        .declare(&keyide_platform::external_system::EXTERNAL_SYSTEM_EP)
        .expect("声明外部系统扩展点");
    app.extensions()
        .declare(&keyide_platform::vcs::VCS_EP)
        .expect("声明 VCS 扩展点");
    app.extensions()
        .declare(&keyide_platform::debugger::DEBUG_ADAPTER_EP)
        .expect("声明调试适配器扩展点");
    app.extensions()
        .declare(&keyide_platform::test_runner::TEST_RUNNER_PROVIDER_EP)
        .expect("声明测试运行器提供者扩展点");
    crate::diff::declare_extensions(&app);
    keyide_platform::ui::settings::declare_extensions(&app).expect("声明设置 EP");
    let report = app.load_plugins(BUILTIN_PLUGINS);
    keyide_product_idea::placeholders::install(&app).expect("产品占位工具窗描述符应由产品包注册");
    assert!(
        report.failures.is_empty(),
        "内置插件不该有装载失败：{:?}",
        report.failures
    );
    let editor = crate::dock::panels::editor_contribution();
    let order = i32::try_from(editor.order).unwrap_or(i32::MAX);
    app.extensions()
        .register(&TOOL_WINDOW_EP, PluginId("core"), order, editor)
        .expect("核心编辑区贡献应当注册成功");
    let (registry, failures) = Registry::from_extensions(&app);
    assert!(failures.is_empty(), "内置插件不该有注册失败：{failures:?}");
    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_table_lists_the_five_jar_units() {
        // 单元边界就是"图标/功能出自哪个 jar"，不许合并也不许顺手加一个空单元。
        let ids: Vec<_> = BUILTIN_PLUGINS
            .iter()
            .map(|plugin| plugin.descriptor().id.0)
            .collect();
        assert_eq!(ids, keyide_product_idea::PLUGIN_IDS);
        assert_eq!(keyide_product_idea::PLUGIN_IDS.len(), 5);
    }

    #[test]
    fn every_panel_is_owned_by_the_unit_that_declares_it() {
        // 切片 10·3 删掉了"哪块名字归哪个单元"的逐项对拍，这里补上：宿主覆盖 `plugin`
        // 的机制在 `plugin::mod` 测过，这条钉的是四个单元 + 核心编辑区的映射本身。
        let registry = full_registry();
        let mut owned = registry
            .tool_windows()
            .iter()
            .map(|contribution| (contribution.name.0, contribution.plugin))
            .collect::<Vec<_>>();
        owned.sort_unstable();
        let mut expected = [
            ("build", "platform"),
            ("commit", "platform"),
            ("database", "idea.placeholders"),
            ("debug", "platform"),
            ("diff", "git"),
            ("editor", "core"),
            ("notifications", "platform"),
            ("problems", "platform"),
            ("project", "platform"),
            ("pull-requests", "vcs-github"),
            ("python-console", "idea.placeholders"),
            ("run", "platform"),
            ("rust", "idea.placeholders"),
            ("structure", "platform"),
            ("targets", "cmake"),
            ("terminal", "terminal"),
        ];
        expected.sort_unstable();
        assert_eq!(owned, expected, "面板名字的归属单元变了");
    }

    fn probe_facts(name: &'static str) -> keyide_ui::api::panels::PanelFacts {
        keyide_ui::api::panels::PanelFacts {
            name: keyide_ui::api::panels::PanelName(name),
            title: "探测",
            hint: "探测",
            closable: true,
        }
    }

    #[gpui_kit::test]
    fn plugin_panel_factories_follow_the_active_product_plugin_table(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            register_panel_factories(cx, &crate::product::MINIMAL);
            for key in ["pull-requests", "commit", "diff", "targets"] {
                assert!(
                    keyide_ui::api::panels::plugin_panel_factory(cx, key, probe_facts(key))
                        .is_none(),
                    "minimal 不应注册未装载插件的面板工厂 {key}"
                );
            }
            register_panel_factories(cx, &crate::product::IDEA);
            for key in ["pull-requests", "commit", "diff", "targets"] {
                assert!(
                    keyide_ui::api::panels::plugin_panel_factory(cx, key, probe_facts(key))
                        .is_some(),
                    "IDEA 应注册插件面板工厂 {key}"
                );
            }
        });
    }
}
