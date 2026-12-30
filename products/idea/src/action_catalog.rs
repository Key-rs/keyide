//! IDEA Community 主菜单动作目录：12 个顶层菜单由 [`crate::menu_data`] 提供，
//! 叶子动作在这里登记为 `Entry`（有真实动作的 Live，其余 Stub 禁用并在界面上保持
//! IDEA 一致的标题 / 快捷键 / 图标）。
//!
//! 数据出处：`.scratch/ui-parity-rework/_tools/extract_menus.py`（IDEA Community OSS
//! 安装包 action XML + 默认键位表 + 中文语言包标签）与 `_ref/intellij-community` 的
//! `PlatformActions.xml` / `LangActions.xml` / `VcsActions.xml`；文件菜单按
//! `.scratch/user-exp-native.png` 实测截图逐行核对。

use std::collections::HashSet;
use std::rc::Rc;

use keyide_platform::ui::action::{
    ActionContribution, ActionGroupContribution, ActionMember, ActionUpdateThread,
};
use keyide_ui::api::actions::builtin::{
    BuildProjectAction, CheckForUpdatesAction, CleanProjectAction, CloseProjectAction,
    DebugActiveAction, DebugContinueAction, DebugStepInAction, DebugStepOutAction,
    DebugStepOverAction, EditRunConfigurationsAction, FindInPathAction, GotoAction,
    HighlightUsagesInFileAction, OpenFolderAction, RebuildProjectAction, RenameSymbolAction,
    ReplaceInPathAction, ResetToolWindowLayoutAction, RunActiveConfigAction, RunTestsAction,
    SaveAllAction, SearchEverywhereAction, ShowLocalHistoryAction, ShowParameterInfoAction,
    ShowPluginsAction, ShowSettingsAction, StopActiveRunAction, ToggleLineBreakpointAction,
    ToggleViewModeAction, UndoWorkspaceEditAction,
};
pub use keyide_ui::api::actions::builtin::{MENU_ONLY, MENU_SEARCH};
use keyide_ui::api::actions::kernel::{
    ActionCatalogProvider, ActionId, Entry, Group, Kind, MainMenuLayout, Member, Place,
    action_catalog_provider, install_action_catalog_provider,
};

use keyide_ui::api::actions::palette::{SearchEverywhereTab, SearchInTab};

use crate::menu_data::{MENUS, MenuNode};

#[path = "welcome_menu.rs"]
mod welcome_menu;

/// 平台 `searchable` 默认为真 ⇒ 菜单里看得见的行，命令面板也该看得见。
pub fn id(name: &str) -> ActionId {
    ActionId::new(name)
}

fn menu_entries(nodes: &'static [MenuNode], out: &mut Vec<(ActionId, Entry)>) {
    for node in nodes {
        match node {
            MenuNode::Separator => {}
            MenuNode::Submenu { children, .. } => menu_entries(children, out),
            MenuNode::Item(item) => {
                out.push((id(item.id), menu_entry(item)));
            }
        }
    }
}

/// 一条菜单叶子的登记项：真实动作接线用 [`live_action`]，其余按 IDEA 原生禁用态
/// （Stub，带真实标题/快捷键/图标）保留在菜单与命令面板里。
fn menu_entry(item: &crate::menu_data::MenuItem) -> Entry {
    let places = MENU_SEARCH;
    let mut entry = if let Some(build) = live_action(item.id) {
        Entry::live(item.title, places, build)
    } else {
        Entry::stub(item.title, places)
    };
    if item.id == "CloseProject" {
        entry.availability = Some(Rc::new(|cx, _| {
            use keyide_platform::commands::CommandAvailability;
            if keyide_ui::api::runtime::workspace::active_handle(cx)
                .is_some_and(|handle| !handle.is_home())
            {
                CommandAvailability::ENABLED
            } else {
                CommandAvailability::HIDDEN
            }
        }));
    }
    if matches!(
        item.id,
        "FileMenu.RemoteDevelopmentActions" | "CMake.CreateLists"
    ) {
        entry.availability = Some(Rc::new(|cx, place| {
            use keyide_platform::commands::CommandAvailability;
            if place == Place::MainMenu
                && keyide_ui::api::runtime::workspace::active_handle(cx)
                    .is_some_and(|handle| handle.is_home())
            {
                CommandAvailability::HIDDEN
            } else {
                CommandAvailability::ENABLED
            }
        }));
    }
    if let Some(icon) = item.icon {
        entry = entry.with_icon(icon);
    }
    if let Some(shortcut) = item.shortcut {
        entry = entry.with_shortcut(shortcut);
    }
    entry
}

