//! LSP `initialize` 能力协商 → 平台中性 [`LanguageCapabilities`]。

use lsp_types as lsp;
use serde_json::Value;

use crate::language::types::{LanguageCapabilities, TextDocumentSyncKind};

pub(super) fn capabilities_from_initialize(result: &Value) -> LanguageCapabilities {
    let Ok(initialize) = serde_json::from_value::<lsp::InitializeResult>(result.clone()) else {
        return LanguageCapabilities::default();
    };
    LevelCapabilities(initialize.capabilities).into()
}

fn one_of_enabled<T>(value: Option<lsp::OneOf<bool, T>>) -> bool {
    match value {
        Some(lsp::OneOf::Left(flag)) => flag,
        Some(lsp::OneOf::Right(_)) => true,
        None => false,
    }
}

struct LevelCapabilities(lsp::ServerCapabilities);

impl From<LevelCapabilities> for LanguageCapabilities {
    fn from(LevelCapabilities(caps): LevelCapabilities) -> Self {
        LanguageCapabilities {
            diagnostics: true,
            completion: caps.completion_provider.is_some(),
            hover: caps
                .hover_provider
                .is_some_and(|value| !matches!(value, lsp::HoverProviderCapability::Simple(false))),
            definition: one_of_enabled(caps.definition_provider),
            references: one_of_enabled(caps.references_provider),
            document_symbols: one_of_enabled(caps.document_symbol_provider),
            workspace_symbols: one_of_enabled(caps.workspace_symbol_provider),
            formatting: one_of_enabled(caps.document_formatting_provider),
            code_actions: match caps.code_action_provider {
                Some(lsp::CodeActionProviderCapability::Simple(flag)) => flag,
                Some(lsp::CodeActionProviderCapability::Options(_)) => true,
                _ => false,
            },
            rename: one_of_enabled(caps.rename_provider),
            sync_kind: match caps.text_document_sync {
                Some(lsp::TextDocumentSyncCapability::Kind(kind)) => match kind {
                    lsp::TextDocumentSyncKind::INCREMENTAL => TextDocumentSyncKind::Incremental,
                    lsp::TextDocumentSyncKind::NONE => TextDocumentSyncKind::None,
                    _ => TextDocumentSyncKind::Full,
                },
                Some(lsp::TextDocumentSyncCapability::Options(options)) => match options.change {
                    Some(lsp::TextDocumentSyncKind::INCREMENTAL) => {
                        TextDocumentSyncKind::Incremental
                    }
                    Some(lsp::TextDocumentSyncKind::NONE) => TextDocumentSyncKind::None,
                    _ => TextDocumentSyncKind::Full,
                },
                None => TextDocumentSyncKind::Full,
            },
        }
    }
}
