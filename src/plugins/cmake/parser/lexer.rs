//! CMake 命令词法：读取 `name(args...)`、引号、注释与多行参数。

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Command {
    pub(super) name: String,
    pub(super) args: Vec<String>,
}

pub(super) fn tokenize_commands(text: &str) -> Vec<Command> {
    let chars: Vec<char> = text.chars().collect();
    let mut commands = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch == '#' {
            skip_comment(&chars, &mut index);
            continue;
        }
        if ch == '(' || ch == ')' {
            index += 1;
            continue;
        }
        let start = index;
        while index < chars.len()
            && !chars[index].is_whitespace()
            && !matches!(chars[index], '(' | ')' | '#')
        {
            index += 1;
        }
        let name: String = chars[start..index]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        if index < chars.len() && chars[index] == '#' {
            skip_comment(&chars, &mut index);
            while index < chars.len() && chars[index].is_whitespace() {
                index += 1;
            }
        }
        if index < chars.len() && chars[index] == '(' {
            index += 1;
            let args = parse_args(&chars, &mut index);
            commands.push(Command { name, args });
        }
    }
    commands
}

fn skip_comment(chars: &[char], index: &mut usize) {
    while *index < chars.len() && chars[*index] != '\n' {
        *index += 1;
    }
}

fn flush_token(token: &mut String, has_token: &mut bool, args: &mut Vec<String>) {
    if *has_token {
        args.push(std::mem::take(token));
        *has_token = false;
    }
}

fn parse_args(chars: &[char], index: &mut usize) -> Vec<String> {
    let mut args = Vec::new();
    let mut token = String::new();
    let mut has_token = false;
    let mut nested_parens = 0usize;
    while *index < chars.len() {
        let ch = chars[*index];
        match ch {
            '"' => {
                has_token = true;
                *index += 1;
                while *index < chars.len() {
                    let current = chars[*index];
                    *index += 1;
                    if current == '"' {
                        break;
                    }
                    if current == '\\' && *index < chars.len() {
                        let escaped = chars[*index];
                        *index += 1;
                        token.push(match escaped {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            other => other,
                        });
                    } else {
                        token.push(current);
                    }
                }
            }
            '#' if !has_token => skip_comment(chars, index),
            '(' => {
                nested_parens += 1;
                *index += 1;
                if has_token {
                    token.push('(');
                }
            }
            ')' => {
                *index += 1;
                if nested_parens > 0 {
                    nested_parens -= 1;
                    if has_token {
                        token.push(')');
                    }
                } else {
                    flush_token(&mut token, &mut has_token, &mut args);
                    break;
                }
            }
            ch if ch.is_whitespace() => {
                flush_token(&mut token, &mut has_token, &mut args);
                *index += 1;
            }
            other => {
                has_token = true;
                token.push(other);
                *index += 1;
            }
        }
    }
    flush_token(&mut token, &mut has_token, &mut args);
    args
}
