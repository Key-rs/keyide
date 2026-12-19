//! 终端（Terminal）面板（P6.4）：行模式命令会话的真实 stdout/stderr 回显与命令输入。
//!
//! 只读 `TerminalRuntime`，沿用现有 Tree 行高/内缩与运行面板分色；不引入 VT/PTY。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};

use crate::plugin::PanelFacts;
use crate::terminal_runtime::{TerminalRuntime, TerminalStatus};
use crate::theme;

pub struct TerminalPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<TerminalRuntime>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    input: Entity<InputState>,
    _observe_runtime: Option<Subscription>,
    _observe_input: Subscription,
}

impl TerminalPanel {
    pub(crate) fn new(facts: PanelFacts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::terminal(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let observe_runtime = runtime
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("输入命令，回车执行"));
        let observe_input =
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit(window, cx);
                }
            });
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime,
            handle,
            input,
            _observe_runtime: observe_runtime,
            _observe_input: observe_input,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(runtime) = self.runtime.clone() else {
            return;
        };
        let text = self.input.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let result = runtime.update(cx, |runtime, cx| runtime.submit(&text, cx));
        if result.is_ok() {
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn status_text(&self, cx: &App) -> (String, bool) {
        let Some(runtime) = &self.runtime else {
            return ("终端运行时未装配".to_string(), false);
        };
        status_text(runtime.read(cx))
    }
}

fn status_text(runtime: &TerminalRuntime) -> (String, bool) {
    match runtime.status() {
        TerminalStatus::Idle => {
            let cwd = runtime
                .cwd()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "未打开工程".to_string());
            (format!("终端就绪 · {cwd}"), false)
        }
        TerminalStatus::Running { command, pid } => {
            (format!("正在运行 {command}（PID {pid}）"), true)
        }
        TerminalStatus::Exited { command, code } => {
            let suffix = code
                .map(|code| format!("退出码 {code}"))
                .unwrap_or_else(|| "无退出码".to_string());
            (format!("{command} 已结束 · {suffix}"), false)
        }
        TerminalStatus::Stopped { command } => (format!("{command} 已停止"), false),
        TerminalStatus::Failed { message } => (format!("终端命令失败：{message}"), false),
    }
}

impl EventEmitter<PanelEvent> for TerminalPanel {}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for TerminalPanel {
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

impl Panel for TerminalPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let line_color = theme::editor(cx).chip_border_inactive;
        let stderr_color = cx.theme().warning;
        let (status, running) = self.status_text(cx);
        let (cwd, lines) = match &self.runtime {
            Some(runtime) => {
                let runtime = runtime.read(cx);
                let cwd = runtime
                    .cwd()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "(未打开工程)".to_string());
                let lines: Vec<_> = runtime.console().lines().iter().cloned().collect();
                (cwd, lines)
            }
            None => ("(未打开工程)".to_string(), Vec::new()),
        };

        let mut status_row = div()
            .id("terminal-status")
            .aria_label(status.clone())
            .test_support()
            .h(px(31.))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(line_color)
            .text_size(font_size)
            .text_color(tree.foreground)
            .child(status);
        if running {
            let runtime = self.runtime.clone();
            status_row = status_row.child(
                div()
                    .id("terminal-stop")
                    .aria_label("停止终端命令")
                    .test_support()
                    .px_2()
                    .h(px(18.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(tree.path_foreground)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(tree.selected_background))
                    .text_size(px(11.))
                    .text_color(tree.foreground)
                    .child("停止")
                    .on_click(cx.listener(move |_, _: &ClickEvent, _window, cx| {
                        if let Some(runtime) = &runtime {
                            runtime.update(cx, |runtime, cx| runtime.stop(cx));
                        }
                    })),
            );
        }

        let total = lines.len();
        let start = total.saturating_sub(200);
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
        for (index, line) in lines.into_iter().enumerate().skip(start) {
            let color = match line.stream {
                keyide_platform::execution::OutputStream::Stdout => tree.foreground,
                keyide_platform::execution::OutputStream::Stderr => stderr_color,
                keyide_platform::execution::OutputStream::System => tree.path_foreground,
            };
            rows.push(
                div()
                    .id(("terminal-line", index))
                    .aria_label(line.text.clone())
                    .test_support()
                    .h(px(20.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .text_size(font_size)
                    .text_color(color)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(line.text)
                    .into_any_element(),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family("JetBrains Mono")
            .child(status_row)
            .child(
                div()
                    .id("terminal-output")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .pt(px(8.))
                    .children(rows),
            )
            .child(
                div()
                    .id("terminal-input-row")
                    .test_support()
                    .h(px(28.))
                    .flex_none()
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .text_size(font_size)
                    .cursor_text()
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.input.update(cx, |input, cx| input.focus(window, cx));
                    }))
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(tree.foreground)
                            .child(format!("{cwd}> ")),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.input)
                                .aria_label("终端命令输入")
                                .cleanable(false)
                                .focus_bordered(false)
                                .font_family("JetBrains Mono")
                                .w_full()
                                .rounded(px(0.))
                                .bg(Hsla::transparent_black())
                                .border_color(Hsla::transparent_black())
                                .text_color(tree.foreground),
                        ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests;
