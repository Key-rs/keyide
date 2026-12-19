//! 进程外 Extension Host（INF-P2.2a）：运行时插件清单/依赖版本、JSON-RPC 2.0 协议客户端、
//! 真实子进程承载与应用级服务（贡献落实到平台扩展点/注册表，崩溃只关闭单连接）。
//!
//! 公开 API 保持中性：不依赖宿主 UI 类型（例如 GPUI `Entity`/`Window`），异步请求返回 [`client::HostFuture`]。

pub mod client;
pub mod manifest;
pub mod process;
pub mod protocol;
pub mod sandbox;
pub mod service;

#[cfg(test)]
mod tests;

pub use client::{ExtensionHostClient, HostError, HostEvent, HostEventStream, HostFuture};
pub use manifest::{
    DisabledRuntimePlugin, EXTENSION_HOST_API_VERSION, EXTENSIONS_DIR, ManifestError,
    ManifestLoadFailure, ManifestLoadReport, RuntimeDependency, RuntimeDisabledReason,
    RuntimeHostEntry, RuntimePermission, RuntimePluginDescriptor, RuntimePluginFailure,
    RuntimePluginResolution, RuntimePluginUpdate, RuntimePluginUpdateKind, Version, VersionRange,
    load_manifest_dir, load_runtime_manifest, parse_runtime_manifest, resolve_runtime_plugins,
    validate_runtime_descriptor,
};
pub use process::ExtensionHostProcess;
pub use protocol::{
    HostClientInfo, HostCommandContribution, HostCommandPlace, HostCommandToggle,
    HostContributions, HostDebugAdapterContribution, HostLanguageContribution, HostLanguageServer,
    HostLogLevel, HostLogParams, HostSettingContribution, HostSettingKind, HostSettingScope,
    InitializeParams, InitializeResult, JsonRpcMessage, RpcError, RpcId,
};
pub use sandbox::{HostCapability, HostSandboxPolicy};
pub use service::{
    AppliedContributions, EXTENSIONS_STATE_FILE, EXTENSIONS_STATE_VERSION, ExtensionHostService,
    HostSnapshot, HostStatus, InstalledRuntimeVersion,
};
