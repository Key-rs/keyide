//! 平台译形规则：内核的组树到载体可见形态之间那层纯改写（spec §5 第 2 步）。
//!
//! 出处：`ActionUpdater.kt:853-863`（空组与无可见子项）、`Utils.kt:803-836`（分隔线）。
//!
//! 三条规则在本片只有测试读点，真正的调用方是 11·5 的投影（`tree()` 里 tidy 裁分隔线、
//! group_enabled 定组的灰态）——逐条放行，不用模块级属性（计划 §全局约束）。

use crate::action::{Group, Member};

/// 去掉首、尾、连续的分隔线。返回引用：成员树只在启动时建一次，投影阶段零克隆。
#[allow(dead_code)] // 缝留给 11·5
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
#[allow(dead_code)] // 缝留给 11·5 判"空组照画但置灰"
pub fn has_content(members: &[Member]) -> bool {
    members.iter().any(|m| !matches!(m, Member::Separator))
}

/// 组的可用态——**只看内容，不看子项是否全灰**。
///
/// 平台那条"无可用子项则组 disable"我们**故意不译**：本切片的表以 Stub 为主，
/// `FileMenu` 今天 20 行全是灰的，按平台语义整组置灰 ⇒ 菜单点不开 ⇒ 与 spec §1
/// "差出来的那些项照样画出来、恒灰"直接冲突。等 11·4 之后有真可用项了，再按
/// `ActionUpdater.kt:853-863` 补这条；`Group::popup` 字段已经留着，判定只多一个 AND。
#[allow(dead_code)] // 缝留给 11·5
pub fn group_enabled(group: &Group) -> bool {
    has_content(&group.children)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionId, Group, Member};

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
        // 空组照画但置灰（Presentation.java:90,755-779）——"空"的定义是分隔线不算内容。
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
