//! 中性语法快照与可克隆语法注册表（INF-P2.3 / 语言中立化 / PLG-1）。
//!
//! 平台只定义 `SyntaxSnapshot`（高亮 span、折叠区间、文档符号大纲）、
//! [`SyntaxLanguage`] 扩展契约与 [`SyntaxRegistry`] 服务；具体语言 grammar/query 由产品插件
//! 通过贡献流水线注册进 Application 的 `SyntaxRegistry`，注册项带 `PluginId` owner，
//! 可按 owner 撤回并恢复先前覆盖的 grammar。旧的 [`SyntaxEngine`] 静态便捷入口保留为
//! 进程级兼容 facade，生产消费者（索引/编辑器）应持有注入的 `SyntaxRegistry` 克隆句柄。

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, OnceLock, RwLock};

use super::types::DocumentSymbol;
use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};
use crate::plugin::PluginId;

/// 一条高亮片段：UTF-8 字节区间 + 规范化前的捕获名。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxSpan {
    pub range: Range<usize>,
    pub capture: String,
}

/// 折叠行区间：与 gpui-kit `FoldRange` 同语义，折叠后隐藏 `start_line+1..=end_line`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FoldRange {
    pub start_line: u32,
    pub end_line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxSnapshot {
    pub language_id: String,
    pub highlights: Vec<SyntaxSpan>,
    pub folds: Vec<FoldRange>,
    pub outline: Vec<DocumentSymbol>,
    pub has_error: bool,
}

impl SyntaxSnapshot {
    pub fn empty(language_id: impl Into<String>) -> Self {
        Self {
            language_id: language_id.into(),
            highlights: Vec::new(),
            folds: Vec::new(),
            outline: Vec::new(),
            has_error: false,
        }
    }

    /// 把大纲展平成 `(depth, symbol)` 行，供 Structure 面板按序渲染。
    pub fn outline_rows(&self) -> Vec<(u32, &DocumentSymbol)> {
        fn visit<'a>(
            depth: u32,
            symbols: &'a [DocumentSymbol],
            out: &mut Vec<(u32, &'a DocumentSymbol)>,
        ) {
            for symbol in symbols {
                out.push((depth, symbol));
                visit(depth + 1, &symbol.children, out);
            }
        }
        let mut rows = Vec::new();
        visit(0, &self.outline, &mut rows);
        rows
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxError {
    UnsupportedLanguage(String),
    Parse(String),
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLanguage(id) => write!(f, "没有可用的语法解析器: {id}"),
            Self::Parse(message) => write!(f, "语法解析失败: {message}"),
        }
    }
}

impl std::error::Error for SyntaxError {}

/// 语言语法提供者（产品/插件实现，必须 `Send + Sync` 以支持后台解析）。
pub trait SyntaxLanguage: Send + Sync {
    fn parse(&self, text: &str) -> Result<SyntaxSnapshot, SyntaxError>;
}

#[derive(Clone)]
struct OwnedGrammar {
    owner: PluginId,
    grammar: Arc<dyn SyntaxLanguage>,
}

/// Application 级语法注册表服务：`Arc<RwLock<...>>` 可克隆句柄，后台解析任务持有自己的克隆。
///
/// 同一语言 id 支持 owner 覆盖栈：后注册者生效；按 owner 撤回时移除该 owner 的全部条目，
/// 若仍有先前提供者则自动恢复（不会把被覆盖的内置 grammar 一起丢掉）。
#[derive(Clone)]
pub struct SyntaxRegistry {
    inner: Arc<RwLock<BTreeMap<String, Vec<OwnedGrammar>>>>,
}

impl Default for SyntaxRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for SyntaxRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SyntaxRegistry")
            .field("languages", &self.language_ids())
            .finish()
    }
}

