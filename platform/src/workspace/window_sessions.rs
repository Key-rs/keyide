//! 多工程/多窗口会话注册表（INF-P2.1a）。
//!
//! `WindowSessionService` 是应用级服务：记录每个逻辑窗口绑定的工程（稳定 `ProjectId` 与根路径）
//! 和窗口几何/激活状态，并原子持久化到 `config/window-sessions.json`。它只保存中性数据，
//! 不认识 GPUI 窗口或产品布局；窗口句柄 <-> 逻辑窗口 id 的映射由产品壳维护。
//!
//! 产品单窗口阶段先用它恢复活动窗口的工程、尺寸与（按工程状态目录落盘的）布局；后续
//! 多窗口运行时可直接按 `windows()` 逐条恢复全部窗口。每个工程自身的设置、文档、索引、
//! 布局仍落在 `config/projects/<ProjectId>/`，因此两个工程天然互不串状态。

use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::application::{Application, Project, ProjectId};
use crate::logging::now_ms;

pub const WINDOW_SESSIONS_FILE: &str = "window-sessions.json";
pub const WINDOW_SESSIONS_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WindowId(u64);

impl WindowId {
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for WindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "window-{}", self.0)
    }
}

/// 窗口几何（逻辑像素/客户区尺寸 + 最大化标记）；位置持久化供诊断与多窗口恢复使用。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

impl WindowGeometry {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            maximized: false,
        }
    }

    pub const fn with_maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    /// 有限且尺寸为正的几何才可写入会话。
    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width >= 320.0
            && self.height >= 240.0
    }
}

/// 一个逻辑窗口的持久化会话：绑定的工程与窗口几何。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowSession {
    pub window_id: WindowId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub project_root: Option<PathBuf>,
    pub project_name: String,
    pub title: String,
    #[serde(default)]
    pub geometry: Option<WindowGeometry>,
}

impl WindowSession {
    pub fn project_id(&self) -> Option<ProjectId> {
        self.project_id
    }

    pub fn project_root(&self) -> Option<&Path> {
        self.project_root.as_deref()
    }
}

/// 会话持久化信封（`schema_version` + 活动窗口 + 窗口列表）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct WindowSessionsFile {
    schema_version: u32,
    #[serde(default)]
    active_window: Option<WindowId>,
    #[serde(default)]
    windows: Vec<WindowSession>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowSessionError {
    Io { path: PathBuf, message: String },
    Serialize(String),
    InvalidGeometry,
}

impl fmt::Display for WindowSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "窗口会话存储 IO 失败 {}: {message}", path.display())
            }
            Self::Serialize(message) => write!(f, "窗口会话序列化失败: {message}"),
            Self::InvalidGeometry => f.write_str("窗口几何无效（需有限坐标且宽高至少 320×240）"),
        }
    }
}

impl std::error::Error for WindowSessionError {}

struct WindowSessionsState {
    windows: Vec<WindowSession>,
    active_window: Option<WindowId>,
    next_id: u64,
    load_error: Option<String>,
    last_error: Option<String>,
}

/// 应用级窗口会话服务；所有变更即时尝试落盘，失败记入 `last_error` 不丢弃内存状态。
pub struct WindowSessionService {
    config_dir: PathBuf,
    state: RefCell<WindowSessionsState>,
}

impl fmt::Debug for WindowSessionService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.borrow();
        f.debug_struct("WindowSessionService")
            .field("config_dir", &self.config_dir)
            .field("windows", &state.windows.len())
            .field("active_window", &state.active_window)
            .field("last_error", &state.last_error)
            .finish()
    }
}

