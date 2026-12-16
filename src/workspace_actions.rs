//! 工作区级动作：打开真实文件夹、全部保存。定义在此（领域层），由 `Workspace` 消费。

use gpui_kit::Action;

/// `File > 打开(O)…`：弹出原生文件夹选择器并切换工程根目录。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct OpenFolderAction;

/// `File > 全部保存(S)` / `Ctrl+S`：把所有脏文档写回磁盘。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct SaveAllAction;
