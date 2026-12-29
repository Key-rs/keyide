use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use super::*;
use crate::application::Application;
use crate::contribution::{ContributionBatch, ContributionOwner, ContributionPipeline};
use crate::language::{
    DocumentSymbol, FoldRange, LineColumn, OutlineKind, SyntaxSnapshot, SyntaxSpan, TextRange,
};
use crate::plugin::PluginId;
use crate::tasks::CancelToken;

struct FakePsiProvider {
    id: &'static str,
    revision: Arc<AtomicU64>,
    calls: AtomicUsize,
    languages: Vec<String>,
    fail: bool,
}

impl FakePsiProvider {
    fn new(id: &'static str, languages: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            id,
            revision: Arc::new(AtomicU64::new(1)),
            calls: AtomicUsize::new(0),
            languages: languages
                .iter()
                .map(|language| (*language).to_string())
                .collect(),
            fail: false,
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl PsiSymbolProvider for FakePsiProvider {}
impl PsiResolveProvider for FakePsiProvider {}
impl PsiReferenceProvider for FakePsiProvider {}
impl PsiRenameProvider for FakePsiProvider {}
impl PsiStubProvider for FakePsiProvider {}
impl PsiInjectionProvider for FakePsiProvider {}

impl PsiLanguageProvider for FakePsiProvider {
    fn id(&self) -> &str {
        self.id
    }

    fn languages(&self) -> Vec<String> {
        self.languages.clone()
    }

    fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    fn parse(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            return Err(PsiError::Parse("fake provider failed".to_string()));
        }
        let len = input.text.len();
        let root = make_node(
            PsiNodeId(0),
            "file",
            None,
            vec![PsiNodeId(1)],
            PsiByteRange::new(0, len),
            true,
        );
        let first_word_end = input.text.find(char::is_whitespace).unwrap_or(len);
        let child = make_node(
            PsiNodeId(1),
            "identifier",
            Some(PsiNodeId(0)),
            Vec::new(),
            PsiByteRange::new(0, first_word_end),
            true,
        );
        let mut file = PsiFile::new(
            input.path,
            input.language_id,
            input.document_version,
            self.revision(),
            len,
            root.clone(),
            vec![root, child],
        );
        file.symbols.push(PsiSymbol {
            name: input
                .text
                .get(0..first_word_end)
                .unwrap_or_default()
                .to_string(),
            kind: crate::language::OutlineKind::Function,
            range: PsiByteRange::new(0, len),
            selection_range: PsiByteRange::new(0, first_word_end),
            detail: None,
            parent: None,
            node: Some(PsiNodeId(1)),
        });
        file.has_errors = input.text.contains("error");
        if file.has_errors {
            file.diagnostics.push(PsiDiagnostic {
                range: PsiByteRange::new(0, first_word_end),
                severity: PsiSeverity::Error,
                message: "fake syntax error".to_string(),
                code: Some("fake.syntax".to_string()),
            });
        }
        let mut snapshot = SyntaxSnapshot::empty(input.language_id);
        snapshot.has_error = file.has_errors;
        Ok(PsiParseOutcome {
            file,
            syntax: Some(snapshot),
        })
    }
}

struct EmptyLanguageProvider;

impl PsiSymbolProvider for EmptyLanguageProvider {}
impl PsiResolveProvider for EmptyLanguageProvider {}
impl PsiReferenceProvider for EmptyLanguageProvider {}
impl PsiRenameProvider for EmptyLanguageProvider {}
impl PsiStubProvider for EmptyLanguageProvider {}
impl PsiInjectionProvider for EmptyLanguageProvider {}

impl PsiLanguageProvider for EmptyLanguageProvider {
    fn id(&self) -> &str {
        "empty.languages"
    }

    fn languages(&self) -> Vec<String> {
        Vec::new()
    }

