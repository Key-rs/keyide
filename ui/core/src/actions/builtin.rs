//! 通用内置动作类型（F-4）：动作结构体/命名空间从产品代码抽离到通用层，
//! 产品包、插件与通用动作目录共享同一组动作 id 类型。

use gpui_kit::{Action, SharedString};
use keyide_platform::commands::CommandPlace as Place;

use crate::panels::PanelName;

/// 菜单与命令面板都可见的动作位集（平台 `searchable` 默认为真）。
pub const MENU_SEARCH: &[Place] = &[Place::MainMenu, Place::ActionSearch];
/// 仅菜单栏可见（平台 `searchable="false"` 的组/行）。
pub const MENU_ONLY: &[Place] = &[Place::MainMenu];

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct OpenFolderAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct CloseProjectAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct SaveAllAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = workspace, no_json)]
pub struct ShowLocalHistoryAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = run, no_json)]
pub struct RunActiveConfigAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = run, no_json)]
pub struct EditRunConfigurationsAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = run, no_json)]
pub struct StopActiveRunAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugActiveAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct ToggleLineBreakpointAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugContinueAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugStepOverAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugStepInAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = debug, no_json)]
pub struct DebugStepOutAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct RenameSymbolAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct UndoWorkspaceEditAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct FindInPathAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct ReplaceInPathAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct ShowParameterInfoAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct HighlightUsagesInFileAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = test, no_json)]
pub struct RunTestsAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = build, no_json)]
pub struct BuildProjectAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = build, no_json)]
pub struct RebuildProjectAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = build, no_json)]
pub struct CleanProjectAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = settings, no_json)]
pub struct ShowSettingsAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = settings, no_json)]
pub struct ShowPluginsAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = settings, no_json)]
pub struct ToggleSettingsEntryMenuAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = action, no_json)]
pub struct SearchEverywhereAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = settings, no_json)]
pub struct CheckForUpdatesAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = action, no_json)]
pub struct GotoAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = chrome, no_json)]
pub struct ToggleMainMenu;

/// 切换主菜单显示模式：汉堡态（☰ 展开）↔ 合并到主工具栏（IDEA `ShowMode.TOOLBAR_WITH_MENU`）。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = chrome, no_json)]
pub struct ToggleViewModeAction;

/// 标题栏组合框展开下拉弹层：`menu` 为稳定菜单键，`anchor_x` 为触发点窗口坐标。
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = chrome, no_json)]
pub struct OpenTitleBarDropdown {
    pub menu: SharedString,
    pub anchor_x: f32,
}

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = dock, no_json)]
pub struct FocusToolWindow(pub PanelName);

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = dock, no_json)]
pub struct HideToolWindow(pub PanelName);

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = dock, no_json)]
pub struct OpenToolwindowMenu(pub PanelName);

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = dock, no_json)]
pub struct ResetToolWindowLayoutAction;