impl WindowSessionService {
    pub fn new(config_dir: impl AsRef<Path>) -> Self {
        let config_dir = config_dir.as_ref().to_path_buf();
        let path = config_dir.join(WINDOW_SESSIONS_FILE);
        let mut load_error = None;
        let (windows, active_window) = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<WindowSessionsFile>(&text) {
                Ok(file) if file.schema_version == WINDOW_SESSIONS_SCHEMA_VERSION => {
                    (file.windows, file.active_window)
                }
                Ok(file) => {
                    load_error = Some(format!(
                        "窗口会话 schema 版本不符（磁盘 v{}，当前 v{}），已退回空会话",
                        file.schema_version, WINDOW_SESSIONS_SCHEMA_VERSION
                    ));
                    (Vec::new(), None)
                }
                Err(error) => {
                    load_error = Some(format!("窗口会话 JSON 损坏，已退回空会话: {error}"));
                    (Vec::new(), None)
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(error) => {
                load_error = Some(format!("读取窗口会话失败，已退回空会话: {error}"));
                (Vec::new(), None)
            }
        };
        // 清洗重复 id/无效几何；保留首次出现的窗口顺序。
        let mut cleaned: Vec<WindowSession> = Vec::new();
        for mut session in windows {
            if cleaned
                .iter()
                .any(|existing| existing.window_id == session.window_id)
            {
                continue;
            }
            if session
                .geometry
                .is_some_and(|geometry| !geometry.is_valid())
            {
                session.geometry = None;
            }
            cleaned.push(session);
        }
        let active_window =
            active_window.filter(|id| cleaned.iter().any(|session| session.window_id == *id));
        let next_id = cleaned
            .iter()
            .map(|session| session.window_id.value())
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        Self {
            config_dir,
            state: RefCell::new(WindowSessionsState {
                windows: cleaned,
                active_window,
                next_id,
                load_error,
                last_error: None,
            }),
        }
    }

    pub fn file_path(&self) -> PathBuf {
        self.config_dir.join(WINDOW_SESSIONS_FILE)
    }

    pub fn load_error(&self) -> Option<String> {
        self.state.borrow().load_error.clone()
    }

    pub fn last_error(&self) -> Option<String> {
        self.state.borrow().last_error.clone()
    }

    pub fn windows(&self) -> Vec<WindowSession> {
        self.state.borrow().windows.clone()
    }

    pub fn window_count(&self) -> usize {
        self.state.borrow().windows.len()
    }

    pub fn window(&self, id: WindowId) -> Option<WindowSession> {
        self.state
            .borrow()
            .windows
            .iter()
            .find(|session| session.window_id == id)
            .cloned()
    }

    pub fn active_window(&self) -> Option<WindowId> {
        self.state.borrow().active_window
    }

    pub fn active_session(&self) -> Option<WindowSession> {
        let state = self.state.borrow();
        let active = state.active_window?;
        state
            .windows
            .iter()
            .find(|session| session.window_id == active)
            .cloned()
    }

    pub fn windows_for_project(&self, project_id: ProjectId) -> Vec<WindowSession> {
        self.state
            .borrow()
            .windows
            .iter()
            .filter(|session| session.project_id == Some(project_id))
            .cloned()
            .collect()
    }

    /// 新建一个逻辑窗口并绑定到工程；活动窗口切换到此窗口。
    pub fn open_window(&self, project: &Project, geometry: Option<WindowGeometry>) -> WindowId {
        let geometry = geometry.filter(WindowGeometry::is_valid);
        self.open_session(|id| session_for(id, project, geometry))
    }

    /// 分配没有绑定工程的首页窗口。
    pub fn open_home(&self, title: &str) -> WindowId {
        self.open_session(|window_id| WindowSession {
            window_id,
            project_id: None,
            project_root: None,
            project_name: String::new(),
            title: title.to_string(),
            geometry: None,
        })
    }

    fn open_session(&self, create: impl FnOnce(WindowId) -> WindowSession) -> WindowId {
        let id = {
            let mut state = self.state.borrow_mut();
            let id = WindowId(state.next_id);
            state.next_id = state.next_id.saturating_add(1);
            state.windows.push(create(id));
            state.active_window = Some(id);
            id
        };
        self.persist_best_effort();
        id
    }

    /// 以指定逻辑窗口 id 恢复/重绑工程（重启恢复沿用旧 id，保留顺序）；不存在则按该 id 插入。
    /// `geometry == None` 时保留已保存的几何，避免启动瞬间的临时窗口尺寸覆盖存档。
    pub fn reopen_window(
        &self,
        window_id: WindowId,
        project: &Project,
        geometry: Option<WindowGeometry>,
    ) -> WindowId {
        let geometry = geometry.filter(WindowGeometry::is_valid);
        {
            let mut state = self.state.borrow_mut();
            if let Some(existing) = state
                .windows
                .iter_mut()
                .find(|session| session.window_id == window_id)
            {
                if geometry.is_some() {
                    existing.geometry = geometry;
                }
                existing.project_id = Some(project.id());
                existing.project_root = project.root().map(Path::to_path_buf);
                existing.project_name = project.name().to_string();
                existing.title = project.name().to_string();
            } else {
                state
                    .windows
                    .push(session_for(window_id, project, geometry));
            }
            state.next_id = state.next_id.max(window_id.value().saturating_add(1));
            state.active_window = Some(window_id);
        }
        self.persist_best_effort();
        window_id
    }

    /// 更新窗口绑定的工程（例如单窗口内切换文件夹工程）。
    pub fn bind_project(&self, id: WindowId, project: &Project) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(session) = state
            .windows
            .iter_mut()
            .find(|session| session.window_id == id)
        else {
            return false;
        };
        session.project_id = Some(project.id());
        session.project_root = project.root().map(Path::to_path_buf);
        session.project_name = project.name().to_string();
        session.title = project.name().to_string();
        drop(state);
        self.persist_best_effort();
        true
    }

