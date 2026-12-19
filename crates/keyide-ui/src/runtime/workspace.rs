//! 每窗口独立工作区运行时（F-8.2 自根包迁入通用层）：窗口句柄/会话实体组合与工程切换绑定。
//!
//! 窗口句柄与注册表真源在 [`crate::runtime::window`]；本模块持有每窗口一套会话实体，
//! 产品约定（语言包/调试默认适配器）经 [`WorkspaceRuntimeOptions`] 注入。

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{App, AppContext as _, Context, Entity, Global};
use keyide_platform::application::{Application, Project};
use keyide_platform::debugger::DebugAdapterConfig;
use keyide_platform::ui::host::HostWindowId;
use keyide_platform::window_sessions::WindowSession;

use crate::editor::session::EditorSession;
use crate::notifications::NotificationRuntime;
use crate::runtime::build::BuildRuntime;
use crate::runtime::debug::DebugRuntime;
use crate::runtime::file_tree::FileTreeState;
use crate::runtime::index::IndexRuntime;
use crate::runtime::language::{LanguageRuntime, LanguageRuntimeOptions};
use crate::runtime::project_import::ProjectImportState;
use crate::runtime::run::RunRuntime;
use crate::runtime::task_status::TaskStatusRuntime;
use crate::runtime::test_runtime::TestRuntime;
use crate::runtime::vcs::VcsRuntime;
use crate::runtime::window::{self as registry, WindowHandle};
use crate::terminal::TerminalRuntime;

/// 窗口运行时上下文句柄别名。
pub type WorkspaceHandle = WindowHandle;

/// 产品注入的运行时会话构造选项。
pub struct WorkspaceRuntimeOptions {
    pub language: LanguageRuntimeOptions,
    pub debug_default_adapter: DebugAdapterConfig,
    pub debug_adapter_command_env: Option<&'static str>,
}

#[derive(Clone)]
pub struct WorkspaceSession {
    pub editor: Entity<EditorSession>,
    pub tree: Entity<FileTreeState>,
    pub index: Entity<IndexRuntime>,
    pub language: Entity<LanguageRuntime>,
    pub import: Entity<ProjectImportState>,
    pub build: Entity<BuildRuntime>,
    pub run: Entity<RunRuntime>,
    pub debug: Entity<DebugRuntime>,
    pub vcs: Entity<VcsRuntime>,
    pub tests: Entity<TestRuntime>,
    pub terminal: Entity<TerminalRuntime>,
    pub task_status: Entity<TaskStatusRuntime>,
    pub notifications: Entity<NotificationRuntime>,
}

/// 一个窗口的独立工作区运行时。
pub struct WorkspaceRuntime {
    pub handle: WorkspaceHandle,
    pub session: WorkspaceSession,
    pub lsp_enabled: bool,
    /// 启动恢复时对应的已保存窗口会话（沿用逻辑窗口 id 与几何）。
    pub restored_session: Option<WindowSession>,
}

impl WorkspaceRuntime {
    pub fn project(&self) -> Project {
        self.handle.project()
    }

    pub fn application(&self) -> Application {
        self.handle.application()
    }

    /// 切换窗口绑定的工程：保存并清空旧编辑器会话，原地更新共享上下文并让所有会话实体打开新工程。
    pub fn bind_project(
        &mut self,
        root: Option<PathBuf>,
        project: Project,
        cx: &mut Context<Self>,
    ) {
        let old = self.handle.project();
        if old.id() == project.id() {
            return;
        }
        let editor = self.session.editor.clone();
        editor.update(cx, |editor, cx| {
            editor.save_session(cx);
            editor.clear(cx);
        });
        self.handle.replace_project(project.clone());
        editor.update(cx, |editor, cx| editor.rebind_project(&project, cx));
        self.session.language.update(cx, |runtime, cx| {
            runtime.open_project(root.clone(), &project, cx);
        });
        self.session.index.update(cx, |index, cx| {
            index.open_project(root.clone(), &project, cx);
        });
        if let Some(root) = root.as_deref() {
            self.session
                .tree
                .update(cx, |tree, cx| tree.open_folder(root, &project, cx));
        }
        self.session.import.update(cx, |import, cx| {
            import.open_project(root.clone(), &project, cx);
        });
        self.session.build.update(cx, |build, cx| {
            build.open_project(root.clone(), &project, cx);
        });
        self.session.run.update(cx, |run, cx| {
            run.open_project(root.clone(), &project, cx);
        });
        self.session.debug.update(cx, |debug, cx| {
            debug.open_project(root.clone(), &project, cx);
        });
        self.session.vcs.update(cx, |vcs, cx| {
            vcs.open_project(root.clone(), &project, cx);
        });
        self.session.tests.update(cx, |tests, cx| {
            tests.open_project(root.clone(), &project, cx);
        });
        self.session.terminal.update(cx, |terminal, cx| {
            terminal.open_project(root, cx);
        });
        cx.notify();
    }
}

