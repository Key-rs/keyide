//! 运行（Run）面板（P5）：显示当前运行配置状态与真实进程控制台输出。
//!
//! 只读 `RunRuntime`，沿用现有 Tree 行高/内缩与前景/路径灰令牌，不新增设计令牌。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window, div,
};

use crate::plugin::PanelFacts;
use crate::run::{RunRuntime, RunStatus};
use crate::theme;

pub struct RunPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<RunRuntime>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    _observe: Option<Subscription>,
}

impl RunPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::run(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let observe = runtime
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime,
            handle,
            _observe: observe,
        }
    }

    fn status_text(&self, cx: &App) -> (String, bool) {
        let Some(runtime) = &self.runtime else {
            return ("没有运行配置".to_string(), false);
        };
        match runtime.read(cx).status() {
            RunStatus::Idle => ("没有正在运行的配置".to_string(), false),
            RunStatus::Running { config_name, pid } if *pid == 0 => {
                (format!("正在运行 {config_name}"), true)
            }
            RunStatus::Running { config_name, pid } => {
                (format!("正在运行 {config_name}（PID {pid}）"), true)
            }
            RunStatus::Exited { config_name, code } => {
                let suffix = code
                    .map(|code| format!("退出码 {code}"))
                    .unwrap_or_else(|| "无退出码".to_string());
                (format!("{config_name} 已结束 · {suffix}"), false)
            }
            RunStatus::Stopped { config_name } => (format!("{config_name} 已停止"), false),
            RunStatus::Failed {
                config_name,
                message,
            } => (
                match config_name {
                    Some(name) => format!("{name} 运行失败：{message}"),
                    None => format!("运行失败：{message}"),
                },
                false,
            ),
        }
    }
}

impl EventEmitter<PanelEvent> for RunPanel {}

impl Focusable for RunPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for RunPanel {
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

impl Panel for RunPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for RunPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let (status, running) = self.status_text(cx);
        let lines: Vec<_> = self
            .runtime
            .as_ref()
            .map(|runtime| {
                runtime
                    .read(cx)
                    .console()
                    .lines()
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let total = lines.len();
        let start = total.saturating_sub(300);
        let stderr_color = cx.theme().warning;

        let mut children: Vec<gpui_kit::AnyElement> = Vec::new();
        children.push(
            div()
                .id(("run-status", 0usize))
                .test_support()
                .h(tree.row_height)
                .flex_none()
                .px(tree.insets.left)
                .flex()
                .items_center()
                .text_size(font_size)
                .text_color(if running {
                    tree.foreground
                } else {
                    tree.path_foreground
                })
                .child(status)
                .into_any_element(),
        );
        for (index, line) in lines.into_iter().enumerate().skip(start) {
            let color = match line.stream {
                keyide_platform::execution::OutputStream::Stdout => tree.foreground,
                keyide_platform::execution::OutputStream::Stderr => stderr_color,
                keyide_platform::execution::OutputStream::System => tree.path_foreground,
            };
            children.push(
                div()
                    .id(("run-line", index))
                    .test_support()
                    .h(tree.row_height)
                    .flex_none()
                    .px(tree.insets.left)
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
            .pt(tree.insets.top)
            .children(children)
    }
}
