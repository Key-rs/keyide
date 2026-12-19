//! gpui-kit 语言 provider seam 的产品适配器：把平台中性 `LanguageService` 结果翻成
//! gpui-kit 认识的 `lsp_types` 值；LSP 协议类型只在这一层与 `gpui-kit` 的 provider trait 边界出现。

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;

use anyhow::anyhow;
use gpui_kit::component::highlighter::{
    Diagnostic as EditorDiagnostic, DiagnosticSeverity as EditorDiagnosticSeverity,
};
use gpui_kit::component::input::{
    CodeActionProvider, CompletionProvider, DefinitionProvider,
    DocumentRangeSemanticTokensProvider, EditorState, HoverProvider, InlayHintProvider, Rope,
};
use gpui_kit::{App, AppContext, Entity, Task, WeakEntity, Window};
use keyide_platform::language::{
    CodeAction as PlatformCodeAction, CompletionContext, CompletionItem, CompletionKind,
    Diagnostic as PlatformDiagnostic, DiagnosticSeverity, InlayHint as PlatformInlayHint,
    InlayHintKind as PlatformInlayHintKind, LanguageService, LineColumn, Location, PsiService,
    PsiTarget, SemanticToken, SemanticTokensLegend, TextRange,
};
use keyide_platform::tasks::CancelToken;
use lsp_types as lsp;

use crate::editor_session::EditorSession;

fn neutral_position(rope: &Rope, offset: usize) -> LineColumn {
    crate::language::byte_offset_to_line_column(&rope.to_string(), offset)
}

fn lsp_position(position: LineColumn) -> lsp::Position {
    lsp::Position {
        line: position.line,
        character: position.character,
    }
}

fn lsp_range(range: TextRange) -> lsp::Range {
    lsp::Range {
        start: lsp_position(range.start),
        end: lsp_position(range.end),
    }
}

fn completion_kind(kind: CompletionKind) -> lsp::CompletionItemKind {
    match kind {
        CompletionKind::Text => lsp::CompletionItemKind::TEXT,
        CompletionKind::Method => lsp::CompletionItemKind::METHOD,
        CompletionKind::Function => lsp::CompletionItemKind::FUNCTION,
        CompletionKind::Constructor => lsp::CompletionItemKind::CONSTRUCTOR,
        CompletionKind::Field => lsp::CompletionItemKind::FIELD,
        CompletionKind::Variable => lsp::CompletionItemKind::VARIABLE,
        CompletionKind::Class => lsp::CompletionItemKind::CLASS,
        CompletionKind::Interface => lsp::CompletionItemKind::INTERFACE,
        CompletionKind::Module => lsp::CompletionItemKind::MODULE,
        CompletionKind::Property => lsp::CompletionItemKind::PROPERTY,
        CompletionKind::Keyword => lsp::CompletionItemKind::KEYWORD,
        CompletionKind::Snippet => lsp::CompletionItemKind::SNIPPET,
        CompletionKind::Enum => lsp::CompletionItemKind::ENUM,
        CompletionKind::Constant => lsp::CompletionItemKind::CONSTANT,
        CompletionKind::Struct => lsp::CompletionItemKind::STRUCT,
        CompletionKind::Operator => lsp::CompletionItemKind::OPERATOR,
        CompletionKind::TypeParameter => lsp::CompletionItemKind::TYPE_PARAMETER,
        CompletionKind::Other => lsp::CompletionItemKind::TEXT,
    }
}

fn completion_item(item: CompletionItem) -> lsp::CompletionItem {
    let data = item
        .data
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok());
    lsp::CompletionItem {
        label: item.label,
        kind: Some(completion_kind(item.kind)),
        detail: item.detail,
        documentation: item.documentation.map(lsp::Documentation::String),
        insert_text: Some(item.insert_text),
        sort_text: item.sort_text,
        filter_text: item.filter_text,
        data,
        ..Default::default()
    }
}

fn char_position(text: &str, position: LineColumn) -> lsp::Position {
    lsp::Position {
        line: position.line,
        character: crate::language::line_column_to_char_column(text, position),
    }
}

fn char_range(text: &str, range: TextRange) -> lsp::Range {
    lsp::Range {
        start: char_position(text, range.start),
        end: char_position(text, range.end),
    }
}

#[allow(clippy::mutable_key_type)]
fn code_action_to_lsp(
    text: &str,
    path: &Path,
    action: PlatformCodeAction,
) -> anyhow::Result<lsp::CodeAction> {
    let uri_text = keyide_platform::language::path_to_file_uri(path)
        .ok_or_else(|| anyhow!("无法转换为 file URI: {}", path.display()))?;
    let uri = lsp::Uri::from_str(&uri_text).map_err(|err| anyhow!("URI 无效: {err}"))?;
    let edits: Vec<lsp::TextEdit> = action
        .edits
        .iter()
        .map(|edit| lsp::TextEdit {
            range: char_range(text, edit.range),
            new_text: edit.new_text.clone(),
        })
        .collect();
    let edit = if edits.is_empty() {
        None
    } else {
        let mut changes = HashMap::new();
        changes.insert(uri, edits);
        Some(lsp::WorkspaceEdit::new(changes))
    };
    Ok(lsp::CodeAction {
        title: action.title,
        kind: action.kind.map(lsp::CodeActionKind::from),
        diagnostics: None,
        edit,
        command: None,
        is_preferred: action.is_preferred.then_some(true),
        disabled: None,
        data: None,
    })
}

