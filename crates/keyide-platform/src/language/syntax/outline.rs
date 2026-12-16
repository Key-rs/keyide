//! `TAGS_QUERY` → 嵌套 [`DocumentSymbol`] 树（Structure 大纲）。

use tree_sitter::{Node, Query, QueryCursor, StreamingIterator};

use crate::language::types::{DocumentSymbol, LineColumn, OutlineKind, TextRange};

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

pub(super) fn collect_outline(query: &Query, root: Node<'_>, text: &str) -> Vec<DocumentSymbol> {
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
    // 外层在前、同起点更长的在前；嵌套按字节区间包含关系装树。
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
