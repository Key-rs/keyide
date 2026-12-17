//! 调试（Debug）面板（P5）：显示调试状态、断点、线程栈帧、作用域/变量与适配器输出。

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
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
}

pub struct DebugPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<DebugRuntime>>,
    _observe: Option<Subscription>,
}

impl DebugPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::debug(cx);
        let observe = runtime
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime,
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
            });
        }
        for (index, scope) in runtime.scopes().iter().enumerate() {
            rows.push(DebugRow {
                id_kind: "debug-scope",
                index,
                label: scope.name.clone(),
                detail: None,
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
            });
        }
        let lines: Vec<_> = runtime.output().lines().iter().cloned().collect();
        for (index, line) in lines.into_iter().enumerate() {
            rows.push(DebugRow {
                id_kind: "debug-output",
                index,
                label: line.text,
                detail: None,
            });
        }
        rows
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
            let is_muted = row.id_kind == "debug-output" || row.id_kind == "debug-breakpoint";
            children.push(
                div()
                    .id((row.id_kind, row.index))
                    .test_support()
                    .h(tree.row_height)
                    .px(tree.insets.left)
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Icon::default()
                            .data(DEBUG_BULLET)
                            .with_size(px(8.))
                            .text_color(if is_muted {
                                tree.path_foreground
                            } else {
                                tree.foreground
                            }),
                    )
                    .child(text)
                    .into_any_element(),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(children)
    }
}
