//! Network/filesystem transport for updater manifests and installers.
//!
//! Security properties:
//! - only HTTPS release URLs, never URLs containing userinfo;
//! - download hosts must be in the configured allowlist (GitHub + redirect
//!   hosts by default);
//! - redirect history is checked for every hop;
//! - manifests and installers are bounded by size; installers are verified by
//!   size and SHA-256 after streaming to a `.part` file;
//! - `file:` sources are only accepted in debug/test configurations.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use sha2::{Digest, Sha256};
use ureq::ResponseExt as _;
use url::Url;

use super::UpdateSource;

pub const MAX_MANIFEST_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_INSTALLER_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const READ_CHUNK: usize = 64 * 1024;
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_REDIRECTS: u32 = 6;

pub const DEFAULT_ALLOWED_DOWNLOAD_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

static MANIFEST_AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(MANIFEST_TIMEOUT))
        .max_redirects(MAX_REDIRECTS)
        .save_redirect_history(true)
        .https_only(true)
        .user_agent(concat!("KeyIDE-updater/", env!("CARGO_PKG_VERSION")))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build();
    ureq::Agent::new_with_config(config)
});

static DOWNLOAD_AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .timeout_recv_response(Some(CONNECT_TIMEOUT))
        .max_redirects(MAX_REDIRECTS)
        .save_redirect_history(true)
        .https_only(true)
        .user_agent(concat!("KeyIDE-updater/", env!("CARGO_PKG_VERSION")))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build();
    ureq::Agent::new_with_config(config)
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    InvalidUrl(String),
    Disallowed(String),
    Unsupported(String),
    Io(String),
    Network(String),
    NotFound(String),
    Size { expected: u64, actual: u64 },
    Hash { expected: String, actual: String },
}

impl TransportError {
    pub fn is_integrity(&self) -> bool {
        matches!(self, Self::Size { .. } | Self::Hash { .. })
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(message) => write!(f, "更新地址无效：{message}"),
            Self::Disallowed(message) => write!(f, "更新地址被拒绝：{message}"),
            Self::Unsupported(message) => write!(f, "不支持的更新源：{message}"),
            Self::Io(message) => write!(f, "读写更新文件失败：{message}"),
            Self::Network(message) => write!(f, "更新网络请求失败：{message}"),
            Self::NotFound(message) => write!(f, "更新文件不存在：{message}"),
            Self::Size { expected, actual } => {
                write!(
                    f,
                    "更新安装包大小不匹配：期望 {expected} 字节，实际 {actual} 字节"
                )
            }
            Self::Hash { expected, actual } => {
                write!(
                    f,
                    "更新安装包 SHA-256 校验失败：期望 {expected}，实际 {actual}"
                )
            }
        }
    }
}

impl std::error::Error for TransportError {}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn host_allowed(url: &Url, allowed_hosts: &[String]) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = normalize_host(host);
    allowed_hosts
        .iter()
        .any(|allowed| normalize_host(allowed) == host)
}