/// 创建一套独立窗口运行时（会话实体 + 初始工程绑定）。
pub fn create_runtime(
    cx: &mut App,
    application: Application,
    project: Project,
    root_to_scan: Option<PathBuf>,
    lsp_enabled: bool,
    restored_session: Option<WindowSession>,
    options: WorkspaceRuntimeOptions,
) -> Entity<WorkspaceRuntime> {
    crate::host::install_application(cx, application.clone());
    let notifications_service = (*application.notifications()).clone();
    cx.new(|cx| {
        let handle = WorkspaceHandle::new(application.clone(), project.clone());
        let editor = cx.new(|cx| EditorSession::new_with_project(&project, cx));
        let tree = cx.new(FileTreeState::new);
        let language = cx.new(|cx| {
            LanguageRuntime::new_with_options(
                options.language.clone(),
                editor.clone(),
                lsp_enabled,
                cx,
            )
        });
        let import = cx.new(|cx| {
            ProjectImportState::new_with_artifact(
                options.language.compile_commands_artifact.clone(),
                cx,
            )
        });
        let language_for_import = language.clone();
        import.update(cx, |import, _| {
            import.bind_consumers(
                tree.clone(),
                Rc::new(move |dir, cx| {
                    language_for_import.update(cx, |runtime, cx| {
                        runtime.set_compile_commands_dir(dir, cx);
                    });
                }),
            );
        });
        let index = cx.new(IndexRuntime::new);
        let build = cx.new(BuildRuntime::new);
        let run = cx.new(RunRuntime::new);
        let debug = cx.new(|cx| {
            DebugRuntime::with_default_adapter(
                options.debug_default_adapter.clone(),
                options.debug_adapter_command_env,
                cx,
            )
        });
        let vcs = cx.new(VcsRuntime::new);
        let tests = cx.new(|cx| TestRuntime::new_with_run(Some(run.clone()), cx));
        let terminal = cx.new(TerminalRuntime::new);
        let task_status = cx.new(TaskStatusRuntime::new);
        let notifications = cx.new(|cx| NotificationRuntime::new(notifications_service, cx));
        let session = WorkspaceSession {
            editor,
            tree,
            index,
            language,
            import,
            build,
            run,
            debug,
            vcs,
            tests,
            terminal,
            task_status,
            notifications,
        };
        if let Some(root) = root_to_scan.as_deref() {
            session.language.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.index.update(cx, |index, cx| {
                index.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.tree.update(cx, |tree, cx| {
                tree.open_folder(root, &project, cx);
            });
            session.import.update(cx, |import, cx| {
                import.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.build.update(cx, |build, cx| {
                build.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.run.update(cx, |run, cx| {
                run.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.debug.update(cx, |debug, cx| {
                debug.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.vcs.update(cx, |vcs, cx| {
                vcs.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.tests.update(cx, |tests, cx| {
                tests.open_project(Some(root.to_path_buf()), &project, cx);
            });
            session.terminal.update(cx, |terminal, cx| {
                terminal.open_project(Some(root.to_path_buf()), cx);
            });
        }
        WorkspaceRuntime {
            handle,
            session,
            lsp_enabled,
            restored_session,
        }
    })
}

fn active_session(cx: &App) -> Option<WorkspaceSession> {
    crate::runtime::window::active_runtime::<WorkspaceRuntime>(cx)
        .map(|runtime| runtime.read(cx).session.clone())
}

pub fn editor(cx: &App) -> Option<Entity<EditorSession>> {
    active_session(cx).map(|session| session.editor)
}

pub fn tree(cx: &App) -> Option<Entity<FileTreeState>> {
    active_session(cx).map(|session| session.tree)
}

pub fn index(cx: &App) -> Option<Entity<IndexRuntime>> {
    active_session(cx).map(|session| session.index)
}

pub fn language(cx: &App) -> Option<Entity<LanguageRuntime>> {
    active_session(cx).map(|session| session.language)
}

pub fn import(cx: &App) -> Option<Entity<ProjectImportState>> {
    active_session(cx).map(|session| session.import)
}

pub fn build(cx: &App) -> Option<Entity<BuildRuntime>> {
    active_session(cx).map(|session| session.build)
}

pub fn run(cx: &App) -> Option<Entity<RunRuntime>> {
    active_session(cx).map(|session| session.run)
}

pub fn debug(cx: &App) -> Option<Entity<DebugRuntime>> {
    active_session(cx).map(|session| session.debug)
}

pub fn vcs(cx: &App) -> Option<Entity<VcsRuntime>> {
    active_session(cx).map(|session| session.vcs)
}

pub fn tests(cx: &App) -> Option<Entity<TestRuntime>> {
    active_session(cx).map(|session| session.tests)
}

pub fn terminal(cx: &App) -> Option<Entity<TerminalRuntime>> {
    active_session(cx).map(|session| session.terminal)
}

pub fn task_status(cx: &App) -> Option<Entity<TaskStatusRuntime>> {
    active_session(cx).map(|session| session.task_status)
}

pub fn notifications(cx: &App) -> Option<Entity<NotificationRuntime>> {
    active_session(cx).map(|session| session.notifications)
}

struct RuntimeOptionsProvider(Option<Rc<dyn Fn() -> WorkspaceRuntimeOptions>>);

impl Global for RuntimeOptionsProvider {}

/// 安装产品运行时选项提供者（产品安装阶段调用；覆盖已有实现）。
pub fn install_runtime_options_provider(
    cx: &mut App,
    provider: Rc<dyn Fn() -> WorkspaceRuntimeOptions>,
) {
    cx.set_global(RuntimeOptionsProvider(Some(provider)));
}

fn runtime_options(cx: &App) -> WorkspaceRuntimeOptions {
    if let Some(provider) = cx
        .try_global::<RuntimeOptionsProvider>()
        .and_then(|state| state.0.clone())
    {
        return provider();
    }
    WorkspaceRuntimeOptions {
        language: LanguageRuntimeOptions::neutral(),
        debug_default_adapter: DebugAdapterConfig::new(""),
        debug_adapter_command_env: None,
    }
}

/// 装配当前窗口会话的面板运行时服务（含产品注入钩子）。
pub fn install_services(cx: &mut App, session: &WorkspaceSession) {
    crate::panels::register_panel_service(cx, session.editor.clone());
    crate::panels::register_panel_service(cx, session.tree.clone());
    crate::panels::register_panel_service(cx, session.index.clone());
    crate::panels::register_panel_service(cx, session.language.clone());
    crate::panels::register_panel_service(cx, session.import.clone());
    crate::panels::register_panel_service(cx, session.build.clone());
    crate::panels::register_panel_service(cx, session.run.clone());
    crate::panels::register_panel_service(cx, session.debug.clone());
    crate::panels::register_panel_service(cx, session.vcs.clone());
    crate::panels::register_panel_service(cx, session.tests.clone());
    crate::panels::register_panel_service(cx, session.terminal.clone());
    crate::panels::register_panel_service(cx, session.task_status.clone());
    crate::panels::register_panel_service(cx, session.notifications.clone());
    crate::panels::targets_service::install(cx, session.import.clone(), session.build.clone());
    crate::panels::console_service::install(cx, session.run.clone(), session.build.clone());
    crate::panels::editor_services::install(cx, session.editor.clone());
    crate::panels::debug_service::install(cx, session.debug.clone());
    if let Some(hooks) = crate::host::product_hooks(cx) {
        (hooks.install_panel_services)(cx, session);
    }
}

/// 按产品注入的运行时选项创建窗口运行时并装配面板服务。
pub fn create_runtime_for_product(
    cx: &mut App,
    application: Application,
    project: Project,
    root_to_scan: Option<PathBuf>,
    lsp_enabled: bool,
    restored_session: Option<WindowSession>,
) -> Entity<WorkspaceRuntime> {
    let options = runtime_options(cx);
    let runtime = create_runtime(
        cx,
        application,
        project,
        root_to_scan,
        lsp_enabled,
        restored_session,
        options,
    );
    let session = runtime.read(cx).session.clone();
    install_services(cx, &session);
    runtime
}

fn install_active_services(cx: &mut App, runtime: &Entity<WorkspaceRuntime>) {
    let session = runtime.read(cx).session.clone();
    install_services(cx, &session);
}

/// 启动装配：重置显式窗口运行时注册表，写入主运行时与待开窗口队列。
pub fn install_launch_runtimes(
    cx: &mut App,
    primary: Entity<WorkspaceRuntime>,
    pending: Vec<Entity<WorkspaceRuntime>>,
) {
    registry::reset_launch_runtimes(cx);
    let primary_handle = primary.read(cx).handle.clone();
    registry::set_primary_runtime(cx, &primary, primary_handle);
    for runtime in pending {
        let handle = runtime.read(cx).handle.clone();
        registry::queue_pending_runtime(cx, runtime, handle);
    }
    install_active_services(cx, &primary);
}

pub fn pending_window_count(cx: &App) -> usize {
    registry::pending_window_count(cx)
}

/// 队列一个运行时供下一个新建窗口消费。
pub fn queue_pending_runtime(cx: &mut App, runtime: Entity<WorkspaceRuntime>) {
    let handle = runtime.read(cx).handle.clone();
    registry::queue_pending_runtime(cx, runtime, handle);
}

/// 活动窗口（或主运行时）的工作区运行时实体。
pub fn active_runtime(cx: &App) -> Option<Entity<WorkspaceRuntime>> {
    registry::active_runtime::<WorkspaceRuntime>(cx)
}

pub fn runtime_for_handle(
    handle: gpui_kit::AnyWindowHandle,
    cx: &App,
) -> Option<Entity<WorkspaceRuntime>> {
    registry::runtime_for_handle::<WorkspaceRuntime>(cx, handle)
        .or_else(|| registry::active_runtime::<WorkspaceRuntime>(cx))
}

/// 当前窗口对应的运行时（严格按窗口句柄查表，辅助窗口回退活动运行时）。
pub fn runtime_for_window(window: &gpui_kit::Window, cx: &App) -> Option<Entity<WorkspaceRuntime>> {
    registry::runtime_for_window::<WorkspaceRuntime>(cx, window)
        .or_else(|| registry::active_runtime::<WorkspaceRuntime>(cx))
}

/// 活动窗口对应的工程（无活动窗口时取主运行时的工程）。
pub fn active_project(cx: &App) -> Option<Project> {
    active_handle(cx).map(|handle| handle.project())
}

/// 当前 GPUI 窗口在停靠布局真源中的显式窗口标识。
pub fn host_window_id(window: &gpui_kit::Window) -> HostWindowId {
    registry::host_window_id(window)
}

/// 窗口运行时的停靠布局键；未绑定窗口句柄的无头夹具落到显式 0 号槽。
pub fn layout_window_id(handle: &WorkspaceHandle) -> HostWindowId {
    handle.layout_window_id()
}

/// 按停靠布局/状态栏使用的显式窗口 id 查找运行时。
pub fn runtime_for_host_window_id(
    cx: &App,
    window: HostWindowId,
) -> Option<Entity<WorkspaceRuntime>> {
    registry::runtime_for_host_window_id::<WorkspaceRuntime>(cx, window)
        .or_else(|| registry::active_runtime::<WorkspaceRuntime>(cx))
}

/// 当前窗口对应运行时的共享上下文句柄。
pub fn handle_for_window(window: &gpui_kit::Window, cx: &App) -> Option<WorkspaceHandle> {
    registry::handle_for_window(cx, window)
}

/// 活动窗口的共享上下文句柄（无活动窗口时取主运行时句柄）。
pub fn active_handle(cx: &App) -> Option<WorkspaceHandle> {
    registry::active_handle::<WorkspaceRuntime>(cx)
}

fn host_id_of(window: &gpui_kit::Window) -> HostWindowId {
    HostWindowId::new(window.window_handle().window_id().as_u64())
}

/// 为新窗口取得运行时：启动恢复队列优先；其次复用尚未绑定窗口的主运行时；
/// 否则基于活动工程创建新的独立运行时（同工程多窗口共享 Project 文档）。
pub fn acquire_runtime_for_window(
    cx: &mut App,
    window: &gpui_kit::Window,
) -> Entity<WorkspaceRuntime> {
    let acquired = acquire_runtime_inner(cx);
    acquired
        .read(cx)
        .handle
        .set_host_window_id(host_id_of(window));
    acquired
}

fn acquire_runtime_inner(cx: &mut App) -> Entity<WorkspaceRuntime> {
    if let Some((runtime, _handle)) = registry::take_pending_runtime::<WorkspaceRuntime>(cx) {
        return runtime;
    }
    if let Some(primary) = registry::primary_runtime::<WorkspaceRuntime>(cx)
        && !registry::is_runtime_bound(cx, &primary)
    {
        return primary;
    }
    if let Some(primary) = active_runtime(cx) {
        let (application, project, root, lsp_enabled) = {
            let runtime = primary.read(cx);
            let project = runtime.project();
            let root = project.root().map(std::path::Path::to_path_buf);
            (runtime.application(), project, root, runtime.lsp_enabled)
        };
        return create_runtime_for_product(cx, application, project, root, lsp_enabled, None);
    }
    let application = crate::host::current_application(cx)
        .unwrap_or_else(|| Application::new(std::env::temp_dir().join("keyide-window-runtime")));
    let project = active_project(cx).unwrap_or_else(|| application.open_project("keyide"));
    let root = project.root().map(std::path::Path::to_path_buf);
    create_runtime_for_product(cx, application, project, root, false, None)
}

fn mark_active(cx: &App, runtime: &Entity<WorkspaceRuntime>) {
    let (application, window_id) = {
        let runtime = runtime.read(cx);
        (runtime.application(), runtime.handle.window_id())
    };
    crate::runtime::window_sessions::mark_active(&application, window_id);
}

/// 登记窗口 -> 运行时映射并设为当前活动运行时。
pub fn register_window(
    cx: &mut App,
    window: gpui_kit::AnyWindowHandle,
    runtime: &Entity<WorkspaceRuntime>,
) {
    let handle = runtime.read(cx).handle.clone();
    registry::register_window(cx, window, runtime, handle);
    install_active_services(cx, runtime);
    mark_active(cx, runtime);
}

/// 窗口获得焦点时：切换主运行时/活动窗口，并持久化活动窗口。
pub fn activate_window_runtime(
    cx: &mut App,
    window: gpui_kit::AnyWindowHandle,
    runtime: &Entity<WorkspaceRuntime>,
) {
    let handle = runtime.read(cx).handle.clone();
    let changed = registry::activate_window(cx, window, runtime, handle);
    if changed {
        install_active_services(cx, runtime);
    }
    mark_active(cx, runtime);
}

pub fn is_primary(cx: &App, runtime: &Entity<WorkspaceRuntime>) -> bool {
    registry::is_primary(cx, runtime)
}

/// 在指定窗口的活动上下文内执行 `f`，结束后恢复原活动窗口（面板工厂按窗口解析会话实体）。
pub fn with_window_context<R>(
    cx: &mut App,
    window: gpui_kit::AnyWindowHandle,
    f: impl FnOnce(&mut App) -> R,
) -> R {
    registry::with_active_window(cx, window, f)
}

/// 当前所有窗口运行时（窗口映射 + 主运行时 + 待开窗口队列，按实体去重）。
pub fn runtimes(cx: &App) -> Vec<Entity<WorkspaceRuntime>> {
    registry::runtimes::<WorkspaceRuntime>(cx)
}

/// 切换工程后，若旧工程已不被任何窗口/待恢复运行时使用则释放其工程作用域。
pub fn dispose_project_if_unused(
    cx: &mut App,
    old: &Project,
    switching: &Entity<WorkspaceRuntime>,
) {
    if old.is_disposed() {
        return;
    }
    let switching_id = switching.entity_id();
    let used = runtimes(cx).into_iter().any(|runtime| {
        runtime.entity_id() != switching_id && runtime.read(cx).project().id() == old.id()
    });
    if !used {
        old.dispose();
    }
}
