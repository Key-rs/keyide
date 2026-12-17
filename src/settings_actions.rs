//! 设置领域动作：`ShowSettings` 由命令面板/菜单/`Ctrl+Alt+S` 直接打开设置窗口；
//! 标题栏齿轮派发 `ToggleSettingsEntryMenuAction` 先打开 CLion 式设置入口菜单。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = settings, no_json)]
pub struct ShowSettingsAction;

/// 标题栏齿轮按钮：打开/关闭设置入口菜单（`设置…` 项再打开设置窗口）。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = settings, no_json)]
pub struct ToggleSettingsEntryMenuAction;