    fn parse(
        &self,
        _input: &PsiParseInput<'_>,
        _cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        Err(PsiError::UnsupportedLanguage("none".to_string()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MiniTokenKind {
    Identifier,
    Keyword,
    Literal,
    Punctuation,
}

#[derive(Clone, Copy)]
struct MiniToken {
    start: usize,
    end: usize,
    kind: MiniTokenKind,
}

fn lex_mini(text: &str) -> Vec<MiniToken> {
    const KEYWORDS: &[&str] = &["fn", "let", "struct", "return", "use"];
    let mut tokens = Vec::new();
    let mut offset = 0usize;
    while offset < text.len() {
        let ch = text[offset..].chars().next().expect("文本非空");
        if ch.is_whitespace() {
            offset += ch.len_utf8();
            continue;
        }
        let start = offset;
        if ch.is_alphabetic() || ch == '_' {
            offset += ch.len_utf8();
            while offset < text.len() {
                let next = text[offset..].chars().next().expect("字符边界");
                if next.is_alphanumeric() || next == '_' {
                    offset += next.len_utf8();
                } else {
                    break;
                }
            }
            let word = &text[start..offset];
            let kind = if KEYWORDS.contains(&word) {
                MiniTokenKind::Keyword
            } else {
                MiniTokenKind::Identifier
            };
            tokens.push(MiniToken {
                start,
                end: offset,
                kind,
            });
        } else if ch.is_numeric() {
            offset += ch.len_utf8();
            while offset < text.len() {
                let next = text[offset..].chars().next().expect("字符边界");
                if next.is_numeric() {
                    offset += next.len_utf8();
                } else {
                    break;
                }
            }
            tokens.push(MiniToken {
                start,
                end: offset,
                kind: MiniTokenKind::Literal,
            });
        } else {
            offset += ch.len_utf8();
            tokens.push(MiniToken {
                start,
                end: offset,
                kind: MiniTokenKind::Punctuation,
            });
        }
    }
    tokens
}

fn mini_scope_at(scopes: &[PsiScope], offset: usize) -> Option<u32> {
    scopes
        .iter()
        .enumerate()
        .filter(|(_, scope)| {
            offset >= scope.range.start
                && offset < scope.range.end.max(scope.range.start.saturating_add(1))
        })
        .min_by_key(|(_, scope)| scope.range.len())
        .and_then(|(index, _)| u32::try_from(index).ok())
}

/// 契约测试用极简语义 provider：`fn`/`struct` 声明、`let` 局部变量、`{}` 作用域。
struct MiniPsiProvider;

impl PsiSymbolProvider for MiniPsiProvider {}
impl PsiResolveProvider for MiniPsiProvider {}
impl PsiReferenceProvider for MiniPsiProvider {}
impl PsiRenameProvider for MiniPsiProvider {}
impl PsiStubProvider for MiniPsiProvider {}
impl PsiInjectionProvider for MiniPsiProvider {}

impl PsiLanguageProvider for MiniPsiProvider {
    fn id(&self) -> &str {
        "mini.psi"
    }

    fn languages(&self) -> Vec<String> {
        vec!["mini".to_string()]
    }

    fn parse(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        let text = input.text;
        let tokens = lex_mini(text);
        let root = make_node(
            PsiNodeId::ROOT,
            "file",
            None,
            Vec::new(),
            PsiByteRange::new(0, text.len()),
            true,
        );
        let mut nodes = vec![root];
        let mut children = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            let id = PsiNodeId(u32::try_from(index + 1).unwrap_or(u32::MAX));
            let kind = match token.kind {
                MiniTokenKind::Identifier => "identifier",
                MiniTokenKind::Keyword => "keyword",
                MiniTokenKind::Literal => "number",
                MiniTokenKind::Punctuation => "punctuation",
            };
            nodes.push(make_node(
                id,
                kind,
                Some(PsiNodeId::ROOT),
                Vec::new(),
                PsiByteRange::new(token.start, token.end),
                true,
            ));
            children.push(id);
        }
        nodes[0].children = children;

        let token_text = |token: &MiniToken| &text[token.start..token.end];
        let mut raw_scopes = Vec::new();
        let mut brace_stack = Vec::new();
        for token in &tokens {
            match token_text(token) {
                "{" => brace_stack.push(token.start),
                "}" => {
                    if let Some(start) = brace_stack.pop() {
                        raw_scopes.push(PsiByteRange::new(start, token.end));
                    }
                }
                _ => {}
            }
        }
        raw_scopes.sort_by(|left, right| {
            left.start
                .cmp(&right.start)
                .then_with(|| right.end.cmp(&left.end))
        });
        let mut scopes: Vec<PsiScope> = raw_scopes
            .into_iter()
            .map(|range| PsiScope {
                range,
                parent: None,
            })
            .collect();
        let parents: Vec<Option<u32>> = scopes
            .iter()
            .enumerate()
            .map(|(index, scope)| {
                scopes
                    .iter()
                    .enumerate()
                    .filter(|(candidate, candidate_scope)| {
                        *candidate != index
                            && candidate_scope.range.len() > scope.range.len()
                            && candidate_scope.range.start <= scope.range.start
                            && candidate_scope.range.end >= scope.range.end
                    })
                    .min_by_key(|(candidate, candidate_scope)| {
                        (candidate_scope.range.len(), *candidate)
                    })
                    .and_then(|(candidate, _)| u32::try_from(candidate).ok())
            })
            .collect();
        for (scope, parent) in scopes.iter_mut().zip(parents) {
            scope.parent = parent;
        }

        let mut symbols = Vec::new();
        let mut definitions = Vec::new();
        let mut definition_tokens = BTreeSet::new();
        for (index, token) in tokens.iter().enumerate() {
            let word = token_text(token);
            if matches!(word, "fn" | "struct")
                && let Some(name_token) = tokens.get(index + 1)
                && name_token.kind == MiniTokenKind::Identifier
            {
                let mut depth = 0usize;
                let mut end = name_token.end;
                for candidate in tokens.iter().skip(index + 2) {
                    end = candidate.end;
                    match token_text(candidate) {
                        "{" => depth += 1,
                        "}" => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                break;
                            }
                        }
                        ";" if depth == 0 => break,
                        _ => {}
                    }
                }
                let name = token_text(name_token).to_string();
                symbols.push(PsiSymbol {
                    name,
                    kind: if word == "fn" {
                        crate::language::OutlineKind::Function
                    } else {
                        crate::language::OutlineKind::Struct
                    },
                    range: PsiByteRange::new(token.start, end),
                    selection_range: PsiByteRange::new(name_token.start, name_token.end),
                    detail: None,
                    parent: None,
                    node: None,
                });
                definition_tokens.insert(index + 1);
            } else if word == "let"
                && let Some(name_token) = tokens.get(index + 1)
                && name_token.kind == MiniTokenKind::Identifier
            {
                let range = PsiByteRange::new(name_token.start, name_token.end);
                definitions.push(PsiLocalDefinition {
                    name: token_text(name_token).to_string(),
                    kind: "variable".to_string(),
                    range,
                    scope: mini_scope_at(&scopes, range.start),
                    node: None,
                });
                definition_tokens.insert(index + 1);
            }
        }
        let references: Vec<PsiLocalReference> = tokens
            .iter()
            .enumerate()
            .filter(|(index, token)| {
                token.kind == MiniTokenKind::Identifier && !definition_tokens.contains(index)
            })
            .map(|(_, token)| {
                let range = PsiByteRange::new(token.start, token.end);
                PsiLocalReference {
                    name: token_text(token).to_string(),
                    range,
                    scope: mini_scope_at(&scopes, range.start),
                    node: None,
                }
            })
            .collect();
        let mut file = PsiFile::new(
            input.path,
            input.language_id,
            input.document_version,
            self.revision(),
            text.len(),
            nodes[0].clone(),
            nodes,
        );
        file.symbols = symbols;
        file.scopes = scopes;
        file.local_definitions = definitions;
        file.local_references = references;
        Ok(PsiParseOutcome {
            file,
            syntax: Some(SyntaxSnapshot::empty(input.language_id)),
        })
    }
}

/// 轻量 stub provider：`stub_tree` 直接返回声明；`parse` 调用会失败以证明走 LightStubBuilder 路径。
struct LightStubProvider {
    parse_calls: AtomicUsize,
    stub_calls: AtomicUsize,
}

impl PsiSymbolProvider for LightStubProvider {}
impl PsiResolveProvider for LightStubProvider {}
impl PsiReferenceProvider for LightStubProvider {}
impl PsiRenameProvider for LightStubProvider {}
impl PsiInjectionProvider for LightStubProvider {}

impl PsiStubProvider for LightStubProvider {
    fn stub_tree(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<Option<PsiStubTree>, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        self.stub_calls.fetch_add(1, Ordering::SeqCst);
        Ok(Some(PsiStubTree::new(
            input.path,
            input.language_id,
            input.text,
            7,
            vec![PsiStub::new(
                input.language_id,
                crate::language::OutlineKind::Function,
                "light_fn",
                PsiByteRange::new(0, input.text.len()),
                PsiByteRange::new(0, 8),
            )],
        )))
    }
}

impl PsiLanguageProvider for LightStubProvider {
    fn id(&self) -> &str {
        "light.stub"
    }

    fn languages(&self) -> Vec<String> {
        vec!["light".to_string()]
    }

