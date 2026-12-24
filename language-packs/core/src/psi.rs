//! 产品 Tree-sitter PSI provider（PSI-1，参考 IntelliJ `ParserDefinition` + PSI 构建器）：
//! 复用平台中性 PSI arena 契约，把 Tree-sitter CST 映射为中性 `PsiFile`（节点/符号/
//! 语法诊断）并同时产出旧 `SyntaxSnapshot` 兼容桥；grammar/query 只留在产品层。

use std::sync::Arc;

use keyide_platform::language::inspections::{InspectionLevel, InspectionRule, RuleState};
use keyide_platform::language::{
    DocumentSymbol, LineColumn, PsiByteRange, PsiContribution, PsiDiagnostic, PsiError, PsiFile,
    PsiInjectionProvider, PsiLanguageProvider, PsiLocalDefinition, PsiLocalReference, PsiNode,
    PsiNodeId, PsiParseInput, PsiParseOutcome, PsiReferenceProvider, PsiRenameProvider,
    PsiResolveProvider, PsiScope, PsiSeverity, PsiStub, PsiStubProvider, PsiStubTree, PsiSymbol,
    PsiSymbolProvider, TextRange,
};
use keyide_platform::tasks::CancelToken;
use tree_sitter::{Node, Query, QueryCursor, StreamingIterator};

use keyide_platform::language::line_column_to_byte_offset;

use crate::syntax::{BuiltinGrammar, outline_from_tree, parse_tree, snapshot_from_tree};

/// provider/query/映射 revision：query 或映射变化时递增，PSI 缓存自动失效。
const TREE_SITTER_PSI_REVISION: u64 = 1;
const MAX_PSI_DIAGNOSTICS: usize = 64;
const SYNTAX_ERROR: &str = "psi.syntax.error";
const SYNTAX_MISSING: &str = "psi.syntax.missing";
const SYNTAX_RULES: &[InspectionRule] = &[
    InspectionRule {
        code: SYNTAX_ERROR,
        group: "语法",
        name: "语法错误",
        description: "报告解析器无法按当前语言语法识别的文本。",
        default_state: RuleState {
            enabled: true,
            level: InspectionLevel::Error,
        },
    },
    InspectionRule {
        code: SYNTAX_MISSING,
        group: "语法",
        name: "缺少语法节点",
        description: "报告解析器为完成语法树而补入的必需节点。",
        default_state: RuleState {
            enabled: true,
            level: InspectionLevel::Error,
        },
    },
];

const RUST_LOCALS_QUERY: &str = include_str!("psi/queries/rust.locals.scm");
const C_LOCALS_QUERY: &str = include_str!("psi/queries/c.locals.scm");
const CPP_LOCALS_QUERY: &str = concat!(
    include_str!("psi/queries/c.locals.scm"),
    "\n",
    include_str!("psi/queries/cpp.locals.scm")
);

pub(crate) struct TreeSitterPsiProvider;

