//! `lsp_types` ↔ 平台中性类型的转换层；所有 LSP 类型依赖都关在 `language::lsp` 内部。

use std::path::{Path, PathBuf};
use std::str::FromStr;

use lsp_types as lsp;
use url::Url;

use crate::language::types::{
    CodeAction, CompletionItem, CompletionKind, Diagnostic, DiagnosticSeverity, DocumentSymbol,
    Hover, LanguageError, LineColumn, Location, OutlineKind, TextEdit, TextRange, WorkspaceSymbol,
};

pub fn path_to_file_uri(path: &Path) -> Option<String> {
    let url = Url::from_file_path(path).ok()?;
    Some(url.to_string())
}

pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let url = Url::parse(uri).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}

fn uri_to_path(uri: &lsp::Uri) -> Option<PathBuf> {
    file_uri_to_path(uri.as_str())
}

fn path_to_uri(path: &Path) -> Result<lsp::Uri, LanguageError> {
    let text = path_to_file_uri(path).ok_or_else(|| {
        LanguageError::Protocol(format!("无法把路径转换为 file URI: {}", path.display()))
    })?;
    lsp::Uri::from_str(&text)
        .map_err(|err| LanguageError::Protocol(format!("file URI 非法 {text}: {err}")))
}

pub fn to_lsp_position(position: LineColumn) -> lsp::Position {
    lsp::Position {
        line: position.line,
        character: position.character,
    }
}

pub fn from_lsp_position(position: lsp::Position) -> LineColumn {
    LineColumn::new(position.line, position.character)
}

pub fn to_lsp_range(range: TextRange) -> lsp::Range {
    lsp::Range {
        start: to_lsp_position(range.start),
        end: to_lsp_position(range.end),
    }
}

pub fn from_lsp_range(range: lsp::Range) -> TextRange {
    TextRange::new(from_lsp_position(range.start), from_lsp_position(range.end))
}

pub fn diagnostics_from_lsp(
    params: lsp::PublishDiagnosticsParams,
) -> Option<(PathBuf, Option<i64>, Vec<Diagnostic>)> {
    let path = uri_to_path(&params.uri)?;
    let version = params.version.map(i64::from);
    let diagnostics = params
        .diagnostics
        .into_iter()
        .map(|diagnostic| Diagnostic {
            range: from_lsp_range(diagnostic.range),
            severity: match diagnostic.severity {
                Some(lsp::DiagnosticSeverity::ERROR) => DiagnosticSeverity::Error,
                Some(lsp::DiagnosticSeverity::WARNING) => DiagnosticSeverity::Warning,
                Some(lsp::DiagnosticSeverity::INFORMATION) => DiagnosticSeverity::Information,
                Some(lsp::DiagnosticSeverity::HINT) => DiagnosticSeverity::Hint,
                _ => DiagnosticSeverity::Error,
            },
            message: diagnostic.message,
            source: diagnostic.source,
            code: diagnostic.code.map(|code| match code {
                lsp::NumberOrString::Number(value) => value.to_string(),
                lsp::NumberOrString::String(value) => value,
            }),
        })
        .collect();
    Some((path, version, diagnostics))
}

fn documentation_text(documentation: lsp::Documentation) -> String {
    match documentation {
        lsp::Documentation::String(text) => text,
        lsp::Documentation::MarkupContent(markup) => markup.value,
    }
}

fn completion_kind(kind: Option<lsp::CompletionItemKind>) -> CompletionKind {
    match kind {
        Some(lsp::CompletionItemKind::TEXT) => CompletionKind::Text,
        Some(lsp::CompletionItemKind::METHOD) => CompletionKind::Method,
        Some(lsp::CompletionItemKind::FUNCTION) => CompletionKind::Function,
        Some(lsp::CompletionItemKind::CONSTRUCTOR) => CompletionKind::Constructor,
        Some(lsp::CompletionItemKind::FIELD) => CompletionKind::Field,
        Some(lsp::CompletionItemKind::VARIABLE) => CompletionKind::Variable,
        Some(lsp::CompletionItemKind::CLASS) => CompletionKind::Class,
        Some(lsp::CompletionItemKind::INTERFACE) => CompletionKind::Interface,
        Some(lsp::CompletionItemKind::MODULE) => CompletionKind::Module,
        Some(lsp::CompletionItemKind::PROPERTY) => CompletionKind::Property,
        Some(lsp::CompletionItemKind::KEYWORD) => CompletionKind::Keyword,
        Some(lsp::CompletionItemKind::SNIPPET) => CompletionKind::Snippet,
        Some(lsp::CompletionItemKind::ENUM) => CompletionKind::Enum,
        Some(lsp::CompletionItemKind::CONSTANT) => CompletionKind::Constant,
        Some(lsp::CompletionItemKind::STRUCT) => CompletionKind::Struct,
        Some(lsp::CompletionItemKind::OPERATOR) => CompletionKind::Operator,
        Some(lsp::CompletionItemKind::TYPE_PARAMETER) => CompletionKind::TypeParameter,
        _ => CompletionKind::Other,
    }
}

