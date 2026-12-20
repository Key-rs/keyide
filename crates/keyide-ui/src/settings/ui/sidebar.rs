//! 设置侧栏（P7.1/P7.2 → R3-01 对齐 IDEA 2026.3 Settings 实拍）：
//! 256px 侧栏（含 1px 右分隔线 `#26282C`）+ 28px 搜索框（左距 8、上距 10、圆角 4、
//! 描边 `#40434A`、无占位文字）+ 25px 行高的分类树。
//!
//! 树行几何来自 `.scratch/idea-ref/settings/idea-settings-overview.png`：
//! - 选中行整行铺满（无圆角/无缩进留白），底色 `#2A4371`，文字 `#D1D3D9`；
//! - 根分组 13px 半粗、文本布局左缘 40px；子页 13px 常规、文本左缘 50px（每级缩进 10px）；
//! - 展开箭头 16px 盒（根行 x14 起、子行 x24 起），文字与箭头间距 10px。
//!
//! 修改蓝点/错误红点保留在行右端。

use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, px,
};

use super::SettingsView;
use super::tree::{self, TreeNode};
use crate::design::Settings;

/// 树行高：IDEA 实拍相邻文本墨迹中心距 25px（y=100,125,150…），选中条 y112..136 = 25px。
const ROW_HEIGHT: f32 = 25.;
/// 根行左内边距：14 + 箭头 16 + 间距 10 = 文本 x40。
const ROW_BASE_PADDING: f32 = 14.;
const ROW_INDENT_STEP: f32 = 10.;
const ROW_CHEVRON_SIZE: f32 = 16.;
const ROW_CHEVRON_GAP: f32 = 10.;

/// IDEA `AllIcons.General.ProjectConfigurable`（`expui/general/projectConfigurable_dark.svg`，
/// 9×9 viewBox、9×8 图形）：顶栏 + 窗口外框；经 `Icon::data` 按 `scope_icon` 令牌染色。
const PROJECT_CONFIGURABLE_SVG: &[u8] = br##"<svg width="9" height="9" viewBox="0 0 9 9" fill="none" xmlns="http://www.w3.org/2000/svg"><path fill-rule="evenodd" clip-rule="evenodd" d="M1 3V6C1 6.55228 1.44772 7 2 7H7C7.55228 7 8 6.55228 8 6V3H1ZM8 2H1C1 1.44772 1.44772 1 2 1H7C7.55228 1 8 1.44772 8 2ZM0 6V2C0 0.895431 0.895431 0 2 0H7C8.10457 0 9 0.895431 9 2V6C9 7.10457 8.10457 8 7 8H2C0.89543 8 0 7.10457 0 6Z" fill="#000000"/></svg>"##;

