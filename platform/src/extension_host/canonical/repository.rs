//! 本地/远程插件仓库索引加载、签名校验与包读取。

use std::path::{Path, PathBuf};
use std::time::Duration;

use keyide_plugin_signing::{RepositoryEntry, RepositoryIndex};
use url::Url;

const MAX_INDEX_BYTES: u64 = 1024 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 64 * 1024;
const MAX_PACKAGE_BYTES: u64 = 64 * 1024 * 1024;

pub(super) enum RepositoryOrigin {
    Local { base_dir: PathBuf },
    Remote { index_url: Url },
}

pub(super) struct LoadedRepository {
    pub index: RepositoryIndex,
    pub origin: RepositoryOrigin,
}

pub(super) fn load(source: &str, verify_keys: &[String]) -> Result<LoadedRepository, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("仓库索引路径或 URL 不能为空".to_string());
    }
    if verify_keys.is_empty() {
        return Err("尚未配置受信任发布者公钥，无法校验仓库索引签名".to_string());
    }
    let (index_bytes, signature_bytes, origin) = if is_remote(source) {
        let index_url = Url::parse(source).map_err(|error| format!("无效仓库 URL: {error}"))?;
        if !matches!(index_url.scheme(), "http" | "https") {
            return Err("仓库 URL 只支持 http/https".to_string());
        }
        let mut signature_url = index_url.clone();
        signature_url.set_path(&format!("{}.sig", index_url.path()));
        let index_bytes = fetch_bytes(&index_url, MAX_INDEX_BYTES)?;
        let signature_bytes = fetch_bytes(&signature_url, MAX_SIGNATURE_BYTES)?;
        (
            index_bytes,
            signature_bytes,
            RepositoryOrigin::Remote { index_url },
        )
    } else {
        let mut index_path = PathBuf::from(source);
        if index_path.is_dir() {
            index_path = index_path.join("index.json");
        }
        let bytes = std::fs::read(&index_path).map_err(|error| {
            format!(
                "{}: cannot read repository index: {error}",
                index_path.display()
            )
        })?;
        if bytes.len() as u64 > MAX_INDEX_BYTES {
            return Err(format!(
                "{}: repository index exceeds {} bytes",
                index_path.display(),
                MAX_INDEX_BYTES
            ));
        }
        let signature_path = PathBuf::from(format!("{}.sig", index_path.display()));
        let signature = std::fs::read(&signature_path).map_err(|error| {
            format!(
                "{}: cannot read repository index signature: {error}",
                signature_path.display()
            )
        })?;
        if signature.len() as u64 > MAX_SIGNATURE_BYTES {
            return Err(format!(
                "{}: repository index signature exceeds {} bytes",
                signature_path.display(),
                MAX_SIGNATURE_BYTES
            ));
        }
        let base_dir = index_path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        (bytes, signature, RepositoryOrigin::Local { base_dir })
    };
    let signature =
        String::from_utf8(signature_bytes).map_err(|_| "仓库索引签名不是 UTF-8".to_string())?;
    let mut last_error = None;
    let mut verified = false;
    for key in verify_keys {
        match keyide_plugin_signing::verify_bytes(key, &index_bytes, signature.trim()) {
            Ok(()) => {
                verified = true;
                break;
            }
            Err(error) => last_error = Some(error),
        }
    }
    if !verified {
        return Err(format!(
            "仓库索引签名未匹配受信任发布者: {}",
            last_error.unwrap_or_else(|| "无匹配公钥".to_string())
        ));
    }
    let index = RepositoryIndex::parse(&index_bytes)?;
    Ok(LoadedRepository { index, origin })
}

impl LoadedRepository {
    pub fn read_package(&self, entry: &RepositoryEntry) -> Result<Vec<u8>, String> {
        let bytes = match &self.origin {
            RepositoryOrigin::Local { base_dir } => {
                let relative = safe_relative_package_path(&entry.package)?;
                let path = base_dir.join(relative);
                let bytes = std::fs::read(&path).map_err(|error| {
                    format!(
                        "{}: cannot read repository package: {error}",
                        path.display()
                    )
                })?;
                if bytes.len() as u64 > MAX_PACKAGE_BYTES {
                    return Err(format!(
                        "{}: repository package exceeds {} bytes",
                        path.display(),
                        MAX_PACKAGE_BYTES
                    ));
                }
                bytes
            }
            RepositoryOrigin::Remote { index_url } => {
                let package_url = index_url
                    .join(&entry.package)
                    .map_err(|error| format!("无效仓库包 URL `{}`: {error}", entry.package))?;
                if !matches!(package_url.scheme(), "http" | "https") {
                    return Err(format!("仓库包 URL 只支持 http/https: `{package_url}`"));
                }
                fetch_bytes(&package_url, MAX_PACKAGE_BYTES)?
            }
        };
        if bytes.len() as u64 != entry.size {
            return Err(format!(
                "仓库包 {} 大小与索引不一致（{} != {}）",
                entry.id,
                bytes.len(),
                entry.size
            ));
        }
        if !keyide_plugin_signing::sha256_hex(&bytes).eq_ignore_ascii_case(&entry.sha256) {
            return Err(format!("仓库包 {} 摘要与索引不一致", entry.id));
        }
        Ok(bytes)
    }
}

pub(super) fn verify_entry_signature(
    public_key_b64: &str,
    entry: &RepositoryEntry,
    bytes: &[u8],
) -> Result<(), String> {
    let signature = &entry.signature;
    if signature.plugin_id != entry.id
        || signature.version != entry.version
        || signature.publisher != entry.publisher
        || !signature.package_sha256.eq_ignore_ascii_case(&entry.sha256)
    {
        return Err(format!("仓库条目 {} 的签名元数据不一致", entry.id));
    }
    keyide_plugin_signing::verify_package_signature(public_key_b64, bytes, signature)
        .map_err(|error| format!("仓库包 {} 签名校验失败: {error}", entry.id))
}

fn is_remote(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://")
}

fn safe_relative_package_path(path: &str) -> Result<PathBuf, String> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(format!("仓库包路径不安全: `{path}`"));
    }
    Ok(PathBuf::from(path))
}

fn fetch_bytes(url: &Url, limit: u64) -> Result<Vec<u8>, String> {
    let response = agent()
        .get(url.as_str())
        .call()
        .map_err(|error| format!("请求 {url} 失败: {error}"))?;
    let mut response = response;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|error| format!("读取 {url} 响应失败（上限 {limit} 字节）: {error}"))
}

fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::LazyLock<ureq::Agent> = std::sync::LazyLock::new(|| {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .max_redirects(3)
            .user_agent("KeyIDE-plugin-manager/1.0")
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .build();
        ureq::Agent::new_with_config(config)
    });
    &AGENT
}
