//! gpui-kit 语言 provider seam 的产品适配器：把平台中性 `LanguageService` 结果翻成
//! gpui-kit 认识的 `lsp_types` 值；LSP 协议类型只在这一层与 `gpui-kit` 的 provider trait 边界出现。

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::anyhow;
use keyide_platform::document::WorkspaceEditGuard;
use keyide_platform::language::{
    CodeAction as PlatformCodeAction, CompletionContext, CompletionItem, CompletionKind,
    Diagnostic as PlatformDiagnostic, InlayHint as PlatformInlayHint,
    InlayHintKind as PlatformInlayHintKind, LanguageService, LineColumn, PsiService, SemanticToken,
    SemanticTokensLegend, TextRange, WorkspaceEdit,
};
use keyide_platform::tasks::CancelToken;
use keyide_ui::api::kit::component::highlighter::Diagnostic as EditorDiagnostic;
use keyide_ui::api::kit::component::input::{
    CodeActionProvider, CompletionProvider, DefinitionProvider,
    DocumentRangeSemanticTokensProvider, EditorState, HoverProvider, InlayHintProvider, Rope,
};
use keyide_ui::api::kit::{App, AppContext, Entity, Task, WeakEntity, Window};
use lsp_types as lsp;

use keyide_platform::language::router::{LanguageFeatureRouter, RoutedLocation};
use keyide_ui::api::editor::session::EditorSession;

fn neutral_position(rope: &Rope, offset: usize) -> LineColumn {
    keyide_platform::language::byte_offset_to_line_column(&rope.to_string(), offset)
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
        .and_then(|text| keyide_platform::serde_json::from_str(text).ok());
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
        character: keyide_platform::language::line_column_to_char_column(text, position),
    }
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
        let start = keyide_platform::language::line_column_to_char_column(text, token.range.start);
        let end = keyide_platform::language::line_column_to_char_column(text, token.range.end);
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

// Globally distinct receipt generations also reject rows left over after provider reinstall.
static NEXT_CODE_ACTION_GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct CodeActionRequests {
    generation: u64,
    ready: Option<CodeActionBatch>,
}

impl CodeActionRequests {
    fn take(
        &mut self,
        generation: u64,
        index: usize,
    ) -> Option<(WorkspaceEditGuard, CodeActionEffect)> {
        if self.generation != generation || index >= self.ready.as_ref()?.effects.len() {
            return None;
        }
        let CodeActionBatch { guard, mut effects } = self.ready.take()?;
        Some((guard, effects.swap_remove(index)))
    }
}

struct CodeActionBatch {
    guard: WorkspaceEditGuard,
    effects: Vec<CodeActionEffect>,
}

struct CodeActionEffect {
    edit: WorkspaceEdit,
    grazi: Option<GraziException>,
}

struct GraziException {
    word: String,
    data: String,
}

impl GraziException {
    fn from_data(data: String) -> Option<Self> {
        let value: keyide_platform::serde_json::Value =
            keyide_platform::serde_json::from_str(&data).ok()?;
        let word = value.get("grazi_exception")?.as_str()?.trim();
        (!word.is_empty()).then(|| Self {
            word: word.to_owned(),
            data,
        })
    }
}

impl CodeActionBatch {
    fn menu_item(&mut self, generation: u64, action: PlatformCodeAction) -> lsp::CodeAction {
        let mut item = lsp::CodeAction {
            title: action.title,
            kind: action.kind.map(lsp::CodeActionKind::from),
            is_preferred: action.is_preferred.then_some(true),
            ..Default::default()
        };
        if let Some(reason) = action.disabled_reason {
            item.disabled = Some(lsp::CodeActionDisabled { reason });
            return item;
        }

        let edit = action.workspace_edit.unwrap_or_default();
        let grazi = action.data.and_then(GraziException::from_data);
        if edit.is_empty() && grazi.is_none() {
            item.disabled = Some(lsp::CodeActionDisabled {
                reason: "不支持没有文本编辑的代码操作".into(),
            });
            return item;
        }

        // gpui-kit only carries a menu receipt. Keep the original transaction, including
        // constraints on other files, out of its LSP payload.
        item.data = Some(keyide_platform::serde_json::json!([
            generation,
            self.effects.len()
        ]));
        self.effects.push(CodeActionEffect { edit, grazi });
        item
    }
}

