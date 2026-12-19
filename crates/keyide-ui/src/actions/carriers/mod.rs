//! 动作载体投影（UIF-1）：把中性 `ActionNode` 模型投影为 gpui-kit 菜单/弹出项。
//!
//! 载体不包含产品名称/主题值；`make_action` 由产品层提供，把动作 id 转成宿主可派发的动作值。

pub mod menu_bar;
pub mod popup;

use keyide_platform::ui::action::ActionNode;

/// 菜单栏/右键原生菜单共用的节点类型别名（保持 API 可读）。
pub type MenuModel = Vec<ActionNode>;
