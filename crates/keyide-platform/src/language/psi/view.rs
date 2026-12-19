//! PSI 文件视图与多语言注入（PSI-4，参考 IntelliJ `FileViewProvider` / `InjectedLanguageManager`）：
//! 主语言 `PsiFile` + 注入片段（独立语言 PSI/语法快照 + 宿主字节映射），
//! 提供局部↔宿主偏移换算、聚合语法快照（高亮/折叠/大纲）与注入诊断映射。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::language::{
    DocumentSymbol, FoldRange, LineColumn, SyntaxSnapshot, SyntaxSpan, TextRange,
};
use crate::tasks::CancelToken;

use super::provider::{PsiError, PsiParseInput, PsiProviderRegistry};
use super::service::normalize_outcome;
use super::types::{PsiByteRange, PsiDiagnostic, PsiFile};

/// 单宿主文件最多接受的注入片段数，防止异常查询/递归注入无限膨胀。
pub const MAX_PSI_INJECTIONS: usize = 64;

/// provider 产出的注入区域（宿主字节坐标）：`host_range` 是注入代码内容在宿主文本中的切片，
/// `container_range` 是包含围栏/标记的完整宿主区域（供折叠/导航/读只展示）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsiInjectionRegion {
    pub language_id: String,
    pub host_range: PsiByteRange,
    pub container_range: PsiByteRange,
    pub kind: Option<String>,
}

impl PsiInjectionRegion {
    pub fn new(
        language_id: impl Into<String>,
        host_range: PsiByteRange,
        container_range: PsiByteRange,
    ) -> Self {
        Self {
            language_id: language_id.into(),
            host_range,
            container_range,
            kind: None,
        }
    }

    pub fn with_kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }
}

/// 已解析的注入片段：语言、宿主映射、独立 PSI/语法快照与捕获来源的 provider revision。
#[derive(Clone, Debug)]
pub struct PsiInjectedFile {
    pub language_id: String,
    /// 注入代码内容在宿主文本中的字节范围；片段内坐标 `0..len` 映射到该范围。
    pub host_range: PsiByteRange,
    /// 包含围栏/标签的完整宿主范围（折叠、只读导航与注入归属判定）。
    pub container_range: PsiByteRange,
    pub kind: Option<String>,
    /// `host_range.start` 所在宿主行号（0 基），用于折叠行区间平移。
    pub host_start_line: u32,
    pub file: Arc<PsiFile>,
    pub syntax: Option<SyntaxSnapshot>,
    pub provider_revision: u64,
}

impl PsiInjectedFile {
    pub fn text<'a>(&self, host_text: &'a str) -> Option<&'a str> {
        self.host_range.slice(host_text)
    }

    /// 注入片段局部字节偏移 → 宿主字节偏移（越界夹到片段范围内）。
    pub fn local_to_host_offset(&self, local_offset: usize) -> usize {
        self.host_range
            .start
            .saturating_add(local_offset.min(self.host_range.len()))
    }

    /// 宿主字节偏移 → 注入片段局部偏移；不在片段内容范围内返回 `None`（端点允许）。
    pub fn host_to_local_offset(&self, host_offset: usize) -> Option<usize> {
        if host_offset < self.host_range.start || host_offset > self.host_range.end {
            return None;
        }
        Some(host_offset - self.host_range.start)
    }

    /// 注入片段局部字节范围 → 宿主字节范围。
    pub fn local_to_host_range(&self, range: PsiByteRange) -> PsiByteRange {
        let start = self.local_to_host_offset(range.start);
        let end = self.local_to_host_offset(range.end);
        PsiByteRange::new(start.min(end), start.max(end))
    }

    /// 宿主字节范围 → 注入片段局部范围；跨越片段边界返回 `None`。
    pub fn host_to_local_range(&self, host_range: PsiByteRange) -> Option<PsiByteRange> {
        if host_range.start > host_range.end
            || host_range.start < self.host_range.start
            || host_range.end > self.host_range.end
        {
            return None;
        }
        Some(PsiByteRange::new(
            host_range.start - self.host_range.start,
            host_range.end - self.host_range.start,
        ))
    }

    /// 片段是否包含指定宿主偏移（按容器范围判定，含围栏区域）。
    pub fn container_contains(&self, offset: usize) -> bool {
        offset >= self.container_range.start
            && offset < self.container_range.end.max(self.container_range.start + 1)
    }

    /// 片段代码内容是否包含指定宿主偏移。
    pub fn content_contains(&self, offset: usize) -> bool {
        offset >= self.host_range.start
            && offset < self.host_range.end.max(self.host_range.start + 1)
    }
}

