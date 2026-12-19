//! 中性语法快照与可注册语法引擎（INF-P2.3 / 语言中立化）。
//!
//! 平台只定义 `SyntaxSnapshot`（高亮 span、折叠区间、文档符号大纲）与
//! [`SyntaxLanguage`] 扩展契约；具体语言 grammar/query 由产品插件通过
//! [`SyntaxEngine::register_grammar`] 注入，平台不依赖任何语言 grammar crate。

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, OnceLock, RwLock};

use super::types::DocumentSymbol;

/// 一条高亮片段：UTF-8 字节区间 + 规范化前的捕获名。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxSpan {
    pub range: Range<usize>,
    pub capture: String,
}

/// 折叠行区间：与 gpui-kit `FoldRange` 同语义，折叠后隐藏 `start_line+1..=end_line`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FoldRange {
    pub start_line: u32,
    pub end_line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxSnapshot {
    pub language_id: String,
    pub highlights: Vec<SyntaxSpan>,
    pub folds: Vec<FoldRange>,
    pub outline: Vec<DocumentSymbol>,
    pub has_error: bool,
}

impl SyntaxSnapshot {
    pub fn empty(language_id: impl Into<String>) -> Self {
        Self {
            language_id: language_id.into(),
            highlights: Vec::new(),
            folds: Vec::new(),
            outline: Vec::new(),
            has_error: false,
        }
    }

    /// 把大纲展平成 `(depth, symbol)` 行，供 Structure 面板按序渲染。
    pub fn outline_rows(&self) -> Vec<(u32, &DocumentSymbol)> {
        fn visit<'a>(
            depth: u32,
            symbols: &'a [DocumentSymbol],
            out: &mut Vec<(u32, &'a DocumentSymbol)>,
        ) {
            for symbol in symbols {
                out.push((depth, symbol));
                visit(depth + 1, &symbol.children, out);
            }
        }
        let mut rows = Vec::new();
        visit(0, &self.outline, &mut rows);
        rows
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxError {
    UnsupportedLanguage(String),
    Parse(String),
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLanguage(id) => write!(f, "没有可用的语法解析器: {id}"),
            Self::Parse(message) => write!(f, "语法解析失败: {message}"),
        }
    }
}

impl std::error::Error for SyntaxError {}

/// 语言语法提供者（产品/插件实现，必须 `Send + Sync` 以支持后台解析）。
pub trait SyntaxLanguage: Send + Sync {
    fn parse(&self, text: &str) -> Result<SyntaxSnapshot, SyntaxError>;
}

type GrammarMap = BTreeMap<String, Arc<dyn SyntaxLanguage>>;

fn grammars() -> &'static RwLock<GrammarMap> {
    static GRAMMARS: OnceLock<RwLock<GrammarMap>> = OnceLock::new();
    GRAMMARS.get_or_init(|| RwLock::new(BTreeMap::new()))
}

/// 中性语法引擎注册表：平台启动时为空，由产品/插件注册具体语言语法。
pub struct SyntaxEngine;

impl SyntaxEngine {
    /// 注册/替换某个语言 id 的语法提供者（可重复调用，幂等覆盖）。
    pub fn register_grammar(language_id: impl Into<String>, grammar: Arc<dyn SyntaxLanguage>) {
        let language_id = language_id.into();
        if language_id.trim().is_empty() {
            return;
        }
        grammars()
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(language_id, grammar);
    }

    pub fn unregister_grammar(language_id: &str) -> bool {
        grammars()
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(language_id)
            .is_some()
    }

    pub fn supports(language_id: &str) -> bool {
        grammars()
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains_key(language_id)
    }

    /// 解析文本并返回高亮/折叠/大纲快照。未注册语法返回 `UnsupportedLanguage`。
    pub fn parse(language_id: &str, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
        let grammar = grammars()
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(language_id)
            .cloned()
            .ok_or_else(|| SyntaxError::UnsupportedLanguage(language_id.to_string()))?;
        let mut snapshot = grammar.parse(text)?;
        if snapshot.language_id.is_empty() {
            snapshot.language_id = language_id.to_string();
        }
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeGrammar;

    impl SyntaxLanguage for FakeGrammar {
        fn parse(&self, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
            if text == "fail" {
                return Err(SyntaxError::Parse("fake failure".into()));
            }
            let mut snapshot = SyntaxSnapshot::empty("test.fake");
            snapshot.highlights.push(SyntaxSpan {
                range: 0..text.len(),
                capture: "keyword".into(),
            });
            let mut symbol = DocumentSymbol {
                name: "fake".to_string(),
                detail: None,
                kind: super::super::types::OutlineKind::Function,
                range: super::super::types::TextRange::new(
                    super::super::types::LineColumn::new(0, 0),
                    super::super::types::LineColumn::new(0, 4),
                ),
                selection_range: super::super::types::TextRange::new(
                    super::super::types::LineColumn::new(0, 0),
                    super::super::types::LineColumn::new(0, 4),
                ),
                children: Vec::new(),
            };
            symbol.detail = Some("detail".into());
            snapshot.outline.push(symbol);
            Ok(snapshot)
        }
    }

    #[test]
    fn engine_is_empty_until_a_grammar_is_registered() {
        assert!(!SyntaxEngine::supports("test.fake.unknown"));
        assert!(matches!(
            SyntaxEngine::parse("test.fake.unknown", "x"),
            Err(SyntaxError::UnsupportedLanguage(_))
        ));
        SyntaxEngine::register_grammar("test.fake.registry", Arc::new(FakeGrammar));
        assert!(SyntaxEngine::supports("test.fake.registry"));
        let snapshot = SyntaxEngine::parse("test.fake.registry", "hello").expect("fake grammar");
        assert_eq!(snapshot.language_id, "test.fake");
        assert_eq!(snapshot.highlights[0].capture, "keyword");
        assert_eq!(snapshot.outline[0].name, "fake");
        assert_eq!(snapshot.outline_rows().len(), 1);
        assert!(matches!(
            SyntaxEngine::parse("test.fake.registry", "fail"),
            Err(SyntaxError::Parse(_))
        ));
        assert!(SyntaxEngine::unregister_grammar("test.fake.registry"));
        assert!(!SyntaxEngine::unregister_grammar("test.fake.registry"));
    }
}
