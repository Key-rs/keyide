//! 组合根启动装配（F-10）：声明平台/UI 扩展点、注册产品声明式贡献并完成宿主终装。
//!
//! 产品数据通过 [`ProductExtensionData`] 与 [`crate::host::ProductHooks`] 注入，本模块不含产品名/生态词。

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, Global, ReadGlobal as _};
use keyide_platform::Application;
use keyide_platform::plugin::PluginId;
use keyide_platform::ui::notifications::NotificationGroupDescriptor;
use keyide_platform::ui::theme::ThemeTokenMetadata;
use keyide_platform::ui::welcome::WelcomeScreenProviderDescriptor;

use crate::actions::kernel::ActionCatalogProvider;
use crate::panels::PanelHostCallbacks;
use crate::workbench::WorkbenchConfig;

/// 产品向核心扩展点注册的声明式数据（由组合根按活动产品构造）。
pub struct ProductExtensionData {
    pub action_catalog: Rc<dyn ActionCatalogProvider>,
    pub theme_metadata: Vec<ThemeTokenMetadata>,
    pub notification_groups: Vec<NotificationGroupDescriptor>,
    pub welcome_provider: WelcomeScreenProviderDescriptor,
}

struct ActiveWorkbenchConfig(Option<WorkbenchConfig>);

impl Global for ActiveWorkbenchConfig {}

/// 安装活动产品的工作台配置（产品安装阶段调用）。
pub fn install_workbench_config(cx: &mut App, config: WorkbenchConfig) {
    cx.set_global(ActiveWorkbenchConfig(Some(config)));
}

/// 当前活动产品的工作台配置；未安装返回 `None`。
pub fn current_workbench_config(cx: &App) -> Option<WorkbenchConfig> {
    cx.try_global::<ActiveWorkbenchConfig>()
        .and_then(|state| state.0.clone())
}

/// 声明平台/UI 核心扩展点并登记产品声明式贡献。
pub fn declare_core_extensions(application: &Application, data: ProductExtensionData) {
    if let Err(error) = crate::panels::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("面板工厂扩展点声明失败: {error}"));
    }
    if let Err(error) = crate::tool_windows::registry::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("工具窗口扩展点声明失败: {error}"));
    }
    if let Err(error) = crate::actions::kernel::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("动作扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::action::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("UI 动作扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        for contribution in data.action_catalog.action_contributions() {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::action::ACTION_EP,
                core,
                0,
                contribution,
            ) {
                keyide_platform::debug_log::error(format!("产品动作贡献登记失败: {error}"));
            }
        }
        for contribution in data.action_catalog.group_contributions(Vec::new()) {
            if contribution.id.as_str() == "WindowMenu" {
                continue;
            }
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::action::ACTION_GROUP_EP,
                core,
                0,
                contribution,
            ) {
                keyide_platform::debug_log::error(format!("产品动作组贡献登记失败: {error}"));
            }
        }
    }
    if let Err(error) = application
        .extensions()
        .declare(&keyide_platform::editor_intentions::EDITOR_INTENTION_EP)
    {
        keyide_platform::debug_log::error(format!("编辑器意图扩展点声明失败: {error}"));
    }
    if let Err(error) =
        keyide_platform::language::inspections::register_settings(application.settings_service())
    {
        keyide_platform::debug_log::error(format!("检查配置注册失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::data::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("UI 数据规则扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::keymap::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("键位扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::appearance::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("外观扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::theme::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("主题元数据扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        for metadata in data.theme_metadata {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::theme::THEME_TOKEN_METADATA_EP,
                core,
                0,
                metadata,
            ) {
                keyide_platform::debug_log::error(format!("产品主题令牌元数据登记失败: {error}"));
            }
        }
    }
    if let Err(error) = keyide_platform::ui::toolwindow::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("工具窗口框架扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::editor::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("编辑区框架扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        for descriptor in [
            keyide_platform::ui::editor::FileEditorProviderDescriptor::new(
                "text",
                "text",
                keyide_platform::ui::editor::EditorKind::Text,
            ),
            keyide_platform::ui::editor::FileEditorProviderDescriptor::new(
                "diff",
                "diff",
                keyide_platform::ui::editor::EditorKind::Diff,
            )
            .with_pattern("*.diff"),
        ] {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::editor::FILE_EDITOR_PROVIDER_EP,
                core,
                0,
                descriptor,
            ) {
                keyide_platform::debug_log::error(format!(
                    "产品文件编辑器 provider 登记失败: {error}"
                ));
            }
        }
    }
    if let Err(error) = keyide_platform::ui::settings::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("设置框架扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::i18n::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("i18n 扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::settings_pages::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("设置页扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::dialogs::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("对话框扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::status_bar::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("状态栏扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::notifications::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("通知扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::status_bar::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("状态栏工厂扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::notifications::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("通知组描述符扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        for descriptor in data.notification_groups {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::notifications::NOTIFICATION_GROUP_DESCRIPTOR_EP,
                core,
                0,
                descriptor,
            ) {
                keyide_platform::debug_log::error(format!("产品通知分组登记失败: {error}"));
            }
        }
    }
    if let Err(error) = keyide_platform::ui::welcome::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("欢迎屏扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        if let Err(error) = application.extensions().register(
            &keyide_platform::ui::welcome::WELCOME_SCREEN_PROVIDER_EP,
            core,
            0,
            data.welcome_provider,
        ) {
            keyide_platform::debug_log::error(format!("产品欢迎屏 provider 登记失败: {error}"));
        }
    }
    if let Err(error) = keyide_platform::file_types::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("文件类型扩展点声明失败: {error}"));
    }
    if let Err(error) = application
        .extensions()
        .declare(&keyide_platform::language::LANGUAGE_EP)
    {
        keyide_platform::debug_log::error(format!("语言配置扩展点声明失败: {error}"));
    }
    if let Err(error) = application
        .extensions()
        .declare(&keyide_platform::external_system::EXTERNAL_SYSTEM_EP)
    {
        keyide_platform::debug_log::error(format!("外部系统扩展点声明失败: {error}"));
    }
    if let Err(error) = application
        .extensions()
        .declare(&keyide_platform::vcs::VCS_EP)
    {
        keyide_platform::debug_log::error(format!("VCS 扩展点声明失败: {error}"));
    }
    declare_diff_extensions(application);
    if let Err(error) = keyide_platform::test_runner::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("Test Runner 扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::search::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("Search Everywhere 扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::execution::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("运行框架扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        if let Err(error) = application.extensions().register(
            &keyide_platform::execution::RUN_CONFIGURATION_TYPE_EP,
            core,
            0,
            keyide_platform::execution::ConfigurationType::program(),
        ) {
            keyide_platform::debug_log::error(format!("内置运行配置类型注册失败: {error}"));
        }
        if let Err(error) = application.extensions().register(
            &keyide_platform::execution::PROGRAM_RUNNER_EP,
            core,
            0,
            keyide_platform::execution::ProgramRunnerContribution::new(Arc::new(
                keyide_platform::execution::LocalProgramRunner,
            )),
        ) {
            keyide_platform::debug_log::error(format!("内置程序执行器注册失败: {error}"));
        }
    }
    if let Err(error) = keyide_platform::debugger::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("调试器扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::remote::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("远程开发扩展点声明失败: {error}"));
    }
}

