//! 产品内置 Tree-sitter 语法包：Rust / C / C++ grammar、query、折叠与大纲。
//!
//! 这些语言定义属于产品/语言插件层；平台只保留中性 `SyntaxRegistry` 服务契约，
//! 产品装配经统一贡献流水线（owner `PluginId("core")`）注册，可撤回/重装。

use std::cmp::Reverse;
use std::sync::{Arc, OnceLock};

use keyide_platform::contribution::SyntaxContribution;
use keyide_platform::language::{
    DocumentSymbol, FoldRange, LineColumn, OutlineKind, SyntaxEngine, SyntaxError, SyntaxLanguage,
    SyntaxSnapshot, SyntaxSpan, TextRange,
};
use tree_sitter::{Node, Parser, Query, QueryCursor, StreamingIterator};

struct QuerySet {
    highlights: Query,
    tags: Query,
}

impl QuerySet {
    fn compile(
        language: tree_sitter::Language,
        highlights: &str,
        tags: &str,
    ) -> Result<Self, String> {
        let highlights =
            Query::new(&language, highlights).map_err(|err| format!("highlights: {err:?}"))?;
        let tags = Query::new(&language, tags).map_err(|err| format!("tags: {err:?}"))?;
        Ok(Self { highlights, tags })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum BuiltinGrammar {
    Rust,
    C,
    Cpp,
}

impl BuiltinGrammar {
    pub(crate) fn all() -> [Self; 3] {
        [Self::Rust, Self::C, Self::Cpp]
    }

    pub(crate) fn from_language_id(language_id: &str) -> Option<Self> {
        match language_id.trim() {
            "rust" => Some(Self::Rust),
            "c" => Some(Self::C),
            "cpp" => Some(Self::Cpp),
            _ => None,
        }
    }

    pub(crate) fn language_id(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::C => "c",
            Self::Cpp => "cpp",
        }
    }

    pub(crate) fn language(self) -> tree_sitter::Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::C => tree_sitter_c::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
        }
    }

    fn query_set(self) -> &'static Result<QuerySet, String> {
        static RUST: OnceLock<Result<QuerySet, String>> = OnceLock::new();
        static C: OnceLock<Result<QuerySet, String>> = OnceLock::new();
        static CPP: OnceLock<Result<QuerySet, String>> = OnceLock::new();
        match self {
            Self::Rust => RUST.get_or_init(|| {
                let tags = format!(
                    "{}\n(const_item name: (identifier) @name) @definition.constant\n(static_item name: (identifier) @name) @definition.variable",
                    tree_sitter_rust::TAGS_QUERY
                );
                QuerySet::compile(
                    tree_sitter_rust::LANGUAGE.into(),
                    tree_sitter_rust::HIGHLIGHTS_QUERY,
                    &tags,
                )
            }),
            Self::C => C.get_or_init(|| {
                QuerySet::compile(
                    tree_sitter_c::LANGUAGE.into(),
                    tree_sitter_c::HIGHLIGHT_QUERY,
                    tree_sitter_c::TAGS_QUERY,
                )
            }),
            Self::Cpp => CPP.get_or_init(|| {
                let highlights = format!(
                    "{}\n{}",
                    tree_sitter_c::HIGHLIGHT_QUERY,
                    tree_sitter_cpp::HIGHLIGHT_QUERY
                );
                let tags = format!(
                    "{}\n(namespace_definition name: (namespace_identifier) @name) @definition.namespace",
                    tree_sitter_cpp::TAGS_QUERY
                );
                QuerySet::compile(tree_sitter_cpp::LANGUAGE.into(), &highlights, &tags)
            }),
        }
    }

    fn foldable_kind(self, kind: &str) -> bool {
        match self {
            Self::Rust => matches!(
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
            Self::C | Self::Cpp => matches!(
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
        }
    }
}

struct TreeSitterSyntax {
    grammar: BuiltinGrammar,
}

impl SyntaxLanguage for TreeSitterSyntax {
    fn parse(&self, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
        let tree = parse_tree(self.grammar, text)?;
        snapshot_from_tree(self.grammar, tree.root_node(), text)
    }
}

pub(crate) fn parse_tree(
    grammar: BuiltinGrammar,
    text: &str,
) -> Result<tree_sitter::Tree, SyntaxError> {
    let language = grammar.language();
    let mut parser = Parser::new();
    parser
        .set_language(&language)
        .map_err(|err| SyntaxError::Parse(err.to_string()))?;
    parser
        .parse(text, None)
        .ok_or_else(|| SyntaxError::Parse("parser 返回空语法树".into()))
}

pub(crate) fn snapshot_from_tree(
    grammar: BuiltinGrammar,
    root: Node<'_>,
    text: &str,
) -> Result<SyntaxSnapshot, SyntaxError> {
    let query_set = grammar
        .query_set()
        .as_ref()
        .map_err(|message| SyntaxError::Parse(format!("查询编译失败: {message}")))?;
    Ok(SyntaxSnapshot {
        language_id: grammar.language_id().to_string(),
        highlights: collect_highlights(&query_set.highlights, root, text),
        folds: collect_folds(grammar, root),
        outline: collect_outline(&query_set.tags, root, text),
        has_error: root.has_error(),
    })
}

/// 只运行 tags 查询产出文档符号大纲（PSI-2 `LightStubBuilder` 复用；不构建高亮/折叠/PSI arena）。
pub(crate) fn outline_from_tree(
    grammar: BuiltinGrammar,
    root: Node<'_>,
    text: &str,
) -> Result<Vec<DocumentSymbol>, SyntaxError> {
    let query_set = grammar
        .query_set()
        .as_ref()
        .map_err(|message| SyntaxError::Parse(format!("查询编译失败: {message}")))?;
    Ok(collect_outline(&query_set.tags, root, text))
}

/// 产品内置语法贡献批次：由贡献流水线 `SyntaxSink` 写入 Application 的 `SyntaxRegistry`
/// （owner 为产品语言包 `PluginId("core")`），支持按 owner 清理与重装。
pub fn builtin_syntax_contributions() -> Vec<SyntaxContribution> {
    [BuiltinGrammar::Rust, BuiltinGrammar::C, BuiltinGrammar::Cpp]
        .into_iter()
        .map(|grammar| {
            SyntaxContribution::new(
                grammar.language_id(),
                Arc::new(TreeSitterSyntax { grammar }),
            )
        })
        .collect()
}

/// 兼容旧调用的进程级静态注册（仅语法单测/旧嵌入使用）；产品装配走
/// [`builtin_syntax_contributions`] + Application `SyntaxRegistry`。
#[allow(dead_code)] // 兼容旧语法单测/嵌入；生产装配走 Application SyntaxRegistry
pub fn install_builtin_grammars() {
    for grammar in [BuiltinGrammar::Rust, BuiltinGrammar::C, BuiltinGrammar::Cpp] {
        SyntaxEngine::register_grammar(
            grammar.language_id(),
            Arc::new(TreeSitterSyntax { grammar }),
        );
    }
}

struct CaptureSpan {
    range: std::ops::Range<usize>,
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

fn collect_folds(grammar: BuiltinGrammar, root: Node<'_>) -> Vec<FoldRange> {
    let mut best_by_start: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if grammar.foldable_kind(node.kind()) {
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

struct RawSymbol {
    name: String,
    kind: OutlineKind,
    start_byte: usize,
    end_byte: usize,
    selection: TextRange,
    range: TextRange,
}

fn outline_kind_from_tag(definition_kind: &str, node_kind: &str) -> OutlineKind {
    let node = node_kind.to_ascii_lowercase();
    if node.contains("enum") {
        return OutlineKind::Enum;
    }
    if node.contains("trait") || node.contains("interface") {
        return OutlineKind::Interface;
    }
    if node.contains("namespace") {
        return OutlineKind::Namespace;
    }
    if node.contains("module") || node.contains("mod_item") {
        return OutlineKind::Module;
    }
    if node.contains("macro") {
        return OutlineKind::Macro;
    }
    if node.contains("class") && !definition_kind.contains("class_") {
        return OutlineKind::Class;
    }
    if node.contains("struct") || node.contains("union") {
        return OutlineKind::Struct;
    }
    match definition_kind {
        "function" => OutlineKind::Function,
        "method" => OutlineKind::Method,
        "class" => OutlineKind::Class,
        "interface" => OutlineKind::Interface,
        "module" => OutlineKind::Module,
        "macro" => OutlineKind::Macro,
        "type" => OutlineKind::Type,
        "constant" => OutlineKind::Constant,
        "variable" => OutlineKind::Variable,
        "namespace" => OutlineKind::Namespace,
        _ => OutlineKind::Other,
    }
}

fn byte_offset_to_line_column(text: &str, offset: usize) -> LineColumn {
    let offset = offset.min(text.len());
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let character = text[line_start..offset]
        .chars()
        .map(|ch| ch.len_utf16() as u32)
        .sum();
    LineColumn::new(line, character)
}

fn text_range(text: &str, start_byte: usize, end_byte: usize) -> TextRange {
    TextRange::new(
        byte_offset_to_line_column(text, start_byte),
        byte_offset_to_line_column(text, end_byte),
    )
}

fn collect_outline(query: &Query, root: Node<'_>, text: &str) -> Vec<DocumentSymbol> {
    let names = query.capture_names();
    let mut raw: Vec<RawSymbol> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, root, text.as_bytes());
    while let Some(m) = matches.next() {
        let mut definition: Option<(Node<'_>, &str)> = None;
        let mut name_node: Option<Node<'_>> = None;
        for capture in m.captures() {
            let Some(name) = names.get(capture.index as usize).copied() else {
                continue;
            };
            if let Some(kind) = name.strip_prefix("definition.") {
                definition = Some((capture.node, kind));
            } else if name == "name" {
                name_node = Some(capture.node);
            }
        }
        let (Some((definition_node, tag_kind)), Some(name_node)) = (definition, name_node) else {
            continue;
        };
        let Ok(symbol_name) = name_node.utf8_text(text.as_bytes()) else {
            continue;
        };
        if symbol_name.is_empty() {
            continue;
        }
        let kind = outline_kind_from_tag(tag_kind, definition_node.kind());
        let selection = text_range(text, name_node.start_byte(), name_node.end_byte());
        let range = text_range(
            text,
            definition_node.start_byte(),
            definition_node.end_byte(),
        );
        raw.push(RawSymbol {
            name: symbol_name.to_string(),
            kind,
            start_byte: definition_node.start_byte(),
            end_byte: definition_node.end_byte(),
            selection,
            range,
        });
    }
    raw.sort_by(|a, b| {
        a.start_byte
            .cmp(&b.start_byte)
            .then_with(|| b.end_byte.cmp(&a.end_byte))
    });
    raw.dedup_by(|a, b| {
        a.start_byte == b.start_byte && a.end_byte == b.end_byte && a.name == b.name
    });
    let mut index = 0usize;
    build_symbols(&raw, &mut index, None)
}

fn build_symbols(
    raw: &[RawSymbol],
    index: &mut usize,
    parent_end: Option<usize>,
) -> Vec<DocumentSymbol> {
    let mut symbols = Vec::new();
    while *index < raw.len() {
        let item = &raw[*index];
        if let Some(parent_end) = parent_end
            && item.end_byte > parent_end
        {
            break;
        }
        *index += 1;
        let children = build_symbols(raw, index, Some(item.end_byte));
        symbols.push(DocumentSymbol {
            name: item.name.clone(),
            detail: None,
            kind: item.kind,
            range: item.range,
            selection_range: item.selection,
            children,
        });
    }
    symbols
}
