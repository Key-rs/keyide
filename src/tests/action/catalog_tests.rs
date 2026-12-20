use super::*;
use crate::action::{ActionRegistry, Group, Kind, Member, Place, present};
// `ActionRegistry::global` 挂在 `ReadGlobal` 上，而 `use super::*` 只带得进 catalog.rs
// 自己的那五个名字。
use gpui_kit::{ReadGlobal, TestAppContext};

#[gpui_kit::test]
fn ids_are_unique_across_the_whole_table(cx: &mut TestAppContext) {
    // 重复 id 会被 register 打回，等价断言：装完表之后唯一性成立、条目规模钉死。
    // 走完整 `crate::app::init` 而不是单调 `action::install`：11·4 起 `install` 在没有
    // 全局面板注册表时窗口组退化成空槽（`src/action/mod.rs` 的 `try_global` 分支），
    // 只有全装配才和真机一致，也就只有它配得上"装配后的总数"这一问。
    cx.update(crate::app::init);
    let count = cx.read(|_cx| {
        // install 的失败走 eprintln，这里用"去重前后一样长"复算唯一性。
        let all = entries();
        let mut seen: Vec<&str> = all.iter().map(|(i, _)| i.as_str()).collect();
        let total = seen.len();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), total, "表里有重复 id");
        total
    });
    assert_eq!(
        count, 526,
        "静态表条目总数 = 507 个菜单叶子动作（R2-07：12 组菜单按 popup=\"true\" 递归树去重后的 IDEA 目录；剔除内部/重复 fallback 项）+ 19 条非菜单入口（kit/编辑器/调试运行/构建快捷动作等）"
    );
    // 装配后的总数同样钉住：静态表瘦身与视图层补上是两件事，只数静态表就看不出
    // "删了 3 条却由注册表现算回 9 条"。这里比 install 用的同一批输入（本表的
    // `entries()` + 全局面板注册表经 `views::members` 现算的成员），再逐条回查 install
    // 装好的那份全局 `ActionRegistry`：少登记一条就红。25 + 9 = 34。
    // 最后一道是**绝对条数**：上面那圈 `entry(...).is_some()` 只证"我数出来的都在表里"，
    // 表里多出一条没人数的（或 `views::entries` 与 `views::members` 分叉出第六条）它看不见。
    // 读的是 `ActionRegistry::entry_count`——生产读点在 `install` 末尾那条零条目闸门里。
    let assembled = cx.read(|cx| {
        let registry = ActionRegistry::global(cx);
        let panels = crate::plugin::Registry::global(cx);
        let static_entries = entries();
        let mut ids: Vec<&str> = static_entries.iter().map(|(i, _)| i.as_str()).collect();
        let window_members = crate::action::views::members(panels);
        ids.extend(window_members.iter().map(|member| match member {
            Member::Action(action) => action.as_str(),
            _ => panic!("窗口组只该有动作成员"),
        }));
        for &entry_id in &ids {
            assert!(
                registry.entry(id(entry_id)).is_some(),
                "装配后全局注册表缺条目 {entry_id}"
            );
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(
            registry.entry_count(),
            ids.len(),
            "注册表条目数必须等于本表静态行 + 窗口组成员，多一条少一条都说明分叉了"
        );
        registry.entry_count()
    });
    assert_eq!(
        assembled, 541,
        "装配后该有 526 条静态 + 15 条按面板注册表现算的窗口组成员（14 条 Activate* + 恢复默认布局）"
    );
    cx.read(|cx| {
        assert!(
            ActionRegistry::global(cx)
                .entry(id("ActivateEditorToolWindow"))
                .is_none(),
            "中心区不是工具窗口，不该被登记成动作"
        );
    });
    // install 之后注册表里落的组数也是可观察量：多一棵、少一棵都说明槽位表被改动了。
    let groups = cx.read(|cx| ActionRegistry::global(cx).groups().len());
    assert_eq!(groups, 12, "装完表注册表就该是钉死的 12 棵顶层组");
}