    /// 保留逻辑窗口及其几何，但不再将已明确关闭的工程加入下次启动恢复。
    pub fn show_home(&self, id: WindowId, title: &str) {
        let mut state = self.state.borrow_mut();
        if let Some(session) = state.windows.iter_mut().find(|entry| entry.window_id == id) {
            session.project_id = None;
            session.project_root = None;
            session.project_name.clear();
            session.title = title.to_string();
            state.active_window = Some(id);
            drop(state);
            self.persist_best_effort();
        }
    }

    pub fn update_title(&self, id: WindowId, title: impl Into<String>) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(session) = state
            .windows
            .iter_mut()
            .find(|session| session.window_id == id)
        else {
            return false;
        };
        let title = title.into();
        if session.title == title {
            return true;
        }
        session.title = title;
        drop(state);
        self.persist_best_effort();
        true
    }

    /// 写入窗口几何；无效几何返回 `false` 且不落盘。
    pub fn update_geometry(&self, id: WindowId, geometry: WindowGeometry) -> bool {
        if !geometry.is_valid() {
            return false;
        }
        let mut state = self.state.borrow_mut();
        let Some(session) = state
            .windows
            .iter_mut()
            .find(|session| session.window_id == id)
        else {
            return false;
        };
        if session.geometry == Some(geometry) {
            return true;
        }
        session.geometry = Some(geometry);
        drop(state);
        self.persist_best_effort();
        true
    }

    pub fn set_active(&self, id: WindowId) -> bool {
        let mut state = self.state.borrow_mut();
        if !state.windows.iter().any(|session| session.window_id == id) {
            return false;
        }
        if state.active_window == Some(id) {
            return true;
        }
        state.active_window = Some(id);
        drop(state);
        self.persist_best_effort();
        true
    }

    /// 关闭窗口：移除记录并把活动窗口落到剩余最后一个窗口。
    pub fn close_window(&self, id: WindowId) -> bool {
        let mut state = self.state.borrow_mut();
        let before = state.windows.len();
        state.windows.retain(|session| session.window_id != id);
        if state.windows.len() == before {
            return false;
        }
        if state.active_window == Some(id) {
            state.active_window = state.windows.last().map(|session| session.window_id);
        }
        drop(state);
        self.persist_best_effort();
        true
    }

    /// 单窗口产品绑定当前会话时清理其它旧记录（多窗口运行时不应调用）。
    pub fn close_other_windows(&self, keep: WindowId) -> usize {
        let mut state = self.state.borrow_mut();
        let before = state.windows.len();
        state.windows.retain(|session| session.window_id == keep);
        if !state
            .windows
            .iter()
            .any(|session| session.window_id == keep)
        {
            return 0;
        }
        if state.active_window != Some(keep) {
            state.active_window = Some(keep);
        }
        let removed = before - state.windows.len();
        drop(state);
        if removed > 0 {
            self.persist_best_effort();
        }
        removed
    }

    /// 原子写入 `window-sessions.json`（同目录临时文件 + 替换）。
    pub fn persist(&self) -> Result<(), WindowSessionError> {
        let (windows, active) = {
            let state = self.state.borrow();
            (state.windows.clone(), state.active_window)
        };
        let file = WindowSessionsFile {
            schema_version: WINDOW_SESSIONS_SCHEMA_VERSION,
            active_window: active,
            windows,
        };
        let json = serde_json::to_string_pretty(&file)
            .map_err(|error| WindowSessionError::Serialize(error.to_string()))?;
        std::fs::create_dir_all(&self.config_dir).map_err(|error| WindowSessionError::Io {
            path: self.config_dir.clone(),
            message: format!("创建配置目录失败: {error}"),
        })?;
        let path = self.file_path();
        let temp = self.config_dir.join(format!("{WINDOW_SESSIONS_FILE}.tmp"));
        std::fs::write(&temp, json).map_err(|error| WindowSessionError::Io {
            path: temp.clone(),
            message: format!("写临时文件失败: {error}"),
        })?;
        std::fs::rename(&temp, &path).map_err(|error| WindowSessionError::Io {
            path: path.clone(),
            message: format!("替换窗口会话文件失败: {error}"),
        })?;
        self.state.borrow_mut().load_error = None;
        Ok(())
    }

    pub fn clear(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.windows.clear();
            state.active_window = None;
        }
        self.persist_best_effort();
    }

    fn persist_best_effort(&self) {
        match self.persist() {
            Ok(()) => {
                let mut state = self.state.borrow_mut();
                state.last_error = None;
            }
            Err(error) => {
                let message = error.to_string();
                self.state.borrow_mut().last_error = Some(message);
            }
        }
    }
}