pub(crate) struct LspCodeActionProvider {
    service: Arc<dyn LanguageService>,
    path: Rc<Path>,
    session: WeakEntity<EditorSession>,
    requests: Rc<RefCell<CodeActionRequests>>,
}

impl CodeActionProvider for LspCodeActionProvider {
    fn id(&self) -> keyide_ui::api::kit::SharedString {
        "keyide.lsp.code_action".into()
    }

    fn code_actions(
        &self,
        state: Entity<EditorState>,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Vec<lsp::CodeAction>>> {
        let generation = NEXT_CODE_ACTION_GENERATION.fetch_add(1, Ordering::Relaxed);
        *self.requests.borrow_mut() = CodeActionRequests {
            generation,
            ready: None,
        };

        let Some(session) = self.session.upgrade() else {
            return Task::ready(Err(anyhow!("编辑器会话已关闭")));
        };
        let session = session.read(cx);
        let Some(index) = session.open_index(&self.path) else {
            return Task::ready(Err(anyhow!("源文件已关闭，请重新获取代码操作")));
        };
        let document = session.tabs()[index].document();
        let text = document.text();
        let rope = state.read(cx).text();
        let mut rest = text;
        // A document update from another view can precede this editor's projection of it.
        if rope.len() != text.len()
            || !rope.chunks().all(|chunk| {
                let Some(tail) = rest.strip_prefix(chunk) else {
                    return false;
                };
                rest = tail;
                true
            })
        {
            return Task::ready(Err(anyhow!("编辑器内容正在同步，请重新获取代码操作")));
        }
        let range = TextRange::new(
            keyide_platform::language::byte_offset_to_line_column(text, range.start),
            keyide_platform::language::byte_offset_to_line_column(text, range.end),
        );
        drop(document);

        let guard = match session.begin_workspace_edit(&self.path, cx) {
            Ok(guard) => guard,
            Err(error) => return Task::ready(Err(anyhow!("{error}"))),
        };
        if let Err(error) = session.sync_language_documents(&self.path, &self.service) {
            return Task::ready(Err(anyhow!("{error}")));
        }

        let future = self.service.code_actions(&self.path, range);
        let requests = Rc::downgrade(&self.requests);
        cx.foreground_executor().spawn(async move {
            let response = future.await;
            let Some(requests) = requests.upgrade() else {
                return Ok(Vec::new());
            };
            let mut requests = requests.borrow_mut();
            if requests.generation != generation {
                return Ok(Vec::new());
            }
            let mut batch = CodeActionBatch {
                guard,
                effects: Vec::new(),
            };
            let items = response
                .map_err(|error| anyhow!("{error}"))?
                .into_iter()
                .map(|action| batch.menu_item(generation, action))
                .collect();
            if !batch.effects.is_empty() {
                requests.ready = Some(batch);
            }
            Ok(items)
        })
    }

    fn perform_code_action(
        &self,
        _state: Entity<EditorState>,
        action: lsp::CodeAction,
        _push_to_history: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<()>> {
        let lsp::CodeAction { data, disabled, .. } = action;
        let requests = Rc::downgrade(&self.requests);
        let session = self.session.clone();
        let service = self.service.clone();
        let path = self.path.clone();

        // gpui-kit invokes the provider while the source EditorState is leased. Apply on the
        // next task so the session can project the committed transaction into that editor too.
        window.spawn(cx, async move |cx| {
            cx.update(|window, cx| {
                let result: anyhow::Result<()> = (|| {
                    if let Some(disabled) = disabled {
                        return Err(anyhow!("{}", disabled.reason));
                    }
                    let (generation, index): (u64, usize) = data
                        .and_then(|data| keyide_platform::serde_json::from_value(data).ok())
                        .ok_or_else(|| anyhow!("代码操作缺少有效凭据"))?;
                    let requests = requests
                        .upgrade()
                        .ok_or_else(|| anyhow!("代码操作已失效，请重新获取"))?;
                    let (guard, effect) = requests
                        .borrow_mut()
                        .take(generation, index)
                        .ok_or_else(|| anyhow!("代码操作已失效，请重新获取"))?;
                    let session = session
                        .upgrade()
                        .ok_or_else(|| anyhow!("编辑器会话已关闭"))?;
                    session
                        .update(cx, |session, cx| {
                            session.apply_workspace_edit(&guard, &effect.edit, window, cx)
                        })
                        .map_err(|error| anyhow!("{error}"))?;
                    if let Some(grazi) = effect.grazi {
                        // An empty workspace edit still validates a Grazi-only action's guard.
                        persist_grazi_exception(&grazi.word, cx);
                        service.apply_code_action_data(&grazi.data);
                        session.update(cx, |session, cx| {
                            session.refresh_pulled_diagnostics(&path, cx);
                        });
                    }
                    Ok(())
                })();
                if let Err(error) = &result {
                    keyide_ui::api::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::LANGUAGE_GROUP,
                        format!("无法应用代码操作：{error}"),
                    );
                }
                result
            })?
        })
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
        let application = keyide_ui::api::host::current_application(cx);
        let visibility = keyide_ui::api::settings::schema::lsp_inlay_hint_visibility(
            application
                .as_ref()
                .map(|application| application.settings_service()),
        );
        if !(visibility.parameters || visibility.types || visibility.other) {
            return Task::ready(Ok(Vec::new()));
        }

        let text_string = text.to_string();
        let start =
            keyide_platform::language::byte_offset_to_line_column(&text_string, range.start);
        let end = keyide_platform::language::byte_offset_to_line_column(&text_string, range.end);
        let future = self
            .service
            .inlay_hints(&self.path, TextRange::new(start, end));
        cx.foreground_executor().spawn(async move {
            let hints = future.await.map_err(|err| anyhow!("{err}"))?;
            Ok(hints
                .into_iter()
                .filter(|hint| match hint.kind {
                    Some(PlatformInlayHintKind::Parameter) => visibility.parameters,
                    Some(PlatformInlayHintKind::Type) => visibility.types,
                    Some(PlatformInlayHintKind::Other) | None => visibility.other,
                })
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
        let alphabetical =
            keyide_ui::api::host::current_application(cx).is_some_and(|application| {
                keyide_ui::api::settings::schema::completion_popup_alphabetical(
                    application.settings_service(),
                )
            });
        cx.foreground_executor().spawn(async move {
            let mut items = future.await.map_err(|err| anyhow!("{err}"))?;
            if alphabetical {
                items.sort_by_cached_key(|item| item.label.to_lowercase());
            }
            let items = resolve_completion_items(&service, items).await;
            Ok(lsp::CompletionResponse::Array(
                items.into_iter().map(completion_item).collect(),
            ))
        })
    }

    fn is_completion_trigger(&self, _offset: usize, new_text: &str, cx: &mut App) -> bool {
        new_text
            .chars()
            .last()
            .is_some_and(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.' | ':' | '!'))
            && keyide_ui::api::host::current_application(cx).is_none_or(|application| {
                keyide_ui::api::settings::schema::completion_popup_on_typing(
                    application.settings_service(),
                )
            })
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

fn routed_location_link(location: RoutedLocation) -> anyhow::Result<lsp::LocationLink> {
    let uri_text = keyide_platform::language::path_to_file_uri(&location.path)
        .ok_or_else(|| anyhow!("无法转换为 file URI: {}", location.path.display()))?;
    let target_uri = lsp::Uri::from_str(&uri_text).map_err(|err| anyhow!("URI 无效: {err}"))?;
    Ok(lsp::LocationLink {
        origin_selection_range: None,
        target_uri,
        target_range: lsp_range(location.range),
        target_selection_range: lsp_range(location.selection_range),
    })
}

/// 定义跳转 provider：经统一 `LanguageFeatureRouter`，LSP 优先并带超时/失败回退 PSI。
pub(crate) struct RoutedDefinitionProvider {
    router: LanguageFeatureRouter,
    path: PathBuf,
}

impl DefinitionProvider for RoutedDefinitionProvider {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Vec<lsp::LocationLink>>> {
        let router = self.router.clone();
        let path = self.path.clone();
        let source = text.to_string();
        let background = cx.background_executor().clone();
        cx.background_executor().spawn(async move {
            let timeout = background.timer(router.timeout());
            let routed = router
                .definition(&path, &source, offset, 0, timeout, &CancelToken::new())
                .await;
            if let Some(reason) = routed.meta.failure_reason() {
                keyide_platform::debug_log::warn_with_fields(
                    "定义跳转路由降级",
                    [
                        ("feature", routed.meta.feature.as_str()),
                        ("source", routed.source().as_str()),
                        ("reason", reason),
                    ],
                );
            }
            routed
                .value
                .into_iter()
                .map(routed_location_link)
                .collect::<anyhow::Result<Vec<_>>>()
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
        keyide_ui::api::notifications::warning(
            window,
            cx,
            keyide_platform::notifications::LANGUAGE_GROUP,
            format!("无法跳转到定义：{error}"),
        );
    }
    true
}

/// 把平台中性诊断换算成 gpui-kit `DiagnosticSet` 能接受的条目：
/// 把平台诊断快照转成 gpui-kit `DiagnosticSet` 能接收的条目（委托通用编辑器层）。
#[allow(dead_code)]
pub fn editor_diagnostics(text: &str, diagnostics: &[PlatformDiagnostic]) -> Vec<EditorDiagnostic> {
    keyide_ui::api::editor::highlighter::editor_diagnostics(text, diagnostics)
}

fn persist_grazi_exception(word: &str, cx: &mut App) {
    let Some(application) = keyide_ui::api::host::current_application(cx) else {
        return;
    };
    let settings = application.settings_service();
    let key = keyide_platform::product_settings_key_prefix!("editor.grazi.suppressed");
    let mut items = settings
        .get_raw(key)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();
    if !items
        .iter()
        .any(|item| item.as_str().is_some_and(|item| item == word))
    {
        items.push(keyide_platform::serde_json::json!(word));
        let _ = settings.set_raw(
            key,
            keyide_platform::settings::SettingScope::Application,
            keyide_platform::serde_json::Value::Array(items),
        );
    }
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
    let definition: Rc<dyn DefinitionProvider> = Rc::new(RoutedDefinitionProvider {
        router: LanguageFeatureRouter::new(
            Some(service.clone()),
            psi,
            language_id.unwrap_or_default(),
        ),
        path: path.to_path_buf(),
    });
    let code_actions = Rc::new(LspCodeActionProvider {
        service: service.clone(),
        path: Rc::from(path),
        session: session.clone(),
        requests: Rc::default(),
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
    let definition: Rc<dyn DefinitionProvider> = Rc::new(RoutedDefinitionProvider {
        router: LanguageFeatureRouter::new(None, Some(psi), language_id),
        path: path.to_path_buf(),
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
    use keyide_platform::language::{CompletionItem, Location};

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
        assert_eq!(
            item.data,
            Some(keyide_platform::serde_json::json!({"id": 7}))
        );
    }

    #[gpui_kit::test]
    fn install_wires_code_actions_inlay_hints_and_semantic_tokens(
        cx: &mut keyide_ui::api::kit::TestAppContext,
    ) {
        use keyide_platform::language::{LanguageCapabilities, SemanticTokensLegend};
        use keyide_ui::api::kit::{
            AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, Render, Window, div,
            px, size,
        };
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

    #[gpui_kit::test]
    fn code_actions_apply_only_the_current_guarded_receipt(
        cx: &mut keyide_ui::api::kit::TestAppContext,
    ) {
        use keyide_platform::language::{FileEdit, LanguageFuture, TextEdit};
        use keyide_ui::api::kit::component::Root;
        use keyide_ui::api::kit::{AnyWindowHandle, Context, IntoElement, Render, div, px, size};

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }

        struct TempFiles(PathBuf);
        impl Drop for TempFiles {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        struct Fixes {
            edits: WorkspaceEdit,
            grazi_applications: AtomicU64,
        }
        impl LanguageService for Fixes {
            fn code_actions(
                &self,
                _path: &Path,
                _range: TextRange,
            ) -> LanguageFuture<Vec<PlatformCodeAction>> {
                let edits = self.edits.clone();
                Box::pin(async move {
                    Ok(vec![
                        PlatformCodeAction {
                            title: "Replace in three files".into(),
                            kind: Some("quickfix".into()),
                            workspace_edit: Some(edits),
                            disabled_reason: None,
                            is_preferred: true,
                            data: None,
                        },
                        PlatformCodeAction {
                            title: "Unsupported action".into(),
                            kind: None,
                            workspace_edit: None,
                            disabled_reason: None,
                            is_preferred: false,
                            data: Some(r#"{"unrecognized":true}"#.into()),
                        },
                        PlatformCodeAction {
                            title: "Suppress Grazi warning".into(),
                            kind: None,
                            workspace_edit: None,
                            disabled_reason: None,
                            is_preferred: false,
                            data: Some(r#"{"grazi_exception":"old"}"#.into()),
                        },
                    ])
                })
            }

            fn apply_code_action_data(&self, _data: &str) {
                self.grazi_applications.fetch_add(1, Ordering::Relaxed);
            }
        }

        let temp = TempFiles(std::env::temp_dir().join(format!(
            "keyide-provider-code-actions-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )));
        let project_dir = temp.0.join("project");
        std::fs::create_dir_all(&project_dir).unwrap();
        let source = project_dir.join("source.txt");
        let sibling = project_dir.join("sibling.txt");
        let closed = project_dir.join("closed.txt");
        std::fs::write(&source, "😀old\n").unwrap();
        std::fs::write(&sibling, "old\n").unwrap();
        std::fs::write(&closed, "old\n").unwrap();

        let application = keyide_platform::Application::new(temp.0.join("config"));
        let project = application.open_folder(&project_dir).unwrap();
        let session = cx.update(|cx| {
            gpui_kit::init(cx);
            cx.new(|cx| EditorSession::new_with_project(&project, cx))
        });
        let window: AnyWindowHandle = cx
            .open_window(size(px(400.), px(300.)), |window, cx| {
                let host = cx.new(|_| Host);
                Root::new(host, window, cx)
            })
            .into();
        let (source_editor, sibling_editor) = cx
            .update_window(window, |_, window, cx| {
                session.update(cx, |session, cx| {
                    let vfs = project.vfs();
                    session.open_file(&source, &vfs, window, cx).unwrap();
                    session.open_file(&sibling, &vfs, window, cx).unwrap();
                    (
                        session.tabs()[0].editor().clone(),
                        session.tabs()[1].editor().clone(),
                    )
                })
            })
            .unwrap();
        let change = |path: &Path, first_column| {
            FileEdit::new(
                path.to_path_buf(),
                vec![TextEdit {
                    range: TextRange::new(
                        LineColumn::new(0, first_column),
                        LineColumn::new(0, first_column + 3),
                    ),
                    new_text: "new".into(),
                }],
            )
        };
        let mut sibling_change = change(&sibling, 0);
        sibling_change.expected_text = Some("old!\n".into());
        let service = Arc::new(Fixes {
            edits: WorkspaceEdit {
                changes: vec![change(&source, 2), sibling_change, change(&closed, 0)],
            },
            grazi_applications: AtomicU64::new(0),
        });
        cx.update(|cx| {
            install(
                &source_editor,
                &source,
                None,
                service.clone(),
                None,
                session.downgrade(),
                cx,
            );
        });
        let provider =
            cx.update(|cx| source_editor.read(cx).lsp().code_action_providers[0].clone());
        let request = |window: &mut Window, cx: &mut App| {
            provider.code_actions(source_editor.clone(), 0..0, window, cx)
        };
        let perform = |action, cx: &mut keyide_ui::api::kit::TestAppContext| {
            let task = cx
                .update_window(window, |_, window, cx| {
                    source_editor.update(cx, |_, cx| {
                        provider.perform_code_action(
                            source_editor.clone(),
                            action,
                            true,
                            window,
                            cx,
                        )
                    })
                })
                .unwrap();
            cx.foreground_executor().block_test(task)
        };

        // Changing another open target after the request, before it can return, invalidates the
        // whole edit; neither the source editor nor the closed file may get a partial change.
        let stale = cx
            .update_window(window, |_, window, cx| {
                let task = request(window, cx);
                sibling_editor.update(cx, |state, cx| state.replace_all("old!\n", window, cx));
                task
            })
            .unwrap();
        let stale_action = cx
            .foreground_executor()
            .block_test(stale)
            .unwrap()
            .remove(0);
        assert!(perform(stale_action, cx).is_err());
        assert_eq!(
            cx.update(|cx| source_editor.read(cx).value().to_string()),
            "😀old\n"
        );
        assert_eq!(std::fs::read_to_string(&closed).unwrap(), "old\n");

        let displayed = cx
            .update_window(window, |_, window, cx| request(window, cx))
            .unwrap();
        let old_action = cx
            .foreground_executor()
            .block_test(displayed)
            .unwrap()
            .remove(0);
        let (obsolete, latest) = cx
            .update_window(window, |_, window, cx| {
                (request(window, cx), request(window, cx))
            })
            .unwrap();
        let mut menu = cx.foreground_executor().block_test(latest).unwrap();
        assert!(
            cx.foreground_executor()
                .block_test(obsolete)
                .unwrap()
                .is_empty()
        );
        assert!(perform(old_action, cx).is_err());
        assert!(menu[1].disabled.is_some());
        assert!(perform(menu.remove(1), cx).is_err());

        let mut action = menu.remove(0);
        // The gpui-kit row is not authoritative: even an edit on that row must be ignored.
        action.edit = Some(lsp::WorkspaceEdit {
            document_changes: Some(lsp::DocumentChanges::Edits(vec![lsp::TextDocumentEdit {
                text_document: lsp::OptionalVersionedTextDocumentIdentifier {
                    uri: keyide_platform::language::path_to_file_uri(&source)
                        .unwrap()
                        .parse()
                        .unwrap(),
                    version: None,
                },
                edits: vec![lsp::OneOf::Left(lsp::TextEdit {
                    range: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 0)),
                    new_text: "menu preview".into(),
                })],
            }])),
            ..Default::default()
        });
        assert_eq!(action.title, "Replace in three files");
        assert_eq!(action.kind, Some(lsp::CodeActionKind::QUICKFIX));
        assert_eq!(action.is_preferred, Some(true));
        perform(action, cx).unwrap();
        cx.update(|cx| {
            assert_eq!(source_editor.read(cx).value().as_ref(), "😀new\n");
            assert_eq!(sibling_editor.read(cx).value().as_ref(), "new!\n");
        });
        assert_eq!(std::fs::read_to_string(&source).unwrap(), "😀old\n");
        assert_eq!(std::fs::read_to_string(&sibling).unwrap(), "old\n");
        assert_eq!(std::fs::read_to_string(&closed).unwrap(), "new\n");
        assert!(perform(menu.remove(0), cx).is_err());

        let stale_grazi = cx
            .update_window(window, |_, window, cx| {
                let task = request(window, cx);
                source_editor.update(cx, |state, cx| state.replace_all("😀new!\n", window, cx));
                task
            })
            .unwrap();
        let grazi = cx
            .foreground_executor()
            .block_test(stale_grazi)
            .unwrap()
            .remove(2);
        assert!(perform(grazi, cx).is_err());
        assert_eq!(service.grazi_applications.load(Ordering::Relaxed), 0);

        let current = cx
            .update_window(window, |_, window, cx| request(window, cx))
            .unwrap();
        let grazi = cx
            .foreground_executor()
            .block_test(current)
            .unwrap()
            .remove(2);
        perform(grazi, cx).unwrap();
        assert_eq!(service.grazi_applications.load(Ordering::Relaxed), 1);
        project.documents().discard_recovery(&source).unwrap();
        project.documents().discard_recovery(&sibling).unwrap();
    }

    #[gpui_kit::test]
    fn inlay_provider_applies_application_visibility_on_each_request(
        cx: &mut keyide_ui::api::kit::TestAppContext,
    ) {
        use keyide_platform::language::{LanguageCapabilities, LanguageFuture};
        use keyide_platform::serde_json::Value;
        use keyide_platform::settings::SettingScope;
        use keyide_ui::api::kit::{AnyWindowHandle, Context, IntoElement, Render, div, px, size};
        use keyide_ui::api::settings::schema::{
            LSP_OTHER_HINTS_KEY, LSP_PARAMETER_HINTS_KEY, LSP_TYPE_HINTS_KEY, register_schema,
        };
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }

        #[derive(Default)]
        struct HintService(AtomicUsize);
        impl LanguageService for HintService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    inlay_hints: true,
                    ..Default::default()
                }
            }

            fn inlay_hints(
                &self,
                _path: &Path,
                _range: TextRange,
            ) -> LanguageFuture<Vec<PlatformInlayHint>> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Box::pin(async {
                    Ok([
                        (Some(PlatformInlayHintKind::Parameter), "arg:"),
                        (Some(PlatformInlayHintKind::Type), ": i32"),
                        (Some(PlatformInlayHintKind::Other), "other"),
                        (None, "untyped"),
                    ]
                    .into_iter()
                    .map(|(kind, label)| PlatformInlayHint {
                        position: LineColumn::new(0, 0),
                        label: label.into(),
                        kind,
                        padding_left: false,
                        padding_right: false,
                        tooltip: None,
                    })
                    .collect())
                })
            }
        }

        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let config =
            std::env::temp_dir().join(format!("keyide-inlay-kinds-{}-{nonce}", std::process::id()));
        let application = keyide_platform::Application::new(&config);
        register_schema(&application).unwrap();
        cx.update(|cx| keyide_ui::api::host::install_application(cx, application.clone()));

        let service = Arc::new(HintService::default());
        let provider = LspInlayHintProvider {
            service: service.clone(),
            path: config.join("main.rs"),
        };
        let window: AnyWindowHandle = cx.open_window(size(px(400.), px(300.)), |_, _| Host).into();
        let request = |cx: &mut keyide_ui::api::kit::TestAppContext| {
            let task = cx
                .update_window(window, |_, window, cx| {
                    provider.inlay_hints(&Rope::from("f(x)"), 0..4, window, cx)
                })
                .unwrap();
            cx.foreground_executor()
                .block_test(task)
                .unwrap()
                .into_iter()
                .map(|hint| match hint.label {
                    lsp::InlayHintLabel::String(text) => text,
                    lsp::InlayHintLabel::LabelParts(parts) => {
                        parts.into_iter().map(|part| part.value).collect()
                    }
                })
                .collect::<Vec<_>>()
        };
        let disable = |key| {
            application
                .settings_service()
                .set_raw(key, SettingScope::Application, Value::Bool(false))
                .unwrap();
        };

        assert_eq!(request(cx), ["arg:", ": i32", "other", "untyped"]);
        disable(LSP_PARAMETER_HINTS_KEY);
        disable(LSP_OTHER_HINTS_KEY);
        assert_eq!(request(cx), [": i32"]);
        disable(LSP_TYPE_HINTS_KEY);
        assert!(request(cx).is_empty());
        assert_eq!(
            service.0.load(Ordering::Relaxed),
            2,
            "no requests with all kinds off"
        );
        std::fs::remove_dir_all(config).ok();
    }

    #[test]
    fn inlay_and_semantic_tokens_convert_for_editor_providers() {
        let text = "fn main() {\n    let 中文 = 1;\n}\n";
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
        cx: &mut keyide_ui::api::kit::TestAppContext,
    ) {
        use keyide_platform::language::{LanguageCapabilities, LanguageFuture};
        use keyide_ui::api::kit::{
            AnyWindowHandle, AppContext as _, Context, IntoElement, Render, Window, div, px, size,
        };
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
        let request = |cx: &mut gpui_kit::TestAppContext| {
            cx.update_window(window, |_, window, cx| {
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
            .expect("窗口更新")
        };
        assert!(cx.update(|cx| provider.is_completion_trigger(0, "f", cx)));
        let task = request(cx);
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

        let config = std::env::temp_dir().join(format!(
            "keyide-lsp-completion-prefs-{}",
            std::process::id()
        ));
        let application = keyide_platform::Application::new(&config);
        keyide_ui::api::settings::schema::register_schema(&application).unwrap();
        for (key, value) in [
            ("show_suggestions_as_you_type", false),
            ("sort_suggestions_alphabetically", true),
        ] {
            application
                .settings_service()
                .set_raw(
                    &format!("idea.settings.editor.code.completion.popup.{key}"),
                    keyide_platform::settings::SettingScope::Application,
                    keyide_platform::serde_json::Value::Bool(value),
                )
                .unwrap();
        }
        cx.update(|cx| keyide_ui::api::host::install_application(cx, application));
        assert!(!cx.update(|cx| provider.is_completion_trigger(0, "f", cx)));
        let task = request(cx);
        let response = cx.foreground_executor().block_test(task).unwrap();
        let lsp::CompletionResponse::Array(items) = response else {
            panic!("关闭自动弹出不应禁用显式补全");
        };
        assert_eq!(
            items
                .iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            ["bar", "baz", "foo"]
        );
        std::fs::remove_dir_all(config).ok();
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
        cx: &mut keyide_ui::api::kit::TestAppContext,
    ) {
        use keyide_platform::Application;
        use keyide_platform::language::{
            LanguageCapabilities, LanguageError, LanguageFuture, Location,
        };
        use keyide_ui::api::kit::{
            AnyWindowHandle, AppContext as _, Context, IntoElement, Render, Window, div, px, size,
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
        let file_types = vec![
            keyide_platform::file_types::FileTypeDescriptor::new("rust", "Rust")
                .with_extension("rs"),
        ];
        let languages = vec![
            keyide_platform::language::LanguageDescriptor::new(
                "rust",
                "Rust",
                [keyide_platform::vfs::FileType::new("rust")],
            )
            .with_syntax("rust"),
        ];
        let _receipt =
            keyide_language_pack_core::install_contributions(&app, file_types, languages)
                .expect("安装语言包");
        let project = app.open_folder(&project_root).expect("打开工程");
        assert!(project.index().update_file_text(&lib, lib_src));
        assert!(project.index().update_file_text(&main, main_src));
        let psi = project.psi();

        let helper_offset = main_src.find("helper").expect("helper offset");
        let rope = Rope::from(main_src);
        let window: AnyWindowHandle = cx.open_window(size(px(400.), px(300.)), |_, _| Host).into();
        let lsp_target = root.join("lsp_target.rs");
        let lsp_target_uri = keyide_platform::language::path_to_file_uri(&lsp_target).unwrap();

        let run_provider =
            |provider: &dyn DefinitionProvider, cx: &mut keyide_ui::api::kit::TestAppContext| {
                let task = cx
                    .update_window(window, |_, window, cx| {
                        provider.definitions(&rope, helper_offset, window, cx)
                    })
                    .expect("窗口更新");
                cx.foreground_executor()
                    .block_test(task)
                    .expect("定义请求完成")
            };

        let provider_for = |service: Arc<dyn LanguageService>, fallback: Option<PsiService>| {
            RoutedDefinitionProvider {
                router: LanguageFeatureRouter::new(Some(service), fallback, "rust"),
                path: main.clone(),
            }
        };

        // LSP 返回结果时优先使用 LSP 来源。
        let calls = Arc::new(Mutex::new(Vec::new()));
        let lsp_priority = provider_for(
            Arc::new(FakeDefinitionService {
                locations: vec![Location {
                    path: lsp_target.clone(),
                    range: TextRange::new(LineColumn::new(0, 1), LineColumn::new(0, 5)),
                }],
                fail: false,
                calls: Arc::clone(&calls),
            }),
            Some(psi.clone()),
        );
        let priority_links = run_provider(&lsp_priority, cx);
        assert_eq!(priority_links.len(), 1);
        assert_eq!(priority_links[0].target_uri.as_str(), lsp_target_uri);
        assert_eq!(calls.lock().unwrap().len(), 1);

        // LSP 不可用（错误）时回退 PSI 跨文件解析。
        let failing = provider_for(
            Arc::new(FakeDefinitionService {
                locations: Vec::new(),
                fail: true,
                calls: Arc::new(Mutex::new(Vec::new())),
            }),
            Some(psi.clone()),
        );
        let fallback_links = run_provider(&failing, cx);
        assert_eq!(fallback_links.len(), 1, "LSP 失败应回退 PSI");
        assert_eq!(
            keyide_platform::language::file_uri_to_path(fallback_links[0].target_uri.as_str()),
            Some(lib.clone())
        );

        // LSP 返回空结果时也回退 PSI（本地定义基线）。
        let empty = provider_for(
            Arc::new(FakeDefinitionService {
                locations: Vec::new(),
                fail: false,
                calls: Arc::new(Mutex::new(Vec::new())),
            }),
            Some(psi.clone()),
        );
        let empty_fallback = run_provider(&empty, cx);
        assert_eq!(empty_fallback.len(), 1);
        assert_eq!(
            keyide_platform::language::file_uri_to_path(empty_fallback[0].target_uri.as_str()),
            Some(lib.clone())
        );

        // 完全无 LSP 的 router PSI 路径也可用。
        let psi_only = RoutedDefinitionProvider {
            router: LanguageFeatureRouter::new(None, Some(psi.clone()), "rust"),
            path: main.clone(),
        };
        let psi_links = run_provider(&psi_only, cx);
        assert_eq!(psi_links.len(), 1);
        assert_eq!(
            keyide_platform::language::file_uri_to_path(psi_links[0].target_uri.as_str()),
            Some(lib.clone())
        );
        let helper_start = lib_src.find("helper").expect("lib helper");
        let expected_start =
            keyide_platform::language::byte_offset_to_line_column(lib_src, helper_start);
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