pub fn completion_from_lsp(response: Option<lsp::CompletionResponse>) -> Vec<CompletionItem> {
    let items = match response {
        Some(lsp::CompletionResponse::Array(items)) => items,
        Some(lsp::CompletionResponse::List(list)) => list.items,
        None => Vec::new(),
    };
    items
        .into_iter()
        .map(|item| {
            let replace = item.text_edit.as_ref().map(|edit| match edit {
                lsp::CompletionTextEdit::Edit(edit) => from_lsp_range(edit.range),
                lsp::CompletionTextEdit::InsertAndReplace(edit) => from_lsp_range(edit.replace),
            });
            let insert_text = item
                .text_edit
                .as_ref()
                .map(|edit| match edit {
                    lsp::CompletionTextEdit::Edit(edit) => edit.new_text.clone(),
                    lsp::CompletionTextEdit::InsertAndReplace(edit) => edit.new_text.clone(),
                })
                .or(item.insert_text)
                .unwrap_or_else(|| item.label.clone());
            CompletionItem {
                label: item.label,
                detail: item.detail,
                documentation: item.documentation.map(documentation_text),
                kind: completion_kind(item.kind),
                insert_text,
                replace,
                sort_text: item.sort_text,
                filter_text: item.filter_text,
            }
        })
        .collect()
}

fn marked_string_text(text: lsp::MarkedString) -> String {
    match text {
        lsp::MarkedString::String(text) => text,
        lsp::MarkedString::LanguageString(value) => value.value,
    }
}

pub fn hover_from_lsp(hover: Option<lsp::Hover>) -> Option<Hover> {
    let hover = hover?;
    let contents = match hover.contents {
        lsp::HoverContents::Scalar(text) => marked_string_text(text),
        lsp::HoverContents::Array(items) => items
            .into_iter()
            .map(marked_string_text)
            .collect::<Vec<_>>()
            .join("\n\n"),
        lsp::HoverContents::Markup(markup) => markup.value,
    };
    Some(Hover {
        contents,
        range: hover.range.map(from_lsp_range),
    })
}

fn location_from_lsp(location: lsp::Location) -> Option<Location> {
    Some(Location {
        path: uri_to_path(&location.uri)?,
        range: from_lsp_range(location.range),
    })
}

pub fn definition_from_lsp(response: Option<lsp::GotoDefinitionResponse>) -> Vec<Location> {
    let Some(response) = response else {
        return Vec::new();
    };
    match response {
        lsp::GotoDefinitionResponse::Scalar(location) => {
            location_from_lsp(location).into_iter().collect()
        }
        lsp::GotoDefinitionResponse::Array(locations) => locations
            .into_iter()
            .filter_map(location_from_lsp)
            .collect(),
        lsp::GotoDefinitionResponse::Link(links) => links
            .into_iter()
            .filter_map(|link| {
                Some(Location {
                    path: uri_to_path(&link.target_uri)?,
                    range: from_lsp_range(link.target_selection_range),
                })
            })
            .collect(),
    }
}

pub fn references_from_lsp(locations: Vec<lsp::Location>) -> Vec<Location> {
    locations
        .into_iter()
        .filter_map(location_from_lsp)
        .collect()
}

