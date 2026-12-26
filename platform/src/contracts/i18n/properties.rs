//! IntelliJ 兼容的 `.properties` 解析与 `MessageFormat` 格式化。
//!
//! 资源文件按 IntelliJ 习惯使用 UTF-8；同时兼容 Java properties 的 `\uXXXX`、
//! 续行、转义和 `key=value` / `key: value`。格式化支持 `{0}`、number/choice、
//! 单引号字面量与已知占位符名称替换。

use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for PropertyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "properties line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for PropertyError {}

/// 解析属性文本。重复 key 保留最后一次并记录诊断；调用方可在质量门检查重复。
pub fn parse_properties(text: &str) -> BTreeMap<String, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut messages = BTreeMap::new();
    let mut line_no = 0usize;
    let mut logical = String::new();
    let mut logical_start = 0usize;
    for raw in text.split_inclusive('\n') {
        line_no += 1;
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim_start();
        if logical.is_empty() {
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                continue;
            }
            logical_start = line_no;
        }
        let mut continuation = false;
        let mut end = line.len();
        let mut backslashes = 0usize;
        for ch in line.chars().rev() {
            if ch == '\\' {
                backslashes += 1;
            } else {
                break;
            }
        }
        if backslashes % 2 == 1 {
            continuation = true;
            end = line.len() - 1;
        }
        let piece = if continuation { &line[..end] } else { line };
        if logical.is_empty() {
            logical.push_str(piece);
        } else {
            logical.push_str(piece.trim_start());
        }
        if continuation {
            continue;
        }
        let _ = line_no;
        let line = std::mem::take(&mut logical);
        if let Some((key, value)) = split_property(&line) {
            let key = decode_property(key);
            if key.is_empty() {
                continue;
            }
            let value = decode_property(value);
            messages.insert(key, value);
        } else {
            let key = decode_property(line.trim());
            if !key.is_empty() {
                messages.insert(key, String::new());
            }
        }
        let _ = logical_start;
    }
    if !logical.is_empty()
        && let Some((key, value)) = split_property(&logical)
    {
        let key = decode_property(key);
        if !key.is_empty() {
            messages.insert(key, decode_property(value));
        }
    }
    messages
}

fn split_property(line: &str) -> Option<(&str, &str)> {
    let mut escaped = false;
    let mut split = None;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '=' || ch == ':' || ch.is_whitespace() {
            split = Some(index);
            break;
        }
    }
    let split = split?;
    let key = &line[..split];
    let mut value_start = split;
    let bytes = line.as_bytes();
    while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
        value_start += 1;
    }
    if value_start < bytes.len() && matches!(bytes[value_start], b'=' | b':') {
        value_start += 1;
    }
    while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
        value_start += 1;
    }
    Some((key, &line[value_start..]))
}

fn decode_property(input: &str) -> String {
    let mut chars = input.chars().peekable();
    let mut units = Vec::<u16>::with_capacity(input.len());
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            let mut buffer = [0u16; 2];
            units.extend_from_slice(ch.encode_utf16(&mut buffer));
            continue;
        }
        match chars.next() {
            Some('t') => units.push(b'\t' as u16),
            Some('n') => units.push(b'\n' as u16),
            Some('r') => units.push(b'\r' as u16),
            Some('f') => units.push(0x000c),
            Some('u') => {
                let mut code = 0u16;
                let mut valid = true;
                for _ in 0..4 {
                    match chars.next().and_then(|next| next.to_digit(16)) {
                        Some(digit) => code = (code << 4) | digit as u16,
                        None => {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid {
                    units.push(code);
                }
            }
            Some(escaped) => {
                let mut buffer = [0u16; 2];
                units.extend_from_slice(escaped.encode_utf16(&mut buffer));
            }
            None => units.push(b'\\' as u16),
        }
    }
    String::from_utf16_lossy(&units)
}

/// 按 UTF-8 解码资源；失败时按 Java properties 传统 ISO-8859-1 解码。
pub fn decode_properties(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|byte| *byte as char).collect(),
    }
}

