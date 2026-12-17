//! 提交（Commit）面板（P5）：显示 VCS 分支与真实变更列表；点击文件加载差异并打开 Diff 面板。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
};

use crate::plugin::PanelFacts;
use crate::theme;
use crate::vcs::{VcsRuntime, VcsStatus, relative_display};
use crate::vcs_actions::ShowDiffAction;

pub struct CommitPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<VcsRuntime>>,
    _observe: Option<Subscription>,
}

impl CommitPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::vcs(cx);
        let observe = runtime
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime,
            _observe: observe,
        }
    }

    fn header_text(&self, cx: &App) -> (String, bool) {
        let Some(runtime) = &self.runtime else {
            return ("未检测到版本控制".to_string(), false);
        };
        let runtime = runtime.read(cx);
        let Some(provider) = runtime.provider_name() else {
            return ("未检测到版本控制".to_string(), false);
        };
        match runtime.status() {
            VcsStatus::Idle => (format!("{provider} · 未就绪"), false),
            VcsStatus::Loading => (format!("{provider} · 读取中…"), false),
            VcsStatus::Ready => {
                let branch = runtime.branch().unwrap_or("HEAD");
                (
                    format!("{provider} · {branch} · {} 项变更", runtime.changes().len()),
                    true,
                )
            }
            VcsStatus::Failed(message) => (format!("{provider} 失败：{message}"), false),
        }
    }
}

impl EventEmitter<PanelEvent> for CommitPanel {}

impl Focusable for CommitPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for CommitPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        crate::dock::tool_windows::is_visible(cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for CommitPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for CommitPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let (header, ready) = self.header_text(cx);
        let warning = cx.theme().warning;
        let (root, changes, selected, runtime) = match &self.runtime {
            Some(handle) => {
                let runtime = handle.read(cx);
                (
                    runtime.root().map(std::path::Path::to_path_buf),
                    runtime.changes().to_vec(),
                    runtime.selected().map(std::path::Path::to_path_buf),
                    Some(handle.clone()),
                )
            }
            None => (None, Vec::new(), None, None),
        };
        let mut children: Vec<gpui_kit::AnyElement> = vec![
            div()
                .id(("vcs-status", 0usize))
                .test_support()
                .min_h(tree.row_height)
                .px(tree.insets.left)
                .flex()
                .items_center()
                .text_size(font_size)
                .text_color(if ready || runtime.is_some() {
                    tree.foreground
                } else {
                    tree.path_foreground
                })
                .child(header)
                .into_any_element(),
        ];
        if changes.is_empty() && ready {
            children.push(
                div()
                    .id(("vcs-empty", 0usize))
                    .test_support()
                    .h(tree.row_height)
                    .flex_none()
                    .px(tree.insets.left)
                    .flex()
                    .items_center()
                    .text_size(font_size)
                    .text_color(tree.path_foreground)
                    .child("工作区干净")
                    .into_any_element(),
            );
        }
        for (index, change) in changes.iter().enumerate() {
            let path = change.path.clone();
            let label = relative_display(root.as_deref(), &change.path);
            let is_selected = selected.as_deref() == Some(change.path.as_path());
            let marker_color = if change.status == keyide_platform::vcs::FileStatus::Conflicted {
                warning
            } else {
                tree.path_foreground
            };
            let runtime_for_click = runtime.clone();
            let mut row = div()
                .id(("commit-row", index))
                .test_support()
                .relative()
                .h(tree.row_height)
                .flex_none()
                .px(tree.insets.left)
                .flex()
                .items_center()
                .gap_1()
                .text_size(font_size)
                .text_color(if is_selected {
                    tree.selected_foreground
                } else {
                    tree.foreground
                })
                .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    if let Some(runtime) = &runtime_for_click {
                        runtime.update(cx, |runtime, cx| runtime.select_file(&path, cx));
                    }
                    window.dispatch_action(Box::new(ShowDiffAction), cx);
                })
                .when(is_selected, |this| {
                    this.child(
                        div()
                            .absolute()
                            .left(tree.insets.left)
                            .right(tree.insets.right)
                            .top_0()
                            .bottom_0()
                            .rounded(tree.selection_radius)
                            .bg(tree.selected_background),
                    )
                })
                .child(
                    div()
                        .text_color(marker_color)
                        .child(change.status.marker().to_string()),
                )
                .child(div().child(label));
            if is_selected {
                row = row.child(div()); // keep relative overlay first in paint order
            }
            children.push(row.into_any_element());
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(children)
    }
}
