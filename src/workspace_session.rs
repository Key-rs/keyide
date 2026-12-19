//! 工作区会话全局：P2 的编辑器标签会话与真实文件树状态 + P3 语言服务运行时（GPUI `Global`）。
//!
//! 三者都是 `Entity`，由 `app::init*` 创建并登记；面板通过本模块取句柄并 `observe` 重绘。

use gpui_kit::{App, Entity, Global};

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

impl Global for WorkspaceSession {}

pub fn install(cx: &mut App, session: WorkspaceSession) {
    keyide_ui::panels::register_panel_service(cx, session.editor.clone());
    keyide_ui::panels::register_panel_service(cx, session.tree.clone());
    keyide_ui::panels::register_panel_service(cx, session.index.clone());
    keyide_ui::panels::register_panel_service(cx, session.language.clone());
    keyide_ui::panels::register_panel_service(cx, session.import.clone());
    keyide_ui::panels::register_panel_service(cx, session.build.clone());
    keyide_ui::panels::register_panel_service(cx, session.run.clone());
    keyide_ui::panels::register_panel_service(cx, session.debug.clone());
    keyide_ui::panels::register_panel_service(cx, session.vcs.clone());
    keyide_ui::panels::register_panel_service(cx, session.tests.clone());
    keyide_ui::panels::register_panel_service(cx, session.terminal.clone());
    keyide_ui::panels::register_panel_service(cx, session.task_status.clone());
    keyide_ui::panels::register_panel_service(cx, session.notifications.clone());
    crate::targets_service::install(cx, session.import.clone(), session.build.clone());
    crate::console_services::install(cx, session.run.clone(), session.build.clone());
    crate::editor_panel_services::install(cx, session.editor.clone());
    crate::debug_panel_service::install(cx, session.debug.clone());
    crate::tree_panel_service::install(cx, session.tree.clone(), Some(session.editor.clone()));
    cx.set_global(session);
}

pub fn editor(cx: &App) -> Option<Entity<EditorSession>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.editor.clone())
}

pub fn tree(cx: &App) -> Option<Entity<FileTreeState>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.tree.clone())
}

#[allow(dead_code)] // 测试/诊断读取入口
pub fn index(cx: &App) -> Option<Entity<IndexRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.index.clone())
}

pub fn language(cx: &App) -> Option<Entity<LanguageRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.language.clone())
}

#[allow(dead_code)] // 测试/诊断读取入口
pub fn import(cx: &App) -> Option<Entity<ProjectImportState>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.import.clone())
}

#[allow(dead_code)] // 测试/诊断读取入口
pub fn build(cx: &App) -> Option<Entity<BuildRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.build.clone())
}

pub fn run(cx: &App) -> Option<Entity<RunRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.run.clone())
}

pub fn debug(cx: &App) -> Option<Entity<DebugRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.debug.clone())
}

pub fn vcs(cx: &App) -> Option<Entity<VcsRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.vcs.clone())
}

pub fn tests(cx: &App) -> Option<Entity<TestRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.tests.clone())
}

#[allow(dead_code)] // 测试/诊断读取入口（通用终端工厂经 panel_service 取实体）
pub fn terminal(cx: &App) -> Option<Entity<TerminalRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.terminal.clone())
}

#[allow(dead_code)] // 测试/诊断读取入口
pub fn task_status(cx: &App) -> Option<Entity<TaskStatusRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.task_status.clone())
}

pub fn notifications(cx: &App) -> Option<Entity<NotificationRuntime>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.notifications.clone())
}
