//! 进程外 Extension Host（INF-P2.2a）：运行时插件清单/依赖版本、JSON-RPC 2.0 协议客户端、
//! 真实子进程承载与应用级服务（贡献落实到平台扩展点/注册表，崩溃只关闭单连接）。
//!
//! 公开 API 保持中性：不依赖宿主 UI 类型（例如 GPUI `Entity`/`Window`），异步请求返回 [`client::HostFuture`]。

pub mod canonical;
pub mod client;
pub mod contribution;
pub mod extensions;
mod legacy;
pub mod manifest;
pub mod plugin;
pub(crate) mod plugin_audit;
pub mod process;
pub mod protocol;
pub mod sandbox;
pub mod service;
pub mod wasm_host;
pub mod wasm_worker;

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod tests;

pub use canonical::repository::{
    FetchedRepositoryPackage, RepositoryClient, RepositoryPackageSummary,
};
pub use canonical::{
    CanonicalPluginManager, CanonicalPluginStatus, CanonicalPluginSummary, DependencyDiagnostic,
    InstallPlan, OFFICIAL_MARKETPLACE_PUBLIC_KEY, OFFICIAL_MARKETPLACE_PUBLISHER,
    OFFICIAL_MARKETPLACE_REPOSITORY_URL, PluginLogEntry, RepositoryUpdate,
    default_repository_refresh_interval,
};
pub use client::{ExtensionHostClient, HostError, HostEvent, HostEventStream, HostFuture};
pub use legacy::{
    LEGACY_EXTENSION_HOST_DEPRECATION_DATE, LEGACY_EXTENSION_HOST_DYNAMIC_WARNING,
    LegacyExtensionMigration, LegacyMigrationStatus,
};
pub use manifest::{
    ActivationRule, ActivationTrigger, DisabledRuntimePlugin, EXTENSION_HOST_API_VERSION,
    EXTENSION_HOST_API_VERSION_V2, EXTENSION_HOST_SCHEMA_VERSION, EXTENSION_HOST_SCHEMA_VERSION_V2,
    EXTENSIONS_DIR, LATEST_EXTENSION_HOST_API_VERSION, ManifestError, ManifestLoadFailure,
    ManifestLoadReport, PermissionConstraints, RuntimeContributionCounts, RuntimeDependency,
    RuntimeDisabledReason, RuntimeHostEntry, RuntimePermission, RuntimePermissionGrant,
    RuntimePluginDescriptor, RuntimePluginFailure, RuntimePluginResolution, RuntimePluginUpdate,
    RuntimePluginUpdateKind, SUPPORTED_EXTENSION_HOST_API_VERSIONS,
    SUPPORTED_EXTENSION_HOST_SCHEMA_VERSIONS, Version, VersionRange, is_supported_host_api_version,
    is_supported_schema_version, load_manifest_dir, load_runtime_manifest, parse_runtime_manifest,
    resolve_runtime_plugins, resolve_runtime_plugins_supported, validate_runtime_descriptor,
    workspace_glob_matches,
};
pub use process::ExtensionHostProcess;
pub use protocol::{
    HostClientInfo, HostCommandContribution, HostCommandPlace, HostCommandToggle,
    HostContributions, HostDebugAdapterContribution, HostFileTypeContribution,
    HostLanguageContribution, HostLanguageServer, HostLogLevel, HostLogParams,
    HostSettingContribution, HostSettingKind, HostSettingScope, InitializeParams, InitializeResult,
    JsonRpcMessage, RpcError, RpcId,
};
pub use sandbox::{HostCapability, HostSandboxPolicy};
pub use service::{
    ActivationHook, AppliedContributions, EXTENSIONS_STATE_FILE, EXTENSIONS_STATE_VERSION,
    ExtensionHostService, HostSnapshot, HostStatus, InstalledRuntimeVersion,
};

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application
        .services()
        .register(ExtensionHostService::with_state_path(
            application.settings().root().join(EXTENSIONS_STATE_FILE),
        ));
    canonical::install_application_services(application);
}
