//! 问题（Problems）面板：展示编辑器会话合并后的 LSP/PSI 诊断（带来源），点击跳转到诊断位置。

use std::path::{Path, PathBuf};

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_platform::language::TextRange;

use crate::editor_session::EditorSession;
use crate::plugin::PanelFacts;
use crate::theme::{self, Tree};

#[derive(Clone, Debug)]
struct ProblemRow {
    path: PathBuf,
    label: String,
    source: String,
}

pub struct ProblemsPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    editor_session: Option<Entity<EditorSession>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    _observe: Option<Subscription>,
}

impl ProblemsPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let editor_session = crate::workspace_session::editor(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let observe = editor_session
            .as_ref()
            .map(|session| cx.observe(session, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            editor_session,
            handle,
            _observe: observe,
        }
    }

    fn diagnostic_rows(&self, cx: &App) -> Vec<(ProblemRow, TextRange)> {
        let Some(session) = self.editor_session.as_ref() else {
            return Vec::new();
        };
        let session = session.read(cx);
        let mut rows = Vec::new();
        for (path, diagnostic) in session.all_diagnostics() {
            let source = diagnostic
                .source
                .clone()
                .unwrap_or_else(|| "lsp".to_string());
            let label = format!("[{}] {}", source, diagnostic.message);
            rows.push((
                ProblemRow {
                    path,
                    label,
                    source,
                },
                diagnostic.range,
            ));
        }
        rows
    }

    #[cfg(test)]
    fn display_labels(&self, cx: &App) -> Vec<String> {
        self.diagnostic_rows(cx)
            .into_iter()
            .map(|(row, _)| row.label)
            .collect()
    }
}

impl EventEmitter<PanelEvent> for ProblemsPanel {}

impl Focusable for ProblemsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for ProblemsPanel {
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

impl Panel for ProblemsPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for ProblemsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let rows = self.diagnostic_rows(cx);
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
                        .child("当前没有诊断"),
                );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(rows.into_iter().enumerate().map(|(index, (row, range))| {
                problems_row(
                    index,
                    row,
                    range,
                    &tree,
                    font_size,
                    self.editor_session.clone(),
                )
            }))
    }
}

fn problems_row(
    index: usize,
    row: ProblemRow,
    range: TextRange,
    tree: &Tree,
    font_size: Pixels,
    session: Option<Entity<EditorSession>>,
) -> impl IntoElement {
    let path: &Path = &row.path;
    let file_label = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    div()
        .id(("problems-row", index))
        .relative()
        .h(tree.row_height)
        .flex_none()
        .w_full()
        .test_support()
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let Some(session) = session.clone() else {
                return;
            };
            let path = row.path.clone();
            session.update(cx, |session, cx| {
                let _ = session.jump_to_text_range(&path, range, window, cx);
            });
        })
        .child(
            div()
                .absolute()
                .left(tree.insets.left)
                .top_0()
                .bottom_0()
                .right(tree.insets.right)
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Icon::default()
                        .data(PROBLEM_BULLET)
                        .with_size(px(8.))
                        .text_color(tree.foreground),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(font_size)
                        .text_color(tree.path_foreground)
                        .child(file_label),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .text_size(font_size)
                        .text_color(tree.foreground)
                        .child(row.label),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(font_size)
                        .text_color(tree.path_foreground)
                        .child(row.source),
                ),
        )
}

const PROBLEM_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::test_harness::open;
    use crate::plugin::PanelName;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::language::{
        Diagnostic as PlatformDiagnostic, DiagnosticSeverity, LineColumn,
    };
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("keyide-problems-{}-{tag}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    #[gpui_kit::test]
    fn problems_panel_shows_merged_sources_and_jumps_on_click(cx: &mut TestAppContext) {
        let root = temp_root("rows");
        let file = root.join("main.rs");
        let source = "fn main( {\n    let x = 1;\n}\n";
        std::fs::write(&file, source).expect("写 Rust 文件");
        let handle = open(cx, &[PanelName("problems")]);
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
        cx.run_until_parked();

        // 注入与 PSI 语法错误同范围的 LSP 诊断（LSP 优先）以及另一条 LSP 诊断。
        let psi_diags = cx.read(|cx| session.read(cx).diagnostics_for_path(&file));
        assert!(
            psi_diags
                .iter()
                .any(|diagnostic| diagnostic.source.as_deref() == Some("keyide.psi")),
            "PSI 语法诊断应即时可见: {psi_diags:?}"
        );
        let colliding_range = psi_diags[0].range;
        let lsp_diagnostics = vec![
            PlatformDiagnostic {
                range: colliding_range,
                severity: DiagnosticSeverity::Error,
                message: "lsp duplicate".into(),
                source: Some("rust-analyzer".into()),
                code: Some("E0001".into()),
            },
            PlatformDiagnostic {
                range: TextRange::new(LineColumn::new(1, 4), LineColumn::new(1, 5)),
                severity: DiagnosticSeverity::Warning,
                message: "lsp extra".into(),
                source: Some("rust-analyzer".into()),
                code: None,
            },
        ];
        cx.update(|cx| {
            session.update(cx, |session, cx| {
                session.apply_diagnostics(&file, &lsp_diagnostics, cx);
            });
        });
        cx.run_until_parked();

        let panel = cx.update(|cx| {
            cx.new(|cx| {
                ProblemsPanel::new(
                    PanelFacts {
                        name: PanelName("problems"),
                        title: "问题",
                        hint: "",
                        closable: true,
                    },
                    cx,
                )
            })
        });
        let labels = cx.update(|cx| panel.read(cx).display_labels(cx));
        assert!(
            labels
                .iter()
                .any(|label| label.contains("rust-analyzer") && label.contains("lsp duplicate")),
            "{labels:?}"
        );
        assert!(
            labels
                .iter()
                .any(|label| label.contains("rust-analyzer") && label.contains("lsp extra")),
            "{labels:?}"
        );
        assert!(
            !labels.iter().any(|label| label.contains("语法错误")),
            "同范围 PSI 错误应被 LSP 覆盖: {labels:?}"
        );

        // 清空 LSP 诊断后，PSI 语法诊断仍保留。
        cx.update(|cx| {
            session.update(cx, |session, cx| {
                session.apply_diagnostics(&file, &[], cx);
            });
        });
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("problems-row", 0usize)).is_some());
            window.click(("problems-row", 0usize), cx);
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
        assert!(selected.start <= source.len());
        let labels = cx.update(|cx| panel.read(cx).display_labels(cx));
        assert!(
            labels.iter().any(|label| label.contains("keyide.psi")),
            "{labels:?}"
        );
        std::fs::remove_dir_all(root).ok();
    }
}
