//! PSI provider 契约与注册表（静态受信语言包贡献；owner 覆盖栈可撤回恢复）。

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, RwLock};

use super::stub::PsiStubTree;
use super::types::{PsiByteRange, PsiFile, PsiResolveResult, PsiSymbol};
use super::view::PsiInjectionRegion;
use crate::language::SyntaxSnapshot;
use crate::language::inspections::InspectionRule;
use crate::plugin::PluginId;
use crate::tasks::CancelToken;

/// 一次解析输入：路径、语言、文档版本与当前文本快照。
#[derive(Clone, Copy, Debug)]
pub struct PsiParseInput<'a> {
    pub path: &'a Path,
    pub language_id: &'a str,
    pub document_version: u64,
    pub text: &'a str,
}

/// provider 解析结果：不可变 PSI 文件 + 可选的旧 `SyntaxSnapshot` 兼容桥。
#[derive(Clone, Debug)]
pub struct PsiParseOutcome {
    pub file: PsiFile,
    pub syntax: Option<SyntaxSnapshot>,
}

impl PsiParseOutcome {
    pub fn new(file: PsiFile) -> Self {
        Self { file, syntax: None }
    }

    pub fn with_syntax(mut self, syntax: SyntaxSnapshot) -> Self {
        self.syntax = Some(syntax);
        self
    }
}

/// PSI 构建/解析错误（解析失败不 panic；取消与不支持语言可区分）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PsiError {
    UnsupportedLanguage(String),
    Cancelled,
    Parse(String),
}

impl fmt::Display for PsiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLanguage(language) => write!(f, "没有可用的 PSI 提供者: {language}"),
            Self::Cancelled => f.write_str("PSI 解析已取消"),
            Self::Parse(message) => write!(f, "PSI 解析失败: {message}"),
        }
    }
}

impl std::error::Error for PsiError {}

/// 解析请求上下文（provider 自定义解析/引用能力时使用；默认由 `PsiService` 基于 PSI side table
/// 与 StubIndex 统一解析，provider 只需覆盖确有语言特殊语义的部分）。
pub struct PsiSemanticRequest<'a> {
    pub file: &'a PsiFile,
    pub text: &'a str,
    pub offset: usize,
}

/// 符号能力（窄能力 trait，对应 IntelliJ 符号声明/大纲；默认投影 `PsiFile::symbols`）。
pub trait PsiSymbolProvider: Send + Sync {
    fn symbols(&self, file: &PsiFile) -> Vec<PsiSymbol> {
        file.symbols.clone()
    }
}

/// 解析能力（窄能力 trait）；返回 `Ok(None)` 表示走服务默认的作用域/StubIndex 解析。
pub trait PsiResolveProvider: Send + Sync {
    fn resolve_reference(
        &self,
        _request: &PsiSemanticRequest<'_>,
    ) -> Result<Option<PsiResolveResult>, PsiError> {
        Ok(None)
    }
}

/// 文件内引用候选能力（窄能力 trait）；返回 `None` 时由服务基于 PSI 标识符叶节点 + 局部引用兜底。
pub trait PsiReferenceProvider: Send + Sync {
    fn reference_ranges_in_file(
        &self,
        _file: &PsiFile,
        _text: &str,
        _name: &str,
    ) -> Option<Vec<PsiByteRange>> {
        None
    }
}

/// 重命名能力（窄能力 trait）：语言插件可校验新名称合法性。
pub trait PsiRenameProvider: Send + Sync {
    fn validate_new_name(&self, new_name: &str) -> bool {
        let trimmed = new_name.trim();
        !trimmed.is_empty() && trimmed == new_name && !new_name.chars().any(char::is_whitespace)
    }
}

/// Stub 构建能力（窄能力 trait，对应 IntelliJ `LightStubBuilder`）：
/// 产品 provider 可直接从 CST/查询构建外部可见声明 stub，不构建完整 PSI arena。
pub trait PsiStubProvider: Send + Sync {
    fn stub_tree(
        &self,
        _input: &PsiParseInput<'_>,
        _cancel: &CancelToken,
    ) -> Result<Option<PsiStubTree>, PsiError> {
        Ok(None)
    }
}

/// 注入能力（窄能力 trait，对应 IntelliJ `MultiHostInjector`/`InjectedLanguageManager`）：
/// 宿主语言 provider 从宿主 PSI/文本产出注入区域（如 Markdown 代码块、模板脚本）。
pub trait PsiInjectionProvider: Send + Sync {
    fn injection_regions(&self, _file: &PsiFile, _text: &str) -> Vec<PsiInjectionRegion> {
        Vec::new()
    }
}

/// 语言 PSI provider（对应 IntelliJ `ParserDefinition` + PSI 构建器；必须 `Send + Sync`）。
///
/// provider 只做 CST → 中性 PSI 快照与 side table（symbols/diagnostics/scopes）的映射；
/// 解析/引用/重命名/Stub/注入能力拆为窄 trait，语言插件按能力实现默认钩子。
/// 不直接参与 UI/GPUI，也不依赖 LSP 类型。
pub trait PsiLanguageProvider:
    PsiSymbolProvider
    + PsiResolveProvider
    + PsiReferenceProvider
    + PsiRenameProvider
    + PsiStubProvider
    + PsiInjectionProvider
    + Send
    + Sync
{
    /// provider 稳定 id（日志/诊断用）。
    fn id(&self) -> &str;

    /// 支持的语言 id 列表（非空）。
    fn languages(&self) -> Vec<String>;

    /// Rules with stable IDs that may be configured without changing parser behavior.
    fn inspection_rules(&self) -> &'static [InspectionRule] {
        &[]
    }

    /// provider/query/映射 revision；变化时服务缓存自动失效。
    fn revision(&self) -> u64 {
        1
    }

    /// 同步解析；调用方负责在后台任务执行并传入取消令牌。
    fn parse(
        &self,
        input: &PsiParseInput<'_>,
        cancel: &CancelToken,
    ) -> Result<PsiParseOutcome, PsiError>;
}

