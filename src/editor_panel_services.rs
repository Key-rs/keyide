//! 编辑器面板数据投影服务（UIF-7 阶段 3r）：把根包 EditorSession/语言快照投影为
//! Problems / Structure 通用面板的中性 DTO 与跳转回调。

use gpui_kit::{App, AppContext as _, Entity};
use keyide_ui::panels::problems::{ProblemRowView, ProblemsPanelService};
use keyide_ui::panels::structure::{OutlineRowView, StructurePanelService};
use keyide_ui::panels::{PanelDataSignal, register_named_panel_service};

use crate::editor_session::EditorSession;

pub(crate) fn install(cx: &mut App, editor: Entity<EditorSession>) {
    install_problems(cx, editor.clone());
    install_structure(cx, editor);
}

fn signal_for(cx: &mut App, editor: &Entity<EditorSession>) -> Entity<PanelDataSignal> {
    cx.new(|cx| {
        let mut signal = PanelDataSignal::new();
        let subscription = cx.observe(editor, |signal: &mut PanelDataSignal, _, cx| {
            signal.notify(cx)
        });
        signal.hold(subscription);
        signal
    })
}

fn install_problems(cx: &mut App, editor: Entity<EditorSession>) {
    let signal = signal_for(cx, &editor);
    let editor_for_snapshot = editor.clone();
    let editor_for_jump = editor;
    register_named_panel_service(
        cx,
        "problems",
        ProblemsPanelService::new(
            move |cx| {
                let session = editor_for_snapshot.read(cx);
                session
                    .all_diagnostics()
                    .into_iter()
                    .map(|(path, diagnostic)| {
                        let source = diagnostic
                            .source
                            .clone()
                            .unwrap_or_else(|| "lsp".to_string());
                        let label = format!("[{}] {}", source, diagnostic.message);
                        ProblemRowView {
                            path,
                            label,
                            source,
                            range: diagnostic.range,
                        }
                    })
                    .collect()
            },
            move |window, cx, path, range| {
                let path = path.to_path_buf();
                editor_for_jump.update(cx, |session, cx| {
                    let _ = session.jump_to_text_range(&path, range, window, cx);
                });
            },
            signal,
        ),
    );
}

fn install_structure(cx: &mut App, editor: Entity<EditorSession>) {
    let signal = signal_for(cx, &editor);
    let editor_for_snapshot = editor.clone();
    register_named_panel_service(
        cx,
        "structure",
        StructurePanelService::new(
            move |cx| {
                let session = editor_for_snapshot.read(cx);
                let Some(tab) = session.active_tab() else {
                    return Vec::new();
                };
                let text = tab.text().to_string();
                let snapshot = tab.syntax_snapshot();
                snapshot
                    .outline_rows()
                    .into_iter()
                    .map(|(depth, symbol)| OutlineRowView {
                        depth,
                        label: match &symbol.detail {
                            Some(detail) => format!("{}  {}", symbol.name, detail),
                            None => symbol.name.clone(),
                        },
                        offset: crate::language::line_column_to_byte_offset(
                            &text,
                            symbol.selection_range.start,
                        ),
                    })
                    .collect()
            },
            move |window, cx, offset| {
                let editor = {
                    let session = editor.read(cx);
                    session.active_tab().map(|tab| tab.editor().clone())
                };
                if let Some(editor) = editor {
                    editor.update(cx, |state, cx| {
                        state.set_selected_range(offset..offset, cx);
                        state.focus(window, cx);
                    });
                }
            },
            signal,
        ),
    );
}
