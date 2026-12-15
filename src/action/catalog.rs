//! 抄来的表（spec §4.1 / §8.1）。中文标题全部来自本机合并态实测，零自创词。
//!
//! id 前缀 `unverified:` = 界面有这行、但描述符里还没钉到 id 的条目。它**只允许出现在
//! Stub 上**（Step 4 有断言），后续切片把真 id 钉出来后整批改名，结构一行不动。
//!
//! 取证出处：`platform/platform-impl/resources/idea/PlatformActions.xml` 的 `MainMenu`
//! 在 368 行、`FileMenu` 整棵在 369-436 行（`FileOpenGroup` 370、`FileMainSettingsGroup` 388、
//! `FilePropertiesGroup` 393、`ExportImportGroup` 412、`FileOtherSettingsGroup` 418、
//! `PrintExportGroup` 423、`FileExportGroup` 425、`PowerSaveGroup` 430、`Exit` 435）。
//! 顶层 12 组的槽位序按 spec §4.1（平台直接子项 + 5 处 `add-to-group` 锚点展开，
//! 并与本机菜单栏 43px 带的 12 个标题团块逐位吻合）。
//!
//! **popup 子组这一期一律建成 Stub 行**：`unverified:新建(N)`、`RecentProjectListGroup`、
//! `FilePropertiesGroup`、`ExportImportGroup`、`unverified:将文件另存为模板(L)…`、
//! `FileExportGroup` 这 6 行本期恒灰、点开无内容——它们在描述符里是 popup 组，但本表把它们
//! 建成 `Member::Action` 而不是 `Member::Group`，所以 11·5 的 `tree()` 不会为它们展开二级
//! 弹层，读者不要当它们是能展开的 Submenu。二级弹层随各组子项的抄表在切片 12 落。

use crate::action::{ActionId, Entry, Group, Member, Place};

/// 平台 `searchable` 默认为真 ⇒ 菜单里看得见的行，命令面板也该看得见（spec §7）。
/// 只占键位的库动作不建常量——`Entry::shortcut_only` 内部就是空位集（`src/action/mod.rs`）。
pub const MENU_SEARCH: &[Place] = &[Place::MainMenu, Place::ActionSearch];

/// 平台 `searchable="false"` 的组行不进命令面板位集（`PlatformActions.xml:412,420`）：
/// 该属性只把**组自身**排除出 Search Everywhere，组内子项照旧可见，故这里只裁行不裁子树。
/// `:388` 的 `FileMainSettingsGroup` 同样带 `searchable="false"`，但它是非 popup 容器，
/// 摊平后本身不出行，因此没有需要改用本位集的行。
pub const MENU_ONLY: &[Place] = &[Place::MainMenu];

pub fn id(name: &str) -> ActionId {
    ActionId::new(name)
}

