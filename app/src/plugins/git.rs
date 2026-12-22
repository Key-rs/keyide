//! Git 插件（UIF-7 起独立 crate）：通过本机 `git` CLI 提供 VCS 实现、差异内容来源与
//! `diff` 工具窗口描述符；后续 Commit/Diff 面板 UI 迁入本插件。
//!
//! 依赖边界：正式依赖只允许 `keyide-ui` + `keyide-platform`，不直接依赖 `gpui-kit`/`gpui`。

pub use keyide_plugin_git::*;
