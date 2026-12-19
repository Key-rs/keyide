//! 产品 Tree-sitter PSI provider（PSI-1，参考 IntelliJ `ParserDefinition` + PSI 构建器）：
//! 复用平台中性 PSI arena 契约，把 Tree-sitter CST 映射为中性 `PsiFile`（节点/符号/
//! 语法诊断）并同时产出旧 `SyntaxSnapshot` 兼容桥；grammar/query 只留在产品层。

use std::sync::Arc;

use keyide_platform::language::{
    DocumentSymbol, LineColumn, PsiByteRange, PsiContribution, PsiDiagnostic, PsiError, PsiFile,
    PsiLanguageProvider, PsiNode, PsiNodeId, PsiParseInput, PsiParseOutcome, PsiSeverity,
    PsiSymbol, TextRange,
};
use keyide_platform::tasks::CancelToken;
use tree_sitter::Node;

use crate::language::line_column_to_byte_offset;
use crate::language::syntax::{BuiltinGrammar, parse_tree, snapshot_from_tree};

/// provider/query/映射 revision：query 或映射变化时递增，PSI 缓存自动失效。
const TREE_SITTER_PSI_REVISION: u64 = 1;
const MAX_PSI_DIAGNOSTICS: usize = 64;

pub(crate) struct TreeSitterPsiProvider;

impl TreeSitterPsiProvider {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl PsiLanguageProvider for TreeSitterPsiProvider {
    fn id(&self) -> &str {
        "keyide.tree-sitter.psi"
    }

    fn languages(&self) -> Vec<String> {
        BuiltinGrammar::all()
            .into_iter()
            .map(|grammar| grammar.language_id().to_string())
            .collect()
    }

    fn revision(&self) -> u64 {
        TREE_SITTER_PSI_REVISION
    }

