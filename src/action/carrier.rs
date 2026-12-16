//! 第一个消费者：常驻菜单栏。`Vec<Node>` → kit `Vec<Menu>` → `GlobalState` 快照 + `reload`。
//!
//! kit 的 `AppMenuBar` 是静态快照（`reload` 从 `GlobalState::app_menus()` 整棵 clone，
//! `crates/component/src/menu/app_menu_bar.rs:51-60`）。本层不改库，用**状态变更即重算**补掉
//! 那个"点开不重算"的缺陷：`refresh` 是唯一入口，谁的状态变了谁调它。
//!
//! **组级灰态在这个载体上落不了地**（库侧事实，不是本层的取舍）：kit 只接住叶子那一格的
//! `disabled`——`crates/component/src/menu/popup_menu.rs:895-908` 把 `OwnedMenuItem::Action` 的
//! `disabled` 交给 `.disabled(...)`（解构从 `:895` 起，那一格落在 `:907`），而 `:122-129` 的
//! `submenu()` 构造时写死 `disabled: false`、
//! `:914-917` 把 `OwnedMenuItem::Submenu` 交给它时丢掉 `submenu.disabled`；顶层
//! `crates/component/src/menu/app_menu_bar.rs` 全文不出现 `disabled`。⇒ 本文件为组写的那两格
//! `disabled: !enabled`（顶层 `Menu` 与嵌套 `MenuItem::Submenu`）今天是"内核算得出、载体不画"，
//! spec §1/§5 的"空组置灰"只兑现了"不消失"。库只读、没有别的合法通路，故写入照留、差形记档，
//! 并作为切片 12 的库侧议题。
//!
//! **那三条出路的可行性已核过（2026-12-16 读库，全带 path:line）**：缺的不是能力而是这一条转换路。
//! 库本身会画也会拦禁用子菜单——`PopupMenuItem::submenu()`（`:122-129`）写死 `disabled: false`，
//! 但 `PopupMenuItem::disabled` 的 Submenu 臂在 `:206-208` 改得动它；渲染端 `:1574-1586` 对
//! `disabled` 的 submenu 既挂灰态又不注册 `on_click`，悬停也不开（`on_hover` 里 `clickable` 为假时
//! 把选中位清空，`:1392-1416`；实测用例 `a_disabled_submenu_does_not_open_on_hover`，`:2297`）。
//! 逐条建项的公开入口都在：`PopupMenu::item(impl Into<PopupMenuItem>)` `:824`、
//! `PopupMenuItem::new(...).disabled(bool)` `:198`、带图标的 `submenu_with_icon` `:798`。
//! ⇒ **出路「载体自绘子菜单」不需要改库**，但"自绘"这个词把它说小了：在常驻条这个载体上
//! `AppMenuBar` 是个**封闭控件**——行实体 `AppMenu` 是 `pub(super)`（`app_menu_bar.rs:148,159`）、
//! render 硬编码 `.children(self.menus.clone())`（`:141`）、数据到菜单的转换 `with_menu_items`
//! 也是 `pub(super)`（`popup_menu.rs:884`），**没有任何注入缝**。所以这条路是**替换**
//! 本文件 `install_bar` 返回的 `Entity<AppMenuBar>`（连同 `src/workspace.rs:37`、
//! `src/chrome/title_bar.rs:16` 两个挂点），并把库栏那些私有行为重写一遍：左右键导航、
//! 激活时 hover 切换、action context 存取、横向滚动遮罩（`app_menu_bar.rs:68-96,143,255`）；
//! 另外 `ExtendBeyondWindow` 是 `pub(crate)`（`beyond_window.rs:10`），自绘弹层画不出窗口边界，
//! 而库栏用了它（`app_menu_bar.rs:312`，那个 `deferred(anchored()...)` 块从 `:300` 起）。
//! 公开锚定通路确实现成：`DropdownMenu`
//! （`menu/dropdown_menu.rs:12,33`）、`ContextMenuExt`（`context_menu.rs:60,97`）、
//! 裸 `deferred(anchored()...)`。代价与取证的全表在 spec §9 待决项 2。
//! 出路「改库」最小改动面仍只在 `:914-917` 那一格补传
//! `submenu.disabled`（顶层横条是否该灰另属 `app_menu_bar.rs`，它今天连 `disabled` 这个词都没有）。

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
///
/// 调用方现状：生产里今天只有 `install_bar` 内部这一次（装配时首灌），**没有状态变更触发点**——
/// 面板集合在 `app::init` 之后不再变，接到 dock 订阅上只会重算出同一份表。署名对象是切片 12 的
/// 状态变更点（工具窗口开合、面板增减、主题切换），届时接进那些事件处理器里；口径见
/// `src/workspace.rs` 的 `app_menu_bar` 字段文档。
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
        // 名字里的 "every" 得数得出来，不能只查一行。期望值从表里数、不从被测函数回算：
        // `catalog.rs:129-179` 的 `FileMenu` children 里共 20 个 `Member::Action`——
        // `FileOpenGroup` 4 行（`catalog.rs:135-138`）、`FileMainSettingsGroup` 2 行
        // （`:153-154`）、摊平在外的 14 行
        // （`:146,160,162,164,166-168,170-172,174,175,177,179`），
        // 而这 20 个 id 全在 `catalog.rs:48-93` 的 `stubs` 名单里、经 `Entry::stub` 建成 Stub
        // ⇒ 文件组投影出来的条目行**全部**是灰的。两个非 popup 子组摊平 ⇒ 这里不该有 Submenu。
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
        assert_eq!(rows, 20, "文件组该投影出 20 个条目行（分隔线不计）");
        assert_eq!(
            greyed, 20,
            "20 行全是 Stub ⇒ 一行都不许是亮的（把 to_item 的 disabled 写成常量就会红在这里）"
        );
        assert!(
            file.items
                .iter()
                .all(|item| !matches!(item, MenuItem::Submenu { .. })),
            "文件组那两个子组是非 popup ⇒ 该摊平成平铺行，不该出现二级菜单"
        );
        // 名字里的 "every" 要覆盖十二个顶层组，不能只数文件组那一格。逐组普查的期望值取自**数据**：
        // `catalog::top_level` 的直接成员里共 30 个 `Member::Action`——文件组 20 个（上面已逐行数过），
        // 另外十个占位槽各 1 个、且十行引用的是同一个 id `unverified:整组待抄`
        // （`catalog.rs:182-189` 的 `placeholder`）；窗口组的直接成员不来自这张表，而是 `app::init`
        // 之后由视图层按面板注册表现算的 9 条 Live（`views::members`），一条 Stub 都没有。
        // ⇒ 普查到的 Stub 行数必须是 20 + 10 = 30。名单按 id 抄自 `catalog.rs:48-93` 的 `stubs`
        // 表与 `:191-203` 的槽位表（十次 `placeholder(...)` 调用在 `:192-200,202`），期望值从表里数、
        // 不从被测投影函数回算；把 id 换成标题走的是
        // 登记时算好的 `Entry::text`，与 `to_item` 无关。
        const STUB_IDS: &[&str] = &[
            "unverified:新建(N)",
            "OpenFile",
            "RecentProjectListGroup",
            "CloseProject",
            "FileMenu.RemoteDevelopmentActions",
            "ShowSettings",
            "ShowPlugins",
            "unverified:创建 CMakeLists.txt",
            "FilePropertiesGroup",
            "unverified:本地历史记录(U)",
            "SaveAll",
            "Synchronize",
            "InvalidateCaches",
            "ExportImportGroup",
            "TemplateProjectProperties",
            "unverified:将文件另存为模板(L)…",
            "FileExportGroup",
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
            21,
            "Stub 名单去重后该有 21 个 id（文件组 20 + 十个占位槽共用的那 1 个）"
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
            surveyed, 30,
            "十二组逐组普查：文件组 20 行 + 十个占位槽各 1 行都是 Stub，实测 {surveyed}"
        );
    }

    #[gpui_kit::test]
    fn a_stub_row_carries_the_undispatchable_placeholder(cx: &mut TestAppContext) {
        // `real_action` 给 Stub 垫的是 `Unimplemented`（`carrier.rs:97`），而模块文档那句
        // "垫一个**永不被派发**的 Unimplemented"里有两半：不被派发靠 `disabled`（上一条用例已数过
        // 20 行全灰），载荷是什么这一半今天全仓无人读过——变异探针 P24 单跑实测：把那一格换成
        // 一个真能派发的 `FocusToolWindow`，156 条一条不红。灰行在 kit 里仍会被键盘走到，
        // 载荷接错动作就是"按下去聚焦了不相干的面板"，故补这条。
        cx.update(crate::app::init);
        let menus = cx.read(|cx| to_menus(&tree(Place::MainMenu, cx), cx));
        let file = menus.iter().find(|m| m.name == "文件(F)").expect("文件组");
        let payloads: Vec<(String, bool)> = file
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, action, .. } => {
                    Some((name.to_string(), action.as_any().is::<Unimplemented>()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            payloads.len(),
            20,
            "文件组该有 20 个条目行（分隔线与子菜单不计），实测 {}",
            payloads.len()
        );
        for (name, is_placeholder) in &payloads {
            assert!(
                *is_placeholder,
                "文件组的「{name}」是 Stub，载荷必须是 Unimplemented，实测是别的动作类型"
            );
        }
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
        // `refresh` 的对外承诺是"状态变更即重算"，而生产里它今天只在 `install_bar` 内部被调一次
        // （那次内容必然还是初值）。这条把承诺换成断言：建条之后换一份只含 1 组的注册表再
        // `refresh`，快照与原生两条路都得跟上。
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
        // `to_item` 的 `Node::Submenu` 分支在今天的表上**走不到**（`catalog.rs:13-21` 把带子菜单的
        // 行全建成了 `Member::Action`），故"三级菜单"的投影形状只能合成一棵三层树来证——切片 12
        // 的 File 子树正要吃这条分支。灰态落在组上只断内核（库侧不读，见模块文档）。
        cx.update(crate::app::init);
        let menus = cx.read(|cx| {
            to_menus(
                &[Node::Submenu {
                    id: ActionId::new("L1"),
                    title: "一层".into(),
                    icon: None,
                    enabled: true,
                    children: vec![Node::Submenu {
                        id: ActionId::new("L2"),
                        title: "二层".into(),
                        icon: None,
                        enabled: false,
                        children: vec![Node::Item {
                            id: ActionId::new("L3"),
                            title: "三层".into(),
                            icon: None,
                            enabled: true,
                        }],
                    }],
                }],
                cx,
            )
        });
        let MenuItem::Submenu(inner) = &menus[0].items[0] else {
            panic!("二层该投影成 MenuItem::Submenu")
        };
        assert_eq!(inner.name, "二层");
        assert!(inner.disabled, "enabled:false 该投影成 disabled:true");
        let MenuItem::Action { name, disabled, .. } = &inner.items[0] else {
            panic!("三层该投影成 MenuItem::Action")
        };
        assert_eq!(name, "三层");
        assert!(!disabled);
    }
}
