//! 结构（Structure）面板：显示活动编辑标签的 Tree-sitter 大纲，点击跳转符号位置。

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};

use crate::editor_session::EditorSession;
use crate::language;
use crate::plugin::PanelFacts;
use crate::theme::{self, Tree};

struct OutlineRow {
    depth: u32,
    label: String,
    offset: usize,
}

pub struct StructurePanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    editor_session: Option<Entity<EditorSession>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    _observe: Option<Subscription>,
}

impl StructurePanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let editor_session = crate::workspace_session::editor(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let observe = editor_session
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            editor_session,
            handle,
            _observe: observe,
        }
    }

    fn outline_rows(&self, cx: &App) -> Option<Option<Vec<OutlineRow>>> {
        let session = self.editor_session.as_ref()?.read(cx);
        let tab = session.active_tab()?;
        let text = tab.text().to_string();
        let snapshot = tab.syntax_snapshot();
        let rows = snapshot
            .outline_rows()
            .into_iter()
            .map(|(depth, symbol)| OutlineRow {
                depth,
                label: match &symbol.detail {
                    Some(detail) => format!("{}  {}", symbol.name, detail),
                    None => symbol.name.clone(),
                },
                offset: language::line_column_to_byte_offset(&text, symbol.selection_range.start),
            })
            .collect::<Vec<_>>();
        Some(Some(rows))
    }
}

impl EventEmitter<PanelEvent> for StructurePanel {}

impl Focusable for StructurePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for StructurePanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        crate::dock::tool_windows::is_visible_in(self.handle.as_ref(), cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for StructurePanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for StructurePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let rows = self.outline_rows(cx).flatten().unwrap_or_default();
        let editor = self.editor_session.as_ref().and_then(|session| {
            session
                .read(cx)
                .active_tab()
                .map(|tab| tab.editor().clone())
        });

        if rows.is_empty() {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .pt(tree.insets.top)
                .child(
                    div()
                        .px(tree.insets.left)
                        .text_size(font_size)
                        .text_color(tree.path_foreground)
                        .child("当前文件暂无符号大纲"),
                );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, row)| outline_row(index, row, &tree, font_size, editor.clone())),
            )
    }
}

fn outline_row(
    index: usize,
    row: OutlineRow,
    tree: &Tree,
    font_size: Pixels,
    editor: Option<Entity<gpui_kit::component::input::EditorState>>,
) -> impl IntoElement {
    let left = tree.insets.left + tree.indent_step * row.depth as f32;
    div()
        .id(("structure-row", index))
        .relative()
        .h(tree.row_height)
        .flex_none()
        .w_full()
        .test_support()
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let Some(editor) = editor.clone() else {
                return;
            };
            let offset = row.offset;
            editor.update(cx, |state, cx| {
                state.set_selected_range(offset..offset, cx);
                state.focus(window, cx);
            });
        })
        .child(
            div()
                .absolute()
                .left(left)
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Icon::default()
                        .data(STRUCTURE_BULLET)
                        .with_size(px(8.))
                        .text_color(tree.path_foreground),
                )
                .child(
                    div()
                        .text_size(font_size)
                        .text_color(tree.foreground)
                        .child(row.label),
                ),
        )
}

/// 大纲条目的最小圆点标记：沿用树区路径灰，避免为符号类型再引入未取证图标。
const STRUCTURE_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;

#[cfg(test)]
mod tests {
    use crate::dock::test_harness::open;
    use crate::plugin::PanelName;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext as _, TestAppContext};
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("keyide-structure-{}-{tag}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    #[gpui_kit::test]
    fn structure_panel_lists_the_active_tab_outline_and_jumps_on_click(cx: &mut TestAppContext) {
        let root = temp_root("outline");
        let file = root.join("demo.rs");
        std::fs::write(
            &file,
            "struct Point {\n    x: i32,\n}\n\nfn main() {\n    let p = Point { x: 1 };\n    let _ = p;\n}\n",
        )
        .expect("写 Rust 文件");
        let handle = open(cx, &[PanelName("structure")]);
        let session = cx
            .update_window(handle, |_, window, cx| {
                let session = crate::workspace_session::editor(cx).expect("编辑器会话");
                let vfs = crate::kernel::project(cx).expect("工程").vfs().clone();
                session.update(cx, |session, cx| {
                    session
                        .open_file(&file, &vfs, window, cx)
                        .expect("打开文件");
                });
                session
            })
            .unwrap();
        // Tree-sitter 解析在后台任务执行；等待完成后再断言大纲与点击跳转。
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find(("structure-row", 0usize)).is_some(),
                "Structure 面板应显示大纲行"
            );
            window.click(("structure-row", 1usize), cx);
            window.render_frame(cx);
            let editor = session
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .clone();
            let selected = editor.read(cx).selected_range();
            let text = std::fs::read_to_string(&file).expect("读文件");
            let main_start = text.find("main").expect("main 位置");
            assert_eq!(
                selected.start, main_start,
                "点击 main 大纲行应把光标放到符号名起点"
            );
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn structure_panel_aggregates_markdown_injected_outline_and_jumps_to_host_offset(
        cx: &mut TestAppContext,
    ) {
        let root = temp_root("injected-markdown");
        let file = root.join("demo.md");
        let source = "# Outline Title\n\n```rust\npub fn injected_fn() -> i32 {\n    7\n}\n```\n";
        std::fs::write(&file, source).expect("写 Markdown 文件");
        let handle = open(cx, &[PanelName("structure")]);
        let session = cx
            .update_window(handle, |_, window, cx| {
                let session = crate::workspace_session::editor(cx).expect("编辑器会话");
                let vfs = crate::kernel::project(cx).expect("工程").vfs().clone();
                session.update(cx, |session, cx| {
                    session
                        .open_file(&file, &vfs, window, cx)
                        .expect("打开 Markdown 文件");
                });
                session
            })
            .unwrap();
        cx.run_until_parked();
        let (outline, highlights) = cx.read(|cx| {
            let snapshot = session
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .syntax_snapshot();
            (snapshot.outline, snapshot.highlights)
        });
        assert!(
            outline
                .iter()
                .any(|symbol| symbol.name == "Outline Title" && symbol.detail.is_none()),
            "Markdown 标题应进入大纲: {outline:?}"
        );
        let injected = outline
            .iter()
            .find(|symbol| symbol.name == "injected_fn")
            .expect("注入 Rust 符号应进入聚合大纲");
        assert_eq!(injected.detail.as_deref(), Some("[rust]"));
        assert!(!highlights.is_empty(), "注入 Rust 高亮应聚合到宿主快照");

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("structure-row", 0usize)).is_some());
            assert!(window.try_find(("structure-row", 1usize)).is_some());
            // 行顺序按宿主位置排序：标题第一、注入函数第二。
            window.click(("structure-row", 1usize), cx);
            window.render_frame(cx);
        })
        .unwrap();
        let selected = cx.read(|cx| {
            session
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .read(cx)
                .selected_range()
        });
        assert_eq!(
            selected.start,
            source.find("injected_fn").expect("注入符号宿主偏移"),
            "点击注入大纲应定位到 Markdown 代码块内符号起点"
        );
        std::fs::remove_dir_all(root).ok();
    }
}
