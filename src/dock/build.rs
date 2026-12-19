//! 构建（Build）面板（INF-P1.2c）：显示构建动作状态与命令输出。
//!
//! 只读 `BuildRuntime`，沿用 Run 面板的 Tree 行高/内缩与输出流配色，不新增设计令牌。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window, div,
};

use crate::build_runtime::BuildRuntime;
use crate::plugin::PanelFacts;
use crate::theme;
use keyide_platform::external_system::{BuildAction, BuildStatus};

pub struct BuildPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<BuildRuntime>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    _observe: Option<Subscription>,
}

impl BuildPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::build(cx);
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
            return ("没有构建配置".to_string(), false);
        };
        let snapshot = runtime.read(cx).snapshot();
        let action = snapshot.action.map(BuildAction::label).unwrap_or("构建");
        let target = snapshot.target.as_deref().unwrap_or("全部目标");
        match snapshot.status {
            BuildStatus::Idle => ("没有正在进行的构建".to_string(), false),
            BuildStatus::Running => (format!("正在{action} {target}"), true),
            BuildStatus::Cancelling => (format!("正在取消{action} {target}"), true),
            BuildStatus::Succeeded => {
                let code = snapshot
                    .exit_code
                    .map(|code| format!("退出码 {code}"))
                    .unwrap_or_else(|| "完成".to_string());
                (format!("{action}完成 · {code}"), false)
            }
            BuildStatus::Failed => (
                snapshot
                    .error
                    .clone()
                    .unwrap_or_else(|| format!("{action}失败")),
                false,
            ),
            BuildStatus::Cancelled => (format!("{action}已取消"), false),
        }
    }
}

impl EventEmitter<PanelEvent> for BuildPanel {}

impl Focusable for BuildPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for BuildPanel {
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

impl Panel for BuildPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for BuildPanel {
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
                .id(("build-status", 0usize))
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
                    .id(("build-line", index))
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