fn live_action(entry_id: &str) -> Option<fn() -> Box<dyn keyide_ui::api::kit::Action>> {
    let build: fn() -> Box<dyn keyide_ui::api::kit::Action> = match entry_id {
        "OpenFile" => || Box::new(OpenFolderAction),
        "CloseProject" => || Box::new(CloseProjectAction),
        "SaveAll" => || Box::new(SaveAllAction),
        "ShowSettings" => || Box::new(ShowSettingsAction),
        "editRunConfigurations" => || Box::new(EditRunConfigurationsAction),
        "ShowPlugins" => || Box::new(ShowPluginsAction),
        "LocalHistory" => || Box::new(ShowLocalHistoryAction),
        "LocalHistory.ShowHistory"
        | "LocalHistory.ShowSelectionHistory"
        | "LocalHistory.ShowProjectHistory" => || Box::new(ShowLocalHistoryAction),
        "CompileDirty" => || Box::new(BuildProjectAction),
        "CompileProject" => || Box::new(RebuildProjectAction),
        "SearchEverywhere" => || Box::new(SearchEverywhereAction),
        "GotoFile" | "RecentFiles" => || Box::new(SearchInTab(SearchEverywhereTab::Files)),
        "GotoText" => || Box::new(SearchInTab(SearchEverywhereTab::Text)),
        "CheckForUpdate" => || Box::new(CheckForUpdatesAction),
        "GotoAction" => || Box::new(GotoAction),
        "FindInPath" => || Box::new(FindInPathAction),
        "ReplaceInPath" => || Box::new(ReplaceInPathAction),
        "RestoreDefaultLayout" => || Box::new(ResetToolWindowLayoutAction),
        "ToggleViewMode" => || Box::new(ToggleViewModeAction),
        _ => return None,
    };
    Some(build)
}

fn needs_ready(entry_id: &str) -> bool {
    matches!(entry_id, "CompileDirty" | "CompileProject")
}

pub fn entries() -> Vec<(ActionId, Entry)> {
    let mut out: Vec<(ActionId, Entry)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for menu in MENUS {
        let mut list = Vec::new();
        menu_entries(menu.children, &mut list);
        for (entry_id, entry) in list {
            if !seen.insert(entry_id.as_str().to_string()) {
                continue;
            }
            let entry = if needs_ready(entry_id.as_str()) {
                entry.with_readiness(keyide_platform::readiness::ReadinessKind::Ready)
            } else {
                entry
            };
            out.push((entry_id, entry));
        }
    }
    out.extend(welcome_menu::CONTEXT_COMMANDS.iter().map(|item| {
        let mut entry = menu_entry(item);
        entry.places = MENU_ONLY;
        (id(item.id), entry)
    }));
    push_extras(&mut out);
    let mut unique = HashSet::new();
    out.retain(|(entry_id, _)| unique.insert(entry_id.as_str().to_string()));
    out
}

