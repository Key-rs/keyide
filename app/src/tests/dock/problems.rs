//! 问题面板（UIF-7 阶段 3r 起迁入 `keyide_ui::api::panels::problems`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_ui::api::panels::problems::ProblemsPanel;

#[cfg(test)]
use crate::plugin::PanelFacts;
#[cfg(test)]
use keyide_platform::language::TextRange;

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
                let vfs = crate::workspace_runtime::active_project(cx)
                    .expect("工程")
                    .vfs()
                    .clone();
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
