//! R2-07 菜单层级结构测试：以 `keyide_product_idea::menu_data::MENUS`（IDEA Community 2026.3
//! action/group XML 递归提取 + CLion Git / IDEA View 实测参考）为真值，钉死 12 组顶层菜单的
//! 递归树、View/Git 的紧凑一级结构与真实二级子菜单，禁止 group 内动作被拍平到一级。

use keyide_product_idea::menu_data::{MENUS, MenuNode, TopMenu};

fn menu(id: &str) -> &'static TopMenu {
    MENUS
        .iter()
        .find(|menu| menu.id == id)
        .unwrap_or_else(|| panic!("缺少顶层菜单 {id}"))
}

fn row_titles(nodes: &[MenuNode]) -> Vec<&'static str> {
    nodes
        .iter()
        .filter_map(|node| match node {
            MenuNode::Item(item) => Some(item.title),
            MenuNode::Submenu { title, .. } => Some(*title),
            MenuNode::Separator => None,
        })
        .collect()
}

fn submenu<'a>(nodes: &'a [MenuNode], id: &str) -> &'a [MenuNode] {
    find_submenu(nodes, id).unwrap_or_else(|| panic!("缺少子菜单 {id}"))
}

fn find_submenu<'a>(nodes: &'a [MenuNode], id: &str) -> Option<&'a [MenuNode]> {
    for node in nodes {
        if let MenuNode::Submenu {
            id: sub_id,
            children,
            ..
        } = node
        {
            if *sub_id == id {
                return Some(children);
            }
            if let Some(found) = find_submenu(children, id) {
                return Some(found);
            }
        }
    }
    None
}

