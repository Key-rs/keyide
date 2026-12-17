//! 运行相关产品动作（P5）：标题栏绿色按钮与快捷键共用同一对动作。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = run, no_json)]
pub struct RunActiveConfigAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = run, no_json)]
pub struct StopActiveRunAction;