fn outline_kind(kind: lsp::SymbolKind) -> OutlineKind {
    match kind {
        lsp::SymbolKind::FILE => OutlineKind::File,
        lsp::SymbolKind::MODULE => OutlineKind::Module,
        lsp::SymbolKind::NAMESPACE => OutlineKind::Namespace,
        lsp::SymbolKind::PACKAGE => OutlineKind::Package,
        lsp::SymbolKind::CLASS => OutlineKind::Class,
        lsp::SymbolKind::STRUCT => OutlineKind::Struct,
        lsp::SymbolKind::ENUM => OutlineKind::Enum,
        lsp::SymbolKind::INTERFACE => OutlineKind::Interface,
        lsp::SymbolKind::FUNCTION => OutlineKind::Function,
        lsp::SymbolKind::METHOD => OutlineKind::Method,
        lsp::SymbolKind::FIELD => OutlineKind::Field,
        lsp::SymbolKind::VARIABLE => OutlineKind::Variable,
        lsp::SymbolKind::CONSTANT => OutlineKind::Constant,
        _ => OutlineKind::Other,
    }
}

fn document_symbol_from_lsp(symbol: lsp::DocumentSymbol) -> DocumentSymbol {
    DocumentSymbol {
        name: symbol.name,
        detail: symbol.detail,
        kind: outline_kind(symbol.kind),
        range: from_lsp_range(symbol.range),
        selection_range: from_lsp_range(symbol.selection_range),
        children: symbol
            .children
            .unwrap_or_default()
            .into_iter()
            .map(document_symbol_from_lsp)
            .collect(),
    }
}

pub fn document_symbols_from_lsp(
    response: Option<lsp::DocumentSymbolResponse>,
) -> Vec<DocumentSymbol> {
    match response {
        Some(lsp::DocumentSymbolResponse::Nested(symbols)) => {
            symbols.into_iter().map(document_symbol_from_lsp).collect()
        }
        Some(lsp::DocumentSymbolResponse::Flat(symbols)) => symbols
            .into_iter()
            .map(|symbol| DocumentSymbol {
                name: symbol.name,
                detail: symbol.container_name,
                kind: outline_kind(symbol.kind),
                range: from_lsp_range(symbol.location.range),
                selection_range: from_lsp_range(symbol.location.range),
                children: Vec::new(),
            })
            .collect(),
        None => Vec::new(),
    }
}

pub fn workspace_symbols_from_lsp(
    response: Option<lsp::WorkspaceSymbolResponse>,
) -> Vec<WorkspaceSymbol> {
    let Some(response) = response else {
        return Vec::new();
    };
    match response {
        lsp::WorkspaceSymbolResponse::Flat(symbols) => symbols
            .into_iter()
            .filter_map(|symbol| {
                let location = location_from_lsp(symbol.location)?;
                Some(WorkspaceSymbol {
                    name: symbol.name,
                    detail: symbol.container_name,
                    kind: outline_kind(symbol.kind),
                    location,
                })
            })
            .collect(),
        lsp::WorkspaceSymbolResponse::Nested(symbols) => symbols
            .into_iter()
            .filter_map(|symbol| {
                // 仅 Uri 的 WorkspaceLocation 需要 workspaceSymbol/resolve 才有范围；未 resolve 时跳过。
                let lsp::OneOf::Left(location) = symbol.location else {
                    return None;
                };
                let location = location_from_lsp(location)?;
                Some(WorkspaceSymbol {
                    name: symbol.name,
                    detail: symbol.container_name,
                    kind: outline_kind(symbol.kind),
                    location,
                })
            })
            .collect(),
    }
}

pub fn formatting_from_lsp(edits: Option<Vec<lsp::TextEdit>>) -> Vec<TextEdit> {
    edits
        .unwrap_or_default()
        .into_iter()
        .map(|edit| TextEdit {
            range: from_lsp_range(edit.range),
            new_text: edit.new_text,
        })
        .collect()
}

pub fn code_actions_from_lsp(
    response: Option<lsp::CodeActionResponse>,
    current_uri: &lsp::Uri,
) -> Vec<CodeAction> {
    let mut actions = Vec::new();
    for item in response.unwrap_or_default() {
        let lsp::CodeActionOrCommand::CodeAction(action) = item else {
            continue;
        };
        let mut edits = Vec::new();
        if let Some(workspace_edit) = action.edit.as_ref() {
            if let Some(changes) = &workspace_edit.changes
                && let Some(file_edits) = changes.get(current_uri)
            {
                edits.extend(file_edits.iter().map(|edit| TextEdit {
                    range: from_lsp_range(edit.range),
                    new_text: edit.new_text.clone(),
                }));
            }
            if let Some(document_changes) = &workspace_edit.document_changes {
                match document_changes {
                    lsp::DocumentChanges::Edits(edits_list) => {
                        for text_document_edit in edits_list {
                            if &text_document_edit.text_document.uri != current_uri {
                                continue;
                            }
                            for edit in &text_document_edit.edits {
                                match edit {
                                    lsp::OneOf::Left(edit) => edits.push(TextEdit {
                                        range: from_lsp_range(edit.range),
                                        new_text: edit.new_text.clone(),
                                    }),
                                    lsp::OneOf::Right(edit) => edits.push(TextEdit {
                                        range: from_lsp_range(edit.text_edit.range),
                                        new_text: edit.text_edit.new_text.clone(),
                                    }),
                                }
                            }
                        }
                    }
                    lsp::DocumentChanges::Operations(_) => {}
                }
            }
        }
        actions.push(CodeAction {
            title: action.title,
            kind: action.kind.map(|kind| kind.as_str().to_string()),
            edits,
            is_preferred: action.is_preferred.unwrap_or(false),
        });
    }
    actions
}

