//! LSP `initialize` 能力协商 → 平台中性 [`LanguageCapabilities`] 与语义 token 图例。

use lsp_types as lsp;
use serde_json::Value;

use crate::language::types::{LanguageCapabilities, SemanticTokensLegend, TextDocumentSyncKind};

pub(super) struct NegotiatedCapabilities {
    pub capabilities: LanguageCapabilities,
    pub semantic_tokens_legend: Option<SemanticTokensLegend>,
}

pub(super) fn negotiate_capabilities(result: &Value) -> NegotiatedCapabilities {
    let Ok(initialize) = serde_json::from_value::<lsp::InitializeResult>(result.clone()) else {
        return NegotiatedCapabilities {
            capabilities: LanguageCapabilities::default(),
            semantic_tokens_legend: None,
        };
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

fn neutral_legend(legend: lsp::SemanticTokensLegend) -> SemanticTokensLegend {
    SemanticTokensLegend {
        token_types: legend
            .token_types
            .into_iter()
            .map(|kind| kind.as_str().to_string())
            .collect(),
        token_modifiers: legend
            .token_modifiers
            .into_iter()
            .map(|modifier| modifier.as_str().to_string())
            .collect(),
    }
}

struct LevelCapabilities(lsp::ServerCapabilities);

impl From<LevelCapabilities> for NegotiatedCapabilities {
    fn from(LevelCapabilities(caps): LevelCapabilities) -> Self {
        let (rename, rename_prepare) = match caps.rename_provider {
            Some(lsp::OneOf::Left(flag)) => (flag, false),
            Some(lsp::OneOf::Right(options)) => (true, options.prepare_provider.unwrap_or(false)),
            None => (false, false),
        };
        let semantic_tokens_legend = match caps.semantic_tokens_provider {
            Some(lsp::SemanticTokensServerCapabilities::SemanticTokensOptions(options)) => {
                Some(neutral_legend(options.legend))
            }
            Some(lsp::SemanticTokensServerCapabilities::SemanticTokensRegistrationOptions(
                options,
            )) => Some(neutral_legend(options.semantic_tokens_options.legend)),
            None => None,
        };
        let completion_resolve = caps
            .completion_provider
            .as_ref()
            .and_then(|provider| provider.resolve_provider)
            .unwrap_or(false);
        let capabilities = LanguageCapabilities {
            diagnostics: true,
            pull_diagnostics: caps.diagnostic_provider.is_some(),
            completion: caps.completion_provider.is_some(),
            completion_resolve,
            hover: caps
                .hover_provider
                .is_some_and(|value| !matches!(value, lsp::HoverProviderCapability::Simple(false))),
            definition: one_of_enabled(caps.definition_provider),
            references: one_of_enabled(caps.references_provider),
            document_symbols: one_of_enabled(caps.document_symbol_provider),
            workspace_symbols: one_of_enabled(caps.workspace_symbol_provider),
            document_highlights: one_of_enabled(caps.document_highlight_provider),
            formatting: one_of_enabled(caps.document_formatting_provider),
            code_actions: match caps.code_action_provider {
                Some(lsp::CodeActionProviderCapability::Simple(flag)) => flag,
                Some(lsp::CodeActionProviderCapability::Options(_)) => true,
                _ => false,
            },
            rename,
            rename_prepare,
            signature_help: caps.signature_help_provider.is_some(),
            inlay_hints: one_of_enabled(caps.inlay_hint_provider),
            semantic_tokens: semantic_tokens_legend.is_some(),
            workspace_folders: caps
                .workspace
                .as_ref()
                .and_then(|workspace| workspace.workspace_folders.as_ref())
                .and_then(|folders| folders.supported)
                .unwrap_or(false),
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
        };
        Self {
            capabilities,
            semantic_tokens_legend,
        }
    }
}
