//! 编辑会话入口（F-7）：实现已迁入 `keyide_ui::api::editor::session`，组合根通过 `EditorHost` 注入工程/语言/通知/日志。

#[allow(unused_imports)]
pub use keyide_ui::api::editor::session::{
    EditorHost, EditorSession, EditorTab, RenamePromptView, SignatureHelpView, editor_host,
    install_editor_host,
};

#[cfg(test)]
#[path = "editor_session/tests.rs"]
mod tests;
