//! 问题（Problems）面板（UIF-7 阶段 3r）：展示编辑器会话合并后的 LSP/PSI 诊断（带来源），
//! 点击跳转到诊断位置。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_platform::language::TextRange;

use crate::design::{Tree, current_ide_theme};
use crate::panels::{PanelDataSignal, PanelFacts, is_panel_visible, named_panel_service};

/// 问题面板单行（宿主投影）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProblemRowView {
    pub path: PathBuf,
    pub label: String,
    pub source: String,
    pub range: TextRange,
}

/// 问题快照回调（宿主注入）。
pub type ProblemsSnapshotFn = Arc<dyn Fn(&App) -> Vec<ProblemRowView>>;
/// 点击跳转回调（宿主注入）。
pub type ProblemJumpFn = Arc<dyn Fn(&mut Window, &mut App, &Path, TextRange)>;

/// 问题面板宿主服务。
#[derive(Clone)]
pub struct ProblemsPanelService {
    snapshot: ProblemsSnapshotFn,
    jump: ProblemJumpFn,
    signal: Entity<PanelDataSignal>,
}

impl ProblemsPanelService {
    pub fn new(
        snapshot: impl Fn(&App) -> Vec<ProblemRowView> + 'static,
        jump: impl Fn(&mut Window, &mut App, &Path, TextRange) + 'static,
        signal: Entity<PanelDataSignal>,
    ) -> Self {
        Self {
            snapshot: Arc::new(snapshot),
            jump: Arc::new(jump),
            signal,
        }
    }

    pub fn snapshot(&self, cx: &App) -> Vec<ProblemRowView> {
        (self.snapshot)(cx)
    }

    pub fn jump(&self, window: &mut Window, cx: &mut App, path: &Path, range: TextRange) {
        (self.jump)(window, cx, path, range);
    }

    pub fn signal(&self) -> Entity<PanelDataSignal> {
        self.signal.clone()
    }
}

pub struct ProblemsPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    service: Option<ProblemsPanelService>,
    _observe: Option<Subscription>,
}

impl ProblemsPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let service = named_panel_service::<ProblemsPanelService>(cx, facts.name.0);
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

    fn diagnostic_rows(&self, cx: &App) -> Vec<ProblemRowView> {
        self.service
            .as_ref()
            .map(|service| service.snapshot(cx))
            .unwrap_or_default()
    }

    /// 诊断行显示文本（测试/诊断入口）。
    pub fn display_labels(&self, cx: &App) -> Vec<String> {
        self.diagnostic_rows(cx)
            .into_iter()
            .map(|row| row.label)
            .collect()
    }
}

impl EventEmitter<PanelEvent> for ProblemsPanel {}

impl Focusable for ProblemsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for ProblemsPanel {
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

impl Panel for ProblemsPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for ProblemsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full();
        };
        let tree = theme.active.tree.clone();
        let font_size = theme.active.header.font_size;
        let rows = self.diagnostic_rows(cx);
        if rows.is_empty() {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .pt(tree.insets.top)
                .child(
                    div()
                        .px(tree.insets.left)
                        .text_size(font_size)
                        .text_color(tree.path_foreground)
                        .child("当前没有诊断"),
                );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(rows.into_iter().enumerate().map(|(index, row)| {
                problems_row(index, row, &tree, font_size, self.service.clone())
            }))
    }
}

fn problems_row(
    index: usize,
    row: ProblemRowView,
    tree: &Tree,
    font_size: Pixels,
    service: Option<ProblemsPanelService>,
) -> impl IntoElement {
    let path: &Path = &row.path;
    let file_label = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    div()
        .id(("problems-row", index))
        .relative()
        .h(tree.row_height)
        .flex_none()
        .w_full()
        .test_support()
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let Some(service) = service.as_ref() else {
                return;
            };
            service.jump(window, cx, &row.path, row.range);
        })
        .child(
            div()
                .absolute()
                .left(tree.insets.left)
                .top_0()
                .bottom_0()
                .right(tree.insets.right)
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Icon::default()
                        .data(PROBLEM_BULLET)
                        .with_size(px(8.))
                        .text_color(tree.foreground),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(font_size)
                        .text_color(tree.path_foreground)
                        .child(file_label),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .text_size(font_size)
                        .text_color(tree.foreground)
                        .child(row.label),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(font_size)
                        .text_color(tree.path_foreground)
                        .child(row.source),
                ),
        )
}

const PROBLEM_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;
