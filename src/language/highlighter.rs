//! 平台 Tree-sitter 快照 → gpui-kit `InputHighlighter` 适配器。
//!
//! 编辑器只认识 gpui-kit 的 `InputHighlighter` seam；本文件把平台
//! [`SyntaxEngine`] 产出的中性命中/折叠数据翻译成 `HighlightStyle` 与 `FoldRange`，
//! 解析与查询规则完全留在平台层。

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::input::{
    EditorState, FoldRange as EditorFoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    Rope,
};
use gpui_kit::{AppContext, Context, HighlightStyle, SharedString, Window};
use keyide_platform::language::{SyntaxEngine, SyntaxSnapshot};

pub struct PlatformHighlighter {
    language_id: String,
    snapshot: SyntaxSnapshot,
    shared: Rc<RefCell<SyntaxSnapshot>>,
    last_text: String,
}

impl PlatformHighlighter {
    pub(crate) fn new(language_id: &str, shared: Rc<RefCell<SyntaxSnapshot>>) -> Self {
        let snapshot = shared.borrow().clone();
        Self {
            language_id: language_id.to_string(),
            snapshot,
            shared,
            last_text: String::new(),
        }
    }

    fn refresh(&mut self, text: &Rope) {
        let text = text.to_string();
        if text == self.last_text {
            return;
        }
        self.last_text = text.clone();
        match SyntaxEngine::parse(&self.language_id, &text) {
            Ok(snapshot) => {
                *self.shared.borrow_mut() = snapshot.clone();
                self.snapshot = snapshot;
            }
            Err(err) => {
                eprintln!("keyide: 语法高亮刷新失败（{}）: {err}", self.language_id);
            }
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
        text: &Rope,
        _folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
        self.refresh(text);
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.start >= range.end {
            return Vec::new();
        }
        let mut runs: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let mut cursor = range.start;
        for span in &self.snapshot.highlights {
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
            let style = resolver.style(&span.capture).unwrap_or_default();
            runs.push((start..end, style));
            cursor = end;
        }
        if cursor < range.end {
            runs.push((cursor..range.end, HighlightStyle::default()));
        }
        runs
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<EditorFoldRange> {
        self.snapshot
            .folds
            .iter()
            .map(|fold| EditorFoldRange::new(fold.start_line as usize, fold.end_line as usize))
            .collect()
    }
}

/// 给编辑器装上平台高亮器工厂并选定语法语言。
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Hsla;
    use gpui_kit::component::input::HighlightStyleResolver;

    struct FixedResolver;
    impl HighlightStyleResolver for FixedResolver {
        fn style(&self, name: &str) -> Option<HighlightStyle> {
            if name.starts_with("keyword") {
                Some(HighlightStyle {
                    color: Some(Hsla::default()),
                    ..Default::default()
                })
            } else {
                None
            }
        }
    }

    fn ready_snapshot(language: &str, text: &str) -> Rc<RefCell<SyntaxSnapshot>> {
        Rc::new(RefCell::new(
            SyntaxEngine::parse(language, text).expect("解析测试样例"),
        ))
    }

    #[test]
    fn styles_cover_the_requested_range_with_platform_captures() {
        let text = "fn main() {\n    let x = 1;\n}\n";
        let shared = ready_snapshot("rust", text);
        let highlighter = PlatformHighlighter::new("rust", shared);
        let range = 0..text.len();
        let runs = highlighter.styles(&range, &FixedResolver);
        assert_eq!(runs.first().map(|run| run.0.start), Some(0));
        assert_eq!(runs.last().map(|run| run.0.end), Some(text.len()));
        let mut last_end = 0;
        for (span, _style) in &runs {
            assert_eq!(span.start, last_end, "样式段必须无缝覆盖目标区间");
            assert!(span.end > span.start);
            last_end = span.end;
        }
        // 子区间：非零起点的请求也必须完整覆盖且不越界。
        let sub = 5..22;
        let runs = highlighter.styles(&sub, &FixedResolver);
        assert_eq!(runs.first().map(|run| run.0.start), Some(5));
        assert_eq!(runs.last().map(|run| run.0.end), Some(22));
        assert!(
            runs.iter()
                .all(|(span, _)| span.start >= 5 && span.end <= 22)
        );
    }

    #[test]
    fn fold_ranges_forward_the_platform_snapshot() {
        let text = "fn main() {\n    let x = 1;\n}\n\nstruct A {\n    v: i32,\n}\n";
        let shared = ready_snapshot("rust", text);
        let highlighter = PlatformHighlighter::new("rust", shared);
        let folds = highlighter.fold_ranges(&Rope::from(text));
        let expected = SyntaxEngine::parse("rust", text).unwrap().folds;
        assert_eq!(folds.len(), expected.len());
        assert!(
            folds
                .iter()
                .any(|fold| fold.start_line == 0 && fold.end_line >= 2),
            "main 函数折叠区间: {folds:?}"
        );
    }

    #[test]
    fn empty_snapshot_yields_a_single_default_style_run() {
        let shared = Rc::new(RefCell::new(SyntaxSnapshot::empty("rust")));
        let highlighter = PlatformHighlighter::new("rust", shared);
        let runs = highlighter.styles(&(0..4), &FixedResolver);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].0, 0..4);
        assert!(highlighter.fold_ranges(&Rope::from("fn a() {}")).is_empty());
    }

    #[test]
    fn installation_rejects_a_different_language_in_the_factory() {
        // 直接验证工厂闭包约定：install 里的 filter 只接受安装时的语言。
        let expected = "rust".to_string();
        type Factory = Rc<dyn Fn(&str) -> Option<Box<dyn InputHighlighter>>>;
        let factory: Factory = {
            let snapshot = ready_snapshot("rust", "fn main() {}");
            Rc::new(move |requested: &str| {
                if requested != expected {
                    return None;
                }
                Some(
                    Box::new(PlatformHighlighter::new(requested, snapshot.clone()))
                        as Box<dyn InputHighlighter>,
                )
            })
        };
        assert!(factory("rust").is_some());
        assert!(factory("cpp").is_none());
    }

    #[test]
    fn resolver_style_is_applied_to_keyword_spans() {
        let text = "fn main() {}\n";
        let shared = ready_snapshot("rust", text);
        let highlighter = PlatformHighlighter::new("rust", shared);
        let runs = highlighter.styles(&(0..text.len()), &FixedResolver);
        assert!(
            runs.iter().any(|(_, style)| style.color.is_some()),
            "至少一个 span（fn）命中 keyword 样式: {runs:?}"
        );
    }
}
