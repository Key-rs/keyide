//! 调试（Debug）面板（UIF-7 阶段 3s）：显示调试状态、断点、线程栈帧、作用域/变量与适配器输出。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};

use crate::design::current_ide_theme;
use crate::panels::{PanelDataSignal, PanelFacts, is_panel_visible, named_panel_service};

const DEBUG_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;

/// 调试面板单行（宿主投影）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugRowView {
    pub id_kind: &'static str,
    pub index: usize,
    pub label: String,
    pub detail: Option<String>,
    pub breakpoint: Option<(PathBuf, u32)>,
}

/// 调试面板快照（宿主投影）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugPanelSnapshot {
    pub status: String,
    pub active: bool,
    pub failed: bool,
    pub rows: Vec<DebugRowView>,
}

/// 调试快照回调（宿主注入）。
pub type DebugSnapshotFn = Arc<dyn Fn(&App) -> DebugPanelSnapshot>;
/// 点击断点跳转回调（宿主注入）。
pub type DebugJumpFn = Arc<dyn Fn(&mut Window, &mut App, &Path, u32)>;
/// 移除断点回调（宿主注入）。
pub type DebugRemoveBreakpointFn = Arc<dyn Fn(&mut Window, &mut App, &Path, u32)>;

/// 调试面板宿主服务。
#[derive(Clone)]
pub struct DebugPanelService {
    snapshot: DebugSnapshotFn,
    jump_to_breakpoint: DebugJumpFn,
    remove_breakpoint: DebugRemoveBreakpointFn,
    signal: Entity<PanelDataSignal>,
}

impl DebugPanelService {
    pub fn new(
        snapshot: impl Fn(&App) -> DebugPanelSnapshot + 'static,
        jump_to_breakpoint: impl Fn(&mut Window, &mut App, &Path, u32) + 'static,
        remove_breakpoint: impl Fn(&mut Window, &mut App, &Path, u32) + 'static,
        signal: Entity<PanelDataSignal>,
    ) -> Self {
        Self {
            snapshot: Arc::new(snapshot),
            jump_to_breakpoint: Arc::new(jump_to_breakpoint),
            remove_breakpoint: Arc::new(remove_breakpoint),
            signal,
        }
    }

    pub fn snapshot(&self, cx: &App) -> DebugPanelSnapshot {
        (self.snapshot)(cx)
    }

    pub fn jump_to_breakpoint(&self, window: &mut Window, cx: &mut App, path: &Path, line: u32) {
        (self.jump_to_breakpoint)(window, cx, path, line);
    }

    pub fn remove_breakpoint(&self, window: &mut Window, cx: &mut App, path: &Path, line: u32) {
        (self.remove_breakpoint)(window, cx, path, line);
    }

    pub fn signal(&self) -> Entity<PanelDataSignal> {
        self.signal.clone()
    }
}

pub struct DebugPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    service: Option<DebugPanelService>,
    _observe: Option<Subscription>,
}

impl DebugPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let service = named_panel_service::<DebugPanelService>(cx, facts.name.0);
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

    fn snapshot(&self, cx: &App) -> DebugPanelSnapshot {
        self.service
            .as_ref()
            .map(|service| service.snapshot(cx))
            .unwrap_or_else(|| DebugPanelSnapshot {
                status: "没有调试会话".to_string(),
                active: false,
                failed: false,
                rows: Vec::new(),
            })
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
        is_panel_visible(cx, self.facts.name)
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
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full();
        };
        let tree = theme.active.tree.clone();
        let font_size = theme.active.header.font_size;
        let snapshot = self.snapshot(cx);
        let status_color = if snapshot.failed {
            cx.theme().warning
        } else if snapshot.active {
            tree.foreground
        } else {
            tree.path_foreground
        };
        let rows = snapshot.rows;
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
                .child(snapshot.status)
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
                let remove_path = path;
                let service_for_jump = self.service.clone();
                let service_for_remove = self.service.clone();
                row_element = row_element
                    .cursor_pointer()
                    .hover(|style| style.bg(tree.selected_background))
                    .on_click(cx.listener(move |_this, _: &ClickEvent, window, cx| {
                        if let Some(service) = &service_for_jump {
                            service.jump_to_breakpoint(window, cx, &jump_path, line);
                        }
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
                            .on_click(move |_: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                if let Some(service) = &service_for_remove {
                                    service.remove_breakpoint(window, cx, &remove_path, line);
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