fn inlay_hint_to_lsp(text: &str, hint: PlatformInlayHint) -> lsp::InlayHint {
    let kind = match hint.kind {
        Some(PlatformInlayHintKind::Type) => Some(lsp::InlayHintKind::TYPE),
        Some(PlatformInlayHintKind::Parameter) => Some(lsp::InlayHintKind::PARAMETER),
        Some(PlatformInlayHintKind::Other) | None => None,
    };
    lsp::InlayHint {
        position: char_position(text, hint.position),
        label: lsp::InlayHintLabel::String(hint.label),
        kind,
        text_edits: None,
        tooltip: hint.tooltip.map(lsp::InlayHintTooltip::String),
        padding_left: hint.padding_left.then_some(true),
        padding_right: hint.padding_right.then_some(true),
        data: None,
    }
}

fn encode_semantic_tokens(
    text: &str,
    legend: &SemanticTokensLegend,
    tokens: &[SemanticToken],
) -> lsp::SemanticTokens {
    let type_indices: HashMap<&str, u32> = legend
        .token_types
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index as u32))
        .collect();
    let mut ordered: Vec<&SemanticToken> = tokens.iter().collect();
    ordered.sort_by_key(|token| (token.range.start.line, token.range.start.character));
    let mut data = Vec::new();
    let mut prev_line = 0u32;
    let mut prev_start = 0u32;
    for token in ordered {
        if token.range.start.line != token.range.end.line {
            continue;
        }
        let Some(&token_type) = type_indices.get(token.token_type.as_str()) else {
            continue;
        };
        let start = crate::language::line_column_to_char_column(text, token.range.start);
        let end = crate::language::line_column_to_char_column(text, token.range.end);
        let length = end.saturating_sub(start);
        if length == 0 {
            continue;
        }
        let line = token.range.start.line;
        if line < prev_line || (line == prev_line && start < prev_start) {
            continue;
        }
        let delta_line = line - prev_line;
        let delta_start = if delta_line == 0 {
            start - prev_start
        } else {
            start
        };
        let mut token_modifiers_bitset = 0u32;
        for (index, modifier) in legend.token_modifiers.iter().enumerate() {
            if index < 32 && token.modifiers.iter().any(|name| name == modifier) {
                token_modifiers_bitset |= 1u32 << index;
            }
        }
        data.push(lsp::SemanticToken {
            delta_line,
            delta_start,
            length,
            token_type,
            token_modifiers_bitset,
        });
        prev_line = line;
        prev_start = start;
    }
    lsp::SemanticTokens {
        result_id: None,
        data,
    }
}

pub(crate) struct LspCodeActionProvider {
    service: Arc<dyn LanguageService>,
    path: PathBuf,
}

impl CodeActionProvider for LspCodeActionProvider {
    fn id(&self) -> gpui_kit::SharedString {
        "keyide.lsp.code_action".into()
    }

