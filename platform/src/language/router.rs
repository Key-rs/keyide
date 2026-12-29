//! 产品语言特性统一路由（PSI-3）：按能力矩阵在 LSP 与 PSI/内置语法之间做确定性选择，
//! 为结果附带来源（`Lsp`/`Psi`/`Builtin`）与文档/provider/index 版本戳，并合并去重诊断。
//!
//! 约束：
//! - 本模块属于产品适配层，但只读写平台中性 DTO；不出现 `lsp_types`/GPUI 类型；
//! - 补全/hover/签名/格式化/code action/语义诊断仅 LSP；大纲/折叠/高亮/语法诊断即时走 PSI/内置；
//! - 定义/引用/重命名/文档高亮 LSP 优先，LSP 未运行、未声明能力、失败、超时或空结果回退 PSI；
//!   无法完整应用的 LSP 重命名编辑直接拒绝，不回退。
//! - 工作区符号 PSI stub 优先并可合并 LSP 覆盖层（IndexService 既有合并在其上层完成）；
//! - 诊断合并：LSP 优先，PSI 语法诊断即时可见，按范围/消息去重且保留来源字段。

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::language::{
    Diagnostic as PlatformDiagnostic, DiagnosticSeverity, DocumentHighlight, DocumentHighlightKind,
    FileEdit, LanguageCapabilities, LanguageError, LanguageService, Location, PsiFile, PsiFileView,
    PsiService, PsiSeverity, PsiTarget, TextEdit, TextRange, WorkspaceEdit,
};
use crate::tasks::CancelToken;
use futures::future::{self, Either};

/// LSP 优先请求的默认超时窗口；超时后立即回退 PSI 本地基线。
pub const DEFAULT_LSP_FEATURE_TIMEOUT: Duration = Duration::from_millis(1_000);
/// PSI 语法诊断在编辑器/Problems 中展示的来源标识。
pub const PSI_DIAGNOSTIC_SOURCE: &str = "keyide.psi";

/// 语言特性结果来源（计划约定的 `Lsp|Psi|Builtin` 三值）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FeatureSource {
    Lsp,
    Psi,
    Builtin,
}

impl FeatureSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lsp => "lsp",
            Self::Psi => "psi",
            Self::Builtin => "builtin",
        }
    }
}

impl std::fmt::Display for FeatureSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 完整能力矩阵定义：部分 feature 由编辑器/面板直接消费或由测试覆盖，统一保留供路由判定。
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LanguageFeature {
    Completion,
    Hover,
    SignatureHelp,
    Formatting,
    CodeActions,
    TypeDiagnostics,
    DocumentSymbols,
    Folding,
    Highlighting,
    SyntaxDiagnostics,
    Definition,
    References,
    Rename,
    DocumentHighlights,
    WorkspaceSymbols,
}

impl LanguageFeature {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completion => "completion",
            Self::Hover => "hover",
            Self::SignatureHelp => "signature_help",
            Self::Formatting => "formatting",
            Self::CodeActions => "code_actions",
            Self::TypeDiagnostics => "type_diagnostics",
            Self::DocumentSymbols => "document_symbols",
            Self::Folding => "folding",
            Self::Highlighting => "highlighting",
            Self::SyntaxDiagnostics => "syntax_diagnostics",
            Self::Definition => "definition",
            Self::References => "references",
            Self::Rename => "rename",
            Self::DocumentHighlights => "document_highlights",
            Self::WorkspaceSymbols => "workspace_symbols",
        }
    }
}

/// 能力路由策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoutePolicy {
    /// 仅 LSP（补全/hover/签名/格式化/code action/语义诊断）。
    LspOnly,
    /// 仅 PSI/内置语法（大纲/折叠/高亮/语法诊断）。
    PsiOnly,
    /// LSP 优先，LSP 不可用/失败/超时/空结果时回退 PSI。
    LspPreferredWithPsiFallback,
    /// PSI stub 优先，并允许合并 LSP 覆盖层（工作区符号）。
    PsiPreferredWithLspMerge,
}

pub const fn policy_for(feature: LanguageFeature) -> RoutePolicy {
    match feature {
        LanguageFeature::Completion
        | LanguageFeature::Hover
        | LanguageFeature::SignatureHelp
        | LanguageFeature::Formatting
        | LanguageFeature::CodeActions
        | LanguageFeature::TypeDiagnostics => RoutePolicy::LspOnly,
        LanguageFeature::DocumentSymbols
        | LanguageFeature::Folding
        | LanguageFeature::Highlighting
        | LanguageFeature::SyntaxDiagnostics => RoutePolicy::PsiOnly,
        LanguageFeature::Definition
        | LanguageFeature::References
        | LanguageFeature::Rename
        | LanguageFeature::DocumentHighlights => RoutePolicy::LspPreferredWithPsiFallback,
        LanguageFeature::WorkspaceSymbols => RoutePolicy::PsiPreferredWithLspMerge,
    }
}

