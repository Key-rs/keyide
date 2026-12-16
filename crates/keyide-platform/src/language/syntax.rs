//! Tree-sitter 语法层：高亮 span、可折叠行区间与大纲（文档符号）。
//!
//! 只认识 Rust / C / C++ 三个内置语法；解析结果是与编辑器无关的纯数据
//! [`SyntaxSnapshot`]，产品侧再把它接到 gpui-kit 的 `InputHighlighter` seam。
//! 捕获名沿用 Tree-sitter 生态命名（`keyword`/`function`/`type`/`comment` 等）。

mod outline;
mod queries;

use std::cmp::Reverse;
use std::fmt;
use std::ops::Range;

use tree_sitter::{Node, Parser, Query, QueryCursor, StreamingIterator};

use super::types::DocumentSymbol;
use outline::collect_outline;
use queries::{grammar, queries};

/// 一个高亮片段（UTF-8 字节区间 + 规范化前的捕获名）。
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
    Query(String),
    Parse(String),
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLanguage(id) => write!(f, "没有 Tree-sitter 语法的语言: {id}"),
            Self::Query(message) => write!(f, "Tree-sitter 查询编译失败: {message}"),
            Self::Parse(message) => write!(f, "Tree-sitter 解析失败: {message}"),
        }
    }
}

impl std::error::Error for SyntaxError {}

/// 平台 Tree-sitter 语法引擎；全部方法无状态，可跨线程调用。
pub struct SyntaxEngine;

impl SyntaxEngine {
    pub fn supports(language_id: &str) -> bool {
        grammar(language_id).is_some()
    }

    /// 解析文本并返回高亮/折叠/大纲快照。无语法语言返回 `UnsupportedLanguage`。
    pub fn parse(language_id: &str, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
        let language = grammar(language_id)
            .ok_or_else(|| SyntaxError::UnsupportedLanguage(language_id.to_string()))?;
        let query_set = queries(language_id)
            .ok_or_else(|| SyntaxError::UnsupportedLanguage(language_id.to_string()))?
            .as_ref()
            .map_err(|message| SyntaxError::Query(message.clone()))?;

        let mut parser = Parser::new();
        parser
            .set_language(&language)
            .map_err(|err| SyntaxError::Parse(err.to_string()))?;
        let tree = parser
            .parse(text, None)
            .ok_or_else(|| SyntaxError::Parse("parser 返回空语法树".into()))?;
        let root = tree.root_node();

        let highlights = collect_highlights(&query_set.highlights, root, text);
        let folds = collect_folds(language_id, root);
        let outline = collect_outline(&query_set.tags, root, text);

        Ok(SyntaxSnapshot {
            language_id: language_id.to_string(),
            highlights,
            folds,
            outline,
            has_error: root.has_error(),
        })
    }
}

struct CaptureSpan {
    range: Range<usize>,
    capture: String,
    priority: (usize, usize),
}

fn collect_highlights(query: &Query, root: Node<'_>, text: &str) -> Vec<SyntaxSpan> {
    let names = query.capture_names();
    let mut caps = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, root, text.as_bytes());
    let mut seq = 0usize;
    while let Some(m) = matches.next() {
        for capture in m.captures() {
            let Some(name) = names.get(capture.index as usize).copied() else {
                continue;
            };
            if name.starts_with('_') {
                continue;
            }
            let range = capture.node.byte_range();
            if range.start >= range.end || range.end > text.len() {
                continue;
            }
            caps.push(CaptureSpan {
                range,
                capture: name.to_string(),
                priority: (m.pattern_index, seq),
            });
            seq += 1;
        }
    }
    if caps.is_empty() {
        return Vec::new();
    }

    // 事件扫描：同一位置先结束旧区间再开始新区间，按 [pos, next_pos) 取优先级最高的覆盖。
    let mut events: Vec<(usize, bool, usize)> = Vec::with_capacity(caps.len() * 2);
    for (index, cap) in caps.iter().enumerate() {
        events.push((cap.range.start, true, index));
        events.push((cap.range.end, false, index));
    }
    events.sort_by_key(|(pos, is_start, _)| (*pos, !*is_start));

    let mut active: Vec<usize> = Vec::new();
    let mut spans: Vec<SyntaxSpan> = Vec::new();
    let mut cursor = 0usize;
    while cursor < events.len() {
        let pos = events[cursor].0;
        while cursor < events.len() && events[cursor].0 == pos {
            let (_, is_start, index) = events[cursor];
            if is_start {
                active.push(index);
            } else if let Some(slot) = active.iter().position(|item| *item == index) {
                active.swap_remove(slot);
            }
            cursor += 1;
        }
        if cursor >= events.len() {
            break;
        }
        let next = events[cursor].0;
        if next <= pos || active.is_empty() {
            continue;
        }
        let best = active
            .iter()
            .copied()
            .max_by_key(|index| {
                let cap = &caps[*index];
                let len = cap.range.end - cap.range.start;
                (cap.priority.0, Reverse(len), cap.priority.1)
            })
            .expect("active 非空");
        let capture = &caps[best].capture;
        if let Some(last) = spans.last_mut()
            && last.range.end == pos
            && last.capture == *capture
        {
            last.range.end = next;
        } else {
            spans.push(SyntaxSpan {
                range: pos..next,
                capture: capture.clone(),
            });
        }
    }
    spans
}

