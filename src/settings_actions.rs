//! 设置领域动作（P6.2）：标题栏齿轮、命令面板 `ShowSettings` 与 `Ctrl+Alt+S` 共用。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = settings, no_json)]
pub struct ShowSettingsAction;