fn validate_https_url(raw: &str, allowed_hosts: &[String]) -> Result<Url, TransportError> {
    let url =
        Url::parse(raw.trim()).map_err(|error| TransportError::InvalidUrl(error.to_string()))?;
    if url.scheme() != "https" {
        return Err(TransportError::Disallowed(format!(
            "只允许 https 地址：{raw}"
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(TransportError::Disallowed(
            "更新地址不得包含用户名或密码".to_string(),
        ));
    }
    if url.host_str().is_none() {
        return Err(TransportError::InvalidUrl("缺少主机名".to_string()));
    }
    if !host_allowed(&url, allowed_hosts) {
        return Err(TransportError::Disallowed(format!(
            "主机 {} 不在更新下载白名单中",
            url.host_str().unwrap_or_default()
        )));
    }
    Ok(url)
}

fn verify_response_redirects(
    response: &ureq::http::Response<ureq::Body>,
    allowed_hosts: &[String],
) -> Result<(), TransportError> {
    let history: Vec<String> = match response.get_redirect_history() {
        Some(history) => history.iter().map(ToString::to_string).collect(),
        None => vec![response.get_uri().to_string()],
    };
    for hop in history {
        let url = Url::parse(&hop)
            .map_err(|error| TransportError::InvalidUrl(format!("重定向地址无效：{error}")))?;
        if url.scheme() != "https" {
            return Err(TransportError::Disallowed(format!(
                "重定向到非 https 地址：{hop}"
            )));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(TransportError::Disallowed(
                "重定向地址包含用户信息".to_string(),
            ));
        }
        if !host_allowed(&url, allowed_hosts) {
            return Err(TransportError::Disallowed(format!(
                "重定向主机 {} 不在更新下载白名单中",
                url.host_str().unwrap_or_default()
            )));
        }
    }
    Ok(())
}

fn signature_url(manifest_url: &Url) -> Result<Url, TransportError> {
    let mut url = manifest_url.clone();
    let path = format!("{}.sig", manifest_url.path());
    url.set_path(&path);
    Ok(url)
}

/// Fetch manifest bytes and, when required, its detached `.sig` sibling.
/// For HTTP sources the signature is optional only when `signature_required`
/// is false; a configured signature that is missing/404 is an error when
/// required.
pub fn fetch_manifest(
    source: &UpdateSource,
    allowed_hosts: &[String],
    allow_file_sources: bool,
    signature_required: bool,
) -> Result<(Vec<u8>, Option<String>), TransportError> {
    match source {
        UpdateSource::File(path) => {
            if !allow_file_sources {
                return Err(TransportError::Unsupported(
                    "当前构建不允许本地文件更新源".to_string(),
                ));
            }
            let bytes = fs::read(path).map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    TransportError::NotFound(format!("{}", path.display()))
                } else {
                    TransportError::Io(format!("{}: {error}", path.display()))
                }
            })?;
            if bytes.len() as u64 > MAX_MANIFEST_BYTES {
                return Err(TransportError::Size {
                    expected: MAX_MANIFEST_BYTES,
                    actual: bytes.len() as u64,
                });
            }
            let signature = if signature_required {
                let mut signature_path = path.as_os_str().to_os_string();
                signature_path.push(".sig");
                let signature_path = PathBuf::from(signature_path);
                let signature = fs::read_to_string(&signature_path).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::NotFound {
                        TransportError::NotFound(format!("{}", signature_path.display()))
                    } else {
                        TransportError::Io(format!("{}: {error}", signature_path.display()))
                    }
                })?;
                Some(signature)
            } else {
                None
            };
            Ok((bytes, signature))
        }
        UpdateSource::Url(raw) => {
            if raw.starts_with("file:") {
                return Err(TransportError::Unsupported(
                    "file URL 需要本地文件源配置".to_string(),
                ));
            }
            let url = validate_https_url(raw, allowed_hosts)?;
            let bytes = fetch_limited(&MANIFEST_AGENT, &url, allowed_hosts, MAX_MANIFEST_BYTES)?;
            let signature = if signature_required {
                let sig_url = signature_url(&url)?;
                match fetch_limited(&MANIFEST_AGENT, &sig_url, allowed_hosts, MAX_MANIFEST_BYTES) {
                    Ok(bytes) => {
                        let text = String::from_utf8(bytes).map_err(|_| {
                            TransportError::InvalidUrl("清单签名不是有效 UTF-8".to_string())
                        })?;
                        Some(text)
                    }
                    Err(TransportError::NotFound(message)) => {
                        return Err(TransportError::NotFound(message));
                    }
                    Err(error) => return Err(error),
                }
            } else {
                None
            };
            Ok((bytes, signature))
        }
    }
}

fn fetch_limited(
    agent: &ureq::Agent,
    url: &Url,
    allowed_hosts: &[String],
    limit: u64,
) -> Result<Vec<u8>, TransportError> {
    let mut response = agent.get(url.as_str()).call().map_err(map_ureq_error)?;
    verify_response_redirects(&response, allowed_hosts)?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|error| TransportError::Network(error.to_string()))?;
    if bytes.len() as u64 > limit {
        return Err(TransportError::Size {
            expected: limit,
            actual: bytes.len() as u64,
        });
    }
    Ok(bytes)
}

fn map_ureq_error(error: ureq::Error) -> TransportError {
    if let ureq::Error::StatusCode(404) = error {
        return TransportError::NotFound("服务器返回 404".to_string());
    }
    TransportError::Network(error.to_string())
}

pub struct InstallerDownload<'a> {
    pub urls: &'a [String],
    pub allowed_hosts: &'a [String],
    pub allow_file_sources: bool,
    pub dest_dir: &'a Path,
    pub file_name: &'a str,
    pub expected_size: u64,
    pub expected_sha256: &'a str,
    pub progress: &'a dyn Fn(u64, Option<u64>),
}