fn declare_diff_extensions(application: &Application) {
    if let Err(error) = keyide_platform::diff::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("Diff 内容来源扩展点声明失败: {error}"));
    }
    if let Err(error) = application.extensions().register(
        &keyide_platform::diff::DIFF_CONTENT_SOURCE_EP,
        PluginId("core"),
        0,
        keyide_platform::diff::DiffContentSourceContribution::new(Arc::new(
            keyide_platform::diff::WorkspaceContentSource,
        )),
    ) {
        keyide_platform::debug_log::error(format!("工作区 Diff 内容来源注册失败: {error}"));
    }
}

/// 启动终装：面板/动作/键位/宿主回调与默认布局 profile，最后启用应用并拉起扩展宿主。
pub fn finish_install(cx: &mut App) {
    if let Some(application) = crate::host::current_application(cx) {
        crate::panels::install_panel_factory_contributions(cx, &application);
    } else {
        keyide_platform::debug_log::error("面板工厂贡献装配缺少当前 Application");
    }
    crate::panels::editor::install_factory_resolver(cx);
    crate::tool_windows::dock::panels::install_panel_factory_invoker(
        cx,
        Rc::new(|factory, window, cx| {
            let window_handle = window.window_handle();
            crate::runtime::workspace::with_window_context(cx, window_handle, |cx| {
                factory(window, cx)
            })
        }),
    );
    if let Some(hooks) = crate::host::product_hooks(cx) {
        (hooks.install_settings_entry_menu)(cx);
    }
    crate::panels::install_panel_visibility_provider(cx, |cx, name| {
        crate::runtime::workspace::active_runtime(cx).is_none_or(|runtime| {
            crate::tool_windows::dock::layout_state::is_visible_for(
                crate::runtime::workspace::layout_window_id(&runtime.read(cx).handle),
                cx,
                name,
            )
        })
    });
    crate::panels::install_panel_host(
        cx,
        PanelHostCallbacks {
            open_file: Rc::new(|path, window, cx| {
                let Some(editor) = crate::runtime::workspace::editor(cx) else {
                    return;
                };
                let Some(project) = crate::runtime::workspace::active_project(cx) else {
                    return;
                };
                let vfs = project.vfs().clone();
                editor.update(cx, |session, cx| {
                    let _ = session.open_file(path, &vfs, window, cx);
                });
            }),
            notify_info: Rc::new(|window, cx, group, message| {
                let _ = crate::notifications::info(window, cx, group, message);
            }),
            confirm: Rc::new(
                |cx, title, description, ok_label, cancel_label, destructive, on_confirm| {
                    let request = keyide_platform::dialogs::DialogRequest::confirm(
                        title,
                        description,
                        ok_label,
                        cancel_label,
                    );
                    let request = if destructive {
                        request.destructive()
                    } else {
                        request
                    };
                    let _ = crate::dialogs::open_confirm(cx, request, on_confirm);
                },
            ),
        },
    );
    crate::tool_windows::dock::panels::register(cx);

    crate::actions::kernel::install(cx);
    crate::actions::state::install(cx);
    for failure in crate::actions::keymap::install(cx) {
        keyide_platform::debug_log::error(format!("键位登记失败: {failure}"));
    }
    if let Some(hooks) = crate::host::product_hooks(cx) {
        (hooks.health_check)(cx);
    }
    if let Some(config) = current_workbench_config(cx) {
        if let Err(error) = config.validate() {
            keyide_platform::debug_log::error(format!("产品 WorkbenchConfig 校验失败: {error}"));
        }
        if let Some(application) = crate::host::current_application(cx) {
            let (welcome, welcome_failures) =
                crate::welcome::WelcomeScreenManager::from_application(&application);
            for failure in welcome_failures {
                keyide_platform::debug_log::error(format!("欢迎屏 provider 装载失败: {failure}"));
            }
            if welcome.select_provider().is_none() {
                keyide_platform::debug_log::error("欢迎屏 provider 为空");
            }
            let panels = crate::tool_windows::registry::Registry::global(cx);
            let states = crate::tool_windows::dock::layout_state::default_states(panels);
            let anchor = |placement: gpui_kit::component::dock::DockPlacement| match placement {
                gpui_kit::component::dock::DockPlacement::Left => {
                    keyide_platform::tool_windows::ToolWindowAnchor::Left
                }
                gpui_kit::component::dock::DockPlacement::Right => {
                    keyide_platform::tool_windows::ToolWindowAnchor::Right
                }
                gpui_kit::component::dock::DockPlacement::Bottom => {
                    keyide_platform::tool_windows::ToolWindowAnchor::Bottom
                }
                gpui_kit::component::dock::DockPlacement::Center => {
                    keyide_platform::tool_windows::ToolWindowAnchor::Center
                }
            };
            let layout = keyide_platform::ui::toolwindow::DesktopLayout {
                version: 1,
                tool_windows: states
                    .iter()
                    .map(|state| {
                        let mut window_state =
                            keyide_platform::ui::toolwindow::ToolWindowState::new(
                                state.name.0,
                                anchor(state.anchor),
                                i32::try_from(state.order).unwrap_or(i32::MAX),
                            )
                            .visible(state.visible)
                            .split(state.is_split);
                        window_state.maximized = false;
                        window_state
                    })
                    .collect(),
                contents: Default::default(),
            };
            let profile = keyide_platform::ui::toolwindow::LayoutProfileDescriptor::new(
                format!("{}-default", config.product_id),
                layout,
                keyide_platform::ui::toolwindow::LayoutApplyMode::SeedOnly,
            )
            .with_migration_version(1)
            .with_new_ui(true);
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::toolwindow::TOOL_WINDOW_LAYOUT_PROFILE_EP,
                PluginId("core"),
                0,
                profile,
            ) {
                keyide_platform::debug_log::error(format!(
                    "产品工具窗口布局 profile 登记失败: {error}"
                ));
            }
        }
    }
    cx.activate(true);
    crate::runtime::extension_host::install(cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn workbench_config_installs_and_reads_back(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            assert!(current_workbench_config(cx).is_none());
            install_workbench_config(
                cx,
                WorkbenchConfig::new("demo", "Demo", "Demo Home").with_panel_factory_key("editor"),
            );
            let config = current_workbench_config(cx).expect("工作台配置");
            assert_eq!(config.product_id, "demo");
            assert_eq!(config.panel_factory_keys, vec!["editor".to_string()]);
        });
    }
}
