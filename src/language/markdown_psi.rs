//! 产品 Markdown PSI provider（PSI-4）：以简单 CommonMark 围栏规则识别代码块注入区域，
//! 宿主大纲/折叠由轻量 Markdown 扫描生成，内部代码由 `PsiService` 的文件视图按注入语言
//! 解析并聚合高亮/折叠/大纲（不引入额外 Markdown grammar 依赖）。

use keyide_platform::language::{
    DocumentSymbol, FoldRange, LineColumn, OutlineKind, PsiByteRange, PsiError, PsiFile,
    PsiInjectionProvider, PsiInjectionRegion, PsiLanguageProvider, PsiNode, PsiNodeId,
    PsiParseInput, PsiParseOutcome, PsiReferenceProvider, PsiRenameProvider, PsiResolveProvider,
    PsiStubProvider, PsiSymbol, PsiSymbolProvider, SyntaxSnapshot, TextRange,
};
use keyide_platform::tasks::CancelToken;

pub(crate) const MARKDOWN_PSI_REVISION: u64 = 1;

pub(crate) struct MarkdownPsiProvider;

impl MarkdownPsiProvider {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl PsiSymbolProvider for MarkdownPsiProvider {}
impl PsiResolveProvider for MarkdownPsiProvider {}
impl PsiReferenceProvider for MarkdownPsiProvider {}
impl PsiRenameProvider for MarkdownPsiProvider {}
impl PsiStubProvider for MarkdownPsiProvider {}

impl PsiInjectionProvider for MarkdownPsiProvider {
    fn injection_regions(&self, _file: &PsiFile, text: &str) -> Vec<PsiInjectionRegion> {
        scan_fenced_blocks(text)
            .into_iter()
            .filter_map(|block| {
                let language = block.language?;
                Some(
                    PsiInjectionRegion::new(
                        normalize_language(&language),
                        block.content_range,
                        block.container_range,
                    )
                    .with_kind("markdown.fenced_code"),
                )
            })
            .collect()
    }
}

impl PsiLanguageProvider for MarkdownPsiProvider {
    fn id(&self) -> &str {
        "keyide.markdown.psi"
    }

    fn languages(&self) -> Vec<String> {
        vec!["markdown".to_string()]
    }

    fn revision(&self) -> u64 {
        MARKDOWN_PSI_REVISION
    }

    fn parse(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let text = input.text;
        let blocks = scan_fenced_blocks(text);
        let headings = scan_headings(text);

        let root = PsiNode {
            id: PsiNodeId::ROOT,
            kind: "document".to_string(),
            parent: None,
            children: Vec::new(),
            range: PsiByteRange::new(0, text.len()),
            named: true,
        };
        let mut nodes = vec![root];
        for block in &blocks {
            let id = PsiNodeId(u32::try_from(nodes.len()).unwrap_or(u32::MAX));
            nodes.push(PsiNode {
                id,
                kind: "fenced_code_block".to_string(),
                parent: Some(PsiNodeId::ROOT),
                children: Vec::new(),
                range: block.container_range,
                named: true,
            });
            nodes[0].children.push(id);
        }

        let mut file = PsiFile::new(
            input.path,
            input.language_id,
            input.document_version,
            MARKDOWN_PSI_REVISION,
            text.len(),
            nodes[0].clone(),
            nodes,
        );
        let mut symbols = Vec::new();
        let mut outline = Vec::new();
        for heading in headings {
            let selection = heading.text_range;
            symbols.push(PsiSymbol {
                name: heading.text.clone(),
                kind: OutlineKind::Other,
                range: PsiByteRange::new(heading.line_start, heading.line_end),
                selection_range: PsiByteRange::new(selection.start, selection.end),
                detail: None,
                parent: None,
                node: None,
            });
            outline.push(DocumentSymbol {
                name: heading.text,
                detail: None,
                kind: OutlineKind::Other,
                range: text_range_from_bytes(text, heading.line_start, heading.line_end),
                selection_range: text_range_from_bytes(text, selection.start, selection.end),
                children: Vec::new(),
            });
        }
        file.symbols = symbols;
        let mut folds = Vec::new();
        for block in &blocks {
            if block.end_line > block.start_line {
                folds.push(FoldRange {
                    start_line: block.start_line,
                    end_line: block.end_line,
                });
            }
        }
        let snapshot = SyntaxSnapshot {
            language_id: input.language_id.to_string(),
            highlights: Vec::new(),
            folds,
            outline,
            has_error: false,
        };
        Ok(PsiParseOutcome {
            file,
            syntax: Some(snapshot),
        })
    }
}

struct FencedBlock {
    language: Option<String>,
    content_range: PsiByteRange,
    container_range: PsiByteRange,
    start_line: u32,
    end_line: u32,
}

struct Heading {
    text: String,
    text_range: PsiByteRange,
    line_start: usize,
    line_end: usize,
}

struct LineSlice<'a> {
    start: usize,
    end: usize,
    content: &'a str,
}

fn split_lines(text: &str) -> Vec<LineSlice<'_>> {
    let mut lines = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        let without_newline = line.strip_suffix('\n').unwrap_or(line);
        lines.push(LineSlice {
            start: offset,
            end,
            content: without_newline
                .strip_suffix('\r')
                .unwrap_or(without_newline),
        });
        offset = end;
    }
    if offset < text.len() {
        lines.push(LineSlice {
            start: offset,
            end: text.len(),
            content: &text[offset..],
        });
    }
    lines
}