pub fn entries() -> Vec<(ActionId, Entry)> {
    // (id, 界面文本)。id 一律逐字抄描述符；文本逐字抄 spec §8.1。
    let stubs: &[(&str, &str)] = &[
        // —— File / FileOpenGroup（非 popup 组，摊平进文件菜单）
        ("unverified:新建(N)", "新建(N)"),
        ("OpenFile", "打开(O)…"),
        ("RecentProjectListGroup", "最近的项目(R)"),
        ("CloseProject", "关闭项目(U)"),
        // —— File / 远程
        ("FileMenu.RemoteDevelopmentActions", "连接到远程…"),
        // —— File / FileMainSettingsGroup（非 popup 组）
        ("ShowSettings", "设置(I)…"),
        ("ShowPlugins", "插件…"),
        // —— File / 其余行（`创建 CMakeLists.txt`、`本地历史记录(U)…` 与
        // `unverified:将文件另存为模板(L)…` 三行的 id 在描述符的 `FileMenu` 里找不到：
        // CLion 侧别处 add-to-group，故按本片规则走 `unverified:` + Stub）
        ("unverified:创建 CMakeLists.txt", "创建 CMakeLists.txt"),
        ("FilePropertiesGroup", "文件属性"),
        ("unverified:本地历史记录(U)…", "本地历史记录(U)…"),
        ("SaveAll", "全部保存(S)"),
        ("Synchronize", "从磁盘全部重新加载"),
        ("InvalidateCaches", "修复 IDE 使缓存失效…"),
        ("ExportImportGroup", "管理 IDE 设置"),
        ("TemplateProjectProperties", "新建项目设置"),
        ("unverified:将文件另存为模板(L)…", "将文件另存为模板(L)…"),
        ("FileExportGroup", "导出"),
        ("Print", "打印(P)…"),
        ("TogglePowerSave", "省电模式"),
        ("Exit", "退出(X)"),
        // 另外 11 组这期只钉槽位，成员待抄。它们共用同一条占位行——
        // 界面上会看见一行写着「（成员待抄）」，这是有意的：看得见、不像真菜单，
        // 且 grep `unverified:` 能把它们一次捞全。
        ("unverified:整组待抄", "（成员待抄）"),
    ];
    let mut out: Vec<(ActionId, Entry)> = stubs
        .iter()
        .map(|(entry_id, text)| (id(entry_id), Entry::stub(*text, MENU_SEARCH)))
        .collect();
    // 平台把这两行所在的组标了 `searchable="false"`（`PlatformActions.xml:412,420`），
    // 故它们的位集是 `MENU_ONLY` 而不是上面统一配的 `MENU_SEARCH`——只裁组自身这一行，
    // 组内子项的可见性留给切片 12 抄成员时再逐条定。
    for menu_only in ["ExportImportGroup", "unverified:将文件另存为模板(L)…"] {
        let entry = out
            .iter_mut()
            .find(|(entry_id, _)| entry_id.as_str() == menu_only)
            .expect("menu_only 那两行必在表里");
        entry.1.places = MENU_ONLY;
    }
    // 今天已实现的动作：只有 dock 那一个自定义动作 + kit 的两个（spec §4 末段）。
    // 注意：下面三条 Activate*ToolWindow 只是"表先有行"，Task 11·4 会删掉它们、
    // 改由 plugin::Registry 现算——那才是注册表驱动。
    out.push((
        id("ActivateProjectToolWindow"),
        Entry::live("项目", MENU_SEARCH, || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName(
                "project",
            )))
        }),
    ));
    out.push((
        id("ActivateStructureToolWindow"),
        Entry::live("结构", MENU_SEARCH, || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName(
                "structure",
            )))
        }),
    ));
    out.push((
        id("ActivateTerminalToolWindow"),
        Entry::live("终端", MENU_SEARCH, || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName(
                "terminal",
            )))
        }),
    ));
    out.push((
        id("kit:ClosePanel"),
        Entry::shortcut_only("关闭面板", || {
            Box::new(gpui_kit::component::dock::ClosePanel)
        }),
    ));
    out.push((
        id("kit:ToggleZoom"),
        Entry::shortcut_only("最大化/还原停靠区", || {
            Box::new(gpui_kit::component::dock::ToggleZoom)
        }),
    ));
    out
}

