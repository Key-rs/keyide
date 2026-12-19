//! 每窗口独立工作区运行时（INF-P2.1b）：一个窗口拥有自己的工程作用域与会话实体。
//!
//! `WorkspaceHandle` 是窗口运行时的轻量共享上下文（Application + 当前 Project + 窗口会话 id），
//! 会话实体/动作持有它读取自己窗口的工程与状态目录；应用级服务（设置 schema、插件、主题、
//! i18n、通知、日志、任务服务）仍由同一个 `Application` 共享。`WorkspaceRuntime` Entity
//! 持有一整套窗口会话 Entity（编辑器/文件树/索引/语言/导入/构建/运行/调试/VCS/测试/
//! 终端/任务状态/通知），互不串状态。窗口句柄到运行时的映射保存在 GPUI Global 中；
//! 兼容层同时把最近活动运行时镜像进旧的 `KernelState`/`WorkspaceSession` 全局，供尚未
//! 迁移到显式句柄的辅助窗口/测试使用。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, BorrowAppContext as _, Context, Entity, Global,
    WindowId as GpuiWindowId,
};
use keyide_platform::application::{Application, Project};
use keyide_platform::ui::host::HostWindowId;
use keyide_platform::window_sessions::{WindowId, WindowSession};

use crate::build_runtime::BuildRuntime;
use crate::debug::DebugRuntime;
use crate::editor_session::EditorSession;
use crate::file_tree::FileTreeState;
use crate::index_runtime::IndexRuntime;
use crate::language::runtime::LanguageRuntime;
use crate::notifications::NotificationRuntime;
use crate::project_import::ProjectImportState;
use crate::run::RunRuntime;
use crate::task_status::TaskStatusRuntime;
use crate::terminal_runtime::TerminalRuntime;
use crate::test_runtime::TestRuntime;
use crate::vcs::VcsRuntime;
use crate::workspace_session::WorkspaceSession;

struct WorkspaceHandleInner {
    application: Application,
    project: RefCell<Project>,
    window_id: RefCell<Option<WindowId>>,
    /// 本窗口在停靠布局真源（`keyide_ui::tool_windows::dock`）里的显式窗口标识。
    host_window_id: RefCell<Option<HostWindowId>>,
}

/// 窗口运行时上下文句柄：同一窗口内的会话实体/面板共享，切换工程时原地更新 Project。
#[derive(Clone)]
pub struct WorkspaceHandle {
    inner: Rc<WorkspaceHandleInner>,
}

impl WorkspaceHandle {
    fn new(application: Application, project: Project) -> Self {
        Self {
            inner: Rc::new(WorkspaceHandleInner {
                application,
                project: RefCell::new(project),
                window_id: RefCell::new(None),
                host_window_id: RefCell::new(None),
            }),
        }
    }

    pub fn application(&self) -> Application {
        self.inner.application.clone()
    }

    pub fn project(&self) -> Project {
        self.inner.project.borrow().clone()
    }

    pub fn window_id(&self) -> Option<WindowId> {
        *self.inner.window_id.borrow()
    }

    pub fn set_window_id(&self, window_id: WindowId) {
        *self.inner.window_id.borrow_mut() = Some(window_id);
    }

    fn set_project(&self, project: Project) {
        *self.inner.project.borrow_mut() = project;
    }

    pub fn set_host_window_id(&self, host_window_id: HostWindowId) {
        *self.inner.host_window_id.borrow_mut() = Some(host_window_id);
    }

