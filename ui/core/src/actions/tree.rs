//! 载体无关的产出面（F-4）：内核表 + 一个 `Place` ⇒ 一棵可直接画的节点树。

use std::collections::HashSet;

use gpui_kit::{App, ReadGlobal, SharedString};

use super::kernel::{self, ActionId, Entry, Group, Member, Place};
use super::rules;

#[derive(Clone)]
#[allow(dead_code)]
pub enum Node {
    Item {
        id: ActionId,
        title: SharedString,
        icon: Option<SharedString>,
        shortcut: Option<SharedString>,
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

/// 现算一棵树。
pub fn tree(place: Place, cx: &App) -> Vec<Node> {
    let registry = kernel::ActionRegistry::global(cx);
    let mut nodes: Vec<Node> = registry
        .groups()
        .iter()
        .flat_map(|group| build_inline(group, place, cx))
        .collect();
    if matches!(
        place,
        Place::ActionSearch | Place::MainToolbar | Place::EditorPopup | Place::ToolwindowPopup
    ) {
        let mut seen = HashSet::new();
        collect_action_ids(&nodes, &mut seen);
        let mut unattached: Vec<(&ActionId, &Entry)> = registry
            .entries()
            .filter(|(id, _)| !seen.contains(*id))
            .collect();
        unattached.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        for (id, entry) in unattached {
            let presentation = kernel::present(id.clone(), place, cx);
            if !presentation.visible {
                continue;
            }
            nodes.push(Node::Item {
                id: id.clone(),
                title: presentation.text,
                icon: entry.icon.clone(),
                shortcut: entry.shortcut.clone(),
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
                out.insert(id.clone());
                collect_action_ids(children, out);
            }
            Node::Separator => {}
        }
    }
}

fn build_group(group: &Group, children: Vec<Node>, cx: &App) -> Node {
    Node::Submenu {
        id: group.id.clone(),
        title: localize_action_text(cx, &group.id, &group.title, true),
        icon: group.icon.clone(),
        enabled: rules::group_enabled(group),
        children,
    }
}

fn draws_empty_top_slots(place: Place) -> bool {
    matches!(place, Place::MainMenu)
}

fn build_inline(group: &Group, place: Place, cx: &App) -> Vec<Node> {
    if group.popup {
        let children = build_members(&group.children, place, cx);
        let table_empty_top_slot = group.children.is_empty() && draws_empty_top_slots(place);
        if children.is_empty() && !table_empty_top_slot {
            Vec::new()
        } else {
            vec![build_group(group, children, cx)]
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
                let p = kernel::present(entry_id.clone(), place, cx);
                if !p.visible {
                    return Vec::new();
                }
                let entry = kernel::ActionRegistry::global(cx).entry(entry_id.clone());
                let icon = entry.as_ref().and_then(|entry| entry.icon.clone());
                let shortcut = entry.and_then(|entry| entry.shortcut.clone());
                vec![Node::Item {
                    id: entry_id.clone(),
                    title: localize_action_text(cx, entry_id, &p.text, false),
                    icon,
                    shortcut,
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

fn localize_action_text(
    cx: &App,
    id: &ActionId,
    fallback: &SharedString,
    group: bool,
) -> SharedString {
    let Some(application) = crate::host::host_application(cx) else {
        return fallback.clone();
    };
    let prefixes: [&str; 2] = if group {
        ["group", "action"]
    } else {
        ["action", "group"]
    };
    for prefix in prefixes {
        let key = format!("{prefix}.{}.text", id.as_str());
        for bundle in [
            "messages.ActionsBundle",
            "messages.LocalHistoryBundle",
            "messages.VcsBundle",
            "messages.IdeBundle",
        ] {
            if let Some(text) = application.i18n().text_in_bundle(Some(bundle), &key) {
                return strip_mnemonics(&text).into();
            }
        }
    }
    let menu_key = format!("menu.{}", id.as_str());
    if let Some(text) = application
        .i18n()
        .text_in_bundle(Some("messages.KeyideBundle"), &menu_key)
    {
        return strip_mnemonics(&text).into();
    }
    fallback.clone()
}

fn strip_mnemonics(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
            continue;
        }
        out.push(ch);
    }
    out
}

/// 产出端的第二次整理：去首/连续/尾分隔线。
pub fn tidy_nodes(nodes: Vec<Node>) -> Vec<Node> {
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
