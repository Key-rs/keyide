//! 产品内置语法包（原平台语言层迁出）：Tree-sitter Rust/C/C++ grammar 注册到平台
//! 中性 `SyntaxEngine` 注册表；平台核心不再依赖具体 grammar crate。

#[cfg(test)]
mod tests;
mod tree_sitter;

pub use tree_sitter::install_builtin_grammars;