fn lsp_supports_feature(feature: LanguageFeature, capabilities: &LanguageCapabilities) -> bool {
    match feature {
        LanguageFeature::Completion => capabilities.completion,
        LanguageFeature::Hover => capabilities.hover,
        LanguageFeature::SignatureHelp => capabilities.signature_help,
        LanguageFeature::Formatting => capabilities.formatting,
        LanguageFeature::CodeActions => capabilities.code_actions,
        LanguageFeature::TypeDiagnostics => {
            capabilities.diagnostics || capabilities.pull_diagnostics
        }
        LanguageFeature::DocumentSymbols => capabilities.document_symbols,
        LanguageFeature::Definition => capabilities.definition,
        LanguageFeature::References => capabilities.references,
        LanguageFeature::Rename => capabilities.rename,
        LanguageFeature::DocumentHighlights => capabilities.document_highlights,
        LanguageFeature::WorkspaceSymbols => capabilities.workspace_symbols,
        LanguageFeature::Folding
        | LanguageFeature::Highlighting
        | LanguageFeature::SyntaxDiagnostics => false,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureStamp {
    pub document_version: Option<u64>,
    pub provider_revision: Option<u64>,
    pub index_generation: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteMeta {
    pub feature: LanguageFeature,
    pub source: FeatureSource,
    pub degraded_reason: Option<String>,
    pub stamp: FeatureStamp,
}

impl RouteMeta {
    /// 仅在 LSP 失败/超时/空结果等异常降级时返回原因（正常未运行/未声明回退不刷警告日志）。
    pub fn failure_reason(&self) -> Option<&str> {
        self.degraded_reason.as_deref().filter(|reason| {
            reason.contains("降级")
                || reason.contains("失败")
                || reason.contains("超时")
                || reason.contains("空结果")
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Routed<T> {
    pub value: T,
    pub meta: RouteMeta,
}

impl<T> Routed<T> {
    pub fn source(&self) -> FeatureSource {
        self.meta.source
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutedLocation {
    pub path: PathBuf,
    pub range: TextRange,
    pub selection_range: TextRange,
    pub source: FeatureSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteDecision {
    pub feature: LanguageFeature,
    pub policy: RoutePolicy,
    pub primary: Option<FeatureSource>,
    pub fallback: Option<FeatureSource>,
    pub degraded_reason: Option<String>,
    pub lsp_available: bool,
    pub psi_available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LspAttemptError {
    TimedOut,
    Failed(LanguageError),
}

impl std::fmt::Display for LspAttemptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TimedOut => f.write_str("LSP 请求超时"),
            Self::Failed(message) => write!(f, "LSP 请求失败: {message}"),
        }
    }
}

/// 让 LSP 请求与调用方提供的超时 future 竞速；超时返回 [`LspAttemptError::TimedOut`]。
pub async fn run_lsp_request<Fut, TimeoutFut, T>(
    request: Fut,
    timeout: TimeoutFut,
) -> Result<T, LspAttemptError>
where
    Fut: Future<Output = Result<T, LanguageError>>,
    TimeoutFut: Future<Output = ()>,
{
    futures::pin_mut!(request);
    futures::pin_mut!(timeout);
    match future::select(request, timeout).await {
        Either::Left((result, _)) => result.map_err(LspAttemptError::Failed),
        Either::Right(((), _)) => Err(LspAttemptError::TimedOut),
    }
}

/// 统一语言特性路由器：每个编辑器标签/LSP 绑定持有一份，可克隆传入后台任务。
#[derive(Clone)]
pub struct LanguageFeatureRouter {
    lsp: Option<Arc<dyn LanguageService>>,
    capabilities: LanguageCapabilities,
    psi: Option<PsiService>,
    language_id: String,
    timeout: Duration,
}

impl LanguageFeatureRouter {
    pub fn new(
        lsp: Option<Arc<dyn LanguageService>>,
        psi: Option<PsiService>,
        language_id: impl Into<String>,
    ) -> Self {
        let language_id = language_id.into();
        let capabilities = lsp
            .as_ref()
            .map(|service| service.capabilities())
            .unwrap_or_default();
        let psi = psi.filter(|psi| psi.supports(&language_id));
        Self {
            lsp,
            capabilities,
            psi,
            language_id,
            timeout: DEFAULT_LSP_FEATURE_TIMEOUT,
        }
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    pub fn language_id(&self) -> &str {
        &self.language_id
    }

    pub fn lsp_supports(&self, feature: LanguageFeature) -> bool {
        self.lsp.is_some() && lsp_supports_feature(feature, &self.capabilities)
    }

    pub fn psi_supported(&self) -> bool {
        self.psi.is_some()
    }

    pub fn decision(&self, feature: LanguageFeature) -> RouteDecision {
        let policy = policy_for(feature);
        let lsp_available = self.lsp_supports(feature);
        let psi_available = self.psi_supported();
        match policy {
            RoutePolicy::LspOnly => {
                let primary = lsp_available.then_some(FeatureSource::Lsp);
                let degraded_reason = if primary.is_none() {
                    Some(if self.lsp.is_none() {
                        "语言服务器未运行".to_string()
                    } else {
                        "语言服务器未声明该能力".to_string()
                    })
                } else {
                    None
                };
                RouteDecision {
                    feature,
                    policy,
                    primary,
                    fallback: None,
                    degraded_reason,
                    lsp_available,
                    psi_available,
                }
            }
            RoutePolicy::PsiOnly => {
                let primary = Some(if psi_available {
                    FeatureSource::Psi
                } else {
                    FeatureSource::Builtin
                });
                let degraded_reason =
                    (!psi_available).then(|| "PSI 不可用，使用内置语法回退".to_string());
                RouteDecision {
                    feature,
                    policy,
                    primary,
                    fallback: None,
                    degraded_reason,
                    lsp_available,
                    psi_available,
                }
            }
            RoutePolicy::LspPreferredWithPsiFallback => {
                if lsp_available {
                    RouteDecision {
                        feature,
                        policy,
                        primary: Some(FeatureSource::Lsp),
                        fallback: psi_available.then_some(FeatureSource::Psi),
                        degraded_reason: None,
                        lsp_available,
                        psi_available,
                    }
                } else if psi_available {
                    let reason = if self.lsp.is_none() {
                        "语言服务器未运行，使用 PSI 本地回退"
                    } else {
                        "语言服务器未声明该能力，使用 PSI 本地回退"
                    };
                    RouteDecision {
                        feature,
                        policy,
                        primary: Some(FeatureSource::Psi),
                        fallback: None,
                        degraded_reason: Some(reason.to_string()),
                        lsp_available,
                        psi_available,
                    }
                } else {
                    RouteDecision {
                        feature,
                        policy,
                        primary: None,
                        fallback: None,
                        degraded_reason: Some("没有可用的语言引擎".to_string()),
                        lsp_available,
                        psi_available,
                    }
                }
            }
            RoutePolicy::PsiPreferredWithLspMerge => {
                let primary = psi_available.then_some(FeatureSource::Psi);
                let lsp_layer = lsp_available.then_some(FeatureSource::Lsp);
                let (primary, fallback, degraded_reason) = match (primary, lsp_layer) {
                    (Some(psi), lsp) => (Some(psi), lsp, None),
                    (None, Some(lsp)) => (
                        Some(lsp),
                        None,
                        Some("PSI stub 不可用，仅使用 LSP 工作区符号".to_string()),
                    ),
                    (None, None) => (None, None, Some("没有可用的工作区符号来源".to_string())),
                };
                RouteDecision {
                    feature,
                    policy,
                    primary,
                    fallback,
                    degraded_reason,
                    lsp_available,
                    psi_available,
                }
            }
        }
    }

    fn stamp(&self, document_version: u64) -> FeatureStamp {
        let (provider_revision, index_generation) = match &self.psi {
            Some(psi) => (
                psi.registry()
                    .provider_for(&self.language_id)
                    .map(|provider| provider.revision()),
                Some(psi.stub_index().generation()),
            ),
            None => (None, None),
        };
        FeatureStamp {
            document_version: Some(document_version),
            provider_revision,
            index_generation,
        }
    }

    fn meta(
        &self,
        feature: LanguageFeature,
        source: FeatureSource,
        degraded_reason: Option<String>,
        document_version: u64,
    ) -> RouteMeta {
        RouteMeta {
            feature,
            source,
            degraded_reason,
            stamp: self.stamp(document_version),
        }
    }

    /// 定义跳转：LSP 优先（超时/失败/空结果降级），PSI 作为本地基线。
    #[allow(clippy::too_many_arguments)]
    pub async fn definition<Timer: Future<Output = ()>>(
        &self,
        path: &Path,
        text: &str,
        offset: usize,
        document_version: u64,
        timeout: Timer,
        cancel: &CancelToken,
    ) -> Routed<Vec<RoutedLocation>> {
        let feature = LanguageFeature::Definition;
        let decision = self.decision(feature);
        let mut degraded = decision.degraded_reason.clone();
        if decision.primary == Some(FeatureSource::Lsp)
            && let Some(service) = &self.lsp
        {
            let position = crate::language::byte_offset_to_line_column(text, offset);
            match run_lsp_request(service.definition(path, position), timeout).await {
                Ok(locations) if !locations.is_empty() => {
                    return Routed {
                        value: locations_to_routed(locations, FeatureSource::Lsp),
                        meta: self.meta(feature, FeatureSource::Lsp, None, document_version),
                    };
                }
                Ok(_) => degraded = Some("LSP 定义跳转返回空结果".to_string()),
                Err(error) => degraded = Some(format!("LSP 定义跳转降级: {error}")),
            }
        }
        if try_psi(&decision)
            && let Some(psi) = &self.psi
        {
            match psi.definition_at(path, &self.language_id, text, offset, cancel) {
                Ok(result) if !result.targets.is_empty() => {
                    let value = psi_targets_to_locations(psi, path, text, &result.targets);
                    return Routed {
                        value,
                        meta: self.meta(feature, FeatureSource::Psi, degraded, document_version),
                    };
                }
                Ok(_) => degraded = Some(merge_reasons(degraded, "PSI 未解析到定义")),
                Err(error) => {
                    degraded = Some(merge_reasons(degraded, format!("PSI 定义失败: {error}")));
                }
            }
        }
        let source = if try_psi(&decision) && self.psi.is_some() {
            FeatureSource::Psi
        } else {
            decision.primary.unwrap_or(FeatureSource::Builtin)
        };
        Routed {
            value: Vec::new(),
            meta: self.meta(feature, source, degraded, document_version),
        }
    }

    /// 查找引用：LSP 优先，失败/超时/空结果回退 PSI 多文件引用扫描。
    ///
    /// 当前由路由契约测试与后续 Find References 动作消费；文档高亮走 `document_highlights`。
    #[allow(dead_code)]
    #[allow(clippy::too_many_arguments)]
    pub async fn references<Timer: Future<Output = ()>>(
        &self,
        path: &Path,
        text: &str,
        offset: usize,
        include_declaration: bool,
        document_version: u64,
        timeout: Timer,
        cancel: &CancelToken,
    ) -> Routed<Vec<RoutedLocation>> {
        let feature = LanguageFeature::References;
        let decision = self.decision(feature);
        let mut degraded = decision.degraded_reason.clone();
        if decision.primary == Some(FeatureSource::Lsp)
            && let Some(service) = &self.lsp
        {
            let position = crate::language::byte_offset_to_line_column(text, offset);
            match run_lsp_request(
                service.references(path, position, include_declaration),
                timeout,
            )
            .await
            {
                Ok(locations) => {
                    return Routed {
                        value: locations_to_routed(locations, FeatureSource::Lsp),
                        meta: self.meta(feature, FeatureSource::Lsp, None, document_version),
                    };
                }
                Err(error) => degraded = Some(format!("LSP 引用查找降级: {error}")),
            }
        }
        if try_psi(&decision)
            && let Some(psi) = &self.psi
        {
            match psi.references_at(
                path,
                &self.language_id,
                text,
                offset,
                include_declaration,
                cancel,
            ) {
                Ok(references) => {
                    let value = psi_reference_locations(psi, path, text, &references);
                    let degraded = if references.is_empty() {
                        Some(merge_reasons(degraded, "PSI 未找到引用"))
                    } else {
                        degraded
                    };
                    return Routed {
                        value,
                        meta: self.meta(feature, FeatureSource::Psi, degraded, document_version),
                    };
                }
                Err(error) => {
                    degraded = Some(merge_reasons(
                        degraded,
                        format!("PSI 引用查找失败: {error}"),
                    ));
                }
            }
        }
        let source = if try_psi(&decision) && self.psi.is_some() {
            FeatureSource::Psi
        } else {
            decision.primary.unwrap_or(FeatureSource::Builtin)
        };
        Routed {
            value: Vec::new(),
            meta: self.meta(feature, source, degraded, document_version),
        }
    }

    /// 文档高亮：LSP 优先，失败/超时/空结果回退 PSI 同文件引用。
    #[allow(clippy::too_many_arguments)]
    pub async fn document_highlights<Timer: Future<Output = ()>>(
        &self,
        path: &Path,
        text: &str,
        offset: usize,
        document_version: u64,
        timeout: Timer,
        cancel: &CancelToken,
    ) -> Routed<Vec<DocumentHighlight>> {
        let feature = LanguageFeature::DocumentHighlights;
        let decision = self.decision(feature);
        let mut degraded = decision.degraded_reason.clone();
        if decision.primary == Some(FeatureSource::Lsp)
            && let Some(service) = &self.lsp
        {
            let position = crate::language::byte_offset_to_line_column(text, offset);
            match run_lsp_request(service.document_highlights(path, position), timeout).await {
                Ok(highlights) => {
                    return Routed {
                        value: highlights,
                        meta: self.meta(feature, FeatureSource::Lsp, None, document_version),
                    };
                }
                Err(error) => degraded = Some(format!("LSP 文档高亮降级: {error}")),
            }
        }
        if try_psi(&decision)
            && let Some(psi) = &self.psi
        {
            match psi.references_at(path, &self.language_id, text, offset, true, cancel) {
                Ok(references) => {
                    let value: Vec<DocumentHighlight> = references
                        .into_iter()
                        .filter(|reference| reference.path == path)
                        .map(|reference| DocumentHighlight {
                            range: byte_range_to_text_range(text, reference.range),
                            kind: DocumentHighlightKind::Read,
                        })
                        .collect();
                    let degraded = if value.is_empty() {
                        Some(merge_reasons(degraded, "PSI 未找到可高亮的引用"))
                    } else {
                        degraded
                    };
                    return Routed {
                        value,
                        meta: self.meta(feature, FeatureSource::Psi, degraded, document_version),
                    };
                }
                Err(error) => {
                    degraded = Some(merge_reasons(
                        degraded,
                        format!("PSI 文档高亮失败: {error}"),
                    ));
                }
            }
        }
        let source = if try_psi(&decision) && self.psi.is_some() {
            FeatureSource::Psi
        } else {
            decision.primary.unwrap_or(FeatureSource::Builtin)
        };
        Routed {
            value: Vec::new(),
            meta: self.meta(feature, source, degraded, document_version),
        }
    }

    /// 重命名预备：LSP 优先（未启用 prepare 能力时按光标处标识符范围兜底），失败/超时回退 PSI。
    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_rename<Timer: Future<Output = ()>>(
        &self,
        path: &Path,
        text: &str,
        offset: usize,
        document_version: u64,
        timeout: Timer,
        cancel: &CancelToken,
    ) -> Routed<Option<TextRange>> {
        let feature = LanguageFeature::Rename;
        let decision = self.decision(feature);
        let mut degraded = decision.degraded_reason.clone();
        if decision.primary == Some(FeatureSource::Lsp)
            && let Some(service) = &self.lsp
        {
            let position = crate::language::byte_offset_to_line_column(text, offset);
            if self.capabilities.rename_prepare {
                match run_lsp_request(service.prepare_rename(path, position), timeout).await {
                    Ok(Some(range)) => {
                        return Routed {
                            value: Some(range),
                            meta: self.meta(feature, FeatureSource::Lsp, None, document_version),
                        };
                    }
                    Ok(None) => {
                        // LSP 权威回答“此处不可重命名”，不回退避免误报可重命名符号。
                        return Routed {
                            value: None,
                            meta: self.meta(feature, FeatureSource::Lsp, None, document_version),
                        };
                    }
                    Err(error) => degraded = Some(format!("LSP 重命名准备降级: {error}")),
                }
            } else {
                let range = identifier_byte_range(text, offset)
                    .map(|range| byte_range_to_text_range(text, range));
                return Routed {
                    value: range,
                    meta: self.meta(feature, FeatureSource::Lsp, None, document_version),
                };
            }
        }
        if try_psi(&decision)
            && let Some(psi) = &self.psi
        {
            match psi.prepare_rename_at(path, &self.language_id, text, offset, cancel) {
                Ok(Some(range)) => {
                    return Routed {
                        value: Some(byte_range_to_text_range(text, range)),
                        meta: self.meta(feature, FeatureSource::Psi, degraded, document_version),
                    };
                }
                Ok(None) => degraded = Some(merge_reasons(degraded, "当前位置没有可重命名的符号")),
                Err(error) => {
                    degraded = Some(merge_reasons(
                        degraded,
                        format!("PSI 重命名准备失败: {error}"),
                    ));
                }
            }
        }
        let source = if try_psi(&decision) && self.psi.is_some() {
            FeatureSource::Psi
        } else {
            decision.primary.unwrap_or(FeatureSource::Builtin)
        };
        Routed {
            value: None,
            meta: self.meta(feature, source, degraded, document_version),
        }
    }

    /// 重命名执行：LSP 优先；普通失败/超时回退 PSI，无法完整应用的编辑直接拒绝。
    #[allow(clippy::too_many_arguments)]
    pub async fn rename<Timer: Future<Output = ()>>(
        &self,
        path: &Path,
        text: &str,
        offset: usize,
        new_name: &str,
        document_version: u64,
        timeout: Timer,
        cancel: &CancelToken,
    ) -> Routed<Option<WorkspaceEdit>> {
        let feature = LanguageFeature::Rename;
        let decision = self.decision(feature);
        let mut degraded = decision.degraded_reason.clone();
        if decision.primary == Some(FeatureSource::Lsp)
            && let Some(service) = &self.lsp
        {
            let position = crate::language::byte_offset_to_line_column(text, offset);
            match run_lsp_request(service.rename(path, position, new_name), timeout).await {
                Ok(edit) => {
                    return Routed {
                        value: Some(edit),
                        meta: self.meta(feature, FeatureSource::Lsp, None, document_version),
                    };
                }
                Err(LspAttemptError::Failed(error @ LanguageError::WorkspaceEditRejected(_))) => {
                    return Routed {
                        value: None,
                        meta: self.meta(
                            feature,
                            FeatureSource::Lsp,
                            Some(error.to_string()),
                            document_version,
                        ),
                    };
                }
                Err(error) => degraded = Some(format!("LSP 重命名降级: {error}")),
            }
        }
        if try_psi(&decision)
            && let Some(psi) = &self.psi
        {
            match psi.rename_at(path, &self.language_id, text, offset, new_name, cancel) {
                Ok(Some(plan)) => {
                    return Routed {
                        value: Some(psi_rename_plan_to_workspace_edit(plan)),
                        meta: self.meta(feature, FeatureSource::Psi, degraded, document_version),
                    };
                }
                Ok(None) => degraded = Some(merge_reasons(degraded, "PSI 未找到可重命名的符号")),
                Err(error) => {
                    degraded = Some(merge_reasons(degraded, format!("PSI 重命名失败: {error}")));
                }
            }
        }
        let source = if try_psi(&decision) && self.psi.is_some() {
            FeatureSource::Psi
        } else {
            decision.primary.unwrap_or(FeatureSource::Builtin)
        };
        Routed {
            value: None,
            meta: self.meta(feature, source, degraded, document_version),
        }
    }
}

fn try_psi(decision: &RouteDecision) -> bool {
    decision.primary == Some(FeatureSource::Psi) || decision.fallback == Some(FeatureSource::Psi)
}

fn merge_reasons(previous: Option<String>, next: impl Into<String>) -> String {
    match previous {
        Some(previous) if !previous.is_empty() => format!("{previous}; {}", next.into()),
        _ => next.into(),
    }
}

fn locations_to_routed(locations: Vec<Location>, source: FeatureSource) -> Vec<RoutedLocation> {
    locations
        .into_iter()
        .map(|location| RoutedLocation {
            path: location.path,
            range: location.range,
            selection_range: location.range,
            source,
        })
        .collect()
}

fn byte_range_to_text_range(text: &str, range: crate::language::PsiByteRange) -> TextRange {
    TextRange::new(
        crate::language::byte_offset_to_line_column(text, range.start),
        crate::language::byte_offset_to_line_column(text, range.end),
    )
}

fn identifier_byte_range(text: &str, offset: usize) -> Option<crate::language::PsiByteRange> {
    let is_identifier = |ch: char| ch.is_alphanumeric() || ch == '_';
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let mut anchor = offset;
    if !text[anchor..].chars().next().is_some_and(is_identifier) {
        if anchor == 0 {
            return None;
        }
        let previous = text[..anchor].chars().next_back()?;
        if !is_identifier(previous) {
            return None;
        }
        anchor -= previous.len_utf8();
    }
    let mut start = anchor;
    while start > 0 {
        let previous = text[..start].chars().next_back()?;
        if is_identifier(previous) {
            start -= previous.len_utf8();
        } else {
            break;
        }
    }
    let mut end = anchor;
    while end < text.len() {
        let next = text[end..].chars().next()?;
        if is_identifier(next) {
            end += next.len_utf8();
        } else {
            break;
        }
    }
    (start < end).then_some(crate::language::PsiByteRange::new(start, end))
}

fn psi_targets_to_locations(
    psi: &PsiService,
    current_path: &Path,
    current_text: &str,
    targets: &[PsiTarget],
) -> Vec<RoutedLocation> {
    let mut locations = Vec::new();
    for target in targets {
        let target_text = if target.path == current_path {
            current_text.to_string()
        } else {
            let Some(text) = psi.source_text(&target.path) else {
                continue;
            };
            text
        };
        locations.push(RoutedLocation {
            path: target.path.clone(),
            range: byte_range_to_text_range(&target_text, target.range),
            selection_range: byte_range_to_text_range(&target_text, target.selection_range),
            source: FeatureSource::Psi,
        });
    }
    locations
}

#[allow(dead_code)]
fn psi_reference_locations(
    psi: &PsiService,
    current_path: &Path,
    current_text: &str,
    references: &[crate::language::PsiReferenceMatch],
) -> Vec<RoutedLocation> {
    let mut locations = Vec::new();
    let mut texts: std::collections::BTreeMap<PathBuf, String> = std::collections::BTreeMap::new();
    for reference in references {
        let text = if reference.path == current_path {
            current_text.to_string()
        } else if let Some(cached) = texts.get(&reference.path) {
            cached.clone()
        } else {
            let Some(text) = psi.source_text(&reference.path) else {
                continue;
            };
            texts.insert(reference.path.clone(), text.clone());
            text
        };
        let range = byte_range_to_text_range(&text, reference.range);
        locations.push(RoutedLocation {
            path: reference.path.clone(),
            range,
            selection_range: range,
            source: FeatureSource::Psi,
        });
    }
    locations
}

fn psi_rename_plan_to_workspace_edit(mut plan: crate::language::PsiRenamePlan) -> WorkspaceEdit {
    let mut grouped = std::collections::BTreeMap::new();
    for edit in plan.edits {
        let file = grouped.entry(edit.path).or_insert_with_key(|path| {
            let mut file = FileEdit::new(path.clone(), Vec::new());
            file.expected_text = plan.expected_text.remove(path);
            file
        });
        let text = file.expected_text.as_deref().expect("validated PSI text");
        file.edits.push(TextEdit {
            range: byte_range_to_text_range(text, edit.range),
            new_text: edit.new_text,
        });
    }
    WorkspaceEdit {
        changes: grouped.into_values().collect(),
    }
}

/// 把 PSI 语法诊断转换为平台中性诊断（来源 `keyide.psi`，保持即时可见）。
pub fn psi_file_diagnostics(file: &PsiFile, text: &str) -> Vec<PlatformDiagnostic> {
    file.diagnostics
        .iter()
        .map(|diagnostic| psi_diagnostic_to_platform(diagnostic, text))
        .collect()
}

/// 把文件视图的宿主 + 注入片段 PSI 诊断统一转换为宿主坐标诊断（来源 `keyide.psi`）。
pub fn psi_view_diagnostics(view: &PsiFileView, host_text: &str) -> Vec<PlatformDiagnostic> {
    let mut diagnostics = psi_file_diagnostics(&view.host, host_text);
    for diagnostic in view.injected_diagnostics_in_host() {
        diagnostics.push(psi_diagnostic_to_platform(&diagnostic, host_text));
    }
    diagnostics
}

fn psi_diagnostic_to_platform(
    diagnostic: &crate::language::PsiDiagnostic,
    text: &str,
) -> PlatformDiagnostic {
    PlatformDiagnostic {
        range: byte_range_to_text_range(text, diagnostic.range),
        severity: match diagnostic.severity {
            PsiSeverity::Error => DiagnosticSeverity::Error,
            PsiSeverity::Warning => DiagnosticSeverity::Warning,
            PsiSeverity::Information => DiagnosticSeverity::Information,
            PsiSeverity::Hint => DiagnosticSeverity::Hint,
        },
        message: diagnostic.message.clone(),
        source: Some(PSI_DIAGNOSTIC_SOURCE.to_string()),
        code: diagnostic.code.clone(),
    }
}

/// 合并 LSP 与 PSI 语法诊断：LSP 优先，按范围/消息去重，保留双方来源字段。
pub fn merge_diagnostics(
    lsp: &[PlatformDiagnostic],
    psi: &[PlatformDiagnostic],
) -> Vec<PlatformDiagnostic> {
    let mut merged: Vec<PlatformDiagnostic> = Vec::new();
    for diagnostic in lsp {
        if !merged
            .iter()
            .any(|existing| same_diagnostic(existing, diagnostic))
        {
            merged.push(diagnostic.clone());
        }
    }
    for diagnostic in psi {
        if lsp
            .iter()
            .any(|lsp_diagnostic| diagnostics_collide(lsp_diagnostic, diagnostic))
        {
            continue;
        }
        if !merged
            .iter()
            .any(|existing| same_diagnostic(existing, diagnostic))
        {
            merged.push(diagnostic.clone());
        }
    }
    merged.sort_by_key(|diagnostic| {
        (
            diagnostic.range.start.line,
            diagnostic.range.start.character,
            diagnostic.range.end.line,
            diagnostic.range.end.character,
        )
    });
    merged
}

fn normalized_message(message: &str) -> String {
    message
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn same_diagnostic(left: &PlatformDiagnostic, right: &PlatformDiagnostic) -> bool {
    left.range == right.range
        && normalized_message(&left.message) == normalized_message(&right.message)
}

fn diagnostics_collide(lsp: &PlatformDiagnostic, psi: &PlatformDiagnostic) -> bool {
    if lsp.range == psi.range {
        return true;
    }
    let lsp_message = normalized_message(&lsp.message);
    let psi_message = normalized_message(&psi.message);
    if lsp_message.is_empty() || psi_message.is_empty() {
        return false;
    }
    lsp_message == psi_message
        || (lsp_message.len() >= 8
            && psi_message.len() >= 8
            && (lsp_message.contains(&psi_message) || psi_message.contains(&lsp_message)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::{LanguageCapabilities, LineColumn, PsiNodeId};
    use std::sync::Mutex;

    #[derive(Default)]
    struct StubService {
        capabilities: LanguageCapabilities,
        definition: Option<Location>,
        references: Vec<Location>,
        highlights: Vec<DocumentHighlight>,
        rename: Option<WorkspaceEdit>,
        rename_error: Option<LanguageError>,
        calls: Arc<Mutex<Vec<&'static str>>>,
    }

    impl LanguageService for StubService {
        fn capabilities(&self) -> LanguageCapabilities {
            self.capabilities
        }

        fn definition(
            &self,
            _path: &Path,
            _position: LineColumn,
        ) -> crate::language::LanguageFuture<Vec<Location>> {
            self.calls.lock().unwrap().push("definition");
            let location = self.definition.clone();
            Box::pin(async move { Ok(location.into_iter().collect()) })
        }

        fn references(
            &self,
            _path: &Path,
            _position: LineColumn,
            _include_declaration: bool,
        ) -> crate::language::LanguageFuture<Vec<Location>> {
            let references = self.references.clone();
            Box::pin(async move { Ok(references) })
        }

        fn document_highlights(
            &self,
            _path: &Path,
            _position: LineColumn,
        ) -> crate::language::LanguageFuture<Vec<DocumentHighlight>> {
            let highlights = self.highlights.clone();
            Box::pin(async move { Ok(highlights) })
        }

        fn prepare_rename(
            &self,
            _path: &Path,
            _position: LineColumn,
        ) -> crate::language::LanguageFuture<Option<TextRange>> {
            Box::pin(async move {
                Ok(Some(TextRange::new(
                    LineColumn::new(0, 0),
                    LineColumn::new(0, 1),
                )))
            })
        }

        fn rename(
            &self,
            _path: &Path,
            _position: LineColumn,
            _new_name: &str,
        ) -> crate::language::LanguageFuture<WorkspaceEdit> {
            let result = match &self.rename_error {
                Some(error) => Err(error.clone()),
                None => Ok(self.rename.clone().unwrap_or_default()),
            };
            Box::pin(async move { result })
        }
    }

    fn fake_psi_service() -> PsiService {
        use crate::application::Application;
        use crate::language::PsiLanguageProvider;
        use crate::language::psi::register_provider;
        use crate::plugin::PluginId;

        struct MiniProvider;
        impl crate::language::PsiSymbolProvider for MiniProvider {}
        impl crate::language::PsiResolveProvider for MiniProvider {}
        impl crate::language::PsiReferenceProvider for MiniProvider {}
        impl crate::language::PsiRenameProvider for MiniProvider {}
        impl crate::language::PsiStubProvider for MiniProvider {}
        impl crate::language::PsiInjectionProvider for MiniProvider {}
        impl PsiLanguageProvider for MiniProvider {
            fn id(&self) -> &str {
                "router.mini"
            }
            fn languages(&self) -> Vec<String> {
                vec!["mini".to_string()]
            }
            fn parse(
                &self,
                input: &crate::language::PsiParseInput<'_>,
                cancel: &CancelToken,
            ) -> Result<crate::language::PsiParseOutcome, crate::language::PsiError> {
                if cancel.is_cancelled() {
                    return Err(crate::language::PsiError::Cancelled);
                }
                let text = input.text;
                let first = text.find("target").unwrap_or(0);
                let selection = crate::language::PsiByteRange::new(first, first + 6);
                let root = crate::language::PsiNode {
                    id: crate::language::PsiNodeId::ROOT,
                    kind: "file".into(),
                    parent: None,
                    children: Vec::new(),
                    range: crate::language::PsiByteRange::new(0, text.len()),
                    named: true,
                };
                let child_id = crate::language::PsiNodeId(1);
                let child = crate::language::PsiNode {
                    id: child_id,
                    kind: "identifier".into(),
                    parent: Some(crate::language::PsiNodeId::ROOT),
                    children: Vec::new(),
                    range: selection,
                    named: true,
                };
                let mut root = root;
                root.children.push(child_id);
                let mut file = PsiFile::new(
                    input.path,
                    input.language_id,
                    input.document_version,
                    self.revision(),
                    text.len(),
                    root.clone(),
                    vec![root, child],
                );
                file.symbols.push(crate::language::PsiSymbol {
                    name: "target".into(),
                    kind: crate::language::OutlineKind::Function,
                    range: crate::language::PsiByteRange::new(0, text.len()),
                    selection_range: selection,
                    detail: None,
                    parent: None,
                    node: Some(PsiNodeId(1)),
                });
                file.local_references
                    .push(crate::language::PsiLocalReference {
                        name: "target".into(),
                        range: selection,
                        scope: None,
                        node: Some(PsiNodeId(1)),
                    });
                Ok(crate::language::PsiParseOutcome::new(file))
            }
        }
        let application = Application::new(
            std::env::temp_dir().join(format!("keyide-router-{}", std::process::id())),
        );
        let project = application.open_project("router");
        assert!(register_provider(
            &application.psi_registry(),
            PluginId("router"),
            Arc::new(MiniProvider) as Arc<dyn PsiLanguageProvider>
        ));
        project.psi()
    }

    #[test]
    fn capability_matrix_is_deterministic_and_explicit() {
        assert_eq!(
            policy_for(LanguageFeature::Completion),
            RoutePolicy::LspOnly
        );
        assert_eq!(policy_for(LanguageFeature::Hover), RoutePolicy::LspOnly);
        assert_eq!(
            policy_for(LanguageFeature::SignatureHelp),
            RoutePolicy::LspOnly
        );
        assert_eq!(
            policy_for(LanguageFeature::Formatting),
            RoutePolicy::LspOnly
        );
        assert_eq!(
            policy_for(LanguageFeature::CodeActions),
            RoutePolicy::LspOnly
        );
        assert_eq!(
            policy_for(LanguageFeature::TypeDiagnostics),
            RoutePolicy::LspOnly
        );
        assert_eq!(
            policy_for(LanguageFeature::DocumentSymbols),
            RoutePolicy::PsiOnly
        );
        assert_eq!(policy_for(LanguageFeature::Folding), RoutePolicy::PsiOnly);
        assert_eq!(
            policy_for(LanguageFeature::Highlighting),
            RoutePolicy::PsiOnly
        );
        assert_eq!(
            policy_for(LanguageFeature::SyntaxDiagnostics),
            RoutePolicy::PsiOnly
        );
        for feature in [
            LanguageFeature::Definition,
            LanguageFeature::References,
            LanguageFeature::Rename,
            LanguageFeature::DocumentHighlights,
        ] {
            assert_eq!(
                policy_for(feature),
                RoutePolicy::LspPreferredWithPsiFallback
            );
        }
        assert_eq!(
            policy_for(LanguageFeature::WorkspaceSymbols),
            RoutePolicy::PsiPreferredWithLspMerge
        );

        let psi = fake_psi_service();
        let lsp: Arc<dyn LanguageService> = Arc::new(StubService {
            capabilities: LanguageCapabilities {
                definition: true,
                completion: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let router = LanguageFeatureRouter::new(Some(lsp), Some(psi.clone()), "mini");
        let definition = router.decision(LanguageFeature::Definition);
        assert_eq!(definition.primary, Some(FeatureSource::Lsp));
        assert_eq!(definition.fallback, Some(FeatureSource::Psi));
        let completion = router.decision(LanguageFeature::Completion);
        assert_eq!(completion.primary, Some(FeatureSource::Lsp));
        assert_eq!(completion.fallback, None);
        let formatting = router.decision(LanguageFeature::Formatting);
        assert_eq!(formatting.primary, None);
        assert!(formatting.degraded_reason.is_some());
        let rename = router.decision(LanguageFeature::Rename);
        assert_eq!(rename.primary, Some(FeatureSource::Psi));
        assert_eq!(rename.fallback, None);
        assert!(
            rename
                .degraded_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("未声明"))
        );
        let symbols = router.decision(LanguageFeature::WorkspaceSymbols);
        assert_eq!(symbols.primary, Some(FeatureSource::Psi));
        assert_eq!(symbols.fallback, None);

        let psi_only = LanguageFeatureRouter::new(None, Some(psi), "mini");
        assert_eq!(
            psi_only.decision(LanguageFeature::Definition).primary,
            Some(FeatureSource::Psi)
        );
        assert_eq!(psi_only.decision(LanguageFeature::Completion).primary, None);
        assert_eq!(
            psi_only
                .decision(LanguageFeature::SyntaxDiagnostics)
                .primary,
            Some(FeatureSource::Psi)
        );
        let builtin_only = LanguageFeatureRouter::new(None, None, "rust");
        assert_eq!(
            builtin_only
                .decision(LanguageFeature::SyntaxDiagnostics)
                .primary,
            Some(FeatureSource::Builtin)
        );
    }

    #[gpui_kit::test]
    fn definition_uses_lsp_first_and_falls_back_on_error_timeout_and_empty(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let _ = cx;
        let psi = fake_psi_service();
        let text = "fn target() {}\n";
        let path = Path::new("src/main.mini");
        let lsp_target = PathBuf::from("src/lsp.mini");
        let service: Arc<dyn LanguageService> = Arc::new(StubService {
            capabilities: LanguageCapabilities {
                definition: true,
                ..Default::default()
            },
            definition: Some(Location {
                path: lsp_target.clone(),
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 3)),
            }),
            ..Default::default()
        });
        let router = LanguageFeatureRouter::new(Some(service), Some(psi.clone()), "mini");
        let cancel = CancelToken::new();
        let routed = futures::executor::block_on(router.definition(
            path,
            text,
            3,
            7,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(routed.source(), FeatureSource::Lsp);
        assert_eq!(routed.value.len(), 1);
        assert_eq!(routed.value[0].path, lsp_target);
        assert_eq!(routed.meta.stamp.document_version, Some(7));
        assert!(routed.meta.stamp.index_generation.is_some());

        // 空结果回退 PSI。
        let empty_service: Arc<dyn LanguageService> = Arc::new(StubService {
            capabilities: LanguageCapabilities {
                definition: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let fallback_router =
            LanguageFeatureRouter::new(Some(empty_service), Some(psi.clone()), "mini");
        let routed = futures::executor::block_on(fallback_router.definition(
            path,
            text,
            3,
            7,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(routed.source(), FeatureSource::Psi);
        assert_eq!(routed.value.len(), 1);
        assert_eq!(routed.value[0].path, path);
        assert_eq!(routed.value[0].selection_range.start, LineColumn::new(0, 3));
        assert!(
            routed
                .meta
                .degraded_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("空结果"))
        );

        // 超时回退 PSI。
        struct PendingDefinition;
        impl LanguageService for PendingDefinition {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    definition: true,
                    ..Default::default()
                }
            }
            fn definition(
                &self,
                _path: &Path,
                _position: LineColumn,
            ) -> crate::language::LanguageFuture<Vec<Location>> {
                Box::pin(async {
                    futures::future::pending::<()>().await;
                    unreachable!()
                })
            }
        }
        let pending_router = LanguageFeatureRouter::new(
            Some(Arc::new(PendingDefinition) as Arc<dyn LanguageService>),
            Some(psi),
            "mini",
        );
        let routed = futures::executor::block_on(pending_router.definition(
            path,
            text,
            3,
            7,
            std::future::ready(()),
            &cancel,
        ));
        assert_eq!(routed.source(), FeatureSource::Psi);
        assert!(
            routed
                .meta
                .degraded_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("超时"))
        );
    }

    #[gpui_kit::test]
    fn rejected_workspace_edit_is_not_replaced_with_a_psi_rename(
        _cx: &mut gpui_kit::TestAppContext,
    ) {
        let service = Arc::new(StubService {
            capabilities: LanguageCapabilities {
                rename: true,
                ..Default::default()
            },
            rename_error: Some(LanguageError::WorkspaceEditRejected(
                "resource operation".into(),
            )),
            ..Default::default()
        });
        let router = LanguageFeatureRouter::new(Some(service), Some(fake_psi_service()), "mini");
        let path = Path::new("src/main.mini");
        let rename = futures::executor::block_on(router.rename(
            path,
            "fn target() {}\n",
            3,
            "renamed",
            1,
            std::future::pending::<()>(),
            &CancelToken::new(),
        ));
        assert_eq!(rename.source(), FeatureSource::Lsp);
        assert!(rename.value.is_none());
        assert!(
            rename
                .meta
                .degraded_reason
                .unwrap()
                .contains("resource operation")
        );
    }

    #[gpui_kit::test]
    fn references_rename_prepare_and_highlights_route_lsp_priority_and_psi_fallback(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let _ = cx;
        let psi = fake_psi_service();
        let text = "fn target() {}\n";
        let path = Path::new("src/main.mini");
        let cancel = CancelToken::new();
        let lsp_path = PathBuf::from("src/lsp.mini");
        let lsp_range = TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 2));
        let lsp_edit = WorkspaceEdit {
            changes: vec![FileEdit::new(
                lsp_path.clone(),
                vec![TextEdit {
                    range: lsp_range,
                    new_text: "lsp_name".into(),
                }],
            )],
        };
        let lsp_service: Arc<dyn LanguageService> = Arc::new(StubService {
            capabilities: LanguageCapabilities {
                references: true,
                rename: true,
                rename_prepare: true,
                document_highlights: true,
                ..Default::default()
            },
            references: vec![Location {
                path: lsp_path.clone(),
                range: lsp_range,
            }],
            highlights: vec![DocumentHighlight {
                range: lsp_range,
                kind: DocumentHighlightKind::Write,
            }],
            rename: Some(lsp_edit.clone()),
            ..Default::default()
        });
        let router = LanguageFeatureRouter::new(Some(lsp_service), Some(psi.clone()), "mini");

        let references = futures::executor::block_on(router.references(
            path,
            text,
            3,
            true,
            1,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(references.source(), FeatureSource::Lsp);
        assert_eq!(references.value.len(), 1);
        assert_eq!(references.value[0].path, lsp_path);

        let highlights = futures::executor::block_on(router.document_highlights(
            path,
            text,
            3,
            1,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(highlights.source(), FeatureSource::Lsp);
        assert_eq!(highlights.value.len(), 1);
        assert_eq!(highlights.value[0].kind, DocumentHighlightKind::Write);

        let rename = futures::executor::block_on(router.rename(
            path,
            text,
            3,
            "renamed",
            1,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(rename.source(), FeatureSource::Lsp);
        assert_eq!(rename.value, Some(lsp_edit));

        struct FailingRenameService;
        impl LanguageService for FailingRenameService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    references: true,
                    rename: true,
                    rename_prepare: true,
                    document_highlights: true,
                    ..Default::default()
                }
            }
            fn references(
                &self,
                _path: &Path,
                _position: LineColumn,
                _include_declaration: bool,
            ) -> crate::language::LanguageFuture<Vec<Location>> {
                Box::pin(async {
                    Err(LanguageError::Unavailable {
                        language: "mini".into(),
                        reason: "lsp down".into(),
                    })
                })
            }
            fn document_highlights(
                &self,
                _path: &Path,
                _position: LineColumn,
            ) -> crate::language::LanguageFuture<Vec<DocumentHighlight>> {
                Box::pin(async {
                    Err(LanguageError::Unavailable {
                        language: "mini".into(),
                        reason: "lsp down".into(),
                    })
                })
            }
            fn prepare_rename(
                &self,
                _path: &Path,
                _position: LineColumn,
            ) -> crate::language::LanguageFuture<Option<TextRange>> {
                Box::pin(async {
                    Err(LanguageError::Unavailable {
                        language: "mini".into(),
                        reason: "lsp down".into(),
                    })
                })
            }
            fn rename(
                &self,
                _path: &Path,
                _position: LineColumn,
                _new_name: &str,
            ) -> crate::language::LanguageFuture<WorkspaceEdit> {
                Box::pin(async {
                    Err(LanguageError::Unavailable {
                        language: "mini".into(),
                        reason: "lsp down".into(),
                    })
                })
            }
        }
        let fallback = LanguageFeatureRouter::new(
            Some(Arc::new(FailingRenameService) as Arc<dyn LanguageService>),
            Some(psi),
            "mini",
        );
        let references = futures::executor::block_on(fallback.references(
            path,
            text,
            3,
            true,
            2,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(references.source(), FeatureSource::Psi);
        assert_eq!(references.value.len(), 1);
        assert_eq!(references.value[0].path, path);
        assert_eq!(references.value[0].range.start, LineColumn::new(0, 3));
        assert!(
            references
                .meta
                .degraded_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("降级"))
        );

        let highlights = futures::executor::block_on(fallback.document_highlights(
            path,
            text,
            3,
            2,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(highlights.source(), FeatureSource::Psi);
        assert_eq!(highlights.value.len(), 1);
        assert_eq!(highlights.value[0].range.start, LineColumn::new(0, 3));

        let prepared = futures::executor::block_on(fallback.prepare_rename(
            path,
            text,
            3,
            2,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(prepared.source(), FeatureSource::Psi);
        assert_eq!(
            prepared.value,
            Some(TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 9)))
        );

        let renamed = futures::executor::block_on(fallback.rename(
            path,
            text,
            3,
            "renamed",
            2,
            std::future::pending::<()>(),
            &cancel,
        ));
        assert_eq!(renamed.source(), FeatureSource::Psi);
        let edit = renamed.value.expect("PSI 重命名编辑");
        assert_eq!(edit.changes[0].expected_text.as_deref(), Some(text));
        let edits = edit.edits_for(path);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].new_text, "renamed");
        assert_eq!(edits[0].range.start, LineColumn::new(0, 3));
        assert_eq!(edits[0].range.end, LineColumn::new(0, 9));
    }

    #[gpui_kit::test]
    fn diagnostics_merge_prefers_lsp_dedups_by_range_or_message_and_keeps_sources(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let _ = cx;
        let range_a = TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 4));
        let range_b = TextRange::new(LineColumn::new(1, 0), LineColumn::new(1, 4));
        let lsp = vec![
            PlatformDiagnostic {
                range: range_a,
                severity: DiagnosticSeverity::Error,
                message: "mismatched types".into(),
                source: Some("rust-analyzer".into()),
                code: Some("E0308".into()),
            },
            PlatformDiagnostic {
                range: range_b,
                severity: DiagnosticSeverity::Warning,
                message: "unused variable".into(),
                source: Some("rust-analyzer".into()),
                code: None,
            },
        ];
        let psi = vec![
            // 同范围：LSP 优先。
            PlatformDiagnostic {
                range: range_a,
                severity: DiagnosticSeverity::Error,
                message: "语法错误".into(),
                source: Some(PSI_DIAGNOSTIC_SOURCE.into()),
                code: Some("psi.syntax.error".into()),
            },
            // 不同范围但同消息：去重，LSP 优先。
            PlatformDiagnostic {
                range: TextRange::new(LineColumn::new(2, 0), LineColumn::new(2, 4)),
                severity: DiagnosticSeverity::Warning,
                message: "  UNUSED   variable ".into(),
                source: Some(PSI_DIAGNOSTIC_SOURCE.into()),
                code: None,
            },
            // 独立 PSI 语法诊断保留。
            PlatformDiagnostic {
                range: TextRange::new(LineColumn::new(3, 0), LineColumn::new(3, 2)),
                severity: DiagnosticSeverity::Error,
                message: "缺少语法节点 identifier".into(),
                source: Some(PSI_DIAGNOSTIC_SOURCE.into()),
                code: Some("psi.syntax.missing".into()),
            },
        ];
        let merged = merge_diagnostics(&lsp, &psi);
        assert_eq!(merged.len(), 3, "{merged:?}");
        assert_eq!(merged[0].range, range_a);
        assert_eq!(merged[0].message, "mismatched types");
        assert_eq!(merged[0].source.as_deref(), Some("rust-analyzer"));
        assert_eq!(merged[1].range, range_b);
        assert_eq!(merged[2].source.as_deref(), Some(PSI_DIAGNOSTIC_SOURCE));
        assert_eq!(merged[2].code.as_deref(), Some("psi.syntax.missing"));

        // 无 LSP 诊断时 PSI 独立可见；重复 LSP 自身也去重。
        assert_eq!(merge_diagnostics(&[], &psi).len(), 3);
        let duplicate_lsp = vec![lsp[0].clone(), lsp[0].clone()];
        assert_eq!(merge_diagnostics(&duplicate_lsp, &[]).len(), 1);
    }
}
