//! 设置侧栏（P7.1/P7.2）：搜索框 + 分类树（根分组粗体、chevron 折叠、蓝色整行选中、
//! 修改蓝点/错误红点），对标 IntelliJ `SettingsTreeView` 的渲染。

use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, px,
};

use super::SettingsView;
use super::tree::{self, TreeNode};
use crate::design::Settings;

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
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .py_2();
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
                div().flex_none().px_2().pt_2().pb_1().child(
                    Input::new(&self.search)
                        .aria_label("搜索设置")
                        .cleanable(false)
                        .focus_bordered(false)
                        .w_full()
                        .bg(s.input_bg)
                        .border_color(s.input_border)
                        .text_color(s.text)
                        .rounded(px(6.))
                        .prefix(Icon::new(IconName::Search).size(px(14.)).text_color(s.icon)),
                ),
            )
            .child(list)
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
        let fg = if selected {
            s.accent_foreground
        } else if error {
            s.error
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
                .size(px(16.))
                .flex_none()
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(!selected, |this| {
                    this.hover(|style| style.bg(s.row_hover_bg))
                })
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
                    .text_color(if selected {
                        s.accent_foreground
                    } else {
                        s.icon
                    }),
                )
                .into_any_element()
        } else {
            div().size(px(16.)).flex_none().into_any_element()
        };
        let row_id = node.id.clone();
        div()
            .id(SharedString::from(format!("settings-page-{}", node.id)))
            .aria_label(node.title.clone())
            .test_support()
            .h(px(28.))
            .mx_1()
            .pr_2()
            .rounded(px(4.))
            .flex()
            .items_center()
            .gap_1()
            .pl(px(4. + depth as f32 * 16.))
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