impl SyntaxRegistry {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(BTreeMap::new())),
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, Vec<OwnedGrammar>>> {
        self.inner
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, Vec<OwnedGrammar>>> {
        self.inner
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// 注册/替换某 owner 的语法提供者；同一 owner 对同一语言重复注册保持幂等。
    pub fn register_owned(
        &self,
        owner: PluginId,
        language_id: impl Into<String>,
        grammar: Arc<dyn SyntaxLanguage>,
    ) -> bool {
        let language_id = language_id.into();
        let trimmed = language_id.trim();
        if trimmed.is_empty() {
            return false;
        }
        let mut map = self.write();
        let stack = map.entry(trimmed.to_string()).or_default();
        stack.retain(|entry| entry.owner != owner);
        stack.push(OwnedGrammar { owner, grammar });
        true
    }

    /// 移除一个语言 id 的全部提供者（及其覆盖栈）。
    pub fn unregister_grammar(&self, language_id: &str) -> bool {
        self.write().remove(language_id.trim()).is_some()
    }

    /// 按 owner 撤回该插件注册的全部语法提供者，返回移除的注册条目数；恢复被覆盖的其它 owner。
    pub fn unregister_owner(&self, owner: PluginId) -> usize {
        let mut map = self.write();
        let mut removed = 0usize;
        map.retain(|_, stack| {
            let before = stack.len();
            stack.retain(|entry| entry.owner != owner);
            removed += before - stack.len();
            !stack.is_empty()
        });
        removed
    }

    pub fn supports(&self, language_id: &str) -> bool {
        self.read()
            .get(language_id.trim())
            .is_some_and(|stack| !stack.is_empty())
    }

    pub fn owner_of(&self, language_id: &str) -> Option<PluginId> {
        self.read()
            .get(language_id.trim())
            .and_then(|stack| stack.last())
            .map(|entry| entry.owner)
    }

    pub fn language_ids(&self) -> Vec<String> {
        self.read()
            .iter()
            .filter(|(_, stack)| !stack.is_empty())
            .map(|(language_id, _)| language_id.clone())
            .collect()
    }

    /// 解析文本并返回高亮/折叠/大纲快照。未注册语法返回 `UnsupportedLanguage`。
    pub fn parse(&self, language_id: &str, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
        let grammar = self
            .read()
            .get(language_id.trim())
            .and_then(|stack| stack.last())
            .map(|entry| Arc::clone(&entry.grammar))
            .ok_or_else(|| SyntaxError::UnsupportedLanguage(language_id.to_string()))?;
        let mut snapshot = grammar.parse(text)?;
        if snapshot.language_id.is_empty() {
            snapshot.language_id = language_id.to_string();
        }
        Ok(snapshot)
    }
}

impl Application {
    /// Application 级语法注册表服务（平台默认安装，供索引与编辑器任务持有克隆句柄）。
    pub fn syntax_registry(&self) -> SyntaxRegistry {
        self.services()
            .get::<SyntaxRegistry>()
            .map(|registry| (*registry).clone())
            .expect("SyntaxRegistry 在 PlatformServices::install 中注册")
    }
}

const LEGACY_OWNER: PluginId = PluginId("keyide.legacy-syntax");

struct SyntaxSink;

impl ContributionSink for SyntaxSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::Syntax
    }

    fn validate(
        &self,
        _application: &Application,
        _owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let mut ids = std::collections::BTreeSet::new();
        for contribution in &batch.syntax {
            if contribution.language_id.trim().is_empty() {
                return Err("语法语言 id 不能为空".to_string());
            }
            if !ids.insert(contribution.language_id.trim()) {
                return Err(format!("语法提供者重复: {}", contribution.language_id));
            }
        }
        Ok(())
    }

    fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let registry = application.syntax_registry();
        for contribution in &batch.syntax {
            if !registry.register_owned(
                owner.plugin,
                contribution.language_id.clone(),
                Arc::clone(&contribution.grammar),
            ) {
                return Err(format!("语法语言 id 无效: {}", contribution.language_id));
            }
        }
        Ok(())
    }

    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize {
        application.syntax_registry().unregister_owner(owner.plugin)
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(std::rc::Rc::new(SyntaxSink));
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(SyntaxRegistry::new());
}

fn legacy_registry() -> &'static SyntaxRegistry {
    static REGISTRY: OnceLock<SyntaxRegistry> = OnceLock::new();
    REGISTRY.get_or_init(SyntaxRegistry::new)
}

/// 兼容旧调用的静态便捷入口：转发到进程级默认 `SyntaxRegistry`（legacy owner）。
/// 平台生产服务与产品插件应使用 `Application::syntax_registry()` 注入的注册表。
pub struct SyntaxEngine;

