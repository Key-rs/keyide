//! 产品窗口会话适配层（INF-P2.1a）：把 GPUI 窗口绑定到平台 `WindowSessionService`。
//!
//! 平台服务保存逻辑窗口/工程/几何与恢复快照；本模块负责 GPUI 窗口几何读取、恢复尺寸、
//! 启动候选根目录与窗口/工程重绑。当前阶段产品仍是单活动工作区窗口，一次只绑定一个
//! 逻辑窗口（按工程匹配旧会话恢复其 id/几何，否则新建），为后续多窗口运行时保留契约。

use gpui_kit::{App, Pixels, Size, Window, px};
use keyide_platform::Application;
use keyide_platform::window_sessions::{WindowGeometry, WindowId};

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

/// 将当前窗口绑定到平台窗口会话：优先复用同工程/同根的已保存窗口（保留 id 与几何），
/// 否则新建；产品单窗口阶段同时清理其它旧记录（多窗口运行时改为逐条恢复）。
pub(crate) fn attach_window(window: &mut Window, cx: &mut App) -> Option<WindowSessionBinding> {
    let application = crate::kernel::application(cx)?.clone();
    let project = crate::kernel::project(cx)?.clone();
    let sessions = application.window_sessions();
    let active = sessions.active_window();
    let project_id = project.id();
    let project_root = project.root().map(std::path::Path::to_path_buf);
    let saved = sessions
        .windows()
        .into_iter()
        .filter(|session| {
            session.project_id == Some(project_id) && session.project_root == project_root
        })
        .max_by_key(|session| active == Some(session.window_id));
    let binding = if let Some(saved) = saved {
        let restored_geometry = saved.geometry;
        let window_id = sessions.reopen_window(saved.window_id, &project, None);
        WindowSessionBinding {
            window_id,
            restored_geometry,
        }
    } else {
        let window_id = sessions.open_window(&project, Some(geometry_of(window)));
        WindowSessionBinding {
            window_id,
            restored_geometry: None,
        }
    };
    sessions.close_other_windows(binding.window_id);
    Some(binding)
}

pub(crate) fn update_geometry(window_id: WindowId, window: &Window, cx: &mut App) {
    let Some(application) = crate::kernel::application(cx) else {
        return;
    };
    application
        .window_sessions()
        .update_geometry(window_id, geometry_of(window));
}

/// 单窗口内切换工程后重绑当前窗口会话并写入当前几何。
pub(crate) fn rebind_project(window_id: Option<WindowId>, window: &Window, cx: &mut App) {
    let (Some(window_id), Some(application), Some(project)) = (
        window_id,
        crate::kernel::application(cx),
        crate::kernel::project(cx),
    ) else {
        return;
    };
    let sessions = application.window_sessions();
    sessions.bind_project(window_id, project);
    sessions.update_geometry(window_id, geometry_of(window));
}

pub(crate) fn persist(cx: &mut App) {
    let Some(application) = crate::kernel::application(cx) else {
        return;
    };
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
