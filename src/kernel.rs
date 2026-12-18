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

/// 切换当前工程：替换全局 `project` 并释放旧工程作用域（服务/总线/任务清理回调）。
pub fn replace_project(cx: &mut App, project: Project) {
    use gpui_kit::BorrowAppContext as _;
    cx.update_global::<KernelState, _>(|state, _| {
        let old = std::mem::replace(&mut state.project, project);
        old.dispose();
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
    use keyide_platform::commands::{CommandAvailability, CommandContext, CommandContribution};
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::{TaskError, TaskHandle, TaskOutcome};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    struct FakeService {
        value: u32,
    }

    #[derive(Debug)]
    struct CountLines {
        files: u32,
        lines: u64,
    }

    #[derive(Default)]
    struct FakeState {
        action_calls: Cell<u32>,
        task_handle: RefCell<Option<TaskHandle<u32>>>,
        count_handle: RefCell<Option<TaskHandle<CountLines>>>,
    }

    struct WorkspaceHost(gpui_kit::Entity<crate::workspace::Workspace>);

    impl Render for WorkspaceHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }

    struct TreeHost(gpui_kit::Entity<crate::dock::tree::ProjectTreePanel>);

    impl Render for TreeHost {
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
                CommandContribution::new(
                    "Fake.PluginAction",
                    "假插件动作",
                    &[Place::ActionSearch],
                    move |ctx: &mut dyn CommandContext| {
                        state.action_calls.set(state.action_calls.get() + 1);
                        let tasks = ctx
                            .project()
                            .map(|project| project.tasks())
                            .unwrap_or_else(|| (*ctx.application().tasks()).clone());
                        let Some(host) = ctx.native_app_mut() else {
                            return;
                        };
                        let Some(app) = host.downcast_mut::<gpui_kit::App>() else {
                            return;
                        };
                        let handle =
                            tasks.spawn(app, "fake-plugin-task", |cancel, progress| async move {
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

            // P2 验收：假插件对当前真实工程根目录跑一个后台统计任务（文件数/行数）。
            let count_state = self.state.clone();
            crate::action::contribute_plugin_action(
                host,
                CommandContribution::new(
                    "Fake.CountLines",
                    "假插件：统计文件行数",
                    &[Place::ActionSearch],
                    move |ctx: &mut dyn CommandContext| {
                        let Some(root) = ctx
                            .project()
                            .and_then(|project| project.root().map(std::path::Path::to_path_buf))
                        else {
                            return;
                        };
                        let tasks = ctx
                            .project()
                            .map(|project| project.tasks())
                            .unwrap_or_else(|| (*ctx.application().tasks()).clone());
                        let Some(host) = ctx.native_app_mut() else {
                            return;
                        };
                        let Some(app) = host.downcast_mut::<gpui_kit::App>() else {
                            return;
                        };
                        let handle =
                            tasks.spawn(app, "统计文件行数", move |cancel, progress| async move {
                                use keyide_platform::vfs::{FileKind, LocalFileSystem};
                                progress.set_stage("统计文件行数");
                                let mut stack = vec![root];
                                let mut files = 0u32;
                                let mut lines = 0u64;
                                while let Some(dir) = stack.pop() {
                                    cancel.check()?;
                                    let entries = LocalFileSystem
                                        .read_dir(&dir)
                                        .map_err(|err| TaskError::Failed(err.to_string()))?;
                                    for entry in entries {
                                        cancel.check()?;
                                        match entry.kind {
                                            FileKind::Directory => stack.push(entry.path),
                                            FileKind::File => {
                                                let text = LocalFileSystem
                                                    .read_text(&entry.path)
                                                    .map_err(|err| {
                                                    TaskError::Failed(err.to_string())
                                                })?;
                                                files += 1;
                                                lines += text.lines().count() as u64;
                                            }
                                        }
                                    }
                                }
                                progress.set_progress(u64::from(files), Some(u64::from(files)));
                                Ok(CountLines { files, lines })
                            });
                        *count_state.count_handle.borrow_mut() = Some(handle);
                    },
                ),
            );

            // 平台命令状态契约：产品适配层把 provider 接进 present()。
            crate::action::contribute_plugin_action(
                host,
                CommandContribution::new(
                    "Fake.Gated",
                    "假插件受控动作",
                    &[Place::ActionSearch],
                    |_ctx| {},
                )
                .with_availability(|ctx| CommandAvailability {
                    visible: ctx.project().is_some(),
                    enabled: false,
                    checked: true,
                }),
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
            let gated =
                crate::action::present(ActionId::new("Fake.Gated"), Place::ActionSearch, cx);
            assert!(gated.visible);
            assert!(!gated.enabled, "命令 availability.enabled 应生效");
            assert!(gated.checked, "命令 availability.checked 应生效");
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

    #[gpui_kit::test]
    fn a_real_folder_flows_through_tree_editor_save_and_plugin_tasks(cx: &mut TestAppContext) {
        use crate::file_tree::TreeBranch;
        use keyide_platform::Application;
        use keyide_platform::readiness::ReadinessKind;

        let base =
            std::env::temp_dir().join(format!("keyide-p2-acceptance-{}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("project");
        let second = base.join("second-project");
        let config = base.join("config");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::create_dir_all(&second).expect("建 second");
        std::fs::write(root.join("README.md"), "# demo\n").expect("写 README");
        std::fs::write(root.join("src/main.rs"), "fn main() {\n}\n").expect("写 main.rs");
        std::fs::write(second.join("two.txt"), "a\nb\n").expect("写 two.txt");

        let state = Rc::new(FakeState::default());
        let fake = FakePlugin {
            state: state.clone(),
        };
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&fake])
                .expect("按文件夹启动");
        });
        assert_fake_contributions(cx);

        let project = cx.update(|cx| crate::kernel::project(cx).expect("新工程").clone());
        assert!(project.is_folder());
        let canonical_root = project.root().expect("文件夹工程有根").to_path_buf();
        assert_eq!(
            project.name(),
            canonical_root
                .file_name()
                .and_then(|name| name.to_str())
                .expect("目录名")
        );
        assert_eq!(
            project.readiness().state().kind,
            ReadinessKind::Importing,
            "根目录扫描期间应为 Importing"
        );
        let tree = cx.update(|cx| crate::workspace_session::tree(cx).expect("树全局"));
        cx.run_until_parked();
        assert_eq!(
            project.readiness().state().kind,
            ReadinessKind::Ready,
            "扫描完成回调释放 guard 后回 Ready"
        );
        cx.read(|cx| {
            let rows = tree.read(cx).visible_rows();
            assert_eq!(rows.len(), 3, "根行 + src + README.md：{rows:?}");
            assert_eq!(rows[0].branch, TreeBranch::Expanded);
            assert!(rows[0].selected);
            assert_eq!(rows[1].label, "src");
            assert_eq!(rows[1].branch, TreeBranch::Collapsed);
            assert_eq!(rows[2].label, "README.md");
            assert_eq!(rows[2].branch, TreeBranch::Leaf);
        });

        // 真实 Project 面板：双击 README.md 行打开第一个标签。
        let facts = PanelFacts {
            name: PanelName("project"),
            title: "项目",
            hint: "",
            closable: false,
        };
        let tree_window = cx.open_window(size(px(320.), px(480.)), |_, cx| {
            TreeHost(cx.new(|cx| crate::dock::tree::ProjectTreePanel::new(facts, cx)))
        });
        let tree_window = tree_window.into();
        cx.update_window(tree_window, |_, window, cx| {
            window.render_frame(cx);
            window.double_click(("tree-row", 2usize), cx);
        })
        .expect("双击打开 README");

        cx.read(|cx| {
            let session = crate::workspace_session::editor(cx).expect("编辑器会话");
            let session = session.read(cx);
            assert_eq!(session.tabs().len(), 1);
            assert_eq!(session.tabs()[0].name(), "README.md");
            assert_eq!(session.tabs()[0].document().text(), "# demo\n");
            assert!(!session.tabs()[0].is_dirty());
        });

        // 编辑 README → 标签变脏（InputEvent::Change 同步进 Document）。
        let readme_editor = cx.read(|cx| {
            crate::workspace_session::editor(cx)
                .expect("会话")
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .clone()
        });
        cx.update_window(tree_window, |_, window, cx| {
            readme_editor.update(cx, |state, cx| state.insert("edited\n", window, cx));
        })
        .expect("编辑 README");
        cx.read(|cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let session = session.read(cx);
            assert!(session.tabs()[0].is_dirty());
            assert_eq!(session.tabs()[0].document().text(), "edited\n# demo\n");
        });

        // 点 src 的箭头展开（懒加载），再双击 src/main.rs 打开第二个标签。
        cx.update_window(tree_window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("tree-chevron", 1usize), cx);
        })
        .expect("展开 src");
        cx.read(|cx| {
            let rows = tree.read(cx).visible_rows();
            let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
            assert_eq!(labels, ["project", "src", "main.rs", "README.md"]);
        });
        cx.update_window(tree_window, |_, window, cx| {
            window.render_frame(cx);
            window.double_click(("tree-row", 2usize), cx);
        })
        .expect("双击打开 main.rs");
        cx.read(|cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let session = session.read(cx);
            assert_eq!(session.tabs().len(), 2);
            assert_eq!(session.active_index(), Some(1));
            assert_eq!(session.tabs()[1].name(), "main.rs");
            assert_eq!(session.tabs()[1].document().text(), "fn main() {\n}\n");
        });
        let main_editor = cx.read(|cx| {
            crate::workspace_session::editor(cx)
                .expect("会话")
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .clone()
        });
        cx.update_window(tree_window, |_, window, cx| {
            main_editor.update(cx, |state, cx| state.insert("// edited\n", window, cx));
        })
        .expect("编辑 main.rs");

        // 真正派发 `文件 → 全部保存(S)`（Workspace 消费），两个脏文档落盘并清脏。
        // 套 base::Root 是为了让通知/对话框用到的 component window state 可用。
        let window = cx.open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        });
        let window = window.into();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(Box::new(crate::workspace_actions::SaveAllAction), cx);
        })
        .expect("窗口更新");
        assert_eq!(
            std::fs::read_to_string(root.join("README.md")).expect("读 README"),
            "edited\n# demo\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("src/main.rs")).expect("读 main.rs"),
            "// edited\nfn main() {\n}\n"
        );
        cx.read(|cx| {
            let session = crate::workspace_session::editor(cx).expect("会话");
            let session = session.read(cx);
            assert!(session.tabs().iter().all(|tab| !tab.is_dirty()));
        });

        // 有脏文档时打开文件夹被挡住，不弹原生选择器。
        cx.update_window(tree_window, |_, window, cx| {
            main_editor.update(cx, |state, cx| state.insert("more\n", window, cx));
        })
        .expect("再次弄脏");
        cx.update_window(window, |_, window, cx| {
            window.dispatch_action(Box::new(crate::workspace_actions::OpenFolderAction), cx);
        })
        .expect("脏文档时触发打开");
        assert!(!cx.did_prompt_for_paths(), "有未保存更改时不该弹选择器");

        // 保存后重新触发：弹出选择器 → 选第二个文件夹 → 切换工程、清空标签、持久化 last-folder。
        cx.update_window(window, |_, window, cx| {
            window.dispatch_action(Box::new(crate::workspace_actions::SaveAllAction), cx);
        })
        .expect("再次保存");
        cx.update_window(window, |_, window, cx| {
            window.dispatch_action(Box::new(crate::workspace_actions::OpenFolderAction), cx);
        })
        .expect("打开文件夹");
        assert!(cx.did_prompt_for_paths(), "干净状态下应弹出原生选择器");
        let second_for_prompt = second.clone();
        cx.simulate_path_prompt_response(move |options| {
            assert!(options.directories, "应允许选择文件夹");
            assert!(!options.files, "不选单个文件");
            assert!(!options.multiple, "单选");
            Some(vec![second_for_prompt.clone()])
        });
        cx.run_until_parked();

        assert!(project.is_disposed(), "旧工程切换后被 dispose");
        let switched = cx.update(|cx| crate::kernel::project(cx).expect("新工程").clone());
        let canonical_second = switched.root().expect("second 根").to_path_buf();
        assert_eq!(
            canonical_second.file_name().and_then(|name| name.to_str()),
            Some("second-project")
        );
        cx.run_until_parked();
        assert_eq!(switched.readiness().state().kind, ReadinessKind::Ready);
        cx.read(|cx| {
            let editor = crate::workspace_session::editor(cx).expect("会话");
            assert!(editor.read(cx).tabs().is_empty(), "切换工程清空标签");
            let tree = tree.read(cx);
            assert_eq!(tree.root(), Some(canonical_second.as_path()));
            let rows = tree.visible_rows();
            assert!(rows.iter().any(|row| row.label == "two.txt"));
        });
        let stored = crate::settings_schema::load_last_folder(&Application::new(config.clone()))
            .expect("读 last-folder")
            .expect("last-folder 已写入");
        assert_eq!(stored, canonical_second);

        // 假插件动作对切换后的真实工程跑 TaskService 统计：1 个文件、2 行。
        cx.update_window(window, |_, window, cx| {
            window.dispatch_action(
                Box::new(InvokePluginAction(gpui_kit::SharedString::from(
                    "Fake.CountLines",
                ))),
                cx,
            );
        })
        .expect("窗口更新");
        cx.run_until_parked();
        let handle = state
            .count_handle
            .borrow_mut()
            .take()
            .expect("假插件统计动作应启动任务");
        assert_eq!(handle.outcome(), Some(TaskOutcome::Done));
        let counts = handle.take_result().expect("取结果").expect("统计成功");
        assert_eq!(counts.files, 1);
        assert_eq!(counts.lines, 2);
        assert_eq!(handle.progress().done, 1);
        assert_eq!(handle.progress().total, Some(1));

        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn launch_restores_the_last_folder_from_settings(cx: &mut TestAppContext) {
        use keyide_platform::Application;

        let base = std::env::temp_dir().join(format!("keyide-p2-launch-{}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("restored");
        let config = base.join("config");
        std::fs::create_dir_all(&root).expect("建 restored");
        std::fs::write(root.join("hello.txt"), "hi\n").expect("写 hello.txt");
        let app = Application::new(config.clone());
        crate::settings_schema::save_last_folder(&app, &root).expect("预置 last-folder");

        cx.update(|cx| crate::app::launch_in(cx, None, None, config.clone(), &[]));
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let expected = project.root().expect("应恢复为文件夹工程").to_path_buf();
        assert_eq!(
            expected.file_name().and_then(|name| name.to_str()),
            Some("restored")
        );
        let tree = cx.update(|cx| crate::workspace_session::tree(cx).expect("树"));
        cx.run_until_parked();
        assert!(project.readiness().is_ready());
        cx.read(|cx| {
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter().any(|row| row.label == "hello.txt"),
                "启动扫描后应看到真实文件：{rows:?}"
            );
        });
        let stored = crate::settings_schema::load_last_folder(&Application::new(config.clone()))
            .expect("读 last-folder");
        assert_eq!(stored, Some(expected));

        std::fs::remove_dir_all(&base).ok();
    }
}
