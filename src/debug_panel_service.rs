//! 调试面板数据投影服务（UIF-7 阶段 3s）：把根包 DebugRuntime/EditorSession 投影为
//! `keyide_ui::panels::debug::DebugPanelService` 快照与跳转/移除断点回调。

use gpui_kit::{App, AppContext as _, Entity};
use keyide_platform::language::{LineColumn, TextRange};
use keyide_ui::panels::debug::{DebugPanelService, DebugPanelSnapshot, DebugRowView};
use keyide_ui::panels::{PanelDataSignal, register_named_panel_service};

use crate::debug::{DebugRuntime, DebugStatus};

pub(crate) fn install(cx: &mut App, debug: Entity<DebugRuntime>) {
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
            |window, cx, path, line| {
                let Some(editor) = crate::workspace_session::editor(cx) else {
                    return;
                };
                let Some(vfs) = crate::workspace_runtime::active_handle(cx)
                    .map(|handle| handle.project().vfs().clone())
                    .or_else(|| {
                        crate::workspace_runtime::active_project(cx)
                            .map(|project| project.vfs().clone())
                    })
                else {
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
            move |cx, path, line| {
                let path = path.to_path_buf();
                debug_for_remove.update(cx, |debug, cx| {
                    debug.remove_breakpoint(&path, line, cx);
                });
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
