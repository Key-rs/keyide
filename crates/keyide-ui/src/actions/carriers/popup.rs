//! 弹出菜单载体：`ActionNode` → gpui-kit `PopupMenuItem`（含单选样式）。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{
    Action, App, Entity, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
    div, px,
};

use keyide_platform::commands::CommandToggle;
use keyide_platform::ui::action::{ActionId, ActionNode};

/// 把一组动作节点投影为 `PopupMenuItem` 列表。
pub fn to_popup_items(
    nodes: &[ActionNode],
    make_action: &dyn Fn(&ActionId, &mut App) -> Box<dyn Action>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<PopupMenuItem> {
    nodes
        .iter()
        .map(|node| to_popup_item(node, make_action, window, cx))
        .collect()
}

fn to_popup_item(
    node: &ActionNode,
    make_action: &dyn Fn(&ActionId, &mut App) -> Box<dyn Action>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenuItem {
    match node {
        ActionNode::Separator => PopupMenuItem::separator(),
        ActionNode::Submenu {
            id,
            presentation,
            children,
        } => {
            let label: SharedString = presentation.text_or(id.as_str()).to_string().into();
            let children = children.clone();
            let submenu = build_submenu(label.clone(), &children, make_action, window, cx);
            PopupMenuItem::submenu(label, submenu).disabled(!presentation.enabled)
        }
        ActionNode::Action { id, presentation } => {
            let label: SharedString = presentation.text_or(id.as_str()).to_string().into();
            let action = make_action(id, cx);
            if presentation.toggle == CommandToggle::Radio {
                return radio_popup_item(
                    label.to_string(),
                    presentation.checked,
                    !presentation.enabled,
                    action,
                );
            }
            PopupMenuItem::new(label)
                .action(action)
                .checked(presentation.checked && presentation.toggle != CommandToggle::None)
                .disabled(!presentation.enabled)
        }
    }
}

fn build_submenu(
    label: SharedString,
    children: &[ActionNode],
    make_action: &dyn Fn(&ActionId, &mut App) -> Box<dyn Action>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupMenu> {
    let items = to_popup_items(children, make_action, window, cx);
    PopupMenu::build(window, cx, move |popup, _, _| {
        let mut popup = popup.accessibility_label(label.clone());
        for item in items {
            popup = popup.item(item);
        }
        popup
    })
}

fn radio_popup_item(
    label: String,
    checked: bool,
    disabled: bool,
    action: Box<dyn Action>,
) -> PopupMenuItem {
    let text = label.clone();
    PopupMenuItem::element(move |_, cx| {
        let theme = cx.theme();
        let border = if checked {
            theme.accent
        } else {
            theme.muted_foreground
        };
        let dot = if checked {
            theme.accent
        } else {
            Hsla::transparent_black()
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .size(px(14.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(7.)).rounded(px(3.5)).bg(dot)),
            )
            .child(text.clone())
            .into_any_element()
    })
    .accessibility_label(label)
    .action(action)
    .disabled(disabled)
}