impl SettingsView {
    pub(super) fn render_sidebar(
        &self,
        s: &Settings,
        tokens: &[String],
        active_id: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = Vec::new();
        self.collect_rows(&self.tree, 0, tokens, active_id, cx, &mut rows);
        let mut list = div()
            .id("settings-sidebar-list")
            .test_support()
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.sidebar_scroll);
        if rows.is_empty() {
            list = list.child(
                div()
                    .id("settings-tree-empty")
                    .test_support()
                    .px_4()
                    .py_3()
                    .text_size(px(12.))
                    .text_color(s.text_muted)
                    .child("没有匹配的设置页"),
            );
        } else {
            list = list.children(rows);
        }
        // 滑块叠在行之上（含选中蓝条上）：IDEA 2026.3 实拍轨道 9px（x246..254 透明），
        // 滑块 7px 右内缩 2px（x246..252）、圆角 3.5；ManyIslandsDark `ScrollBar.thumbColor`
        // = `#80808059`：叠 `#191A1C` 实测 `#3D3E3F`、叠选中 `#2A4371` 实测 `#485977`。
        // 滚动条自身在树内容不超过视口时隐藏（仅溢出显示，IDEA 一致）。
        let area = div().relative().w_full().h_full().child(list).child(
            Scrollbar::vertical(&self.sidebar_scroll)
                .mode(ScrollbarMode::Always)
                .styles(|styles| {
                    styles
                        .track(|track| track.bg(Hsla::transparent_black()).width(px(9.)))
                        .thumb(|thumb| {
                            thumb
                                .bg(s.scrollbar_thumb)
                                .width(px(7.))
                                .inset(px(2.))
                                .radius(px(3.5))
                        })
                        .thumb_hover(|thumb| {
                            thumb
                                .bg(s.scrollbar_thumb)
                                .width(px(7.))
                                .inset(px(2.))
                                .radius(px(3.5))
                        })
                        .thumb_active(|thumb| {
                            thumb
                                .bg(s.scrollbar_thumb)
                                .width(px(7.))
                                .inset(px(2.))
                                .radius(px(3.5))
                        })
                }),
        );
        div()
            .id("settings-sidebar")
            .test_support()
            .w(s.sidebar_width)
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(s.sidebar_bg)
            .border_r_1()
            .border_color(s.border)
            .child(
                div().flex_none().px(px(8.)).pt(px(10.)).child(
                    // 单行 Input 的内建 `h` 只作用于多行；用 `Styled::h` 把搜索框压到 IDEA 实测 28px
                    // （默认 Medium 32px）。边框盒 y50..77 = 28px。
                    gpui_kit::Styled::h(
                        Input::new(&self.search)
                            .aria_label("搜索设置")
                            .cleanable(false)
                            .focus_bordered(true)
                            .w_full()
                            .bg(s.input_bg)
                            .border_color(s.input_border)
                            .text_color(s.text)
                            .text_size(px(13.))
                            .rounded(px(4.))
                            .prefix(Icon::new(IconName::Search).size(px(16.)).text_color(s.icon)),
                        px(28.),
                    ),
                ),
            )
            .child(div().flex_1().min_h_0().pt(px(10.)).child(area))
            .into_any_element()
    }

    fn collect_rows(
        &self,
        nodes: &[TreeNode],
        depth: usize,
        tokens: &[String],
        active_id: Option<&str>,
        cx: &mut Context<Self>,
        out: &mut Vec<AnyElement>,
    ) {
        let searching = !tokens.is_empty();
        for node in nodes {
            if searching && !tree::node_visible(node, tokens) {
                continue;
            }
            let has_children = if searching {
                node.children
                    .iter()
                    .any(|child| tree::node_visible(child, tokens))
            } else {
                node.has_children()
            };
            let expanded = if searching {
                has_children
            } else {
                self.expanded.contains(&node.id)
            };
            let selected = active_id == Some(node.id.as_str());
            out.push(self.tree_row(node, depth, has_children, expanded, selected, cx));
            if expanded && has_children {
                self.collect_rows(&node.children, depth + 1, tokens, active_id, cx, out);
            }
        }
    }

    fn tree_row(
        &self,
        node: &TreeNode,
        depth: usize,
        has_children: bool,
        expanded: bool,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(s) = crate::design::current_settings(cx) else {
            return div().into_any_element();
        };
        let dirty = self.node_dirty(node, cx);
        let error = self.node_error(node);
        let fg = if error {
            s.error
        } else if selected {
            // IDEA 选中行文字仍是 text-default `#D1D3D9`（实测非白色）。
            s.text
        } else if dirty {
            s.link
        } else {
            s.text
        };
        let toggle_id = node.id.clone();
        let chevron: AnyElement = if has_children {
            div()
                .id(SharedString::from(format!("settings-toggle-{}", node.id)))
                .aria_label(if expanded { "折叠" } else { "展开" })
                .test_support()
                .size(px(ROW_CHEVRON_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_expanded(&toggle_id, cx);
                }))
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size(px(14.))
                    .text_color(if selected { s.text } else { s.icon }),
                )
                .into_any_element()
        } else {
            div()
                .size(px(ROW_CHEVRON_SIZE))
                .flex_none()
                .into_any_element()
        };
        let row_id = node.id.clone();
        div()
            .id(SharedString::from(format!("settings-page-{}", node.id)))
            .aria_label(node.title.clone())
            .test_support()
            .h(px(ROW_HEIGHT))
            .w_full()
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(ROW_CHEVRON_GAP))
            .pl(px(ROW_BASE_PADDING + depth as f32 * ROW_INDENT_STEP))
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(if depth == 0 {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(fg)
            .when(selected, |this| this.bg(s.row_selected_bg))
            .when(!selected, |this| {
                this.hover(|style| style.bg(s.row_hover_bg))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.on_row_click(&row_id, cx);
            }))
            .child(chevron)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(node.title.clone()),
            )
            .when(node.project_scoped, |this| {
                this.child(
                    div()
                        .id(SharedString::from(format!("settings-scope-{}", node.id)))
                        .aria_label("工程级设置")
                        .test_support()
                        .flex_none()
                        .mr(px(9.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::default()
                                .data(PROJECT_CONFIGURABLE_SVG)
                                .size(px(9.))
                                .text_color(s.scope_icon),
                        ),
                )
            })
            .when(dirty || error, |this| {
                this.child(
                    div()
                        .id(SharedString::from(format!("settings-modified-{}", node.id)))
                        .aria_label(if error { "错误" } else { "已修改" })
                        .test_support()
                        .size(px(6.))
                        .flex_none()
                        .rounded_full()
                        .bg(if error { s.error } else { s.link }),
                )
            })
            .into_any_element()
    }
}
