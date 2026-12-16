//! 语言/服务器配置描述符：`FileType` → 语言 → 语法 id 与 LSP 服务器命令。

use crate::vfs::FileType;

/// 语言服务器启动配置；命令/参数/环境可由插件贡献或 `KEYIDE_LANGUAGE_SERVER_<ID>` 覆盖。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageServerConfig {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl LanguageServerConfig {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            args: Vec::new(),
            env: Vec::new(),
        }
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageDescriptor {
    pub id: String,
    pub name: String,
    pub file_types: Vec<FileType>,
    /// 对应平台 Tree-sitter 语法 id；`None` 表示仅纯文本（无高亮/折叠/大纲）。
    pub syntax_language: Option<String>,
    pub server: Option<LanguageServerConfig>,
}

impl LanguageDescriptor {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        file_types: impl IntoIterator<Item = FileType>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            file_types: file_types.into_iter().collect(),
            syntax_language: None,
            server: None,
        }
    }

    pub fn with_syntax(mut self, syntax_language: impl Into<String>) -> Self {
        self.syntax_language = Some(syntax_language.into());
        self
    }

    pub fn with_server(mut self, server: LanguageServerConfig) -> Self {
        self.server = Some(server);
        self
    }
}