#[test]
fn every_top_level_group_slot_id_is_paired_with_its_measured_title() {
    // 12 组逐位钉「槽位 id ↔ 中文标题」这一对：只比标题的话，把两组连 id 带标题整对互换
    // 也照样全绿，而槽位 id 正是 11·3 键位表与 11·6 改名批次的主键。
    let groups = top_level(Vec::new());
    let slots: Vec<(&str, &str)> = groups
        .iter()
        .map(|g| {
            let title: &str = g.title.as_ref();
            (g.id.as_str(), title)
        })
        .collect();
    assert_eq!(
        slots,
        [
            ("FileMenu", "文件(F)"),
            ("EditMenu", "编辑(E)"),
            ("ViewMenu", "视图(V)"),
            ("GoToMenu", "导航(N)"),
            ("CodeMenu", "代码(C)"),
            ("RefactoringMenu", "重构(R)"),
            ("BuildMenu", "构建(B)"),
            ("RunMenu", "运行(U)"),
            ("ToolsMenu", "工具(T)"),
            // 第 10 槽的 id 已实测更正（先前是自认的推导值 `Vcs.Import`，那是「启用版本控制
            // 集成」的深子组）：被挂进 MainMenu 的是 `VcsGroups` 本体——
            // `intellij.platform.vcs.impl.jar::META-INF/VcsActions.xml:90` 声明它
            // （`popup="true"`），同组内 `:122` 写 `add-to-group MainMenu after ToolsMenu`；
            // 标题 `Git(G)` 是实测，且该组声明不带 `text=`，显示名来自代码不是 XML（见 spec §11）。
            ("VcsGroups", "Git(G)"),
            ("WindowMenu", "窗口(W)"),
            ("HelpMenu", "帮助(H)"),
        ],
        "槽位 id 与中文标题的配对就是 spec §4.1 的取证，错位要先改 spec"
    );
    // 12 个槽位 id 两两不同：重名会让两棵组合并成一处，菜单栏凭空少一格。
    let mut ids: Vec<&str> = slots.iter().map(|(slot_id, _)| *slot_id).collect();
    let slots_count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), slots_count, "顶层 12 组的槽位 id 必须互不相同");
}

#[test]
fn unverified_ids_are_always_stubs_never_bound() {
    // `unverified:` 是"界面有这行、id 还没钉"的临时标记，绝不允许带动作。
    // 其余四处已在 12·4 钉真 id（NewElementMenu/CMake.CreateLists/LocalHistory/
    // SaveFileAsTemplate），仍是 Stub 行但不再带前缀——这条只守还带前缀的那一行。
    for (entry_id, entry) in entries() {
        if entry_id.as_str().starts_with("unverified:") {
            assert!(
                matches!(entry.kind, Kind::Stub),
                "未钉 id 的行不许是 Live: {}",
                entry_id.as_str()
            );
        }
    }
}

#[gpui_kit::test]
fn stubs_are_visible_in_the_bar_and_the_search_but_grey(cx: &mut TestAppContext) {
    cx.update(crate::action::install);
    cx.read(|cx| {
        // 这一腿是 `the_window_group_starts_empty_and_is_filled_from_the_registry` 名字里
        // "starts empty" 的落点：单独 `action::install`（不走 `app::init`）时
        // `src/action/mod.rs` 里 `install` 取面板注册表的那个 `try_global` 分支（现居 `:298`）
        // 取不到面板注册表，窗口组落空槽。
        // 这一腿守的是装配顺序错了就静默变空槽——生产里 `plugin::install`（src/app.rs:79）
        // 一旦排到 `action::install`（:90）之后，窗口菜单会整条变空而画面不报错，
        // 只有这条断言 + `install` 那句出声拦得住。
        let window = ActionRegistry::global(cx)
            .groups()
            .iter()
            .find(|group| group.id == id("WindowMenu"))
            .expect("12 组里必有窗口组");
        assert!(
            window.children.is_empty(),
            "没有面板注册表时窗口组该退化成空槽（空组照画不消失），实际挂了 {} 条",
            window.children.len()
        );
        let p = present(id("Exit"), Place::MainMenu, cx);
        assert!(p.visible, "菜单里该看得见（spec §1 全列）");
        assert!(!p.enabled, "但点不动");
        assert!(present(id("Exit"), Place::ActionSearch, cx).visible);
        assert!(
            !present(id("kit:ClosePanel"), Place::MainMenu, cx).visible,
            "纯键位动作不进菜单"
        );
    });
}