/// 单文件 PSI 视图：主语言文件 + 注入片段集合。
#[derive(Clone, Debug)]
pub struct PsiFileView {
    pub path: PathBuf,
    pub host_language_id: String,
    pub document_version: u64,
    pub host: Arc<PsiFile>,
    pub host_syntax: Option<SyntaxSnapshot>,
    pub injections: Vec<PsiInjectedFile>,
}

impl PsiFileView {
    pub fn has_injections(&self) -> bool {
        !self.injections.is_empty()
    }

    /// 按宿主偏移查找所属注入容器（含围栏/标签区域）。
    pub fn injection_at_host_offset(&self, offset: usize) -> Option<&PsiInjectedFile> {
        self.injections
            .iter()
            .find(|injection| injection.container_contains(offset))
    }

    /// 按宿主偏移查找注入代码内容所在片段。
    pub fn injection_content_at_host_offset(&self, offset: usize) -> Option<&PsiInjectedFile> {
        self.injections
            .iter()
            .find(|injection| injection.content_contains(offset))
    }

    pub fn local_to_host_offset(
        &self,
        injection_index: usize,
        local_offset: usize,
    ) -> Option<usize> {
        self.injections
            .get(injection_index)
            .map(|injection| injection.local_to_host_offset(local_offset))
    }

    pub fn host_to_local_offset(
        &self,
        injection_index: usize,
        host_offset: usize,
    ) -> Option<usize> {
        self.injections
            .get(injection_index)
            .and_then(|injection| injection.host_to_local_offset(host_offset))
    }

    pub fn local_to_host_range(
        &self,
        injection_index: usize,
        range: PsiByteRange,
    ) -> Option<PsiByteRange> {
        self.injections
            .get(injection_index)
            .map(|injection| injection.local_to_host_range(range))
    }

    pub fn host_to_local_range(
        &self,
        injection_index: usize,
        range: PsiByteRange,
    ) -> Option<PsiByteRange> {
        self.injections
            .get(injection_index)
            .and_then(|injection| injection.host_to_local_range(range))
    }

    /// 聚合宿主与全部注入片段的语法快照：注入片段的高亮字节范围、折叠行与大纲符号
    /// 均平移映射到宿主坐标，注入大纲的 `detail` 标记 `[language]` 来源。
    pub fn aggregate_syntax(&self, host_text: &str) -> SyntaxSnapshot {
        let mut out = self
            .host_syntax
            .clone()
            .unwrap_or_else(|| SyntaxSnapshot::empty(&self.host_language_id));
        if out.language_id.is_empty() {
            out.language_id = self.host_language_id.clone();
        }
        if self.injections.is_empty() {
            return out;
        }
        let host_line_count = host_text.bytes().filter(|byte| *byte == b'\n').count() as u32 + 1;
        for injection in &self.injections {
            let Some(syntax) = &injection.syntax else {
                continue;
            };
            out.has_error |= syntax.has_error;
            for span in &syntax.highlights {
                let host_range = injection
                    .local_to_host_range(PsiByteRange::new(span.range.start, span.range.end));
                if host_range.start < host_range.end && host_range.end <= host_text.len() {
                    out.highlights.push(SyntaxSpan {
                        range: host_range.start..host_range.end,
                        capture: span.capture.clone(),
                    });
                }
            }
            for fold in &syntax.folds {
                let start_line = injection.host_start_line.saturating_add(fold.start_line);
                let end_line = injection
                    .host_start_line
                    .saturating_add(fold.end_line)
                    .min(host_line_count.saturating_sub(1));
                if end_line > start_line {
                    out.folds.push(FoldRange {
                        start_line,
                        end_line,
                    });
                }
            }
            let Some(injected_text) = injection.text(host_text) else {
                continue;
            };
            for symbol in &syntax.outline {
                out.outline.push(map_document_symbol(
                    symbol,
                    injection,
                    host_text,
                    injected_text,
                ));
            }
        }
        out.highlights
            .sort_by_key(|span| (span.range.start, span.range.end));
        out.folds
            .sort_by_key(|fold| (fold.start_line, fold.end_line));
        out.folds.dedup();
        sort_document_symbols(&mut out.outline);
        out
    }

