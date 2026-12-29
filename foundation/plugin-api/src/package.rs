//! `.keyplugin` 包内容契约：路径、大小、重复项、符号链接与运行入口资源。
//!
//! 该模块不直接读写 ZIP；调用方（CLI、后续安装器）从 ZIP 元数据构造 [`PackageEntry`]，
//! 然后调用 [`validate_package_entries`]。这样包校验规则只有一份，安装器不需要依赖 CLI。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::manifest::{PluginManifest, PluginRuntime};

/// 规范包扩展名。
pub const PACKAGE_EXTENSION: &str = "keyplugin";
/// 包根目录固定清单文件名。
pub const MANIFEST_FILE_NAME: &str = "keyide-plugin.json";
/// 单个包最多包含的条目数（含目录项）。
pub const MAX_PACKAGE_ENTRIES: usize = 2048;
/// 解压后的总字节上限。
pub const MAX_PACKAGE_BYTES: u64 = 64 * 1024 * 1024;
/// 单个文件解压后的字节上限。
pub const MAX_PACKAGE_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// 清单解压后的字节上限。
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
/// 单条包内路径最大 UTF-8 字节数。
pub const MAX_PACKAGE_PATH_BYTES: usize = 255;

/// 一条 ZIP 条目元数据；不携带文件内容，避免校验时解压不可信数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageEntry {
    /// 规范 ZIP 路径（使用 `/` 分隔）。目录项可省略末尾 `/`，由 `is_dir` 表示。
    pub path: String,
    pub uncompressed_size: u64,
    pub is_dir: bool,
    pub is_symlink: bool,
}

impl PackageEntry {
    pub fn file(path: impl Into<String>, uncompressed_size: u64) -> Self {
        Self {
            path: path.into(),
            uncompressed_size,
            is_dir: false,
            is_symlink: false,
        }
    }

    pub fn dir(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            uncompressed_size: 0,
            is_dir: true,
            is_symlink: false,
        }
    }
}

/// 包校验限额；安装器可在不改变契约的前提下提供更严格的自定义值。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackageLimits {
    pub max_entries: usize,
    pub max_total_bytes: u64,
    pub max_file_bytes: u64,
    pub max_manifest_bytes: u64,
    pub max_path_bytes: usize,
}

impl Default for PackageLimits {
    fn default() -> Self {
        Self {
            max_entries: MAX_PACKAGE_ENTRIES,
            max_total_bytes: MAX_PACKAGE_BYTES,
            max_file_bytes: MAX_PACKAGE_FILE_BYTES,
            max_manifest_bytes: MAX_MANIFEST_BYTES,
            max_path_bytes: MAX_PACKAGE_PATH_BYTES,
        }
    }
}

/// 一条包内容问题；`path` 是相关条目或 `"package"`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageViolation {
    pub path: String,
    pub message: String,
}

