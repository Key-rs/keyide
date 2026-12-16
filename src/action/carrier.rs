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
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::{App, Context, Entity, Menu, MenuItem, ReadGlobal, Subscription};

use crate::action::state::ActionState;
use crate::action::tree::Node;
use crate::action::{ActionRegistry, Kind, Unimplemented};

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
        // `catalog.rs:140-190` 的 `FileMenu` children 里共 20 个 `Member::Action`——
        // `FileOpenGroup` 4 行（`catalog.rs:146-149`）、`FileMainSettingsGroup` 2 行
        // （`:164-165`）、摊平在外的 14 行
        // （`:157,171,173,175,177-179,181-183,185,186,188,190`），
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
        // （`catalog.rs:193-200` 的 `placeholder`）；窗口组的直接成员不来自这张表，而是 `app::init`
        // 之后由视图层按面板注册表现算的 9 条 Live（`views::members`），一条 Stub 都没有。
        // ⇒ 普查到的 Stub 行数必须是 20 + 10 = 30。名单按 id 抄自 `catalog.rs:48-93` 的 `stubs`
        // 表与 `:202-214` 的槽位表（十次 `placeholder(...)` 调用在 `:203-211,213`），期望值从表里数、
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
        // `real_action` 给 Stub 垫的是 `Unimplemented`（`carrier.rs:74`），而模块文档那句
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
        // `to_item` 的 `Node::Submenu` 分支在今天的表上**走不到**（`catalog.rs:13-21` 把带子菜单的
        // 行全建成了 `Member::Action`），故"三级菜单"的投影形状只能合成一棵三层树来证——切片 12
        // 的 File 子树正要吃这条分支。两层组都故意给 `enabled: false`：组不置灰（裁定 C），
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
                            },
                            Node::Item {
                                id: ActionId::new("L4"),
                                title: "四层".into(),
                                icon: None,
                                enabled: false,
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
}
