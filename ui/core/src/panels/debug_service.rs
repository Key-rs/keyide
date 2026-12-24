//! 调试面板数据投影服务（UIF-7 阶段 3s）：把根包 DebugRuntime/EditorSession 投影为
//! `keyide_ui::panels::debug::DebugPanelService` 快照与跳转/移除断点回调。

use crate::editor::session::EditorSession;
use crate::panels::debug::{DebugPanelService, DebugPanelSnapshot, DebugRowView};
use crate::panels::{PanelDataSignal, register_named_panel_service};
use gpui_kit::base::input::{LineDecoration, LineDecorationCollection, LineDecorationProvider};
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::{App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, Window};
use keyide_platform::language::{LineColumn, TextRange};
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use crate::runtime::debug::{DebugPresentation, DebugRuntime, DebugStatus};
use crate::runtime::workspace::WorkspaceRuntime;
use crate::tool_windows::dock::locator;
use crate::workbench::ide_frame::Workspace;

const DEBUG: crate::panels::PanelName = crate::panels::PanelName("debug");

/// The debug session belongs to the frame, not whichever window is active
/// when the adapter sends its next event.
pub(crate) fn bind_window(
    cx: &mut Context<Workspace>,
    window: &Window,
    debug: &Entity<DebugRuntime>,
) {
    let mut execution_line: Option<LineDecorationCollection> = None;
    cx.subscribe_in(
        debug,
        window,
        move |frame, debug, event: &DebugPresentation, window, cx| {
            if matches!(
                event,
                DebugPresentation::ClearExecutionPoint | DebugPresentation::ProcessTerminated
            ) && let Some(decoration) = execution_line.take()
            {
                decoration.dispose(cx);
            }
            if matches!(event, DebugPresentation::ClearExecutionPoint) {
                return;
            }
            let settings = debug.read(cx).preferences();
            match event {
                DebugPresentation::Breakpoint if settings.show_on_breakpoint => {
                    let area = &frame.dock_area;
                    let id = frame.host_window_id();
                    if !locator::is_shown_for(area.read(cx), DEBUG, id, cx) {
                        crate::runtime::workspace::with_window_context(
                            cx,
                            window.window_handle(),
                            |cx| {
                                let previous_focus = window.focused(cx);
                                let previous_panel =
                                    locator::focused_tool_window(area.read(cx), window, cx);
                                area.update(cx, |area, cx| {
                                    locator::reveal(area, DEBUG, window, cx);
                                    restore_focus(previous_focus, window, cx);
                                    locator::refocus_if_hidden(area, previous_panel, window, cx);
                                });
                            },
                        );
                        crate::actions::state::bump(cx);
                    }
                    if settings.focus_on_breakpoint
                        && locator::is_shown_for(area.read(cx), DEBUG, id, cx)
                    {
                        window.activate_window();
                    }
                }
                DebugPresentation::ProcessTerminated if settings.hide_on_termination => {
                    let area = &frame.dock_area;
                    let id = frame.host_window_id();
                    if locator::is_shown_for(area.read(cx), DEBUG, id, cx) {
                        crate::runtime::workspace::with_window_context(
                            cx,
                            window.window_handle(),
                            |cx| area.update(cx, |area, cx| locator::hide(area, DEBUG, window, cx)),
                        );
                        crate::actions::state::bump(cx);
                    }
                }
                DebugPresentation::ExecutionPoint { path, line, column } => {
                    let Some(runtime) = workspace(window, cx) else {
                        return;
                    };
                    let runtime = runtime.read(cx);
                    let project = runtime.project();
                    let editor = runtime.session.editor();
                    let resolved;
                    let path = if path.is_relative() {
                        let Some(root) = project.root() else { return };
                        resolved = root.join(path);
                        resolved.as_path()
                    } else {
                        path.as_path()
                    };
                    let row = line.saturating_sub(1);
                    let point = LineColumn::new(row, column.saturating_sub(1));
                    let focus = window.focused(cx);
                    let editor_focused = editor.read(cx).active_tab().is_some_and(|tab| {
                        tab.editor()
                            .read(cx)
                            .focus_handle(cx)
                            .contains_focused(window, cx)
                    });
                    let state = editor.update(cx, |session, cx| {
                        session
                            .jump_to_location(
                                path,
                                Some(TextRange::new(point, point)),
                                &project.vfs(),
                                window,
                                cx,
                            )
                            .ok()?;
                        Some(session.active_tab()?.editor().clone())
                    });
                    if !editor_focused {
                        restore_focus(focus, window, cx);
                    }
                    if let Some(state) = state {
                        let decoration = state.update(cx, |editor, cx| {
                            editor.create_line_decorations_collection(
                                Rc::new(ExecutionLine(row as usize)),
                                cx,
                            )
                        });
                        if let Some(previous) = execution_line.replace(decoration.clone()) {
                            previous.dispose(cx);
                        }
                        if settings.center_execution_point {
                            let state = state.downgrade();
                            // Frame callbacks run before paint. Give the newly opened
                            // editor and the changed dock one layout before measuring.
                            window.on_next_frame(move |window, _| {
                                window.on_next_frame(move |_, cx| {
                                    if decoration.has_provider(cx) {
                                        let _ = state.update(cx, |editor, cx| {
                                            if let Some(height) = editor.line_height() {
                                                let height = f64::from(f32::from(height));
                                                let viewport = f64::from(f32::from(
                                                    editor.input_bounds().size.height,
                                                ));
                                                let row = editor
                                                    .display_map()
                                                    .buffer_line_to_display_row(row as usize);
                                                editor.set_scroll_y_f64(
                                                    viewport / 2. - (row as f64 + 0.5) * height,
                                                    cx,
                                                );
                                            }
                                        });
                                    }
                                });
                            });
                        }
                    }
                }
                _ => {}
            }
        },
    )
    .detach();
}

