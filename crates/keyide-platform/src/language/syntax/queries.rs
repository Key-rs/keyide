//! Rust / C / C++ Tree-sitter 查询集（highlights + tags）的惰性编译。

use std::sync::OnceLock;

use tree_sitter::Query;

pub(super) struct QuerySet {
    pub(super) highlights: Query,
    pub(super) tags: Query,
}

impl QuerySet {
    fn compile(
        language: tree_sitter::Language,
        highlights: &str,
        tags: &str,
    ) -> Result<Self, String> {
        let highlights =
            Query::new(&language, highlights).map_err(|err| format!("highlights: {err:?}"))?;
        let tags = Query::new(&language, tags).map_err(|err| format!("tags: {err:?}"))?;
        Ok(Self { highlights, tags })
    }
}

pub(super) fn grammar(language_id: &str) -> Option<tree_sitter::Language> {
    match language_id {
        "rust" => Some(tree_sitter_rust::LANGUAGE.into()),
        "c" => Some(tree_sitter_c::LANGUAGE.into()),
        "cpp" => Some(tree_sitter_cpp::LANGUAGE.into()),
        _ => None,
    }
}

pub(super) fn queries(language_id: &str) -> Option<&'static Result<QuerySet, String>> {
    static RUST: OnceLock<Result<QuerySet, String>> = OnceLock::new();
    static C: OnceLock<Result<QuerySet, String>> = OnceLock::new();
    static CPP: OnceLock<Result<QuerySet, String>> = OnceLock::new();
    match language_id {
        "rust" => Some(RUST.get_or_init(|| {
            QuerySet::compile(
                tree_sitter_rust::LANGUAGE.into(),
                tree_sitter_rust::HIGHLIGHTS_QUERY,
                tree_sitter_rust::TAGS_QUERY,
            )
        })),
        "c" => Some(C.get_or_init(|| {
            QuerySet::compile(
                tree_sitter_c::LANGUAGE.into(),
                tree_sitter_c::HIGHLIGHT_QUERY,
                tree_sitter_c::TAGS_QUERY,
            )
        })),
        "cpp" => Some(CPP.get_or_init(|| {
            // C++ 语法包的 highlights.scm 只写 C++ 独有规则，C 规则要叠在底下（与 gpui-kit 一致）。
            let highlights = format!(
                "{}\n{}",
                tree_sitter_c::HIGHLIGHT_QUERY,
                tree_sitter_cpp::HIGHLIGHT_QUERY
            );
            // C++ tags.scm 缺 namespace_definition，补一条让大纲保留命名空间层级。
            let tags = format!(
                "{}\n(namespace_definition name: (namespace_identifier) @name) @definition.namespace",
                tree_sitter_cpp::TAGS_QUERY
            );
            QuerySet::compile(tree_sitter_cpp::LANGUAGE.into(), &highlights, &tags)
        })),
        _ => None,
    }
}
