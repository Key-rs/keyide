use std::{collections::BTreeMap, fmt, ops::Range};

use serde::{Deserialize, Deserializer, de};
use serde_json::{Map, Number, Value};
use serde_saphyr::granit_parser::{self, Event, Parser};
use serde_saphyr::{Error, Location, Spanned};

use super::{
    Diagnostic, DiagnosticSeverity, JSON_SCHEMA_DIAGNOSTIC_SOURCE, LineColumn, SpanKind, SpanTree,
    TextRange, byte_offset_to_line_column,
};

pub(super) fn schema_directive(text: &str) -> Option<&str> {
    without_bom(text)
        .lines()
        .map(str::trim)
        .take_while(|line| line.is_empty() || line.starts_with('#'))
        .find_map(|line| {
            let schema = line
                .strip_prefix('#')?
                .trim_start()
                .strip_prefix("yaml-language-server:")?
                .trim_start()
                .strip_prefix("$schema")?
                .trim_start()
                .strip_prefix('=')?
                .trim();
            (!schema.is_empty()).then_some(schema)
        })
}

fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub(super) fn documents(
    text: &str,
) -> impl Iterator<Item = Result<(Value, SpanTree), DocumentError>> + '_ {
    let source = without_bom(text);
    let bom_len = text.len() - source.len();
    let mut parser_options = granit_parser::Options::default();
    parser_options.emit_comments = false;
    let mut parser = Parser::new_from_str_with_options(source, parser_options);
    let mut collection_starts = Vec::new();
    let mut collection_ends = BTreeMap::new();
    let mut binary = None;
    let mut start = 0;

    // serde-saphyr's multi-document API skips null documents. Use parser-marked boundaries so
    // each actual document, including an explicit null, reaches the validator exactly once.
    std::iter::from_fn(move || {
        for event in parser.by_ref() {
            let (event, span) = match event {
                Ok(event) => event,
                Err(error) => {
                    let offset = error.marker().byte_offset().unwrap_or(source.len()) + bom_len;
                    return Some(Err(DocumentError {
                        span: offset..offset,
                        message: error.to_string(),
                        is_syntax: true,
                    }));
                }
            };
            let range = span
                .byte_range()
                .expect("string parser reports byte offsets");
            match event {
                Event::SequenceStart(..) | Event::MappingStart(..) => {
                    collection_starts.push(range.start);
                }
                Event::SequenceEnd | Event::MappingEnd => {
                    let begin = collection_starts.pop().expect("matching collection start");
                    collection_ends.insert(begin, range.end);
                }
                Event::Scalar(_, _, _, Some(tag))
                    if binary.is_none()
                        && tag.suffix_in_namespace("tag:yaml.org,2002:").as_deref()
                            == Some("binary") =>
                {
                    let begin = span.tag_start().and_then(|mark| mark.byte_offset());
                    binary = Some(begin.unwrap_or(range.start) + bom_len..range.end + bom_len);
                }
                Event::DocumentEnd => {
                    let doc = &source[start..range.end];
                    let origin = start + bom_len;
                    start = range.end;
                    let result = match binary.take() {
                        Some(span) => Err(DocumentError {
                            span,
                            message: "!!binary has no JSON equivalent".to_string(),
                            is_syntax: false,
                        }),
                        None => parse_document(doc, origin, bom_len, &collection_ends),
                    };
                    collection_ends.clear();
                    return Some(result);
                }
                _ => {}
            }
        }
        None
    })
}

fn parse_document(
    text: &str,
    origin: usize,
    bom_len: usize,
    collection_ends: &BTreeMap<usize, usize>,
) -> Result<(Value, SpanTree), DocumentError> {
    let mut options = serde_saphyr::Options::default();
    options.emit_comments = false;
    options.strict_booleans = true;
    options.reject_unsupported_tags = true;
    options.with_snippet = false;
    let document = serde_saphyr::from_str_with_options::<Spanned<Node>>(text, options)
        .map_err(|error| DocumentError::from_deserialize(error, origin))?;
    let (value, mut spans) = Node::with_span(document);
    relocate(&mut spans, origin, bom_len, collection_ends);
    Ok((value, spans))
}

fn relocate(
    tree: &mut SpanTree,
    origin: usize,
    bom_len: usize,
    collection_ends: &BTreeMap<usize, usize>,
) {
    tree.span.start += origin;
    tree.span.end += origin;
    match &mut tree.kind {
        SpanKind::Scalar => return,
        SpanKind::Array(items) => {
            for item in items {
                relocate(item, origin, bom_len, collection_ends);
            }
        }
        SpanKind::Object(entries) => {
            for (_, child) in entries {
                relocate(child, origin, bom_len, collection_ends);
            }
        }
    }
    if let Some(end) = collection_ends.get(&(tree.span.start - bom_len)) {
        tree.span.end = *end + bom_len;
    }
}