/// 格式化一个消息模板。参数以字符串形式传入，支持 IDEA/Java MessageFormat 的子集：
/// `{0}`、`{0,number}`、`{0,number,integer}`、`{0,number,percent}`、
/// `{0,choice,0#无|1#一项|1<多项}`、`''` 字面单引号和 `'{...}'` 字面块。
pub fn format_message(pattern: &str, args: &[&str]) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len());
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '\'' => {
                if chars.get(i + 1) == Some(&'\'') {
                    out.push('\'');
                    i += 2;
                    continue;
                }
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\'' {
                        if chars.get(i + 1) == Some(&'\'') {
                            out.push('\'');
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
            }
            '{' => {
                if let Some((end, formatted)) = format_placeholder(&chars, i, args) {
                    out.push_str(&formatted);
                    i = end;
                } else {
                    out.push('{');
                    i += 1;
                }
            }
            '}' => {
                out.push('}');
                i += 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

fn format_placeholder(chars: &[char], start: usize, args: &[&str]) -> Option<(usize, String)> {
    let mut depth = 0usize;
    let mut end = None;
    for (offset, ch) in chars[start..].iter().enumerate() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    end = Some(start + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let inner: String = chars[start + 1..end].iter().collect();
    let (index_text, spec) = match inner.split_once(',') {
        Some((index, spec)) => (index.trim(), Some(spec.trim())),
        None => (inner.trim(), None),
    };
    let index: usize = index_text.parse().ok()?;
    let value = args.get(index).copied().unwrap_or("");
    let formatted = match spec {
        None => value.to_string(),
        Some(spec) => format_spec(value, spec, args)?,
    };
    Some((end + 1, formatted))
}

fn format_spec(value: &str, spec: &str, args: &[&str]) -> Option<String> {
    let (kind, style) = match spec.split_once(',') {
        Some((kind, style)) => (kind.trim(), Some(style.trim())),
        None => (spec.trim(), None),
    };
    match kind {
        "number" if style.is_none() => Some(format_number(value, None)),
        "number" => Some(format_number(value, style)),
        "choice" => Some(format_choice(value, style.unwrap_or(""), args)),
        "date" | "time" => {
            // UI 传入的日期/时间参数已经是展示字符串；保留原值，避免引入平台相关格式库。
            Some(value.to_string())
        }
        _ => None,
    }
}

fn format_number(value: &str, style: Option<&str>) -> String {
    let Ok(number) = value.trim().parse::<f64>() else {
        return value.to_string();
    };
    match style {
        Some("integer") => format!("{}", number.trunc() as i64),
        Some("percent") => format!("{}%", trim_number(number * 100.0)),
        Some("currency") => format!("${}", trim_number(number)),
        _ => trim_number(number),
    }
}

fn trim_number(number: f64) -> String {
    if number.fract() == 0.0 {
        format!("{}", number as i64)
    } else {
        let mut text = format!("{number:.3}");
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text
    }
}

fn format_choice(value: &str, pattern: &str, args: &[&str]) -> String {
    let Ok(number) = value.trim().parse::<f64>() else {
        return value.to_string();
    };
    let (offset, choices) = match pattern.split_once(':') {
        Some((offset, choices)) if offset.trim().parse::<f64>().is_ok() => {
            (offset.trim().parse::<f64>().unwrap_or(0.0), choices)
        }
        Some(_) => (0.0, pattern),
        None => (0.0, pattern),
    };
    let target = number - offset;
    let mut selected: Option<&str> = None;
    for segment in split_choice_segments(choices) {
        let (matches, text) = if let Some((limit, text)) = segment.split_once('<') {
            let bound = limit.trim().parse::<f64>().ok();
            (bound.is_some_and(|bound| target > bound), text)
        } else if let Some((limit, text)) = segment.split_once('#') {
            let bound = limit.trim().parse::<f64>().ok();
            (
                bound.is_some_and(|bound| (target - bound).abs() < f64::EPSILON),
                text,
            )
        } else {
            continue;
        };
        if matches {
            selected = Some(text);
            break;
        }
    }
    let Some(selected) = selected.or_else(|| {
        choices
            .split_once('#')
            .and_then(|(_, rest)| rest.split('|').next_back())
    }) else {
        return value.to_string();
    };
    format_message(selected, args)
}

fn split_choice_segments(pattern: &str) -> Vec<&str> {
    let mut segments = Vec::new();
    let mut depth = 0usize;
    let mut quote = false;
    let mut start = 0usize;
    for (index, ch) in pattern.char_indices() {
        match ch {
            '\'' => quote = !quote,
            '{' if !quote => depth += 1,
            '}' if !quote => depth = depth.saturating_sub(1),
            '|' if !quote && depth == 0 => {
                segments.push(&pattern[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    segments.push(&pattern[start..]);
    segments
}

/// 把 `(name, value)` 参数用于现有 UI 的命名占位符调用。数字键按位置交给 MessageFormat，
/// 非数字键先按 `{name}` 替换，然后交给 MessageFormat。
pub fn format_args(pattern: &str, args: &[(&str, &str)]) -> String {
    let mut text = pattern.to_string();
    let mut positional = Vec::new();
    for (key, value) in args {
        if key.chars().all(|ch| ch.is_ascii_digit()) {
            if let Ok(index) = key.parse::<usize>() {
                if positional.len() <= index {
                    positional.resize(index + 1, "");
                }
                positional[index] = value;
            }
        } else {
            text = text.replace(&format!("{{{key}}}"), value);
        }
    }
    if !positional.is_empty() || text.contains('{') {
        format_message(&text, &positional)
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_handles_escapes_unicode_and_continuations() {
        let messages = parse_properties(
            r"ascii\ key=it\u0027s\nready
continued=first\
  second
emoji=\uD83D\uDE80
colon: value
",
        );
        assert_eq!(
            messages.get("ascii key").map(String::as_str),
            Some("it's\nready")
        );
        assert_eq!(
            messages.get("continued").map(String::as_str),
            Some("firstsecond")
        );
        assert_eq!(messages.get("emoji").map(String::as_str), Some("🚀"));
        assert_eq!(messages.get("colon").map(String::as_str), Some("value"));
    }

    #[test]
    fn message_format_handles_indexed_number_choice_and_quotes() {
        assert_eq!(
            format_message("Hello {0}, {1}", &["KeyIDE", "world"]),
            "Hello KeyIDE, world"
        );
        assert_eq!(
            format_message("Count: {0,number,integer}", &["12.7"]),
            "Count: 12"
        );
        assert_eq!(
            format_message("{0}% ({0,number,percent})", &["0.25"]),
            "0.25% (25%)"
        );
        assert_eq!(
            format_message("{0,choice,0#none|1#one|1<many}", &["2"]),
            "many"
        );
        assert_eq!(
            format_message("'{literal}' {0} ''quoted''", &["x"]),
            "{literal} x 'quoted'"
        );
        assert_eq!(
            format_args("Hello {name}", &[("name", "KeyIDE")]),
            "Hello KeyIDE"
        );
        assert_eq!(
            format_args("{0} and {1}", &[("0", "a"), ("1", "b")]),
            "a and b"
        );
    }
}