impl TreeSitterPsiProvider {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl PsiSymbolProvider for TreeSitterPsiProvider {}
impl PsiResolveProvider for TreeSitterPsiProvider {}
impl PsiReferenceProvider for TreeSitterPsiProvider {}
impl PsiInjectionProvider for TreeSitterPsiProvider {}

impl PsiRenameProvider for TreeSitterPsiProvider {
    fn validate_new_name(&self, new_name: &str) -> bool {
        let mut chars = new_name.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        let is_ident_start = |ch: char| ch == '_' || ch.is_alphabetic();
        let is_ident_continue = |ch: char| ch == '_' || ch.is_alphanumeric();
        is_ident_start(first) && chars.all(is_ident_continue)
    }
}

impl PsiStubProvider for TreeSitterPsiProvider {
    fn stub_tree(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<Option<PsiStubTree>, PsiError> {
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
        let outline = outline_from_tree(grammar, tree.root_node(), input.text)
            .map_err(|error| PsiError::Parse(error.to_string()))?;
        let mut stubs = Vec::new();
        collect_outline_stubs(
            &outline,
            input.text,
            input.language_id,
            None,
            None,
            &mut stubs,
        );
        Ok(Some(PsiStubTree::new(
            input.path,
            input.language_id,
            input.text,
            TREE_SITTER_PSI_REVISION,
            stubs,
        )))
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

    fn inspection_rules(&self) -> &'static [InspectionRule] {
        SYNTAX_RULES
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
        let (scopes, local_definitions, local_references) =
            collect_locals(grammar, root, input.text, &nodes, cancel)?;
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
        file.scopes = scopes;
        file.local_definitions = local_definitions;
        file.local_references = local_references;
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
    vec![
        PsiContribution::new(Arc::new(TreeSitterPsiProvider::new())),
        PsiContribution::new(Arc::new(crate::markdown_psi::MarkdownPsiProvider::new())),
    ]
}

fn build_psi_tree(root: Node<'_>, text_len: usize) -> (Vec<PsiNode>, Vec<PsiDiagnostic>, bool) {
    let mut nodes = Vec::new();
    let mut diagnostics = Vec::new();
    let has_errors = root.has_error();
    let root_id = add_psi_node(root, None, text_len, &mut nodes, &mut diagnostics);
    debug_assert_eq!(root_id, PsiNodeId::ROOT);
    (nodes, diagnostics, has_errors)
}

fn locals_query(grammar: BuiltinGrammar) -> &'static Result<Query, String> {
    static RUST: std::sync::OnceLock<Result<Query, String>> = std::sync::OnceLock::new();
    static C: std::sync::OnceLock<Result<Query, String>> = std::sync::OnceLock::new();
    static CPP: std::sync::OnceLock<Result<Query, String>> = std::sync::OnceLock::new();
    let compile = |source: &str| {
        Query::new(&grammar.language(), source).map_err(|error| format!("{error:?}"))
    };
    match grammar {
        BuiltinGrammar::Rust => RUST.get_or_init(|| compile(RUST_LOCALS_QUERY)),
        BuiltinGrammar::C => C.get_or_init(|| compile(C_LOCALS_QUERY)),
        BuiltinGrammar::Cpp => CPP.get_or_init(|| compile(CPP_LOCALS_QUERY)),
    }
}

fn normalize_local_kind(suffix: &str) -> String {
    match suffix {
        "" => "label".to_string(),
        "var" | "variable" => "variable".to_string(),
        "parameter" => "variable.parameter".to_string(),
        other => other.to_string(),
    }
}

fn scope_at(scopes: &[PsiScope], offset: usize) -> Option<u32> {
    scopes
        .iter()
        .enumerate()
        .filter(|(_, scope)| {
            offset >= scope.range.start
                && offset < scope.range.end.max(scope.range.start.saturating_add(1))
        })
        .min_by_key(|(_, scope)| scope.range.len())
        .and_then(|(index, _)| u32::try_from(index).ok())
}

fn node_id_for_range(nodes: &[PsiNode], range: PsiByteRange) -> Option<PsiNodeId> {
    nodes
        .iter()
        .find(|node| node.range == range)
        .map(|node| node.id)
}

type CollectedLocals = (
    Vec<PsiScope>,
    Vec<PsiLocalDefinition>,
    Vec<PsiLocalReference>,
);

fn collect_locals(
    grammar: BuiltinGrammar,
    root: Node<'_>,
    text: &str,
    nodes: &[PsiNode],
    cancel: &CancelToken,
) -> Result<CollectedLocals, PsiError> {
    let query = locals_query(grammar)
        .as_ref()
        .map_err(|message| PsiError::Parse(format!("locals 查询编译失败: {message}")))?;
    let capture_names = query.capture_names();
    let mut raw_scopes: Vec<PsiByteRange> = Vec::new();
    let mut raw_definitions: Vec<(String, String, PsiByteRange)> = Vec::new();
    let mut raw_references: Vec<(String, PsiByteRange)> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, root, text.as_bytes());
    while let Some(matched) = matches.next() {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        for capture in matched.captures() {
            let Some(capture_name) = capture_names.get(capture.index as usize).copied() else {
                continue;
            };
            if capture_name.starts_with('_') {
                continue;
            }
            let start = capture.node.start_byte().min(text.len());
            let end = capture.node.end_byte().min(text.len()).max(start);
            let range = PsiByteRange::new(start, end);
            if range.is_empty() {
                continue;
            }
            if capture_name == "local.scope" {
                raw_scopes.push(range);
            } else if let Some(suffix) = capture_name.strip_prefix("local.definition") {
                let Ok(name) = capture.node.utf8_text(text.as_bytes()) else {
                    continue;
                };
                let name = name.trim();
                if name.is_empty() || name.chars().any(char::is_whitespace) {
                    continue;
                }
                raw_definitions.push((
                    normalize_local_kind(suffix.trim_start_matches('.')),
                    name.to_string(),
                    range,
                ));
            } else if capture_name == "local.reference" {
                let Ok(name) = capture.node.utf8_text(text.as_bytes()) else {
                    continue;
                };
                let name = name.trim();
                if name.is_empty() || name.chars().any(char::is_whitespace) {
                    continue;
                }
                raw_references.push((name.to_string(), range));
            }
        }
    }
    raw_scopes.sort_by(|left, right| {
        left.start
            .cmp(&right.start)
            .then_with(|| right.end.cmp(&left.end))
    });
    raw_scopes.dedup();
    let mut scopes: Vec<PsiScope> = raw_scopes
        .into_iter()
        .map(|range| PsiScope {
            range,
            parent: None,
        })
        .collect();
    let parents: Vec<Option<u32>> = scopes
        .iter()
        .enumerate()
        .map(|(index, scope)| {
            scopes
                .iter()
                .enumerate()
                .filter(|(candidate, candidate_scope)| {
                    *candidate != index
                        && candidate_scope.range.len() > scope.range.len()
                        && candidate_scope.range.start <= scope.range.start
                        && candidate_scope.range.end >= scope.range.end
                })
                .min_by_key(|(candidate, candidate_scope)| {
                    (candidate_scope.range.len(), *candidate)
                })
                .and_then(|(candidate, _)| u32::try_from(candidate).ok())
        })
        .collect();
    for (scope, parent) in scopes.iter_mut().zip(parents) {
        scope.parent = parent;
    }
    let mut definitions: Vec<PsiLocalDefinition> = raw_definitions
        .into_iter()
        .map(|(kind, name, range)| PsiLocalDefinition {
            name,
            kind,
            range,
            scope: scope_at(&scopes, range.start),
            node: node_id_for_range(nodes, range),
        })
        .collect();
    definitions.sort_by(|left, right| {
        left.range
            .start
            .cmp(&right.range.start)
            .then_with(|| left.range.end.cmp(&right.range.end))
            .then_with(|| left.name.cmp(&right.name))
    });
    definitions.dedup_by(|left, right| left.name == right.name && left.range == right.range);
    let definition_ranges: std::collections::BTreeSet<(usize, usize)> = definitions
        .iter()
        .map(|definition| (definition.range.start, definition.range.end))
        .collect();
    let mut references: Vec<PsiLocalReference> = raw_references
        .into_iter()
        .filter(|(_, range)| !definition_ranges.contains(&(range.start, range.end)))
        .map(|(name, range)| PsiLocalReference {
            name,
            range,
            scope: scope_at(&scopes, range.start),
            node: node_id_for_range(nodes, range),
        })
        .collect();
    references.sort_by(|left, right| {
        left.range
            .start
            .cmp(&right.range.start)
            .then_with(|| left.range.end.cmp(&right.range.end))
            .then_with(|| left.name.cmp(&right.name))
    });
    references.dedup_by(|left, right| left.name == right.name && left.range == right.range);
    Ok((scopes, definitions, references))
}

fn collect_outline_stubs(
    outline: &[DocumentSymbol],
    text: &str,
    language_id: &str,
    container: Option<&str>,
    qualified_parent: Option<&str>,
    out: &mut Vec<PsiStub>,
) {
    for symbol in outline {
        let qualified_name = match qualified_parent {
            Some(parent) if !parent.is_empty() => format!("{parent}::{}", symbol.name),
            _ => symbol.name.clone(),
        };
        let stub = PsiStub::new(
            language_id,
            symbol.kind,
            symbol.name.clone(),
            text_range_to_bytes(symbol.range, text),
            text_range_to_bytes(symbol.selection_range, text),
        )
        .with_detail(symbol.detail.clone())
        .with_container(container.map(str::to_string))
        .with_qualified_name(Some(qualified_name.clone()));
        out.push(stub);
        collect_outline_stubs(
            &symbol.children,
            text,
            language_id,
            Some(&symbol.name),
            Some(&qualified_name),
            out,
        );
    }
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
                code: Some(SYNTAX_ERROR.to_string()),
            });
        } else if node.is_missing() {
            diagnostics.push(PsiDiagnostic {
                range,
                severity: PsiSeverity::Error,
                message: format!("缺少语法节点 {}", node.kind()),
                code: Some(SYNTAX_MISSING.to_string()),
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

    #[test]
    fn rust_locals_scopes_and_light_stub_tree_build_without_psi_arena() {
        let source = "fn compute(a: i32) -> i32 {\n    let value = a + 1;\n    {\n        let value = a + 2;\n        value\n    }\n}\n";
        let outcome =
            parse_for_test("rust", Path::new("src/calc.rs"), 1, source).expect("解析 Rust");
        let file = &outcome.file;
        assert!(!file.scopes.is_empty(), "应收集 Rust 作用域");
        assert!(
            file.local_definitions
                .iter()
                .any(|definition| definition.name == "a" && definition.kind == "variable"),
            "应包含参数定义: {:?}",
            file.local_definitions
        );
        assert!(
            file.local_definitions
                .iter()
                .filter(|definition| definition.name == "value")
                .count()
                >= 2,
            "内外层 let value 都应成为局部定义"
        );
        assert!(
            file.local_references
                .iter()
                .any(|reference| reference.name == "value"),
            "应包含局部引用"
        );

        let stub_tree = TreeSitterPsiProvider::new()
            .stub_tree(
                &PsiParseInput {
                    path: Path::new("src/calc.rs"),
                    language_id: "rust",
                    document_version: 1,
                    text: source,
                },
                &CancelToken::new(),
            )
            .expect("构建 stub 树")
            .expect("产品 provider 应支持轻量 stub");
        let compute = stub_tree
            .stubs
            .iter()
            .find(|stub| stub.name == "compute")
            .expect("compute stub");
        assert_eq!(compute.selection_range.slice(source), Some("compute"));
        assert_eq!(
            compute.qualified_name.as_deref(),
            Some("compute"),
            "顶层声明限定名应稳定"
        );
        assert!(!stub_tree.is_empty());
    }

    #[test]
    fn c_and_cpp_locals_queries_collect_parameters_and_variables() {
        let c_source = "int add(int a, int b) { int sum = a + b; return sum; }\n";
        let c = parse_for_test("c", Path::new("a.c"), 1, c_source).expect("解析 C");
        assert!(
            c.file
                .local_definitions
                .iter()
                .any(|definition| definition.name == "a")
                && c.file
                    .local_definitions
                    .iter()
                    .any(|definition| definition.name == "sum"),
            "C 局部定义: {:?}",
            c.file.local_definitions
        );
        assert!(
            c.file
                .local_references
                .iter()
                .any(|reference| reference.name == "sum")
        );

        let cpp_source = "int add_cpp(int x) { auto sum = x + 1; return sum; }\n";
        let cpp = parse_for_test("cpp", Path::new("a.cpp"), 1, cpp_source).expect("解析 C++");
        assert!(
            cpp.file
                .local_definitions
                .iter()
                .any(|definition| definition.name == "sum"),
            "C++ 局部定义: {:?}",
            cpp.file.local_definitions
        );
        assert!(
            cpp.file
                .local_definitions
                .iter()
                .any(|definition| definition.name == "x")
        );
        assert!(
            cpp.file
                .local_references
                .iter()
                .any(|reference| reference.name == "x")
        );
    }
}
