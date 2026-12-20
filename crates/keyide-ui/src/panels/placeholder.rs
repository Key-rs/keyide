//! 通用占位面板（UIF-7 阶段 3u）：未实现/未知面板共用的标题 + 提示渲染。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent, panel_handle};
use gpui_kit::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};

use crate::panels::{PanelFactory, PanelFacts, is_panel_visible};

pub struct PlaceholderPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
}

impl PlaceholderPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
        }
    }
}

/// 占位面板工厂。
pub fn placeholder_factory(facts: PanelFacts) -> PanelFactory {
    std::sync::Arc::new(move |_, cx| {
        panel_handle(cx.new(move |cx| PlaceholderPanel::new(facts, cx)))
    })
}

impl EventEmitter<PanelEvent> for PlaceholderPanel {}

impl Focusable for PlaceholderPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PlaceholderPanel {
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

impl Panel for PlaceholderPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }
}

impl Render for PlaceholderPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // IDEA 工具窗空态版式：内容区居中，标题 13 半粗 + 说明 12 弱化，不再用左上角占位块。
        div()
            .size_full()
            .px(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(self.facts.title),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child(self.facts.hint),
            )
    }
}
