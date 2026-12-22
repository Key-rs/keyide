//! 结构（Structure）面板（UIF-7 阶段 3r）：显示活动编辑标签的 Tree-sitter 大纲，点击跳转符号位置。

use std::sync::Arc;

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};

use crate::design::{Tree, current_ide_theme};
use crate::panels::{PanelDataSignal, PanelFacts, is_panel_visible, named_panel_service};

/// 大纲行（宿主投影）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineRowView {
    pub depth: u32,
    pub label: String,
    pub offset: usize,
}

/// 大纲快照回调（宿主注入）。
pub type StructureSnapshotFn = Arc<dyn Fn(&App) -> Vec<OutlineRowView>>;
/// 点击跳转回调（宿主注入）。
pub type StructureJumpFn = Arc<dyn Fn(&mut Window, &mut App, usize)>;

/// 结构面板宿主服务。
#[derive(Clone)]
pub struct StructurePanelService {
    snapshot: StructureSnapshotFn,
    jump: StructureJumpFn,
    signal: Entity<PanelDataSignal>,
}

impl StructurePanelService {
    pub fn new(
        snapshot: impl Fn(&App) -> Vec<OutlineRowView> + 'static,
        jump: impl Fn(&mut Window, &mut App, usize) + 'static,
        signal: Entity<PanelDataSignal>,
    ) -> Self {
        Self {
            snapshot: Arc::new(snapshot),
            jump: Arc::new(jump),
            signal,
        }
    }

    pub fn snapshot(&self, cx: &App) -> Vec<OutlineRowView> {
        (self.snapshot)(cx)
    }

    pub fn jump(&self, window: &mut Window, cx: &mut App, offset: usize) {
        (self.jump)(window, cx, offset);
    }

    pub fn signal(&self) -> Entity<PanelDataSignal> {
        self.signal.clone()
    }
}

pub struct StructurePanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    service: Option<StructurePanelService>,
    _observe: Option<Subscription>,
}

impl StructurePanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let service = named_panel_service::<StructurePanelService>(cx, facts.name.0);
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

    fn outline_rows(&self, cx: &App) -> Vec<OutlineRowView> {
        self.service
            .as_ref()
            .map(|service| service.snapshot(cx))
            .unwrap_or_default()
    }
}

impl EventEmitter<PanelEvent> for StructurePanel {}

impl Focusable for StructurePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for StructurePanel {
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

impl Panel for StructurePanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for StructurePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full();
        };
        let tree = theme.active.tree.clone();
        let font_size = theme.active.header.font_size;
        let rows = self.outline_rows(cx);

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
                        .child("当前文件暂无符号大纲"),
                );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(rows.into_iter().enumerate().map(|(index, row)| {
                outline_row(index, row, &tree, font_size, self.service.clone())
            }))
    }
}

fn outline_row(
    index: usize,
    row: OutlineRowView,
    tree: &Tree,
    font_size: Pixels,
    service: Option<StructurePanelService>,
) -> impl IntoElement {
    let left = tree.insets.left + tree.indent_step * row.depth as f32;
    div()
        .id(("structure-row", index))
        .relative()
        .h(tree.row_height)
        .flex_none()
        .w_full()
        .test_support()
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let Some(service) = service.as_ref() else {
                return;
            };
            service.jump(window, cx, row.offset);
        })
        .child(
            div()
                .absolute()
                .left(left)
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Icon::default()
                        .data(STRUCTURE_BULLET)
                        .with_size(px(8.))
                        .text_color(tree.path_foreground),
                )
                .child(
                    div()
                        .text_size(font_size)
                        .text_color(tree.foreground)
                        .child(row.label),
                ),
        )
}

/// 大纲条目的最小圆点标记：沿用树区路径灰，避免为符号类型再引入未取证图标。
const STRUCTURE_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;