fn session_for(
    window_id: WindowId,
    project: &Project,
    geometry: Option<WindowGeometry>,
) -> WindowSession {
    WindowSession {
        window_id,
        project_id: Some(project.id()),
        project_root: project.root().map(Path::to_path_buf),
        project_name: project.name().to_string(),
        title: project.name().to_string(),
        geometry,
    }
}

impl Application {
    /// 应用级窗口会话服务（多工程/多窗口绑定与重启恢复）。
    pub fn window_sessions(&self) -> std::rc::Rc<WindowSessionService> {
        self.services()
            .get::<WindowSessionService>()
            .expect("WindowSessionService 在 Application::new 中注册")
    }
}

/// 会话时间戳辅助（诊断/未来窗口活动排序）。
pub fn session_timestamp_ms() -> u64 {
    now_ms()
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application
        .services()
        .register(WindowSessionService::new(application.config_dir()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{SettingKey, SettingScope};
    use crate::test_support::TempProject;

    #[test]
    fn windows_bind_projects_geometry_and_restore_from_disk() {
        let temp = TempProject::new("window-sessions");
        let other = TempProject::new("window-sessions-other");
        let app = Application::new(temp.config_dir());
        let project_a = app.open_folder(temp.root()).expect("打开工程 A");
        let project_b = app.open_folder(other.root()).expect("打开工程 B");
        let sessions = app.window_sessions();
        assert!(sessions.windows().is_empty());

        let geometry_a = WindowGeometry::new(10.0, 20.0, 1200.0, 800.0);
        let first = sessions.open_window(&project_a, Some(geometry_a));
        let second = sessions.open_window(&project_b, None);
        assert_ne!(first, second);
        assert_eq!(sessions.active_window(), Some(second));
        assert_eq!(sessions.windows_for_project(project_a.id()).len(), 1);
        assert_eq!(sessions.windows_for_project(project_b.id()).len(), 1);
        assert_eq!(sessions.window(first).unwrap().geometry, Some(geometry_a));
        assert!(sessions.set_active(first));
        let geometry_a2 = WindowGeometry::new(30.0, 40.0, 1024.0, 768.0).with_maximized(true);
        assert!(sessions.update_geometry(first, geometry_a2));
        assert!(!sessions.update_geometry(first, WindowGeometry::new(0.0, 0.0, 10.0, 10.0)));
        assert!(sessions.file_path().exists(), "窗口会话应即时落盘");
        assert_eq!(sessions.last_error(), None);

        // 新 Application（模拟重启）加载同一配置目录：窗口、工程绑定、几何、活动窗口保持。
        let restarted = Application::new(temp.config_dir());
        let reloaded = restarted.window_sessions();
        assert_eq!(reloaded.load_error(), None);
        assert_eq!(reloaded.windows().len(), 2);
        assert_eq!(reloaded.active_window(), Some(first));
        let restored_a = reloaded.window(first).expect("窗口 A");
        assert_eq!(restored_a.project_id, Some(project_a.id()));
        assert_eq!(restored_a.project_root.as_deref(), Some(temp.root()));
        assert_eq!(restored_a.geometry, Some(geometry_a2));
        let restored_b = reloaded.window(second).expect("窗口 B");
        assert_eq!(restored_b.project_id, Some(project_b.id()));
        assert_eq!(restored_b.project_root.as_deref(), Some(other.root()));

        // 重新打开相同根目录复用存活工程句柄；关闭一个窗口不影响另一个工程作用域。
        let reopened_a = restarted.open_folder(temp.root()).expect("重开 A");
        assert_eq!(reopened_a.id(), project_a.id());
        assert_eq!(
            restarted
                .project_for_root(temp.root())
                .map(|project| project.id()),
            Some(project_a.id())
        );
        assert_eq!(restarted.project_count(), 1, "重启实例尚未打开 B");
        let app_a = app.open_folder(temp.root()).expect("再次打开 A");
        assert_eq!(app_a.id(), project_a.id());
        assert!(app.window_sessions().close_window(first));
        assert_eq!(app.window_sessions().active_window(), Some(second));
        assert!(app.window_sessions().window(second).is_some());
        // 原工程 A 仍被本地句柄持有，作用域未释放。
        assert!(project_a.root().is_some());
    }

    #[test]
    fn two_projects_isolate_settings_and_documents_and_reuse_shared_documents_within_project() {
        let temp_a = TempProject::new("isolation-a");
        let temp_b = TempProject::new("isolation-b");
        let app = Application::new(temp_a.config_dir());
        let a1 = app.open_folder(temp_a.root()).expect("工程 A1");
        let a2 = app.open_folder(temp_a.root()).expect("工程 A2 同根复用");
        let b = app.open_folder(temp_b.root()).expect("工程 B");
        assert_eq!(a1.id(), a2.id());
        assert_ne!(a1.id(), b.id());
        assert_ne!(a1.state_dir(), b.state_dir());

        // 同一工程的两个窗口共享同一 DocumentService 文档实例。
        let path = temp_a.write("shared.rs", "");
        let doc_a1 = a1.documents().open(&path).expect("打开共享文档");
        let doc_a2 = a2.documents().open(&path).expect("同工程复用文档");
        assert!(std::rc::Rc::ptr_eq(&doc_a1, &doc_a2));
        a1.documents()
            .set_text(&path, "fn edited() {}\n")
            .expect("修改共享文档");
        assert_eq!(doc_a2.borrow().text(), "fn edited() {}\n");

        // 工程 B 使用独立 DocumentService/VFS，同名文件互不串内容。
        let path_b = temp_b.write("shared.rs", "");
        let doc_b = b.documents().open(&path_b).expect("工程 B 文档");
        assert_eq!(doc_b.borrow().text(), "");
        b.documents()
            .set_text(&path_b, "fn other() {}\n")
            .expect("修改工程 B 文档");
        assert_eq!(doc_a1.borrow().text(), "fn edited() {}\n");

        // 每工程独立设置作用域与工程级 typed setting。
        let key = SettingKey::new("window.test.value", "test", SettingScope::Project, 0i32);
        app.settings_service()
            .register(&key)
            .expect("注册共享 schema");
        a1.settings_service().set(&key, 7).expect("写 A");
        b.settings_service().set(&key, 9).expect("写 B");
        assert_eq!(a1.settings_service().get(&key).unwrap(), 7);
        assert_eq!(b.settings_service().get(&key).unwrap(), 9);
    }

    #[test]
    fn reopen_close_and_corrupt_session_file_degrades_safely() {
        let temp = TempProject::new("window-corrupt");
        let app = Application::new(temp.config_dir());
        let project = app.open_folder(temp.root()).expect("打开工程");
        let sessions = app.window_sessions();
        let id = WindowId(7);
        sessions.reopen_window(
            id,
            &project,
            Some(WindowGeometry::new(0.0, 0.0, 1000.0, 700.0)),
        );
        let reopened = sessions.reopen_window(id, &project, None);
        assert_eq!(reopened, id);
        assert_eq!(sessions.window(id).unwrap().geometry.unwrap().width, 1000.0);
        assert_eq!(sessions.windows().len(), 1);
        assert_eq!(sessions.active_session().unwrap().window_id, id);
        assert!(sessions.bind_project(id, &project));
        assert!(sessions.update_title(id, "新标题"));
        assert_eq!(sessions.window(id).unwrap().title, "新标题");
        assert!(sessions.close_other_windows(id) == 0);

        // 写坏文件/未知 schema：加载为空并记录 load_error，不崩溃。
        std::fs::write(sessions.file_path(), "{not-json").unwrap();
        let corrupt = WindowSessionService::new(temp.config_dir());
        assert!(corrupt.windows().is_empty());
        assert!(corrupt.load_error().unwrap().contains("损坏"));
        std::fs::write(
            sessions.file_path(),
            r#"{"schema_version":99,"active_window":null,"windows":[]}"#,
        )
        .unwrap();
        let future = WindowSessionService::new(temp.config_dir());
        assert!(future.load_error().unwrap().contains("版本不符"));

        // 清洗重复 id 与无效几何。
        std::fs::write(
            sessions.file_path(),
            r#"{"schema_version":1,"active_window":2,"windows":[
                {"window_id":1,"project_id":null,"project_root":null,"project_name":"a","title":"A","geometry":{"x":0,"y":0,"width":10,"height":10}},
                {"window_id":1,"project_id":null,"project_root":null,"project_name":"dup","title":"Dup","geometry":null},
                {"window_id":2,"project_id":null,"project_root":null,"project_name":"b","title":"B","geometry":null}
            ]}"#,
        )
        .unwrap();
        let cleaned = WindowSessionService::new(temp.config_dir());
        assert_eq!(cleaned.windows().len(), 2);
        assert_eq!(cleaned.active_window(), Some(WindowId(2)));
        assert_eq!(cleaned.window(WindowId(1)).unwrap().title, "A");
        assert!(cleaned.window(WindowId(1)).unwrap().geometry.is_none());
    }
}
