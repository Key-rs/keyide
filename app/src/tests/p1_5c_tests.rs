//! INF-P1.5c 产品集成测试：插件经平台扩展点贡献工具窗口扩展、状态栏组件、
//! 对话框模板、通知分组/动作处理器，以及通用对话框宿主与产品确认动作。

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, ReadGlobal as _, SharedString, TestAppContext, px, size,
};
use keyide_platform::dialogs::{DialogRequest, DialogResponse};
use keyide_platform::notifications::{
    NotificationAction, NotificationActionHandler, NotificationRequest,
};
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::tool_windows::ToolWindowMode;

use crate::action::Place;
use crate::plugin::{PanelName, ToolWindowAnchor, ToolWindowDescriptor};

struct PlatformUiPlugin {
    status_calls: Rc<Cell<u32>>,
    notification_handler_calls: Arc<AtomicUsize>,
}

impl Plugin for PlatformUiPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("platform-ui-plugin", "Platform UI Plugin", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        crate::plugin::contribute_tool_window(
            host,
            ToolWindowDescriptor::new("plugin-tool", "插件工具", ToolWindowAnchor::Right, 9)
                .with_hint("带宿主扩展能力的插件工具窗口。")
                .with_icon(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>")
                .with_floating()
                .with_maximizable()
                .with_windowed(),
        );

        keyide_platform::status_bar::contribute(
            host,
            keyide_platform::status_bar::StatusBarWidget::new("plugin-status", "就绪")
                .with_tooltip("插件状态")
                .with_icon("vcs")
                .with_command("Plugin.Status")
                .on_side(keyide_platform::status_bar::StatusBarSide::Left)
                .with_order(-10),
        );
        keyide_platform::status_bar::contribute(
            host,
            keyide_platform::status_bar::StatusBarWidget::new("plugin-right", "R")
                .with_tooltip("右侧插件状态")
                .on_side(keyide_platform::status_bar::StatusBarSide::Right)
                .with_order(-10),
        );
        keyide_platform::status_bar::contribute(
            host,
            keyide_platform::status_bar::StatusBarWidget::new("plugin-hidden", "隐藏")
                .hidden()
                .with_order(-20),
        );
        keyide_platform::ui::status_bar::contribute_factory(
            host,
            keyide_platform::ui::status_bar::StatusBarWidgetFactoryDescriptor::new(
                "plugin.factory",
                "工厂状态",
            )
            .with_text("工厂")
            .with_tooltip("工厂状态栏")
            .on_side(keyide_platform::status_bar::StatusBarSide::Left)
            .with_order(-5),
        );

        keyide_platform::dialogs::contribute(
            host,
            keyide_platform::dialogs::DialogContribution::confirm(
                "plugin.confirm",
                "插件确认",
                "是否继续插件操作？",
                "继续",
                "取消",
            ),
        );

        keyide_platform::notifications::contribute_group(
            host,
            keyide_platform::notifications::NotificationGroup::new("plugin.status", "插件通知"),
        );
        keyide_platform::ui::notifications::contribute_group_descriptor(
            host,
            keyide_platform::ui::notifications::NotificationGroupDescriptor::new(
                "plugin.log",
                "插件日志",
            )
            .with_display_type(
                keyide_platform::ui::notifications::NotificationDisplayType::LogOnly,
            ),
        );
        let notification_calls = Arc::clone(&self.notification_handler_calls);
        keyide_platform::notifications::contribute_action(
            host,
            NotificationActionHandler::new("ack", move |_| {
                notification_calls.fetch_add(1, Ordering::SeqCst);
            })
            .for_group("plugin.status"),
        );

        let status_calls = Rc::clone(&self.status_calls);
        crate::action::contribute_plugin_action(
            host,
            keyide_platform::commands::CommandContribution::new(
                "Plugin.Status",
                "插件状态命令",
                &[Place::ActionSearch],
                move |_| {
                    status_calls.set(status_calls.get() + 1);
                },
            ),
        );
        crate::action::contribute_plugin_action(
            host,
            keyide_platform::commands::CommandContribution::new(
                "Plugin.ShowDialog",
                "打开插件对话框",
                &[Place::ActionSearch],
                move |ctx| {
                    if let Some(entry) = keyide_platform::dialogs::contributions(ctx.application())
                        .into_iter()
                        .find(|entry| entry.value.id == "plugin.confirm")
                    {
                        let _ = ctx.application().dialogs().open_contribution(&entry.value);
                    }
                },
            ),
        );
    }
}

