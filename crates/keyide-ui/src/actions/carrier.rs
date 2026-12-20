//! 第一个消费者：常驻菜单栏。`Vec<Node>` → kit `Vec<Menu>` → `GlobalState` 快照 + `reload`。
//!
//! kit 的 `AppMenuBar` 是静态快照（`reload` 从 `GlobalState::app_menus()` 整棵 clone，
//! `crates/component/src/menu/app_menu_bar.rs:51-60`）。本层不改库，用**状态变更即重算**补掉
//! 那个"点开不重算"的缺陷：`watch` 订阅 `action::state` 的版本号（谁变谁 `bump`），
//! 观察者回调里 `refresh` 整棵重算并推快照；`install_bar` 的装配首灌仍直接调 `refresh`。
//!
//! **组不置灰（spec §9 待决项 2 用户裁定 C，切片 11·7）**：投影只给叶子行写
//! `disabled: !enabled`；组——顶层 `Menu` 与嵌套 `MenuItem::Submenu`——一律 `disabled: false`。
//! 依据是库侧事实而非本层取舍：kit 只接住叶子那一格的 `disabled`——
//! `crates/component/src/menu/popup_menu.rs:895-908` 把 `OwnedMenuItem::Action` 的 `disabled`
//! 交给 `.disabled(...)`（解构从 `:895` 起，那一格落在 `:907`），而 `:122-129` 的 `submenu()`
//! 构造时写死 `disabled: false`、`:914-917` 把 `OwnedMenuItem::Submenu` 交给它时丢掉
//! `submenu.disabled`；顶层 `crates/component/src/menu/app_menu_bar.rs` 全文不出现 `disabled`。
//! ⇒ 给组写 `disabled: !enabled` 是"内核算得出、载体不画"的死写入，裁定把它删掉；
//! 内核那一位（`Node::Submenu.enabled` / `rules::group_enabled`）照留，它仍是平台事实的产出面，
//! 切片 12 若把库侧通路补出来再有处可接。

use gpui_kit::component::GlobalState;
use gpui_kit::component::menu::{AppMenuBar, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Menu,
    ParentElement as _, ReadGlobal as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window,
};

use super::kernel::{ActionId, ActionRegistry, Kind, Place, Unimplemented};
use super::state::ActionState;
use super::tree::Node;
use keyide_platform::commands::CommandToggle;

pub fn to_menus(nodes: &[Node], cx: &App) -> Vec<Menu> {
    let action_nodes: Vec<keyide_platform::ui::action::ActionNode> =
        nodes.iter().map(to_action_node).collect();
    crate::actions::carriers::menu_bar::to_menus(&action_nodes, &|id| {
        let root_id = ActionId::new(id.as_str());
        real_action(&root_id, cx)
    })
}

fn to_action_node(node: &Node) -> keyide_platform::ui::action::ActionNode {
    use keyide_platform::ui::action::{ActionId as PlatformActionId, ActionNode, Presentation};
    match node {
        Node::Separator => ActionNode::Separator,
        Node::Submenu {
            id,
            title,
            icon,
            enabled,
            children,
        } => {
            let mut presentation = Presentation::default()
                .with_text(title.to_string())
                .with_enabled(*enabled);
            if let Some(icon) = icon {
                presentation = presentation.with_icon(icon.to_string());
            }
            ActionNode::Submenu {
                id: PlatformActionId::new(id.as_str()),
                presentation,
                children: children.iter().map(to_action_node).collect(),
            }
        }
        Node::Item {
            id,
            title,
            icon,
            shortcut,
            enabled,
            checked,
            toggle,
        } => {
            let mut presentation = Presentation::default()
                .with_text(title.to_string())
                .with_enabled(*enabled)
                .with_checked(*checked)
                .with_toggle(*toggle);
            if let Some(icon) = icon {
                presentation = presentation.with_icon(icon.to_string());
            }
            if let Some(shortcut) = shortcut {
                presentation = presentation.with_shortcut(
                    keyide_platform::ui::action::ShortcutSet::single(shortcut.to_string()),
                );
            }
            ActionNode::Action {
                id: PlatformActionId::new(id.as_str()),
                presentation,
            }
        }
    }
}

/// Stub 没有动作值可产，垫一个永不被派发的 `Unimplemented`：`MenuItem::Action`
/// 没有"无动作"变体（gpui-0.3.0 `src/platform/app_menu.rs:261-277`）。
pub fn real_action(id: &ActionId, cx: &App) -> Box<dyn gpui_kit::Action> {
    let entry_id = id.clone();
    match ActionRegistry::global(cx).entry(entry_id) {
        Some(entry) => match &entry.kind {
            Kind::Live { make, .. } => make(),
            Kind::Stub => Box::new(Unimplemented),
        },
        None => Box::new(Unimplemented),
    }
}