pub fn request_uri(path: &Path) -> Result<lsp::Uri, LanguageError> {
    path_to_uri(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uri_round_trips_paths_with_spaces_and_unicode() {
        let path = std::env::temp_dir().join("keyide lsp 目录").join("a b.rs");
        let uri = path_to_file_uri(&path).expect("URI");
        assert!(uri.starts_with("file:///"));
        let back = file_uri_to_path(&uri).expect("路径");
        assert_eq!(back, path);

        #[cfg(windows)]
        {
            let drive = PathBuf::from(r"C:\work\demo.rs");
            let uri = path_to_file_uri(&drive).expect("Windows URI");
            assert_eq!(file_uri_to_path(&uri).as_deref(), Some(drive.as_path()));
        }
        assert_eq!(file_uri_to_path("https://example.com/a"), None);
    }

    #[test]
    fn diagnostics_convert_severity_code_and_path() {
        let path = std::env::temp_dir().join("diag.rs");
        let uri = path_to_uri(&path).expect("URI");
        let params = lsp::PublishDiagnosticsParams {
            uri,
            diagnostics: vec![lsp::Diagnostic {
                range: lsp::Range::new(lsp::Position::new(2, 4), lsp::Position::new(2, 9)),
                severity: Some(lsp::DiagnosticSeverity::WARNING),
                code: Some(lsp::NumberOrString::String("unused".into())),
                code_description: None,
                source: Some("rust-analyzer".into()),
                message: "unused variable".into(),
                related_information: None,
                tags: None,
                data: None,
            }],
            version: Some(7),
        };
        let (path_out, version, diagnostics) = diagnostics_from_lsp(params).expect("转换");
        assert_eq!(path_out, path);
        assert_eq!(version, Some(7));
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].severity, DiagnosticSeverity::Warning);
        assert_eq!(diagnostics[0].code.as_deref(), Some("unused"));
        assert_eq!(diagnostics[0].range.start, LineColumn::new(2, 4));
    }

    #[test]
    #[allow(deprecated)]
    fn completion_hover_definition_and_symbols_convert_without_protocol_leak() {
        let completion = completion_from_lsp(Some(lsp::CompletionResponse::Array(vec![
            lsp::CompletionItem {
                label: "println!".into(),
                kind: Some(lsp::CompletionItemKind::FUNCTION),
                detail: Some("macro".into()),
                documentation: Some(lsp::Documentation::String("print".into())),
                insert_text: Some("println!".into()),
                ..Default::default()
            },
        ])));
        assert_eq!(completion.len(), 1);
        assert_eq!(completion[0].label, "println!");
        assert_eq!(completion[0].kind, CompletionKind::Function);
        assert_eq!(completion[0].insert_text, "println!");

        let hover = hover_from_lsp(Some(lsp::Hover {
            contents: lsp::HoverContents::Array(vec![
                lsp::MarkedString::String("fn main()".into()),
                lsp::MarkedString::String("entry point".into()),
            ]),
            range: None,
        }))
        .expect("hover");
        assert_eq!(hover.contents, "fn main()\n\nentry point");

        let target = std::env::temp_dir().join("target.rs");
        let uri = path_to_uri(&target).expect("URI");
        let links = definition_from_lsp(Some(lsp::GotoDefinitionResponse::Link(vec![
            lsp::LocationLink {
                origin_selection_range: None,
                target_uri: uri.clone(),
                target_range: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(3, 1)),
                target_selection_range: lsp::Range::new(
                    lsp::Position::new(0, 3),
                    lsp::Position::new(0, 7),
                ),
            },
        ])));
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].path, target);
        assert_eq!(links[0].range.start, LineColumn::new(0, 3));

        let symbols = document_symbols_from_lsp(Some(lsp::DocumentSymbolResponse::Nested(vec![
            lsp::DocumentSymbol {
                name: "Point".into(),
                detail: None,
                kind: lsp::SymbolKind::STRUCT,
                tags: None,
                deprecated: None,
                range: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(4, 1)),
                selection_range: lsp::Range::new(
                    lsp::Position::new(0, 7),
                    lsp::Position::new(0, 12),
                ),
                children: Some(vec![lsp::DocumentSymbol {
                    name: "x".into(),
                    detail: Some("i32".into()),
                    kind: lsp::SymbolKind::FIELD,
                    tags: None,
                    deprecated: None,
                    range: lsp::Range::new(lsp::Position::new(1, 4), lsp::Position::new(1, 10)),
                    selection_range: lsp::Range::new(
                        lsp::Position::new(1, 4),
                        lsp::Position::new(1, 5),
                    ),
                    children: None,
                }]),
            },
        ])));
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].kind, OutlineKind::Struct);
        assert_eq!(symbols[0].children[0].name, "x");
        assert_eq!(symbols[0].children[0].kind, OutlineKind::Field);
    }

    #[test]
    fn workspace_symbols_convert_nested_locations_and_skip_unresolved_uri_only() {
        let path = std::env::temp_dir().join("workspace-symbol.rs");
        let uri = path_to_uri(&path).expect("URI");
        let resolved = lsp::WorkspaceSymbol {
            name: "Resolved".into(),
            kind: lsp::SymbolKind::STRUCT,
            tags: None,
            container_name: Some("crate".into()),
            location: lsp::OneOf::Left(lsp::Location {
                uri: uri.clone(),
                range: lsp::Range::new(lsp::Position::new(1, 2), lsp::Position::new(1, 10)),
            }),
            data: None,
        };
        let unresolved = lsp::WorkspaceSymbol {
            name: "Unresolved".into(),
            kind: lsp::SymbolKind::FUNCTION,
            tags: None,
            container_name: None,
            location: lsp::OneOf::Right(lsp::WorkspaceLocation { uri }),
            data: None,
        };
        let symbols = workspace_symbols_from_lsp(Some(lsp::WorkspaceSymbolResponse::Nested(vec![
            resolved, unresolved,
        ])));
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].name, "Resolved");
        assert_eq!(symbols[0].detail.as_deref(), Some("crate"));
        assert_eq!(symbols[0].kind, OutlineKind::Struct);
        assert_eq!(symbols[0].location.path, path);
        assert_eq!(symbols[0].location.range.start, LineColumn::new(1, 2));
        assert!(workspace_symbols_from_lsp(None).is_empty());
    }

    #[test]
    #[allow(clippy::mutable_key_type)]
    fn formatting_and_code_action_edits_keep_current_document_only() {
        let path = std::env::temp_dir().join("edit.rs");
        let uri = path_to_uri(&path).expect("URI");
        let edits = formatting_from_lsp(Some(vec![lsp::TextEdit {
            range: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(1, 0)),
            new_text: "fn main() {}\n".into(),
        }]));
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].new_text, "fn main() {}\n");

        let mut changes = std::collections::HashMap::new();
        changes.insert(
            uri.clone(),
            vec![lsp::TextEdit {
                range: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 3)),
                new_text: "pub".into(),
            }],
        );
        let other_uri = path_to_uri(&std::env::temp_dir().join("other.rs")).unwrap();
        changes.insert(other_uri, vec![]);
        let response: lsp::CodeActionResponse =
            vec![lsp::CodeActionOrCommand::CodeAction(lsp::CodeAction {
                title: "make public".into(),
                kind: Some(lsp::CodeActionKind::REFACTOR),
                diagnostics: None,
                edit: Some(lsp::WorkspaceEdit {
                    changes: Some(changes),
                    document_changes: None,
                    change_annotations: None,
                }),
                command: None,
                is_preferred: Some(true),
                disabled: None,
                data: None,
            })];
        let actions = code_actions_from_lsp(Some(response), &uri);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].title, "make public");
        assert!(actions[0].is_preferred);
        assert_eq!(actions[0].edits.len(), 1);
        assert_eq!(actions[0].edits[0].new_text, "pub");
    }
}
