//! 载体无关的产出面：内核表 + 一个 `Place` ⇒ 一棵可直接画的节点树（spec §5 第 2 步）。
//!
//! 这里**不出现任何 kit/gpui 的菜单类型**：常驻条吃 `carrier::to_menus`，汉堡将来吃
//! 同级的 `to_popup_items`，两者共用本文件。`Node` 带 `icon` 与 `id`，就是为了让第二个
//! 消费者不必回头改内核（留缝清单第 1 条）。

use gpui_kit::{App, ReadGlobal, SharedString};

use crate::action::{self, ActionId, Group, Member, Place, rules};

// 这处放行覆盖三格"只写不读"：`Node::Item.icon`、`Node::Submenu.id`、`Node::Submenu.icon`。
// 常驻条的 `OwnedMenuItem::Action` 没地方放图标（`carrier::to_item` 因此只读 Item 的
// `id`/`title`/`enabled`），子菜单的 `id` 在这条路上也不派发；而树必须带得上这三格，否则
// 切片 12 做汉堡/工具栏时要回头改内核（留缝清单第 1 条）。`Entry::icon` 的放行 11·5 已摘
// （`build_members` 是它的生产读点），全模块的缝剩这一条加 `mod.rs` 上为 `Place` 保留的那条。
#[allow(dead_code)]
pub enum Node {
    Item {
        id: ActionId,
        title: SharedString,
        icon: Option<SharedString>,
        enabled: bool,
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
    registry
        .groups()
        .iter()
        .flat_map(|group| build_inline(group, place, cx))
        .collect()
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

/// 子组该不该成为一个节点：`popup` = 一个可点开的子菜单；否则是容器，就地摊平。
/// `FileOpenGroup` / `FileMainSettingsGroup` 走后者，界面上才是"打开…/设置…都是平铺行"。
fn build_inline(group: &Group, place: Place, cx: &App) -> Vec<Node> {
    if group.popup {
        // 计划写的是 `let node = build_group(…); if node.children.is_empty()`，而 `children`
        // 只挂在 `Submenu` 变体上、`Node` 没有这个字段（E0609），故先算孩子再决定建不建节点。
        let children = build_members(&group.children, place, cx);
        // 2026-12-16 派工前体检补的产出规则。原计划这里无条件 `vec![node]`，那样
        // `tree(Place::EditorPopup)` 会吐出 12 个空壳子菜单，Step 1 的
        // `the_popup_places_compute_empty_this_slice`（断 `is_empty()`）与实现自相矛盾。
        // 规则本身是平台那条：`ActionUpdater.kt:470-500` 的 `hideEmpty` —— 本位下没有任何
        // 可见后代的 popup 组不进树（`rules.rs:40-56` 记着这条"故意暂不译"的差形，本片就是落点）。
        // 唯一的"照画"例外是 spec §1 的顶层空槽：表里根本没写孩子的组，在常驻条上必须照画、
        // 置灰、不消失（今天的表见 `catalog.rs:181-188`——那 10 个占位槽各带一行「（成员待抄）」，
        // 因此这条例外今天只由 `an_empty_top_slot_is_drawn_greyed_and_never_disappears` 钉住）。
        let table_empty_top_slot = group.children.is_empty() && place == Place::MainMenu;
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
                    return Vec::new(); // 该位不可见 ⇒ 消失（与"空组置灰"是两回事）
                }
                let icon = action::ActionRegistry::global(cx)
                    .entry(entry_id.clone())
                    .and_then(|entry| entry.icon.clone());
                vec![Node::Item {
                    id: entry_id.clone(),
                    title: p.text,
                    icon,
                    enabled: p.enabled,
                }]
            }
            Member::Group(child) => build_inline(child, place, cx),
        })
        .collect();
    // tidy 只在输入层去了首/尾/连续；子项被 present 打掉或组被摊平之后可能新冒出首尾分隔线，再来一次。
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
    use crate::action::Place;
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
            // 顶层第 12 槽（帮助）今天的生产真值：占位槽**带一行**「（成员待抄）」，
            // 所以它是"照画 + 点得开 + 里面一行灰"，不是空树。计划把这条写成
            // `enabled: false` + `children.is_empty()`，前提是该槽"表里没写孩子"，与
            // `catalog.rs:181-188` 的 `placeholder()` 不符（见报告）。"表里空 ⇒ 照画置灰"
            // 那条产出规则由下面 `an_empty_top_slot_...` 直接钉，两处合起来才是计划的本意。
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
    fn an_empty_top_slot_is_drawn_greyed_and_never_disappears(cx: &mut TestAppContext) {
        // `build_inline` 里 `table_empty_top_slot` 那个布尔的唯一证据：它区分两种"孩子为空"——
        // 表里空（MainMenu 上照画 + 置灰 + 不消失）与本位无可见后代（照 `hideEmpty` 消失）。
        // 今天的表没有真空槽（占位槽各带一行「（成员待抄）」），故只能用合成注册表把这条规则
        // 本身钉住；删掉那个布尔，本条的前半立即红。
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
            assert!(!enabled, "没内容的组置灰（rules::group_enabled 只看内容）");
            assert!(children.is_empty(), "空就是空，不垫任何行");
            // 对照分支：同一个空组换到没有条目的弹层位上就该消失——没有这个布尔放行。
            assert!(
                tree(Place::EditorPopup, cx).is_empty(),
                "本位无可见后代 ⇒ 不进树"
            );
        });
    }

    #[gpui_kit::test]
    fn the_window_group_members_carry_the_nine_registered_panel_titles(cx: &mut TestAppContext) {
        // 11·4 再复审 M3 欠的那半条证据：窗口组成员的**标题**今天只钉过 terminal 一块
        // （`views.rs` 的 `a_tool_window_entry_is_visible_in_the_bar`），这里补全整表。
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
                .map(|node| match node {
                    Node::Item { title, .. } => title.to_string(),
                    other => {
                        panic!(
                            "窗口组成员该是条目行，实测: {:?}",
                            names(std::slice::from_ref(other))
                        )
                    }
                })
                .collect();
            let mut want: Vec<String> = [
                "项目",
                "提交",
                "结构",
                "构建",
                "问题",
                "通知",
                "目标",
                "终端",
                "拉取请求",
            ]
            .iter()
            .map(|title| title.to_string())
            .collect();
            got.sort();
            want.sort();
            assert_eq!(
                got, want,
                "窗口组 9 个成员的标题集合必须等于面板注册表里那 9 个中文 title"
            );
        });
    }

    #[gpui_kit::test]
    fn separators_are_tided_out_of_the_submenu(cx: &mut TestAppContext) {
        // FileMenu 表里首成员是一个子组、其后紧跟分隔线；不应出现首尾分隔线。
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            let Node::Submenu { children, .. } = &nodes[0] else {
                panic!("文件(F) 该是子菜单");
            };
            assert!(
                !matches!(children.first(), Some(Node::Separator)),
                "首分隔线该去掉，实测: {:?}",
                names(children)
            );
            assert!(
                !matches!(children.last(), Some(Node::Separator)),
                "尾分隔线该去掉，实测: {:?}",
                names(children)
            );
        });
    }

    #[gpui_kit::test]
    fn stubs_and_live_entries_split_the_enabled_flag(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            let Node::Submenu { children, .. } = &nodes[0] else {
                panic!()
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
        });
    }

    #[gpui_kit::test]
    fn shortcut_only_entries_never_reach_the_tree(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            assert!(
                !names(&nodes).iter().any(|n| n.starts_with("kit:")),
                "纯键位动作不进菜单: {:?}",
                names(&nodes)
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
            assert!(tree(Place::EditorPopup, cx).is_empty());
            assert!(tree(Place::ToolwindowPopup, cx).is_empty());
        });
    }

    fn window_enabled(node: &Node) -> bool {
        matches!(node, Node::Submenu { enabled, .. } if *enabled)
    }
}
