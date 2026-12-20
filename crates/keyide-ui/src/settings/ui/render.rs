//! 设置窗口根渲染（P7.1）：侧栏 + 右侧标题栏/内容滚动区 + 页脚。

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};

use super::SettingsView;
use super::tree;

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.consume_settings_events(window, cx);
        let Some(s) = crate::design::current_settings(cx) else {
            return div().size_full().into_any_element();
        };
        let query = self.query_text(cx);
        let tokens = tree::query_tokens(&query);
        let active = self.active_node(&tokens).cloned();
        let active_id = active.as_ref().map(|node| node.id.clone());
        let search_active_id = active_id.as_deref();
        let titlebar = self.render_window_titlebar(&s, cx);
        let header = self.render_header(&s, active.as_ref(), cx);
        let content = self.render_content(&s, active.as_ref(), window, cx);
        let sidebar = self
            .sidebar_visible
            .then(|| self.render_sidebar(&s, &tokens, search_active_id, cx));
        let dirty = self.is_dirty(cx);
        let footer = self.render_footer(&s, dirty, cx);
        let leave_confirm = self.render_pending_switch_confirm(&s, cx);
        div()
            .id("settings-root")
            .test_support()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(s.sidebar_bg)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when_some(sidebar, |this, sidebar| this.child(sidebar))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .bg(s.content_bg)
                            .child(header)
                            .child(
                                div()
                                    .id("settings-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .px(px(24.))
                                    .pt(px(18.))
                                    .pb(px(24.))
                                    .child(
                                        div().flex().flex_col().w_full().h_full().child(content),
                                    ),
                            ),
                    ),
            )
            .child(footer)
            .when_some(leave_confirm, |this, confirm| this.child(confirm))
            .into_any_element()
    }
}
