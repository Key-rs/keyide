//! 载体无关的产出面：内核表 + 一个 `Place` ⇒ 一棵可直接画的节点树（spec §5 第 2 步）。
//!
//! 这里**不出现任何 kit/gpui 的菜单类型**：常驻条吃 `carrier::to_menus`，汉堡将来吃
//! 同级的 `to_popup_items`，两者共用本文件。`Node` 带 `icon` 与 `id`，就是为了让第二个
//! 消费者不必回头改内核（留缝清单第 1 条）。

use std::collections::HashSet;

use gpui_kit::{App, ReadGlobal, SharedString};

use crate::action::{self, ActionId, Group, Member, Place, rules};

// 这处放行覆盖四格"只写不读"：`Node::Item.icon`、`Node::Submenu.id`、`Node::Submenu.icon`、
// `Node::Submenu.enabled`（切片 11·7 裁定 C：组不置灰、载体两格写入已删，该格留在内核作平台事实）。
// 常驻条的 `OwnedMenuItem::Action` 没地方放图标（`carrier::to_item` 因此只读 Item 的
// `id`/`title`/`enabled`），子菜单的 `id` 在这条路上也不派发；而树必须带得上这四格，否则
// 切片 12 做汉堡/工具栏时要回头改内核（留缝清单第 1 条）。`Entry::icon` 一侧不需要放行：
// `build_members` 在生产路径读它、抄进上面那几格——但 `Entry::stub/live/shortcut_only` 一律
// 把 `icon` 写成 `None`，所以今天这个读点只会读出 `None`，端到端仍是只写不读。本目录另一处放行在 `mod.rs:56`：
// 覆盖 `Place` 的两个弹层位那条 `dead_code`。（原先还有第三条——模块根对 `rules::{tidy,has_content,group_enabled}` 的再出口配一条 `unused_imports`——已随终审删掉。）
#[derive(Clone)]
#[allow(dead_code)]
pub enum Node {
    Item {
        id: ActionId,
        title: SharedString,
        icon: Option<SharedString>,
        enabled: bool,
        checked: bool,
        toggle: keyide_platform::commands::CommandToggle,
    },
    Submenu {
        id: ActionId,
        title: SharedString,
        icon: Option<SharedString>,
        enabled: bool,
        children: Vec<Node>,
    },
    Separator,
}

/// 现算一棵树。平台"点开才 fillMenu"的等价物：调用它的时候才算。
///
/// 前置：`crate::action::install` 已灌过全局注册表（`ActionRegistry::global` 在未设时直接
/// panic，见 `keymap.rs` 的同款前置说明）；调用点都在装配之后。
pub fn tree(place: Place, cx: &App) -> Vec<Node> {
    let registry = action::ActionRegistry::global(cx);
    let mut nodes: Vec<Node> = registry
        .groups()
        .iter()
        .flat_map(|group| build_inline(group, place, cx))
        .collect();
    // 命令面板与工具载体（工具栏/右键/工具窗菜单）还需要看到尚未挂进任何静态菜单组的
    // 可搜索动作（插件贡献动作没有静态组）；已挂组的动作按原树序保留，不重复追加。
    if matches!(
        place,
        Place::ActionSearch | Place::MainToolbar | Place::EditorPopup | Place::ToolwindowPopup
    ) {
        let mut seen = HashSet::new();
        collect_action_ids(&nodes, &mut seen);
        let mut unattached: Vec<(&ActionId, &crate::action::Entry)> = registry
            .entries()
            .filter(|(id, _)| !seen.contains(*id))
            .collect();
        unattached.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        for (id, entry) in unattached {
            let presentation = action::present(id.clone(), place, cx);
            if !presentation.visible {
                continue;
            }
            nodes.push(Node::Item {
                id: id.clone(),
                title: presentation.text,
                icon: entry.icon.clone(),
                enabled: presentation.enabled,
                checked: presentation.checked,
                toggle: presentation.toggle,
            });
        }
    }
    nodes
}

