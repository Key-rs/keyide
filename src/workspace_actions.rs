//! 工作区级动作：打开真实文件夹、全部保存与本地历史记录。定义在此（领域层），由 `Workspace` 消费。

use gpui_kit::Action;

/// `File > 打开(O)…`：弹出原生文件夹选择器并切换工程根目录。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct OpenFolderAction;

/// `File > 全部保存(S)` / `Ctrl+S`：把所有脏文档写回磁盘。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct SaveAllAction;

/// `File > 本地历史记录(U)`：打开 CLion 风格本地历史窗口（有活动文件时显示该文件历史，
/// 否则显示工程最近更改与标签时间线）。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct ShowLocalHistoryAction;