impl SyntaxEngine {
    /// 注册/替换某个语言 id 的语法提供者（兼容旧入口，归属 legacy owner）。
    pub fn register_grammar(language_id: impl Into<String>, grammar: Arc<dyn SyntaxLanguage>) {
        legacy_registry().register_owned(LEGACY_OWNER, language_id, grammar);
    }

    pub fn unregister_grammar(language_id: &str) -> bool {
        legacy_registry().unregister_grammar(language_id)
    }

    pub fn supports(language_id: &str) -> bool {
        legacy_registry().supports(language_id)
    }

    /// 解析文本并返回高亮/折叠/大纲快照。未注册语法返回 `UnsupportedLanguage`。
    pub fn parse(language_id: &str, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
        legacy_registry().parse(language_id, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeGrammar(&'static str);

    impl SyntaxLanguage for FakeGrammar {
        fn parse(&self, text: &str) -> Result<SyntaxSnapshot, SyntaxError> {
            if text == "fail" {
                return Err(SyntaxError::Parse("fake failure".into()));
            }
            let mut snapshot = SyntaxSnapshot::empty(self.0);
            snapshot.highlights.push(SyntaxSpan {
                range: 0..text.len(),
                capture: "keyword".into(),
            });
            let mut symbol = DocumentSymbol {
                name: "fake".to_string(),
                detail: None,
                kind: super::super::types::OutlineKind::Function,
                range: super::super::types::TextRange::new(
                    super::super::types::LineColumn::new(0, 0),
                    super::super::types::LineColumn::new(0, 4),
                ),
                selection_range: super::super::types::TextRange::new(
                    super::super::types::LineColumn::new(0, 0),
                    super::super::types::LineColumn::new(0, 4),
                ),
                children: Vec::new(),
            };
            symbol.detail = Some("detail".into());
            snapshot.outline.push(symbol);
            Ok(snapshot)
        }
    }

    #[test]
    fn engine_is_empty_until_a_grammar_is_registered() {
        assert!(!SyntaxEngine::supports("test.fake.unknown"));
        assert!(matches!(
            SyntaxEngine::parse("test.fake.unknown", "x"),
            Err(SyntaxError::UnsupportedLanguage(_))
        ));
        SyntaxEngine::register_grammar("test.fake.registry", Arc::new(FakeGrammar("test.fake")));
        assert!(SyntaxEngine::supports("test.fake.registry"));
        let snapshot = SyntaxEngine::parse("test.fake.registry", "hello").expect("fake grammar");
        assert_eq!(snapshot.language_id, "test.fake");
        assert_eq!(snapshot.highlights[0].capture, "keyword");
        assert_eq!(snapshot.outline[0].name, "fake");
        assert_eq!(snapshot.outline_rows().len(), 1);
        assert!(matches!(
            SyntaxEngine::parse("test.fake.registry", "fail"),
            Err(SyntaxError::Parse(_))
        ));
        assert!(SyntaxEngine::unregister_grammar("test.fake.registry"));
        assert!(!SyntaxEngine::unregister_grammar("test.fake.registry"));
    }

    #[test]
    fn registry_tracks_owner_overrides_and_restores_previous_grammar() {
        let registry = SyntaxRegistry::new();
        let builtin = PluginId("builtin");
        let extension = PluginId("extension");
        assert!(registry.register_owned(builtin, "demo", Arc::new(FakeGrammar("builtin"))));
        assert!(registry.register_owned(builtin, "demo", Arc::new(FakeGrammar("builtin-v2"))));
        assert_eq!(registry.owner_of("demo"), Some(builtin));
        assert_eq!(
            registry.parse("demo", "x").unwrap().language_id,
            "builtin-v2"
        );
        assert!(registry.register_owned(extension, "demo", Arc::new(FakeGrammar("extension"))));
        assert_eq!(registry.owner_of("demo"), Some(extension));
        assert_eq!(
            registry.parse("demo", "x").unwrap().language_id,
            "extension"
        );
        assert_eq!(registry.unregister_owner(extension), 1);
        assert_eq!(registry.owner_of("demo"), Some(builtin));
        assert_eq!(
            registry.parse("demo", "x").unwrap().language_id,
            "builtin-v2"
        );
        assert_eq!(registry.unregister_owner(builtin), 1);
        assert!(!registry.supports("demo"));
        assert!(registry.language_ids().is_empty());
    }
}
