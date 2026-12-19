//! 工作区动作处理器（UIF-1 从 `workspace.rs` 拆出）：动作处理器与通用动作模型/载体分离，
//! `Workspace` 只负责 Workbench 组合与渲染。

use std::path::Path;

use gpui_kit::PathPromptOptions;
use gpui_kit::{
    App, Context, DismissEvent, Focusable as _, Pixels, ReadGlobal as _, Window, point, px,
};

use crate::action::palette;
use crate::action::{ActionContext, ActionId, ActionRegistry, InvokePluginAction, Place};
use crate::build_actions::{BuildProjectAction, CleanProjectAction, RebuildProjectAction};
use crate::chrome::title_bar::ToggleMainMenu;
use crate::debug_actions::{
    DebugActiveAction, DebugContinueAction, DebugStepInAction, DebugStepOutAction,
    DebugStepOverAction, ToggleLineBreakpointAction,
};
use crate::dock::{self, HideToolWindow, layout, locator};
use crate::plugin::Registry;
use crate::run_actions::{RunActiveConfigAction, StopActiveRunAction};
use crate::settings_actions::{ShowSettingsAction, ToggleSettingsEntryMenuAction};
use crate::test_actions::RunTestsAction;
use crate::vcs_actions::ShowDiffAction;
use crate::workspace::{ActionPopup, Workspace};
use crate::workspace_actions::{OpenFolderAction, SaveAllAction, ShowLocalHistoryAction};
use keyide_platform::external_system::BuildAction;

impl Workspace {
    /// 竖条按钮与快捷键走同一件事：隐藏/显示对应工具窗口；同一组里的其他工具窗口自动隐藏。
    pub(crate) fn on_focus_tool_window(
        &mut self,
        action: &dock::FocusToolWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = action.0;
        if layout::placement_of(Registry::global(cx), name).is_none() {
            return;
        }
        let decision = {
            let area = self.dock_area.read(cx);
            let handle = self.runtime.read(cx).handle.clone();
            let window_id = crate::workspace_runtime::layout_window_id(&handle);
            let shown = locator::is_shown_for(area, name, Some(window_id), cx);
            crate::debug_log!(
                "FocusToolWindow name={} shown={} focused={:?}",
                name.0,
                shown,
                window.focused(cx).map(|handle| format!("{handle:?}"))
            );
            dock::click_semantics(shown)
        };
        self.dock_area.update(cx, |area, cx| match decision {
            dock::Click::Hide => locator::hide(area, name, window, cx),
            dock::Click::Show => locator::reveal(area, name, window, cx),
        });
        crate::action::state::bump(cx);
        let dock_area = self.dock_area.clone();
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    /// 打开通用动作弹层（工具窗口 `⋮` 菜单）：挂到根视图焦点上下文并按 Esc/外点关闭。
    pub(crate) fn open_action_popup(
        &mut self,
        place: Place,
        panel: Option<crate::plugin::PanelName>,
        origin: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::component::menu::PopupMenuItem;
        let mut extra = Vec::new();
        if let Some(panel) = panel
            && place == Place::ToolwindowPopup
        {
            extra.push(PopupMenuItem::new("隐藏").action(Box::new(HideToolWindow(panel))));
        }
        let popup = crate::action::carrier::build_place_popup(
            place,
            extra,
            Some(self.focus_handle.clone()),
            window,
            cx,
        );
        let previous_focus = window.focused(cx);
        let focus_handle = popup.read(cx).focus_handle(cx);
        let dismiss = cx.subscribe_in(&popup, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_action_popup(window, cx);
            cx.notify();
        });
        focus_handle.focus(window, cx);
        self.action_popup = Some(ActionPopup {
            popup,
            origin,
            previous_focus,
            _dismiss: dismiss,
        });
    }

    pub(crate) fn close_action_popup(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(popup) = self.action_popup.take()
            && let Some(focus) = popup.previous_focus
            && !focus.contains_focused(window, cx)
        {
            window.focus(&focus, cx);
        }
    }

