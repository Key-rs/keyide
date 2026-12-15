//! 第一个消费者：常驻菜单栏。`Vec<Node>` → kit `Vec<Menu>` → `GlobalState` 快照 + `reload`。
//!
//! kit 的 `AppMenuBar` 是静态快照（`reload` 从 `GlobalState::app_menus()` 整棵 clone，
//! `crates/component/src/menu/app_menu_bar.rs:51-60`）。本层不改库，用**状态变更即重算**补掉
//! 那个"点开不重算"的缺陷：`refresh` 是唯一入口，谁的状态变了谁调它。

use gpui_kit::component::GlobalState;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::{App, Entity, Menu, MenuItem, ReadGlobal};

use crate::action::tree::Node;
use crate::action::{ActionRegistry, Kind, Unimplemented};

pub fn to_menus(nodes: &[Node], cx: &App) -> Vec<Menu> {
    nodes
        .iter()
        .filter_map(|node| match node {
            Node::Submenu {
                title,
                enabled,
                children,
                ..
            } => Some(Menu {
                name: title.clone(),
                items: children.iter().map(|child| to_item(child, cx)).collect(),
                disabled: !enabled,
            }),
            _ => None,
        })
        .collect()
}

fn to_item(node: &Node, cx: &App) -> MenuItem {
    match node {
        Node::Separator => MenuItem::Separator,
        Node::Submenu {
            title,
            enabled,
            children,
            ..
        } => MenuItem::Submenu(Menu {
            name: title.clone(),
            items: children.iter().map(|child| to_item(child, cx)).collect(),
            disabled: !enabled,
        }),
        Node::Item {
            id, title, enabled, ..
        } => MenuItem::Action {
            name: title.clone(),
            action: real_action(id, cx),
            os_action: None,
            checked: false,
            disabled: !enabled,
        },
    }
}

/// Stub 没有动作值可产，垫一个永不被派发的 `Unimplemented`：`MenuItem::Action`
/// 没有"无动作"变体（gpui-0.3.0 `src/platform/app_menu.rs:261-277`）。
fn real_action(id: &crate::action::ActionId, cx: &App) -> Box<dyn gpui_kit::Action> {
    let entry_id = id.clone();
    match ActionRegistry::global(cx).entry(entry_id) {
        Some(entry) => match &entry.kind {
            Kind::Live { make, .. } => make(),
            Kind::Stub => Box::new(Unimplemented),
        },
        None => Box::new(Unimplemented),
    }
}

/// 建条 + 首灌。`Workspace::new` 拿它建字段。
pub fn install_bar(cx: &mut App) -> Entity<AppMenuBar> {
    let bar = AppMenuBar::new(cx);
    refresh(cx, &bar);
    bar
}

/// 重算并推给 kit。状态变更（工程加载、面板开合、主题切换）时再调一次即可——
/// 载体不需要知道为什么变，内核也不需要知道谁在消费它。
pub fn refresh(cx: &mut App, bar: &Entity<AppMenuBar>) {
    let nodes = crate::action::tree::tree(crate::action::Place::MainMenu, cx);
    // 原生菜单那条路（macOS）与 kit 自绘读的那份快照都要喂齐，别留一半新一半旧。
    // 2026-12-16 派工前体检改的一行：原计划写 `cx.set_menus(menus.clone())`，**编译不过**——
    // `Menu` 与 `MenuItem` 在 gpui-0.3.0 都没有 `Clone`（`src/platform/app_menu.rs:3-13`、`:76-97`，
    // `MenuItem::Action` 那格装的是 `Box<dyn Action>`），而 `Menu::owned(self)` 消耗 self（`:38-44`）。
    // 于是投影两次：`to_menus` 是纯函数，两次只是把 `Kind::Live.make` 跑两遍，没有别的副作用。
    cx.set_menus(to_menus(&nodes, cx));
    let owned: Vec<_> = to_menus(&nodes, cx)
        .into_iter()
        .map(|m| m.owned())
        .collect();
    GlobalState::global_mut(cx).set_app_menus(owned);
    bar.update(cx, |bar, cx| bar.reload(cx));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Place;
    use crate::action::tree::tree;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn the_projection_keeps_every_stub_disabled(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let menus = cx.read(|cx| to_menus(&tree(Place::MainMenu, cx), cx));
        let file = menus.iter().find(|m| m.name == "文件(F)").expect("文件组");
        let exit = file
            .items
            .iter()
            .find_map(|item| match item {
                MenuItem::Action { name, disabled, .. } if name == "退出(X)" => Some(*disabled),
                _ => None,
            })
            .expect("退出(X) 该在文件组里");
        assert!(exit, "Stub 行必须置灰而不是消失（spec §1 全列）");
    }

    #[gpui_kit::test]
    fn refresh_writes_the_snapshot_kit_will_render(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.update(|cx| {
            let bar = install_bar(cx);
            let names: Vec<String> = GlobalState::global(cx)
                .app_menus()
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(names.len(), 12);
            assert_eq!(names[0], "文件(F)");
            assert_eq!(names[10], "窗口(W)");
            drop(bar);
        });
    }
}