fn find_item<'a>(
    nodes: &'a [MenuNode],
    id: &str,
) -> Option<&'a keyide_product_idea::menu_data::MenuItem> {
    for node in nodes {
        match node {
            MenuNode::Item(entry) if entry.id == id => return Some(entry),
            MenuNode::Submenu { children, .. } => {
                if let Some(found) = find_item(children, id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn item<'a>(nodes: &'a [MenuNode], id: &str) -> &'a keyide_product_idea::menu_data::MenuItem {
    find_item(nodes, id).unwrap_or_else(|| panic!("缺少动作 {id}"))
}

#[gpui_kit::test]
fn view_tool_windows_submenu_is_filled_from_the_runtime_tool_window_registry(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::ReadGlobal as _;
    use keyide_ui::actions::kernel::{ActionId, ActionRegistry, Member};

    cx.update(crate::app::init);
    cx.read(|cx| {
        let registry = ActionRegistry::global(cx);
        let view = registry
            .groups()
            .iter()
            .find(|group| group.id == ActionId::new("ViewMenu"))
            .expect("12 组里必有视图组");
        let tool_windows = view
            .children
            .iter()
            .find_map(|member| match member {
                Member::Group(group) if group.id == ActionId::new("ToolWindowsGroup") => {
                    Some(group)
                }
                _ => None,
            })
            .expect("视图菜单里有工具窗口(T) 子菜单");
        assert_eq!(tool_windows.title, "工具窗口(T)");
        assert!(tool_windows.popup);
        let actions: Vec<&str> = tool_windows
            .children
            .iter()
            .filter_map(|member| match member {
                Member::Action(id) => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            actions.len() >= 14,
            "工具窗口子菜单由面板注册表现算，实际 {} 条",
            actions.len()
        );
        for expected in [
            "ActivateProjectToolWindow",
            "ActivateStructureToolWindow",
            "ActivateTerminalToolWindow",
            "ResetToolWindowLayout",
        ] {
            assert!(
                actions.contains(&expected),
                "工具窗口子菜单缺少真实动作 {expected}"
            );
        }
        assert!(
            tool_windows
                .children
                .iter()
                .any(|member| matches!(member, Member::Separator)),
            "重置布局前保留分隔线"
        );
    });
}

#[test]
fn view_menu_is_compact_with_nested_groups_matching_idea_reference() {
    let view = menu("ViewMenu");
    assert_eq!(view.title, "视图(V)");
    assert_eq!(
        row_titles(view.children),
        [
            "工具窗口(T)",
            "外观(A)",
            "快速定义(K)",
            "显示同级",
            "快速类型定义",
            "快速文档(D)",
            "有效编辑器",
            "编辑器比较",
            "编辑器操作(A)",
            "最近的位置",
            "最近的文件(N)",
            "最近更改的文件",
            "最近的更改(E)",
            "快速切换方案(Q)…",
            "在所有编辑器中重置字体大小",
            "双向文本基础方向",
        ],
        "View 一级只保留 IDEA Community 参考菜单的紧凑行与分组子菜单"
    );
    // 21 个节点 = 16 行 + 5 条分隔线；分隔线位置与参考分组一致。
    assert_eq!(view.children.len(), 21);
    for ix in [2usize, 10, 15, 17, 19] {
        assert!(
            matches!(view.children[ix], MenuNode::Separator),
            "ViewMenu 第 {ix} 个节点应为分组分隔线"
        );
    }
    let separators = view
        .children
        .iter()
        .filter(|node| matches!(node, MenuNode::Separator))
        .count();
    assert_eq!(separators, 5, "View 菜单 5 条分组分隔线");

    // 工具窗口(T)：dynamic，由运行期工具窗注册表填充（静态 children 为空）。
    match view.children[0] {
        MenuNode::Submenu {
            id,
            title,
            icon,
            dynamic,
            children,
        } => {
            assert_eq!(id, "ToolWindowsGroup");
            assert_eq!(title, "工具窗口(T)");
            assert_eq!(icon, None);
            assert!(dynamic, "工具窗口子菜单由运行期面板注册表现算");
            assert!(children.is_empty());
        }
        other => panic!("工具窗口应为子菜单，实际 {other:?}"),
    }

    // 外观(A)：真实子菜单，包含展示/免打扰/全屏/禅模式、导航栏嵌套、主菜单模式真实动作。
    let appearance = submenu(view.children, "ViewAppearanceGroup");
    assert!(!appearance.is_empty());
    for expected in [
        "切换演示模式",
        "切换免打扰模式",
        "切换全屏模式",
        "切换 Zen 模式",
        "紧凑模式",
        "缩放 IDE",
        "状态栏(S)",
        "导航栏",
        "主菜单模式(M)",
    ] {
        assert!(
            row_titles(appearance).contains(&expected),
            "外观子菜单缺少「{expected}」"
        );
    }
    let navbar = submenu(appearance, "NavbarLocationGroup");
    assert!(
        row_titles(navbar).contains(&"顶部") && row_titles(navbar).contains(&"不显示"),
        "导航栏位置应是带真实子项的三级子菜单"
    );
    let main_menu_mode = submenu(appearance, "ChangeMainMenuModeActionGroup");
    assert_eq!(row_titles(main_menu_mode), ["切换主菜单视图模式"]);
    assert_eq!(
        item(main_menu_mode, "ToggleViewMode").title,
        "切换主菜单视图模式"
    );

    // 有效编辑器 / 编辑器比较 / 编辑器操作：全部是子菜单，子项不在一级平铺。
    let editor_toggle = submenu(view.children, "EditorToggleActions");
    assert_eq!(editor_toggle.len(), 9);
    assert_eq!(
        row_titles(editor_toggle)[0],
        "自动换行",
        "有效编辑器子菜单首项"
    );
    let compare = submenu(view.children, "CompareActions");
    assert_eq!(
        row_titles(compare),
        ["比较文件(F)", "与编辑器比较文件(M)", "与剪贴板比较(B)"]
    );
    let assist = submenu(view.children, "EditorAssistGroup");
    for expected in [
        "显示反编译的类",
        "显示字节码",
        "外部文档(X)",
        "形参信息(P)",
        "类型信息(E)",
        "上下文信息(C)",
        "错误描述(R)",
        "跳转到源(J)",
        "在右侧拆分部分打开",
        "显示源(W)",
        "在所有编辑器中增加字体大小",
        "在所有编辑器中减小字体大小",
        "仅高亮显示当前声明",
    ] {
        assert!(
            row_titles(assist).contains(&expected),
            "编辑器操作子菜单缺少「{expected}」"
        );
    }
    let bidi = submenu(view.children, "EditorBidiTextDirection");
    assert_eq!(row_titles(bidi), ["基于内容", "左到右", "右到左"]);

    // 快捷键与参考截图一致。
    let top = view.children;
    let shortcuts: Vec<(&str, Option<&str>)> = top
        .iter()
        .filter_map(|node| match node {
            MenuNode::Item(entry) => Some((entry.id, entry.shortcut)),
            _ => None,
        })
        .collect();
    let shortcut = |id: &str| {
        shortcuts
            .iter()
            .find(|(entry_id, _)| *entry_id == id)
            .unwrap_or_else(|| panic!("顶层缺少 {id}"))
            .1
    };
    assert_eq!(shortcut("QuickImplementations"), Some("Ctrl+Shift+I"));
    assert_eq!(shortcut("QuickJavaDoc"), Some("Ctrl+Q"));
    assert_eq!(shortcut("RecentLocations"), Some("Ctrl+Shift+E"));
    assert_eq!(shortcut("RecentFiles"), Some("Ctrl+E"));
    assert_eq!(shortcut("RecentChangedFiles"), None);
    assert_eq!(shortcut("RecentChanges"), Some("Alt+Shift+C"));
    assert_eq!(shortcut("QuickChangeScheme"), Some("Ctrl+`"));
    assert_eq!(shortcut("EditorResetFontSizeGlobal"), None);

    // 反面断言：被挪进子菜单的动作不得再出现在一级行里。
    let top_titles = row_titles(view.children);
    for flattened in [
        "显示反编译的类",
        "显示字节码",
        "形参信息(P)",
        "比较文件(F)",
        "与编辑器比较文件(M)",
        "自动换行",
        "显示空格(O)",
        "显示行号(I)",
        "顶部",
        "不显示",
        "切换主菜单视图模式",
        "基于内容",
        "左到右",
    ] {
        assert!(
            !top_titles.contains(&flattened),
            "「{flattened}」属于子菜单，禁止平铺到 View 一级"
        );
    }
}

#[test]
fn git_menu_matches_standard_clion_structure_with_real_submenus() {
    let git = menu("VcsGroups");
    assert_eq!(git.title, "Git(G)");
    assert_eq!(
        row_titles(git.children),
        [
            "提交(U)…",
            "推送…",
            "更新项目(U)…",
            "拉取…",
            "提取",
            "合并(M)",
            "变基(R)",
            "分支(B)",
            "新建分支…",
            "新建标记…",
            "重置 HEAD…",
            "新建工作树…",
            "工作树…",
            "显示 Git 日志",
            "补丁文件",
            "未提交的更改(U)",
            "选定文件",
            "GitLab",
            "GitHub",
            "管理远程…",
            "克隆…",
            "浏览 VCS 仓库",
            "VCS 操作弹出窗口…",
        ],
        "Git 一级只保留 CLion/IDEA 标准 Git 动作与带 › 的子菜单"
    );
    let separators = git
        .children
        .iter()
        .filter(|node| matches!(node, MenuNode::Separator))
        .count();
    assert_eq!(separators, 6, "Git 菜单 6 条分组分隔线");

    // 所有命名的二级子菜单必须真实存在且子项非空。
    let expected_children: [(&str, &str, &[&str]); 9] = [
        (
            "Git.MainMenu.MergeActions",
            "合并(M)",
            &["合并…", "提交合并", "中止合并"],
        ),
        (
            "Git.MainMenu.RebaseActions",
            "变基(R)",
            &["变基…", "继续变基", "跳过提交", "中止变基"],
        ),
        ("Git.BranchesGroup", "分支(B)", &["管理分支(B)…"]),
        (
            "Patch.MainMenu",
            "补丁文件",
            &["从本地更改创建补丁…", "应用补丁…", "从剪贴板应用补丁…"],
        ),
        (
            "Git.MainMenu.LocalChanges",
            "未提交的更改(U)",
            &[
                "搁置更改…",
                "显示 Shelf",
                "显示 Git 隐藏",
                "隐藏更改…",
                "取消隐藏更改…",
                "回滚(R)…",
            ],
        ),
        (
            "Git.MainMenu.FileActions",
            "选定文件",
            &[
                "提交文件(I)…",
                "添加",
                "从仓库移除",
                "注解(N)",
                "与同一仓库版本进行比较(Y)",
                "与修订比较(C)…",
                "与分支或标签比较…",
                "显示历史记录(H)",
                "显示选区的历史记录(F)…",
            ],
        ),
        (
            "GitLab.Main.Group",
            "GitLab",
            &[
                "创建合并请求…",
                "查看合并请求",
                "创建代码片段…",
                "在 GitLab 上共享项目",
                "克隆仓库…",
                "管理帐户…",
            ],
        ),
        (
            "GitHub.MainMenu",
            "GitHub",
            &[
                "创建拉取请求…",
                "查看拉取请求",
                "同步复刻",
                "创建 Gist…",
                "在 GitHub 上共享项目",
                "克隆仓库…",
                "管理帐户…",
            ],
        ),
        ("Vcs.Browse", "浏览 VCS 仓库", &["打开外部 Git 仓库日志…"]),
    ];
    for (id, title, rows) in expected_children {
        let children = submenu(git.children, id);
        assert!(!children.is_empty(), "{title} 子菜单不得为空");
        assert_eq!(
            row_titles(children),
            rows,
            "{title}（{id}）子菜单项与参考不一致"
        );
    }

    // 子菜单图标与快捷键：GitLab / GitHub / 分支 / 补丁文件有专用 expui 图标。
    let sub_icon = |id: &str| {
        git.children
            .iter()
            .find_map(|node| match node {
                MenuNode::Submenu {
                    id: sub_id, icon, ..
                } if *sub_id == id => Some(*icon),
                _ => None,
            })
            .unwrap_or_else(|| panic!("缺少子菜单 {id}"))
    };
    assert_eq!(sub_icon("GitLab.Main.Group"), Some("gitGitlab"));
    assert_eq!(sub_icon("GitHub.MainMenu"), Some("gitGithub"));
    assert_eq!(sub_icon("Git.BranchesGroup"), Some("gitBranch"));
    assert_eq!(sub_icon("Patch.MainMenu"), Some("gitPatch"));

    let shortcuts: Vec<(&str, Option<&str>)> = git
        .children
        .iter()
        .filter_map(|node| match node {
            MenuNode::Item(entry) => Some((entry.id, entry.shortcut)),
            _ => None,
        })
        .collect();
    let shortcut = |id: &str| {
        shortcuts
            .iter()
            .find(|(entry_id, _)| *entry_id == id)
            .unwrap_or_else(|| panic!("顶层缺少 {id}"))
            .1
    };
    assert_eq!(shortcut("CheckinProject"), Some("Ctrl+K"));
    assert_eq!(shortcut("Vcs.Push"), Some("Ctrl+Shift+K"));
    assert_eq!(shortcut("Vcs.UpdateProject"), Some("Ctrl+T"));
    assert_eq!(shortcut("Vcs.QuickListPopupAction"), Some("Alt+`"));

    // 反面断言：旧 VcsGroups / Git.Menu 里被拍平到一级的几十项必须从一级消失。
    let top_titles = row_titles(git.children);
    for flattened in [
        "启用版本控制集成(E)…",
        "切换提交 UI…",
        "集成项目(G)",
        "刷新 VCS 更改",
        "从本地更改创建补丁…",
        "应用补丁…",
        "搁置更改…",
        "从版本控制中获取…",
        "创建 Git 仓库…",
        "在 GitHub 上共享项目",
        "在 GitLab 上共享项目",
        "推送… [dup]",
        "解决冲突…",
        "还原已解决",
        "Git.FileActions",
        "GitRepositoryActions",
        "Git.MainMenu.FileActions",
    ] {
        assert!(
            !top_titles.contains(&flattened),
            "「{flattened}」不得平铺在 Git 一级菜单"
        );
    }
}

#[test]
fn all_twelve_menus_keep_real_hierarchy_and_no_empty_static_submenus() {
    let slots: Vec<(&str, &str)> = MENUS.iter().map(|menu| (menu.id, menu.title)).collect();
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
            ("VcsGroups", "Git(G)"),
            ("WindowMenu", "窗口(W)"),
            ("HelpMenu", "帮助(H)"),
        ]
    );

    fn walk(
        nodes: &[MenuNode],
        depth: usize,
        max_depth: &mut usize,
        counts: &mut (usize, usize, usize),
    ) {
        for node in nodes {
            match node {
                MenuNode::Separator => counts.2 += 1,
                MenuNode::Item(item) => {
                    counts.0 += 1;
                    assert!(!item.id.is_empty());
                    assert!(!item.title.trim().is_empty());
                }
                MenuNode::Submenu {
                    id,
                    title,
                    icon,
                    dynamic,
                    children,
                } => {
                    counts.1 += 1;
                    *max_depth = (*max_depth).max(depth);
                    assert!(!title.trim().is_empty());
                    if *dynamic {
                        assert_eq!(*id, "ToolWindowsGroup", "仅工具窗口子菜单是运行期动态组");
                        assert!(children.is_empty());
                    } else {
                        assert!(
                            !children.is_empty(),
                            "静态子菜单 {id}（{title}）不得为空壳 > 行"
                        );
                    }
                    // 内部 group id 不得当作标题泄漏到可见菜单。
                    for leaked in [
                        "Git.FileActions",
                        "GitRepositoryActions",
                        "Git.MainMenu.FileActions",
                        "Git.MainMenu",
                        "ViewToolbarActionsGroup",
                        "DebugReloadGroup",
                        "StepOver.Ref",
                        "TW.ViewModeGroup",
                        "ToolsMenu.Services",
                    ] {
                        assert_ne!(*title, leaked, "内部 group id 泄漏为子菜单标题");
                    }
                    let _ = icon;
                    walk(children, depth + 1, max_depth, counts);
                }
            }
        }
        // 不能以分隔线开头或结尾，相邻节点不得出现连续分隔线。
        assert!(
            !matches!(nodes.first(), Some(MenuNode::Separator)),
            "菜单层不得以分隔线开头"
        );
        assert!(
            !matches!(nodes.last(), Some(MenuNode::Separator)),
            "菜单层不得以分隔线结尾"
        );
        for pair in nodes.windows(2) {
            assert!(
                !matches!(
                    (&pair[0], &pair[1]),
                    (MenuNode::Separator, MenuNode::Separator)
                ),
                "相邻分隔线必须合并"
            );
        }
    }

    let mut max_depth = 0usize;
    let mut counts = (0usize, 0usize, 0usize);
    for menu in MENUS {
        walk(menu.children, 1, &mut max_depth, &mut counts);
    }
    assert!(
        max_depth >= 2,
        "递归菜单树至少要有三级（顶层 > 子菜单 > 嵌套子菜单），实际深度 {max_depth}"
    );
    assert_eq!(counts.0, 512, "12 组菜单 item 出现总数（含子菜单内）");
    assert_eq!(counts.1, 54, "12 组菜单子菜单总数");
    assert_eq!(counts.2, 107, "12 组菜单分隔线总数");

    // 每个菜单的顶层行数都有上限，防止某一组再次被拍平成几十行。
    let top_counts: Vec<(&str, usize)> = MENUS
        .iter()
        .map(|menu| (menu.id, menu.children.len()))
        .collect();
    assert_eq!(
        top_counts,
        [
            ("FileMenu", 30),
            ("EditMenu", 35),
            ("ViewMenu", 21),
            ("GoToMenu", 33),
            ("CodeMenu", 38),
            ("RefactoringMenu", 28),
            ("BuildMenu", 9),
            ("RunMenu", 10),
            ("ToolsMenu", 11),
            ("VcsGroups", 29),
            ("WindowMenu", 13),
            ("HelpMenu", 28),
        ]
    );
    assert!(
        menu("VcsGroups").children.len() < 30 && menu("ViewMenu").children.len() < 25,
        "Git / View 菜单不得再呈几十项一级长列表"
    );
}

#[test]
fn empty_dynamic_or_flattened_fixture_would_be_rejected() {
    // 负向 fixture：若把 View 的子菜单摊平（只留 Item 或空子菜单），本测试里的结构断言必须失败。
    let flattened: Vec<MenuNode> = vec![
        MenuNode::Item(keyide_product_idea::menu_data::MenuItem {
            id: "TogglePresentationMode",
            title: "切换演示模式",
            shortcut: None,
            icon: None,
        }),
        MenuNode::Submenu {
            id: "EmptyShell",
            title: "空壳",
            icon: None,
            dynamic: false,
            children: &[],
        },
    ];
    fn validate(nodes: &[MenuNode]) -> bool {
        nodes.iter().all(|node| match node {
            MenuNode::Submenu {
                dynamic, children, ..
            } => *dynamic || !children.is_empty(),
            _ => true,
        })
    }
    assert!(!validate(&flattened), "空静态子菜单必须判违规");
    let top_titles = row_titles(&flattened);
    assert!(
        top_titles.contains(&"切换演示模式"),
        "摊平后的 Java/外观动作泄漏到一级"
    );
    let view_top = row_titles(menu("ViewMenu").children);
    assert!(
        !view_top.contains(&"切换演示模式"),
        "真实 View 菜单里外观动作必须在 外观(A) 子菜单内"
    );
}
