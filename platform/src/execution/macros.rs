//! 运行配置宏与环境变量替换：`$PROJECT_DIR$` / `$PROJECT_NAME$` / `${NAME}` / `$$`。
//!
//! 未知宏保持原样，避免破坏包含 `$` 的普通参数；变量优先于环境变量，环境变量可由调用方
//! 显式注入（测试）或从当前进程环境快照读取。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::config::RunConfiguration;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacroContext {
    pub variables: BTreeMap<String, String>,
    pub env: BTreeMap<String, String>,
}

impl MacroContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn for_project(root: &Path, name: &str) -> Self {
        let mut context = Self::new();
        context
            .variables
            .insert("PROJECT_DIR".into(), root.to_string_lossy().into_owned());
        context
            .variables
            .insert("PROJECT_NAME".into(), name.to_owned());
        if let Some(dir_name) = root.file_name() {
            context.variables.insert(
                "PROJECT_DIR_NAME".into(),
                dir_name.to_string_lossy().into_owned(),
            );
        }
        context
    }

    pub fn with_variable(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.variables.insert(key.into(), value.into());
        self
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    pub fn with_system_env(mut self) -> Self {
        for (key, value) in std::env::vars() {
            self.env.insert(key, value);
        }
        self
    }

    pub fn resolve(&self, key: &str) -> Option<&str> {
        self.variables
            .get(key)
            .or_else(|| self.env.get(key))
            .map(String::as_str)
    }
}

/// 展开字符串中的宏；支持 `$NAME$`、`${NAME}` 与 `$$`（字面 `$`）。
pub fn expand_macros(input: &str, context: &MacroContext) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len());
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch != '$' {
            output.push(ch);
            index += 1;
            continue;
        }
        if chars.get(index + 1) == Some(&'$') {
            output.push('$');
            index += 2;
            continue;
        }
        if chars.get(index + 1) == Some(&'{')
            && let Some(close_offset) = chars[index + 2..].iter().position(|c| *c == '}')
        {
            let close = index + 2 + close_offset;
            let key: String = chars[index + 2..close].iter().collect();
            if !key.is_empty()
                && let Some(value) = context.resolve(&key)
            {
                output.push_str(value);
                index = close + 1;
                continue;
            }
        }
        if let Some(close_offset) = chars[index + 1..].iter().position(|c| *c == '$') {
            let close = index + 1 + close_offset;
            let key: String = chars[index + 1..close].iter().collect();
            if !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                && let Some(value) = context.resolve(&key)
            {
                output.push_str(value);
                index = close + 1;
                continue;
            }
        }
        output.push('$');
        index += 1;
    }
    output
}

/// 返回展开宏后的配置副本：程序、参数、工作目录与环境变量值都参与替换。
pub fn expand_configuration(config: &RunConfiguration, context: &MacroContext) -> RunConfiguration {
    let mut expanded = config.clone();
    expanded.program = expand_macros(&config.program, context);
    expanded.args = config
        .args
        .iter()
        .map(|arg| expand_macros(arg, context))
        .collect();
    expanded.working_directory = config
        .working_directory
        .as_ref()
        .map(|dir| PathBuf::from(expand_macros(&dir.to_string_lossy(), context)));
    expanded.env = config
        .env
        .iter()
        .map(|(key, value)| (key.clone(), expand_macros(value, context)))
        .collect();
    expanded.options = config
        .options
        .iter()
        .map(|(key, value)| (key.clone(), expand_macros(value, context)))
        .collect();
    expanded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_project_macros_braces_dollar_escape_and_env() {
        let context = MacroContext::for_project(Path::new("/tmp/demo"), "演示")
            .with_env("TOOLCHAIN", "gcc")
            .with_variable("CUSTOM", "value");
        assert_eq!(
            expand_macros(
                "$PROJECT_DIR$/src/${PROJECT_NAME}/$TOOLCHAIN$/$CUSTOM$",
                &context
            ),
            "/tmp/demo/src/演示/gcc/value"
        );
        assert_eq!(
            expand_macros("cost $$5 unknown $MISSING$", &context),
            "cost $5 unknown $MISSING$"
        );
        assert_eq!(
            expand_macros("$PROJECT_DIR_NAME", &context),
            "$PROJECT_DIR_NAME"
        );
    }

    #[test]
    fn expands_program_args_workdir_and_env_values() {
        let context =
            MacroContext::for_project(Path::new("/proj"), "demo").with_variable("BIN", "app");
        let config = RunConfiguration::new("run", "运行", "$PROJECT_DIR$/$BIN$")
            .with_args(["$PROJECT_NAME$", "--root=${PROJECT_DIR}"])
            .with_working_directory("$PROJECT_DIR$/work")
            .with_env([("ROOT", "$PROJECT_DIR$"), ("PLAIN", "1")]);
        let expanded = expand_configuration(&config, &context);
        assert_eq!(expanded.program, "/proj/app");
        assert_eq!(expanded.args, vec!["demo", "--root=/proj"]);
        assert_eq!(
            expanded.working_directory,
            Some(PathBuf::from("/proj/work"))
        );
        assert_eq!(
            expanded.env,
            vec![
                ("ROOT".to_string(), "/proj".to_string()),
                ("PLAIN".to_string(), "1".to_string())
            ]
        );
        assert_eq!(expanded.type_id, config.type_id);
        assert_eq!(expanded.id, config.id);
    }
}