#[gpui_kit::test]
fn the_window_group_starts_empty_and_is_filled_from_the_registry(cx: &mut TestAppContext) {
    // 名字里的"starts empty"这一腿由上面 `stubs_are_visible_in_the_bar_and_the_search_but_grey`
    // 直接断言：内核测试单独 `action::install` 时没有全局面板注册表，窗口组落空槽
    // （`src/action/mod.rs` 里 `install` 的 `try_global` 分支，现居 `:298`，降级还会出声）；本条则走全装配，
    // 验的是"灌进注册表之后成员真的现算出来了"。
    cx.update(crate::app::init);
    cx.read(|cx| {
        let registry = ActionRegistry::global(cx);
        let window = registry
            .groups()
            .iter()
            .find(|g| g.id == id("WindowMenu"))
            .expect("12 组里必有窗口组");
        let ids: Vec<String> = window
            .children
            .iter()
            .filter_map(|member| match member {
                Member::Action(action) => Some(action.as_str().to_string()),
                Member::Separator => None,
                _ => panic!("窗口组只该有动作成员或分隔线"),
            })
            .collect();
        assert_eq!(
            ids,
            [
                "ActivateProjectToolWindow",   // alt-1
                "ActivateStructureToolWindow", // alt-7
                "ActivateBuildToolWindow",
                "ActivateCommitToolWindow",
                "ActivateDatabaseToolWindow",
                "ActivateDebugToolWindow",
                "ActivateDiffToolWindow",
                "ActivateNotificationsToolWindow",
                "ActivateProblemsToolWindow",
                "ActivatePullRequestsToolWindow",
                "ActivatePythonConsoleToolWindow",
                "ActivateRunToolWindow",
                "ActivateRustToolWindow",
                "ActivateTargetsToolWindow",
                "ActivateTerminalToolWindow", // alt-f12 不算 mnemonic，落字母序
                "ResetToolWindowLayout",
            ],
            "窗口组成员与顺序必须来自注册表 + 平台比较器"
        );
        assert!(
            !ids.iter().any(|s| s.contains("Editor")),
            "中心区不是工具窗口"
        );
    });
}

#[gpui_kit::test]
fn the_three_live_rows_make_their_dock_actions(cx: &mut TestAppContext) {
    // 三条键位指向的动作自 11·4 起由视图层现算（catalog 里不再手写一份），本条因此成了
    // "现算条目带着对的面板载荷"的集成证明：id 与面板名一一对错就会在界面上"点项目聚焦结构"，故钉死。
    // 走全装配而不单调 install：没有面板注册表就没有这三条（见上一条用例的注释）。
    cx.update(crate::app::init);
    let made: Vec<&'static str> = cx.read(|cx| {
        let registry = ActionRegistry::global(cx);
        [
            "ActivateProjectToolWindow",
            "ActivateStructureToolWindow",
            "ActivateTerminalToolWindow",
        ]
        .iter()
        .map(|name| {
            let entry = registry.entry(id(name)).expect("表里必有这条");
            match &entry.kind {
                Kind::Live { make, enabled } => {
                    assert!(enabled(cx), "{} 的 enabled 该放行", name);
                    // `dyn Action` 的 Debug 只报类型名，看不出面板，故走 as_any 反查载荷。
                    make()
                        .as_any()
                        .downcast_ref::<crate::dock::FocusToolWindow>()
                        .map(|focus| focus.0.0)
                        .unwrap_or_else(|| panic!("{name} 发的不是 FocusToolWindow"))
                }
                Kind::Stub => panic!("{name} 不该是 Stub"),
            }
        })
        .collect()
    });
    assert_eq!(
        made,
        ["project", "structure", "terminal"],
        "三条 Activate* 必须各自指向对的面板"
    );
}

#[test]
fn the_table_installs_with_zero_failures() {
    // `install` 的失败只走 eprintln，这里按同一条顺序（先 register 后 contribute）
    // 复算一遍：任何一条返回人话都当场失败——抄表错位就体现在这一句上。
    let mut registry = ActionRegistry::default();
    let mut failures: Vec<String> = Vec::new();
    for (entry_id, entry) in entries() {
        failures.extend(registry.register(entry_id, entry));
    }
    let groups = top_level(Vec::new());
    for group in groups {
        failures.extend(registry.contribute(group));
    }
    assert!(failures.is_empty(), "登记失败: {failures:?}");
    assert_eq!(registry.groups().len(), 12, "顶层就该落 12 组");
    assert_eq!(registry.groups()[0].id, id("FileMenu"), "文件组排第一");
}

/// 把一棵组摊成"界面行序列"：`popup = false` 的容器按 Task 11·5 的 `tree()` 语义并进
/// 父级，popup 子组算一行，分隔线留 `|` 占位——行序、行数、分隔线位置三件事一次钉死。
fn rows(group: &Group) -> Vec<String> {
    let mut out = Vec::new();
    for member in &group.children {
        match member {
            Member::Separator => out.push("|".to_string()),
            Member::Action(entry_id) => out.push(entry_id.as_str().to_string()),
            Member::Group(child) => {
                if child.popup {
                    out.push(child.id.as_str().to_string());
                } else {
                    out.extend(rows(child));
                }
            }
        }
    }
    out
}