fn temp_base(tag: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-platform-ui-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建工程目录");
    (root, config)
}

fn settle(handle: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("渲染窗口");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("再次渲染窗口");
}

#[gpui_kit::test]
fn plugin_dialog_status_notification_and_toolwindow_extensions_flow_through_product(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("shell");
    let plugin = PlatformUiPlugin {
        status_calls: Rc::new(Cell::new(0)),
        notification_handler_calls: Arc::new(AtomicUsize::new(0)),
    };
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin]).expect("装配工程");
    });
    cx.run_until_parked();

    // 通知分组与动作处理器经平台扩展点装配进应用级通知服务。
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    assert!(
        application
            .notifications()
            .groups()
            .iter()
            .any(|group| group.id.as_str() == "plugin.status")
    );
    // UIF-6：新通知组描述符 EP 写入服务，产品分组数据（IDEA）随核心 EP 注册。
    let log_descriptor = application
        .notifications()
        .group_descriptor(&keyide_platform::notifications::NotificationGroupId::new(
            "plugin.log",
        ))
        .expect("插件通知组描述符");
    assert_eq!(
        log_descriptor.display_type,
        keyide_platform::ui::notifications::NotificationDisplayType::LogOnly
    );
    assert!(
        application
            .notifications()
            .group_descriptor(&keyide_platform::notifications::NotificationGroupId::new(
                "idea.product"
            ))
            .is_some(),
        "产品通知分组应经 EP 注册"
    );
    // UIF-6：产品欢迎屏 provider 经 EP 进入通用管理器。
    let (welcome, welcome_failures) =
        keyide_ui::api::welcome::WelcomeScreenManager::from_application(&application);
    assert!(welcome_failures.is_empty(), "{welcome_failures:?}");
    assert!(
        welcome.provider_ids().iter().any(|id| id == "idea.welcome"),
        "产品欢迎屏 provider 应可被通用管理器发现"
    );
    let screen = welcome.select_provider().expect("选择产品欢迎屏 provider");
    let mut welcome = welcome;
    let context =
        keyide_ui::api::welcome::WelcomeContext::new("idea", "IDEA", "IntelliJ IDEA Home");
    assert_eq!(welcome.open(&context).expect("打开欢迎屏").total_steps(), 3);
    let _ = screen;
    let notice = application
        .notifications()
        .publish(
            NotificationRequest::new("plugin.status", "插件提示", "可确认")
                .with_action(NotificationAction::new("ack", "确认")),
        )
        .expect("发布通知")
        .expect("分组未静音");
    application
        .notifications()
        .invoke_action(notice.id, "ack")
        .expect("触发通知动作");
    assert_eq!(
        plugin.notification_handler_calls.load(Ordering::SeqCst),
        1,
        "插件通知动作处理器应被调用"
    );

    // 工具窗口描述进入产品 Registry 并保留浮窗/最大化/窗口化扩展能力。
    cx.update(|cx| {
        let registry = crate::plugin::Registry::global(cx);
        let tool = registry
            .find(PanelName("plugin-tool"))
            .expect("插件工具窗口应进入注册表");
        assert_eq!(tool.anchor, DockPlacement::Right);
        assert_eq!(tool.plugin, "platform-ui-plugin");
        assert!(tool.extensions.supports(ToolWindowMode::Floating));
        assert!(tool.extensions.supports(ToolWindowMode::Maximized));
        assert!(tool.extensions.supports(ToolWindowMode::Windowed));
    });

    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    settle(handle, cx);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("status-bar-widget-plugin-status").label(),
            Some("插件状态")
        );
        assert_eq!(
            window.find("status-bar-widget-plugin-right").label(),
            Some("右侧插件状态")
        );
        assert!(
            window.try_find("status-bar-widget-plugin-hidden").is_none(),
            "hidden 状态栏组件不应渲染"
        );
        assert_eq!(
            window.find("status-bar-widget-plugin.factory").label(),
            Some("工厂状态栏")
        );
        window.click("status-bar-widget-plugin-status", cx);
    })
    .expect("点击状态栏插件组件");
    cx.run_until_parked();
    settle(handle, cx);
    assert_eq!(plugin.status_calls.get(), 1, "状态栏点击应派发绑定命令");

    // 插件命令通过 DialogContribution 打开通用对话框，由 DialogRuntime 呈现。
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(
            Box::new(crate::action::InvokePluginAction(SharedString::from(
                "Plugin.ShowDialog",
            ))),
            cx,
        );
    })
    .expect("派发插件命令");
    settle(handle, cx);
    assert_eq!(application.dialogs().active().len(), 1);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("dialog").is_some(),
            "通用对话框应作为模态浮层出现"
        );
        window.dispatch_action(
            Box::new(gpui_kit::component::dialog::Confirm { secondary: false }),
            cx,
        );
    })
    .expect("确认通用对话框");
    settle(handle, cx);
    assert!(application.dialogs().active().is_empty());
    let outcome = application.dialogs().last_outcome().expect("对话框历史");
    assert_eq!(outcome.request.title, "插件确认");
    assert_eq!(outcome.response, DialogResponse::Confirmed);

    // 再次打开并按 Esc，应记录 Cancelled（经服务直接打开，验证宿主在上一轮 resolved 后继续呈现）。
    let template = keyide_platform::dialogs::contributions(&application)
        .into_iter()
        .find(|entry| entry.value.id == "plugin.confirm")
        .expect("插件对话框模板");
    application
        .dialogs()
        .open_contribution(&template.value)
        .expect("再次打开通用对话框");
    settle(handle, cx);
    assert_eq!(
        application.dialogs().active().len(),
        1,
        "应重新排队通用对话框"
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_some());
    })
    .expect("检查第二次通用对话框");
    cx.simulate_keystrokes(handle, "escape");
    settle(handle, cx);
    assert!(application.dialogs().active().is_empty());
    assert_eq!(
        application
            .dialogs()
            .last_outcome()
            .expect("取消历史")
            .response,
        DialogResponse::Cancelled
    );

    // 产品确认入口：仅确认时执行登记动作，取消/Esc 不执行并清理登记。
    let confirmed = Rc::new(Cell::new(0u32));
    let hit = Rc::clone(&confirmed);
    cx.update(|cx| {
        keyide_ui::api::dialogs::open_confirm(
            cx,
            DialogRequest::confirm("直接确认", "确认执行动作？", "执行", "取消"),
            move |_| hit.set(hit.get() + 1),
        )
        .expect("打开产品确认框");
    });
    settle(handle, cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(
            Box::new(gpui_kit::component::dialog::Confirm { secondary: false }),
            cx,
        );
    })
    .expect("确认产品确认框");
    settle(handle, cx);
    assert_eq!(confirmed.get(), 1);

    let hit = Rc::clone(&confirmed);
    cx.update(|cx| {
        keyide_ui::api::dialogs::open_confirm(
            cx,
            DialogRequest::confirm("直接取消", "取消不应执行动作？", "执行", "取消"),
            move |_| hit.set(hit.get() + 10),
        )
        .expect("打开第二个产品确认框");
    });
    settle(handle, cx);
    cx.simulate_keystrokes(handle, "escape");
    settle(handle, cx);
    assert_eq!(confirmed.get(), 1, "取消不应执行业务动作");
    assert!(application.dialogs().active().is_empty());
}