fn parse_opening_fence(content: &str) -> Option<(char, usize, String)> {
    let trimmed = content.trim_start_matches([' ', '\t']);
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|ch| *ch == marker).count();
    if count < 3 {
        return None;
    }
    let rest = &trimmed[count..];
    if marker == '`' && rest.contains('`') {
        return None;
    }
    Some((marker, count, rest.trim().to_string()))
}

fn is_closing_fence(content: &str, marker: char, min_count: usize) -> bool {
    let trimmed = content.trim();
    if !trimmed.starts_with(marker) {
        return false;
    }
    let count = trimmed.chars().take_while(|ch| *ch == marker).count();
    count >= min_count && trimmed[count..].trim().is_empty()
}

fn scan_fenced_blocks(text: &str) -> Vec<FencedBlock> {
    let lines = split_lines(text);
    let mut blocks = Vec::new();
    let mut index = 0usize;
    while index < lines.len() {
        let line = &lines[index];
        let Some((marker, marker_len, info)) = parse_opening_fence(line.content) else {
            index += 1;
            continue;
        };
        let language = info
            .split_whitespace()
            .next()
            .map(str::to_string)
            .filter(|language| !language.is_empty());
        let content_start = line.end;
        let mut closing_index = None;
        let mut cursor = index + 1;
        while cursor < lines.len() {
            if is_closing_fence(lines[cursor].content, marker, marker_len) {
                closing_index = Some(cursor);
                break;
            }
            cursor += 1;
        }
        let (content_end, container_end, end_line, next_index) = match closing_index {
            Some(closing) => (
                lines[closing].start,
                lines[closing].end,
                u32::try_from(closing).unwrap_or(u32::MAX),
                closing + 1,
            ),
            None => (
                text.len(),
                text.len(),
                u32::try_from(lines.len().saturating_sub(1)).unwrap_or(u32::MAX),
                lines.len(),
            ),
        };
        let content_end = content_end.max(content_start);
        if content_start < content_end {
            blocks.push(FencedBlock {
                language,
                content_range: PsiByteRange::new(content_start, content_end),
                container_range: PsiByteRange::new(line.start, container_end),
                start_line: u32::try_from(index).unwrap_or(u32::MAX),
                end_line,
            });
        }
        index = next_index;
    }
    blocks
}

fn scan_headings(text: &str) -> Vec<Heading> {
    let mut headings = Vec::new();
    let lines = split_lines(text);
    for line in lines {
        let content = line.content;
        let trimmed = content.trim_start_matches([' ', '\t']);
        let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
        if !(1..=6).contains(&hashes) {
            continue;
        }
        let rest = &trimmed[hashes..];
        if !rest.starts_with(' ') && !rest.starts_with('\t') {
            continue;
        }
        let leading_ws = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        let text_start_in_content = content.len() - trimmed.len() + hashes + leading_ws;
        let raw_text = rest.trim();
        let heading_text = raw_text.trim_end_matches('#').trim();
        if heading_text.is_empty() {
            continue;
        }
        let text_start = line.start + text_start_in_content;
        let text_end = text_start + heading_text.len();
        headings.push(Heading {
            text: heading_text.to_string(),
            text_range: PsiByteRange::new(text_start, text_end),
            line_start: line.start,
            line_end: line.end,
        });
    }
    headings
}

fn normalize_language(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "rs" | "rust" => "rust".to_string(),
        "c" | "h" => "c".to_string(),
        "cpp" | "c++" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp".to_string(),
        "md" | "markdown" => "markdown".to_string(),
        other => other.to_string(),
    }
}

fn text_range_from_bytes(text: &str, start: usize, end: usize) -> TextRange {
    TextRange::new(
        byte_offset_to_line_column(text, start),
        byte_offset_to_line_column(text, end),
    )
}

fn byte_offset_to_line_column(text: &str, offset: usize) -> LineColumn {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_fences_and_headings_scan_with_aliases_and_unclosed_fence() {
        let text = "# Title\n\n```rs\nfn main() {}\n```\n\n~~~ c++\nint x;\n~~~\n# Second\n```python\nprint(1)\n";
        let blocks = scan_fenced_blocks(text);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].language.as_deref(), Some("rs"));
        assert_eq!(normalize_language("rs"), "rust");
        assert_eq!(normalize_language("C++"), "cpp");
        assert_eq!(blocks[0].content_range.slice(text), Some("fn main() {}\n"));
        assert_eq!(
            blocks[0].container_range.slice(text),
            Some("```rs\nfn main() {}\n```\n")
        );
        assert_eq!(blocks[1].language.as_deref(), Some("c++"));
        assert_eq!(blocks[2].language.as_deref(), Some("python"));
        assert_eq!(blocks[2].content_range.slice(text), Some("print(1)\n"));

        let headings = scan_headings(text);
        assert_eq!(
            headings
                .iter()
                .map(|heading| heading.text.as_str())
                .collect::<Vec<_>>(),
            ["Title", "Second"]
        );
        assert_eq!(headings[0].text_range.slice(text), Some("Title"));
    }
}