    /// 注入片段 PSI 诊断映射到宿主字节坐标（供产品层转平台诊断/Problems）。
    pub fn injected_diagnostics_in_host(&self) -> Vec<PsiDiagnostic> {
        let mut out = Vec::new();
        for injection in &self.injections {
            for diagnostic in &injection.file.diagnostics {
                out.push(PsiDiagnostic {
                    range: injection.local_to_host_range(diagnostic.range),
                    severity: diagnostic.severity,
                    message: diagnostic.message.clone(),
                    code: diagnostic.code.clone(),
                });
            }
        }
        out
    }
}

/// 从宿主 `PsiFile` + 注入 provider 构建 [`PsiFileView`]（非递归，注入片段不再嵌套注入）。
#[derive(Clone)]
pub struct PsiFileViewProvider {
    registry: PsiProviderRegistry,
}

impl PsiFileViewProvider {
    pub fn new(registry: PsiProviderRegistry) -> Self {
        Self { registry }
    }

    pub fn build_view(
        &self,
        host: Arc<PsiFile>,
        host_syntax: Option<SyntaxSnapshot>,
        text: &str,
        cancel: &CancelToken,
    ) -> Result<PsiFileView, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let path = host.path.clone();
        let host_language_id = host.language_id.clone();
        let document_version = host.document_version;
        let host_provider = self
            .registry
            .provider_for(&host_language_id)
            .ok_or_else(|| PsiError::UnsupportedLanguage(host_language_id.clone()))?;
        let mut regions = host_provider.injection_regions(&host, text);
        regions.sort_by_key(|region| (region.host_range.start, region.host_range.end));
        let mut injections = Vec::new();
        let mut previous_end = 0usize;
        for region in regions {
            if injections.len() >= MAX_PSI_INJECTIONS {
                break;
            }
            if cancel.is_cancelled() {
                return Err(PsiError::Cancelled);
            }
            let language_id = region.language_id.trim().to_string();
            if language_id.is_empty() {
                continue;
            }
            let content = region.host_range;
            if content.start > content.end
                || content.end > text.len()
                || content.start < previous_end
                || content.end <= content.start
                || !text.is_char_boundary(content.start)
                || !text.is_char_boundary(content.end)
            {
                continue;
            }
            let container =
                valid_container_range(region.container_range, content, text).unwrap_or(content);
            let Some(provider) = self.registry.provider_for(&language_id) else {
                continue;
            };
            let slice = &text[content.start..content.end];
            let outcome = match provider.parse(
                &PsiParseInput {
                    path: &path,
                    language_id: &language_id,
                    document_version,
                    text: slice,
                },
                cancel,
            ) {
                Ok(outcome) => outcome,
                Err(PsiError::Cancelled) => return Err(PsiError::Cancelled),
                Err(_) => continue,
            };
            if cancel.is_cancelled() {
                return Err(PsiError::Cancelled);
            }
            let outcome = match normalize_outcome(
                outcome,
                &path,
                &language_id,
                document_version,
                provider.revision(),
            ) {
                Ok(outcome) => outcome,
                Err(_) => continue,
            };
            let host_start_line = text[..content.start]
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count() as u32;
            previous_end = content.end;
            injections.push(PsiInjectedFile {
                language_id,
                host_range: content,
                container_range: container,
                kind: region.kind,
                host_start_line,
                file: Arc::new(outcome.file),
                syntax: outcome.syntax,
                provider_revision: provider.revision(),
            });
        }
        Ok(PsiFileView {
            path,
            host_language_id,
            document_version,
            host,
            host_syntax,
            injections,
        })
    }

    /// 注入片段的 provider/revision 是否仍与当前注册表一致（缓存失效校验）。
    pub fn view_is_current(&self, view: &PsiFileView) -> bool {
        view.injections.iter().all(|injection| {
            self.registry
                .provider_for(&injection.language_id)
                .is_some_and(|provider| provider.revision() == injection.provider_revision)
        })
    }
}