    fn code_actions(
        &self,
        state: Entity<EditorState>,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Vec<lsp::CodeAction>>> {
        let text = state.read(cx).value().to_string();
        let start = crate::language::byte_offset_to_line_column(&text, range.start);
        let end = crate::language::byte_offset_to_line_column(&text, range.end);
        let future = self
            .service
            .code_actions(&self.path, TextRange::new(start, end));
        let path = self.path.clone();
        cx.foreground_executor().spawn(async move {
            let actions = future.await.map_err(|err| anyhow!("{err}"))?;
            actions
                .into_iter()
                .map(|action| code_action_to_lsp(&text, &path, action))
                .collect()
        })
    }

    fn perform_code_action(
        &self,
        state: Entity<EditorState>,
        action: lsp::CodeAction,
        _push_to_history: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<()>> {
        let Some(edit) = action.edit else {
            return Task::ready(Ok(()));
        };
        let Some(uri_text) = keyide_platform::language::path_to_file_uri(&self.path) else {
            return Task::ready(Ok(()));
        };
        let mut edits = Vec::new();
        if let Some(changes) = edit.changes {
            for (uri, file_edits) in changes {
                if uri.as_str() == uri_text {
                    edits.extend(file_edits);
                }
            }
        }
        if let Some(lsp::DocumentChanges::Edits(document_edits)) = edit.document_changes {
            for document_edit in document_edits {
                if document_edit.text_document.uri.as_str() == uri_text {
                    for edit in document_edit.edits {
                        match edit {
                            lsp::OneOf::Left(edit) => edits.push(edit),
                            lsp::OneOf::Right(annotated) => edits.push(annotated.text_edit),
                        }
                    }
                }
            }
        }
        if !edits.is_empty() {
            state.update(cx, |state, cx| {
                state.apply_lsp_edits(&edits, window, cx);
            });
        }
        Task::ready(Ok(()))
    }
}

pub(crate) struct LspInlayHintProvider {
    service: Arc<dyn LanguageService>,
    path: PathBuf,
}

impl InlayHintProvider for LspInlayHintProvider {
    fn inlay_hints(
        &self,
        text: &Rope,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Vec<lsp::InlayHint>>> {
        let text_string = text.to_string();
        let start = neutral_position(text, range.start);
        let end = neutral_position(text, range.end);
        let future = self
            .service
            .inlay_hints(&self.path, TextRange::new(start, end));
        cx.foreground_executor().spawn(async move {
            let hints = future.await.map_err(|err| anyhow!("{err}"))?;
            Ok(hints
                .into_iter()
                .map(|hint| inlay_hint_to_lsp(&text_string, hint))
                .collect())
        })
    }
}

pub(crate) struct LspSemanticTokensProvider {
    service: Arc<dyn LanguageService>,
    path: PathBuf,
}

impl DocumentRangeSemanticTokensProvider for LspSemanticTokensProvider {
    fn legend(&self) -> lsp::SemanticTokensLegend {
        self.service
            .semantic_tokens_legend()
            .map(|legend| lsp::SemanticTokensLegend {
                token_types: legend
                    .token_types
                    .into_iter()
                    .map(lsp::SemanticTokenType::from)
                    .collect(),
                token_modifiers: legend
                    .token_modifiers
                    .into_iter()
                    .map(lsp::SemanticTokenModifier::from)
                    .collect(),
            })
            .unwrap_or_default()
    }

    fn semantic_tokens(
        &self,
        text: &Rope,
        _range: Range<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<lsp::SemanticTokens>> {
        let text_string = text.to_string();
        let legend = self.service.semantic_tokens_legend().unwrap_or_default();
        let future = self.service.semantic_tokens(&self.path);
        cx.foreground_executor().spawn(async move {
            let tokens = future.await.map_err(|err| anyhow!("{err}"))?;
            Ok(encode_semantic_tokens(&text_string, &legend, &tokens))
        })
    }
}

fn location_link(location: Location) -> anyhow::Result<lsp::LocationLink> {
    let uri_text = keyide_platform::language::path_to_file_uri(&location.path)
        .ok_or_else(|| anyhow!("无法转换为 file URI: {}", location.path.display()))?;
    let target_uri = lsp::Uri::from_str(&uri_text).map_err(|err| anyhow!("URI 无效: {err}"))?;
    let range = lsp_range(location.range);
    Ok(lsp::LocationLink {
        origin_selection_range: None,
        target_uri,
        target_range: range,
        target_selection_range: range,
    })
}

/// 补全菜单打开前的 resolve 预取上限：gpui-kit 的 `CompletionProvider` 没有“选中项解析”
/// 回调，因此对缺少文档/详情且带 `data` 的前若干项预取 `completionItem/resolve`，
/// 使编辑器补全弹层能直接显示服务器补全的文档。
const COMPLETION_RESOLVE_PREFETCH_LIMIT: usize = 16;

async fn resolve_completion_items(
    service: &Arc<dyn LanguageService>,
    items: Vec<CompletionItem>,
) -> Vec<CompletionItem> {
    if !service.capabilities().completion_resolve {
        return items;
    }
    let mut out = Vec::with_capacity(items.len());
    let mut resolved_count = 0usize;
    for item in items {
        let needs_resolve =
            item.data.is_some() && (item.documentation.is_none() || item.detail.is_none());
        if needs_resolve && resolved_count < COMPLETION_RESOLVE_PREFETCH_LIMIT {
            resolved_count += 1;
            match service.resolve_completion(item.clone()).await {
                Ok(resolved) => out.push(resolved),
                Err(_) => out.push(item),
            }
        } else {
            out.push(item);
        }
    }
    out
}

pub(crate) struct LspCompletionProvider {
    service: Arc<dyn LanguageService>,
    path: PathBuf,
}

impl CompletionProvider for LspCompletionProvider {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        trigger: lsp::CompletionContext,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<lsp::CompletionResponse>> {
        let position = neutral_position(text, offset);
        let context = CompletionContext {
            trigger_character: trigger
                .trigger_character
                .as_deref()
                .and_then(|text| text.chars().next()),
        };
        let future = self.service.completion(&self.path, position, context);
        let service = self.service.clone();
        cx.foreground_executor().spawn(async move {
            let items = future.await.map_err(|err| anyhow!("{err}"))?;
            let items = resolve_completion_items(&service, items).await;
            Ok(lsp::CompletionResponse::Array(
                items.into_iter().map(completion_item).collect(),
            ))
        })
    }

    fn is_completion_trigger(&self, _offset: usize, new_text: &str, _cx: &mut App) -> bool {
        new_text
            .chars()
            .last()
            .is_some_and(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.' | ':' | '!'))
    }
}

pub(crate) struct LspHoverProvider {
    service: Arc<dyn LanguageService>,
    path: PathBuf,
}

impl HoverProvider for LspHoverProvider {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Option<lsp::Hover>>> {
        let position = neutral_position(text, offset);
        let future = self.service.hover(&self.path, position);
        cx.foreground_executor().spawn(async move {
            let hover = future.await.map_err(|err| anyhow!("{err}"))?;
            Ok(hover.map(|hover| lsp::Hover {
                contents: lsp::HoverContents::Markup(lsp::MarkupContent {
                    kind: lsp::MarkupKind::Markdown,
                    value: hover.contents,
                }),
                range: hover.range.map(lsp_range),
            }))
        })
    }
}

pub(crate) struct LspDefinitionProvider {
    service: Arc<dyn LanguageService>,
    path: PathBuf,
}

impl DefinitionProvider for LspDefinitionProvider {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Vec<lsp::LocationLink>>> {
        let position = neutral_position(text, offset);
        let future = self.service.definition(&self.path, position);
        cx.foreground_executor().spawn(async move {
            let locations = future.await.map_err(|err| anyhow!("{err}"))?;
            locations
                .into_iter()
                .map(location_link)
                .collect::<anyhow::Result<Vec<_>>>()
        })
    }
}

fn psi_target_link(
    target: &PsiTarget,
    target_text: &str,
    range: keyide_platform::language::PsiByteRange,
    selection_range: keyide_platform::language::PsiByteRange,
) -> anyhow::Result<lsp::LocationLink> {
    let uri_text = keyide_platform::language::path_to_file_uri(&target.path)
        .ok_or_else(|| anyhow!("无法转换为 file URI: {}", target.path.display()))?;
    let target_uri = lsp::Uri::from_str(&uri_text).map_err(|err| anyhow!("URI 无效: {err}"))?;
    let target_range = lsp_range(TextRange::new(
        crate::language::byte_offset_to_line_column(target_text, range.start),
        crate::language::byte_offset_to_line_column(target_text, range.end),
    ));
    let target_selection_range = lsp_range(TextRange::new(
        crate::language::byte_offset_to_line_column(target_text, selection_range.start),
        crate::language::byte_offset_to_line_column(target_text, selection_range.end),
    ));
    Ok(lsp::LocationLink {
        origin_selection_range: None,
        target_uri,
        target_range,
        target_selection_range,
    })
}

fn psi_resolve_links(
    psi: &PsiService,
    current_path: &Path,
    current_text: &str,
    result: keyide_platform::language::PsiResolveResult,
) -> anyhow::Result<Vec<lsp::LocationLink>> {
    let mut links = Vec::new();
    for target in &result.targets {
        let target_text = if target.path == current_path {
            current_text.to_string()
        } else {
            let Some(text) = psi.source_text(&target.path) else {
                continue;
            };
            text
        };
        links.push(psi_target_link(
            target,
            &target_text,
            target.range,
            target.selection_range,
        )?);
    }
    Ok(links)
}

fn psi_definition_links(
    psi: &PsiService,
    path: &Path,
    language_id: &str,
    text: &str,
    offset: usize,
) -> anyhow::Result<Vec<lsp::LocationLink>> {
    let result = psi
        .definition_at(path, language_id, text, offset, &CancelToken::new())
        .map_err(|err| anyhow!("{err}"))?;
    psi_resolve_links(psi, path, text, result)
}

pub(crate) struct PsiDefinitionProvider {
    psi: PsiService,
    path: PathBuf,
    language_id: String,
}

impl DefinitionProvider for PsiDefinitionProvider {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Vec<lsp::LocationLink>>> {
        let psi = self.psi.clone();
        let path = self.path.clone();
        let language_id = self.language_id.clone();
        let source = text.to_string();
        cx.background_executor()
            .spawn(async move { psi_definition_links(&psi, &path, &language_id, &source, offset) })
    }
}

pub(crate) struct FallbackDefinitionProvider {
    service: Arc<dyn LanguageService>,
    psi: Option<PsiService>,
    path: PathBuf,
    language_id: Option<String>,
}

impl DefinitionProvider for FallbackDefinitionProvider {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Vec<lsp::LocationLink>>> {
        let has_lsp_definition = self.service.capabilities().definition;
        let lsp_future = has_lsp_definition.then(|| {
            let position = neutral_position(text, offset);
            self.service.definition(&self.path, position)
        });
        let psi = self.psi.clone();
        let path = self.path.clone();
        let language_id = self.language_id.clone();
        let source = text.to_string();
        cx.background_executor().spawn(async move {
            if let Some(future) = lsp_future {
                match future.await {
                    Ok(locations) if !locations.is_empty() => {
                        return locations
                            .into_iter()
                            .map(location_link)
                            .collect::<anyhow::Result<Vec<_>>>();
                    }
                    _ => {}
                }
            }
            let (Some(psi), Some(language_id)) = (psi, language_id) else {
                return Ok(Vec::new());
            };
            psi_definition_links(&psi, &path, &language_id, &source, offset)
        })
    }
}

fn handle_show_document(
    session: &WeakEntity<EditorSession>,
    params: &lsp::ShowDocumentParams,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(path) = keyide_platform::language::file_uri_to_path(params.uri.as_str()) else {
        return false;
    };
    let range = params.selection.map(|range| {
        TextRange::new(
            LineColumn::new(range.start.line, range.start.character),
            LineColumn::new(range.end.line, range.end.character),
        )
    });
    let result = session.update(cx, |session, cx| {
        let Some(vfs) = session.vfs(cx) else {
            return Err("当前工程没有可用的文件系统".to_string());
        };
        session.jump_to_location(&path, range, &vfs, window, cx)
    });
    if let Ok(Err(error)) = result {
        crate::notifications::warning(
            window,
            cx,
            keyide_platform::notifications::LANGUAGE_GROUP,
            format!("无法跳转到定义：{error}"),
        );
    }
    true
}

/// 把平台中性诊断换算成 gpui-kit `DiagnosticSet` 能接受的条目：
/// 平台列号是 UTF-16 单元，gpui-kit/Rope 的位置列是 Unicode 标量列，这里做一次换算。
pub fn editor_diagnostics(text: &str, diagnostics: &[PlatformDiagnostic]) -> Vec<EditorDiagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = lsp::Position {
                line: diagnostic.range.start.line,
                character: crate::language::line_column_to_char_column(
                    text,
                    diagnostic.range.start,
                ),
            };
            let end = lsp::Position {
                line: diagnostic.range.end.line,
                character: crate::language::line_column_to_char_column(text, diagnostic.range.end),
            };
            let severity = match diagnostic.severity {
                DiagnosticSeverity::Error => EditorDiagnosticSeverity::Error,
                DiagnosticSeverity::Warning => EditorDiagnosticSeverity::Warning,
                DiagnosticSeverity::Information => EditorDiagnosticSeverity::Info,
                DiagnosticSeverity::Hint => EditorDiagnosticSeverity::Hint,
            };
            let mut entry = EditorDiagnostic::new(start..end, diagnostic.message.clone())
                .with_severity(severity);
            if let Some(source) = &diagnostic.source {
                entry = entry.with_source(source.clone());
            }
            if let Some(code) = &diagnostic.code {
                entry = entry.with_code(code.clone());
            }
            entry
        })
        .collect()
}

/// 把一个编辑器接上 LSP 的补全/hover/定义 provider 与跨文件 `showDocument` 跳转。
///
/// `psi` + `language_id` 可用时定义跳转优先走 LSP，LSP 未声明能力/失败/空结果时回退本地 PSI。
#[allow(clippy::too_many_arguments)]
pub fn install(
    editor: &Entity<EditorState>,
    path: &Path,
    language_id: Option<&str>,
    service: Arc<dyn LanguageService>,
    psi: Option<PsiService>,
    session: WeakEntity<EditorSession>,
    cx: &mut impl AppContext,
) {
    let completion = Rc::new(LspCompletionProvider {
        service: service.clone(),
        path: path.to_path_buf(),
    });
    let hover = Rc::new(LspHoverProvider {
        service: service.clone(),
        path: path.to_path_buf(),
    });
    let definition: Rc<dyn DefinitionProvider> = match (psi.clone(), language_id) {
        (Some(psi), Some(language_id)) => Rc::new(FallbackDefinitionProvider {
            service: service.clone(),
            psi: Some(psi),
            path: path.to_path_buf(),
            language_id: Some(language_id.to_string()),
        }),
        _ => Rc::new(LspDefinitionProvider {
            service: service.clone(),
            path: path.to_path_buf(),
        }),
    };
    let code_actions = Rc::new(LspCodeActionProvider {
        service: service.clone(),
        path: path.to_path_buf(),
    });
    let inlay_hints = Rc::new(LspInlayHintProvider {
        service: service.clone(),
        path: path.to_path_buf(),
    });
    let semantic_tokens = Rc::new(LspSemanticTokensProvider {
        service,
        path: path.to_path_buf(),
    });
    editor.update(cx, |state, cx| {
        let lsp = state.lsp_mut();
        lsp.completion_provider = Some(completion);
        lsp.hover_provider = Some(hover);
        lsp.definition_provider = Some(definition);
        lsp.code_action_providers = vec![code_actions];
        lsp.inlay_hint_provider = Some(inlay_hints);
        lsp.semantic_tokens_provider = Some(semantic_tokens);
        lsp.show_document = Some(Rc::new(move |params, window, cx| {
            handle_show_document(&session, params, window, cx)
        }));
        state.refresh(cx);
        cx.notify();
    });
}

/// 无 LSP 时把本地 PSI 定义跳转装到编辑器（Rust/C/C++ 基线回退）。
pub fn install_psi_definition(
    editor: &Entity<EditorState>,
    path: &Path,
    language_id: &str,
    psi: PsiService,
    cx: &mut impl AppContext,
) {
    let definition: Rc<dyn DefinitionProvider> = Rc::new(PsiDefinitionProvider {
        psi,
        path: path.to_path_buf(),
        language_id: language_id.to_string(),
    });
    editor.update(cx, |state, cx| {
        state.lsp_mut().definition_provider = Some(definition);
        state.refresh(cx);
        cx.notify();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::language::CompletionItem;

    #[test]
    fn byte_offsets_convert_to_utf16_line_columns() {
        let text = "fn main() {\n    let 中文 = 1;\n}\n";
        let rope = Rope::from(text);
        let offset = text.find("中文").unwrap();
        assert_eq!(neutral_position(&rope, offset), LineColumn::new(1, 8));
    }

    #[test]
    fn completion_items_map_to_lsp_kinds_and_insert_text() {
        let item = completion_item(CompletionItem {
            label: "foo".into(),
            detail: Some("fn()".into()),
            documentation: Some("doc".into()),
            kind: CompletionKind::Function,
            insert_text: "foo()".into(),
            replace: None,
            sort_text: Some("1".into()),
            filter_text: Some("foo".into()),
            data: Some("{\"id\":7}".into()),
        });
        assert_eq!(item.label, "foo");
        assert_eq!(item.kind, Some(lsp::CompletionItemKind::FUNCTION));
        assert_eq!(item.insert_text.as_deref(), Some("foo()"));
        assert_eq!(item.detail.as_deref(), Some("fn()"));
        assert_eq!(item.sort_text.as_deref(), Some("1"));
        assert_eq!(
            item.documentation,
            Some(lsp::Documentation::String("doc".into()))
        );
        assert_eq!(item.data, Some(serde_json::json!({"id": 7})));
    }

    #[gpui_kit::test]
    fn install_wires_code_actions_inlay_hints_and_semantic_tokens(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::{
            AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, Render, Window, div,
            px, size,
        };
        use keyide_platform::language::{LanguageCapabilities, SemanticTokensLegend};
        use std::cell::RefCell;

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }
        struct ExtendedService;
        impl LanguageService for ExtendedService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    semantic_tokens: true,
                    inlay_hints: true,
                    code_actions: true,
                    ..Default::default()
                }
            }

            fn semantic_tokens_legend(&self) -> Option<SemanticTokensLegend> {
                Some(SemanticTokensLegend {
                    token_types: vec!["keyword".into()],
                    token_modifiers: vec!["declaration".into()],
                })
            }
        }

        let slot: Rc<RefCell<Option<Entity<EditorState>>>> = Rc::new(RefCell::new(None));
        let slot_in_window = Rc::clone(&slot);
        let window: AnyWindowHandle = cx
            .open_window(size(px(400.), px(300.)), |window, cx| {
                let editor = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .default_value("fn main() {}\n")
                        .line_number(true)
                });
                *slot_in_window.borrow_mut() = Some(editor);
                Host
            })
            .into();
        let editor = slot.borrow().clone().expect("编辑器实体");
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update(|cx| {
            install(
                &editor,
                Path::new("D:/demo/main.rs"),
                Some("rust"),
                Arc::new(ExtendedService),
                None,
                session.downgrade(),
                cx,
            );
        });
        cx.update_window(window, |_, _window, cx| {
            let lsp = editor.read(cx).lsp();
            assert!(lsp.completion_provider.is_some());
            assert!(lsp.hover_provider.is_some());
            assert!(lsp.definition_provider.is_some());
            assert_eq!(lsp.code_action_providers.len(), 1);
            assert!(lsp.inlay_hint_provider.is_some());
            let semantic = lsp
                .semantic_tokens_provider
                .as_ref()
                .expect("语义 token provider");
            let legend = semantic.legend();
            assert_eq!(legend.token_types.len(), 1);
            assert_eq!(legend.token_types[0].as_str(), "keyword");
            assert_eq!(legend.token_modifiers[0].as_str(), "declaration");
        })
        .expect("窗口更新");
    }

    #[test]
    fn code_action_inlay_and_semantic_tokens_convert_for_editor_providers() {
        let path = std::env::temp_dir().join("keyide-provider-code-action.rs");
        let text = "fn main() {\n    let 中文 = 1;\n}\n";
        let action = PlatformCodeAction {
            title: "make public".into(),
            kind: Some("quickfix".into()),
            edits: vec![keyide_platform::language::TextEdit {
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 2)),
                new_text: "pub".into(),
            }],
            is_preferred: true,
        };
        let lsp_action = code_action_to_lsp(text, &path, action).expect("code action");
        assert_eq!(lsp_action.title, "make public");
        assert_eq!(lsp_action.kind, Some(lsp::CodeActionKind::QUICKFIX));
        assert_eq!(lsp_action.is_preferred, Some(true));
        let edit = lsp_action.edit.expect("workspace edit");
        let edits = edit.changes.expect("changes").into_values().next().unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].new_text, "pub");

        let hint = inlay_hint_to_lsp(
            text,
            PlatformInlayHint {
                position: LineColumn::new(1, 8),
                label: ": i32".into(),
                kind: Some(PlatformInlayHintKind::Type),
                padding_left: true,
                padding_right: false,
                tooltip: Some("inferred".into()),
            },
        );
        assert_eq!(hint.position.character, 8, "UTF-16 列换算为编辑器标量列");
        assert_eq!(hint.kind, Some(lsp::InlayHintKind::TYPE));
        assert_eq!(hint.padding_left, Some(true));
        assert_eq!(hint.padding_right, None);

        let legend = SemanticTokensLegend {
            token_types: vec!["keyword".into(), "variable".into()],
            token_modifiers: vec!["declaration".into()],
        };
        let tokens = vec![
            SemanticToken {
                range: TextRange::new(LineColumn::new(1, 8), LineColumn::new(1, 10)),
                token_type: "variable".into(),
                modifiers: vec!["declaration".into()],
            },
            SemanticToken {
                range: TextRange::new(LineColumn::new(1, 13), LineColumn::new(1, 14)),
                token_type: "keyword".into(),
                modifiers: Vec::new(),
            },
        ];
        let encoded = encode_semantic_tokens(text, &legend, &tokens);
        assert_eq!(encoded.data.len(), 2);
        assert_eq!(encoded.data[0].delta_line, 1);
        assert_eq!(encoded.data[0].delta_start, 8);
        assert_eq!(encoded.data[0].length, 2, "中文按 Unicode 标量列计长");
        assert_eq!(encoded.data[0].token_type, 1);
        assert_eq!(encoded.data[0].token_modifiers_bitset, 1);
        assert_eq!(encoded.data[1].delta_line, 0);
        assert_eq!(encoded.data[1].delta_start, 5);
        assert_eq!(encoded.data[1].token_type, 0);
    }

    #[test]
    fn locations_convert_to_file_uri_location_links() {
        let path = std::env::temp_dir().join("keyide-provider-def.rs");
        let link = location_link(Location {
            path: path.clone(),
            range: TextRange::new(LineColumn::new(2, 4), LineColumn::new(2, 9)),
        })
        .expect("location link");
        assert!(link.target_uri.as_str().ends_with("keyide-provider-def.rs"));
        assert_eq!(link.target_range.start.line, 2);
        assert_eq!(link.target_range.start.character, 4);
        assert_eq!(link.target_selection_range.end.character, 9);
        assert_eq!(
            keyide_platform::language::file_uri_to_path(link.target_uri.as_str()),
            Some(path)
        );
    }

    #[gpui_kit::test]
    fn completion_provider_prefetches_resolve_documentation_for_items_with_data(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::{
            AnyWindowHandle, AppContext as _, Context, IntoElement, Render, Window, div, px, size,
        };
        use keyide_platform::language::{LanguageCapabilities, LanguageFuture};
        use std::sync::Mutex;

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }
        struct ResolveService {
            calls: Arc<Mutex<Vec<String>>>,
        }
        impl LanguageService for ResolveService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    completion: true,
                    completion_resolve: true,
                    ..Default::default()
                }
            }

            fn completion(
                &self,
                _path: &Path,
                _position: LineColumn,
                _context: CompletionContext,
            ) -> LanguageFuture<Vec<CompletionItem>> {
                Box::pin(async move {
                    Ok(vec![
                        CompletionItem {
                            label: "foo".into(),
                            detail: None,
                            documentation: None,
                            kind: CompletionKind::Function,
                            insert_text: "foo()".into(),
                            replace: None,
                            sort_text: None,
                            filter_text: None,
                            data: Some("{\"resolve\":true}".into()),
                        },
                        CompletionItem {
                            label: "bar".into(),
                            detail: Some("fn()".into()),
                            documentation: Some("已有文档".into()),
                            kind: CompletionKind::Function,
                            insert_text: "bar()".into(),
                            replace: None,
                            sort_text: None,
                            filter_text: None,
                            data: Some("{\"resolve\":false}".into()),
                        },
                        CompletionItem {
                            label: "baz".into(),
                            detail: None,
                            documentation: None,
                            kind: CompletionKind::Variable,
                            insert_text: "baz".into(),
                            replace: None,
                            sort_text: None,
                            filter_text: None,
                            data: None,
                        },
                    ])
                })
            }

            fn resolve_completion(
                &self,
                mut item: CompletionItem,
            ) -> LanguageFuture<CompletionItem> {
                self.calls.lock().unwrap().push(item.label.clone());
                Box::pin(async move {
                    item.detail = Some("resolved detail".into());
                    item.documentation = Some(format!("resolved docs for {}", item.label));
                    Ok(item)
                })
            }
        }

        let calls = Arc::new(Mutex::new(Vec::new()));
        let provider = LspCompletionProvider {
            service: Arc::new(ResolveService {
                calls: Arc::clone(&calls),
            }),
            path: PathBuf::from("D:/demo/main.rs"),
        };
        let window: AnyWindowHandle = cx.open_window(size(px(400.), px(300.)), |_, _| Host).into();
        let task = cx
            .update_window(window, |_, window, cx| {
                provider.completions(
                    &Rope::from("fo"),
                    2,
                    lsp::CompletionContext {
                        trigger_kind: lsp::CompletionTriggerKind::INVOKED,
                        trigger_character: None,
                    },
                    window,
                    cx,
                )
            })
            .expect("窗口更新");
        let response = cx
            .foreground_executor()
            .block_test(task)
            .expect("completion 响应");
        let lsp::CompletionResponse::Array(items) = response else {
            panic!("应返回数组补全");
        };
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].label, "foo");
        assert_eq!(
            items[0].documentation,
            Some(lsp::Documentation::String(
                "resolved docs for foo".to_string()
            ))
        );
        assert_eq!(items[0].detail.as_deref(), Some("resolved detail"));
        assert_eq!(
            items[1].documentation,
            Some(lsp::Documentation::String("已有文档".to_string())),
            "已有文档的项不应发 resolve"
        );
        assert!(items[2].documentation.is_none());
        assert_eq!(calls.lock().unwrap().as_slice(), ["foo"]);
    }

    #[test]
    fn every_completion_kind_maps_to_a_distinct_lsp_kind() {
        let kinds = [
            CompletionKind::Text,
            CompletionKind::Method,
            CompletionKind::Function,
            CompletionKind::Constructor,
            CompletionKind::Field,
            CompletionKind::Variable,
            CompletionKind::Class,
            CompletionKind::Interface,
            CompletionKind::Module,
            CompletionKind::Property,
            CompletionKind::Keyword,
            CompletionKind::Snippet,
            CompletionKind::Enum,
            CompletionKind::Constant,
            CompletionKind::Struct,
            CompletionKind::Operator,
            CompletionKind::TypeParameter,
            CompletionKind::Other,
        ];
        let mapped: Vec<_> = kinds.into_iter().map(completion_kind).collect();
        assert_eq!(mapped[2], lsp::CompletionItemKind::FUNCTION);
        assert_eq!(mapped[16], lsp::CompletionItemKind::TYPE_PARAMETER);
        assert_eq!(mapped.len(), 18);
    }

    #[gpui_kit::test]
    fn definition_falls_back_to_psi_when_lsp_fails_or_returns_empty(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::{
            AnyWindowHandle, AppContext as _, Context, IntoElement, Render, Window, div, px, size,
        };
        use keyide_platform::Application;
        use keyide_platform::language::{
            LanguageCapabilities, LanguageError, LanguageFuture, Location,
        };
        use std::sync::Mutex;

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }
        struct FakeDefinitionService {
            locations: Vec<Location>,
            fail: bool,
            calls: Arc<Mutex<Vec<(PathBuf, LineColumn)>>>,
        }
        impl LanguageService for FakeDefinitionService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    definition: true,
                    ..Default::default()
                }
            }
            fn definition(
                &self,
                path: &Path,
                position: LineColumn,
            ) -> LanguageFuture<Vec<Location>> {
                self.calls
                    .lock()
                    .unwrap()
                    .push((path.to_path_buf(), position));
                let locations = self.locations.clone();
                let fail = self.fail;
                Box::pin(async move {
                    if fail {
                        Err(LanguageError::Unavailable {
                            language: "rust".into(),
                            reason: "fake LSP down".into(),
                        })
                    } else {
                        Ok(locations)
                    }
                })
            }
        }

        let root = std::env::temp_dir().join(format!(
            "keyide-provider-psi-def-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&root);
        let project_root = root.join("project");
        let src = project_root.join("src");
        std::fs::create_dir_all(&src).expect("建 src");
        let lib = src.join("lib.rs");
        let main = src.join("main.rs");
        let lib_src = "pub fn helper(x: i32) -> i32 {\n    x + 1\n}\n";
        let main_src = "fn main() {\n    let value = helper(1);\n}\n";
        std::fs::write(&lib, lib_src).expect("写 lib.rs");
        std::fs::write(&main, main_src).expect("写 main.rs");

        let app = Application::new(root.join("config"));
        keyide_platform::file_types::declare_extensions(&app).expect("声明文件类型 EP");
        app.extensions()
            .declare(&keyide_platform::language::LANGUAGE_EP)
            .expect("声明语言 EP");
        let _receipt = crate::language_pack::install_contributions(&app).expect("安装语言包");
        let project = app.open_folder(&project_root).expect("打开工程");
        assert!(project.index().update_file_text(&lib, lib_src));
        assert!(project.index().update_file_text(&main, main_src));
        let psi = project.psi();

        let helper_offset = main_src.find("helper").expect("helper offset");
        let rope = Rope::from(main_src);
        let window: AnyWindowHandle = cx.open_window(size(px(400.), px(300.)), |_, _| Host).into();
        let lsp_target = root.join("lsp_target.rs");
        let lsp_target_uri = keyide_platform::language::path_to_file_uri(&lsp_target).unwrap();

        let run_provider = |provider: &dyn DefinitionProvider,
                            cx: &mut gpui_kit::TestAppContext| {
            let task = cx
                .update_window(window, |_, window, cx| {
                    provider.definitions(&rope, helper_offset, window, cx)
                })
                .expect("窗口更新");
            cx.foreground_executor()
                .block_test(task)
                .expect("定义请求完成")
        };

        // LSP 返回结果时优先使用 LSP 来源。
        let calls = Arc::new(Mutex::new(Vec::new()));
        let lsp_priority = FallbackDefinitionProvider {
            service: Arc::new(FakeDefinitionService {
                locations: vec![Location {
                    path: lsp_target.clone(),
                    range: TextRange::new(LineColumn::new(0, 1), LineColumn::new(0, 5)),
                }],
                fail: false,
                calls: Arc::clone(&calls),
            }),
            psi: Some(psi.clone()),
            path: main.clone(),
            language_id: Some("rust".into()),
        };
        let priority_links = run_provider(&lsp_priority, cx);
        assert_eq!(priority_links.len(), 1);
        assert_eq!(priority_links[0].target_uri.as_str(), lsp_target_uri);
        assert_eq!(calls.lock().unwrap().len(), 1);

        // LSP 不可用（错误）时回退 PSI 跨文件解析。
        let failing = FallbackDefinitionProvider {
            service: Arc::new(FakeDefinitionService {
                locations: Vec::new(),
                fail: true,
                calls: Arc::new(Mutex::new(Vec::new())),
            }),
            psi: Some(psi.clone()),
            path: main.clone(),
            language_id: Some("rust".into()),
        };
        let fallback_links = run_provider(&failing, cx);
        assert_eq!(fallback_links.len(), 1, "LSP 失败应回退 PSI");
        assert_eq!(
            keyide_platform::language::file_uri_to_path(fallback_links[0].target_uri.as_str()),
            Some(lib.clone())
        );

        // LSP 返回空结果时也回退 PSI（本地定义基线）。
        let empty = FallbackDefinitionProvider {
            service: Arc::new(FakeDefinitionService {
                locations: Vec::new(),
                fail: false,
                calls: Arc::new(Mutex::new(Vec::new())),
            }),
            psi: Some(psi.clone()),
            path: main.clone(),
            language_id: Some("rust".into()),
        };
        let empty_fallback = run_provider(&empty, cx);
        assert_eq!(empty_fallback.len(), 1);
        assert_eq!(
            keyide_platform::language::file_uri_to_path(empty_fallback[0].target_uri.as_str()),
            Some(lib.clone())
        );

        // 完全无 LSP 的 PsiDefinitionProvider 也可用。
        let psi_only = PsiDefinitionProvider {
            psi: psi.clone(),
            path: main.clone(),
            language_id: "rust".into(),
        };
        let psi_links = run_provider(&psi_only, cx);
        assert_eq!(psi_links.len(), 1);
        assert_eq!(
            keyide_platform::language::file_uri_to_path(psi_links[0].target_uri.as_str()),
            Some(lib.clone())
        );
        let helper_start = lib_src.find("helper").expect("lib helper");
        let expected_start = crate::language::byte_offset_to_line_column(lib_src, helper_start);
        assert_eq!(
            psi_links[0].target_selection_range.start.line,
            expected_start.line
        );
        assert_eq!(
            psi_links[0].target_selection_range.start.character,
            expected_start.character
        );
        drop(project);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }
}