pub(super) fn workspace(window: &Window, cx: &App) -> Option<Entity<WorkspaceRuntime>> {
    crate::runtime::window::runtime_for_window(cx, window)
}

fn restore_focus(focus: Option<FocusHandle>, window: &mut Window, cx: &mut App) {
    match focus {
        Some(focus) => window.focus(&focus, cx),
        None => window.blur(cx),
    }
}

struct ExecutionLine(usize);

impl LineDecorationProvider for ExecutionLine {
    fn line_decorations(&self, rows: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        if rows.contains(&self.0) {
            let mut color = cx.theme().primary;
            color.a *= 0.22;
            vec![LineDecoration::new(self.0).with_background(color)]
        } else {
            Vec::new()
        }
    }
}

/// Shared editor/gutter breakpoint toggle; only removals may need confirmation.
pub(crate) fn toggle_breakpoint(
    debug: &Entity<DebugRuntime>,
    path: &Path,
    line: u32,
    window: &mut Window,
    cx: &mut App,
) {
    if debug.read(cx).breakpoints().is_set(path, line) {
        remove_breakpoint(debug, path, line, window, cx);
    } else {
        debug.update(cx, |debug, cx| debug.toggle_breakpoint(path, line, cx));
    }
}

pub(super) fn remove_breakpoint(
    debug: &Entity<DebugRuntime>,
    path: &Path,
    line: u32,
    window: &mut Window,
    cx: &mut App,
) {
    if !debug.read(cx).confirm_removal(path, line) {
        debug.update(cx, |debug, cx| debug.remove_breakpoint(path, line, cx));
        return;
    }

    let debug = debug.downgrade();
    let path = path.to_path_buf();
    let description = format!("移除 {}:{} 处的断点？", path.display(), line);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let debug = debug.clone();
        let path = path.clone();
        alert
            .title("移除断点")
            .description(description.clone())
            .confirm()
            .ok_text("移除")
            .ok_variant(ButtonVariant::Danger)
            .cancel_text("取消")
            .on_ok(move |_, _, cx| {
                let _ = debug.update(cx, |debug, cx| debug.remove_breakpoint(&path, line, cx));
                true
            })
    });
}

