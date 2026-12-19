//! 产品内置语法包（原平台语言层迁出）：Tree-sitter Rust/C/C++ grammar 经贡献流水线
//! 注册进 Application `SyntaxRegistry`；平台核心不再依赖具体 grammar crate。

#[cfg(test)]
mod tests;
mod tree_sitter;

#[allow(unused_imports)]
pub(crate) use tree_sitter::{BuiltinGrammar, outline_from_tree, parse_tree, snapshot_from_tree};
#[allow(unused_imports)]
pub use tree_sitter::{builtin_syntax_contributions, install_builtin_grammars};
