//! 差异（Diff）面板（P5）：把 VCS 选中文件的 unified diff 按统一行渲染。

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window, div,
};

use crate::plugin::PanelFacts;
use crate::theme;
use crate::vcs::{VcsRuntime, relative_display};

pub struct DiffPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<VcsRuntime>>,
    _observe: Option<Subscription>,
}

impl DiffPanel {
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
}

impl EventEmitter<PanelEvent> for DiffPanel {}

impl Focusable for DiffPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for DiffPanel {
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

impl Panel for DiffPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for DiffPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let added_color = cx.theme().success;
        let removed_color = cx.theme().danger;
        let runtime = self.runtime.as_ref().map(|handle| handle.read(cx));
        let selected = runtime.and_then(|runtime| runtime.selected());
        let root = runtime.and_then(|runtime| runtime.root());
        let header = selected
            .map(|path| format!("差异 · {}", relative_display(root, path)))
            .unwrap_or_else(|| "差异".to_string());
        let error = runtime.and_then(|runtime| runtime.diff_error().map(str::to_string));
        let diff = runtime
            .map(|runtime| runtime.diff().clone())
            .unwrap_or_default();

        let mut children: Vec<gpui_kit::AnyElement> = vec![
            div()
                .id(("diff-header", 0usize))
                .test_support()
                .h(tree.row_height)
                .flex_none()
                .px(tree.insets.left)
                .flex()
                .items_center()
                .text_size(font_size)
                .text_color(tree.foreground)
                .child(header)
                .into_any_element(),
        ];
        if selected.is_none() {
            children.push(
                div()
                    .id(("diff-notice", 0usize))
                    .test_support()
                    .h(tree.row_height)
                    .flex_none()
                    .px(tree.insets.left)
                    .flex()
                    .items_center()
                    .text_size(font_size)
                    .text_color(tree.path_foreground)
                    .child("在提交面板选择文件查看差异")
                    .into_any_element(),
            );
        } else if let Some(error) = error {
            children.push(
                div()
                    .id(("diff-notice", 0usize))
                    .test_support()
                    .h(tree.row_height)
                    .flex_none()
                    .px(tree.insets.left)
                    .flex()
                    .items_center()
                    .text_size(font_size)
                    .text_color(removed_color)
                    .child(error)
                    .into_any_element(),
            );
        } else if diff.is_empty() {
            children.push(
                div()
                    .id(("diff-notice", 0usize))
                    .test_support()
                    .h(tree.row_height)
                    .flex_none()
                    .px(tree.insets.left)
                    .flex()
                    .items_center()
                    .text_size(font_size)
                    .text_color(tree.path_foreground)
                    .child("没有可显示的差异（未跟踪或内容一致）")
                    .into_any_element(),
            );
        } else {
            let mut index = 0usize;
            let mut push_line = |color: gpui_kit::Hsla, text: String| {
                children.push(
                    div()
                        .id(("diff-line", index))
                        .test_support()
                        .h(tree.row_height)
                        .flex_none()
                        .px(tree.insets.left)
                        .flex()
                        .items_center()
                        .text_size(font_size)
                        .text_color(color)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(text)
                        .into_any_element(),
                );
                index += 1;
            };
            for file in &diff.files {
                let name = file
                    .new_path
                    .clone()
                    .or_else(|| file.old_path.clone())
                    .unwrap_or_default();
                push_line(tree.foreground, format!("文件 {name}"));
                for hunk in &file.hunks {
                    push_line(tree.path_foreground, hunk.header.clone());
                    for line in &hunk.lines {
                        match line.kind {
                            keyide_platform::diff::DiffLineKind::Added => {
                                push_line(added_color, format!("+ {}", line.text));
                            }
                            keyide_platform::diff::DiffLineKind::Removed => {
                                push_line(removed_color, format!("- {}", line.text));
                            }
                            keyide_platform::diff::DiffLineKind::Context => {
                                push_line(tree.path_foreground, format!("  {}", line.text));
                            }
                        }
                    }
                }
            }
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(children)
    }
}
