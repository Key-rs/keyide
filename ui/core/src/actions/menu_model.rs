//! 通用菜单模型（IDEA 式主菜单树 DTO），由产品在启动时注入菜单数据；
//! 通用设置页/按键映射通过 [`current_menus`] 读取当前产品菜单树。

use gpui_kit::{App, Global};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub id: &'static str,
    pub title: &'static str,
    pub shortcut: Option<&'static str>,
    pub icon: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuNode {
    Item(MenuItem),
    Submenu {
        id: &'static str,
        title: &'static str,
        icon: Option<&'static str>,
        dynamic: bool,
        children: &'static [MenuNode],
    },
    Separator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopMenu {
    pub id: &'static str,
    pub title: &'static str,
    pub children: &'static [MenuNode],
}

pub const EMPTY_MENUS: &[TopMenu] = &[];

struct CurrentMenuModel(&'static [TopMenu]);

impl Global for CurrentMenuModel {}

/// 可选兼容回调类型（保留 Rc 形态给测试/扩展使用）。
pub type MenuModelFn = Rc<dyn Fn() -> &'static [TopMenu]>;

/// 安装当前产品菜单数据（由组合根在启动时调用）。
pub fn install_menu_model(cx: &mut App, menus: &'static [TopMenu]) {
    cx.set_global(CurrentMenuModel(menus));
}

/// 当前产品菜单树；未安装时返回空表。
pub fn current_menus(cx: &App) -> &'static [TopMenu] {
    cx.try_global::<CurrentMenuModel>()
        .map(|state| state.0)
        .unwrap_or(EMPTY_MENUS)
}