/// 工具栏承载：把 `Place::MainToolbar` 的扁平动作投影成标题栏按钮。
///
/// 没有插件贡献时返回空表，默认标题栏外观不变；贡献了 `Place::MainToolbar` 的命令后
/// 依次渲染标题、复选/单选状态与派发。组/分隔线不在这里展开（工具栏贡献按动作平铺）。
pub fn toolbar_items(cx: &App) -> Vec<gpui_kit::AnyElement> {
    if cx.try_global::<ActionRegistry>().is_none() {
        return Vec::new();
    }
    let nodes = super::tree::tree(Place::MainToolbar, cx);
    let Some(bar) = crate::design::current_title_bar(cx) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for node in &nodes {
        let Node::Item {
            id,
            title,
            enabled,
            checked,
            toggle,
            ..
        } = node
        else {
            continue;
        };
        let id_for_click = id.clone();
        let result_id = SharedString::from(format!("action-toolbar-{}", id.as_str()));
        let label = match (toggle, checked) {
            (CommandToggle::Radio, true) => format!("{title}（已选中）"),
            (CommandToggle::Radio, false) => title.to_string(),
            (_, true) => format!("{title}（已勾选）"),
            (_, false) => title.to_string(),
        };
        let indicator = match (toggle, checked) {
            (CommandToggle::Checkbox, true) => Some("☑"),
            (CommandToggle::Checkbox, false) => Some("☐"),
            (CommandToggle::Radio, true) => Some("●"),
            (CommandToggle::Radio, false) => Some("○"),
            (CommandToggle::None, _) => None,
        };
        let enabled = *enabled;
        let button = gpui_kit::div()
            .id(result_id)
            .aria_label(label)
            .test_support()
            .h(bar.button_size)
            .px(bar.combo_padding)
            .flex()
            .flex_none()
            .items_center()
            .gap(bar.combo_icon_gap)
            .rounded(bar.button_radius)
            .text_size(bar.font_size)
            .text_color(if enabled {
                bar.foreground
            } else {
                bar.foreground.opacity(0.45)
            })
            .whitespace_nowrap()
            .when(*checked && *toggle != CommandToggle::None, |this| {
                this.bg(bar.pressed)
            })
            .when(enabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(bar.hover))
                    .active(|style| style.bg(bar.pressed))
                    .on_click(move |_: &gpui_kit::ClickEvent, window, cx| {
                        let action = real_action(&id_for_click, cx);
                        if !action.as_any().is::<Unimplemented>() {
                            window.dispatch_action(action, cx);
                        }
                    })
            });
        let button = if let Some(indicator) = indicator {
            button.child(gpui_kit::div().text_size(bar.font_size).child(indicator))
        } else {
            button
        };
        let button = button.child(title.clone());
        items.push(button.into_any_element());
    }
    items
}