    pub fn host_window_id(&self) -> Option<HostWindowId> {
        *self.inner.host_window_id.borrow()
    }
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
        self.handle.set_project(project.clone());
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
) -> Entity<WorkspaceRuntime> {
    // 部分实体构造期读取应用内核服务（TaskStatusRuntime 等）；先在兼容全局放置同一应用。
    crate::kernel::install(cx, application.clone(), project.clone());
    let notifications_service = (*application.notifications()).clone();
    cx.new(|cx| {
        let handle = WorkspaceHandle::new(application.clone(), project.clone());
        let editor = cx.new(|cx| EditorSession::new_with_handle(Some(handle.clone()), cx));
        let tree = cx.new(|cx| FileTreeState::new_with_handle(Some(handle.clone()), cx));
        let language = cx.new(|cx| {
            LanguageRuntime::new_with_handle(Some(handle.clone()), editor.clone(), lsp_enabled, cx)
        });
        let import = cx.new(|cx| ProjectImportState::new_with_handle(Some(handle.clone()), cx));
        import.update(cx, |import, _| {
            import.bind_consumers(tree.clone(), language.clone());
        });
        let index = cx.new(IndexRuntime::new);
        let build = cx.new(BuildRuntime::new);
        let run = cx.new(RunRuntime::new);
        let debug = cx.new(DebugRuntime::new);
        let vcs = cx.new(VcsRuntime::new);
        let tests = cx.new(|cx| TestRuntime::new_with_run(Some(run.clone()), cx));
        let terminal = cx.new(TerminalRuntime::new);
        let task_status = cx.new(TaskStatusRuntime::new);
        let notifications = cx.new(|cx| NotificationRuntime::new(notifications_service, cx));
        editor.update(cx, |editor, _| editor.set_language(language.clone()));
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

#[derive(Default)]
struct RuntimeMap {
    by_window: HashMap<AnyWindowHandle, Entity<WorkspaceRuntime>>,
    primary: Option<Entity<WorkspaceRuntime>>,
    active_window: Option<AnyWindowHandle>,
    pending: VecDeque<Entity<WorkspaceRuntime>>,
    closed_hook_installed: bool,
}

impl Global for RuntimeMap {}

fn update_runtime_map<R>(cx: &mut App, f: impl FnOnce(&mut RuntimeMap) -> R) -> R {
    if cx.try_global::<RuntimeMap>().is_none() {
        cx.set_global(RuntimeMap::default());
    }
    cx.update_global::<RuntimeMap, _>(|map, _| f(map))
}

fn read_runtime_map<R>(cx: &App, f: impl FnOnce(&RuntimeMap) -> R) -> Option<R> {
    cx.try_global::<RuntimeMap>().map(f)
}

/// 把运行时镜像到旧的 `KernelState`/`WorkspaceSession` 全局（兼容辅助窗口与测试）。
pub fn install_compat(cx: &mut App, runtime: &Entity<WorkspaceRuntime>) {
    let (application, project, session) = {
        let runtime = runtime.read(cx);
        (
            runtime.application(),
            runtime.project(),
            runtime.session.clone(),
        )
    };
    crate::kernel::install(cx, application, project);
    crate::workspace_session::install(cx, session);
}

/// 启动装配：设置本次启动的待开窗口队列、主运行时并安装兼容全局。
pub fn install_launch_runtimes(
    cx: &mut App,
    primary: Entity<WorkspaceRuntime>,
    pending: Vec<Entity<WorkspaceRuntime>>,
) {
    update_runtime_map(cx, |map| {
        map.by_window.clear();
        map.active_window = None;
        map.pending = pending.into_iter().collect();
        map.primary = Some(primary.clone());
    });
    install_compat(cx, &primary);
}

pub fn pending_window_count(cx: &App) -> usize {
    read_runtime_map(cx, |map| map.pending.len()).unwrap_or(0)
}

fn take_pending_runtime(cx: &mut App) -> Option<Entity<WorkspaceRuntime>> {
    update_runtime_map(cx, |map| map.pending.pop_front())
}

/// 队列一个运行时供下一个新建窗口消费（多窗口运行时动态打开新工程/测试入口）。
#[allow(dead_code)]
pub fn queue_pending_runtime(cx: &mut App, runtime: Entity<WorkspaceRuntime>) {
    update_runtime_map(cx, |map| map.pending.push_back(runtime));
}

pub fn current_runtime(cx: &App) -> Option<Entity<WorkspaceRuntime>> {
    read_runtime_map(cx, |map| map.primary.clone()).flatten()
}

pub fn runtime_for_handle(handle: AnyWindowHandle, cx: &App) -> Option<Entity<WorkspaceRuntime>> {
    read_runtime_map(cx, |map| {
        map.by_window
            .get(&handle)
            .cloned()
            .or_else(|| map.primary.clone())
    })
    .flatten()
}

/// 当前窗口对应的运行时（按窗口句柄查表，回退到主运行时）。
pub fn runtime_for_window(window: &gpui_kit::Window, cx: &App) -> Option<Entity<WorkspaceRuntime>> {
    runtime_for_handle(window.window_handle(), cx)
}

/// 当前 gpui 窗口在停靠布局真源中的显式窗口标识。
pub fn host_window_id(window: &gpui_kit::Window) -> HostWindowId {
    HostWindowId::new(window.window_handle().window_id().as_u64())
}

/// 窗口运行时的停靠布局键；未绑定窗口句柄的无头夹具落到显式的 0 号槽。
pub fn layout_window_id(handle: &WorkspaceHandle) -> HostWindowId {
    handle
        .host_window_id()
        .unwrap_or_else(|| HostWindowId::new(0))
}

/// 按停靠布局/状态栏使用的显式窗口 id 查找运行时（匹配 GPUI 窗口 id）。
pub fn runtime_for_host_window_id(
    cx: &App,
    window: HostWindowId,
) -> Option<Entity<WorkspaceRuntime>> {
    read_runtime_map(cx, |map| {
        map.by_window
            .iter()
            .find(|(handle, _)| handle.window_id().as_u64() == window.value())
            .map(|(_, runtime)| runtime.clone())
            .or_else(|| map.primary.clone())
    })
    .flatten()
}

/// 当前窗口对应运行时的共享上下文句柄（面板/竖条读取本窗口布局与会话实体）。
#[allow(dead_code)]
pub fn handle_for_window(window: &gpui_kit::Window, cx: &App) -> Option<WorkspaceHandle> {
    let handle = runtime_for_window(window, cx).map(|runtime| runtime.read(cx).handle.clone())?;
    handle.set_host_window_id(host_window_id(window));
    Some(handle)
}

/// 当前活动运行时的共享上下文句柄；无运行时映射时从兼容内核全局兜底。
pub fn current_handle(cx: &App) -> Option<WorkspaceHandle> {
    if let Some(runtime) = current_runtime(cx) {
        return Some(runtime.read(cx).handle.clone());
    }
    crate::kernel::try_state(cx)
        .map(|state| WorkspaceHandle::new(state.application.clone(), state.project.clone()))
}

fn is_runtime_bound(cx: &App, runtime: &Entity<WorkspaceRuntime>) -> bool {
    let id = runtime.entity_id();
    read_runtime_map(cx, |map| {
        map.by_window
            .values()
            .any(|mapped| mapped.entity_id() == id)
    })
    .unwrap_or(false)
}

/// 为新窗口取得运行时：启动恢复队列优先；其次复用尚未绑定窗口的主运行时；
/// 否则基于当前工程创建新的独立运行时（同工程多窗口共享 Project 文档）。
pub fn acquire_runtime_for_window(
    cx: &mut App,
    window: &gpui_kit::Window,
) -> Entity<WorkspaceRuntime> {
    let acquired = acquire_runtime_inner(cx);
    acquired
        .read(cx)
        .handle
        .set_host_window_id(HostWindowId::new(
            window.window_handle().window_id().as_u64(),
        ));
    acquired
}

fn acquire_runtime_inner(cx: &mut App) -> Entity<WorkspaceRuntime> {
    if let Some(runtime) = take_pending_runtime(cx) {
        return runtime;
    }
    if let Some(primary) = current_runtime(cx)
        && !is_runtime_bound(cx, &primary)
    {
        return primary;
    }
    if let Some(primary) = current_runtime(cx) {
        let (application, project, root, lsp_enabled) = {
            let runtime = primary.read(cx);
            let project = runtime.project();
            let root = project.root().map(Path::to_path_buf);
            (runtime.application(), project, root, runtime.lsp_enabled)
        };
        return create_runtime(cx, application, project, root, lsp_enabled, None);
    }
    let application = crate::kernel::application(cx)
        .cloned()
        .unwrap_or_else(|| Application::new(std::env::temp_dir().join("keyide-window-runtime")));
    let project = crate::kernel::project(cx)
        .cloned()
        .unwrap_or_else(|| application.open_project("keyide"));
    let root = project.root().map(Path::to_path_buf);
    create_runtime(cx, application, project, root, false, None)
}

fn install_closed_hook(cx: &mut App) {
    let install = update_runtime_map(cx, |map| {
        if map.closed_hook_installed {
            false
        } else {
            map.closed_hook_installed = true;
            true
        }
    });
    if install {
        cx.on_window_closed(handle_window_closed).detach();
    }
}

fn handle_window_closed(cx: &mut App, window_id: GpuiWindowId) {
    let next_primary = update_runtime_map(cx, |map| -> Option<Entity<WorkspaceRuntime>> {
        let closing: Vec<AnyWindowHandle> = map
            .by_window
            .keys()
            .filter(|handle| handle.window_id() == window_id)
            .cloned()
            .collect();
        let mut closed_primary = false;
        for handle in closing {
            if let Some(runtime) = map.by_window.remove(&handle)
                && map
                    .primary
                    .as_ref()
                    .is_some_and(|primary| primary.entity_id() == runtime.entity_id())
            {
                closed_primary = true;
            }
        }
        if !closed_primary {
            return None;
        }
        let next = map
            .active_window
            .and_then(|handle| map.by_window.get(&handle).cloned())
            .or_else(|| map.by_window.values().next().cloned());
        let next = next?;
        map.active_window = map
            .by_window
            .iter()
            .find(|(_, runtime)| runtime.entity_id() == next.entity_id())
            .map(|(handle, _)| *handle);
        map.primary = Some(next.clone());
        Some(next)
    });
    if let Some(next) = next_primary {
        install_compat(cx, &next);
    }
}

/// 登记窗口 -> 运行时映射并设为当前活动运行时（镜像兼容全局与窗口活动会话）。
pub fn register_window(cx: &mut App, window: AnyWindowHandle, runtime: &Entity<WorkspaceRuntime>) {
    runtime
        .read(cx)
        .handle
        .set_host_window_id(HostWindowId::new(window.window_id().as_u64()));
    update_runtime_map(cx, |map| {
        map.by_window.insert(window, runtime.clone());
        map.primary = Some(runtime.clone());
        map.active_window = Some(window);
    });
    install_compat(cx, runtime);
    crate::window_sessions::mark_active(cx, runtime);
    install_closed_hook(cx);
}

/// 窗口获得焦点时：切换主运行时/兼容镜像，并持久化活动窗口。
pub fn activate_window_runtime(
    cx: &mut App,
    window: AnyWindowHandle,
    runtime: &Entity<WorkspaceRuntime>,
) {
    let changed = update_runtime_map(cx, |map| {
        map.by_window.insert(window, runtime.clone());
        map.active_window = Some(window);
        let changed = map
            .primary
            .as_ref()
            .is_none_or(|primary| primary.entity_id() != runtime.entity_id());
        map.primary = Some(runtime.clone());
        changed
    });
    if changed {
        install_compat(cx, runtime);
    }
    crate::window_sessions::mark_active(cx, runtime);
}

pub fn is_primary(cx: &App, runtime: &Entity<WorkspaceRuntime>) -> bool {
    read_runtime_map(cx, |map| {
        map.primary
            .as_ref()
            .is_some_and(|primary| primary.entity_id() == runtime.entity_id())
    })
    .unwrap_or(false)
}

/// 在窗口对应的兼容全局上下文中执行 `f`，结束后恢复原兼容运行时。
/// 用于面板工厂等仍通过旧全局读取会话实体的构造入口。
pub fn with_window_compat<R>(
    cx: &mut App,
    window: AnyWindowHandle,
    f: impl FnOnce(&mut App) -> R,
) -> R {
    let Some(runtime) = runtime_for_handle(window, cx) else {
        return f(cx);
    };
    let previous = current_runtime(cx);
    install_compat(cx, &runtime);
    let result = f(cx);
    if let Some(previous) = previous
        && previous.entity_id() != runtime.entity_id()
    {
        install_compat(cx, &previous);
    }
    result
}

/// 当前所有窗口运行时（窗口映射 + 主运行时 + 待开窗口队列，按实体去重；诊断/测试查询入口）。
pub fn runtimes(cx: &App) -> Vec<Entity<WorkspaceRuntime>> {
    let Some(candidates) = read_runtime_map(cx, |map| {
        let mut runtimes = Vec::new();
        runtimes.extend(map.by_window.values().cloned());
        runtimes.extend(map.primary.iter().cloned());
        runtimes.extend(map.pending.iter().cloned());
        runtimes
    }) else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for runtime in candidates {
        let id = runtime.entity_id();
        if !seen
            .iter()
            .any(|existing: &Entity<WorkspaceRuntime>| existing.entity_id() == id)
        {
            seen.push(runtime);
        }
    }
    seen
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
