//! 工作区会话全局：P2 的编辑器标签会话与真实文件树状态（GPUI `Global`）。
//!
//! 两者都是 `Entity`，由 `app::init*` 创建并登记；面板通过本模块取句柄并 `observe` 重绘。
//! 不属于平台 `Application/Project` 的纯内核；产品层持有它们。

use gpui_kit::{App, Entity, Global};

use crate::editor_session::EditorSession;
use crate::file_tree::FileTreeState;

pub struct WorkspaceSession {
    pub editor: Entity<EditorSession>,
    pub tree: Entity<FileTreeState>,
}

impl Global for WorkspaceSession {}

pub fn install(cx: &mut App, editor: Entity<EditorSession>, tree: Entity<FileTreeState>) {
    cx.set_global(WorkspaceSession { editor, tree });
}

pub fn editor(cx: &App) -> Option<Entity<EditorSession>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.editor.clone())
}

pub fn tree(cx: &App) -> Option<Entity<FileTreeState>> {
    cx.try_global::<WorkspaceSession>()
        .map(|session| session.tree.clone())
}
