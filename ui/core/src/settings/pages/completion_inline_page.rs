//! 设置窗口「内联代码补全」页（`editor.code.completion.inline`）。
//!
//! 源码依据 `InlineCompletionConfigurable`：本机 IDEA Community OSS 没有任何
//! `inlineCompletionConfigurable` EP 贡献者，页面只有信息图标 + 说明文本 +
//! `JetBrains AI Assistant` 插件链接；无设置项、持久化键、校验或脏态。
//! 链接点击进入插件设置页（keyide 暂无 Marketplace 过滤，不伪造搜索）。

use crate::api::design::Settings;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::SettingScope;

use crate::settings::ui::page_module::SettingsPageModule;
use crate::settings::ui::tree::TreeNode;

use super::SettingsPagesHost;

pub(super) struct CompletionInlinePageModule;

impl SettingsPageModule<SettingsPagesHost> for CompletionInlinePageModule {
    fn page_id(&self) -> &'static str {
        "editor.code.completion.inline"
    }

    fn factory_key(&self) -> &'static str {
        "editor.code.completion.inline"
    }

    fn key_prefix(&self) -> &'static str {
        ""
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, _cx: &App) -> bool {
        false
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        _cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        Vec::new()
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, _cx: &mut Context<SettingsPagesHost>) {}

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        _window: &mut Window,
        _cx: &mut Context<SettingsPagesHost>,
    ) {
    }

    fn render(
        &self,
        host: &SettingsPagesHost,
        node: &TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let description = super::tr(cx, "settings.completion_inline.no_plugins");
        let link_label = super::tr(cx, "settings.completion_inline.ai_assistant");
        let view = host.view.clone();
        let info_icon = div()
            .id("settings-code-completion-inline-icon")
            .test_support()
            .flex_none()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(style.link)
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(11.))
                    .text_color(style.content_bg)
                    .child("i"),
            );
        let link = div()
            .id("settings-code-completion-inline-link-aia")
            .aria_label(link_label.clone())
            .test_support()
            .cursor_pointer()
            .text_size(px(13.))
            .line_height(px(17.))
            .text_color(style.link)
            .hover(|hover| hover.text_color(style.link_hover))
            .on_click(move |_: &ClickEvent, _, cx: &mut App| {
                let _ = view.update(cx, |view, cx| {
                    view.select_page("plugins", true, cx);
                });
            })
            .child(link_label);
        div()
            .id("settings-editor-code-completion-inline-page")
            .aria_label(node.title.clone())
            .test_support()
            .flex()
            .flex_col()
            .w_full()
            .child(
                div()
                    .id("settings-code-completion-inline-info")
                    .test_support()
                    .flex()
                    .items_start()
                    .gap(px(16.))
                    .w_full()
                    .child(info_icon)
                    .child(
                        div()
                            .id("settings-code-completion-inline-text")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("settings-code-completion-inline-description")
                                    .aria_label(description.clone())
                                    .test_support()
                                    .text_size(px(13.))
                                    .line_height(px(17.))
                                    .text_color(style.text)
                                    .child(description),
                            )
                            .child(
                                div()
                                    .id("settings-code-completion-inline-item")
                                    .test_support()
                                    .flex()
                                    .items_start()
                                    .pl(px(12.))
                                    .pt(px(10.))
                                    .child(
                                        div()
                                            .pr(px(10.))
                                            .text_size(px(13.))
                                            .line_height(px(17.))
                                            .text_color(style.text)
                                            .child("•"),
                                    )
                                    .child(link),
                            ),
                    ),
            )
            .into_any_element()
    }
}
