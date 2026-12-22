//! 拉取请求占位面板（UIF-7 阶段 3m）：占位 UI 归属 `vcs-github` 插件 crate。

use keyide_ui::api::design::current_ide_theme;
use keyide_ui::api::kit::component::dock::{BasePanel, Panel, PanelEvent};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};
use keyide_ui::api::panels::{PanelFacts, is_panel_visible};

pub struct PullRequestsPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
}

impl PullRequestsPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
        }
    }
}

impl EventEmitter<PanelEvent> for PullRequestsPanel {}

impl Focusable for PullRequestsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PullRequestsPanel {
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

impl Panel for PullRequestsPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }
}

impl Render for PullRequestsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = current_ide_theme(cx);
        let title_color = theme.as_ref().map(|theme| theme.active.settings.text);
        let hint_color = theme.as_ref().map(|theme| theme.active.settings.text_muted);
        // IDEA Pull Requests 工具窗空态：居中标题（13 半粗）+ 说明（12 弱化）。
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
                    .when_some(title_color, |this, color| this.text_color(color))
                    .child(self.facts.title),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .when_some(hint_color, |this, color| this.text_color(color))
                    .child(self.facts.hint),
            )
    }
}
