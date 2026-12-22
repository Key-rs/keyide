//! 菜单栏载体：`ActionNode` → gpui-kit `Menu` / `MenuItem`。

use gpui_kit::{Action, Menu, MenuItem};

use keyide_platform::ui::action::{ActionId, ActionNode};

/// 把顶层动作节点投影为 gpui-kit 菜单条（只保留顶层 `Submenu`，与原生菜单条语义一致）。
pub fn to_menus(
    nodes: &[ActionNode],
    make_action: &dyn Fn(&ActionId) -> Box<dyn Action>,
) -> Vec<Menu> {
    nodes
        .iter()
        .filter_map(|node| match node {
            ActionNode::Submenu {
                presentation,
                children,
                id,
            } => Some(Menu {
                name: presentation.text_or(id.as_str()).to_string().into(),
                items: children
                    .iter()
                    .map(|child| to_item(child, make_action))
                    .collect(),
                // 组不置灰（与 IntelliJ 菜单组展示一致；gpui-kit 只接叶子 disabled）。
                disabled: false,
            }),
            _ => None,
        })
        .collect()
}

/// 把一个动作节点投影为 `MenuItem`。
pub fn to_item(node: &ActionNode, make_action: &dyn Fn(&ActionId) -> Box<dyn Action>) -> MenuItem {
    match node {
        ActionNode::Separator => MenuItem::Separator,
        ActionNode::Submenu {
            id,
            presentation,
            children,
        } => MenuItem::Submenu(Menu {
            name: presentation.text_or(id.as_str()).to_string().into(),
            items: children
                .iter()
                .map(|child| to_item(child, make_action))
                .collect(),
            disabled: false,
        }),
        ActionNode::Action { id, presentation } => MenuItem::Action {
            name: presentation.text_or(id.as_str()).to_string().into(),
            action: make_action(id),
            os_action: None,
            checked: presentation.checked,
            disabled: !presentation.enabled,
        },
    }
}