/// 一条 PSI provider 贡献（由静态语言包经 `ContributionPipeline` 的 `PsiSink` 应用）。
#[derive(Clone)]
pub struct PsiContribution {
    pub provider: Arc<dyn PsiLanguageProvider>,
}

impl PsiContribution {
    pub fn new(provider: Arc<dyn PsiLanguageProvider>) -> Self {
        Self { provider }
    }
}

#[derive(Clone)]
struct OwnedPsiProvider {
    owner: PluginId,
    provider: Arc<dyn PsiLanguageProvider>,
}

/// Application 级 PSI provider 注册表：同一语言支持 owner 覆盖栈，按 owner 撤回时恢复先前 provider。
#[derive(Clone, Default)]
pub struct PsiProviderRegistry {
    inner: Arc<RwLock<BTreeMap<String, Vec<OwnedPsiProvider>>>>,
}

impl fmt::Debug for PsiProviderRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PsiProviderRegistry")
            .field("languages", &self.language_ids())
            .finish()
    }
}

impl PsiProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, Vec<OwnedPsiProvider>>> {
        self.inner
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, Vec<OwnedPsiProvider>>> {
        self.inner
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// 注册同一 owner 的一批 provider（先整体清除该 owner 旧条目，再按贡献顺序压栈；
    /// 供语言包批量贡献互补语言，避免同 owner 第二个 provider 清掉前一个）。
    pub fn register_owned_batch(
        &self,
        owner: PluginId,
        providers: &[Arc<dyn PsiLanguageProvider>],
    ) -> bool {
        if providers.is_empty() {
            return false;
        }
        let mut prepared: Vec<(Arc<dyn PsiLanguageProvider>, Vec<String>)> =
            Vec::with_capacity(providers.len());
        for provider in providers {
            let languages: Vec<String> = provider
                .languages()
                .into_iter()
                .map(|language| language.trim().to_string())
                .filter(|language| !language.is_empty())
                .collect();
            if languages.is_empty() {
                return false;
            }
            prepared.push((Arc::clone(provider), languages));
        }
        let mut map = self.write();
        for stack in map.values_mut() {
            stack.retain(|entry| entry.owner != owner);
        }
        map.retain(|_, stack| !stack.is_empty());
        for (provider, languages) in prepared {
            for language in languages {
                map.entry(language).or_default().push(OwnedPsiProvider {
                    owner,
                    provider: Arc::clone(&provider),
                });
            }
        }
        true
    }

    /// 注册某 owner 的单个 provider；先清除该 owner 在所有语言上的旧条目（重装/覆盖幂等）。
    pub fn register_owned(&self, owner: PluginId, provider: Arc<dyn PsiLanguageProvider>) -> bool {
        self.register_owned_batch(owner, &[provider])
    }

    /// 按 owner 撤回其全部 PSI provider 条目，返回移除数量；被覆盖的其他 owner 自动恢复生效。
    pub fn unregister_owner(&self, owner: PluginId) -> usize {
        let mut map = self.write();
        let mut removed = 0usize;
        for stack in map.values_mut() {
            let before = stack.len();
            stack.retain(|entry| entry.owner != owner);
            removed += before - stack.len();
        }
        map.retain(|_, stack| !stack.is_empty());
        removed
    }

    pub fn provider_for(&self, language_id: &str) -> Option<Arc<dyn PsiLanguageProvider>> {
        self.read()
            .get(language_id.trim())
            .and_then(|stack| stack.last())
            .map(|entry| Arc::clone(&entry.provider))
    }

    pub fn supports(&self, language_id: &str) -> bool {
        self.read().contains_key(language_id.trim())
    }

    pub fn owner_of(&self, language_id: &str) -> Option<PluginId> {
        self.read()
            .get(language_id.trim())
            .and_then(|stack| stack.last())
            .map(|entry| entry.owner)
    }

    pub fn inspection_rules(&self) -> Vec<InspectionRule> {
        let providers: Vec<_> = self
            .read()
            .values()
            .filter_map(|stack| stack.last())
            .map(|entry| Arc::clone(&entry.provider))
            .collect();
        let mut rules = BTreeMap::new();
        for provider in providers {
            for rule in provider.inspection_rules() {
                rules.entry(rule.code).or_insert(*rule);
            }
        }
        rules.into_values().collect()
    }

    pub fn language_ids(&self) -> Vec<String> {
        self.read().keys().cloned().collect()
    }
}

/// 测试/夹具便捷构造：把 provider 注册到 owner 下。
pub fn register_provider(
    registry: &PsiProviderRegistry,
    owner: PluginId,
    provider: Arc<dyn PsiLanguageProvider>,
) -> bool {
    registry.register_owned(owner, provider)
}
