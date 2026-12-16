//! 平台译形规则：内核的组树到载体可见形态之间那层纯改写（spec §5 第 2 步）。
//!
//! 出处：分隔线两条——`ActionUpdater.kt:853-863`（`removeUnnecessarySeparators`）与
//! `Utils.kt:803-836`（`filterInvisible`）；空组置灰一条——`ActionUpdater.kt:470-500`。
//!
//! 三条规则都已有生产读点：`tree::build_members` 用 `tidy` 排成员并去分隔线、`tree::build_group`
//! 经 `group_enabled` 定组的 `enabled` 位（载体不投影组级灰，切片 11·7 裁定 C，见 `carrier.rs`
//! 模块文档），`has_content` 由 `group_enabled` 调用。故本文件的 `#[allow(dead_code)]` 为 0，也不用模块级属性。

use crate::action::{Group, Member};

/// 去掉首、尾、连续的分隔线。返回引用：成员树只在启动时建一次，投影阶段零克隆。
///
/// 前置条件：`tidy` 只看成员树、不看可见性。调用方若先 `tidy` 再按位裁可见性
/// （`present(..).visible`），裁完必须在产出端再去一次首/连续/尾重——被裁掉的可见项
/// 会把原本分开的两条线连成一条，或在头尾留下孤线。`tree::build_members` 正是这么做的，
/// 那条二次整理的证据是 `tree.rs` 的 `the_output_side_retides_after_visibility_pruning`
/// （合成一份"裁完才出现相邻线"的输入；真表在 `MainMenu` 上裁不掉任何行，证不了这件事）。
pub fn tidy(members: &[Member]) -> Vec<&Member> {
    let mut out: Vec<&Member> = Vec::with_capacity(members.len());
    for member in members {
        if matches!(member, Member::Separator) {
            // 空 = 处在首位；上一条也是分隔线 = 处在连续位。两种都丢。
            if out.is_empty() || matches!(out.last(), Some(Member::Separator)) {
                continue;
            }
        }
        out.push(member);
    }
    if matches!(out.last(), Some(Member::Separator)) {
        out.pop();
    }
    out
}

/// 分隔线不算内容。
pub fn has_content(members: &[Member]) -> bool {
    members.iter().any(|m| !matches!(m, Member::Separator))
}

/// 组的可用态——**只看内容，不看子项是否全灰**。
///
/// 平台那条规则我们**故意不译**，且它的形状要先说准（`ActionUpdater.kt:470-500` 实测）：
/// 置灰走的是**可见性轴**——`if (!performOnly && !hasVisible && disableEmpty) presentation.setEnabled(false)`
/// （`:493-495`），而 `disableEmpty` 还要 `isPopup && !skipChecks && presentation.isDisableGroupIfEmpty`
/// （`:470`）；"子项全不可用"那个 `!hasEnabled` 命中的是 **hide** 分支
/// （`:500` 的 `!hasEnabled && hideDisabled || !hasVisible && hideEmpty`），不是 disable。
/// 本切片的表以 Stub 为主，`FileMenu` 今天 20 行全是灰的，若照"子项全不可用"把整组置灰
/// 乃至隐藏 ⇒ 菜单点不开 ⇒ 与 spec §1"差出来的那些项照样画出来、恒灰"直接冲突。
///
/// 因此将来真要对齐平台，**不是在这里再加一个 AND**：`hasVisible`/`hasEnabled` 都得按 `place`
/// 拿 `cx` 逐个算子项呈现，而本函数只拿得到 `&Group`。等 11·4 之后有真可用项了，按
/// `ActionUpdater.kt:470-500` 补这条 ⇒ 换签名接上 `place` 与 `cx`；`Group::popup` 对应平台的
/// `isPopup`，字段已经留着。
///
/// 现状补一句：**结构版 `hideEmpty` 已在 `tree::build_inline` 落地**（按"本位算得出的孩子是否为
/// 空"决定 popup 组进不进树，顶层空槽另按 spec §1 照画），本函数仍只管内容。它算出的 `enabled`
/// 是内核侧的灰——载体不投影组级灰（切片 11·7 裁定 C，见 `carrier.rs` 模块文档）。
pub fn group_enabled(group: &Group) -> bool {
    has_content(&group.children)
}

#[cfg(test)]
mod tests {
    use super::*;
    // `super::*` 已经把 `Group`、`Member` 带进来了（它们是本模块顶部的私有导入），这里只补主键。
    use crate::action::ActionId;

    fn a(name: &str) -> Member {
        Member::Action(ActionId::new(name))
    }

    #[test]
    fn tidy_drops_leading_trailing_and_repeated_separators() {
        // 平台语义：分隔线去首/尾/连续（Utils.kt:803-836）。
        let members = vec![
            Member::Separator,
            a("A"),
            Member::Separator,
            Member::Separator,
            a("B"),
            Member::Separator,
        ];
        let kept: Vec<bool> = tidy(&members)
            .iter()
            .map(|m| matches!(m, Member::Separator))
            .collect();
        assert_eq!(kept, vec![false, true, false], "只剩中间那一条分隔线");
    }

    #[test]
    fn has_content_ignores_separators_only() {
        // 空组照画不消失（`ActionUpdater.kt:470` 的 disableEmpty 前提、`:493-495` 只 setEnabled
        // 不 setVisible）——"空"的定义是分隔线不算内容；组级灰不投影，裁定 C 见 `carrier.rs`。
        assert!(!has_content(&[]));
        assert!(!has_content(&[Member::Separator, Member::Separator]));
        assert!(has_content(&[a("A")]));
        // 子组哪怕自身是空的，对父组而言仍是"一个成员"。
        assert!(has_content(&[Member::Group(Group::new(
            ActionId::new("Empty"),
            "空",
            true,
            vec![],
        ))]));
    }

    #[test]
    fn group_enabled_follows_content_not_child_liveness() {
        // 本片裁定：顶层/子组的可用态只看"有没有内容"，不看子项是否全灰。
        // 理由见 rules.rs 文档注释——静态表里 File 组今天全是 Stub，按"子项全不可用则组置灰"
        // 会连菜单都点不开，与 spec §1"照样画出来、恒灰"直接矛盾。
        assert!(group_enabled(&Group::new(
            ActionId::new("FileMenu"),
            "文件(F)",
            true,
            vec![Member::Separator, a("Exit")],
        )));
        assert!(!group_enabled(&Group::new(
            ActionId::new("Empty"),
            "空",
            true,
            vec![Member::Separator],
        )));
    }
}