impl PackageViolation {
    fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for PackageViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

/// 校验包条目和清单所需资源。调用方必须先完成 [`crate::parse_manifest`]（或
/// [`crate::validate_manifest`]）校验；本函数只负责包层规则。
pub fn validate_package_entries(
    manifest: &PluginManifest,
    entries: &[PackageEntry],
    limits: &PackageLimits,
) -> Vec<PackageViolation> {
    let mut out = Vec::new();
    if entries.len() > limits.max_entries {
        out.push(PackageViolation::new(
            "package",
            format!("条目数 {} 超过上限 {}", entries.len(), limits.max_entries),
        ));
    }

    let mut total_size = 0u64;
    let mut files: BTreeMap<String, u64> = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    let mut normalized_paths: Vec<String> = Vec::new();

    for entry in entries {
        let raw_path = entry.path.as_str();
        if entry.is_symlink {
            out.push(PackageViolation::new(raw_path, "包内不允许符号链接"));
            continue;
        }
        if raw_path.is_empty() {
            out.push(PackageViolation::new("package", "条目路径不能为空"));
            continue;
        }
        let normalized = normalize_zip_path(raw_path, entry.is_dir, limits, &mut out);
        let Some(normalized) = normalized else {
            continue;
        };
        if normalized_paths.contains(&normalized) {
            out.push(PackageViolation::new(
                raw_path,
                "路径重复（不区分 ASCII 大小写）",
            ));
            continue;
        }
        normalized_paths.push(normalized.clone());
        total_size = total_size.saturating_add(entry.uncompressed_size);

        if entry.is_dir {
            dirs.insert(normalized);
            continue;
        }
        if entry.uncompressed_size > limits.max_file_bytes {
            out.push(PackageViolation::new(
                raw_path,
                format!(
                    "文件大小 {} 超过上限 {} 字节",
                    entry.uncompressed_size, limits.max_file_bytes
                ),
            ));
        }
        files.insert(normalized, entry.uncompressed_size);
    }

    if total_size > limits.max_total_bytes {
        out.push(PackageViolation::new(
            "package",
            format!(
                "解压总大小 {total_size} 超过上限 {} 字节",
                limits.max_total_bytes
            ),
        ));
    }

    // 文件和目录不能同名，也不能把文件当目录使用（ZIP 解压冲突）。
    for dir in &dirs {
        if files.contains_key(dir) {
            out.push(PackageViolation::new(dir, "同一路径同时作为文件和目录出现"));
        }
    }
    for file in files.keys() {
        let mut offset = 0;
        while let Some(index) = file[offset..].find('/') {
            let ancestor = &file[..offset + index];
            if files.contains_key(ancestor) {
                out.push(PackageViolation::new(
                    file,
                    format!("父路径 `{ancestor}` 同时是文件"),
                ));
                break;
            }
            offset += index + 1;
        }
    }

    let manifest_key = ascii_lower(MANIFEST_FILE_NAME);
    match files.get(&manifest_key) {
        None => out.push(PackageViolation::new(
            MANIFEST_FILE_NAME,
            "包根目录缺少 keyide-plugin.json",
        )),
        Some(size) if *size > limits.max_manifest_bytes => out.push(PackageViolation::new(
            MANIFEST_FILE_NAME,
            format!(
                "清单大小 {size} 超过上限 {} 字节",
                limits.max_manifest_bytes
            ),
        )),
        Some(_) => {}
    }

    for asset in required_assets(manifest) {
        let key = ascii_lower(&asset);
        if !files.contains_key(&key) {
            out.push(PackageViolation::new(asset, "清单声明的入口文件不在包内"));
        }
    }
    out
}

/// 清单在包内必须存在的资源路径（规范化为 `/` 分隔、去掉前导 `./`）。
pub fn required_assets(manifest: &PluginManifest) -> Vec<String> {
    let mut assets = Vec::new();
    let mut push = |raw: &str| {
        if let Some(path) = normalized_asset_path(raw)
            && !assets.contains(&path)
        {
            assets.push(path);
        }
    };
    match &manifest.runtime {
        PluginRuntime::Declarative => {}
        PluginRuntime::Wasm { component } => push(component),
        PluginRuntime::TrustedProcess { program, .. }
        | PluginRuntime::SandboxedProcess { program, .. } => {
            if is_relative_executable(program) {
                push(program);
            }
        }
    }
    for language in &manifest.contributes.languages {
        if let Some(server) = &language.server
            && is_relative_executable(&server.command)
        {
            push(&server.command);
        }
    }
    for adapter in &manifest.contributes.debug_adapters {
        if is_relative_executable(&adapter.command) {
            push(&adapter.command);
        }
    }
    assets
}

/// 校验并规范化单条包内路径；返回规范路径（用于重复/资源检查）。
pub fn normalize_package_path(path: &str) -> Result<String, String> {
    let mut issues = Vec::new();
    let normalized = normalize_zip_path(path, false, &PackageLimits::default(), &mut issues);
    if let Some(issue) = issues.into_iter().next() {
        return Err(issue.message);
    }
    normalized.ok_or_else(|| "包路径为空".to_string())
}

fn normalize_zip_path(
    raw_path: &str,
    is_dir: bool,
    limits: &PackageLimits,
    out: &mut Vec<PackageViolation>,
) -> Option<String> {
    let raw = if is_dir {
        raw_path.strip_suffix('/').unwrap_or(raw_path)
    } else if raw_path.ends_with('/') {
        out.push(PackageViolation::new(raw_path, "文件条目不能以 `/` 结尾"));
        return None;
    } else {
        raw_path
    };
    if raw == "." || raw.eq_ignore_ascii_case("..") {
        out.push(PackageViolation::new(raw_path, "非法路径"));
        return None;
    }
    if raw.len() > limits.max_path_bytes {
        out.push(PackageViolation::new(
            raw_path,
            format!("路径长度超过上限 {} 字节", limits.max_path_bytes),
        ));
        return None;
    }
    if raw.starts_with('/') || raw.contains('\\') || raw.contains(':') || raw.contains('\0') {
        out.push(PackageViolation::new(
            raw_path,
            "必须使用 `/` 分隔的包内相对路径，不能包含盘符或 `\\\\`",
        ));
        return None;
    }
    for segment in raw.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            out.push(PackageViolation::new(
                raw_path,
                "路径不能包含空段、`.` 或 `..`",
            ));
            return None;
        }
        if segment.ends_with('.') || segment.ends_with(' ') {
            out.push(PackageViolation::new(
                raw_path,
                "路径段不能以空格或 `.` 结尾（Windows 兼容）",
            ));
            return None;
        }
    }
    Some(ascii_lower(raw))
}

