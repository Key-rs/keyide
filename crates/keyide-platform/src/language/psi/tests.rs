use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use super::*;
use crate::application::Application;
use crate::contribution::{ContributionBatch, ContributionOwner, ContributionPipeline};
use crate::language::SyntaxSnapshot;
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

    // provider revision 变化时即使文档版本相同也重新解析。
    provider.revision.store(2, Ordering::SeqCst);
    let v2_again = service
        .parse(path, "demo", 2, "error text", &cancel)
        .expect("revision 变化重算");
    assert_eq!(provider.calls(), 3);
    assert_eq!(v2_again.file.provider_revision, 2);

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
