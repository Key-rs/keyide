//! 调试（Debug）面板（P5）：显示调试状态、断点、线程栈帧、作用域/变量与适配器输出。

use std::path::{Path, PathBuf};

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};

use crate::debug::{DebugRuntime, DebugStatus};
use crate::plugin::PanelFacts;
use crate::theme;

const DEBUG_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;

struct DebugRow {
    id_kind: &'static str,
    index: usize,
    label: String,
    detail: Option<String>,
    breakpoint: Option<(PathBuf, u32)>,
}

pub struct DebugPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<DebugRuntime>>,
    editor: Option<Entity<crate::editor_session::EditorSession>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    _observe: Option<Subscription>,
}

impl DebugPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::debug(cx);
        let editor = crate::workspace_session::editor(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let observe = runtime
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime,
            editor,
            handle,
            _observe: observe,
        }
    }

    fn status_text(&self, cx: &App) -> (String, bool, bool) {
        let Some(runtime) = &self.runtime else {
            return ("没有调试会话".to_string(), false, false);
        };
        match runtime.read(cx).status() {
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
        }
    }

    fn rows(&self, cx: &App) -> Vec<DebugRow> {
        let Some(runtime) = &self.runtime else {
            return Vec::new();
        };
        let runtime = runtime.read(cx);
        let mut rows = Vec::new();
        let mut breakpoint_index = 0usize;
        for (path, lines) in runtime.breakpoints().grouped() {
            for line in lines {
                rows.push(DebugRow {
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
            rows.push(DebugRow {
                id_kind: "debug-frame",
                index,
                label: format!("帧 {}", frame.name),
                detail: Some(location),
                breakpoint: None,
            });
        }
        for (index, scope) in runtime.scopes().iter().enumerate() {
            rows.push(DebugRow {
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
            rows.push(DebugRow {
                id_kind: "debug-variable",
                index,
                label: variable.name.clone(),
                detail: Some(value),
                breakpoint: None,
            });
        }
        let lines: Vec<_> = runtime.output().lines().iter().cloned().collect();
        for (index, line) in lines.into_iter().enumerate() {
            rows.push(DebugRow {
                id_kind: "debug-output",
                index,
                label: line.text,
                detail: None,
                breakpoint: None,
            });
        }
        rows
    }

    fn jump_to_breakpoint(
        &mut self,
        path: &Path,
        line: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(vfs) = self
            .handle
            .as_ref()
            .map(|handle| handle.project().vfs().clone())
        else {
            return;
        };
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let row = line.saturating_sub(1);
        let range = keyide_platform::language::TextRange::new(
            keyide_platform::language::LineColumn::new(row, 0),
            keyide_platform::language::LineColumn::new(row, 0),
        );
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
    }
}

impl EventEmitter<PanelEvent> for DebugPanel {}

impl Focusable for DebugPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for DebugPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        crate::dock::tool_windows::is_visible_in(self.handle.as_ref(), cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for DebugPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for DebugPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let (status, active, failed) = self.status_text(cx);
        let status_color = if failed {
            cx.theme().warning
        } else if active {
            tree.foreground
        } else {
            tree.path_foreground
        };
        let rows = self.rows(cx);
        let mut children: Vec<gpui_kit::AnyElement> = vec![
            div()
                .id(("debug-status", 0usize))
                .test_support()
                .h(tree.row_height)
                .flex_none()
                .px(tree.insets.left)
                .flex()
                .items_center()
                .text_size(font_size)
                .text_color(status_color)
                .child(status)
                .into_any_element(),
        ];
        let total = rows.len();
        for row in rows.into_iter().skip(total.saturating_sub(400)) {
            let is_breakpoint = row.breakpoint.is_some();
            let is_muted = row.id_kind == "debug-output";
            let bullet_color = if is_breakpoint {
                cx.theme().danger
            } else if is_muted {
                tree.path_foreground
            } else {
                tree.foreground
            };
            let mut text = div()
                .flex()
                .items_center()
                .gap_1()
                .text_size(font_size)
                .text_color(tree.foreground)
                .child(row.label);
            if let Some(detail) = row.detail {
                text = text.child(
                    div()
                        .text_size(font_size)
                        .text_color(tree.path_foreground)
                        .child(detail),
                );
            }
            let left = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    Icon::default()
                        .data(DEBUG_BULLET)
                        .with_size(px(8.))
                        .text_color(bullet_color),
                )
                .child(text);
            let mut row_element = div()
                .id((row.id_kind, row.index))
                .test_support()
                .h(tree.row_height)
                .flex_none()
                .px(tree.insets.left)
                .flex()
                .items_center()
                .gap_1()
                .child(left);
            if let Some((path, line)) = row.breakpoint {
                let jump_path = path.clone();
                let remove_path = path.clone();
                let remove_runtime = self.runtime.clone();
                row_element = row_element
                    .cursor_pointer()
                    .hover(|style| style.bg(tree.selected_background))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.jump_to_breakpoint(&jump_path, line, window, cx);
                    }))
                    .child(
                        div()
                            .id(("debug-breakpoint-remove", row.index))
                            .test_support()
                            .aria_label("移除断点")
                            .w(px(18.))
                            .h(px(18.))
                            .flex_none()
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(tree.selected_background))
                            .on_click(move |_: &ClickEvent, _window, cx| {
                                cx.stop_propagation();
                                if let Some(debug) = &remove_runtime {
                                    debug.update(cx, |debug, cx| {
                                        debug.remove_breakpoint(&remove_path, line, cx);
                                    });
                                }
                            })
                            .child(
                                Icon::new(IconName::Close)
                                    .size(px(12.))
                                    .text_color(tree.path_foreground),
                            ),
                    );
            }
            children.push(row_element.into_any_element());
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(children)
    }
}

#[cfg(test)]
mod tests;
