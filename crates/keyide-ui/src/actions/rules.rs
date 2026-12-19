//! 平台译形规则（F-4）：内核组树到载体可见形态之间的纯改写。

use super::kernel::{Group, Member};

/// 去掉首、尾、连续的分隔线。
pub fn tidy(members: &[Member]) -> Vec<&Member> {
    let mut out: Vec<&Member> = Vec::with_capacity(members.len());
    for member in members {
        if matches!(member, Member::Separator)
            && (out.is_empty() || matches!(out.last(), Some(Member::Separator)))
        {
            continue;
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

/// 组的可用态——只看内容，不看子项是否全灰。
pub fn group_enabled(group: &Group) -> bool {
    has_content(&group.children)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::kernel::ActionId;

    fn a(name: &str) -> Member {
        Member::Action(ActionId::new(name))
    }

    #[test]
    fn tidy_drops_leading_trailing_and_repeated_separators() {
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
        assert_eq!(kept, vec![false, true, false]);
    }

    #[test]
    fn has_content_ignores_separators_only() {
        assert!(!has_content(&[]));
        assert!(!has_content(&[Member::Separator, Member::Separator]));
        assert!(has_content(&[a("A")]));
        assert!(has_content(&[Member::Group(Group::new(
            ActionId::new("Empty"),
            "空",
            true,
            vec![],
        ))]));
    }

    #[test]
    fn group_enabled_follows_content_not_child_liveness() {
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