    fn parse(
        &self,
        _input: &PsiParseInput<'_>,
        _cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        self.parse_calls.fetch_add(1, Ordering::SeqCst);
        Err(PsiError::Parse("不应调用完整 parse".to_string()))
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("keyide-platform-psi-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

#[test]
fn provider_registry_owner_override_restores_and_unregister_clears() {
    let registry = PsiProviderRegistry::new();
    let first = PluginId("psi.first");
    let second = PluginId("psi.second");
    let base = FakePsiProvider::new("base", &["demo"]);
    let overlay = FakePsiProvider::new("overlay", &["demo", "extra"]);
    assert!(register_provider(
        &registry,
        first,
        Arc::clone(&base) as Arc<dyn PsiLanguageProvider>
    ));
    // 同一 owner 重注册会清理旧语言条目再写入新集合。
    assert!(register_provider(
        &registry,
        first,
        Arc::clone(&base) as Arc<dyn PsiLanguageProvider>
    ));
    assert_eq!(registry.provider_for("demo").unwrap().id(), "base");
    assert_eq!(registry.owner_of("demo"), Some(first));
    assert!(register_provider(
        &registry,
        second,
        Arc::clone(&overlay) as Arc<dyn PsiLanguageProvider>
    ));
    assert_eq!(registry.provider_for("demo").unwrap().id(), "overlay");
    assert_eq!(registry.provider_for("extra").unwrap().id(), "overlay");
    assert!(registry.supports("extra"));

    assert_eq!(registry.unregister_owner(second), 2);
    assert_eq!(registry.provider_for("demo").unwrap().id(), "base");
    assert!(!registry.supports("extra"));
    assert_eq!(registry.unregister_owner(first), 1);
    assert!(!registry.supports("demo"));
    assert!(registry.language_ids().is_empty());
    assert!(
        !register_provider(
            &registry,
            first,
            Arc::new(EmptyLanguageProvider) as Arc<dyn PsiLanguageProvider>
        ),
        "无语言 provider 应注册失败"
    );
}

#[test]
fn psi_service_caches_by_version_and_provider_revision_with_lru_and_invalidation() {
    let root = temp_root("service");
    let application = Application::new(root.join("config"));
    let project = application.open_project("psi-service");
    let service = project.psi();
    let provider = FakePsiProvider::new("service-provider", &["demo"]);
    let owner = PluginId("psi.service");
    let owner_meta = ContributionOwner::plugin_only(owner);
    let batch = ContributionBatch {
        psi: vec![PsiContribution::new(
            Arc::clone(&provider) as Arc<dyn PsiLanguageProvider>
        )],
        ..ContributionBatch::new()
    };
    let receipt = application
        .contribution_pipeline()
        .apply(&application, &owner_meta, &batch)
        .expect("应用 PSI 贡献");
    assert_eq!(
        receipt.applied,
        vec![crate::contribution::ContributionKind::Psi]
    );
    assert!(application.psi_registry().supports("demo"));
    assert!(service.supports("demo"));

    let path = Path::new("src/demo.txt");
    let cancel = CancelToken::new();
    let document = service
        .parse(path, "demo", 1, "hello world", &cancel)
        .expect("首次解析");
    assert_eq!(provider.calls(), 1);
    assert_eq!(document.file.document_version, 1);
    assert_eq!(document.file.provider_revision, 1);
    assert_eq!(document.file.symbols.len(), 1);
    assert_eq!(document.file.symbols[0].name, "hello");
    assert_eq!(document.syntax.as_ref().unwrap().language_id, "demo");
    assert_eq!(service.cache_len(), 1);
    assert_eq!(service.psi_file(path).unwrap().path, path);
    assert!(service.syntax_snapshot(path).is_some());
    assert_eq!(service.lookup_stubs("hello", "demo").len(), 1);

    // 相同 key 命中缓存，不重复调用 provider。
    let hit = service
        .parse(path, "demo", 1, "hello changed but same version", &cancel)
        .expect("缓存命中");
    assert!(Arc::ptr_eq(&document, &hit));
    assert_eq!(provider.calls(), 1);
    assert_eq!(
        service
            .cached_document(path, "demo", 1)
            .unwrap()
            .file
            .document_version,
        1
    );

    // 文档版本变化产生新条目并失效旧版本。
    let v2 = service
        .parse(path, "demo", 2, "error text", &cancel)
        .expect("新版解析");
    assert_eq!(provider.calls(), 2);
    assert!(v2.file.has_errors);
    assert_eq!(v2.file.diagnostics.len(), 1);
    assert!(service.cached_document(path, "demo", 1).is_none());
    assert_eq!(service.cache_len(), 1);

    // provider revision 变化时即使文档版本相同也重新解析；旧 revision 的 Stub 条目先失效。
    provider.revision.store(2, Ordering::SeqCst);
    assert!(
        service.lookup_stubs("hello", "demo").is_empty(),
        "provider revision 变化后旧 stub 不应可见"
    );
    let v2_again = service
        .parse(path, "demo", 2, "error text", &cancel)
        .expect("revision 变化重算");
    assert_eq!(provider.calls(), 3);
    assert_eq!(v2_again.file.provider_revision, 2);
    assert_eq!(service.lookup_stubs("error", "demo").len(), 1);

    // 显式失效与清空。
    assert!(service.invalidate(path));
    assert!(!service.invalidate(path));
    assert_eq!(service.cache_len(), 0);
    service
        .parse(path, "demo", 3, "abc", &cancel)
        .expect("重新解析");
    assert_eq!(service.clear(), 1);
    assert_eq!(service.cache_len(), 0);

    // LRU：容量 2，promote 最近访问的 p1，写入 p3 时淘汰 p2。
    let lru = PsiService::with_max_entries(application.psi_registry(), 2);
    let p1 = Path::new("p1.txt");
    let p2 = Path::new("p2.txt");
    let p3 = Path::new("p3.txt");
    lru.parse(p1, "demo", 1, "one", &cancel).unwrap();
    lru.parse(p2, "demo", 1, "two", &cancel).unwrap();
    assert!(lru.cached_document(p1, "demo", 1).is_some());
    lru.parse(p3, "demo", 1, "three", &cancel).unwrap();
    assert_eq!(lru.cache_len(), 2);
    assert!(lru.psi_file(p2).is_none(), "最久未使用了 p2 应被淘汰");
    assert!(lru.psi_file(p1).is_some());
    assert!(lru.psi_file(p3).is_some());

    // 取消令牌短路，不调用 provider。
    let calls_before = provider.calls();
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        service
            .parse(Path::new("cancelled.txt"), "demo", 1, "x", &cancelled)
            .expect_err("取消应返回错误"),
        PsiError::Cancelled
    );
    assert_eq!(provider.calls(), calls_before);
    assert!(matches!(
        service.parse(Path::new("x.txt"), "missing", 1, "x", &cancel),
        Err(PsiError::UnsupportedLanguage(_))
    ));

    // 撤回 owner 贡献后 provider 失效，项目缓存清理由 dispose 挂钩覆盖。
    application
        .contribution_pipeline()
        .rollback(&application, &receipt);
    assert!(!application.psi_registry().supports("demo"));
    assert!(matches!(
        service.parse(Path::new("after.txt"), "demo", 1, "x", &cancel),
        Err(PsiError::UnsupportedLanguage(_))
    ));
    assert!(
        service.document(path).is_none(),
        "provider 撤回后旧 PSI 缓存应不可见并清理"
    );
    assert_eq!(service.cache_len(), 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn psi_contribution_validation_rejects_empty_languages_and_pipeline_rolls_back() {
    let root = temp_root("contribution");
    let application = Application::new(root.join("config"));
    let pipeline = ContributionPipeline::new();
    super::install_contribution_sink(&pipeline);
    let owner = ContributionOwner::plugin_only(PluginId("psi.invalid"));
    let batch = ContributionBatch {
        psi: vec![PsiContribution::new(Arc::new(EmptyLanguageProvider))],
        ..ContributionBatch::new()
    };
    let error = pipeline
        .apply(&application, &owner, &batch)
        .expect_err("空语言 provider 应拒绝");
    assert_eq!(error.kind, Some(crate::contribution::ContributionKind::Psi));
    assert!(error.message.contains("未声明任何语言"), "{error}");
    assert!(application.psi_registry().language_ids().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn element_ref_exposes_parent_children_text_and_node_at_offset() {
    let provider = FakePsiProvider::new("element", &["demo"]);
    let file = Arc::new(
        provider
            .parse(
                &PsiParseInput {
                    path: Path::new("a.demo"),
                    language_id: "demo",
                    document_version: 1,
                    text: "hello world",
                },
                &CancelToken::new(),
            )
            .unwrap()
            .file,
    );
    let root = file.root_element().expect("根元素");
    assert_eq!(root.kind(), Some("file"));
    assert!(root.named());
    assert_eq!(root.range().unwrap(), PsiByteRange::new(0, 11));
    assert!(root.parent().is_none());
    assert_eq!(root.text("hello world"), Some("hello world"));
    let children = root.children();
    assert_eq!(children.len(), 1);
    let child = &children[0];
    assert_eq!(child.kind(), Some("identifier"));
    assert_eq!(child.text("hello world"), Some("hello"));
    assert_eq!(child.parent().unwrap().id(), PsiNodeId(0));
    assert_eq!(file.node_at_offset(0), Some(PsiNodeId(1)));
    assert_eq!(file.node_at_offset(7), Some(PsiNodeId(0)));
    assert_eq!(file.node_at_offset(99), None);
}

#[test]
fn stub_index_tracks_files_languages_search_generation_and_removal() {
    let index = PsiStubIndex::new();
    let mut tree_a = PsiStubTree::new(
        "a.mini",
        "mini",
        "fn helper() {}\nfn main() {}\n",
        1,
        vec![
            PsiStub::new(
                "mini",
                crate::language::OutlineKind::Function,
                "helper",
                PsiByteRange::new(0, 15),
                PsiByteRange::new(3, 9),
            ),
            PsiStub::new(
                "mini",
                crate::language::OutlineKind::Function,
                "main",
                PsiByteRange::new(16, 30),
                PsiByteRange::new(19, 23),
            ),
        ],
    );
    tree_a.stubs[0].container = Some("mod".into());
    tree_a.stubs[0].qualified_name = Some("mod::helper".into());
    let tree_b = PsiStubTree::new(
        "b.other",
        "other",
        "fn helper() {}\n",
        1,
        vec![PsiStub::new(
            "other",
            crate::language::OutlineKind::Function,
            "helper",
            PsiByteRange::new(0, 15),
            PsiByteRange::new(3, 9),
        )],
    );
    assert_eq!(index.update(tree_a.clone()), 1);
    assert_eq!(index.file_count(), 1);
    assert_eq!(index.stub_count(), 2);
    assert_eq!(index.lookup_exact("helper").len(), 1);
    assert!(
        index
            .lookup_exact_for_language("helper", "other")
            .is_empty()
    );
    assert_eq!(index.lookup_exact_for_language("helper", "mini").len(), 1);
    assert_eq!(index.search_for_language("HELP", "mini", 10).len(), 1);
    assert!(index.search_for_language("main", "other", 10).is_empty());
    assert_eq!(index.search_for_language("main", "mini", 1).len(), 1);

    let generation = index.update(tree_b);
    assert!(generation > 1);
    assert_eq!(index.file_count(), 2);
    assert_eq!(index.lookup_exact("helper").len(), 2);
    assert_eq!(index.search("helper").len(), 2);
    assert_eq!(
        index.file_paths_for_language("other"),
        vec![PathBuf::from("b.other")]
    );

    // 替换单文件 stub 时应清理旧名字路由。
    tree_a.stubs.remove(0);
    index.update(tree_a);
    assert_eq!(index.lookup_exact("helper").len(), 1);
    assert_eq!(index.lookup_exact("main").len(), 1);
    assert!(index.remove_file(Path::new("b.other")));
    assert!(!index.remove_file(Path::new("b.other")));
    assert!(index.lookup_exact("helper").is_empty());
    assert_eq!(index.clear(), 1);
    assert_eq!(index.file_count(), 0);
    assert_eq!(index.stub_count(), 0);
}

#[test]
fn psi_service_light_stub_builder_uses_provider_stub_tree_without_full_parse() {
    let root = temp_root("light-stubs");
    let application = Application::new(root.join("config"));
    let project = application.open_project("light-stubs");
    let service = project.psi();
    let provider = Arc::new(LightStubProvider {
        parse_calls: AtomicUsize::new(0),
        stub_calls: AtomicUsize::new(0),
    });
    assert!(register_provider(
        &application.psi_registry(),
        PluginId("psi.light"),
        Arc::clone(&provider) as Arc<dyn PsiLanguageProvider>
    ));
    let cancel = CancelToken::new();
    let tree = service
        .refresh_stubs_from_text(
            Path::new("src/light.light"),
            "light",
            "light_fn body",
            &cancel,
        )
        .expect("轻量 stub 构建");
    assert_eq!(provider.stub_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        provider.parse_calls.load(Ordering::SeqCst),
        0,
        "provider 提供 stub_tree 时不得回退完整 parse"
    );
    assert_eq!(tree.language_id, "light");
    assert_eq!(tree.stubs.len(), 1);
    assert_eq!(tree.stubs[0].name, "light_fn");
    assert_eq!(service.lookup_stubs("light_fn", "light").len(), 1);
    assert_eq!(service.search_stubs("light", Some("light"), 4).len(), 1);
    assert!(service.stamps().index_stamp() >= 1);
    assert!(service.stamps().file_stamp(Path::new("src/light.light")) >= 1);
    let snapshot = service.stamps().snapshot();
    assert!(snapshot.index >= 1 && snapshot.project >= 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn psi_service_local_scope_shadowing_references_and_rename() {
    use crate::language::OutlineKind;

    let root = temp_root("local-scope");
    let application = Application::new(root.join("config"));
    let project = application.open_project("local-scope");
    let service = project.psi();
    assert!(register_provider(
        &application.psi_registry(),
        PluginId("psi.mini"),
        Arc::new(MiniPsiProvider) as Arc<dyn PsiLanguageProvider>
    ));
    let path = Path::new("src/main.mini");
    let text = "fn main() {\n  let x = 1;\n  {\n    let x = 2;\n    use_value(x);\n  }\n  use_value(x);\n}\n";
    let cancel = CancelToken::new();
    // 先走公开 parse: 缓存 PSI 并从符号 side table 建 stub 索引。
    service
        .parse(path, "mini", 1, text, &cancel)
        .expect("解析 mini 文件");
    assert_eq!(service.lookup_stubs("main", "mini").len(), 1);
    assert_eq!(
        service
            .stub_index()
            .tree_for(path)
            .expect("stub tree")
            .stubs
            .len(),
        1
    );

    let outer_let = text.find("let x").expect("outer let");
    let inner_let = text[outer_let + 5..].find("let x").expect("inner let") + outer_let + 5;
    let outer_def_range = PsiByteRange::new(outer_let + 4, outer_let + 5);
    let inner_def_range = PsiByteRange::new(inner_let + 4, inner_let + 5);
    let first_use = text.find("use_value(x)").expect("inner use");
    let inner_ref = first_use + "use_value(".len();
    let second_use = text[first_use + 1..]
        .find("use_value(x)")
        .expect("outer use")
        + first_use
        + 1;
    let outer_ref = second_use + "use_value(".len();

    let inner = service
        .definition_at(path, "mini", text, inner_ref, &cancel)
        .expect("解析内层引用");
    assert_eq!(inner.targets.len(), 1);
    assert!(!inner.is_poly_variant);
    assert_eq!(inner.targets[0].selection_range, inner_def_range);
    assert_eq!(inner.targets[0].kind, OutlineKind::Variable);
    assert_eq!(
        inner.targets[0].definition_kind.as_deref(),
        Some("variable")
    );

    let outer = service
        .definition_at(path, "mini", text, outer_ref, &cancel)
        .expect("解析外层引用");
    assert_eq!(outer.targets.len(), 1);
    assert_eq!(outer.targets[0].selection_range, outer_def_range);

    let with_declaration = service
        .references_at(path, "mini", text, inner_ref, true, &cancel)
        .expect("局部引用（含声明）");
    assert_eq!(with_declaration.len(), 2);
    assert!(
        with_declaration
            .iter()
            .all(|reference| reference.path == path)
    );
    let references_only = service
        .references_at(path, "mini", text, inner_ref, false, &cancel)
        .expect("局部引用（不含声明）");
    assert_eq!(references_only.len(), 1);
    assert_eq!(
        references_only[0].range,
        PsiByteRange::new(inner_ref, inner_ref + 1)
    );

    assert_eq!(
        service
            .prepare_rename_at(path, "mini", text, inner_ref, &cancel)
            .expect("重命名预备"),
        Some(PsiByteRange::new(inner_ref, inner_ref + 1))
    );
    let plan = service
        .rename_at(path, "mini", text, inner_ref, "renamed", &cancel)
        .expect("局部重命名")
        .expect("重命名计划");
    assert!(plan.is_local_only);
    assert_eq!(plan.target.selection_range, inner_def_range);
    assert_eq!(plan.edits.len(), 2);
    let mut edited = text.to_string();
    let mut edits = plan.edits.clone();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    for edit in edits {
        assert_eq!(edit.path, path);
        assert_eq!(edit.range.slice(text), Some("x"));
        edited.replace_range(edit.range.start..edit.range.end, &edit.new_text);
    }
    assert!(edited.contains("let renamed = 2;"));
    assert!(edited.contains("use_value(renamed);"));
    assert!(edited.contains("let x = 1;"));

    assert!(
        service
            .rename_at(path, "mini", text, inner_ref, "bad name", &cancel)
            .expect("非法新名")
            .is_none()
    );
    assert!(
        service
            .rename_at(path, "mini", text, inner_ref, "x", &cancel)
            .expect("同名重命名")
            .is_none()
    );
    let unknown_text = "fn main() { unknown(); }";
    let unknown = service
        .definition_at(path, "mini", unknown_text, 13, &cancel)
        .expect("未解析符号仍返回软结果");
    assert!(unknown.targets.is_empty());
    assert!(unknown.is_soft);

    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        service
            .definition_at(path, "mini", text, inner_ref, &cancelled)
            .expect_err("取消应短路"),
        PsiError::Cancelled
    );
    assert!(matches!(
        service.definition_at(path, "missing", text, inner_ref, &cancel),
        Err(PsiError::UnsupportedLanguage(_))
    ));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn psi_service_cross_file_stub_resolution_references_rename_and_poly_variant() {
    let root = temp_root("cross-file");
    let app_dir = root.join("config");
    let src = root.join("src");
    std::fs::create_dir_all(&src).expect("建 src");
    let a = src.join("a.mini");
    let b = src.join("b.mini");
    let c = src.join("c.mini");
    let d = src.join("d.mini");
    let a_text = "fn helper() { return 1; }\n";
    let b_text = "fn main() { helper(); }\n";
    let c_text = "fn duplicated() { return 1; }\n";
    let d_text = "fn other() { duplicated(); }\n";
    let f = src.join("f.mini");
    let f_text = "fn consumer() {\n  let helper = 1;\n  use_value(helper);\n}\n";
    std::fs::write(&a, a_text).expect("写 a");
    std::fs::write(&b, b_text).expect("写 b");
    std::fs::write(&c, c_text).expect("写 c");
    std::fs::write(&d, d_text).expect("写 d");
    std::fs::write(&f, f_text).expect("写 f");

    let application = Application::new(app_dir);
    let project = application.open_project("cross-file");
    let service = project.psi();
    assert!(register_provider(
        &application.psi_registry(),
        PluginId("psi.mini"),
        Arc::new(MiniPsiProvider) as Arc<dyn PsiLanguageProvider>
    ));
    let cancel = CancelToken::new();
    for (path, text) in [
        (&a, a_text),
        (&b, b_text),
        (&c, c_text),
        (&d, d_text),
        (&f, f_text),
    ] {
        service
            .refresh_stubs_from_text(path, "mini", text, &cancel)
            .expect("刷新 stub");
    }
    assert_eq!(service.stub_index().file_count(), 5);
    assert_eq!(service.lookup_stubs("helper", "mini").len(), 1);

    let helper_in_a = a_text.find("helper").expect("a helper");
    let helper_in_b = b_text.find("helper").expect("b helper");
    let resolved = service
        .definition_at(&b, "mini", b_text, helper_in_b, &cancel)
        .expect("跨文件定义");
    assert_eq!(resolved.targets.len(), 1);
    assert!(!resolved.is_soft);
    assert_eq!(resolved.targets[0].path, a);
    assert_eq!(
        resolved.targets[0].selection_range,
        PsiByteRange::new(helper_in_a, helper_in_a + "helper".len())
    );
    assert_eq!(
        resolved.targets[0].kind,
        crate::language::OutlineKind::Function
    );

    let refs = service
        .references_at(&a, "mini", a_text, helper_in_a, true, &cancel)
        .expect("跨文件引用");
    assert_eq!(refs.len(), 2);
    assert_eq!(refs[0].path, a);
    assert_eq!(refs[1].path, b);
    assert_eq!(
        refs[1].range,
        PsiByteRange::new(helper_in_b, helper_in_b + "helper".len())
    );
    let refs_without_decl = service
        .references_at(&a, "mini", a_text, helper_in_a, false, &cancel)
        .expect("跨文件引用不含声明");
    assert_eq!(refs_without_decl.len(), 1);
    assert_eq!(refs_without_decl[0].path, b);

    let plan = service
        .rename_at(&b, "mini", b_text, helper_in_b, "renamed", &cancel)
        .expect("跨文件重命名")
        .expect("重命名计划");
    assert!(!plan.is_local_only);
    assert_eq!(plan.target.path, a);
    assert_eq!(plan.edits.len(), 2);
    let edit_a = plan
        .edits
        .iter()
        .find(|edit| edit.path == a)
        .expect("a 编辑");
    let edit_b = plan
        .edits
        .iter()
        .find(|edit| edit.path == b)
        .expect("b 编辑");
    assert_eq!(edit_a.range.slice(a_text), Some("helper"));
    assert_eq!(edit_b.range.slice(b_text), Some("helper"));
    assert_eq!(edit_a.new_text, "renamed");
    assert_eq!(edit_b.new_text, "renamed");
    assert_eq!(plan.expected_text.get(&a).map(String::as_str), Some(a_text));
    assert_eq!(plan.expected_text.get(&b).map(String::as_str), Some(b_text));
    assert_eq!(plan.expected_text.len(), 2);

    // 多个 stub 同名声明：C 调用处解析为 poly variant，重命名覆盖两处声明与调用。
    let duplicated_in_d = d_text.find("duplicated").expect("d duplicated");
    let duplicated = service
        .definition_at(&d, "mini", d_text, duplicated_in_d, &cancel)
        .expect("单候选解析");
    assert!(!duplicated.is_poly_variant);
    assert_eq!(duplicated.targets.len(), 1, "当前只有 c 声明 duplicated");
    let extra = src.join("e.mini");
    let extra_text = "fn duplicated() { return 2; }\n";
    std::fs::write(&extra, extra_text).expect("写 e");
    service
        .refresh_stubs_from_text(&extra, "mini", extra_text, &cancel)
        .expect("刷新 e stub");
    let ambiguous = service
        .definition_at(&d, "mini", d_text, duplicated_in_d, &cancel)
        .expect("多候选解析");
    assert!(ambiguous.is_poly_variant);
    assert_eq!(ambiguous.targets.len(), 2);
    let ambiguous_plan = service
        .rename_at(&d, "mini", d_text, duplicated_in_d, "renamed_dup", &cancel)
        .expect("多候选重命名")
        .expect("重命名计划");
    assert_eq!(ambiguous_plan.edits.len(), 3);

    std::fs::write(&a, format!("\n{a_text}")).expect("移动 a 声明");
    assert!(
        service
            .rename_at(&b, "mini", b_text, helper_in_b, "renamed", &cancel)
            .is_err()
    );
    std::fs::write(&a, a_text).expect("恢复 a");

    // 打开文档 overlay：parse 提供未保存文本后，source_text 与 Stub 索引都反映 overlay。
    let updated = "fn fresh_helper() { return 2; }\n";
    service
        .parse(&a, "mini", 2, updated, &cancel)
        .expect("解析 overlay");
    assert_eq!(service.source_text(&a).as_deref(), Some(updated));
    assert!(service.lookup_stubs("helper", "mini").is_empty());
    assert_eq!(service.lookup_stubs("fresh_helper", "mini").len(), 1);
    assert!(service.remove_file(&a));
    assert!(service.stub_index().tree_for(&a).is_none());
    assert!(service.source_text(&a).as_deref() != Some(updated));
    let _ = std::fs::remove_dir_all(&root);
}

fn test_byte_line_column(text: &str, offset: usize) -> LineColumn {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let character = text[line_start..offset]
        .chars()
        .map(|ch| ch.len_utf16() as u32)
        .sum();
    LineColumn::new(line, character)
}

/// 注入片段语言 provider：为 "target" 生成符号/高亮/折叠/大纲，并为 "syntax error" 生成诊断。
struct CodeBlockProvider {
    revision: Arc<AtomicU64>,
    parse_calls: AtomicUsize,
}

impl CodeBlockProvider {
    fn new(revision: Arc<AtomicU64>) -> Self {
        Self {
            revision,
            parse_calls: AtomicUsize::new(0),
        }
    }
}

impl PsiSymbolProvider for CodeBlockProvider {}
impl PsiResolveProvider for CodeBlockProvider {}
impl PsiReferenceProvider for CodeBlockProvider {}
impl PsiRenameProvider for CodeBlockProvider {}
impl PsiStubProvider for CodeBlockProvider {}
impl PsiInjectionProvider for CodeBlockProvider {}

impl PsiLanguageProvider for CodeBlockProvider {
    fn id(&self) -> &str {
        "test.code.psi"
    }

    fn languages(&self) -> Vec<String> {
        vec!["code".to_string()]
    }

    fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    fn parse(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        self.parse_calls.fetch_add(1, Ordering::SeqCst);
        let text = input.text;
        let len = text.len();
        let root = make_node(
            PsiNodeId::ROOT,
            "file",
            None,
            Vec::new(),
            PsiByteRange::new(0, len),
            true,
        );
        let mut file = PsiFile::new(
            input.path,
            input.language_id,
            input.document_version,
            self.revision(),
            len,
            root.clone(),
            vec![root],
        );
        let mut highlights = Vec::new();
        let mut folds = Vec::new();
        let mut outline = Vec::new();
        if let Some(start) = text.find("target") {
            let selection = PsiByteRange::new(start, start + 6);
            file.symbols.push(PsiSymbol {
                name: "target".to_string(),
                kind: OutlineKind::Function,
                range: PsiByteRange::new(0, len),
                selection_range: selection,
                detail: None,
                parent: None,
                node: None,
            });
            highlights.push(SyntaxSpan {
                range: start..start + 6,
                capture: "function".to_string(),
            });
            outline.push(DocumentSymbol {
                name: "target".to_string(),
                detail: None,
                kind: OutlineKind::Function,
                range: TextRange::new(LineColumn::new(0, 0), test_byte_line_column(text, len)),
                selection_range: TextRange::new(
                    test_byte_line_column(text, start),
                    test_byte_line_column(text, start + 6),
                ),
                children: Vec::new(),
            });
        }
        if let Some(start) = text.find("return") {
            highlights.push(SyntaxSpan {
                range: start..start + 6,
                capture: "keyword".to_string(),
            });
        }
        let line_count = text.lines().count() as u32;
        if line_count > 1 {
            folds.push(FoldRange {
                start_line: 0,
                end_line: line_count - 1,
            });
        }
        let has_errors = text.contains("syntax error");
        if has_errors {
            let range = PsiByteRange::new(0, 6.min(len));
            file.diagnostics.push(PsiDiagnostic {
                range,
                severity: PsiSeverity::Error,
                message: "code syntax error".to_string(),
                code: Some("code.syntax".to_string()),
            });
        }
        file.has_errors = has_errors;
        let snapshot = SyntaxSnapshot {
            language_id: input.language_id.to_string(),
            highlights,
            folds,
            outline,
            has_error: has_errors,
        };
        Ok(PsiParseOutcome {
            file,
            syntax: Some(snapshot),
        })
    }
}

/// 注入宿主 provider：用 `<<< lang` / `>>>` 围栏切出注入区域，并附带一条越界非法区域验证过滤。
struct InjectionHostProvider {
    revision: Arc<AtomicU64>,
    parse_calls: AtomicUsize,
    injection_calls: AtomicUsize,
}

impl InjectionHostProvider {
    fn new(revision: Arc<AtomicU64>) -> Self {
        Self {
            revision,
            parse_calls: AtomicUsize::new(0),
            injection_calls: AtomicUsize::new(0),
        }
    }
}

impl PsiSymbolProvider for InjectionHostProvider {}
impl PsiResolveProvider for InjectionHostProvider {}
impl PsiReferenceProvider for InjectionHostProvider {}
impl PsiRenameProvider for InjectionHostProvider {}
impl PsiStubProvider for InjectionHostProvider {}

impl PsiInjectionProvider for InjectionHostProvider {
    fn injection_regions(&self, _file: &PsiFile, text: &str) -> Vec<PsiInjectionRegion> {
        self.injection_calls.fetch_add(1, Ordering::SeqCst);
        let mut regions = scan_host_fences(text);
        regions.push(PsiInjectionRegion::new(
            "code",
            PsiByteRange::new(text.len() + 5, text.len() + 9),
            PsiByteRange::new(0, 1),
        ));
        regions
    }
}

impl PsiLanguageProvider for InjectionHostProvider {
    fn id(&self) -> &str {
        "test.host.psi"
    }

    fn languages(&self) -> Vec<String> {
        vec!["host".to_string()]
    }

    fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    fn parse(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError> {
        if cancel.is_cancelled() {
            return Err(PsiError::Cancelled);
        }
        self.parse_calls.fetch_add(1, Ordering::SeqCst);
        let text = input.text;
        let len = text.len();
        let root = make_node(
            PsiNodeId::ROOT,
            "file",
            None,
            Vec::new(),
            PsiByteRange::new(0, len),
            true,
        );
        let host_line_end = text.find('\n').unwrap_or(len).min(len);
        let selection_end = host_line_end.min(4);
        let selection = PsiByteRange::new(0, selection_end);
        let mut file = PsiFile::new(
            input.path,
            input.language_id,
            input.document_version,
            self.revision(),
            len,
            root.clone(),
            vec![root],
        );
        file.symbols.push(PsiSymbol {
            name: "host_symbol".to_string(),
            kind: OutlineKind::Other,
            range: PsiByteRange::new(0, host_line_end),
            selection_range: selection,
            detail: None,
            parent: None,
            node: None,
        });
        let snapshot = SyntaxSnapshot {
            language_id: input.language_id.to_string(),
            highlights: vec![SyntaxSpan {
                range: 0..selection_end,
                capture: "keyword".to_string(),
            }],
            folds: Vec::new(),
            outline: vec![DocumentSymbol {
                name: "host_symbol".to_string(),
                detail: None,
                kind: OutlineKind::Other,
                range: TextRange::new(
                    LineColumn::new(0, 0),
                    test_byte_line_column(text, host_line_end),
                ),
                selection_range: TextRange::new(
                    LineColumn::new(0, 0),
                    test_byte_line_column(text, selection_end),
                ),
                children: Vec::new(),
            }],
            has_error: false,
        };
        Ok(PsiParseOutcome {
            file,
            syntax: Some(snapshot),
        })
    }
}

fn scan_host_fences(text: &str) -> Vec<PsiInjectionRegion> {
    let mut lines = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        lines.push((offset, end, line));
        offset = end;
    }
    if offset < text.len() {
        lines.push((offset, text.len(), &text[offset..]));
    }
    let mut regions = Vec::new();
    let mut index = 0usize;
    while index < lines.len() {
        let (line_start, line_end, line) = lines[index];
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let Some(language) = trimmed.trim_start().strip_prefix("<<< ") else {
            index += 1;
            continue;
        };
        let language = language.trim().to_string();
        let mut closing = None;
        for (candidate_index, (candidate_start, candidate_end, candidate_line)) in
            lines.iter().enumerate().skip(index + 1)
        {
            let candidate = candidate_line.trim_end_matches(['\r', '\n']);
            if candidate.trim() == ">>>" {
                closing = Some((candidate_index, *candidate_start, *candidate_end));
                break;
            }
        }
        let (next_index, content_end, container_end) = match closing {
            Some((closing_index, closing_start, closing_end)) => {
                (closing_index + 1, closing_start, closing_end)
            }
            None => (lines.len(), text.len(), text.len()),
        };
        let content_start = line_end.min(content_end);
        if !language.is_empty() && content_start < content_end {
            regions.push(
                PsiInjectionRegion::new(
                    language,
                    PsiByteRange::new(content_start, content_end),
                    PsiByteRange::new(line_start, container_end),
                )
                .with_kind("test.fence"),
            );
        }
        index = next_index;
    }
    regions
}

#[test]
fn psi_file_view_maps_offsets_aggregates_syntax_diagnostics_and_stubs() {
    let root = temp_root("file-view");
    let application = Application::new(root.join("config"));
    let project = application.open_project("file-view");
    let service = project.psi();
    let host_revision = Arc::new(AtomicU64::new(1));
    let code_revision = Arc::new(AtomicU64::new(1));
    let host_provider = Arc::new(InjectionHostProvider::new(Arc::clone(&host_revision)));
    let code_provider = Arc::new(CodeBlockProvider::new(Arc::clone(&code_revision)));
    assert!(register_provider(
        &application.psi_registry(),
        PluginId("psi.host"),
        Arc::clone(&host_provider) as Arc<dyn PsiLanguageProvider>
    ));
    assert!(register_provider(
        &application.psi_registry(),
        PluginId("psi.code"),
        Arc::clone(&code_provider) as Arc<dyn PsiLanguageProvider>
    ));
    let text = "host line\n<<< code\nfn target() {\n  return 1;\n}\n>>>\ntext\n<<< code\nsyntax error\n>>>\n";
    let path = Path::new("docs/demo.host");
    let cancel = CancelToken::new();
    let document = service
        .parse(path, "host", 1, text, &cancel)
        .expect("解析宿主视图");
    assert_eq!(host_provider.parse_calls.load(Ordering::SeqCst), 1);
    assert_eq!(host_provider.injection_calls.load(Ordering::SeqCst), 1);
    assert_eq!(code_provider.parse_calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        document.view.injections.len(),
        2,
        "越界非法注入区域应被过滤"
    );

    let view = &document.view;
    let first = &view.injections[0];
    let first_text = "fn target() {\n  return 1;\n}\n";
    assert_eq!(first.language_id, "code");
    assert_eq!(
        first.kind.as_deref(),
        Some("test.fence"),
        "应保留注入类型标记"
    );
    assert_eq!(first.text(text), Some(first_text));
    assert_eq!(
        first.container_range.slice(text),
        Some("<<< code\nfn target() {\n  return 1;\n}\n>>>\n")
    );
    assert_eq!(first.host_start_line, 2);
    let target_host_start = text.find("fn target()").expect("target 行") + 3;
    assert_eq!(
        first.local_to_host_range(PsiByteRange::new(3, 9)),
        PsiByteRange::new(target_host_start, target_host_start + 6)
    );
    assert_eq!(first.host_to_local_offset(target_host_start), Some(3));
    assert_eq!(
        first.host_to_local_range(PsiByteRange::new(target_host_start, target_host_start + 6)),
        Some(PsiByteRange::new(3, 9))
    );
    assert_eq!(first.local_to_host_offset(9999), first.host_range.end);
    assert!(
        first
            .host_to_local_range(PsiByteRange::new(
                first.host_range.start - 1,
                first.host_range.start
            ))
            .is_none()
    );
    assert_eq!(first.local_to_host_offset(0), first.host_range.start);
    let opening_offset = text.find("<<< code").expect("opening fence");
    assert!(view.injection_at_host_offset(opening_offset).is_some());
    assert!(
        view.injection_content_at_host_offset(opening_offset)
            .is_none()
    );
    assert!(
        view.injection_content_at_host_offset(target_host_start)
            .is_some()
    );
    assert!(view.injection_at_host_offset(0).is_none());

    assert_eq!(view.local_to_host_offset(0, 3), Some(target_host_start));
    assert_eq!(view.host_to_local_offset(0, target_host_start), Some(3));
    assert!(
        view.local_to_host_range(99, PsiByteRange::new(0, 1))
            .is_none()
    );

    let aggregated = document.syntax.as_ref().expect("聚合语法快照");
    assert_eq!(aggregated.language_id, "host");
    assert!(aggregated.has_error, "注入片段语法错误应聚合到宿主");
    assert!(aggregated.highlights.iter().any(|span| {
        span.capture == "function" && span.range == (target_host_start..target_host_start + 6)
    }));
    assert!(aggregated.highlights.iter().any(|span| {
        span.capture == "keyword" && span.range.start == text.find("return").unwrap()
    }));
    assert!(aggregated.folds.contains(&FoldRange {
        start_line: 2,
        end_line: 4,
    }));
    assert!(
        aggregated
            .outline
            .iter()
            .any(|symbol| { symbol.name == "host_symbol" && symbol.detail.is_none() })
    );
    let target_symbol = aggregated
        .outline
        .iter()
        .find(|symbol| symbol.name == "target")
        .expect("注入符号进入聚合大纲");
    assert_eq!(target_symbol.detail.as_deref(), Some("[code]"));
    assert_eq!(target_symbol.selection_range.start, LineColumn::new(2, 3));
    assert_eq!(target_symbol.selection_range.end, LineColumn::new(2, 9));
    assert_eq!(
        aggregated
            .outline
            .iter()
            .map(|symbol| symbol.name.as_str())
            .collect::<Vec<_>>(),
        ["host_symbol", "target"],
        "宿主与注入大纲应按宿主位置排序"
    );

    let injected_diagnostics = view.injected_diagnostics_in_host();
    assert_eq!(injected_diagnostics.len(), 1);
    assert_eq!(injected_diagnostics[0].message, "code syntax error");
    let second_start = text.rfind("<<< code").unwrap() + "<<< code\n".len();
    assert_eq!(
        injected_diagnostics[0].range,
        PsiByteRange::new(second_start, second_start + 6)
    );

    let stubs = service.lookup_stubs("target", "host");
    assert_eq!(stubs.len(), 1);
    assert_eq!(stubs[0].stub.source_language.as_deref(), Some("code"));
    assert_eq!(
        stubs[0].stub.selection_range,
        PsiByteRange::new(target_host_start, target_host_start + 6)
    );
    assert!(
        stubs[0]
            .stub
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("[code]"))
    );
    assert_eq!(service.lookup_stubs("host_symbol", "host").len(), 1);
    assert_eq!(service.search_stubs("target", Some("host"), 10).len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn psi_file_view_cache_invalidates_on_injected_provider_revision_withdraw_and_remove() {
    let root = temp_root("view-cache");
    let application = Application::new(root.join("config"));
    let project = application.open_project("view-cache");
    let service = project.psi();
    let host_revision = Arc::new(AtomicU64::new(1));
    let code_revision = Arc::new(AtomicU64::new(1));
    let host_provider = Arc::new(InjectionHostProvider::new(Arc::clone(&host_revision)));
    let code_provider = Arc::new(CodeBlockProvider::new(Arc::clone(&code_revision)));
    assert!(register_provider(
        &application.psi_registry(),
        PluginId("psi.host"),
        Arc::clone(&host_provider) as Arc<dyn PsiLanguageProvider>
    ));
    assert!(register_provider(
        &application.psi_registry(),
        PluginId("psi.code"),
        Arc::clone(&code_provider) as Arc<dyn PsiLanguageProvider>
    ));
    let text = "host line\n<<< code\nfn target() {\n  return 1;\n}\n>>>\n";
    let path = Path::new("docs/cache.host");
    let cancel = CancelToken::new();
    let first = service
        .parse(path, "host", 1, text, &cancel)
        .expect("首次解析视图");
    assert_eq!(host_provider.parse_calls.load(Ordering::SeqCst), 1);
    assert_eq!(code_provider.parse_calls.load(Ordering::SeqCst), 1);
    let same = service
        .parse(path, "host", 1, text, &cancel)
        .expect("缓存命中");
    assert!(Arc::ptr_eq(&first, &same));
    assert_eq!(host_provider.parse_calls.load(Ordering::SeqCst), 1);
    assert_eq!(code_provider.parse_calls.load(Ordering::SeqCst), 1);
    assert!(service.file_view(path).is_some());
    assert_eq!(service.lookup_stubs("target", "host").len(), 1);

    // 注入片段 provider revision 变化：宿主 provider 未变也必须让旧视图失效并重建。
    code_revision.store(2, Ordering::SeqCst);
    assert!(service.file_view(path).is_none());
    assert!(service.cached_document(path, "host", 1).is_none());
    let second = service
        .parse(path, "host", 1, text, &cancel)
        .expect("注入 provider revision 变化后重建");
    assert!(!Arc::ptr_eq(&first, &second));
    assert!(
        second
            .view
            .injections
            .iter()
            .all(|injection| injection.provider_revision == 2)
    );
    assert!(code_provider.parse_calls.load(Ordering::SeqCst) >= 2);
    assert_eq!(service.lookup_stubs("target", "host").len(), 1);

    // 撤回注入语言 provider：旧视图缓存失效，重建后不再有注入片段/注入 stub。
    assert_eq!(
        application
            .psi_registry()
            .unregister_owner(PluginId("psi.code")),
        1
    );
    assert!(service.file_view(path).is_none());
    let withdrawn = service
        .parse(path, "host", 1, text, &cancel)
        .expect("撤回注入 provider 后仅宿主视图");
    assert!(withdrawn.view.injections.is_empty());
    assert_eq!(withdrawn.view.host.language_id, "host");
    assert!(service.lookup_stubs("target", "host").is_empty());
    assert_eq!(service.lookup_stubs("host_symbol", "host").len(), 1);

    // 宿主 provider revision 变化同样失效；remove_file 清理视图与 stub。
    host_revision.store(2, Ordering::SeqCst);
    assert!(service.document(path).is_none());
    assert!(service.remove_file(path));
    assert!(service.file_view(path).is_none());
    assert!(service.stub_index().tree_for(path).is_none());
    let _ = std::fs::remove_dir_all(&root);
}