fn collect_action_ids(nodes: &[Node], out: &mut HashSet<ActionId>) {
    for node in nodes {
        match node {
            Node::Item { id, .. } => {
                out.insert(id.clone());
            }
            Node::Submenu { id, children, .. } => {
                // 组与动作共用 ActionId 命名空间（如 `FileExportGroup` 既是 popup 组又有同名
                // Entry）；把组 id 也记入 seen，避免把同 id 的 Entry 当未挂组动作重复追加。
                out.insert(id.clone());
                collect_action_ids(children, out);
            }
            Node::Separator => {}
        }
    }
}

fn build_group(group: &Group, children: Vec<Node>) -> Node {
    Node::Submenu {
        id: group.id.clone(),
        title: group.title.clone(),
        icon: None,
        enabled: rules::group_enabled(group),
        children,
    }
}

/// 该位是否把"表里根本没写孩子的顶层组"照画成一个空组（不置灰——裁定 C，见 `carrier.rs` 模块文档）。spec §1 的顶层空槽例外只此一处。
/// 缝注记：切片 12 来新载体（工具栏/命令面板）要沿用这条规则时，在这里加一格 `Place`，
/// 不要去动 `build_inline` 的判断，也不要给它加深度/`is_root` 参数——探针实测过这条守卫是
/// **位相关**而非深度相关（`ActionSearch` 下顶层空槽不该画）。
fn draws_empty_top_slots(place: Place) -> bool {
    matches!(place, Place::MainMenu)
}

/// 子组该不该成为一个节点：`popup` = 一个可点开的子菜单；否则是容器，就地摊平。
/// `FileOpenGroup` / `FileMainSettingsGroup` 走后者，界面上才是"打开…/设置…都是平铺行"。
fn build_inline(group: &Group, place: Place, cx: &App) -> Vec<Node> {
    if group.popup {
        // 先算孩子、再决定建不建节点：`children` 只挂在 `Node::Submenu` 变体上，`Node` 本身没有
        // 这个字段，故不能在节点构造完之后回头读它。
        let children = build_members(&group.children, place, cx);
        // 产出规则是平台那条 `hideEmpty`（`ActionUpdater.kt:470-500`）：本位下没有任何可见后代的
        // popup 组不进树。无条件 `vec![node]` 会让 `tree(Place::EditorPopup)` 吐出一串空壳子菜单，
        // 与 `the_popup_places_compute_empty_this_slice` 相冲（`rules::group_enabled` 的文档记着
        // 这条"故意暂不译"的差形，本函数就是结构版的落点）。
        // 唯一的"照画"例外是 spec §1 的顶层空槽，判据提成了 `draws_empty_top_slots`：表里根本没写
        // 孩子的组，在该位上必须照画、不消失（组不置灰——裁定 C，见 `carrier.rs` 模块文档）。今天的
        // 表没有真空槽（`catalog.rs:217-226` 那个占位槽工厂各带一行「（成员待抄）」），所以这条例外
        // 由 `an_empty_top_slot_is_kept_and_never_disappears`（合成注册表）与
        // `an_empty_top_slot_survives_the_assembly_order_degradation`（生产降级腿）一起钉住。
        let table_empty_top_slot = group.children.is_empty() && draws_empty_top_slots(place);
        if children.is_empty() && !table_empty_top_slot {
            Vec::new()
        } else {
            vec![build_group(group, children)]
        }
    } else {
        build_members(&group.children, place, cx)
    }
}

fn build_members(members: &[Member], place: Place, cx: &App) -> Vec<Node> {
    let nodes: Vec<Node> = rules::tidy(members)
        .into_iter()
        .flat_map(|member| match member {
            Member::Separator => vec![Node::Separator],
            Member::Action(entry_id) => {
                let p = action::present(entry_id.clone(), place, cx);
                if !p.visible {
                    return Vec::new(); // 该位不可见 ⇒ 消失（与"空组保留"是两回事）
                }
                let icon = action::ActionRegistry::global(cx)
                    .entry(entry_id.clone())
                    .and_then(|entry| entry.icon.clone());
                vec![Node::Item {
                    id: entry_id.clone(),
                    title: p.text,
                    icon,
                    enabled: p.enabled,
                    checked: p.checked,
                    toggle: p.toggle,
                }]
            }
            Member::Group(child) => build_inline(child, place, cx),
        })
        .collect();
    tidy_nodes(nodes)
}