#[test]
fn file_menu_rows_are_pinned_in_measured_order() {
    // 行序与分隔线位置以 spec §8.1 的界面实测为准；描述符的分组按 popup 位摊平。
    let groups = top_level(Vec::new());
    let file = groups.first().expect("顶层第一组是文件");
    assert_eq!(
        rows(file),
        [
            "NewElementMenu",
            "OpenFile",
            "RecentProjectListGroup",
            "CloseProject",
            "|",
            "FileMenu.RemoteDevelopmentActions",
            "|",
            "ShowSettings",
            "ShowPlugins",
            "|",
            "CMake.CreateLists",
            "|",
            "FilePropertiesGroup",
            "|",
            "LocalHistory",
            "|",
            "SaveAll",
            "Synchronize",
            "InvalidateCaches",
            "|",
            "ExportImportGroup",
            "TemplateProjectProperties",
            "SaveFileAsTemplate",
            "|",
            "FileExportGroup",
            "Print",
            "|",
            "TogglePowerSave",
            "|",
            "Exit",
        ],
        "文件菜单的行序就是实测那一列，动一行都要先改 spec"
    );
    // 2A 后 `FileExportGroup` 是 popup 子组，`rows()` 对它 push 的仍是组 id（见函数文档），
    // 故行序与行数不变、`ExportToHTML` 不出现在顶层行序列里。
    assert_eq!(
        rows(file).iter().filter(|r| **r != "|").count(),
        FILE_MENU_ROW_COUNT
    );
}

/// spec §8.1 实测串钉的可见行数：11 段共 20 行（不含分隔线）。
const FILE_MENU_ROW_COUNT: usize = 20;

#[test]
fn the_file_menu_has_exactly_the_measured_number_of_rows() {
    // 只数个数的那条只防"多一行/少一行"，钉序那条防不住整段丢失，故单独钉一次。
    let groups = top_level(Vec::new());
    let visible_rows = rows(groups.first().expect("顶层第一组是文件"));
    let visible = visible_rows.iter().filter(|row| *row != "|").count();
    assert_eq!(
        visible, FILE_MENU_ROW_COUNT,
        "文件菜单的可见行数就该是 spec §8.1 的 20 行，少一行即红"
    );
    // 分隔线取**界面实测**的 10 条（spec:148 那条串里 10 个 `|`、11 段），
    // 描述符的 `FileMenu` 直接子项只有 6 条——差的 4 条由 IDEA 侧 add-to-group 带进来，
    // 位置在实测串里已经是观测值，故本表照画面钉，不照描述符钉。
    assert_eq!(
        visible_rows.len() - visible,
        10,
        "文件菜单的分隔线就该是 spec:148 实测的那 10 条"
    );
}

#[gpui_kit::test]
fn export_import_group_is_a_real_submenu_and_no_placeholder_remains(cx: &mut TestAppContext) {
    // 2026-12-21 返工：`管理 IDE 设置` / `将文件另存为模板(L)…` 在 IDEA 实测截图里都是
    // 带箭头的 popup 子菜单组（不是叶子行）；旧表用 `unverified:整组待抄` 占位行冒充
    // 十个顶层菜单，现已全量换成真实目录数据。
    cx.update(crate::action::install);
    let groups = top_level(Vec::new());
    let file = &groups[0];
    let export_import = file
        .children
        .iter()
        .find_map(|m| match m {
            Member::Group(g) if g.id == id("ExportImportGroup") => Some(g),
            _ => None,
        })
        .expect("管理 IDE 设置 是文件菜单里的 popup 子菜单组");
    assert_eq!(export_import.title, "管理 IDE 设置");
    assert!(export_import.popup);
    assert!(
        !export_import.children.is_empty(),
        "管理 IDE 设置子菜单有真实子项"
    );
    let save_template = file
        .children
        .iter()
        .find_map(|m| match m {
            Member::Group(g) if g.id == id("SaveFileAsTemplate") => Some(g),
            _ => None,
        })
        .expect("将文件另存为模板 是文件菜单里的 popup 子菜单组");
    assert_eq!(save_template.title, "将文件另存为模板(L)…");
    assert!(save_template.popup);
    cx.read(|cx| {
        let registry = ActionRegistry::global(cx);
        let first_child = export_import
            .children
            .iter()
            .find_map(|m| match m {
                Member::Action(action) => Some(action.clone()),
                _ => None,
            })
            .expect("管理 IDE 设置 子菜单至少有一个动作行");
        assert!(
            registry.entry(first_child).is_some(),
            "子菜单动作必须在注册表里登记"
        );
        let all = entries();
        assert!(
            all.iter()
                .all(|(entry_id, _)| !entry_id.as_str().starts_with("unverified:")),
            "unverified: 占位合成行彻底退场"
        );
        assert!(
            all.iter().all(|(_, e)| !e.text.contains("成员待抄")),
            "界面可见文案里不得再出现（成员待抄）"
        );
        let open = registry.entry(id("OpenFile")).expect("OpenFile 已登记");
        assert_eq!(open.places, MENU_SEARCH);
        assert_eq!(open.shortcut.as_deref(), None);
        assert!(present(id("OpenFile"), Place::ActionSearch, cx).visible);
        assert!(present(id("OpenFile"), Place::ActionSearch, cx).enabled);
        let save = registry.entry(id("SaveAll")).expect("SaveAll 已登记");
        assert_eq!(
            save.shortcut.as_deref(),
            Some("Ctrl+S"),
            "菜单展示 IDEA 默认快捷键"
        );
    });
}