/// 顶层 12 组。`window_members` 是窗口组的成员，由调用方注入（Task 11·4 走面板注册表现算）——
/// 槽位序在这里定死，视图层只填内容，窗口组永远排在第 11 位。
pub fn top_level(window_members: Vec<Member>) -> Vec<Group> {
    let file = Group::new(
        id("FileMenu"),
        "文件(F)",
        true,
        vec![
            Member::Group(Group::new(
                id("FileOpenGroup"),
                "",
                false,
                vec![
                    Member::Action(id("unverified:新建(N)")),
                    Member::Action(id("OpenFile")),
                    Member::Action(id("RecentProjectListGroup")),
                    Member::Action(id("CloseProject")),
                ],
            )),
            Member::Separator,
            Member::Action(id("FileMenu.RemoteDevelopmentActions")),
            Member::Separator,
            Member::Group(Group::new(
                id("FileMainSettingsGroup"),
                "",
                false,
                vec![
                    Member::Action(id("ShowSettings")),
                    Member::Action(id("ShowPlugins")),
                ],
            )),
            Member::Action(id("unverified:创建 CMakeLists.txt")),
            Member::Action(id("FilePropertiesGroup")),
            Member::Action(id("unverified:本地历史记录(U)…")),
            Member::Separator,
            Member::Action(id("SaveAll")),
            Member::Action(id("Synchronize")),
            Member::Action(id("InvalidateCaches")),
            Member::Separator,
            Member::Action(id("ExportImportGroup")),
            Member::Action(id("TemplateProjectProperties")),
            Member::Action(id("unverified:将文件另存为模板(L)…")),
            Member::Separator,
            Member::Action(id("FileExportGroup")),
            Member::Action(id("Print")),
            Member::Action(id("TogglePowerSave")),
            Member::Separator,
            Member::Action(id("Exit")),
        ],
    );
    let placeholder = |name: &str, title: &str| {
        Group::new(
            id(name),
            title,
            true,
            vec![Member::Action(id("unverified:整组待抄"))],
        )
    };
    vec![
        file,
        placeholder("EditMenu", "编辑(E)"),
        placeholder("ViewMenu", "视图(V)"),
        placeholder("GoToMenu", "导航(N)"),
        placeholder("CodeMenu", "代码(C)"),
        placeholder("RefactoringMenu", "重构(R)"),
        placeholder("BuildMenu", "构建(B)"),
        placeholder("RunMenu", "运行(U)"),
        placeholder("ToolsMenu", "工具(T)"),
        placeholder("Vcs.Import", "Git(G)"),
        Group::new(id("WindowMenu"), "窗口(W)", true, window_members),
        placeholder("HelpMenu", "帮助(H)"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionRegistry, Kind, present};
    // `ActionRegistry::global` 挂在 `ReadGlobal` 上，而 `use super::*` 只带得进 catalog.rs
    // 自己的那五个名字。
    use gpui_kit::{ReadGlobal, TestAppContext};

    #[gpui_kit::test]
    fn ids_are_unique_across_the_whole_table(cx: &mut TestAppContext) {
        // 重复 id 会被 register 打回，等价断言：装完表之后失败为零。
        cx.read(|_| ());
        cx.update(crate::action::install);
        let failures = cx.read(|_cx| {
            // install 的失败走 eprintln，这里用"条目数 == 去重后的 id 数"复算唯一性。
            let all = entries();
            let mut seen: Vec<&str> = all.iter().map(|(i, _)| i.as_str()).collect();
            let total = seen.len();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), total, "表里有重复 id");
            assert_eq!(total, all.len());
            total
        });
        assert!(failures > 0);
    }

    #[test]
    fn every_top_level_group_title_is_measured_chinese() {
        // 12 组标题逐位对 spec §4.1 的实测顺序。
        let titles: Vec<String> = top_level(Vec::new())
            .iter()
            .map(|g| g.title.to_string())
            .collect();
        assert_eq!(
            titles,
            [
                "文件(F)",
                "编辑(E)",
                "视图(V)",
                "导航(N)",
                "代码(C)",
                "重构(R)",
                "构建(B)",
                "运行(U)",
                "工具(T)",
                "Git(G)",
                "窗口(W)",
                "帮助(H)"
            ]
        );
    }

    #[test]
    fn unverified_ids_are_always_stubs_never_bound() {
        // `unverified:` 是"界面有这行、id 还没钉"的临时标记，绝不允许带动作。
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
        cx.update(crate::action::install);
        cx.read(|cx| {
            let registry = ActionRegistry::global(cx);
            let window = registry
                .groups()
                .iter()
                .find(|g| g.id == id("WindowMenu"))
                .expect("12 组里必有窗口组");
            assert!(
                window.children.is_empty(),
                "Task 11·4 之前它就该是空的——空组照画、置灰，不消失"
            );
        });
    }

    #[gpui_kit::test]
    fn the_three_live_rows_make_their_dock_actions(cx: &mut TestAppContext) {
        // 表里唯一那三条真动作：id 与面板名一一对错就会在界面上"点项目聚焦结构"，故钉死。
        cx.update(crate::action::install);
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
                "unverified:新建(N)",
                "OpenFile",
                "RecentProjectListGroup",
                "CloseProject",
                "|",
                "FileMenu.RemoteDevelopmentActions",
                "|",
                "ShowSettings",
                "ShowPlugins",
                "unverified:创建 CMakeLists.txt",
                "FilePropertiesGroup",
                "unverified:本地历史记录(U)…",
                "|",
                "SaveAll",
                "Synchronize",
                "InvalidateCaches",
                "|",
                "ExportImportGroup",
                "TemplateProjectProperties",
                "unverified:将文件另存为模板(L)…",
                "|",
                "FileExportGroup",
                "Print",
                "TogglePowerSave",
                "|",
                "Exit",
            ],
            "文件菜单的行序就是实测那一列，动一行都要先改 spec"
        );
    }

    /// spec §8.1 钉的可见行数：摘描述符的 20 行（不含分隔线）。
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
        assert_eq!(visible_rows.len() - visible, 6, "分隔线仍是 6 条");
    }

    #[gpui_kit::test]
    fn two_searchable_false_rows_stay_out_of_the_command_palette(cx: &mut TestAppContext) {
        // `PlatformActions.xml:412` 的 `ExportImportGroup` 与 `:420` 的 `FileSettingsGroup`
        // 都带 `searchable="false"`：组自身不进命令面板，子项照旧。
        cx.update(crate::action::install);
        cx.read(|cx| {
            for menu_only in ["ExportImportGroup", "unverified:将文件另存为模板(L)…"] {
                let places = ActionRegistry::global(cx)
                    .entry(id(menu_only))
                    .expect("两行必在表里")
                    .places;
                assert_eq!(places, MENU_ONLY, "{} 的位集只该有菜单栏", menu_only);
                assert!(present(id(menu_only), Place::MainMenu, cx).visible);
                assert!(
                    !present(id(menu_only), Place::ActionSearch, cx).visible,
                    "{} 不该进命令面板",
                    menu_only
                );
            }
            // 对照组：普通行仍在命令面板里——否则位集被整体误删也测不出来。
            assert_eq!(
                ActionRegistry::global(cx)
                    .entry(id("OpenFile"))
                    .expect("OpenFile 必在表里")
                    .places,
                MENU_SEARCH
            );
            assert!(present(id("OpenFile"), Place::ActionSearch, cx).visible);
        });
    }

    #[gpui_kit::test]
    fn every_file_menu_row_carries_its_measured_text(cx: &mut TestAppContext) {
        // 行序对了还不够，id 与中文文本必须逐行配对——错一行就是"打开…"画成"关闭项目"。
        // spec §8.1 的口径是 20 行：少一行这里就红，不靠只数个数的断言兜底。
        cx.update(crate::action::install);
        let texts: Vec<String> = cx.read(|cx| {
            rows(&top_level(Vec::new())[0])
                .into_iter()
                .filter(|row| row != "|")
                .map(|row| present(id(&row), Place::MainMenu, cx).text.to_string())
                .collect()
        });
        assert_eq!(
            texts,
            [
                "新建(N)",
                "打开(O)…",
                "最近的项目(R)",
                "关闭项目(U)",
                "连接到远程…",
                "设置(I)…",
                "插件…",
                "创建 CMakeLists.txt",
                "文件属性",
                "本地历史记录(U)…",
                "全部保存(S)",
                "从磁盘全部重新加载",
                "修复 IDE 使缓存失效…",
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
    fn only_the_two_flattened_containers_drop_their_popup_bit() {
        // popup 位决定载体怎么画：顶层 12 组全可点开，文件菜单里只有那两个容器摊平。
        let groups = top_level(Vec::new());
        assert!(
            groups.iter().all(|g| g.popup),
            "顶层 12 组都是可点开的子菜单"
        );
        let containers: Vec<&Group> = groups[0]
            .children
            .iter()
            .filter_map(|member| match member {
                Member::Group(child) => Some(child),
                _ => None,
            })
            .collect();
        assert_eq!(containers.len(), 2, "文件菜单里只有两个非 popup 容器");
        for container in &containers {
            assert!(!container.popup, "{} 该是摊平容器", container.id.as_str());
            assert_eq!(container.title, "", "摊平容器的标题不进界面，不许自创中文");
        }
        assert_eq!(containers[0].id, id("FileOpenGroup"));
        assert_eq!(containers[1].id, id("FileMainSettingsGroup"));
    }
}