/// 产出端的第二次整理：`rules::tidy` 只去输入层的首/尾/连续线，而子项被 `present()` 打掉、
/// 非 popup 组被摊平之后会**新冒出**首尾线与相邻线，故在节点这一层再走一遍同一条规则。
///
/// 第二载体（命令面板/汉堡/工具栏）必须调这里，不要再抄一遍这个循环——`rules::tidy` 的签名是
/// `&[Member]`（`rules.rs:19`），接不了 `Vec<Node>`，节点版只有这一份实现。
/// 三条腿各有独立变异探针，且一条腿只红在一段上（提函数后 2026-12-16 重跑，行号按本文件现状）：
/// 并相邻失效红 `:492`、去尾失效红 `:504`、去首失效红 `:521`。三段等值与它们各自的输入
/// 形状都在 `the_output_side_retides_after_visibility_pruning` 里，改那份合成注册表要三刀重跑。
pub(crate) fn tidy_nodes(nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        if matches!(node, Node::Separator)
            && (out.is_empty() || matches!(out.last(), Some(Node::Separator)))
        {
            continue;
        }
        out.push(node);
    }
    while matches!(out.last(), Some(Node::Separator)) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    // `Entry` 是合成注册表那两条用例要造条目才引进来的；`action`/`ActionId`/`Group`/`Member`/`Place`
    // 都随 `super::*` 从模块头部入。
    use crate::action::Entry;
    use gpui_kit::TestAppContext;

    fn names(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .map(|n| match n {
                Node::Separator => "|".to_string(),
                Node::Item { title, .. } | Node::Submenu { title, .. } => title.to_string(),
            })
            .collect()
    }

    #[gpui_kit::test]
    fn the_bar_tree_carries_twelve_top_level_groups_in_measured_order(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            assert_eq!(nodes.len(), 12);
            assert_eq!(names(&nodes)[0], "文件(F)");
            assert_eq!(names(&nodes)[11], "帮助(H)");
            // 顶层不变式：这一层的每个节点都得是组。`carrier::to_menus` 的顶层兜底分支是
            // `_ => None`，会静默丢掉 `Item`/`Separator`；在产出面直接断住，比在载体侧出声便宜。
            assert!(
                nodes.iter().all(|n| matches!(n, Node::Submenu { .. })),
                "常驻条顶层只该是组，实测: {:?}",
                names(&nodes)
            );
            // 顶层第 12 槽（帮助）今天的生产真值：`catalog.rs:217-226` 的 `placeholder()` 给每个
            // 槽都塞了一行「（成员待抄）」，所以它是"照画 + 点得开 + 里面一行灰"，不是空树。
            // "表里空 ⇒ 照画不消失（组不置灰）"那条产出规则由下面 `an_empty_top_slot_...` 两条用例直接钉。
            let help = &nodes[11];
            assert!(
                matches!(help, Node::Submenu { enabled: true, children, .. }
                    if children.len() == 1
                        && matches!(children[0], Node::Item { enabled: false, .. })),
                "顶层占位槽该照画且带一行灰的「（成员待抄）」，实测: {:?}",
                names(std::slice::from_ref(help))
            );
        });
    }

    #[gpui_kit::test]
    fn an_empty_top_slot_is_kept_and_never_disappears(cx: &mut TestAppContext) {
        // `build_inline` 里 `table_empty_top_slot` 的合成注册表证据：它区分两种"孩子为空"——
        // 表里空（MainMenu 上照画 + 不消失；组不置灰，裁定 C）与本位无可见后代（照 `hideEmpty` 消失）。
        // 今天的表没有真空槽（占位槽各带一行「（成员待抄）」），故这里只能拿合成注册表把规则
        // 本身钉住；删掉那个布尔，本条的前半立即红。生产里那个布尔的真实触发点是装配顺序降级
        // （`mod.rs` 取不到面板注册表 ⇒ 窗口组落空槽），由
        // `an_empty_top_slot_survives_the_assembly_order_degradation` 走真表钉。
        let empty = Group::new(ActionId::new("EmptyMenu"), "帮助(H)", true, Vec::new());
        cx.update(|cx| {
            let mut registry = action::ActionRegistry::default();
            assert!(
                registry.contribute(empty).is_none(),
                "空 popup 组没有子项可校验，该收得下"
            );
            cx.set_global(registry);
        });
        cx.read(|cx| {
            let bar = tree(Place::MainMenu, cx);
            assert_eq!(
                names(&bar),
                vec!["帮助(H)".to_string()],
                "表里空的顶层槽必须照画、不消失"
            );
            let Node::Submenu {
                enabled, children, ..
            } = &bar[0]
            else {
                panic!("空槽该是子菜单");
            };
            // 内核仍算出 `enabled == false`（平台事实），但载体不投影组级灰：裁定 C 已删掉
            // `carrier::to_item`/`to_menus` 的两格写入（投影断言见 `carrier.rs` 的
            // `an_empty_top_group_projects_kept_and_never_greyed`），本条只断内核这一位。
            assert!(!enabled, "没内容的组 enabled=false");
            assert!(children.is_empty(), "空就是空，不垫任何行");
            // 判别力在 `place` 那一半：把 `draws_empty_top_slots` 写成只看表（恒 `true`），这个空组
            // 就会在命令面板位上也照画 ⇒ 本条红。
            // 对照的另一半（本位无可见后代 ⇒ 整组消失）走真表，见
            // `the_popup_places_compute_empty_this_slice`。
            assert!(
                tree(Place::ActionSearch, cx).is_empty(),
                "顶层照画的例外只属于 MainMenu，别泄漏到命令面板位"
            );
        });
    }

    #[gpui_kit::test]
    fn an_empty_top_slot_survives_the_assembly_order_degradation(cx: &mut TestAppContext) {
        // `table_empty_top_slot` 那个布尔的**生产**触发点：走裸 `crate::action::install`（不调
        // `app::init`，故没有面板注册表）⇒ `mod.rs` 的降级分支返回 `Vec::new()` ⇒ 窗口组在表里
        // 就是空的。这正是 `install` 那句"窗口组退化成空槽、与 11·2 的空组照画不消失吻合"在
        // 载体侧的实现体。删掉那个布尔 ⇒ 常驻条从 12 格变 11 格（`窗口(W)` 整条消失），本条立刻红。
        // 合成注册表那条用例证的是规则形状，这一条证的是"真表真顺序下它确实在场"。
        cx.update(crate::action::install);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            assert_eq!(nodes.len(), 12, "空槽不许从常驻条上消失");
            let window = nodes
                .iter()
                .find(|n| matches!(n, Node::Submenu { title, .. } if title == "窗口(W)"))
                .expect("窗口组该照画在树上");
            let Node::Submenu {
                enabled, children, ..
            } = window
            else {
                panic!("窗口(W) 该是子菜单")
            };
            assert!(!enabled, "空组 enabled=false（内核事实）");
            assert!(children.is_empty(), "空就是空，不垫任何行");
        });
    }

    #[gpui_kit::test]
    fn the_window_group_members_carry_the_nine_registered_panel_titles(cx: &mut TestAppContext) {
        // 窗口组成员的标题：`views.rs` 的 `a_tool_window_entry_is_visible_in_the_bar` 只钉
        // terminal 一块，本条钉整表。
        // 期望串逐字取自生产贡献，不是把 `tree()` 算出的值回抄当期望：
        //   项目/提交/结构/构建/问题/通知 —— `src/plugins/platform.rs:34,57,80,106,129,152`
        //   目标 —— `src/plugins/cmake.rs:18`，终端 —— `src/plugins/terminal.rs:18`，
        //   拉取请求 —— `src/plugins/vcs_github.rs:22`。
        // 共 9 块非中心面板：`editor` 的 anchor 是 Center，按 `views::tool_windows` 的筛选
        // 不进窗口组，因此不在期望里。成员**序**由 `catalog.rs` 的
        // `the_window_group_starts_empty_and_is_filled_from_the_registry` 钉，本条只钉集合。
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            let window = nodes
                .iter()
                .find(|n| matches!(n, Node::Submenu { title, .. } if title == "窗口(W)"))
                .expect("窗口组");
            let Node::Submenu { children, .. } = window else {
                panic!("窗口(W) 该是子菜单");
            };
            let mut got: Vec<String> = children
                .iter()
                .filter_map(|node| match node {
                    Node::Item { title, .. } => Some(title.to_string()),
                    Node::Separator => None,
                    other => panic!(
                        "窗口组成员该是条目行，实测: {:?}",
                        names(std::slice::from_ref(other))
                    ),
                })
                .collect();
            let mut want: Vec<String> = [
                "项目",
                "提交",
                "结构",
                "构建",
                "问题",
                "通知",
                "数据库",
                "Python 控制台",
                "Rust",
                "目标",
                "终端",
                "拉取请求",
                "运行",
                "调试",
                "差异",
                "恢复默认布局",
            ]
            .iter()
            .map(|title| title.to_string())
            .collect();
            got.sort();
            want.sort();
            assert_eq!(
                got, want,
                "窗口组 16 个成员的标题集合必须等于面板注册表 15 个中文 title + 恢复默认布局"
            );
        });
    }

    #[gpui_kit::test]
    fn no_group_starts_or_ends_on_a_separator(cx: &mut TestAppContext) {
        // 形状守卫：**任何**一组（含子菜单内部递归到的每一层）都不许以分隔线开、收。
        // 这条今天守的不是"tidy 干了活"——2026-12-16 变异实测：把输入层的 `rules::tidy`
        // （`tree.rs:96` 那一行调用）或产出端的 `tidy_nodes` 整段删掉，本条都**不红**，两者各自只红在
        // `rules::tests::tidy_drops_leading_trailing_and_repeated_separators` 与
        // `the_output_side_retides_after_visibility_pruning` 上。原因写在下面这句里：今天的输入
        // （`catalog.rs:152-216` 的 `FileMenu` children）本来就无首/尾/连续线，两道整理在这份输入上都无事可做。
        // 本条改名前的形状只查顶层第一格的 children，今天扩到十二组递归。
        // 它的价值是反方向的：将来谁把某一组的成员抄成以线开头或以线收尾（切片 12 补真成员时最容易犯的
        // 一件），这里立刻响，而且是十二个组逐组响，不再只看顶层第一格。
        cx.update(crate::app::init);
        cx.read(|cx| {
            /// 递归收所有出现过的节点序列：顶层 12 组 + 每一层子菜单的 children。
            fn visit(nodes: &[Node], groups: &mut Vec<Vec<String>>) {
                for node in nodes {
                    match node {
                        Node::Item { .. } | Node::Separator => {}
                        Node::Submenu { children, .. } => {
                            groups.push(names(children));
                            visit(children, groups);
                        }
                    }
                }
            }
            let bar = tree(Place::MainMenu, cx);
            assert_eq!(
                bar.len(),
                12,
                "十二个顶层组都要被走到，实际顶层 {} 格",
                bar.len()
            );
            let mut groups: Vec<Vec<String>> = Vec::new();
            visit(&bar, &mut groups);
            assert!(
                groups.len() >= 12,
                "每组至少贡献一段，实际只有 {} 段",
                groups.len()
            );
            for group in &groups {
                assert!(
                    !group.first().is_some_and(|title| title == "|"),
                    "有组以分隔线开头: {group:?}"
                );
                assert!(
                    !group.last().is_some_and(|title| title == "|"),
                    "有组以分隔线收尾: {group:?}"
                );
            }
        });
    }

    #[gpui_kit::test]
    fn the_output_side_retides_after_visibility_pruning(cx: &mut TestAppContext) {
        // `rules::tidy` 的前置条件（"调用方裁完可见性必须在产出端再去一次重"）今天唯一的履行证据。
        // 这条用例一次钉住 `build_members` 里第二次整理的**三条腿**，且**一条腿只有一个组负责**——
        // 2026-12-16 三次变异实测：删去尾支红在收尾组、去首支失效红在出头组、并相邻支失效红在
        // 整理组。任何一组挪走线都会让对应那一刀变绿，故改动这份输入形状时三条刀都得重跑。
        // 第一个组（整理）专管**并相邻**：
        //   组 = [Sep, 甲(两位), Sep, 乙(只 MainMenu), Sep, 丁(两位)]
        // 输入层 tidy 摘掉头顶那条线（它排在整段之前），MainMenu 上看到 [甲, |, 乙, |, 丁]——
        // 这一句同时钉住"首线已由第一次整理吃掉"，所以第二次整理的功劳不会被第一次抢走。
        // 换到 `Place::ActionSearch` 算 ⇒ 乙被 `present().visible` 裁掉，它两侧的两条线连成一片
        //   [甲, Sep, Sep, 丁]，必须并成 [甲, |, 丁]——归并相邻支（循环里
        //   `matches!(out.last(), Some(Node::Separator))`）管。注意**首线到不了这里**：它在输入层
        //   就没了，故本组不去证明去首支（那是出头组的活）。
        // 第二个组（收尾）专管**去尾**：[戊(两位), Sep, 己(只 MainMenu), Sep]。tidy 把末位线摘掉、
        // 中间那条线保留（它前后都有内容）；己一被裁，那条线就重新顶到整段末尾
        // ——归去尾支（`while matches!(out.last(), ...) { out.pop(); }`）管。
        // 第三个组（出头）专管**去首**：去首失效时只有它会红（但本组那句等值同时依赖去尾，
        // 归属见下面产出端那段）。
        //   [Sep, 庚(只 MainMenu), Sep, 辛(两位), Sep, 壬(只 MainMenu), Sep]
        // tidy 摘掉首尾两条线，输入形状是 [庚, |, 辛, |]；换到 ActionSearch 裁掉庚与壬
        // ⇒ 原首线顶到头上。若去首支失效，它会先落进 `out`，中间那条线随后被**并相邻支**吞掉，
        // 产出变成 [|, 辛]；而只失效在并相邻支时产出是 [辛]（本组无相邻对），不会误报到这里。
        let a = ActionId::new("Tide.A");
        let b = ActionId::new("Tide.B");
        let d = ActionId::new("Tide.D");
        let e = ActionId::new("Tide.E");
        let f = ActionId::new("Tide.F");
        let g = ActionId::new("Tide.G");
        let h = ActionId::new("Tide.H");
        let i = ActionId::new("Tide.I");
        cx.update(|cx| {
            let mut registry = action::ActionRegistry::default();
            let both: &[Place] = &[Place::MainMenu, Place::ActionSearch];
            let bar_only: &[Place] = &[Place::MainMenu];
            registry.register(a.clone(), Entry::stub("甲", both));
            registry.register(b.clone(), Entry::stub("乙", bar_only));
            registry.register(d.clone(), Entry::stub("丁", both));
            registry.register(e.clone(), Entry::stub("戊", both));
            registry.register(f.clone(), Entry::stub("己", bar_only));
            registry.register(g.clone(), Entry::stub("庚", bar_only));
            registry.register(h.clone(), Entry::stub("辛", both));
            registry.register(i.clone(), Entry::stub("壬", bar_only));
            // `contribute` 返回的是"失败原因"，`None` 才是收下了（同 `mod.rs` 的用例写法）。
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("TideMenu"),
                        "整理(T)",
                        true,
                        vec![
                            Member::Separator,
                            Member::Action(a),
                            Member::Separator,
                            Member::Action(b),
                            Member::Separator,
                            Member::Action(d),
                        ],
                    ))
                    .is_none(),
                "三条都登记过了，这个组该收得下"
            );
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("TailMenu"),
                        "收尾(T)",
                        true,
                        vec![
                            Member::Action(e),
                            Member::Separator,
                            Member::Action(f),
                            Member::Separator,
                        ],
                    ))
                    .is_none(),
                "尾线那一腿的组也该收得下"
            );
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("HeadMenu"),
                        "出头(T)",
                        true,
                        vec![
                            Member::Separator,
                            Member::Action(g),
                            Member::Separator,
                            Member::Action(h),
                            Member::Separator,
                            Member::Action(i),
                            Member::Separator,
                        ],
                    ))
                    .is_none(),
                "去首那一腿的组也该收得下"
            );
            cx.set_global(registry);
        });
        cx.read(|cx| {
            // 前提：输入层确实没有首尾/连续线，否则"第二次整理"的功劳会被第一次抢走。
            let raw = tree(Place::MainMenu, cx);
            let Node::Submenu { children: full, .. } = &raw[0] else {
                panic!("整理(T) 该是子菜单，实测: {:?}", names(&raw))
            };
            assert_eq!(
                names(full),
                vec![
                    "甲".to_string(),
                    "|".to_string(),
                    "乙".to_string(),
                    "|".to_string(),
                    "丁".to_string()
                ],
                "MainMenu 上三条都在、首线被输入层 tidy 吃掉——这条先钉住输入形状"
            );
            let nodes = tree(Place::ActionSearch, cx);
            let Node::Submenu { children, .. } = &nodes[0] else {
                panic!("整理(T) 该是子菜单，实测: {:?}", names(&nodes))
            };
            assert_eq!(
                names(children),
                vec!["甲".to_string(), "|".to_string(), "丁".to_string()],
                "裁掉乙之后新冒出的那对相邻线必须并成一条（产出端的并相邻支）"
            );
            let Node::Submenu {
                children: tail_children,
                ..
            } = &nodes[1]
            else {
                panic!("收尾(T) 该是子菜单，实测: {:?}", names(&nodes))
            };
            assert_eq!(
                names(tail_children),
                vec!["戊".to_string()],
                "裁掉己之后末位那条线必须摘掉（产出端的去尾支）"
            );
            // 第三个组：去首腿的证据。去首支失效时头顶那条线会先落进 `out`，
            // 它后面那条线随后被并相邻支吞掉 ⇒ 产出 `[|, 辛]`，本条断言红。
            // 反过来只失效在并相邻支时，本组产出仍是 `[辛]`（相邻那对已被去首支先带走一条），
            // 不会误报到这里——并相邻由整理组独占。去尾的第一读者是收尾组，本组那句等值
            // 也依赖去尾，只是排在它后面，所以去尾失效时报错指向收尾组而不是这里。
            let Node::Submenu {
                children: head_children,
                ..
            } = &nodes[2]
            else {
                panic!("出头(T) 该是子菜单，实测: {:?}", names(&nodes))
            };
            assert_eq!(
                names(head_children),
                vec!["辛".to_string()],
                "裁掉庚、壬之后首尾两条线都不许留下（产出端的去首支 + 去尾支）"
            );
        });
    }

    #[gpui_kit::test]
    fn stubs_and_live_entries_split_the_enabled_flag(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            let Node::Submenu { children, .. } = &nodes[0] else {
                panic!("文件(F) 该是子菜单，实测: {:?}", names(&nodes))
            };
            let exit = children
                .iter()
                .find(|n| matches!(n, Node::Item { id, .. } if id.as_str() == "Exit"));
            assert!(matches!(exit, Some(Node::Item { enabled: false, .. })));
            let window = nodes
                .iter()
                .find(|n| matches!(n, Node::Submenu { title, .. } if title == "窗口(W)"))
                .expect("窗口组");
            // 组自身有内容 ⇒ 可点开；里面的条目按 present 各自决定灰不灰。
            assert!(window_enabled(window));
            // 另一腿：现算出来的 Live 行必须是 `enabled: true`。把 `build_members` 的
            // `enabled: p.enabled` 写成常量 `false`，"窗口菜单 9 条点得动"这件本片真正的功能
            // 增量就零证据了。期望串取自生产 `src/plugins/terminal.rs:18` 的 title「终端」。
            let Node::Submenu { children, .. } = window else {
                panic!("窗口(W) 该是子菜单")
            };
            assert!(
                children.iter().any(|n| matches!(n,
                    Node::Item { title, enabled: true, .. } if title == "终端")),
                "Live 行在树里必须 enabled:true，否则窗口菜单整条点不动。实测: {:?}",
                names(children)
            );
        });
    }

    #[gpui_kit::test]
    fn the_table_puts_no_kit_rows_in_any_group(cx: &mut TestAppContext) {
        // `kit:` 这个前缀只存在于 **id** 侧：两条纯键位条目的 title 是「关闭面板」
        // 「最大化/还原停靠区」（`catalog.rs:125,131`），断顶层标题里没有 `kit:` 会恒真。
        // 而"不进树"要谈得上，必须**递归**进子菜单收 id。
        // 分工要说清（2026-12-16 变异实测）：本条今天钉的是**表里不放**这一事实，不是 `tree()` 的
        // 逻辑覆盖——它因此不在那次红名单里。`catalog.rs` 从没把 `kit:ClosePanel`/`kit:ToggleZoom`
        // 写进任何 `Member::Action`，
        // 所以把 `build_members` 的 `if !p.visible { return Vec::new(); }` 整支关掉本条也不会红。
        // 可见性裁剪那道闸的真实证据是 `the_output_side_retides_after_visibility_pruning`
        // （关掉裁剪它立刻红）。本条防的是另一件事：有人往表里给 `kit:` 行补上位集，
        // 那时 `present().visible` 会放行、它就会出现在树里，本条才会响。
        cx.update(crate::app::init);
        cx.read(|cx| {
            // 先证表里确有这两条，否则"不进树"成了同义反复。
            let registry = action::ActionRegistry::global(cx);
            assert!(registry.entry(ActionId::new("kit:ClosePanel")).is_some());
            assert!(registry.entry(ActionId::new("kit:ToggleZoom")).is_some());
            fn collect(nodes: &[Node], out: &mut Vec<String>) {
                for node in nodes {
                    match node {
                        Node::Item { id, .. } => out.push(id.as_str().to_string()),
                        Node::Submenu { children, .. } => collect(children, out),
                        Node::Separator => {}
                    }
                }
            }
            let mut ids = Vec::new();
            collect(&tree(Place::MainMenu, cx), &mut ids);
            assert!(
                !ids.iter().any(|id| id.starts_with("kit:")),
                "纯键位动作不进菜单，实测 {} 个 id: {:?}",
                ids.len(),
                ids
            );
        });
    }

    #[gpui_kit::test]
    fn the_popup_places_compute_empty_this_slice(cx: &mut TestAppContext) {
        // 编辑器右键 / 面板齿轮两个位：这期没有任何条目声明它们，缝必须是"算得出空树"
        // 而不是"没接线就 panic"。这条断言同时是防泄漏的闸门——将来谁往这两个位漏了条目，
        // 这里会先响，而不是等到切片 12 做载体时才发现。
        cx.update(crate::app::init);
        cx.read(|cx| {
            // 编辑器右键菜单已由三条 LSP 编辑器动作真实消费；工具窗菜单由插件贡献与动态“隐藏”承载，
            // 默认静态表里没有工具窗弹出项，保持空树（无贡献时不弹空菜单）。
            let editor = tree(Place::EditorPopup, cx);
            let titles: Vec<String> = editor
                .iter()
                .filter_map(|node| match node {
                    Node::Item { title, .. } => Some(title.to_string()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                titles,
                vec!["在文件中高亮用法", "重命名符号", "参数信息"],
                "编辑器右键菜单应承载三条编辑器动作"
            );
            assert!(tree(Place::ToolwindowPopup, cx).is_empty());
            assert!(tree(Place::MainToolbar, cx).is_empty());
        });
    }

    fn window_enabled(node: &Node) -> bool {
        matches!(node, Node::Submenu { enabled, .. } if *enabled)
    }
}
