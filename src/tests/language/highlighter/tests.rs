use super::*;
use gpui_kit::HighlightStyle;
use gpui_kit::Hsla;
use gpui_kit::component::input::HighlightStyleResolver;
use gpui_kit::component::input::{InputHighlighter, Rope};
use keyide_platform::language::{SyntaxRegistry, SyntaxSnapshot};
use keyide_platform::plugin::PluginId;
use std::cell::RefCell;
use std::rc::Rc;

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

fn test_syntax_registry() -> SyntaxRegistry {
    let registry = SyntaxRegistry::new();
    for contribution in keyide_language_pack_core::syntax::builtin_syntax_contributions() {
        registry.register_owned(
            PluginId("highlighter-test"),
            contribution.language_id.clone(),
            contribution.grammar,
        );
    }
    registry
}

fn ready_snapshot(language: &str, text: &str) -> Rc<RefCell<SyntaxSnapshot>> {
    Rc::new(RefCell::new(
        test_syntax_registry()
            .parse(language, text)
            .expect("解析测试样例"),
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
    let expected = test_syntax_registry().parse("rust", text).unwrap().folds;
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
