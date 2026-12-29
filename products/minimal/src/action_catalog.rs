//! minimal 产品动作目录（F-4）：只提供最小可用的核心动作与窗口组，不引用 IDEA 目录/插件数据。

use std::rc::Rc;

use keyide_ui::api::actions::builtin::{
    FindInPathAction, GotoAction, MENU_SEARCH, OpenFolderAction, ReplaceInPathAction,
    SaveAllAction, ShowSettingsAction, UndoWorkspaceEditAction,
};
use keyide_ui::api::actions::kernel::{
    ActionCatalogProvider, ActionId, Entry, Group, Member, action_catalog_provider,
    install_action_catalog_provider,
};
use keyide_ui::api::kit::component::dock::{ClosePanel, ToggleZoom};

pub fn id(name: &str) -> ActionId {
    ActionId::new(name)
}

pub fn entries() -> Vec<(ActionId, Entry)> {
    vec![
        (
            id("OpenFile"),
            Entry::live("打开(O)…", MENU_SEARCH, || Box::new(OpenFolderAction)),
        ),
        (
            id("SaveAll"),
            Entry::live("全部保存(S)", MENU_SEARCH, || Box::new(SaveAllAction)),
        ),
        (
            id("UndoWorkspaceEdit"),
            Entry::live(
                "撤销工作区修改",
                &[keyide_platform::commands::CommandPlace::ActionSearch],
                || Box::new(UndoWorkspaceEditAction),
            ),
        ),
        (
            id("FindInPath"),
            Entry::live("在文件中查找", MENU_SEARCH, || {
                Box::new(FindInPathAction)
            }),
        ),
        (
            id("ReplaceInPath"),
            Entry::live("在文件中替换", MENU_SEARCH, || {
                Box::new(ReplaceInPathAction)
            }),
        ),
        (
            id("ShowSettings"),
            Entry::live("设置(I)…", MENU_SEARCH, || Box::new(ShowSettingsAction)),
        ),
        (
            id("GotoAction"),
            Entry::shortcut_only("查找操作(F)…", || Box::new(GotoAction)),
        ),
        (
            id("kit:ClosePanel"),
            Entry::shortcut_only("关闭面板", || Box::new(ClosePanel)),
        ),
        (
            id("kit:ToggleZoom"),
            Entry::shortcut_only("最大化/还原停靠区", || Box::new(ToggleZoom)),
        ),
    ]
}

pub fn top_level(window_members: Vec<Member>) -> Vec<Group> {
    vec![
        Group::new(
            id("FileMenu"),
            "文件(F)",
            true,
            vec![
                Member::Action(id("OpenFile")),
                Member::Action(id("SaveAll")),
                Member::Separator,
                Member::Action(id("ShowSettings")),
            ],
        ),
        Group::new(id("WindowMenu"), "窗口(W)", true, window_members),
    ]
}

/// minimal 动作目录提供者。
pub struct MinimalActionCatalog;

impl ActionCatalogProvider for MinimalActionCatalog {
    fn entries(&self) -> Vec<(ActionId, Entry)> {
        entries()
    }

    fn top_level(&self, window_members: Vec<Member>) -> Vec<Group> {
        top_level(window_members)
    }
}

pub fn provider() -> Rc<dyn ActionCatalogProvider> {
    Rc::new(MinimalActionCatalog)
}

pub fn install(cx: &mut keyide_ui::api::kit::App) {
    install_action_catalog_provider(cx, provider());
}

pub fn install_if_missing(cx: &mut keyide_ui::api::kit::App) {
    if action_catalog_provider(cx).is_none() {
        install(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_ui::api::actions::kernel::Kind;

    #[test]
    fn minimal_catalog_entries_are_unique_and_include_show_settings() {
        let all = entries();
        let mut ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total);
        assert!(all.iter().any(|(id, _)| id.as_str() == "ShowSettings"));
        assert!(
            all.iter().any(|(id, entry)| id.as_str() == "ShowSettings"
                && matches!(entry.kind, Kind::Live { .. }))
        );
        let groups = top_level(vec![Member::Action(id("ActivateProjectToolWindow"))]);
        assert!(groups.iter().any(|group| group.id.as_str() == "WindowMenu"));
        assert!(!groups.iter().any(|group| group.id.as_str() == "EditMenu"));
    }
}
