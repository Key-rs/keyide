//! 测试相关产品动作（P6.1）：运行全部测试。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = test, no_json)]
pub struct RunTestsAction;
