//! 项目树面板（UIF-7 阶段 3aa）：渲染宿主投影的文件树行、展开/选择/打开回调与图标。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, Image,
    ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div, img, px,
};

use crate::design::{Insets, current_icon, current_ide_theme};
use crate::panels::{PanelDataSignal, PanelFacts, is_panel_visible, named_panel_service};

/// 树行展开状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeBranchView {
    Leaf,
    Collapsed,
    Expanded,
}

/// 树行图标（宿主提供资产/颜色，面板只负责渲染）。
#[derive(Clone)]
pub enum TreeIconView {
    Directory {
        body: Arc<[u8]>,
        body_color: Hsla,
        outline: Arc<[u8]>,
        outline_color: Hsla,
    },
    File {
        bytes: Arc<[u8]>,
    },
    TintedFile {
        bytes: Arc<[u8]>,
        color: Hsla,
    },
}

/// 树行视图数据。
#[derive(Clone)]
pub struct TreeRowView {
    pub path: PathBuf,
    pub label: String,
    pub depth: u32,
    pub branch: TreeBranchView,
    pub selected: bool,
    pub path_hint: Option<String>,
    pub module: Option<String>,
    pub icon: TreeIconView,
    pub is_dir: bool,
}

/// 树快照回调（宿主注入）。
pub type TreeSnapshotFn = Arc<dyn Fn(&App) -> Vec<TreeRowView>>;
/// 行点击回调（宿主注入）。
pub type TreeRowClickFn = Arc<dyn Fn(&mut Window, &mut App, &TreeRowView, usize)>;
/// 展开箭头点击回调（宿主注入）。
pub type TreeChevronClickFn = Arc<dyn Fn(&mut Window, &mut App, &Path, Option<&str>)>;

/// 项目树面板宿主服务。
#[derive(Clone)]
pub struct ProjectTreePanelService {
    snapshot: TreeSnapshotFn,
    row_click: TreeRowClickFn,
    chevron_click: TreeChevronClickFn,
    signal: Entity<PanelDataSignal>,
}

impl ProjectTreePanelService {
    pub fn new(
        snapshot: impl Fn(&App) -> Vec<TreeRowView> + 'static,
        row_click: impl Fn(&mut Window, &mut App, &TreeRowView, usize) + 'static,
        chevron_click: impl Fn(&mut Window, &mut App, &Path, Option<&str>) + 'static,
        signal: Entity<PanelDataSignal>,
    ) -> Self {
        Self {
            snapshot: Arc::new(snapshot),
            row_click: Arc::new(row_click),
            chevron_click: Arc::new(chevron_click),
            signal,
        }
    }

    pub fn snapshot(&self, cx: &App) -> Vec<TreeRowView> {
        (self.snapshot)(cx)
    }

    pub fn row_click(&self, window: &mut Window, cx: &mut App, row: &TreeRowView, clicks: usize) {
        (self.row_click)(window, cx, row, clicks);
    }

    pub fn chevron_click(
        &self,
        window: &mut Window,
        cx: &mut App,
        path: &Path,
        module: Option<&str>,
    ) {
        (self.chevron_click)(window, cx, path, module);
    }

    pub fn signal(&self) -> Entity<PanelDataSignal> {
        self.signal.clone()
    }
}

/// 行内三个水平落点（箭头盒 / 图标盒 / 文字墨迹左缘），都相对面板左缘。
pub fn row_lefts(
    insets: &Insets,
    indent_step: Pixels,
    icon_offset: Pixels,
    text_offset: Pixels,
    depth: u32,
) -> (Pixels, Pixels, Pixels) {
    let step = indent_step * depth as f32;
    (
        insets.left + step,
        insets.left + icon_offset + step,
        insets.left + text_offset + step,
    )
}

pub struct ProjectTreePanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    service: Option<ProjectTreePanelService>,
    _observe: Option<Subscription>,
}

impl ProjectTreePanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let service = named_panel_service::<ProjectTreePanelService>(cx, facts.name.0);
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
}

impl EventEmitter<PanelEvent> for ProjectTreePanel {}