fn ascii_lower(text: &str) -> String {
    text.to_ascii_lowercase()
}

fn normalized_asset_path(raw: &str) -> Option<String> {
    let raw = raw.replace('\\', "/");
    let raw = raw.strip_prefix("./").unwrap_or(&raw);
    if raw.is_empty() || raw.starts_with('/') || raw.contains(':') || raw.contains('\0') {
        return None;
    }
    let mut segments = Vec::new();
    for segment in raw.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return None;
        }
        segments.push(segment);
    }
    Some(ascii_lower(&segments.join("/")))
}

fn is_relative_executable(command: &str) -> bool {
    command.starts_with("./") || command.starts_with(".\\")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_manifest;

    const DECLARATIVE: &str = include_str!("../../../docs/plugins/examples/declarative-todo.json");
    const WASM: &str = include_str!("../../../docs/plugins/examples/wasm-analyzer.json");
    const TRUSTED: &str = include_str!("../../../docs/plugins/examples/trusted-process.json");
    const SANDBOXED: &str = include_str!("../../../docs/plugins/examples/sandboxed-process.json");

    fn violations(manifest: &PluginManifest, entries: &[PackageEntry]) -> Vec<PackageViolation> {
        validate_package_entries(manifest, entries, &PackageLimits::default())
    }

    #[test]
    fn declarative_manifest_only_package_passes() {
        let manifest = parse_manifest(DECLARATIVE).unwrap();
        assert!(violations(&manifest, &[PackageEntry::file("keyide-plugin.json", 100)]).is_empty());
        assert!(!violations(&manifest, &[PackageEntry::file("src/main.rs", 100)]).is_empty());
    }

    #[test]
    fn wasm_requires_component_and_trusted_requires_relative_program() {
        let wasm = parse_manifest(WASM).unwrap();
        assert!(
            violations(&wasm, &[PackageEntry::file("keyide-plugin.json", 100)])
                .iter()
                .any(|issue| issue.path == "plugin.wasm")
        );
        assert!(
            violations(
                &wasm,
                &[
                    PackageEntry::file("keyide-plugin.json", 100),
                    PackageEntry::file("plugin.wasm", 4096)
                ]
            )
            .is_empty()
        );

        let trusted = parse_manifest(TRUSTED).unwrap();
        assert!(
            violations(&trusted, &[PackageEntry::file("keyide-plugin.json", 100)])
                .iter()
                .any(|issue| issue.path == "bin/git-status-helper.exe")
        );
        assert!(
            violations(
                &trusted,
                &[
                    PackageEntry::file("keyide-plugin.json", 100),
                    PackageEntry::file("bin/git-status-helper.exe", 4096)
                ]
            )
            .is_empty()
        );

        let sandboxed = parse_manifest(SANDBOXED).unwrap();
        assert!(
            violations(&sandboxed, &[PackageEntry::file("keyide-plugin.json", 100)])
                .iter()
                .any(|issue| issue.path == "host.exe")
        );
        assert!(
            violations(
                &sandboxed,
                &[
                    PackageEntry::file("keyide-plugin.json", 100),
                    PackageEntry::file("host.exe", 4096)
                ]
            )
            .is_empty()
        );
    }

    #[test]
    fn rejects_unsafe_paths_duplicates_symlinks_and_size_limits() {
        let manifest = parse_manifest(DECLARATIVE).unwrap();
        for bad in [
            "../escape",
            "/absolute",
            "a\\b",
            "C:drive",
            "a//b",
            "a/./b",
            "a/",
            "a.",
            "a ",
        ] {
            let entries = [
                PackageEntry::file("keyide-plugin.json", 100),
                PackageEntry::file(bad, 10),
            ];
            assert!(
                violations(&manifest, &entries)
                    .iter()
                    .any(|issue| issue.path == bad),
                "{bad:?} should be rejected"
            );
        }
        let entries = [
            PackageEntry::file("keyide-plugin.json", 100),
            PackageEntry::file("Plugin.wasm", 100),
            PackageEntry::file("plugin.wasm", 100),
        ];
        assert!(
            violations(&manifest, &entries)
                .iter()
                .any(|issue| issue.message.contains("重复"))
        );

        let entries = [
            PackageEntry::file("keyide-plugin.json", 100),
            PackageEntry {
                path: "link".into(),
                uncompressed_size: 0,
                is_dir: false,
                is_symlink: true,
            },
        ];
        assert!(
            violations(&manifest, &entries)
                .iter()
                .any(|issue| issue.path == "link")
        );

        let entries = [
            PackageEntry::file("keyide-plugin.json", 100),
            PackageEntry::file("big.bin", MAX_PACKAGE_FILE_BYTES + 1),
        ];
        assert!(
            violations(&manifest, &entries)
                .iter()
                .any(|issue| issue.path == "big.bin")
        );
    }
}
