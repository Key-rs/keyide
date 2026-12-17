//! 调试相关产品动作（P5）：Debug 按钮、切换行断点与单步/继续。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugActiveAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct ToggleLineBreakpointAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugContinueAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugStepOverAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugStepInAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugStepOutAction;
