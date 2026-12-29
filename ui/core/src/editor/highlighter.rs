//! 语法快照 → gpui-kit `InputHighlighter` 适配层（F-7/F-9）。
//!
//! 编辑器只认 gpui-kit `InputHighlighter` seam；后台解析写共享不可变快照，
//! 高亮器只读快照并转换为 `HighlightStyle` / 折叠区间。

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::highlighter::{
    Diagnostic as EditorDiagnostic, DiagnosticSeverity as EditorDiagnosticSeverity,
};
use gpui_kit::component::input::{
    EditorState, FoldRange as EditorFoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    Position as EditorPosition, Rope,
};
use gpui_kit::{AppContext, Context, HighlightStyle, SharedString, Window};
use keyide_platform::language::{
    Diagnostic as PlatformDiagnostic, DiagnosticSeverity, SyntaxSnapshot,
    line_column_to_char_column,
};

/// 编辑器高亮器：只读后台语法结果更新的共享快照，UI 线程不解析。
pub struct PlatformHighlighter {
    language_id: String,
    shared: Rc<RefCell<SyntaxSnapshot>>,
}

impl PlatformHighlighter {
    pub fn new(language_id: &str, shared: Rc<RefCell<SyntaxSnapshot>>) -> Self {
        Self {
            language_id: language_id.to_string(),
            shared,
        }
    }
}

impl InputHighlighter for PlatformHighlighter {
    fn language(&self) -> SharedString {
        SharedString::from(self.language_id.clone())
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        _text: &Rope,
        _folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.start >= range.end {
            return Vec::new();
        }
        let snapshot = self.shared.borrow();
        let mut runs: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let mut cursor = range.start;
        for span in &snapshot.highlights {
            if span.range.end <= range.start {
                continue;
            }
            if span.range.start >= range.end {
                break;
            }
            let start = span.range.start.max(range.start);
            let end = span.range.end.min(range.end);
            if start >= end {
                continue;
            }
            if start > cursor {
                runs.push((cursor..start, HighlightStyle::default()));
            }
            // Tree-sitter's documentation capture has a different spelling
            // from the editor theme's dedicated documentation style.
            let name = match span.capture.as_str() {
                "comment.documentation" => "comment.doc",
                name => name,
            };
            let style = resolver.style(name).unwrap_or_default();
            runs.push((start..end, style));
            cursor = end;
        }
        if cursor < range.end {
            runs.push((cursor..range.end, HighlightStyle::default()));
        }
        runs
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<EditorFoldRange> {
        let snapshot = self.shared.borrow();
        snapshot
            .folds
            .iter()
            .map(|fold| EditorFoldRange::new(fold.start_line as usize, fold.end_line as usize))
            .collect()
    }
}

/// 给编辑器安装平台语法高亮器工厂并选择语法语言。
pub fn install(
    editor: &gpui_kit::Entity<EditorState>,
    language_id: &str,
    snapshot: Rc<RefCell<SyntaxSnapshot>>,
    cx: &mut impl AppContext,
) {
    let expected = language_id.to_string();
    editor.update(cx, |state, cx| {
        state.set_highlighter_factory(
            Rc::new(move |requested: &str| {
                if requested != expected {
                    return None;
                }
                Some(
                    Box::new(PlatformHighlighter::new(requested, snapshot.clone()))
                        as Box<dyn InputHighlighter>,
                )
            }),
            cx,
        );
        state.set_highlighter(language_id.to_string(), cx);
    });
}

/// 把平台诊断快照转为 gpui-kit 诊断条目（UTF-16 列 → Unicode 标量列）。
pub fn editor_diagnostics(text: &str, diagnostics: &[PlatformDiagnostic]) -> Vec<EditorDiagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = EditorPosition {
                line: diagnostic.range.start.line,
                character: line_column_to_char_column(text, diagnostic.range.start),
            };
            let end = EditorPosition {
                line: diagnostic.range.end.line,
                character: line_column_to_char_column(text, diagnostic.range.end),
            };
            let severity = match diagnostic.severity {
                DiagnosticSeverity::Error => EditorDiagnosticSeverity::Error,
                DiagnosticSeverity::Warning => EditorDiagnosticSeverity::Warning,
                DiagnosticSeverity::Information => EditorDiagnosticSeverity::Info,
                DiagnosticSeverity::Hint => EditorDiagnosticSeverity::Hint,
            };
            let mut entry = EditorDiagnostic::new(start..end, diagnostic.message.clone())
                .with_severity(severity);
            if let Some(source) = &diagnostic.source {
                entry = entry.with_source(source.clone());
            }
            if let Some(code) = &diagnostic.code {
                entry = entry.with_code(code.clone());
            }
            entry
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::language::{LineColumn, SyntaxSpan, TextRange};

    #[test]
    fn documentation_comments_are_italic_without_restyling_plain_comments() {
        struct Styles;
        impl HighlightStyleResolver for Styles {
            fn style(&self, name: &str) -> Option<HighlightStyle> {
                (name == "comment.doc").then_some(HighlightStyle {
                    font_style: Some(gpui_kit::FontStyle::Italic),
                    ..HighlightStyle::default()
                })
            }
        }

        let mut syntax = SyntaxSnapshot::empty("rust");
        syntax.highlights = vec![
            SyntaxSpan {
                range: 0..4,
                capture: "comment.documentation".into(),
            },
            SyntaxSpan {
                range: 5..9,
                capture: "comment".into(),
            },
        ];
        let highlighter = PlatformHighlighter::new("rust", Rc::new(RefCell::new(syntax)));
        let styled = highlighter.styles(&(0..9), &Styles);
        assert_eq!(styled[0].0, 0..4);
        assert_eq!(styled[0].1.font_style, Some(gpui_kit::FontStyle::Italic));
        assert_eq!(styled[2].0, 5..9);
        assert_eq!(styled[2].1.font_style, None);
    }

    #[test]
    fn diagnostics_convert_utf16_columns_and_keep_source_code() {
        let text = "a😀b";
        let diagnostic = PlatformDiagnostic {
            range: TextRange::new(LineColumn::new(0, 1), LineColumn::new(0, 3)),
            severity: DiagnosticSeverity::Warning,
            message: "probe".to_string(),
            source: Some("test".to_string()),
            code: Some("T1".to_string()),
        };
        let converted = editor_diagnostics(text, &[diagnostic]);
        assert_eq!(converted.len(), 1);
        assert_eq!(converted[0].range.start.character, 1);
        assert_eq!(converted[0].range.end.character, 2);
        assert_eq!(converted[0].source.as_deref(), Some("test"));
        assert_eq!(converted[0].code.as_deref(), Some("T1"));
    }
}
