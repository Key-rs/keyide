//! 控制台输出缓冲：按流分类的行队列，带上限防止无限增长。

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputStream {
    Stdout,
    Stderr,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleLine {
    pub stream: OutputStream,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct ConsoleBuffer {
    lines: VecDeque<ConsoleLine>,
    max_lines: usize,
}

impl Default for ConsoleBuffer {
    fn default() -> Self {
        Self::new(2000)
    }
}

impl ConsoleBuffer {
    pub fn new(max_lines: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            max_lines: max_lines.max(1),
        }
    }

    pub fn push_line(&mut self, stream: OutputStream, text: impl Into<String>) {
        if self.lines.len() >= self.max_lines {
            self.lines.pop_front();
        }
        self.lines.push_back(ConsoleLine {
            stream,
            text: text.into(),
        });
    }

    /// 按换行切分一段文本（保留末尾无换行的最后一行）；`\r\n` 去掉 `\r`。
    pub fn push_chunk(&mut self, stream: OutputStream, text: &str) {
        if text.is_empty() {
            return;
        }
        for part in text.split('\n') {
            let line = part.strip_suffix('\r').unwrap_or(part);
            if line.is_empty() && part.is_empty() {
                continue;
            }
            self.push_line(stream, line);
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn lines(&self) -> &VecDeque<ConsoleLine> {
        &self.lines
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}