    pub(crate) fn on_open_toolwindow_menu(
        &mut self,
        action: &dock::OpenToolwindowMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let anchor = cx
            .try_global::<dock::ToolwindowMenuAnchor>()
            .copied()
            .unwrap_or(dock::ToolwindowMenuAnchor { x: 320., y: 72. });
        self.open_action_popup(
            Place::ToolwindowPopup,
            Some(action.0),
            point(px(anchor.x), px(anchor.y)),
            window,
            cx,
        );
        cx.notify();
    }

    pub(crate) fn on_hide_tool_window(
        &mut self,
        action: &HideToolWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dock_area.update(cx, |area, cx| {
            locator::hide(area, action.0, window, cx);
        });
        crate::action::state::bump(cx);
        let dock_area = self.dock_area.clone();
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    pub(crate) fn on_reset_tool_window_layout(
        &mut self,
        _: &dock::ResetToolWindowLayoutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock_area = self.dock_area.clone();
        layout::apply_default(&dock_area, window.bounds().size, window, cx);
        crate::action::state::bump(cx);
        self.schedule_save(&dock_area, window, cx);
        cx.notify();
    }

    /// 点标题栏 ☰：切换展开菜单（第一组菜单会自动打开，见 `ExpandedMenu::toggle`）。
    pub(crate) fn on_toggle_main_menu(
        &mut self,
        _: &ToggleMainMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.expanded_menu
            .update(cx, |menu, cx| menu.toggle(window, cx));
        cx.notify();
    }

    /// 插件动作入口：按 id 取平台命令贡献，用产品适配的 `ActionContext` 执行。
    pub(crate) fn on_invoke_plugin_action(
        &mut self,
        action: &InvokePluginAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = ActionId::new(action.0.clone());
        let command = ActionRegistry::global(cx).plugin_command(&id);
        if let Some(command) = command {
            let mut context = ActionContext::for_window(window, cx);
            command.execute(&mut context);
        }
    }

    /// 命令面板入口：`GotoAction` 不驮数据，落下来就开面板。
    pub(crate) fn on_goto_action(
        &mut self,
        _: &palette::GotoAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        palette::Palette::open(&self.palette, window, cx);
    }

    /// `Shift+F6`：对活动编辑器光标处符号启动重命名弹层。
    pub(crate) fn on_rename_symbol(
        &mut self,
        _: &crate::editor_actions::RenameSymbolAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.session(cx).editor;
        editor.update(cx, |session, cx| {
            session.begin_rename(window, cx);
        });
    }

    /// `Ctrl+P`：请求并显示当前光标处的参数信息。
    pub(crate) fn on_show_parameter_info(
        &mut self,
        _: &crate::editor_actions::ShowParameterInfoAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.session(cx).editor;
        editor.update(cx, |session, cx| session.request_signature_help(cx));
    }

    /// `Ctrl+Shift+F7`：在文件中高亮当前符号的全部用法。
    pub(crate) fn on_highlight_usages(
        &mut self,
        _: &crate::editor_actions::HighlightUsagesInFileAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.session(cx).editor;
        editor.update(cx, |session, cx| session.request_document_highlights(cx));
    }

    /// `文件 → 打开(O)…`：弹出原生文件夹选择器，选中后切换工程根目录。
    pub(crate) fn on_open_folder(
        &mut self,
        _: &OpenFolderAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session(cx);
        let has_dirty = session.editor.read(cx).has_dirty()
            || self
                .project(cx)
                .is_some_and(|project| project.documents().has_unsaved_changes());
        if has_dirty {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                "有未保存的更改，请先保存后再打开其他文件夹",
            );
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("打开".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = this.update_in(cx, |this, window, cx| {
                            this.switch_folder(&path, window, cx);
                        });
                    }
                }
                Ok(Err(err)) => {
                    let _ = this.update_in(cx, |_, window, cx| {
                        crate::notifications::warning(
                            window,
                            cx,
                            keyide_platform::notifications::WORKSPACE_GROUP,
                            format!("无法打开文件夹选择器：{err}"),
                        );
                    });
                }
                _ => {}
            }
        })
        .detach();
    }

    /// `文件 → 全部保存(S)` / `Ctrl+S`：把所有脏文档写回磁盘，失败逐条通知。
    pub(crate) fn on_save_all(
        &mut self,
        _: &SaveAllAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(vfs) = self.project(cx).map(|project| project.vfs().clone()) else {
            return;
        };
        let session = self.session(cx);
        let results = session
            .editor
            .update(cx, |session, cx| session.save_all(&vfs, cx));
        let saved_any = results.iter().any(Result::is_ok);
        let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
        if !failures.is_empty() {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                format!("保存失败：{}", failures.join("；")),
            );
        }
        if saved_any {
            session.vcs.update(cx, |vcs, cx| vcs.refresh(cx));
        }
    }

    /// 切换到新文件夹工程：建 Project、更新本窗口运行时、按需释放旧工程、持久化 last-folder、重置会话。
    pub(crate) fn switch_folder(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let application = self.application(cx);
        let project = match application.open_folder(path) {
            Ok(project) => project,
            Err(err) => {
                crate::notifications::warning(
                    window,
                    cx,
                    keyide_platform::notifications::WORKSPACE_GROUP,
                    format!("打开文件夹失败：{err}"),
                );
                return;
            }
        };
        let Some(root) = project.root().map(Path::to_path_buf) else {
            return;
        };
        let old_project = self.project(cx);
        self.runtime.update(cx, |runtime, cx| {
            runtime.bind_project(Some(root.clone()), project.clone(), cx);
        });
        if crate::workspace_runtime::is_primary(cx, &self.runtime) {
            crate::workspace_runtime::install_compat(cx, &self.runtime);
        }
        if let Some(old_project) = old_project.as_ref() {
            crate::workspace_runtime::dispose_project_if_unused(cx, old_project, &self.runtime);
        }
        crate::window_sessions::rebind_project(
            self.window_session_id,
            &application,
            &project,
            window,
        );
        crate::app::remember_last_folder(&application, &root);
        // 旧标签清空后焦点可能落在已丢弃的编辑器上；先把焦点收回工作区根，
        // 再由会话恢复决定是否聚焦新工程的标签。
        window.focus(&self.focus_handle, cx);
        Self::restore_project_session(&self.runtime, window, cx);
        crate::action::state::bump(cx);
        cx.notify();
    }

    /// 运行活动配置：启动失败提示原因，随后把 Run 面板显示出来看控制台。
    pub(crate) fn on_run_active(
        &mut self,
        _: &RunActiveConfigAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let error = self
            .session(cx)
            .run
            .update(cx, |run, cx| run.start_active(cx).err());
        if let Some(error) = error {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::RUN_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("run"), window, cx);
        });
        cx.notify();
    }

    pub(crate) fn on_stop_run(
        &mut self,
        _: &StopActiveRunAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session(cx);
        session.run.update(cx, |run, cx| run.stop(cx));
        session.tests.update(cx, |tests, cx| tests.cancel(cx));
    }

    /// 运行全部测试：结果写入 Run 控制台并显示 Run 面板；无 runner/无套件/已有运行进程时通知原因。
    pub(crate) fn on_run_tests(
        &mut self,
        _: &RunTestsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let error = self
            .session(cx)
            .tests
            .update(cx, |tests, cx| tests.run_tests(cx).err());
        if let Some(error) = error {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::TEST_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("run"), window, cx);
        });
        cx.notify();
    }

    /// 构建/重新构建/清理当前目标：结果写入平台构建服务与 Build 面板。
    pub(crate) fn on_build_project(
        &mut self,
        _: &BuildProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_build_action(BuildAction::Build, window, cx);
    }

    pub(crate) fn on_rebuild_project(
        &mut self,
        _: &RebuildProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_build_action(BuildAction::Rebuild, window, cx);
    }

    pub(crate) fn on_clean_project(
        &mut self,
        _: &CleanProjectAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_build_action(BuildAction::Clean, window, cx);
    }

    pub(crate) fn run_build_action(
        &mut self,
        action: BuildAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project(cx);
        let session = self.session(cx);
        let result = match project {
            Some(project) => session
                .build
                .update(cx, |runtime, cx| runtime.run_action(&project, action, cx)),
            None => Err("当前没有打开的工程".to_string()),
        };
        if let Some(error) = result.err() {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::BUILD_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("build"), window, cx);
        });
        cx.notify();
    }

    /// 调试活动运行配置：无配置/启动失败提示，并把 Debug 面板显示出来。
    pub(crate) fn on_debug_active(
        &mut self,
        _: &DebugActiveAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session(cx);
        let config = session.run.read(cx).active_configuration().cloned();
        let error = match config {
            Some(config) => session
                .debug
                .update(cx, |debug, cx| debug.start_debug(&config, cx).err()),
            None => Some("当前工程没有可用于调试的运行配置".to_string()),
        };
        if let Some(error) = error {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::DEBUG_GROUP,
                error,
            );
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("debug"), window, cx);
        });
        cx.notify();
    }

    /// 打开设置对话框（命令面板/菜单 `ShowSettings`、`Ctrl+Alt+S` 直接进入）。
    pub(crate) fn on_show_settings(
        &mut self,
        _: &ShowSettingsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        crate::settings::open(window, cx);
    }

    /// 点标题栏齿轮：先弹出 IDEA 式设置入口菜单（`设置…` 再打开设置窗口）。
    pub(crate) fn on_toggle_settings_entry_menu(
        &mut self,
        _: &ToggleSettingsEntryMenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_entry_menu
            .update(cx, |menu, cx| menu.toggle(window, cx));
    }

    /// Ctrl+F8：在活动编辑器光标行切换断点并持久化，同时显示 Debug 面板。
    pub(crate) fn on_toggle_breakpoint(
        &mut self,
        _: &ToggleLineBreakpointAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session(cx);
        let location = session.editor.read(cx).active_cursor_location(cx);
        if let Some((path, line)) = location {
            session
                .debug
                .update(cx, |debug, cx| debug.toggle_breakpoint(&path, line, cx));
        }
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("debug"), window, cx);
        });
        cx.notify();
    }

    pub(crate) fn on_debug_continue(
        &mut self,
        _: &DebugContinueAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session(cx)
            .debug
            .update(cx, |debug, cx| debug.resume(cx));
    }

    pub(crate) fn on_debug_step_over(
        &mut self,
        _: &DebugStepOverAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session(cx)
            .debug
            .update(cx, |debug, cx| debug.step_over(cx));
    }

    pub(crate) fn on_debug_step_in(
        &mut self,
        _: &DebugStepInAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session(cx)
            .debug
            .update(cx, |debug, cx| debug.step_in(cx));
    }

    pub(crate) fn on_debug_step_out(
        &mut self,
        _: &DebugStepOutAction,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session(cx)
            .debug
            .update(cx, |debug, cx| debug.step_out(cx));
    }

    /// 在提交面板选中文件后显示差异面板。
    pub(crate) fn on_show_diff(
        &mut self,
        _: &ShowDiffAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dock_area.update(cx, |area, cx| {
            locator::reveal(area, crate::plugin::PanelName("diff"), window, cx);
        });
        cx.notify();
    }

    /// `File > 本地历史记录(U)`：打开本地历史窗口，优先显示当前活动文件的历史，
    /// 没有活动文件时显示工程最近更改。
    pub(crate) fn on_show_local_history(
        &mut self,
        _: &ShowLocalHistoryAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scope = self
            .session(cx)
            .editor
            .read(cx)
            .active_tab()
            .map(|tab| crate::local_history::LocalHistoryScope::File(tab.path().to_path_buf()))
            .unwrap_or(crate::local_history::LocalHistoryScope::Project);
        crate::local_history::open(scope, window, cx);
    }
}