fn byte_range(location: Location) -> Range<usize> {
    let span = location.span();
    let start = span.byte_offset().unwrap_or(0) as usize;
    start..start + span.byte_len().unwrap_or(0) as usize
}

pub(super) struct DocumentError {
    span: Range<usize>,
    message: String,
    is_syntax: bool,
}

impl DocumentError {
    fn from_deserialize(error: Error, origin: usize) -> Self {
        let span = error.location().map(byte_range).unwrap_or_default();
        Self {
            span: span.start + origin..span.end + origin,
            message: error.to_string(),
            is_syntax: !matches!(
                error,
                Error::NonFiniteFloat { .. }
                    | Error::RecursiveReferencesRequireWeakTypes { .. }
                    | Error::SerdeInvalidType { .. }
                    | Error::SerdeInvalidValue { .. }
                    | Error::UnsupportedTag { .. }
            ),
        }
    }

    pub(super) fn diagnostic(self, text: &str) -> Diagnostic {
        let start = byte_offset_to_line_column(text, self.span.start);
        let end_offset = if self.span.is_empty() {
            text[self.span.start.min(text.len())..]
                .chars()
                .next()
                .map_or(self.span.end, |ch| self.span.end + ch.len_utf8())
        } else {
            self.span.end
        };
        let mut end = byte_offset_to_line_column(text, end_offset);
        if end <= start {
            end = LineColumn::new(start.line, start.character.saturating_add(1));
        }
        let (code, label) = if self.is_syntax {
            ("syntax", "YAML 语法错误")
        } else {
            ("yaml-value", "YAML 值无法表示为 JSON")
        };
        Diagnostic {
            range: TextRange::new(start, end),
            severity: DiagnosticSeverity::Error,
            message: format!("{label}: {}", self.message),
            source: Some(JSON_SCHEMA_DIAGNOSTIC_SOURCE.to_string()),
            code: Some(code.to_string()),
        }
    }
}

struct Node(Value, SpanKind);

impl Node {
    fn with_span(node: Spanned<Self>) -> (Value, SpanTree) {
        let Node(value, kind) = node.value;
        let span = byte_range(node.referenced);
        (value, SpanTree { span, kind })
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = Node;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON-compatible YAML value")
            }

            fn visit_unit<E: de::Error>(self) -> Result<Node, E> {
                Ok(Node(Value::Null, SpanKind::Scalar))
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Node, E> {
                Ok(Node(Value::Bool(value), SpanKind::Scalar))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Node, E> {
                Ok(Node(Value::Number(value.into()), SpanKind::Scalar))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Node, E> {
                Ok(Node(Value::Number(value.into()), SpanKind::Scalar))
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Node, E> {
                let number = Number::from_f64(value).ok_or_else(|| {
                    E::invalid_value(de::Unexpected::Float(value), &"a finite number")
                })?;
                Ok(Node(Value::Number(number), SpanKind::Scalar))
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Node, E> {
                self.visit_string(value.to_string())
            }

            fn visit_string<E: de::Error>(self, value: String) -> Result<Node, E> {
                Ok(Node(Value::String(value), SpanKind::Scalar))
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
                let mut values = Vec::new();
                let mut spans = Vec::new();
                while let Some(item) = seq.next_element()? {
                    let (value, span) = Node::with_span(item);
                    values.push(value);
                    spans.push(span);
                }
                Ok(Node(Value::Array(values), SpanKind::Array(spans)))
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
                let mut values = Map::new();
                let mut spans = Vec::new();
                while let Some(StringKey(key)) = map.next_key()? {
                    let (value, span) = Node::with_span(map.next_value()?);
                    spans.push((key.clone(), span));
                    values.insert(key, value);
                }
                Ok(Node(Value::Object(values), SpanKind::Object(spans)))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

struct StringKey(String);

impl<'de> Deserialize<'de> for StringKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = StringKey;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string key (JSON objects require string keys)")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<StringKey, E> {
                self.visit_string(value.to_string())
            }

            fn visit_string<E: de::Error>(self, value: String) -> Result<StringKey, E> {
                Ok(StringKey(value))
            }
        }
        // deserialize_string would silently coerce YAML numeric/boolean keys to strings.
        deserializer.deserialize_any(Visitor)
    }
}
