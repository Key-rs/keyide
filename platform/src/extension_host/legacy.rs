//! 旧 Extension Host 清单扫描与迁移状态（供设置页迁移向导使用）。

use std::path::{Path, PathBuf};

use crate::extension_host::manifest::{EXTENSIONS_DIR, load_runtime_manifest};

/// 旧 Extension Host 计划移除日期（弃用窗口）。
pub const LEGACY_EXTENSION_HOST_DEPRECATION_DATE: &str = "2027-06-30";
/// 静态清单可转换，但运行时动态 JSON-RPC/UI API 必须人工改写。
pub const LEGACY_EXTENSION_HOST_DYNAMIC_WARNING: &str =
    "动态 JSON-RPC/UI API 无法自动迁移，需在生成迁移包后人工改写";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyMigrationStatus {
    Pending,
    Migrated,
    Installed,
}

#[derive(Clone, Debug)]
pub struct LegacyExtensionMigration {
    pub id: String,
    pub name: String,
    pub version: String,
    pub source_path: PathBuf,
    pub output_dir: PathBuf,
    pub status: LegacyMigrationStatus,
    pub detail: Option<String>,
}

pub(crate) fn legacy_manifest_dirs(config_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![config_dir.join(EXTENSIONS_DIR)];
    let legacy = config_dir.join("extensions");
    if !dirs.contains(&legacy) {
        dirs.push(legacy);
    }
    dirs
}

pub(crate) fn scan_legacy_manifests(
    dirs: &[PathBuf],
    migrations_dir: &Path,
) -> Vec<LegacyExtensionMigration> {
    let mut files = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let manifest = path.join("plugin.json");
                if manifest.is_file() {
                    files.push(manifest);
                }
            } else if path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut entries = Vec::new();
    for path in files {
        match load_runtime_manifest(&path) {
            Ok(descriptor) => {
                let output_dir = migrations_dir.join(&descriptor.id);
                entries.push(LegacyExtensionMigration {
                    id: descriptor.id,
                    name: descriptor.name,
                    version: descriptor.version,
                    source_path: path,
                    output_dir,
                    status: LegacyMigrationStatus::Pending,
                    detail: None,
                });
            }
            Err(error) => {
                let stem = path
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("unknown")
                    .to_string();
                entries.push(LegacyExtensionMigration {
                    id: stem.clone(),
                    name: stem,
                    version: "-".to_string(),
                    source_path: path,
                    output_dir: migrations_dir.join("invalid"),
                    status: LegacyMigrationStatus::Pending,
                    detail: Some(error.to_string()),
                });
            }
        }
    }
    entries
}
