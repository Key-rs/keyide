use super::*;
use crate::action::tree::Node;
use crate::action::tree::tree;
use crate::action::{ActionId, ActionRegistry, Group, Place, Unimplemented};
use gpui_kit::component::GlobalState;
use gpui_kit::{AppContext as _, Menu, MenuItem, ReadGlobal as _, TestAppContext};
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
    let base = std::env::temp_dir().join(format!("keyide-action-carriers-{}", std::process::id()));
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
        let project = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone();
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
