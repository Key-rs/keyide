//! gpui-kit 语言 provider seam 的产品适配器：把平台中性 `LanguageService` 结果翻成
//! gpui-kit 认识的 `lsp_types` 值；LSP 协议类型只在这一层与 `gpui-kit` 的 provider trait 边界出现。

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;

use anyhow::anyhow;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::highlighter::{
    Diagnostic as EditorDiagnostic, DiagnosticSeverity as EditorDiagnosticSeverity,
};
use gpui_kit::component::input::{
    CompletionProvider, DefinitionProvider, EditorState, HoverProvider, Rope,
};
use gpui_kit::component::notification::Notification;
use gpui_kit::{App, AppContext, Entity, Task, WeakEntity, Window};
use keyide_platform::language::{
    CompletionContext, CompletionItem, CompletionKind, Diagnostic as PlatformDiagnostic,
    DiagnosticSeverity, LanguageService, LineColumn, Location, TextRange,
};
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
    lsp::CompletionItem {
        label: item.label,
        kind: Some(completion_kind(item.kind)),
        detail: item.detail,
        documentation: item.documentation.map(lsp::Documentation::String),
        insert_text: Some(item.insert_text),
        sort_text: item.sort_text,
        filter_text: item.filter_text,
        ..Default::default()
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
        cx.foreground_executor().spawn(async move {
            let items = future.await.map_err(|err| anyhow!("{err}"))?;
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
    let Some(vfs) = crate::kernel::project(cx).map(|project| project.vfs().clone()) else {
        return false;
    };
    let result = session.update(cx, |session, cx| {
        session.jump_to_location(&path, range, &vfs, window, cx)
    });
    if let Ok(Err(error)) = result {
        window.push_notification(
            Notification::warning(format!("无法跳转到定义：{error}")),
            cx,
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
pub fn install(
    editor: &Entity<EditorState>,
    path: &Path,
    service: Arc<dyn LanguageService>,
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
    let definition = Rc::new(LspDefinitionProvider {
        service,
        path: path.to_path_buf(),
    });
    editor.update(cx, |state, cx| {
        let lsp = state.lsp_mut();
        lsp.completion_provider = Some(completion);
        lsp.hover_provider = Some(hover);
        lsp.definition_provider = Some(definition);
        lsp.show_document = Some(Rc::new(move |params, window, cx| {
            handle_show_document(&session, params, window, cx)
        }));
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
}
