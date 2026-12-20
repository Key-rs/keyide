//! 设置内容区（F-5）：总览页、占位页与产品页面提供者分发。

use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px, relative,
};

use super::SettingsView;
use super::tree::TreeNode;
use crate::design::Settings;

impl SettingsView {
    pub(crate) fn render_content(
        &mut self,
        s: &Settings,
        node: Option<&TreeNode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(node) = node else {
            return empty_state(s);
        };
        if node.has_children() {
            return self.overview_page(s, node, cx);
        }
        if let Some(page) =
            self.pages
                .borrow()
                .render_page(node.id.as_str(), node.kind, node, s, window, cx)
        {
            return page;
        }
        self.placeholder_page(s, node)
    }

    fn overview_page(&self, s: &Settings, node: &TreeNode, cx: &mut Context<Self>) -> AnyElement {
        let mut links = div().flex().flex_col().gap_1().w_full();
        for child in &node.children {
            let child_id = child.id.clone();
            links = links.child(
                div()
                    .id(SharedString::from(format!("settings-link-{}", child.id)))
                    .aria_label(child.title.clone())
                    .test_support()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .text_color(s.link)
                    .cursor_pointer()
                    .hover(|style| style.text_color(s.link_hover))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.follow_link(&child_id, window, cx);
                    }))
                    .child(child.title.clone()),
            );
        }
        div()
            .id(SharedString::from(format!("settings-overview-{}", node.id)))
            .test_support()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .max_w(px(760.))
            .child(
                div()
                    .id("settings-overview-description")
                    .aria_label(node.description.clone())
                    .test_support()
                    .text_size(px(13.))
                    .line_height(relative(1.55))
                    .text_color(s.text)
                    .child(node.description.clone()),
            )
            .child(
                div()
                    .id("settings-overview-links")
                    .flex()
                    .flex_col()
                    .child(links),
            )
            .into_any_element()
    }

    fn placeholder_page(&self, s: &Settings, node: &TreeNode) -> AnyElement {
        let title = node.title.clone();
        let description = node.description.clone();
        let path = self.placeholder_path(&node.id);
        div()
            .id(SharedString::from(format!(
                "settings-placeholder-{}",
                node.id
            )))
            .test_support()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .max_w(px(760.))
            .child(
                div()
                    .id("settings-placeholder-path")
                    .aria_label(path.clone())
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.text_muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(path),
            )
            .child(
                div()
                    .id("settings-placeholder-title")
                    .aria_label(title.clone())
                    .test_support()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(title.clone()),
            )
            .child(
                div()
                    .id("settings-placeholder-description")
                    .aria_label(description.clone())
                    .test_support()
                    .text_size(px(13.))
                    .line_height(relative(1.55))
                    .text_color(s.text)
                    .child(description),
            )
            .child(
                div()
                    .id("settings-placeholder-card")
                    .test_support()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded(px(8.))
                    .bg(s.sidebar_bg)
                    .border_1()
                    .border_color(s.border)
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(s.text)
                            .child("此页面尚未实现"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(relative(1.55))
                            .text_color(s.text_muted)
                            .child(format!(
                                "“{title}”设置页已在分类树中占位；具体选项将在后续切片实现。"
                            )),
                    )
                    .child(
                        div()
                            .id("settings-placeholder-actions")
                            .test_support()
                            .flex()
                            .items_center()
                            .gap_2()
                            .children(["添加", "编辑", "移除"].into_iter().enumerate().map(
                                |(index, action)| {
                                    let id = match index {
                                        0 => "settings-placeholder-action-add",
                                        1 => "settings-placeholder-action-edit",
                                        _ => "settings-placeholder-action-remove",
                                    };
                                    disabled_placeholder_action(id, action, s)
                                },
                            )),
                    ),
            )
            .into_any_element()
    }

    /// 分类面包屑：根组到当前页标题，按 ` › ` 连接。
    fn placeholder_path(&self, id: &str) -> String {
        let ids = super::tree::path_ids(&self.tree, id).unwrap_or_default();
        let titles: Vec<String> = ids
            .into_iter()
            .filter_map(|path_id| {
                super::tree::find(&self.tree, &path_id).map(|node| node.title.clone())
            })
            .collect();
        if titles.is_empty() {
            id.to_string()
        } else {
            titles.join(" › ")
        }
    }
}

/// 占位页里的禁用操作按钮：按 IDEA 列表页通用操作位展示，明确禁用且给出可读原因。
fn disabled_placeholder_action(id: &'static str, label: &'static str, s: &Settings) -> AnyElement {
    use gpui_kit::base::A11yDisabledExt as _;

    div()
        .id(id)
        .aria_label(format!("{label}（尚未实现）"))
        .test_support()
        .h(px(24.))
        .px(px(10.))
        .rounded(px(4.))
        .border_1()
        .border_color(s.border)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(s.text_muted)
        .opacity(0.5)
        .child(label)
        .a11y_disabled(true)
        .into_any_element()
}

fn empty_state(s: &Settings) -> AnyElement {
    div()
        .id("settings-empty")
        .test_support()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(s.text_muted)
        .child("没有匹配的设置页，请调整搜索关键字。")
        .into_any_element()
}
