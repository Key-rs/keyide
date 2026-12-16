//! 产品侧平台内核全局：Application + 当前 Project，装在 GPUI `Global` 里供视图/动作查询。
//!
//! 平台内核本身不依赖 GPUI 全局（见 `keyide-platform`）；本模块是产品对内核的 GPUI 适配。

use gpui_kit::{App, Global};
use keyide_platform::{Application, Project};

pub struct KernelState {
    pub application: Application,
    pub project: Project,
}

impl Global for KernelState {}

pub fn install(cx: &mut App, application: Application, project: Project) {
    cx.set_global(KernelState {
        application,
        project,
    });
}

pub fn try_state(cx: &App) -> Option<&KernelState> {
    cx.try_global::<KernelState>()
}

pub fn application(cx: &App) -> Option<&Application> {
    try_state(cx).map(|state| &state.application)
}

pub fn project(cx: &App) -> Option<&Project> {
    try_state(cx).map(|state| &state.project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionId, ActionRegistry, InvokePluginAction, Place};
    use crate::plugin::{PanelFacts, PanelName, ToolWindowContribution, contribute_tool_window};
    use gpui_kit::ReadGlobal as _;
    use gpui_kit::component::dock::DockPlacement;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, Window, div, px, size,
    };
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::{TaskHandle, TaskOutcome};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    struct FakeService {
        value: u32,
    }

    #[derive(Default)]
    struct FakeState {
        action_calls: Cell<u32>,
        task_handle: RefCell<Option<TaskHandle<u32>>>,
    }

    struct WorkspaceHost(gpui_kit::Entity<crate::workspace::Workspace>);

    impl Render for WorkspaceHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }

    struct FakePlugin {
        state: Rc<FakeState>,
    }

    impl Plugin for FakePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("example.fake", "Example Fake", "0.1.0").depends_on("platform")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            let facts = PanelFacts {
                name: PanelName("fake-panel"),
                title: "假插件面板",
                hint: "P1 验收用假插件。",
                closable: true,
            };
            contribute_tool_window(
                host,
                ToolWindowContribution {
                    name: facts.name,
                    title: facts.title,
                    hint: facts.hint,
                    anchor: DockPlacement::Bottom,
                    icon: Some(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
                    closable: facts.closable,
                    split: false,
                    order: 9,
                    plugin: "ignored",
                    factory: crate::dock::panels::placeholder_factory(facts),
                },
            );
            crate::settings_pages::contribute(
                host,
                crate::settings_pages::SettingsPageContribution::new("fake.settings", "假插件设置"),
            );
            host.register_service(FakeService { value: 7 });

            let state = self.state.clone();
            crate::action::contribute_plugin_action(
                host,
                crate::action::ActionContribution::new(
                    "Fake.PluginAction",
                    "假插件动作",
                    &[Place::ActionSearch],
                    move |_window: &mut Window, cx: &mut gpui_kit::App| {
                        state.action_calls.set(state.action_calls.get() + 1);
                        let Some(application) = crate::kernel::application(cx) else {
                            return;
                        };
                        let tasks = application.tasks();
                        let handle =
                            tasks.spawn(cx, "fake-plugin-task", |cancel, progress| async move {
                                progress.set_stage("假插件后台任务");
                                progress.set_progress(1, Some(2));
                                cancel.check()?;
                                progress.set_progress(2, Some(2));
                                Ok(77u32)
                            });
                        *state.task_handle.borrow_mut() = Some(handle);
                    },
                ),
            );
        }
    }

    fn assert_fake_contributions(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let state = try_state(cx).expect("平台内核应已装配");
            let registry = crate::plugin::Registry::global(cx);
            let panel = registry
                .find(PanelName("fake-panel"))
                .expect("假插件工具窗口应进入注册表");
            assert_eq!(panel.plugin, "example.fake");
            assert_eq!(panel.anchor, DockPlacement::Bottom);

            let action_id = ActionId::new("Fake.PluginAction");
            assert!(
                ActionRegistry::global(cx)
                    .entry(action_id.clone())
                    .is_some(),
                "假插件动作应登记进 ActionRegistry"
            );
            let presentation = crate::action::present(action_id.clone(), Place::ActionSearch, cx);
            assert!(presentation.visible);
            assert!(presentation.enabled);
            let candidates = crate::action::search::candidates(cx);
            assert!(
                candidates.iter().any(|candidate| candidate.id == action_id),
                "未挂组的插件动作应出现在命令面板候选里"
            );

            let pages = crate::settings_pages::pages(&state.application);
            assert_eq!(pages.len(), 1);
            assert_eq!(pages[0].value.id, "fake.settings");
            assert_eq!(pages[0].plugin.0, "example.fake");

            let service = state
                .application
                .services()
                .get::<FakeService>()
                .expect("假插件注册的服务");
            assert_eq!(service.value, 7);
        });
    }

    #[gpui_kit::test]
    fn a_fake_plugin_registers_core_surfaces_without_touching_the_core(cx: &mut TestAppContext) {
        let state = Rc::new(FakeState::default());
        let fake = FakePlugin {
            state: state.clone(),
        };
        cx.update(|cx| crate::app::init_with_plugins(cx, &[&fake]));
        assert_fake_contributions(cx);

        let window = cx.open_window(size(px(1384.), px(992.)), |window, cx| {
            WorkspaceHost(cx.new(|cx| crate::workspace::Workspace::new(window, cx)))
        });
        let window = window.into();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(
                Box::new(InvokePluginAction(gpui_kit::SharedString::from(
                    "Fake.PluginAction",
                ))),
                cx,
            );
        })
        .expect("窗口更新");
        assert_eq!(state.action_calls.get(), 1, "插件动作 handler 应被派发");

        cx.run_until_parked();
        let handle = state
            .task_handle
            .borrow_mut()
            .take()
            .expect("handler 应启动后台任务");
        assert_eq!(handle.outcome(), Some(TaskOutcome::Done));
        assert_eq!(handle.take_result(), Some(Ok(77)));
        assert_eq!(handle.progress().done, 2);
        assert_eq!(handle.progress().total, Some(2));
    }
}
