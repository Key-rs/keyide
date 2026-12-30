//! 控制台通用面板（UIF-7 阶段 3p）：Run/Build 等控制台面板共用同一渲染实现，
//! 数据由宿主通过 `ConsolePanelService` 注入（状态文本 + 输出行）。

use std::sync::Arc;

use gpui_kit::component::button::Button;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, div,
};
use keyide_platform::execution::ConsoleLine;

use crate::design::current_ide_theme;
use crate::panels::{PanelDataSignal, PanelFacts, is_panel_visible, named_panel_service};

/// 控制台面板快照（宿主投影）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsolePanelSnapshot {
    pub status: String,
    pub running: bool,
    pub can_cancel: bool,
    pub lines: Vec<ConsoleLine>,
}

/// 控制台快照回调（宿主注入）。
pub type ConsoleSnapshotFn = Arc<dyn Fn(&App) -> ConsolePanelSnapshot>;

type CancelConsoleFn = Arc<dyn Fn(&mut App)>;

/// 控制台面板宿主服务。
#[derive(Clone)]
pub struct ConsolePanelService {
    snapshot: ConsoleSnapshotFn,
    cancel: Option<CancelConsoleFn>,
    signal: Entity<PanelDataSignal>,
}

impl ConsolePanelService {
    pub fn new(
        snapshot: impl Fn(&App) -> ConsolePanelSnapshot + 'static,
        signal: Entity<PanelDataSignal>,
    ) -> Self {
        Self {
            snapshot: Arc::new(snapshot),
            cancel: None,
            signal,
        }
    }

    pub fn with_cancel(mut self, cancel: impl Fn(&mut App) + 'static) -> Self {
        self.cancel = Some(Arc::new(cancel));
        self
    }

    pub fn snapshot(&self, cx: &App) -> ConsolePanelSnapshot {
        (self.snapshot)(cx)
    }

    pub fn signal(&self) -> Entity<PanelDataSignal> {
        self.signal.clone()
    }
}

/// 通用控制台面板（Run/Build 等）。
pub struct ConsolePanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    service: Option<ConsolePanelService>,
    _observe: Option<Subscription>,
}

impl ConsolePanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let service = named_panel_service::<ConsolePanelService>(cx, facts.name.0);
        let observe = service.as_ref().map(|service| {
            let signal = service.signal();
            cx.observe(&signal, |_, _, cx| cx.notify())
        });
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            service,
            _observe: observe,
        }
    }

    fn status_snapshot(&self, cx: &App) -> ConsolePanelSnapshot {
        self.service
            .as_ref()
            .map(|service| service.snapshot(cx))
            .unwrap_or_default()
    }
}

impl EventEmitter<PanelEvent> for ConsolePanel {}

impl Focusable for ConsolePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for ConsolePanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        is_panel_visible(cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for ConsolePanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for ConsolePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full();
        };
        let tree = theme.active.tree.clone();
        let font_size = theme.active.header.font_size;
        let snapshot = self.status_snapshot(cx);
        let total = snapshot.lines.len();
        let start = total.saturating_sub(300);
        let stderr_color = cx.theme().warning;
        let (status_id, line_id) = match self.facts.name.0 {
            "build" => ("build-status", "build-line"),
            "run" => ("run-status", "run-line"),
            _ => ("console-status", "console-line"),
        };

        let status = SharedString::from(snapshot.status);
        let mut header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px(tree.insets.left)
            .child(
                div()
                    .id((status_id, 0usize))
                    .aria_label(status.clone())
                    .test_support()
                    .h(tree.row_height)
                    .flex()
                    .items_center()
                    .text_size(font_size)
                    .text_color(if snapshot.running {
                        tree.foreground
                    } else {
                        tree.path_foreground
                    })
                    .child(status),
            );
        if snapshot.can_cancel
            && let Some(cancel) = self
                .service
                .as_ref()
                .and_then(|service| service.cancel.clone())
        {
            header = header.child(
                Button::new(if self.facts.name.0 == "build" {
                    "build-cancel"
                } else {
                    "run-cancel"
                })
                .small()
                .label("取消")
                .on_click(move |_, _, cx| cancel(cx)),
            );
        }
        let lines = snapshot
            .lines
            .into_iter()
            .enumerate()
            .skip(start)
            .map(|(index, line)| {
                let color = match line.stream {
                    keyide_platform::execution::OutputStream::Stdout => tree.foreground,
                    keyide_platform::execution::OutputStream::Stderr => stderr_color,
                    keyide_platform::execution::OutputStream::System => tree.path_foreground,
                };
                div()
                    .id((line_id, index))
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
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .child(header)
            .child(
                div()
                    .id("console-output")
                    .flex_1()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(lines),
            )
    }
}