    fn parse(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let grammar = BuiltinGrammar::from_language_id(input.language_id)
            .ok_or_else(|| PsiError::UnsupportedLanguage(input.language_id.to_string()))?;
        let tree =
            parse_tree(grammar, input.text).map_err(|error| PsiError::Parse(error.to_string()))?;
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let root = tree.root_node();
        let (nodes, diagnostics, has_errors) = build_psi_tree(root, input.text.len());
        let syntax = snapshot_from_tree(grammar, root, input.text)
            .map_err(|error| PsiError::Parse(error.to_string()))?;
        let mut file = PsiFile::new(
            input.path.to_path_buf(),
            input.language_id,
            input.document_version,
            TREE_SITTER_PSI_REVISION,
            input.text.len(),
            nodes[0].clone(),
            nodes,
        );
        file.symbols = collect_psi_symbols(&syntax.outline, input.text);
        file.diagnostics = diagnostics;
        file.has_errors = has_errors;
        Ok(PsiParseOutcome {
            file,
            syntax: Some(syntax),
        })
    }
}

/// 产品内置 PSI provider 贡献批次（由语言包统一流水线 owner `core` 注册，可撤回/重装）。
pub(crate) fn builtin_psi_contributions() -> Vec<PsiContribution> {
    vec![PsiContribution::new(Arc::new(TreeSitterPsiProvider::new()))]
}

fn build_psi_tree(root: Node<'_>, text_len: usize) -> (Vec<PsiNode>, Vec<PsiDiagnostic>, bool) {
    let mut nodes = Vec::new();
    let mut diagnostics = Vec::new();
    let has_errors = root.has_error();
    let root_id = add_psi_node(root, None, text_len, &mut nodes, &mut diagnostics);
    debug_assert_eq!(root_id, PsiNodeId::ROOT);
    (nodes, diagnostics, has_errors)
}

fn add_psi_node(
    node: Node<'_>,
    parent: Option<PsiNodeId>,
    text_len: usize,
    nodes: &mut Vec<PsiNode>,
    diagnostics: &mut Vec<PsiDiagnostic>,
) -> PsiNodeId {
    let id = PsiNodeId(u32::try_from(nodes.len()).unwrap_or(u32::MAX));
    let start = node.start_byte().min(text_len);
    let end = node.end_byte().min(text_len).max(start);
    let range = PsiByteRange::new(start, end);
    nodes.push(PsiNode {
        id,
        kind: node.kind().to_string(),
        parent,
        children: Vec::new(),
        range,
        named: node.is_named(),
    });
    if diagnostics.len() < MAX_PSI_DIAGNOSTICS {
        if node.is_error() {
            diagnostics.push(PsiDiagnostic {
                range,
                severity: PsiSeverity::Error,
                message: "语法错误".to_string(),
                code: Some("psi.syntax.error".to_string()),
            });
        } else if node.is_missing() {
            diagnostics.push(PsiDiagnostic {
                range,
                severity: PsiSeverity::Error,
                message: format!("缺少语法节点 {}", node.kind()),
                code: Some("psi.syntax.missing".to_string()),
            });
        }
    }
    let mut cursor = node.walk();
    let mut children = Vec::new();
    for child in node.children(&mut cursor) {
        if !(child.is_named() || child.is_error() || child.is_missing()) {
            continue;
        }
        let child_id = add_psi_node(child, Some(id), text_len, nodes, diagnostics);
        children.push(child_id);
    }
    nodes[id.index()].children = children;
    id
}

fn collect_psi_symbols(outline: &[DocumentSymbol], text: &str) -> Vec<PsiSymbol> {
    fn push_symbols(
        outline: &[DocumentSymbol],
        text: &str,
        parent: Option<u32>,
        out: &mut Vec<PsiSymbol>,
    ) {
        for symbol in outline {
            let index = u32::try_from(out.len()).unwrap_or(u32::MAX);
            out.push(PsiSymbol {
                name: symbol.name.clone(),
                kind: symbol.kind,
                range: text_range_to_bytes(symbol.range, text),
                selection_range: text_range_to_bytes(symbol.selection_range, text),
                detail: symbol.detail.clone(),
                parent,
                node: None,
            });
            push_symbols(&symbol.children, text, Some(index), out);
        }
    }
    let mut symbols = Vec::new();
    push_symbols(outline, text, None, &mut symbols);
    symbols
}

fn text_range_to_bytes(range: TextRange, text: &str) -> PsiByteRange {
    let start = line_column_to_byte_offset(
        text,
        LineColumn::new(range.start.line, range.start.character),
    );
    let end =
        line_column_to_byte_offset(text, LineColumn::new(range.end.line, range.end.character));
    PsiByteRange::new(start.min(text.len()), end.max(start).min(text.len()))
}

/// 供测试检查 provider 对单语言的直接解析结果。
#[cfg(test)]
pub(crate) fn parse_for_test(
    language_id: &str,
    path: &std::path::Path,
    version: u64,
    text: &str,
) -> Result<PsiParseOutcome, PsiError> {
    TreeSitterPsiProvider::new().parse(
        &PsiParseInput {
            path,
            language_id,
            document_version: version,
            text,
        },
        &CancelToken::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn rust_tree_sitter_provider_builds_psi_arena_symbols_and_syntax_bridge() {
        let source =
            "pub struct Point { pub x: i32 }\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
        let path = Path::new("src/lib.rs");
        let outcome = parse_for_test("rust", path, 7, source).expect("解析 Rust");
        let file = &outcome.file;
        assert_eq!(file.path, path);
        assert_eq!(file.language_id, "rust");
        assert_eq!(file.document_version, 7);
        assert_eq!(file.provider_revision, TREE_SITTER_PSI_REVISION);
        assert_eq!(file.text_len, source.len());
        assert_eq!(file.root, PsiNodeId::ROOT);
        assert!(file.nodes.len() > 3);
        assert!(file.nodes.iter().any(|node| node.kind == "function_item"));
        assert!(file.nodes.iter().any(|node| node.kind == "struct_item"));
        assert!(file.nodes.iter().all(|node| node.range.end <= source.len()));
        assert!(!file.has_errors);
        assert!(file.diagnostics.is_empty());
        assert!(file.symbols.iter().any(|symbol| symbol.name == "add"
            && symbol.kind == keyide_platform::language::OutlineKind::Function));
        assert!(file.symbols.iter().any(|symbol| symbol.name == "Point"
            && symbol.kind == keyide_platform::language::OutlineKind::Struct));
        let syntax = outcome.syntax.expect("SyntaxSnapshot 兼容桥");
        assert_eq!(syntax.language_id, "rust");
        assert!(!syntax.outline.is_empty());
        assert!(!syntax.highlights.is_empty());
        assert!(!syntax.has_error);

        // PsiElementRef 的 parent/children/text 与 findElementAt 语义。
        let file = Arc::new(file.clone());
        let element = file.root_element().expect("根元素");
        assert_eq!(element.kind(), Some("source_file"));
        assert!(element.parent().is_none());
        assert!(!element.children().is_empty());
        let add_symbol = file
            .symbols
            .iter()
            .find(|symbol| symbol.name == "add")
            .expect("add 符号");
        assert_eq!(add_symbol.selection_range.slice(source), Some("add"));
        let node_id = file
            .node_at_offset(add_symbol.selection_range.start)
            .expect("偏移定位节点");
        let node = file.node(node_id).expect("节点存在");
        assert!(node.range.contains_offset(add_symbol.selection_range.start));
    }

    #[test]
    fn c_and_cpp_provider_parse_and_recover_from_broken_syntax() {
        let c_source = "int add(int a, int b) { return a + b; }\n";
        let c = parse_for_test("c", Path::new("a.c"), 1, c_source).expect("解析 C");
        assert_eq!(c.file.language_id, "c");
        assert!(c.file.symbols.iter().any(|symbol| symbol.name == "add"));
        assert!(!c.file.has_errors);

        let cpp_source = "namespace app { struct Widget { int run() { return 1; } }; }\n";
        let cpp = parse_for_test("cpp", Path::new("a.cpp"), 2, cpp_source).expect("解析 C++");
        assert_eq!(cpp.file.language_id, "cpp");
        assert!(
            cpp.file
                .symbols
                .iter()
                .any(|symbol| symbol.name == "Widget")
        );
        assert!(!cpp.file.has_errors);

        let broken = "fn main( {\n    let x = ;\n";
        let outcome = parse_for_test("rust", Path::new("broken.rs"), 3, broken).expect("错误恢复");
        assert!(outcome.file.has_errors, "错误输入应标记 has_errors");
        assert!(!outcome.file.diagnostics.is_empty(), "应产出 PSI 语法诊断");
        assert!(outcome.file.diagnostics.iter().all(|diagnostic| {
            diagnostic.range.start <= diagnostic.range.end && diagnostic.range.end <= broken.len()
        }));
    }

    #[test]
    fn unicode_text_ranges_and_cancellation_are_bounded() {
        let source = "fn 你好(名字: &str) {\n    let 值 = 名字;\n}\n";
        let outcome =
            parse_for_test("rust", Path::new("unicode.rs"), 1, source).expect("解析 Unicode");
        for node in &outcome.file.nodes {
            assert!(node.range.start <= node.range.end);
            assert!(node.range.end <= source.len());
            assert!(
                source.is_char_boundary(node.range.start)
                    && source.is_char_boundary(node.range.end),
                "节点 {:?} 范围必须落在字符边界",
                node.kind
            );
        }
        assert!(
            outcome
                .file
                .symbols
                .iter()
                .any(|symbol| symbol.name == "你好")
        );

        let cancel = CancelToken::new();
        cancel.cancel();
        let error = TreeSitterPsiProvider::new()
            .parse(
                &PsiParseInput {
                    path: Path::new("cancelled.rs"),
                    language_id: "rust",
                    document_version: 1,
                    text: "fn main() {}\n",
                },
                &cancel,
            )
            .expect_err("取消令牌应短路解析");
        assert_eq!(error, PsiError::Cancelled);
        assert!(matches!(
            parse_for_test("unknown", Path::new("x.unknown"), 1, "x"),
            Err(PsiError::UnsupportedLanguage(_))
        ));
    }
}
