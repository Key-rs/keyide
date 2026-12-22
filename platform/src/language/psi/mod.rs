//! 轻量 PSI（PSI-1..PSI-4）：参考 IntelliJ Community PSI 分层（AST/CST → PSI 语义树、side table、
//! FileViewProvider/注入、Stub/Tracker）但采用不可变 arena 快照与版本化缓存。
//!
//! 平台模块保持语言中立：不依赖 tree-sitter、lsp-types 或 GPUI；具体语言 provider 由产品
//! 语言包通过统一贡献流水线（`ContributionKind::Psi` / `PsiSink`）注册，owner 可撤回/覆盖。

pub mod contribution;
pub mod provider;
pub mod service;
pub mod stub;
pub mod types;
pub mod view;

#[cfg(test)]
mod tests;

pub use provider::{
    PsiContribution, PsiError, PsiInjectionProvider, PsiLanguageProvider, PsiParseInput,
    PsiParseOutcome, PsiProviderRegistry, PsiReferenceProvider, PsiRenameProvider,
    PsiResolveProvider, PsiSemanticRequest, PsiStubProvider, PsiSymbolProvider, register_provider,
};
pub use service::{PsiDocument, PsiService, make_node, parse_direct};
pub use stub::{
    PsiStampSnapshot, PsiStamps, PsiStub, PsiStubIndex, PsiStubRef, PsiStubTree,
    stable_content_hash,
};
pub use types::{
    PsiByteRange, PsiDiagnostic, PsiElementRef, PsiFile, PsiLocalDefinition, PsiLocalReference,
    PsiNode, PsiNodeId, PsiReferenceMatch, PsiRenamePlan, PsiResolveResult, PsiScope, PsiSeverity,
    PsiSymbol, PsiTarget, PsiTextEdit,
};
pub use view::{
    MAX_PSI_INJECTIONS, PsiFileView, PsiFileViewProvider, PsiInjectedFile, PsiInjectionRegion,
    injected_text_slice, injection_for_host_offset, view_path,
};

pub(crate) use contribution::install_contribution_sink;

use crate::application::Application;

impl Application {
    /// Application 级 PSI provider 注册表（静态受信语言包贡献；Project 的 PsiService 共享此表）。
    pub fn psi_registry(&self) -> PsiProviderRegistry {
        self.services()
            .get::<PsiProviderRegistry>()
            .map(|registry| (*registry).clone())
            .expect("PsiProviderRegistry 在 PlatformServices::install 中注册")
    }
}

pub(crate) fn install_application_services(application: &Application) {
    application.services().register(PsiProviderRegistry::new());
}

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let psi = PsiService::new(context.application.psi_registry());
    context.services.register(psi.clone());
    context.on_dispose(move || {
        psi.clear();
    });
}
