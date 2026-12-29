//! 已安装插件包的完整性锁定：逐文件 SHA-256 清单与聚合摘要。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 状态文件中持久化的包完整性清单（相对路径使用 `/`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PackageIntegrity {
    #[serde(default)]
    pub algorithm: String,
    #[serde(default)]
    pub digest: String,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

impl PackageIntegrity {
    pub fn is_locked(&self) -> bool {
        !self.digest.is_empty() && !self.files.is_empty()
    }
}

pub(crate) fn compute_integrity(root: &Path) -> Result<PackageIntegrity, String> {
    let mut files = BTreeMap::new();
    let mut paths = Vec::new();
    collect_files(root, root, &mut paths)?;
    paths.sort();
    for relative in paths {
        let path = root.join(&relative);
        let hash = hash_file(&path)?;
        files.insert(relative, hash);
    }
    if files.is_empty() {
        return Err("插件包目录为空，无法建立完整性基线".to_string());
    }
    let digest = aggregate_digest(&files);
    Ok(PackageIntegrity {
        algorithm: "sha256".to_string(),
        digest,
        files,
    })
}

pub(crate) fn verify_integrity(root: &Path, expected: &PackageIntegrity) -> Result<(), String> {
    if !expected.is_locked() {
        return Err("缺少包完整性基线，请重新安装插件".to_string());
    }
    let actual = compute_integrity(root).map_err(|error| format!("无法读取插件包: {error}"))?;
    if actual.digest == expected.digest && actual.files == expected.files {
        Ok(())
    } else {
        let mut details = Vec::new();
        for (path, expected_hash) in &expected.files {
            match actual.files.get(path) {
                None => details.push(format!("缺少 `{path}`")),
                Some(actual_hash) if actual_hash != expected_hash => {
                    details.push(format!("`{path}` 内容已变化"));
                }
                Some(_) => {}
            }
        }
        for path in actual.files.keys() {
            if !expected.files.contains_key(path) {
                details.push(format!("出现未登记文件 `{path}`"));
            }
        }
        if details.is_empty() {
            details.push("聚合摘要不一致".to_string());
        }
        Err(format!("插件包完整性校验失败: {}", details.join("; ")))
    }
}

fn collect_files(root: &Path, directory: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let mut children = fs::read_dir(directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    children.sort_by_key(|entry| entry.file_name());
    for child in children {
        let path = child.path();
        let metadata =
            fs::symlink_metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("{}: 包内不允许符号链接", path.display()));
        }
        if metadata.is_dir() {
            collect_files(root, &path, out)?;
        } else if metadata.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(|_| format!("{}: 路径越出插件目录", path.display()))?;
            let mut parts = Vec::new();
            for component in relative.components() {
                let part = component
                    .as_os_str()
                    .to_str()
                    .ok_or_else(|| format!("{}: 文件名为非 UTF-8", path.display()))?;
                parts.push(part.to_string());
            }
            out.push(parts.join("/"));
        } else {
            return Err(format!("{}: 不支持的文件类型", path.display()));
        }
    }
    Ok(())
}

fn hash_file(path: &PathBuf) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|error| format!("{}: 无法打开文件: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("{}: 读取失败: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn aggregate_digest(files: &BTreeMap<String, String>) -> String {
    let mut hasher = Sha256::new();
    for (path, hash) in files {
        hasher.update(path.as_bytes());
        hasher.update([0]);
        hasher.update(hash.as_bytes());
        hasher.update(b"\n");
    }
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}
