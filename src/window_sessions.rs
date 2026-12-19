//! 产品窗口会话适配层（INF-P2.1a/P2.1b）：把 GPUI 窗口绑定到平台 `WindowSessionService`。
//!
//! 平台服务保存逻辑窗口/工程/几何与恢复快照；本模块负责 GPUI 窗口几何读取、恢复尺寸、
//! 启动候选根目录与窗口/工程重绑。每窗口运行时（`WorkspaceRuntime`）携带自己的工程与
//! 恢复会话，多个窗口各自绑定独立逻辑窗口（不再清理其它窗口记录）。

use gpui_kit::{App, Entity, Pixels, Size, Window, px};
use keyide_platform::Application;
use keyide_platform::application::Project;
use keyide_platform::window_sessions::{WindowGeometry, WindowId};

use crate::workspace_runtime::WorkspaceRuntime;

pub(crate) struct WindowSessionBinding {
    pub window_id: WindowId,
    /// 旧会话保存的几何；存在时 Workspace 用其尺寸恢复窗口与默认布局分数。
    pub restored_geometry: Option<WindowGeometry>,
}

pub(crate) fn geometry_of(window: &Window) -> WindowGeometry {
    let bounds = window.bounds();
    WindowGeometry::new(
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    )
    .with_maximized(window.is_maximized())
}

/// 恢复尺寸按窗口最小尺寸下限夹取；无效几何返回 `None` 走默认尺寸。
pub(crate) fn restored_size(geometry: &WindowGeometry) -> Option<Size<Pixels>> {
    if !geometry.is_valid() {
        return None;
    }
    Some(Size {
        width: px(geometry.width.max(crate::app::MIN_WIDTH)),
        height: px(geometry.height.max(crate::app::MIN_HEIGHT)),
    })
}

/// 将当前窗口绑定到平台窗口会话：启动恢复的已保存会话沿用原逻辑窗口 id 与几何，
/// 否则新建逻辑窗口并写入当前几何。每个窗口独立绑定，不影响其它窗口记录。
pub(crate) fn attach_window(
    window: &mut Window,
    runtime: &Entity<WorkspaceRuntime>,
    cx: &mut App,
) -> Option<WindowSessionBinding> {
    let (application, project, restored) = {
        let runtime = runtime.read(cx);
        (
            runtime.application(),
            runtime.project(),
            runtime.restored_session.clone(),
        )
    };
    let sessions = application.window_sessions();
    let (window_id, restored_geometry) = match restored {
        Some(saved) => {
            let restored_geometry = saved.geometry;
            let window_id = sessions.reopen_window(saved.window_id, &project, None);
            (window_id, restored_geometry)
        }
        None => {
            let window_id = sessions.open_window(&project, Some(geometry_of(window)));
            (window_id, None)
        }
    };
    runtime.read(cx).handle.set_window_id(window_id);
    Some(WindowSessionBinding {
        window_id,
        restored_geometry,
    })
}

pub(crate) fn mark_active(cx: &mut App, runtime: &Entity<WorkspaceRuntime>) {
    let (application, window_id) = {
        let runtime = runtime.read(cx);
        (runtime.application(), runtime.handle.window_id())
    };
    if let Some(window_id) = window_id {
        application.window_sessions().set_active(window_id);
    }
}

pub(crate) fn update_geometry(application: &Application, window_id: WindowId, window: &Window) {
    application
        .window_sessions()
        .update_geometry(window_id, geometry_of(window));
}

/// 单窗口内切换工程后重绑当前窗口会话并写入当前几何（其它窗口记录保持不变）。
pub(crate) fn rebind_project(
    window_id: Option<WindowId>,
    application: &Application,
    project: &Project,
    window: &Window,
) {
    let Some(window_id) = window_id else {
        return;
    };
    let sessions = application.window_sessions();
    sessions.bind_project(window_id, project);
    sessions.update_geometry(window_id, geometry_of(window));
}

pub(crate) fn persist(application: &Application) {
    if let Err(error) = application.window_sessions().persist() {
        crate::debug_log::error(format!("保存窗口会话失败: {error}"));
    }
}

/// 启动时从已保存会话读取活动窗口的工程根（其次最后一个有根的窗口）。
pub(crate) fn saved_active_project_root(application: &Application) -> Option<std::path::PathBuf> {
    let sessions = application.window_sessions();
    sessions
        .active_session()
        .and_then(|session| session.project_root)
        .or_else(|| {
            sessions
                .windows()
                .into_iter()
                .rev()
                .find_map(|session| session.project_root)
        })
}
