//! 设置内容区（P7.1）：总览页（说明 + 子页链接）、占位页与内容分发。

use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, px, relative,
};

use super::SettingsView;
use super::tree::{NodeKind, TreeNode};
use crate::theme::Settings;

impl SettingsView {
    pub(super) fn render_content(
        &mut self,
        s: &Settings,
        node: Option<&TreeNode>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(node) = node else {
            return empty_state(s);
        };
        if node.has_children() {
            return self.overview_page(s, node, cx);
        }
        match node.kind {
            NodeKind::Run => self.run_page(s),
            NodeKind::Debug => self.debug_page(s),
            NodeKind::Test => self.test_page(s),
            NodeKind::LanguageServers => self.language_servers_page(s, cx),
            NodeKind::Keymap => self.keymap_page(s, cx),
            NodeKind::Appearance => self.appearance_page(s, cx),
            NodeKind::Plugins => self.plugins_page(s, node, cx),
            NodeKind::Operations => self.operations_page(s, node, cx),
            NodeKind::Plugin => self.plugin_page(s, node, cx),
            NodeKind::Placeholder | NodeKind::Group => self.placeholder_page(s, node),
        }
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
                    .gap_2()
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
                                "CLion 的“{title}”设置页已在分类树中占位；具体选项将在后续切片实现。"
                            )),
                    ),
            )
            .into_any_element()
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