fn foldable_kind(language_id: &str, kind: &str) -> bool {
    match language_id {
        "rust" => matches!(
            kind,
            "function_item"
                | "struct_item"
                | "enum_item"
                | "union_item"
                | "impl_item"
                | "trait_item"
                | "mod_item"
                | "block"
                | "match_expression"
                | "if_expression"
                | "else_clause"
                | "while_expression"
                | "loop_expression"
                | "for_expression"
                | "array_expression"
                | "use_declaration"
        ),
        "c" | "cpp" => matches!(
            kind,
            "function_definition"
                | "struct_specifier"
                | "class_specifier"
                | "enum_specifier"
                | "union_specifier"
                | "namespace_definition"
                | "linkage_specification"
                | "compound_statement"
                | "field_declaration_list"
                | "initializer_list"
                | "if_statement"
                | "for_statement"
                | "while_statement"
                | "switch_statement"
                | "preproc_ifdef"
                | "preproc_if"
        ),
        _ => false,
    }
}

fn collect_folds(language_id: &str, root: Node<'_>) -> Vec<FoldRange> {
    let mut best_by_start: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        if foldable_kind(language_id, kind) {
            let start_line = node.start_position().row as u32;
            let end_row = node.end_position().row as u32;
            let end_line = if node.end_position().column == 0 && end_row > start_line {
                end_row - 1
            } else {
                end_row
            };
            if end_line > start_line {
                let slot = best_by_start.entry(start_line).or_insert(end_line);
                *slot = (*slot).max(end_line);
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
    best_by_start
        .into_iter()
        .map(|(start_line, end_line)| FoldRange {
            start_line,
            end_line,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::types::OutlineKind;

    fn find_span<'a>(snapshot: &'a SyntaxSnapshot, pattern: &str) -> Option<&'a SyntaxSpan> {
        snapshot
            .highlights
            .iter()
            .find(|span| span.capture.starts_with(pattern))
    }

    #[test]
    fn rust_code_gets_highlights_folds_and_outline() {
        let source = r#"// demo module
pub struct Point {
    x: i32,
    y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        let sum = x + y;
        Self { x, y }
    }

    pub fn distance(&self) -> f64 {
        let label = "hello";
        let _ = label;
        42.0
    }
}

fn main() {
    let point = Point::new(1, 2);
    println!("{:?}", point.distance());
}
"#;
        let snapshot = SyntaxEngine::parse("rust", source).expect("解析 Rust");
        assert!(!snapshot.has_error);
        assert_eq!(snapshot.language_id, "rust");

        assert!(find_span(&snapshot, "comment").is_some(), "应识别注释");
        assert!(find_span(&snapshot, "keyword").is_some(), "应识别关键字");
        assert!(find_span(&snapshot, "function").is_some(), "应识别函数名");
        assert!(find_span(&snapshot, "string").is_some(), "应识别字符串");
        assert!(
            find_span(&snapshot, "constant").is_some(),
            "应识别数字字面量"
        );
        assert!(find_span(&snapshot, "type").is_some(), "应识别类型名");

        // 片段有序、不重叠、不越界。
        let mut last_end = 0usize;
        for span in &snapshot.highlights {
            assert!(span.range.start >= last_end, "高亮片段重叠: {span:?}");
            assert!(span.range.end > span.range.start);
            assert!(span.range.end <= source.len());
            assert!(!span.capture.is_empty());
            last_end = span.range.end;
        }

        // 折叠：main 函数与 Point impl 都应有折叠区间。
        let main_line = source
            .lines()
            .position(|line| line.starts_with("fn main()"))
            .unwrap() as u32;
        let main_fold = snapshot
            .folds
            .iter()
            .find(|fold| fold.start_line == main_line)
            .expect("main 函数应可折叠");
        assert!(main_fold.end_line > main_line);

        // 大纲：struct Point、impl 内方法 new/distance、fn main。
        let names: Vec<&str> = snapshot
            .outline
            .iter()
            .map(|symbol| symbol.name.as_str())
            .collect();
        assert!(names.contains(&"Point"), "大纲缺 struct Point: {names:?}");
        assert!(names.contains(&"main"), "大纲缺 fn main: {names:?}");
        let point = snapshot.outline.iter().find(|s| s.name == "Point").unwrap();
        assert_eq!(point.kind, OutlineKind::Struct);
        let main = snapshot.outline.iter().find(|s| s.name == "main").unwrap();
        assert_eq!(main.kind, OutlineKind::Function);
        assert_eq!(main.selection_range.start.line, main_line);
        assert_eq!(main.selection_range.start.character, 3);
        // 展平行数不少于顶层符号数且深度有递增。
        let rows = snapshot.outline_rows();
        assert!(rows.len() >= snapshot.outline.len());
        assert!(rows.iter().any(|(_, symbol)| symbol.name == "new"));
        assert!(rows.iter().any(|(_, symbol)| symbol.name == "distance"));
    }

    #[test]
    fn c_code_gets_highlights_folds_and_outline() {
        let source = r#"#include <stdio.h>

struct Point {
    int x;
    int y;
};

int add(int a, int b) {
    /* sum */
    return a + b;
}

int main(void) {
    struct Point p = {1, 2};
    printf("%d\n", add(p.x, p.y));
    return 0;
}
"#;
        let snapshot = SyntaxEngine::parse("c", source).expect("解析 C");
        assert!(!snapshot.has_error);
        assert!(
            snapshot
                .highlights
                .iter()
                .any(|span| span.capture == "keyword" && &source[span.range.clone()] == "#include"),
            "应识别 #include 预处理指令"
        );
        assert!(find_span(&snapshot, "type").is_some(), "应识别类型");
        assert!(find_span(&snapshot, "function").is_some(), "应识别函数");
        assert!(find_span(&snapshot, "comment").is_some(), "应识别注释");
        assert!(find_span(&snapshot, "number").is_some(), "应识别数字");

        let main_line = source
            .lines()
            .position(|line| line.starts_with("int main"))
            .unwrap() as u32;
        assert!(
            snapshot
                .folds
                .iter()
                .any(|fold| fold.start_line == main_line && fold.end_line > main_line),
            "main 函数应可折叠: {:?}",
            snapshot.folds
        );
        let names: Vec<&str> = snapshot
            .outline
            .iter()
            .map(|symbol| symbol.name.as_str())
            .collect();
        assert!(names.contains(&"Point"), "C 大纲缺 struct Point: {names:?}");
        assert!(names.contains(&"add"), "C 大纲缺 add: {names:?}");
        assert!(names.contains(&"main"), "C 大纲缺 main: {names:?}");
    }

    #[test]
    fn cpp_code_gets_namespaces_classes_methods_and_folds() {
        let source = r#"#include <string>

namespace demo {

class Greeter {
public:
    std::string greet(const std::string& name) {
        return "hi " + name;
    }
};

int twice(int value) {
    return value * 2;
}

}
"#;
        let snapshot = SyntaxEngine::parse("cpp", source).expect("解析 C++");
        assert!(!snapshot.has_error);
        assert!(find_span(&snapshot, "keyword").is_some());
        assert!(find_span(&snapshot, "string").is_some());
        assert!(find_span(&snapshot, "type").is_some());

        let rows = snapshot.outline_rows();
        let names: Vec<&str> = rows
            .iter()
            .map(|(_, symbol)| symbol.name.as_str())
            .collect();
        assert!(names.contains(&"demo"), "C++ 大纲缺 namespace: {names:?}");
        assert!(names.contains(&"Greeter"), "C++ 大纲缺 class: {names:?}");
        assert!(names.contains(&"greet"), "C++ 大纲缺方法: {names:?}");
        assert!(names.contains(&"twice"), "C++ 大纲缺函数: {names:?}");
        assert!(
            rows.iter()
                .any(|(depth, symbol)| *depth >= 1 && symbol.name == "Greeter"),
            "class 应嵌在 namespace 下: {rows:?}"
        );
        assert!(
            snapshot
                .folds
                .iter()
                .any(|fold| fold.end_line > fold.start_line)
        );
    }

    #[test]
    fn unsupported_language_reports_an_error_and_supports_is_explicit() {
        assert!(SyntaxEngine::supports("rust"));
        assert!(SyntaxEngine::supports("c"));
        assert!(SyntaxEngine::supports("cpp"));
        assert!(!SyntaxEngine::supports("text"));
        assert!(matches!(
            SyntaxEngine::parse("text", "hello"),
            Err(SyntaxError::UnsupportedLanguage(_))
        ));
    }

    #[test]
    fn empty_and_broken_files_still_produce_a_snapshot() {
        let empty = SyntaxEngine::parse("rust", "").expect("空文件可解析");
        assert!(empty.highlights.is_empty());
        assert!(empty.folds.is_empty());
        assert!(empty.outline.is_empty());
        assert!(!empty.has_error);

        let broken = SyntaxEngine::parse("rust", "fn main( {\n    let x = ;\n").expect("错误恢复");
        assert!(broken.has_error, "残缺代码应标 has_error");
    }

    #[test]
    fn outline_selection_columns_use_utf16_units() {
        let source = "// 中文注释\nfn 名字() {}\n";
        let snapshot = SyntaxEngine::parse("rust", source).expect("解析含中文 Rust");
        let symbol = snapshot
            .outline
            .iter()
            .find(|symbol| symbol.name == "名字")
            .expect("应以 UTF-8 读出中文标识符");
        assert_eq!(symbol.selection_range.start.line, 1);
        assert_eq!(symbol.selection_range.start.character, 3);
        assert_eq!(symbol.selection_range.end.character, 5);
    }
}