/// Download the first working mirror to `dest_dir/<file_name>`, verify its
/// exact size and SHA-256, then atomically expose it as a finished file.
/// An already verified cached file is reused without a network request.
pub fn download_installer(request: &InstallerDownload<'_>) -> Result<PathBuf, TransportError> {
    let expected_sha256 = request.expected_sha256.trim().to_ascii_lowercase();
    if request.urls.is_empty() {
        return Err(TransportError::Disallowed(
            "清单没有提供安装包地址".to_string(),
        ));
    }
    fs::create_dir_all(request.dest_dir)
        .map_err(|error| TransportError::Io(format!("{}: {error}", request.dest_dir.display())))?;
    let file_name = sanitize_file_name(request.file_name);
    let final_path = request.dest_dir.join(&file_name);
    if final_path.is_file()
        && final_path
            .metadata()
            .is_ok_and(|meta| meta.len() == request.expected_size)
        && sha256_file(&final_path)
            .ok()
            .is_some_and(|sha| sha.eq_ignore_ascii_case(&expected_sha256))
    {
        (request.progress)(request.expected_size, Some(request.expected_size));
        return Ok(final_path);
    }

    if let Some(available) = available_space(request.dest_dir)
        && available < request.expected_size.saturating_add(16 * 1024 * 1024)
    {
        return Err(TransportError::Io(format!(
            "磁盘剩余空间不足：需要约 {} MB，可用 {} MB",
            request.expected_size / (1024 * 1024),
            available / (1024 * 1024)
        )));
    }

    let part_path = request
        .dest_dir
        .join(format!("{file_name}.{}part", std::process::id()));
    let mut last_error: Option<TransportError> = None;
    for raw_url in request.urls {
        let _ = fs::remove_file(&part_path);
        let result = download_one(raw_url, request, &expected_sha256, &part_path, &final_path);
        match result {
            Ok(path) => {
                if let Some(rest) = path.file_name().and_then(|name| name.to_str()) {
                    let _ = rest;
                }
                return Ok(path);
            }
            Err(error) => {
                let _ = fs::remove_file(&part_path);
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| TransportError::NotFound("没有可用的安装包地址".to_string())))
}

#[cfg(windows)]
fn available_space(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt as _;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory_name: *const u16,
            free_bytes_available: *mut u64,
            total_number_of_bytes: *mut u64,
            total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0u64;
    // SAFETY: wide is null-terminated and out-pointers are valid for the call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}

#[cfg(not(windows))]
fn available_space(_path: &Path) -> Option<u64> {
    None
}

fn download_one(
    raw_url: &str,
    request: &InstallerDownload<'_>,
    expected_sha256: &str,
    part_path: &Path,
    final_path: &Path,
) -> Result<PathBuf, TransportError> {
    (request.progress)(0, Some(request.expected_size));
    let url = Url::parse(raw_url.trim())
        .map_err(|error| TransportError::InvalidUrl(error.to_string()))?;
    let hash = match url.scheme() {
        "file" => {
            if !request.allow_file_sources {
                return Err(TransportError::Unsupported(
                    "当前构建不允许本地安装包源".to_string(),
                ));
            }
            let path = url
                .to_file_path()
                .map_err(|_| TransportError::InvalidUrl(raw_url.to_string()))?;
            let mut file = File::open(&path).map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    TransportError::NotFound(format!("{}", path.display()))
                } else {
                    TransportError::Io(format!("{}: {error}", path.display()))
                }
            })?;
            let actual_size = file
                .metadata()
                .map_err(|error| TransportError::Io(error.to_string()))?
                .len();
            if actual_size != request.expected_size {
                return Err(TransportError::Size {
                    expected: request.expected_size,
                    actual: actual_size,
                });
            }
            write_part(
                &mut file,
                part_path,
                request.expected_size,
                request.progress,
            )?
        }
        "https" => {
            let url = validate_https_url(url.as_str(), request.allowed_hosts)?;
            let mut response = DOWNLOAD_AGENT
                .get(url.as_str())
                .call()
                .map_err(map_ureq_error)?;
            verify_response_redirects(&response, request.allowed_hosts)?;
            if let Some(length) = response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<u64>().ok())
                && length != request.expected_size
            {
                return Err(TransportError::Size {
                    expected: request.expected_size,
                    actual: length,
                });
            }
            let mut reader = response.body_mut().as_reader();
            write_part(
                &mut reader,
                part_path,
                request.expected_size,
                request.progress,
            )?
        }
        _ => {
            return Err(TransportError::Disallowed(format!(
                "不支持的下载协议：{raw_url}"
            )));
        }
    };
    if !hash.eq_ignore_ascii_case(expected_sha256) {
        return Err(TransportError::Hash {
            expected: expected_sha256.to_string(),
            actual: hash,
        });
    }
    if final_path.exists() {
        fs::remove_file(final_path)
            .map_err(|error| TransportError::Io(format!("{}: {error}", final_path.display())))?;
    }
    fs::rename(part_path, final_path)
        .map_err(|error| TransportError::Io(format!("{}: {error}", final_path.display())))?;
    (request.progress)(request.expected_size, Some(request.expected_size));
    Ok(final_path.to_path_buf())
}

