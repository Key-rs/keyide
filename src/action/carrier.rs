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
    App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Menu, MenuItem,
    ParentElement as _, ReadGlobal as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window,
};

use crate::action::state::ActionState;
use crate::action::tree::Node;
use crate::action::{ActionRegistry, Kind, Place, Unimplemented};
use keyide_platform::commands::CommandToggle;

pub fn to_menus(nodes: &[Node], cx: &App) -> Vec<Menu> {
    nodes
        .iter()
        .filter_map(|node| match node {
            Node::Submenu {
                title, children, ..
            } => Some(Menu {
                name: title.clone(),
                items: children.iter().map(|child| to_item(child, cx)).collect(),
                // 组不置灰：裁定 C（spec §9 待决项 2）。库只接叶子 disabled，写 !enabled 也不画。
                disabled: false,
            }),
            _ => None,
        })
        .collect()
}

fn to_item(node: &Node, cx: &App) -> MenuItem {
    match node {
        Node::Separator => MenuItem::Separator,
        Node::Submenu {
            title, children, ..
        } => MenuItem::Submenu(Menu {
            name: title.clone(),
            items: children.iter().map(|child| to_item(child, cx)).collect(),
            // 同 to_menus：组这一格不写 !enabled（裁定 C）。
            disabled: false,
        }),
        Node::Item {
            id,
            title,
            enabled,
            checked,
            ..
        } => MenuItem::Action {
            name: title.clone(),
            action: real_action(id, cx),
            os_action: None,
            checked: *checked,
            disabled: !enabled,
        },
    }
}

