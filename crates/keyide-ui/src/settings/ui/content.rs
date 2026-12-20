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
        self.missing_provider_page(s, node)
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

    /// 当前产品没有为叶页提供页面实现时的空态（带分类路径与说明，不含占位按钮）。
    fn missing_provider_page(&self, s: &Settings, node: &TreeNode) -> AnyElement {
        let path = self.placeholder_path(&node.id);
        div()
            .id(SharedString::from(format!("settings-missing-{}", node.id)))
            .test_support()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .max_w(px(760.))
            .child(
                div()
                    .id("settings-missing-path")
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
                    .id("settings-missing-title")
                    .aria_label(node.title.clone())
                    .test_support()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(node.title.clone()),
            )
            .child(
                div()
                    .id("settings-missing-description")
                    .test_support()
                    .text_size(px(13.))
                    .line_height(relative(1.55))
                    .text_color(s.text)
                    .child(node.description.clone()),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(s.text_muted)
                    .child("当前产品未注册该设置页的页面提供者。"),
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