fn write_part(
    reader: &mut dyn Read,
    part_path: &Path,
    expected_size: u64,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<String, TransportError> {
    let mut file = File::create(part_path)
        .map_err(|error| TransportError::Io(format!("{}: {error}", part_path.display())))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; READ_CHUNK];
    let mut total = 0u64;
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| TransportError::Network(error.to_string()))?;
        if read == 0 {
            break;
        }
        let total_next = total.saturating_add(read as u64);
        if total_next > expected_size {
            return Err(TransportError::Size {
                expected: expected_size,
                actual: total_next,
            });
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|error| TransportError::Io(format!("{}: {error}", part_path.display())))?;
        total = total_next;
        progress(total, Some(expected_size));
    }
    file.flush()
        .map_err(|error| TransportError::Io(format!("{}: {error}", part_path.display())))?;
    if total != expected_size {
        return Err(TransportError::Size {
            expected: expected_size,
            actual: total,
        });
    }
    Ok(hex_lower(&hasher.finalize()))
}

pub fn sha256_file(path: &Path) -> Result<String, TransportError> {
    let mut file = File::open(path)
        .map_err(|error| TransportError::Io(format!("{}: {error}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; READ_CHUNK];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| TransportError::Io(format!("{}: {error}", path.display())))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn file_name_from_url(raw: &str, fallback: &str) -> String {
    let candidate = Url::parse(raw.trim())
        .ok()
        .and_then(|url| {
            url.path_segments()
                .and_then(|mut segments| segments.next_back().map(str::to_string))
        })
        .or_else(|| raw.rsplit(['/', '\\', ':']).next().map(str::to_string))
        .unwrap_or_default();
    let sanitized = sanitize_file_name(&candidate);
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        sanitize_file_name(fallback)
    } else {
        sanitized
    }
}

fn sanitize_file_name(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.len() > 160 {
        out.truncate(160);
    }
    out.trim_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_https_hosts_and_rejects_userinfo_and_http() {
        let allowed = vec![
            "github.com".to_string(),
            "objects.githubusercontent.com".to_string(),
        ];
        let url = validate_https_url(
            "https://GITHUB.com/acme/keyide/releases/download/v1/a.exe",
            &allowed,
        )
        .unwrap();
        assert_eq!(url.host_str(), Some("github.com"));
        assert!(matches!(
            validate_https_url("http://github.com/a.exe", &allowed),
            Err(TransportError::Disallowed(_))
        ));
        assert!(matches!(
            validate_https_url("https://user:pass@github.com/a.exe", &allowed),
            Err(TransportError::Disallowed(_))
        ));
        assert!(matches!(
            validate_https_url("https://evil.example/a.exe", &allowed),
            Err(TransportError::Disallowed(_))
        ));
    }

    #[test]
    fn sanitizes_downloaded_file_names() {
        assert_eq!(
            file_name_from_url(
                "https://github.com/a/b/releases/download/v1/KeyIDE-1.0.0-x64-Setup.exe",
                "fallback.exe"
            ),
            "KeyIDE-1.0.0-x64-Setup.exe"
        );
        assert_eq!(
            file_name_from_url("https://github.com/a/b/", "fallback.exe"),
            "fallback.exe"
        );
        assert_eq!(sanitize_file_name("../../evil.exe"), "_.._evil.exe");
    }
}