/// 只占键位 / 工具窗 / 编辑器 / 调试运行等非顶层菜单入口。
fn push_extras(out: &mut Vec<(ActionId, Entry)>) {
    out.push((
        id("kit:ClosePanel"),
        Entry::shortcut_only("关闭面板", || {
            Box::new(keyide_ui::api::kit::component::dock::ClosePanel)
        }),
    ));
    out.push((
        id("kit:ToggleZoom"),
        Entry::shortcut_only("最大化/还原停靠区", || {
            Box::new(keyide_ui::api::kit::component::dock::ToggleZoom)
        }),
    ));
    out.push((
        id("GotoAction"),
        Entry::shortcut_only("查找操作(F)…", || Box::new(GotoAction)),
    ));
    out.push((
        id("GoToDefinition"),
        Entry::shortcut_only("转到定义", || {
            Box::new(keyide_ui::api::kit::component::input::GoToDefinition)
        }),
    ));
    out.push((
        id("RunActiveConfigAction"),
        Entry::shortcut_only("运行活动配置", || Box::new(RunActiveConfigAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("StopActiveRunAction"),
        Entry::shortcut_only("停止运行", || Box::new(StopActiveRunAction)),
    ));
    out.push((
        id("DebugActiveAction"),
        Entry::shortcut_only("调试活动配置", || Box::new(DebugActiveAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("ToggleLineBreakpointAction"),
        Entry::shortcut_only("切换行断点", || Box::new(ToggleLineBreakpointAction)),
    ));
    out.push((
        id("DebugContinueAction"),
        Entry::shortcut_only("继续运行", || Box::new(DebugContinueAction)),
    ));
    out.push((
        id("DebugStepOverAction"),
        Entry::shortcut_only("单步跳过", || Box::new(DebugStepOverAction)),
    ));
    out.push((
        id("DebugStepInAction"),
        Entry::shortcut_only("单步进入", || Box::new(DebugStepInAction)),
    ));
    out.push((
        id("DebugStepOutAction"),
        Entry::shortcut_only("单步跳出", || Box::new(DebugStepOutAction)),
    ));
    out.push((
        id("RenameSymbolAction"),
        Entry::live("重命名符号", &[Place::EditorPopup], || {
            Box::new(RenameSymbolAction)
        }),
    ));
    out.push((
        id("UndoWorkspaceEdit"),
        Entry::live(
            "撤销工作区修改",
            &[Place::EditorPopup, Place::ActionSearch],
            || Box::new(UndoWorkspaceEditAction),
        ),
    ));
    out.push((
        id("ShowParameterInfoAction"),
        Entry::live("参数信息", &[Place::EditorPopup], || {
            Box::new(ShowParameterInfoAction)
        }),
    ));
    out.push((
        id("HighlightUsagesInFileAction"),
        Entry::live("在文件中高亮用法", &[Place::EditorPopup], || {
            Box::new(HighlightUsagesInFileAction)
        }),
    ));
    out.push((
        id("RunTestsAction"),
        Entry::shortcut_only("运行全部测试", || Box::new(RunTestsAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("BuildProjectAction"),
        Entry::live("构建项目", MENU_SEARCH, || Box::new(BuildProjectAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("RebuildProjectAction"),
        Entry::live("重新构建项目", MENU_SEARCH, || {
            Box::new(RebuildProjectAction)
        })
        .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("CleanProjectAction"),
        Entry::live("清理项目", MENU_SEARCH, || Box::new(CleanProjectAction))
            .with_readiness(keyide_platform::readiness::ReadinessKind::Ready),
    ));
    out.push((
        id("ResetToolWindowLayout"),
        Entry::live("恢复默认布局", MENU_SEARCH, || {
            Box::new(ResetToolWindowLayoutAction)
        }),
    ));
    // 旧目录里由产物插件挂进文件菜单的固定行（`MENU_ONLY` 仅菜单栏可见）。
    let _ = MENU_ONLY;
}

/// IDE 菜单顺序由 `MENUS` 定义；注册的工具窗口注入 View ▸ Tool Windows。
pub fn top_level(window_members: Vec<Member>) -> Vec<Group> {
    let mut used_group_ids: HashSet<String> = HashSet::new();
    MENUS
        .iter()
        .map(|menu| {
            used_group_ids.insert(menu.id.to_string());
            let children = convert_children(menu.children, &mut used_group_ids, &window_members);
            Group::new(id(menu.id), menu.title, true, children)
        })
        .collect()
}

/// 递归转成内核 `Member`：子菜单保留 group id / 标题 / 图标；`dynamic = true` 的
/// `ToolWindowsGroup` 用运行期工具窗注册表现算的 `window_members` 填充（与窗口菜单同源）。
fn convert_children(
    nodes: &'static [MenuNode],
    used_group_ids: &mut HashSet<String>,
    window_members: &[Member],
) -> Vec<Member> {
    nodes
        .iter()
        .map(|node| match node {
            MenuNode::Separator => Member::Separator,
            MenuNode::Item(item) => Member::Action(id(item.id)),
            MenuNode::Submenu {
                id: submenu_id,
                title,
                icon,
                dynamic,
                children,
            } => {
                let mut gid = (*submenu_id).to_string();
                let mut suffix = 1usize;
                while !used_group_ids.insert(gid.clone()) {
                    gid = format!("{submenu_id}#{suffix}");
                    suffix += 1;
                }
                let kids = if *dynamic && *submenu_id == "ToolWindowsGroup" {
                    window_members.to_vec()
                } else {
                    convert_children(children, used_group_ids, window_members)
                };
                let mut group = Group::new(ActionId::new(gid), *title, true, kids);
                if let Some(icon) = icon {
                    group = group.with_icon(*icon);
                }
                Member::Group(group)
            }
        })
        .collect()
}

/// 产品目录的声明式动作贡献（`ActionContribution` DTO）。
pub fn action_contributions() -> Vec<ActionContribution> {
    entries()
        .into_iter()
        .map(|(entry_id, entry)| {
            let mut contribution =
                ActionContribution::new(entry_id.as_str(), entry.text.to_string())
                    .with_places(
                        entry
                            .places
                            .iter()
                            .map(|place| place.action_place().to_string()),
                    )
                    .with_toggle(entry.toggle);
            if let Some(icon) = &entry.icon {
                contribution = contribution.with_icon(icon.to_string());
            }
            if matches!(entry.kind, Kind::Stub) {
                contribution = contribution.as_stub();
            } else {
                contribution = contribution.with_update_thread(ActionUpdateThread::Ui);
            }
            contribution
        })
        .collect()
}

/// 产品目录的声明式组贡献（`ActionGroupContribution` DTO）。
pub fn group_contributions(window_members: Vec<Member>) -> Vec<ActionGroupContribution> {
    top_level(window_members)
        .iter()
        .map(group_to_contribution)
        .collect()
}

fn group_to_contribution(group: &Group) -> ActionGroupContribution {
    ActionGroupContribution::new(group.id.as_str(), group.title.to_string())
        .with_popup(group.popup)
        .with_children(group.children.iter().map(member_to_contribution))
}

fn member_to_contribution(member: &Member) -> ActionMember {
    match member {
        Member::Action(id) => {
            ActionMember::Action(keyide_platform::ui::action::ActionId::new(id.as_str()))
        }
        Member::Group(group) => ActionMember::Group(Box::new(group_to_contribution(group))),
        Member::Separator => ActionMember::Separator,
    }
}

/// IDEA 动作目录提供者。
pub struct IdeaActionCatalog;

impl ActionCatalogProvider for IdeaActionCatalog {
    fn entries(&self) -> Vec<(ActionId, Entry)> {
        entries()
    }

    fn top_level(&self, window_members: Vec<Member>) -> Vec<Group> {
        top_level(window_members)
    }

    fn main_menu_layout(&self, id: &ActionId, home: bool) -> MainMenuLayout {
        welcome_menu::layout(id.as_str(), home)
    }
}

pub fn provider() -> Rc<dyn ActionCatalogProvider> {
    Rc::new(IdeaActionCatalog)
}

pub fn install(cx: &mut keyide_ui::api::kit::App) {
    install_action_catalog_provider(cx, provider());
}

pub fn install_if_missing(cx: &mut keyide_ui::api::kit::App) {
    if action_catalog_provider(cx).is_none() {
        install(cx);
    }
}
