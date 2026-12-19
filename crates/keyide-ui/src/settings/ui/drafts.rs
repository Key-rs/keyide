//! 通用设置草稿输入辅助（F-5）：文本字段初始值/脏态/提交与参数/环境变量解析。

use gpui_kit::component::input::InputState;
use gpui_kit::{AppContext as _, Context, Entity, SharedString, Window};

#[derive(Clone)]
pub struct TextField {
    pub input: Entity<InputState>,
    pub initial: SharedString,
}

impl TextField {
    pub fn new<T: 'static>(
        window: &mut Window,
        cx: &mut Context<T>,
        value: &str,
        placeholder: &'static str,
    ) -> Self {
        let initial: SharedString = value.to_string().into();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial.clone())
                .placeholder(placeholder)
        });
        Self { input, initial }
    }

    pub fn value(&self, cx: &gpui_kit::App) -> SharedString {
        self.input.read(cx).value()
    }

    pub fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.value(cx) != self.initial
    }

    pub fn mark_saved(&mut self, cx: &gpui_kit::App) {
        self.initial = self.value(cx);
    }

    pub fn set_value<T: 'static>(&mut self, window: &mut Window, cx: &mut Context<T>, value: &str) {
        let next: SharedString = value.to_string().into();
        if self.initial == next && self.input.read(cx).value() == next {
            return;
        }
        self.initial = next.clone();
        self.input.update(cx, |input, cx| {
            input.set_value(next, window, cx);
        });
    }
}

pub fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in text.chars() {
        match quote {
            Some(q) if ch == q => {
                quote = None;
                has_token = true;
            }
            Some(_) => {
                current.push(ch);
                has_token = true;
            }
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                has_token = true;
            }
            None if ch.is_whitespace() => {
                if has_token {
                    out.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            None => {
                current.push(ch);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(current);
    }
    out
}

pub fn format_env(env: &[(String, String)]) -> String {
    env.iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn parse_env(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for part in text.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((key, value)) = part.split_once('=') else {
            return Err(format!("环境变量格式应为 KEY=VALUE：{part}"));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(format!("环境变量名不能为空：{part}"));
        }
        out.push((key.to_string(), value.to_string()));
    }
    Ok(out)
}