/// 构造一个独立弹层菜单，供工具窗口 `⋮` 菜单与测试消费。
pub fn build_place_popup(
    place: Place,
    extra: Vec<PopupMenuItem>,
    action_context: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupMenu> {
    let label = match place {
        Place::EditorPopup => "编辑器上下文菜单",
        Place::ToolwindowPopup => "工具窗口菜单",
        _ => "动作菜单",
    };
    let nodes = super::tree::tree(place, cx);
    let items = popup_items(&nodes, window, cx);
    gpui_kit::component::menu::PopupMenu::build(window, cx, move |popup, _, _| {
        let mut popup = popup.accessibility_label(label);
        if let Some(context) = action_context {
            popup = popup.action_context(context);
        }
        for item in items {
            popup = popup.item(item);
        }
        for item in extra {
            popup = popup.item(item);
        }
        popup
    })
}

/// 原生右键菜单（编辑器 `NativeMenu`）的载体无关模型：测试可直接断言标签/禁用/勾选，
/// 产品构建器按它追加平台动作。
#[derive(Clone, Debug, PartialEq)]
pub enum NativeMenuEntry {
    Separator,
    Item {
        id: ActionId,
        label: SharedString,
        disabled: bool,
        checked: bool,
    },
    Submenu {
        label: SharedString,
        disabled: bool,
        items: Vec<NativeMenuEntry>,
    },
}

pub fn native_menu_entries(place: Place, cx: &App) -> Vec<NativeMenuEntry> {
    fn convert(node: &Node) -> Vec<NativeMenuEntry> {
        match node {
            Node::Separator => vec![NativeMenuEntry::Separator],
            Node::Item {
                id,
                title,
                enabled,
                checked,
                ..
            } => vec![NativeMenuEntry::Item {
                id: id.clone(),
                label: title.clone(),
                disabled: !enabled,
                checked: *checked,
            }],
            Node::Submenu {
                title,
                enabled,
                children,
                ..
            } => vec![NativeMenuEntry::Submenu {
                label: title.clone(),
                disabled: !enabled,
                items: children.iter().flat_map(convert).collect(),
            }],
        }
    }
    if cx.try_global::<ActionRegistry>().is_none() {
        return Vec::new();
    }
    super::tree::tree(place, cx)
        .iter()
        .flat_map(convert)
        .collect()
}

pub fn populate_native_menu(
    menu: gpui_kit::component::native_menu::NativeMenu,
    place: Place,
    cx: &App,
) -> gpui_kit::component::native_menu::NativeMenu {
    use gpui_kit::component::native_menu::NativeMenu;
    fn apply(menu: NativeMenu, entries: Vec<NativeMenuEntry>, cx: &App) -> NativeMenu {
        let mut menu = menu;
        for entry in entries {
            menu = match entry {
                NativeMenuEntry::Separator => menu.separator(),
                NativeMenuEntry::Item {
                    id,
                    label,
                    disabled,
                    checked,
                } => {
                    let action = real_action(&id, cx);
                    if checked {
                        menu.menu_with_check(label, true, action)
                    } else {
                        menu.menu_with_disabled(label, disabled, action)
                    }
                }
                NativeMenuEntry::Submenu { label, items, .. } => {
                    let child = apply(NativeMenu::new(), items, cx);
                    menu.submenu(label, child)
                }
            };
        }
        menu
    }
    let entries = native_menu_entries(place, cx);
    apply(menu, entries, cx)
}

fn popup_items(nodes: &[Node], window: &mut Window, cx: &mut App) -> Vec<PopupMenuItem> {
    let action_nodes: Vec<keyide_platform::ui::action::ActionNode> =
        nodes.iter().map(to_action_node).collect();
    crate::actions::carriers::popup::to_popup_items(
        &action_nodes,
        &|id, cx| {
            let root_id = ActionId::new(id.as_str());
            real_action(&root_id, cx)
        },
        window,
        cx,
    )
}

/// 建条 + 首灌。`Workspace::new` 拿它建字段。
pub fn install_bar(cx: &mut App) -> Entity<AppMenuBar> {
    let bar = AppMenuBar::new(cx);
    refresh(cx, &bar);
    bar
}

/// 订阅 `action::state`：谁 `bump`，这里就 `refresh` 一次（spec §5 第 4 步）。
///
/// `Workspace::new` 在 `install_bar` 之后挂它并保活；宿主实体释放后回调再触发时自行注销。
pub fn watch<T: 'static>(cx: &mut Context<T>, bar: &Entity<AppMenuBar>) -> Subscription {
    let bar = bar.clone();
    cx.observe_global::<ActionState>(move |_, cx| refresh(cx, &bar))
}

/// 重算并推给 kit。载体不需要知道为什么变，内核也不需要知道谁在消费它。
///
/// 生产调用点两处：`install_bar` 的装配首灌，与 `watch` 的观察者回调
/// （状态变更方只 `crate::action::state::bump`，不直接碰这里）。
pub fn refresh(cx: &mut App, bar: &Entity<AppMenuBar>) {
    let nodes = super::tree::tree(Place::MainMenu, cx);
    // 原生菜单那条路（macOS）与 kit 自绘读的那份快照都要喂齐，别留一半新一半旧。
    // 这里投影两次而不是一份 `menus.clone()`：`Menu` 与 `MenuItem` 在 gpui-0.3.0 都没有 `Clone`
    // （`src/platform/app_menu.rs:3-13`、`:76-97`，`MenuItem::Action` 那格装的是 `Box<dyn Action>`），
    // 而 `Menu::owned(self)` 消耗 self（`:38-44`）。两次投影只是把 `Kind::Live.make` 跑两遍，
    // 没有别的副作用（这个前提由 `mod.rs` 的 `Kind::Live` 文档写成契约）。
    cx.set_menus(to_menus(&nodes, cx));
    let owned: Vec<_> = to_menus(&nodes, cx)
        .into_iter()
        .map(|m| m.owned())
        .collect();
    GlobalState::global_mut(cx).set_app_menus(owned);
    bar.update(cx, |bar, cx| bar.reload(cx));
}
