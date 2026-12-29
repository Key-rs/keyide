//! 每窗口独立工作区运行时组合根（F-8.2 起核心实现位于 `keyide_ui::api::runtime::workspace`）。
//!
//! 窗口句柄与显式注册表在 `keyide_ui::api::runtime::window`；本模块只注入产品语言包/调试默认
//! 适配器选项、装配根包面板数据服务并提供窗口查询薄封装。

use std::path::PathBuf;

use gpui_kit::{AnyWindowHandle, App, Entity};
use keyide_platform::application::{Application, Project};
use keyide_platform::ui::host::HostWindowId;
use keyide_platform::window_sessions::WindowSession;
use keyide_ui::api::runtime::window as registry;

#[allow(unused_imports)]
pub use keyide_ui::api::runtime::workspace::{WorkspaceHandle, WorkspaceRuntime, WorkspaceSession};

fn runtime_options() -> keyide_ui::api::runtime::workspace::WorkspaceRuntimeOptions {
    keyide_ui::api::runtime::workspace::WorkspaceRuntimeOptions {
        language: crate::language::runtime::product_options(),
        debug_default_adapter: crate::debug::default_debug_adapter_config(),
        debug_adapter_command_env: Some("KEYIDE_DAP_SERVER"),
    }
}

/// 创建一套独立窗口运行时（注入产品选项并装配根包面板数据服务）。
pub fn create_runtime(
    cx: &mut App,
    application: Application,
    project: Project,
    root_to_scan: Option<PathBuf>,
    lsp_enabled: bool,
    restored_session: Option<WindowSession>,
) -> Entity<WorkspaceRuntime> {
    let runtime = keyide_ui::api::runtime::workspace::create_runtime(
        cx,
        application,
        project,
        root_to_scan,
        lsp_enabled,
        restored_session,
        runtime_options(),
    );
    let session = runtime.read(cx).session.clone();
    let project = runtime.read(cx).project();
    crate::workspace_session::install_services(cx, &session, &project);
    runtime
}

fn install_active_services(cx: &mut App, runtime: &Entity<WorkspaceRuntime>) {
    let session = runtime.read(cx).session.clone();
    let project = runtime.read(cx).project();
    crate::workspace_session::install_services(cx, &session, &project);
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

/// 队列一个运行时供下一个新建窗口消费（多窗口运行时动态打开新工程/测试入口）。
#[allow(dead_code)]
pub fn queue_pending_runtime(cx: &mut App, runtime: Entity<WorkspaceRuntime>) {
    let handle = runtime.read(cx).handle.clone();
    registry::queue_pending_runtime(cx, runtime, handle);
}

/// 活动窗口（或主运行时）的工作区运行时实体。
pub fn active_runtime(cx: &App) -> Option<Entity<WorkspaceRuntime>> {
    registry::active_runtime::<WorkspaceRuntime>(cx)
}

pub fn runtime_for_handle(handle: AnyWindowHandle, cx: &App) -> Option<Entity<WorkspaceRuntime>> {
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

/// 当前 gpui 窗口在停靠布局真源中的显式窗口标识。
#[allow(dead_code)]
pub fn host_window_id(window: &gpui_kit::Window) -> HostWindowId {
    registry::host_window_id(window)
}

/// 窗口运行时的停靠布局键；未绑定窗口句柄的无头夹具落到显式的 0 号槽。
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

/// 当前窗口对应运行时的共享上下文句柄（面板/竖条读取本窗口布局与会话实体）。
#[allow(dead_code)]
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
        return create_runtime(cx, application, project, root, lsp_enabled, None);
    }
    let application = keyide_ui::api::host::current_application(cx)
        .unwrap_or_else(|| Application::new(std::env::temp_dir().join("keyide-window-runtime")));
    let project = active_project(cx).unwrap_or_else(|| application.open_project("keyide"));
    let root = project.root().map(std::path::Path::to_path_buf);
    create_runtime(cx, application, project, root, false, None)
}

fn mark_active(cx: &App, runtime: &Entity<WorkspaceRuntime>) {
    let (application, window_id) = {
        let runtime = runtime.read(cx);
        (runtime.application(), runtime.handle.window_id())
    };
    keyide_ui::api::runtime::window_sessions::mark_active(&application, window_id);
}

/// 登记窗口 -> 运行时映射并设为当前活动运行时。
pub fn register_window(cx: &mut App, window: AnyWindowHandle, runtime: &Entity<WorkspaceRuntime>) {
    let handle = runtime.read(cx).handle.clone();
    registry::register_window(cx, window, runtime, handle);
    install_active_services(cx, runtime);
    mark_active(cx, runtime);
}

/// 窗口获得焦点时：切换主运行时/活动窗口，并持久化活动窗口。
pub fn activate_window_runtime(
    cx: &mut App,
    window: AnyWindowHandle,
    runtime: &Entity<WorkspaceRuntime>,
) {
    let handle = runtime.read(cx).handle.clone();
    let changed = registry::activate_window(cx, window, runtime, handle);
    if changed {
        install_active_services(cx, runtime);
    }
    mark_active(cx, runtime);
}

#[allow(dead_code)]
pub fn is_primary(cx: &App, runtime: &Entity<WorkspaceRuntime>) -> bool {
    registry::is_primary(cx, runtime)
}

/// 在指定窗口的活动上下文内执行 `f`，结束后恢复原活动窗口（面板工厂按窗口解析会话实体）。
pub fn with_window_context<R>(
    cx: &mut App,
    window: AnyWindowHandle,
    f: impl FnOnce(&mut App) -> R,
) -> R {
    registry::with_active_window(cx, window, f)
}

/// 当前所有窗口运行时（窗口映射 + 主运行时 + 待开窗口队列，按实体去重；诊断/测试查询入口）。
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