fn valid_container_range(
    range: PsiByteRange,
    content: PsiByteRange,
    text: &str,
) -> Option<PsiByteRange> {
    if range.start <= range.end
        && range.end <= text.len()
        && range.start <= content.start
        && range.end >= content.end
        && text.is_char_boundary(range.start)
        && text.is_char_boundary(range.end)
    {
        Some(range)
    } else {
        None
    }
}

fn map_document_symbol(
    symbol: &DocumentSymbol,
    injection: &PsiInjectedFile,
    host_text: &str,
    injected_text: &str,
) -> DocumentSymbol {
    let map_range = |range: TextRange| {
        let start = line_column_to_byte_offset_utf16(injected_text, range.start);
        let end = line_column_to_byte_offset_utf16(injected_text, range.end);
        let local = PsiByteRange::new(start.min(end), start.max(end));
        let host = injection.local_to_host_range(local);
        TextRange::new(
            byte_offset_to_line_column_utf16(host_text, host.start),
            byte_offset_to_line_column_utf16(host_text, host.end),
        )
    };
    let detail = match symbol.detail.as_deref() {
        Some(detail) if !detail.is_empty() => {
            Some(format!("[{}] {}", injection.language_id, detail))
        }
        _ => Some(format!("[{}]", injection.language_id)),
    };
    DocumentSymbol {
        name: symbol.name.clone(),
        detail,
        kind: symbol.kind,
        range: map_range(symbol.range),
        selection_range: map_range(symbol.selection_range),
        children: symbol
            .children
            .iter()
            .map(|child| map_document_symbol(child, injection, host_text, injected_text))
            .collect(),
    }
}

fn sort_document_symbols(symbols: &mut [DocumentSymbol]) {
    symbols.sort_by_key(|symbol| {
        (
            symbol.range.start.line,
            symbol.range.start.character,
            symbol.range.end.line,
            symbol.range.end.character,
        )
    });
    for symbol in symbols {
        sort_document_symbols(&mut symbol.children);
    }
}

fn byte_offset_to_line_column_utf16(text: &str, offset: usize) -> LineColumn {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let character = text[line_start..offset]
        .chars()
        .map(|ch| ch.len_utf16() as u32)
        .sum();
    LineColumn::new(line, character)
}

fn line_column_to_byte_offset_utf16(text: &str, position: LineColumn) -> usize {
    let mut line_start = 0usize;
    for (line_index, line) in text.split_inclusive('\n').enumerate() {
        if line_index == position.line as usize {
            let content = line.strip_suffix('\n').unwrap_or(line);
            let mut utf16 = 0u32;
            for (byte_index, ch) in content.char_indices() {
                if utf16 >= position.character {
                    return line_start + byte_index;
                }
                utf16 += ch.len_utf16() as u32;
            }
            return line_start + content.len();
        }
        line_start += line.len();
    }
    text.len()
}

/// 沿路径查找宿主偏移所属的注入片段（便捷函数，供消费者快速判定）。
pub fn injection_for_host_offset(view: &PsiFileView, offset: usize) -> Option<&PsiInjectedFile> {
    view.injection_at_host_offset(offset)
}

/// 读取宿主文本中某注入片段的局部文本切片。
pub fn injected_text_slice<'a>(
    view: &'a PsiFileView,
    injection_index: usize,
    host_text: &'a str,
) -> Option<&'a str> {
    view.injections.get(injection_index)?.text(host_text)
}

/// 校验宿主与注入片段路径一致性（供视图契约测试/消费者断言）。
pub fn view_path(view: &PsiFileView) -> &Path {
    &view.path
}