impl Focusable for ProjectTreePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for ProjectTreePanel {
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

impl Panel for ProjectTreePanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for ProjectTreePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full();
        };
        let tree = theme.active.tree.clone();
        let font_size = theme.active.header.font_size;
        let rows = self
            .service
            .as_ref()
            .map(|service| service.snapshot(cx))
            .unwrap_or_default();
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(rows.iter().enumerate().map(|(index, row)| {
                row_element(index, row, &tree, font_size, self.service.clone(), cx)
            }))
    }
}

fn row_element(
    index: usize,
    row: &TreeRowView,
    tree: &crate::design::Tree,
    font_size: Pixels,
    service: Option<ProjectTreePanelService>,
    cx: &App,
) -> impl IntoElement {
    let (chevron_x, icon_x, text_x) = row_lefts(
        &tree.insets,
        tree.indent_step,
        tree.icon_offset,
        tree.text_offset,
        row.depth,
    );
    let box_top = (tree.row_height - tree.chevron_size) / 2.0;

    let path = row.path.clone();
    let module_id = row.module.clone();
    let row_for_click = row.clone();
    let service_for_row = service.clone();
    let mut el = div()
        .id(("tree-row", index))
        .relative()
        .h(tree.row_height)
        .flex_none()
        .test_support()
        .on_click(
            move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(service) = &service_for_row {
                    service.row_click(window, cx, &row_for_click, event.click_count());
                }
            },
        );
    if row.selected {
        el = el.child(
            div()
                .absolute()
                .left(tree.insets.left)
                .right(tree.insets.right)
                .top_0()
                .bottom_0()
                .rounded(tree.selection_radius)
                .bg(tree.selected_background),
        );
    }
    let chevron_key = match row.branch {
        TreeBranchView::Leaf => None,
        TreeBranchView::Collapsed => Some("chevronRight"),
        TreeBranchView::Expanded => Some("chevronDown"),
    };
    if let Some(key) = chevron_key {
        let svg = current_icon(cx, key);
        let tint = if row.selected {
            tree.chevron_selected
        } else {
            tree.chevron
        };
        let service_for_chevron = service.clone();
        let path_for_chevron = path.clone();
        let module_for_chevron = module_id.clone();
        el = el.child(
            div()
                .id(("tree-chevron", index))
                .absolute()
                .left(chevron_x)
                .top(box_top)
                .w(tree.chevron_size)
                .h(tree.chevron_size)
                .flex()
                .items_center()
                .justify_center()
                .test_support()
                .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    if let Some(service) = &service_for_chevron {
                        service.chevron_click(
                            window,
                            cx,
                            &path_for_chevron,
                            module_for_chevron.as_deref(),
                        );
                    }
                })
                .child(
                    Icon::default()
                        .data(svg.as_ref())
                        .with_size(px(f32::from(tree.chevron_size)))
                        .text_color(tint),
                ),
        );
    }
    let icon_size = px(f32::from(tree.icon_size));
    match &row.icon {
        TreeIconView::Directory {
            body,
            body_color,
            outline,
            outline_color,
        } => {
            el = el
                .child(
                    Icon::default()
                        .data(body.as_ref())
                        .with_size(icon_size)
                        .text_color(*body_color)
                        .absolute()
                        .left(icon_x)
                        .top(box_top),
                )
                .child(
                    Icon::default()
                        .data(outline.as_ref())
                        .with_size(icon_size)
                        .text_color(*outline_color)
                        .absolute()
                        .left(icon_x)
                        .top(box_top),
                );
        }
        TreeIconView::TintedFile { bytes, color } => {
            el = el.child(
                Icon::default()
                    .data(bytes.as_ref())
                    .with_size(icon_size)
                    .text_color(*color)
                    .absolute()
                    .left(icon_x)
                    .top(box_top),
            );
        }
        TreeIconView::File { bytes } => {
            el = el.child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    bytes.to_vec(),
                )))
                .w(icon_size)
                .h(icon_size)
                .absolute()
                .left(icon_x)
                .top(box_top),
            );
        }
    }
    let label_color = if row.selected {
        tree.selected_foreground
    } else {
        tree.foreground
    };
    let mut text = div()
        .absolute()
        .left(text_x)
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(font_size)
                .text_color(label_color)
                .child(row.label.clone()),
        );
    if let Some(path_hint) = row.path_hint.as_deref() {
        text = text.child(
            div()
                .text_size(font_size)
                .text_color(tree.path_foreground)
                .child(path_hint.to_string()),
        );
    }
    el.child(text)
}
