//! 设置内容区（F-5 / SET-3）：按统一工厂模式分发 GroupOverview / SchemaForm /
//! Custom(factory_key)；未声明选项的通用插件页不生成表单，其他缺失工厂仍为程序错误。

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    TestSupportExt as _, Window, div, px,
};

use super::SettingsView;
use super::factory::{
    GroupOverview, PageFactoryContext, PageFactoryMode, SettingsPageFactory as _,
    page_factory_mode, settings_page_factory,
};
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
        match page_factory_mode(node) {
            PageFactoryMode::GroupOverview => {
                let context = page_factory_context(cx);
                GroupOverview
                    .render(&context, node, s, window, cx)
                    .expect("GroupOverview 工厂必须返回页面")
            }
            PageFactoryMode::SchemaForm => self.render_schema_form(node, s, cx),
            PageFactoryMode::Custom(factory_key) => {
                let context = page_factory_context(cx);
                if let Some(factory) = settings_page_factory(cx, &factory_key)
                    && let Some(page) = factory.render(&context, node, s, window, cx)
                {
                    return page;
                }
                let page = self.pages.borrow().render_page(
                    node.id.as_str(),
                    &factory_key,
                    node,
                    s,
                    window,
                    cx,
                );
                match page {
                    Some(page) => page,
                    None if factory_key == crate::settings::builtin::GENERIC_PAGE_FACTORY_KEY => {
                        div().into_any_element()
                    }
                    None => panic!("设置页 {} 缺少页面工厂: {factory_key:?}", node.id),
                }
            }
        }
    }
}

fn page_factory_context(cx: &mut Context<SettingsView>) -> PageFactoryContext {
    let weak = cx.weak_entity();
    PageFactoryContext::new(move |page_id, window, cx| {
        let page_id = page_id.to_string();
        let _ = weak.update(cx, |view, cx| view.follow_link(&page_id, window, cx));
    })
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