pub fn install(cx: &mut App, debug: Entity<DebugRuntime>, editor: Entity<EditorSession>) {
    let signal = cx.new(|cx| {
        let mut signal = PanelDataSignal::new();
        let subscription = cx.observe(&debug, |signal: &mut PanelDataSignal, _, cx| {
            signal.notify(cx)
        });
        signal.hold(subscription);
        signal
    });
    let debug_for_snapshot = debug.clone();
    let debug_for_remove = debug;
    register_named_panel_service(
        cx,
        "debug",
        DebugPanelService::new(
            move |cx| snapshot(cx, &debug_for_snapshot),
            move |window, cx, path, line| {
                let Some(vfs) = editor.read(cx).vfs(cx) else {
                    return;
                };
                let row = line.saturating_sub(1);
                let range = TextRange::new(LineColumn::new(row, 0), LineColumn::new(row, 0));
                let result = editor.update(cx, |session, cx| {
                    session.jump_to_location(path, Some(range), &vfs, window, cx)
                });
                if let Err(error) = result {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::DEBUG_GROUP,
                        format!("无法跳转到断点：{error}"),
                    );
                }
            },
            move |window, cx, path, line| {
                remove_breakpoint(&debug_for_remove, path, line, window, cx)
            },
            signal,
        ),
    );
}

fn snapshot(cx: &App, debug: &Entity<DebugRuntime>) -> DebugPanelSnapshot {
    let runtime = debug.read(cx);
    let (status, active, failed) = match runtime.status() {
        DebugStatus::Idle => ("没有调试会话".to_string(), false, false),
        DebugStatus::Starting { config_name } => {
            (format!("正在启动调试 {config_name}…"), true, false)
        }
        DebugStatus::Running { config_name } => {
            (format!("正在调试 {config_name}（运行中）"), true, false)
        }
        DebugStatus::Stopped {
            config_name,
            reason,
            thread_id,
        } => {
            let thread = thread_id
                .map(|id| format!(" · 线程 {id}"))
                .unwrap_or_default();
            (
                format!("{config_name} 已暂停 · {reason}{thread}"),
                true,
                false,
            )
        }
        DebugStatus::Terminated { config_name } => {
            (format!("调试结束：{config_name}"), false, false)
        }
        DebugStatus::Failed { message } => (format!("调试失败：{message}"), false, true),
    };
    let mut rows = Vec::new();
    let mut breakpoint_index = 0usize;
    for (path, lines) in runtime.breakpoints().grouped() {
        for line in lines {
            rows.push(DebugRowView {
                id_kind: "debug-breakpoint",
                index: breakpoint_index,
                label: format!("断点 {}:{}", path.display(), line),
                detail: None,
                breakpoint: Some((path.clone(), line)),
            });
            breakpoint_index += 1;
        }
    }
    for (index, frame) in runtime.frames().iter().enumerate() {
        let location = frame
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| format!("{}:{}", name.to_string_lossy(), frame.line))
            .unwrap_or_else(|| format!(":{}", frame.line));
        rows.push(DebugRowView {
            id_kind: "debug-frame",
            index,
            label: format!("帧 {}", frame.name),
            detail: Some(location),
            breakpoint: None,
        });
    }
    for (index, scope) in runtime.scopes().iter().enumerate() {
        rows.push(DebugRowView {
            id_kind: "debug-scope",
            index,
            label: scope.name.clone(),
            detail: None,
            breakpoint: None,
        });
    }
    for (index, variable) in runtime.variables().iter().enumerate() {
        let value = match &variable.type_name {
            Some(type_name) => format!("{type_name} = {}", variable.value),
            None => format!("= {}", variable.value),
        };
        rows.push(DebugRowView {
            id_kind: "debug-variable",
            index,
            label: variable.name.clone(),
            detail: Some(value),
            breakpoint: None,
        });
    }
    let lines: Vec<_> = runtime.output().lines().iter().cloned().collect();
    for (index, line) in lines.into_iter().enumerate() {
        rows.push(DebugRowView {
            id_kind: "debug-output",
            index,
            label: line.text,
            detail: None,
            breakpoint: None,
        });
    }
    DebugPanelSnapshot {
        status,
        active,
        failed,
        rows,
    }
}