/// Stub 没有动作值可产，垫一个永不被派发的 `Unimplemented`：`MenuItem::Action`
/// 没有"无动作"变体（gpui-0.3.0 `src/platform/app_menu.rs:261-277`）。
pub(crate) fn real_action(id: &crate::action::ActionId, cx: &App) -> Box<dyn gpui_kit::Action> {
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
    let nodes = crate::action::tree::tree(crate::action::Place::MainToolbar, cx);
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
        let bar = crate::theme::title_bar(cx).clone();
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
    let nodes = crate::action::tree::tree(place, cx);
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
pub(crate) enum NativeMenuEntry {
    Separator,
    Item {
        id: crate::action::ActionId,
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

pub(crate) fn native_menu_entries(place: Place, cx: &App) -> Vec<NativeMenuEntry> {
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
    crate::action::tree::tree(place, cx)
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
    nodes
        .iter()
        .map(|node| popup_item(node, window, cx))
        .collect()
}

fn popup_item(node: &Node, window: &mut Window, cx: &mut App) -> PopupMenuItem {
    match node {
        Node::Separator => PopupMenuItem::separator(),
        Node::Submenu {
            title,
            children,
            enabled,
            ..
        } => {
            let label = title.clone();
            let child_nodes = children.clone();
            let submenu = build_submenu(label.clone(), &child_nodes, window, cx);
            PopupMenuItem::submenu(title.clone(), submenu).disabled(!enabled)
        }
        Node::Item {
            id,
            title,
            enabled,
            checked,
            toggle,
            ..
        } => {
            let action = real_action(id, cx);
            if *toggle == CommandToggle::Radio {
                return radio_popup_item(title.to_string(), *checked, !enabled, action);
            }
            PopupMenuItem::new(title.clone())
                .action(action)
                .checked(*checked && *toggle != CommandToggle::None)
                .disabled(!enabled)
        }
    }
}

fn build_submenu(
    label: SharedString,
    children: &[Node],
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupMenu> {
    let items = popup_items(children, window, cx);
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
    action: Box<dyn gpui_kit::Action>,
) -> PopupMenuItem {
    use gpui_kit::component::ActiveTheme as _;
    use gpui_kit::{IntoElement, ParentElement as _, Styled as _, div, px};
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
            gpui_kit::Hsla::transparent_black()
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
    let nodes = crate::action::tree::tree(crate::action::Place::MainMenu, cx);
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

#[cfg(test)]
mod tests {
    use super::*;
    // `ActionId`/`Group` 是换注册表与合成三层树那两条要的；`ActionRegistry`、`Menu`、
    // `MenuItem`、`GlobalState`、`Node` 随 `super::*` 从文件头进来。
    use crate::action::tree::tree;
    use crate::action::{ActionId, Group, Place};
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::commands::CommandToggle;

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
        // 名字里的 "every" 得数得出来，不能只查一行。期望值从表里数、不从被测函数回算：
        // 2A（切片 12·3）后 `catalog.rs:152-216` 的 `FileMenu` children 里顶层摊平
        // `Member::Action` 共 19 个——`FileOpenGroup` 4 行（`catalog.rs:162-165`）、
        // `FileMainSettingsGroup` 2 行（`:180-181`）、摊平在外的 13 行
        // （`:173,187,189,191,193-195,197-199,210,212,214`），第 20 行「导出」
        // 已由 `Member::Action` 升成 popup `Member::Group`（子项 `ExportToHTML`，
        // `:204-209`）⇒ 文件组投影出 19 个顶层条目行 + 1 条 `MenuItem::Submenu`。
        // 这 19 个 id 里 OpenFile/SaveAll/ShowSettings/LocalHistory 是 Live（打开文件夹 /
        // 全部保存 / 设置 / 本地历史记录），其余 15 条仍在 `catalog.rs` 的 `stubs` 名单里、
        // 经 `Entry::stub` 建成 Stub ⇒ 顶层条目行 15 灰、4 亮；`greyed` 按顶层非 Submenu 的
        // 灰行重数——Submenu 自身不算灰行（1C 已定"组不灰"，`to_item` 对子组写死
        // `disabled: false`）。
        let rows = file
            .items
            .iter()
            .filter(|item| matches!(item, MenuItem::Action { .. }))
            .count();
        let greyed = file
            .items
            .iter()
            .filter(|item| matches!(item, MenuItem::Action { disabled: true, .. }))
            .count();
        assert_eq!(
            rows, 19,
            "文件组该投影出 19 个顶层条目行（分隔线与子菜单不计）"
        );
        assert_eq!(
            greyed, 15,
            "19 个顶层条目行里 4 条 Live（OpenFile/SaveAll/ShowSettings/LocalHistory）亮、15 条 Stub 灰"
        );
        // 2A 后文件组恰有 1 条 Submenu——「导出」，其子项恰 1 条且是灰的 Stub 行。
        let submenus: Vec<&Menu> = file
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Submenu(menu) => Some(menu),
                _ => None,
            })
            .collect();
        assert_eq!(submenus.len(), 1, "文件组该恰有 1 条二级菜单");
        assert_eq!(submenus[0].name, "导出");
        assert!(!submenus[0].disabled, "组不置灰（裁定 C）");
        let MenuItem::Action {
            name: child_name,
            disabled: child_disabled,
            ..
        } = &submenus[0].items[0]
        else {
            panic!("导出组的唯一子项该是条目行");
        };
        assert_eq!(child_name, "将文件或选区导出到 HTML(H)…");
        assert!(*child_disabled, "ExportToHTML 是 Stub，该置灰");
        assert_eq!(submenus[0].items.len(), 1, "导出组只有一个子项");
        // 名字里的 "every" 要覆盖十二个顶层组，不能只数文件组那一格。逐组普查的期望值取自**数据**：
        // `catalog::top_level` 的直接成员里共 30 个 `Member::Action`——文件组 19 个顶层摊平行
        // （上面已逐行数过）+ 子项 `ExportToHTML` 1 个（`catalog.rs:208`，嵌在 popup 组里，
        // 普查只走各组的直接条目行、不深入 Submenu，故它不在普查面上），另外十个占位槽各 1 个、
        // 且十行引用的是同一个 id `unverified:整组待抄`（`catalog.rs:217-226` 的 `placeholder`）；
        // 窗口组的直接成员不来自这张表，而是 `app::init` 之后由视图层按面板注册表现算的 9 条 Live
        // （`views::members`），一条 Stub 都没有。⇒ 普查到的 Stub 行数必须是 15 + 10 = 25。
        // 名单按 id 抄自 `catalog.rs:53-109` 的 `stubs` 表与 `:227-240` 的槽位表（十次
        // `placeholder(...)` 调用在 `:229-237,239`），去掉已升 Live 的 OpenFile、SaveAll、
        // ShowSettings 与 LocalHistory；期望值从表里数、不从被测投影函数回算；把 id 换成标题
        // 走的是登记时算好的 `Entry::text`，与 `to_item` 无关。
        const STUB_IDS: &[&str] = &[
            "NewElementMenu",
            "RecentProjectListGroup",
            "CloseProject",
            "FileMenu.RemoteDevelopmentActions",
            "ShowPlugins",
            "CMake.CreateLists",
            "FilePropertiesGroup",
            "Synchronize",
            "InvalidateCaches",
            "ExportImportGroup",
            "TemplateProjectProperties",
            "SaveFileAsTemplate",
            "FileExportGroup",
            "ExportToHTML",
            "Print",
            "TogglePowerSave",
            "Exit",
            "unverified:整组待抄",
        ];
        let stub_texts: Vec<String> = cx.read(|cx| {
            let registry = crate::action::ActionRegistry::global(cx);
            STUB_IDS
                .iter()
                .map(|stub_id| {
                    registry
                        .entry(ActionId::new(*stub_id))
                        .unwrap_or_else(|| panic!("Stub 名单里的 {stub_id} 没登记"))
                        .text
                        .to_string()
                })
                .collect()
        });
        assert_eq!(
            stub_texts.len(),
            18,
            "Stub 名单去重后该有 18 个 id（文件组 15 个顶层 + 导出组行 FileExportGroup + 导出子项 ExportToHTML + 十个占位槽共用的那 1 个）"
        );
        let mut surveyed = 0usize;
        for group in &menus {
            for item in &group.items {
                if let MenuItem::Action { name, disabled, .. } = item
                    && stub_texts.iter().any(|text| text == name)
                {
                    assert!(
                        disabled,
                        "组 {} 里的 Stub 行「{name}」在投影里必须是灰的",
                        group.name
                    );
                    surveyed += 1;
                }
            }
        }
        assert_eq!(
            surveyed, 25,
            "十二组逐组普查：文件组 15 个顶层 Stub 行 + 十个占位槽各 1 行都是 Stub，实测 {surveyed}"
        );
    }

    #[gpui_kit::test]
    fn a_stub_row_carries_the_undispatchable_placeholder(cx: &mut TestAppContext) {
        // `real_action` 给 Stub 垫的是 `Unimplemented`（`carrier.rs:74`），而模块文档那句
        // "垫一个**永不被派发**的 Unimplemented"里有两半：不被派发靠 `disabled`（上一条用例已数过
        // 19 个顶层 Stub 行全灰，见上一条用例的数法注释），载荷是什么这一半今天全仓无人读过——变异探针 P24 单跑实测：把那一格换成
        // 一个真能派发的 `FocusToolWindow`，156 条一条不红。灰行在 kit 里仍会被键盘走到，
        // 载荷接错动作就是"按下去聚焦了不相干的面板"，故补这条。
        cx.update(crate::app::init);
        let menus = cx.read(|cx| to_menus(&tree(Place::MainMenu, cx), cx));
        let file = menus.iter().find(|m| m.name == "文件(F)").expect("文件组");
        let payloads: Vec<(String, bool, bool)> = file
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, action, .. } => Some((
                    name.to_string(),
                    action.as_any().is::<Unimplemented>(),
                    action
                        .as_any()
                        .is::<crate::workspace_actions::OpenFolderAction>()
                        || action
                            .as_any()
                            .is::<crate::workspace_actions::SaveAllAction>()
                        || action
                            .as_any()
                            .is::<crate::settings_actions::ShowSettingsAction>()
                        || action
                            .as_any()
                            .is::<crate::workspace_actions::ShowLocalHistoryAction>(),
                )),
                _ => None,
            })
            .collect();
        // 2A 后文件组顶层条目行 19 个（「导出」行升成了 Submenu、`ExportToHTML` 嵌在其中，
        // 都不进这份 `filter_map`）。当前 OpenFile/SaveAll/ShowSettings/LocalHistory 是 Live，
        // 载荷是各自动作；其余 15 条 Stub 的载荷必须是 Unimplemented。
        assert_eq!(
            payloads.len(),
            19,
            "文件组该有 19 个顶层条目行（分隔线与子菜单不计），实测 {}",
            payloads.len()
        );
        let mut live = 0usize;
        for (name, is_placeholder, is_live) in &payloads {
            if *is_live {
                live += 1;
                assert!(
                    !*is_placeholder,
                    "文件组的「{name}」是 Live 动作，不该垫 Unimplemented"
                );
                assert!(
                    name == "打开(O)…"
                        || name == "全部保存(S)"
                        || name == "设置(I)…"
                        || name == "本地历史记录(U)",
                    "文件组里只有这四条 Live，冒出别的：{name}"
                );
            } else {
                assert!(
                    *is_placeholder,
                    "文件组的「{name}」是 Stub，载荷必须是 Unimplemented"
                );
            }
        }
        assert_eq!(
            live, 4,
            "OpenFile / SaveAll / ShowSettings / LocalHistory 四条 Live 行"
        );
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
            // `refresh` 写了**两条**路（`cx.set_menus` 给原生菜单那条，`set_app_menus` 给 kit
            // 自绘读的快照），而上面那段注释讲的就是"两条都要喂齐，别留一半新一半旧"——只读快照
            // 那一半等于没断。通道：`App::get_menus()`（gpui-0.3.0 `src/app.rs:3170`，
            // `set_menus` 在 `:3164`），测试后端 `src/platform/test/platform.rs:756` 的 `set_menus`
            // 真存、`:760` 的 `get_menus` 原样返回。库侧行号一律按**注册表那份**取（`Cargo.lock`
            // 里 gpui 0.3.0 带 `source = registry+…`，gpui-kit 只把 kit 自己做成 path 依赖，
            // 编译吃的就是注册表）；本机 gpui 克隆的同名四处在 `:3166`/`:3172` 与 `:686`/`:690`，
            // 只作漂移附注，不作引用锚点。
            let native: Vec<String> = cx
                .get_menus()
                .expect("set_menus 写过就该读得到")
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(native, names, "两条通路喂的必须是同一份内容");
            drop(bar);
        });
    }

    #[gpui_kit::test]
    fn refresh_recomputes_from_the_registry_after_a_state_change(cx: &mut TestAppContext) {
        // `refresh` 的对外承诺是"状态变更即重算"；生产里触发它的是 `install_bar` 首灌与 `watch`
        // 的观察者回调（订阅腿由 `watch_recomputes_the_snapshot_after_a_state_bump` 钉）。这条把
        // 重算本身落在 `refresh` 上：建条之后换一份只含 1 组的注册表再 `refresh`，快照与原生两条路
        // 都得跟上。
        cx.update(crate::app::init);
        cx.update(|cx| {
            let bar = install_bar(cx);
            assert_eq!(GlobalState::global(cx).app_menus().len(), 12);
            let mut registry = ActionRegistry::default();
            // `contribute` 返回"失败原因"，`None` 才是收下了。
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("SoloMenu"),
                        "唯一(U)",
                        true,
                        Vec::new(),
                    ))
                    .is_none(),
                "空组没有子项可校验，该收得下"
            );
            cx.set_global(registry);
            refresh(cx, &bar);
            let names: Vec<String> = GlobalState::global(cx)
                .app_menus()
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(
                names,
                vec!["唯一(U)".to_string()],
                "refresh 必须重算，不能吃初值"
            );
            let native: Vec<String> = cx
                .get_menus()
                .expect("原生那条路也得跟着重算")
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(native, names, "重算之后两边仍须一致");
            drop(bar);
        });
    }

    #[gpui_kit::test]
    fn a_nested_submenu_projects_to_a_submenu_item(cx: &mut TestAppContext) {
        // 2A（切片 12·3）后 `to_item` 的 `Node::Submenu` 分支在真表上已被「导出」走到
        // （`catalog.rs:204-209`），本条继续用合成三层树钉三、四层的形状——`ExportToHTML`
        // 那条腿另由 `the_projection_keeps_every_stub_disabled` 的 Submenu 断言覆盖。
        // 两层组都故意给 `enabled: false`：组不置灰（裁定 C），
        // 投影出来必须仍是 `disabled: false`；叶子照旧按 `enabled` 投影（三层 true、四层 false）。
        cx.update(crate::app::init);
        let menus = cx.read(|cx| {
            to_menus(
                &[Node::Submenu {
                    id: ActionId::new("L1"),
                    title: "一层".into(),
                    icon: None,
                    enabled: false,
                    children: vec![Node::Submenu {
                        id: ActionId::new("L2"),
                        title: "二层".into(),
                        icon: None,
                        enabled: false,
                        children: vec![
                            Node::Item {
                                id: ActionId::new("L3"),
                                title: "三层".into(),
                                icon: None,
                                enabled: true,
                                checked: false,
                                toggle: CommandToggle::None,
                            },
                            Node::Item {
                                id: ActionId::new("L4"),
                                title: "四层".into(),
                                icon: None,
                                enabled: false,
                                checked: false,
                                toggle: CommandToggle::None,
                            },
                        ],
                    }],
                }],
                cx,
            )
        });
        assert!(!menus[0].disabled, "顶层组不随 enabled 置灰（裁定 C）");
        let MenuItem::Submenu(inner) = &menus[0].items[0] else {
            panic!("二层该投影成 MenuItem::Submenu")
        };
        assert_eq!(inner.name, "二层");
        assert!(!inner.disabled, "嵌套组也不随 enabled 置灰（裁定 C）");
        let MenuItem::Action { name, disabled, .. } = &inner.items[0] else {
            panic!("三层该投影成 MenuItem::Action")
        };
        assert_eq!(name, "三层");
        assert!(!disabled, "enabled:true 的叶子行该是亮的");
        let MenuItem::Action { name, disabled, .. } = &inner.items[1] else {
            panic!("四层该投影成 MenuItem::Action")
        };
        assert_eq!(name, "四层");
        assert!(
            disabled,
            "enabled:false 的叶子行仍要置灰（裁定只删组级两格写入，叶子那格不动）"
        );
    }

    #[gpui_kit::test]
    fn an_empty_top_group_projects_kept_and_never_greyed(cx: &mut TestAppContext) {
        // 空组在载体侧的落点（裁定 C）：`to_menus` 照画它（`items` 为空）且不置灰。
        // 内核那一侧 `Node::Submenu.enabled == false` 由 `tree.rs` 的
        // `an_empty_top_slot_is_kept_and_never_disappears` 钉；本条钉投影不把组写成 `disabled`。
        cx.update(|cx| {
            let mut registry = ActionRegistry::default();
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("EmptyMenu"),
                        "空组(E)",
                        true,
                        Vec::new(),
                    ))
                    .is_none(),
                "空 popup 组没有子项可校验，该收得下"
            );
            cx.set_global(registry);
        });
        let menus = cx.read(|cx| to_menus(&tree(Place::MainMenu, cx), cx));
        assert_eq!(menus.len(), 1, "空顶层组该照画、不消失");
        assert_eq!(menus[0].name, "空组(E)");
        assert!(menus[0].items.is_empty(), "空组底下不该垫任何行");
        assert!(!menus[0].disabled, "空组不置灰（裁定 C：载体不投影组级灰）");
    }

    struct Host;

    #[gpui_kit::test]
    fn watch_recomputes_the_snapshot_after_a_state_bump(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let (bar, _host) = cx.update(|cx| {
            let bar = install_bar(cx);
            let watched = bar.clone();
            // `observe_global` 挂在实体上（`Workspace` 在生产里就是这个宿主）；实体句柄要拿在
            // 手里保活，drop 了订阅随实体一起失效。
            let host = cx.new(move |cx| {
                watch(cx, &watched).detach();
                Host
            });
            (bar, host)
        });
        // 只换注册表、不 bump：观察者认的是 `ActionState`，别的全局变了不该重算。
        cx.update(|cx| {
            let mut registry = ActionRegistry::default();
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("SoloMenu"),
                        "唯一(U)",
                        true,
                        Vec::new(),
                    ))
                    .is_none(),
                "空组没有子项可校验，该收得下"
            );
            cx.set_global(registry);
        });
        cx.read(|cx| {
            assert_eq!(
                GlobalState::global(cx).app_menus().len(),
                12,
                "没 bump 之前快照不许动"
            );
        });
        cx.update(|cx| {
            assert_eq!(crate::action::state::bump(cx), 1);
        });
        cx.read(|cx| {
            let names: Vec<String> = GlobalState::global(cx)
                .app_menus()
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(
                names,
                vec!["唯一(U)".to_string()],
                "bump 之后 watch 的回调必须把快照重算成新注册表的样子"
            );
            let native: Vec<String> = cx
                .get_menus()
                .expect("原生那条路也得跟着重算")
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(native, names, "重算之后两条通路仍须一致");
        });
        drop(bar);
    }

    #[derive(Clone)]
    struct UiCalls(std::rc::Rc<std::cell::RefCell<Vec<String>>>);

    struct UiPlugin {
        calls: UiCalls,
    }

    impl keyide_platform::plugin::Plugin for UiPlugin {
        fn descriptor(&self) -> keyide_platform::plugin::PluginDescriptor {
            keyide_platform::plugin::PluginDescriptor::new("ui-plugin", "UI Plugin", "1.0")
        }

        fn contribute(&self, host: &mut keyide_platform::plugin::PluginHost<'_>) {
            use keyide_platform::commands::{
                CommandAvailability, CommandContribution, DATA_SELECTED_PATH,
            };
            let calls = self.calls.clone();
            crate::action::contribute_plugin_action(
                host,
                CommandContribution::new(
                    "Ui.ToolbarCheck",
                    "工具栏复选",
                    &[Place::MainToolbar],
                    move |ctx| {
                        calls.0.borrow_mut().push(format!(
                            "toolbar:{}",
                            ctx.data(DATA_SELECTED_PATH).unwrap_or_default()
                        ));
                    },
                )
                .with_checkbox()
                .with_update(|ctx| CommandAvailability {
                    visible: ctx.place() == Some(Place::MainToolbar),
                    enabled: true,
                    checked: ctx.project().is_some(),
                }),
            );
            crate::action::contribute_plugin_action(
                host,
                CommandContribution::new(
                    "Ui.ToolbarRadio",
                    "工具栏单选",
                    &[Place::MainToolbar],
                    |_| {},
                )
                .with_radio()
                .with_update(|ctx| CommandAvailability {
                    visible: ctx.place() == Some(Place::MainToolbar),
                    enabled: true,
                    checked: false,
                }),
            );
            crate::action::contribute_plugin_action(
                host,
                CommandContribution::new("Ui.EditorCtx", "右键动作", &[Place::EditorPopup], |_| {})
                    .with_checkbox()
                    .with_update(|ctx| CommandAvailability {
                        visible: ctx.place() == Some(Place::EditorPopup),
                        enabled: true,
                        checked: true,
                    }),
            );
            crate::action::contribute_plugin_action(
                host,
                CommandContribution::new(
                    "Ui.ToolwindowCtx",
                    "工具窗动作",
                    &[Place::ToolwindowPopup],
                    |_| {},
                )
                .with_radio()
                .with_update(|ctx| CommandAvailability {
                    visible: ctx.place() == Some(Place::ToolwindowPopup),
                    enabled: true,
                    checked: true,
                }),
            );
        }
    }

    #[gpui_kit::test]
    fn plugin_actions_reach_toolbar_context_menu_and_toolwindow_menu(cx: &mut TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        use gpui_kit::{AnyWindowHandle, px, size};
        let base =
            std::env::temp_dir().join(format!("keyide-action-carriers-{}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("project");
        let config = base.join("config");
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("README.md");
        std::fs::write(&file, "# demo\n").unwrap();
        let calls = UiCalls(std::rc::Rc::new(std::cell::RefCell::new(Vec::new())));
        let plugin = UiPlugin {
            calls: calls.clone(),
        };
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin])
                .expect("装配文件夹工程");
        });
        cx.run_until_parked();
        let mut slot = None;
        let handle: AnyWindowHandle = cx
            .open_window(size(px(1384.), px(992.)), |window, cx| {
                let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
                slot = Some(view.clone());
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            let project = crate::kernel::project(cx).expect("工程").clone();
            let vfs = project.vfs().clone();
            let editor = crate::workspace_session::editor(cx).expect("编辑器会话");
            editor
                .update(cx, |session, cx| session.open_file(&file, &vfs, window, cx))
                .expect("打开 README");
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find("action-toolbar-Ui.ToolbarCheck").label(),
                Some("工具栏复选（已勾选）")
            );
            assert_eq!(
                window.find("action-toolbar-Ui.ToolbarRadio").label(),
                Some("工具栏单选")
            );
            window.click("action-toolbar-Ui.ToolbarCheck", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let expected = format!("toolbar:{}", file.display());
        assert_eq!(
            calls.0.borrow().first().map(String::as_str),
            Some(expected.as_str()),
            "工具栏点击应派发插件动作，并把选中文件路径送入 CommandContext"
        );

        cx.read(|cx| {
            let entries = native_menu_entries(Place::EditorPopup, cx);
            let labels: Vec<String> = entries
                .iter()
                .filter_map(|entry| match entry {
                    NativeMenuEntry::Item { label, .. } => Some(label.to_string()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                labels,
                ["在文件中高亮用法", "重命名符号", "参数信息", "右键动作"]
            );
            let plugin_item = entries
                .iter()
                .find(|entry| {
                    matches!(entry, NativeMenuEntry::Item { id, .. } if id.as_str() == "Ui.EditorCtx")
                })
                .expect("插件右键项应进入 NativeMenu 模型");
            assert!(matches!(
                plugin_item,
                NativeMenuEntry::Item {
                    disabled: false,
                    checked: true,
                    ..
                }
            ));
            let tree = tree(Place::ToolwindowPopup, cx);
            assert!(tree.iter().any(|node| matches!(
                node,
                Node::Item { id, checked: true, toggle: CommandToggle::Radio, .. }
                    if id.as_str() == "Ui.ToolwindowCtx"
            )));
        });

        cx.update_window(handle, |_, window, cx| {
            cx.set_global(crate::dock::ToolwindowMenuAnchor { x: 120., y: 80. });
            window.dispatch_action(
                Box::new(crate::dock::OpenToolwindowMenu(crate::plugin::PanelName(
                    "project",
                ))),
                cx,
            );
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("workspace-action-popup").is_some(),
                "工具窗口菜单动作应打开根视图动作弹层"
            );
        })
        .unwrap();
        let _ = base;
    }
}