#[gpui_kit::test]
fn every_file_menu_row_carries_its_measured_text(cx: &mut TestAppContext) {
    // 行序与文案逐行对照 IDEA 2026.3.1 实测截图（.scratch/user-exp-native.png）与中文语言包：
    // 动作行取登记后的呈现文本，popup 子菜单行取组标题（带 › 箭头，不在本数组里加符号）。
    cx.update(crate::action::install);
    let texts: Vec<String> = cx.read(|cx| {
        let file = &top_level(Vec::new())[0];
        file.children
            .iter()
            .filter(|member| !matches!(member, Member::Separator))
            .map(|member| match member {
                Member::Action(entry_id) => present(entry_id.clone(), Place::MainMenu, cx)
                    .text
                    .to_string(),
                Member::Group(group) => group.title.to_string(),
                Member::Separator => unreachable!(),
            })
            .collect()
    });
    assert_eq!(
        texts,
        [
            "新建(N)",
            "打开(O)…",
            "最近的项目(R)",
            "关闭项目(J)",
            "连接到远程…",
            "设置(T)…",
            "插件…",
            "创建 CMakeLists.txt",
            "文件属性",
            "本地历史记录(H)",
            "全部保存(S)",
            "从磁盘全部重新加载",
            "修复 IDE\n使缓存失效…",
            "管理 IDE 设置",
            "新建项目设置",
            "将文件另存为模板(L)…",
            "导出",
            "打印(P)…",
            "省电模式",
            "退出(X)",
        ]
    );
    assert_eq!(texts.len(), FILE_MENU_ROW_COUNT, "文本钉住的就该是 20 行");
}

#[test]
fn file_menu_groups_are_all_popup_submenus() {
    // 实测截图（.scratch/user-exp-native.png）：文件菜单的 8 个子菜单（新建/最近的项目/文件属性/
    // 本地历史记录/管理 IDE 设置/新建项目设置/将文件另存为模板/导出）都带 › 箭头；
    // 旧表摊平的两个容器（FileOpenGroup/FileMainSettingsGroup）已按真实目录展开成叶子/子菜单。
    let groups = top_level(Vec::new());
    assert!(
        groups.iter().all(|g| g.popup),
        "顶层 12 组都是可点开的子菜单"
    );
    let file = &groups[0];
    let submenus: Vec<&Group> = file
        .children
        .iter()
        .filter_map(|m| match m {
            Member::Group(g) => Some(g),
            _ => None,
        })
        .collect();
    let ids: Vec<&str> = submenus.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "NewElementMenu",
            "RecentProjectListGroup",
            "FilePropertiesGroup",
            "LocalHistory",
            "ExportImportGroup",
            "TemplateProjectProperties",
            "SaveFileAsTemplate",
            "FileExportGroup",
        ],
        "文件菜单 8 个 popup 子菜单按实测截图顺序排列"
    );
    for g in &submenus {
        assert!(g.popup, "{} 该是 popup 子菜单", g.id.as_str());
        assert!(!g.title.is_empty(), "{} 必须带实测标题", g.id.as_str());
    }
    assert!(
        file.children
            .iter()
            .all(|m| !matches!(m, Member::Group(g) if !g.popup)),
        "文件菜单不再有摊平容器"
    );
}
