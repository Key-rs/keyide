//! KeyIDE 第三方插件公开契约（v1，Phase 0 冻结；Phase 1 包契约扩展）。
//!
//! 本 crate 只包含**可版本化的纯数据契约与校验**，不依赖 UI、宿主实现或扩展点内部类型。
//! 第三方插件作者与工具链只依赖本 crate；主机内部的扩展点、JSON-RPC 协议与运行期模型不是
//! 公开 SDK。清单格式见 `docs/plugins/manifest-v1.md`，包格式见
//! `docs/plugins/package-format.md`，机器可读 schema 见 [`MANIFEST_SCHEMA_JSON`]。

mod error;
mod manifest;
pub mod native_broker;
mod package;
mod permission;
mod validate;
mod version;

#[cfg(test)]
mod tests;

pub use error::{
    CompatibilityError, ContractViolation, HOST_CONTRACT, HOST_MANIFEST_VERSION, HostContract,
    ManifestError, SUPPORTED_PLUGIN_API_VERSIONS,
};
pub use manifest::{
    CommandPlace, CommandToggle, PluginActivation, PluginCommandContribution, PluginContributions,
    PluginDebugAdapterContribution, PluginDependency, PluginFileTypeContribution,
    PluginLanguageContribution, PluginLanguageServer, PluginManifest, PluginRuntime,
    PluginSettingContribution, SettingKind, SettingScope,
};
pub use package::{
    MAX_MANIFEST_BYTES, MAX_PACKAGE_BYTES, MAX_PACKAGE_ENTRIES, MAX_PACKAGE_FILE_BYTES,
    MAX_PACKAGE_PATH_BYTES, PACKAGE_EXTENSION, PackageEntry, PackageLimits, PackageViolation,
    normalize_package_path, required_assets, validate_package_entries,
};
pub use permission::{PermissionConstraints, PermissionName, PluginPermission};
pub use validate::{
    check_compatibility, parse_manifest, parse_manifest_for_host, validate_manifest,
};
pub use version::PluginVersion;

/// 当前公开清单格式版本。清单必须显式声明且与本版本完全一致。
pub const PLUGIN_MANIFEST_VERSION: u32 = HOST_MANIFEST_VERSION;

/// 当前宿主实现并承诺兼容的最高插件 API 主版本。
pub const PLUGIN_API_VERSION: u32 = 1;

/// 规范目录中插件清单的固定文件名。
pub const MANIFEST_FILE_NAME: &str = "keyide-plugin.json";

/// 与 [`PluginManifest`] 对应的 JSON Schema（Draft 2020-12）。
pub const MANIFEST_SCHEMA_JSON: &str = include_str!("../schema/keyide-plugin-v1.schema.json");
