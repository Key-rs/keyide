//! Update manifest v1: signed release metadata, semantic version ordering and
//! Ed25519 signature verification. No network or filesystem access here.

use std::fmt;
use std::{borrow::Cow, cmp::Ordering};

use base64::Engine as _;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Deserializer, Serialize};

use crate::version::Version;

use super::UpdateChannel;

pub const UPDATE_MANIFEST_SCHEMA_VERSION: u32 = 1;

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub const CURRENT_PLATFORM: &str = "windows-x64";
#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
pub const CURRENT_PLATFORM: &str = "unsupported";

const fn default_schema_version() -> u32 {
    UPDATE_MANIFEST_SCHEMA_VERSION
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub platform: String,
    pub release: UpdateRelease,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRelease {
    pub version: String,
    #[serde(default)]
    pub channel: UpdateChannel,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub min_supported_version: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub notes_url: Option<String>,
    pub installer: UpdateInstaller,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstaller {
    #[serde(
        default,
        alias = "url",
        deserialize_with = "deserialize_installer_urls"
    )]
    pub urls: Vec<String>,
    pub size: u64,
    pub sha256: String,
}

fn deserialize_installer_urls<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum UrlList {
        One(String),
        Many(Vec<String>),
    }

    let value = Option::<UrlList>::deserialize(deserializer)?;
    Ok(match value {
        None => Vec::new(),
        Some(UrlList::One(url)) => vec![url],
        Some(UrlList::Many(urls)) => urls,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    SchemaVersion(u32),
    Platform {
        expected: &'static str,
        actual: String,
    },
    Channel {
        configured: UpdateChannel,
        release: UpdateChannel,
    },
    Version(String),
    CurrentTooOld {
        current: String,
        minimum: String,
    },
    Installer(String),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SchemaVersion(version) => {
                write!(
                    f,
                    "不支持的更新清单版本 {version}（需要 {UPDATE_MANIFEST_SCHEMA_VERSION}）"
                )
            }
            Self::Platform { expected, actual } => {
                write!(f, "更新清单平台不匹配：需要 {expected}，实际 {actual}")
            }
            Self::Channel {
                configured,
                release,
            } => write!(
                f,
                "更新清单频道 {} 不被当前频道 {} 接受",
                release.label(),
                configured.label()
            ),
            Self::Version(message) => write!(f, "更新版本号无效：{message}"),
            Self::CurrentTooOld { current, minimum } => write!(
                f,
                "当前版本 {current} 过旧，无法直接升级到该版本（最低支持 {minimum}）"
            ),
            Self::Installer(message) => write!(f, "更新安装包信息无效：{message}"),
        }
    }
}

impl std::error::Error for ManifestError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignatureError {
    MissingPublicKey,
    InvalidPublicKey(String),
    InvalidSignature(String),
    VerificationFailed,
}

impl fmt::Display for SignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPublicKey => write!(f, "未配置更新清单签名公钥"),
            Self::InvalidPublicKey(message) => write!(f, "更新公钥无效：{message}"),
            Self::InvalidSignature(message) => write!(f, "清单签名无效：{message}"),
            Self::VerificationFailed => write!(f, "更新清单签名校验失败"),
        }
    }
}

impl std::error::Error for SignatureError {}

impl UpdateRelease {
    pub fn parsed_version(&self) -> Result<ReleaseVersion, ManifestError> {
        ReleaseVersion::parse(&self.version).map_err(ManifestError::Version)
    }

    fn validate_installer(&self) -> Result<(), ManifestError> {
        if self.installer.urls.is_empty() {
            return Err(ManifestError::Installer("缺少下载地址".to_string()));
        }
        if self.installer.urls.len() > 8 {
            return Err(ManifestError::Installer("下载地址过多".to_string()));
        }
        if self.installer.urls.iter().any(|url| url.trim().is_empty()) {
            return Err(ManifestError::Installer("下载地址不得为空".to_string()));
        }
        if self.installer.size == 0 || self.installer.size > super::transport::MAX_INSTALLER_BYTES {
            return Err(ManifestError::Installer(format!(
                "安装包大小 {} 异常",
                self.installer.size
            )));
        }
        let sha = self.installer.sha256.trim();
        if sha.len() != 64 || !sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ManifestError::Installer(
                "sha256 必须是 64 位十六进制字符串".to_string(),
            ));
        }
        if let Some(url) = &self.notes_url
            && !url.trim().is_empty()
        {
            let parsed = url::Url::parse(url)
                .map_err(|error| ManifestError::Installer(format!("notesUrl 无效: {error}")))?;
            if parsed.scheme() != "https" {
                return Err(ManifestError::Installer(
                    "notesUrl 必须使用 https".to_string(),
                ));
            }
        }
        Ok(())
    }
}

impl UpdateManifest {
    /// Validate the manifest for this platform/channel and return the release
    /// when it is newer than `current_version`. A newer channel-matching
    /// manifest with an older/equal version is `Ok(None)` (up to date).
    pub fn select_release(
        &self,
        current_version: &str,
        configured_channel: UpdateChannel,
    ) -> Result<Option<UpdateRelease>, ManifestError> {
        if self.schema_version != UPDATE_MANIFEST_SCHEMA_VERSION {
            return Err(ManifestError::SchemaVersion(self.schema_version));
        }
        if self.platform != CURRENT_PLATFORM {
            return Err(ManifestError::Platform {
                expected: CURRENT_PLATFORM,
                actual: self.platform.clone(),
            });
        }
        let release = &self.release;
        if !configured_channel.accepts(release.channel) {
            return Err(ManifestError::Channel {
                configured: configured_channel,
                release: release.channel,
            });
        }
        release.validate_installer()?;
        let current = ReleaseVersion::parse(current_version).map_err(ManifestError::Version)?;
        let available = release.parsed_version()?;
        if let Some(minimum) = release.min_supported_version.as_deref() {
            let minimum = ReleaseVersion::parse(minimum).map_err(ManifestError::Version)?;
            if current < minimum {
                return Err(ManifestError::CurrentTooOld {
                    current: current.to_string(),
                    minimum: minimum.to_string(),
                });
            }
        }
        if available <= current {
            return Ok(None);
        }
        Ok(Some(release.clone()))
    }
}

/// Releases use YYYY.MMDD.N for ordering and compatibility with older installed
/// updaters. Display the date and daily build separately without changing the wire value.
pub fn display_version(version: &str) -> Cow<'_, str> {
    let suffix_at = version.find(['-', '+']).unwrap_or(version.len());
    let mut parts = version[..suffix_at].split('.');
    let (Some(year), Some(month_day), Some(serial), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Cow::Borrowed(version);
    };
    let (Ok(year), Ok(month_day), Ok(serial)) = (
        year.parse::<u16>(),
        month_day.parse::<u16>(),
        serial.parse::<u16>(),
    ) else {
        return Cow::Borrowed(version);
    };
    if !(2000..=9999).contains(&year) || serial == 0 {
        return Cow::Borrowed(version);
    }
    let (month, day) = (month_day / 100, month_day % 100);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return Cow::Borrowed(version),
    };
    if !(1..=days).contains(&day) {
        return Cow::Borrowed(version);
    }
    Cow::Owned(format!(
        "{year:04}.{month:02}.{day:02}.{serial}{}",
        &version[suffix_at..]
    ))
}

/// Semantic version with prerelease ordering (`1.0.0-beta.1 < 1.0.0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseVersion {
    core: Version,
    prerelease: Vec<PrereleaseIdentifier>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PrereleaseIdentifier {
    Numeric(u64),
    Text(String),
}

impl ReleaseVersion {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("版本字符串为空".to_string());
        }
        let without_build = trimmed.split('+').next().unwrap_or(trimmed);
        let (core_text, prerelease_text) = match without_build.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (without_build, None),
        };
        if core_text.is_empty() {
            return Err(format!("版本 `{raw}` 缺少主版本号"));
        }
        let core = Version::parse(core_text).map_err(|error| format!("版本 `{raw}`：{error}"))?;
        let mut prerelease = Vec::new();
        if let Some(pre) = prerelease_text {
            if pre.is_empty() {
                return Err(format!("版本 `{raw}` 的预发布后缀为空"));
            }
            for part in pre.split('.') {
                if part.is_empty()
                    || !part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                {
                    return Err(format!("版本 `{raw}` 的预发布标识 `{part}` 无效"));
                }
                if part.bytes().all(|byte| byte.is_ascii_digit()) {
                    let number = part
                        .parse::<u64>()
                        .map_err(|_| format!("版本 `{raw}` 的预发布数字超出范围"))?;
                    prerelease.push(PrereleaseIdentifier::Numeric(number));
                } else {
                    prerelease.push(PrereleaseIdentifier::Text(part.to_string()));
                }
            }
        }
        Ok(Self { core, prerelease })
    }
}

impl fmt::Display for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.core)?;
        if !self.prerelease.is_empty() {
            write!(f, "-")?;
            for (index, identifier) in self.prerelease.iter().enumerate() {
                if index > 0 {
                    write!(f, ".")?;
                }
                match identifier {
                    PrereleaseIdentifier::Numeric(number) => write!(f, "{number}")?,
                    PrereleaseIdentifier::Text(text) => write!(f, "{text}")?,
                }
            }
        }
        Ok(())
    }
}

impl Ord for ReleaseVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.core.cmp(&other.core) {
            Ordering::Equal => compare_prerelease(&self.prerelease, &other.prerelease),
            ordering => ordering,
        }
    }
}

impl PartialOrd for ReleaseVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(left: &[PrereleaseIdentifier], right: &[PrereleaseIdentifier]) -> Ordering {
    match (left.is_empty(), right.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (a, b) in left.iter().zip(right.iter()) {
                let ordering = match (a, b) {
                    (PrereleaseIdentifier::Numeric(a), PrereleaseIdentifier::Numeric(b)) => {
                        a.cmp(b)
                    }
                    (PrereleaseIdentifier::Numeric(_), PrereleaseIdentifier::Text(_)) => {
                        Ordering::Less
                    }
                    (PrereleaseIdentifier::Text(_), PrereleaseIdentifier::Numeric(_)) => {
                        Ordering::Greater
                    }
                    (PrereleaseIdentifier::Text(a), PrereleaseIdentifier::Text(b)) => a.cmp(b),
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            left.len().cmp(&right.len())
        }
    }
}

/// Decode a 32-byte Ed25519 public key from base64 (or 64 hex chars).
pub fn decode_public_key(text: &str) -> Result<Vec<u8>, SignatureError> {
    let trimmed = text.trim();
    let bytes = if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        decode_hex(trimmed).map_err(SignatureError::InvalidPublicKey)?
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(trimmed)
            .map_err(|error| SignatureError::InvalidPublicKey(error.to_string()))?
    };
    if bytes.len() != 32 {
        return Err(SignatureError::InvalidPublicKey(format!(
            "需要 32 字节，实际 {} 字节",
            bytes.len()
        )));
    }
    Ok(bytes)
}

/// Decode a detached Ed25519 signature from base64 (or 128 hex chars).
pub fn decode_signature(text: &str) -> Result<Vec<u8>, SignatureError> {
    let trimmed = text.trim();
    let bytes = if trimmed.len() == 128 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        decode_hex(trimmed).map_err(SignatureError::InvalidSignature)?
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(trimmed)
            .map_err(|error| SignatureError::InvalidSignature(error.to_string()))?
    };
    if bytes.len() != 64 {
        return Err(SignatureError::InvalidSignature(format!(
            "需要 64 字节，实际 {} 字节",
            bytes.len()
        )));
    }
    Ok(bytes)
}

pub fn verify_manifest_signature(
    manifest_bytes: &[u8],
    signature_text: &str,
    public_keys: &[Vec<u8>],
) -> Result<(), SignatureError> {
    if public_keys.is_empty() {
        return Err(SignatureError::MissingPublicKey);
    }
    let signature = decode_signature(signature_text)?;
    for key in public_keys {
        if key.len() != 32 {
            return Err(SignatureError::InvalidPublicKey(format!(
                "需要 32 字节，实际 {} 字节",
                key.len()
            )));
        }
        let verifier = UnparsedPublicKey::new(&ED25519, key.as_slice());
        if verifier.verify(manifest_bytes, &signature).is_ok() {
            return Ok(());
        }
    }
    Err(SignatureError::VerificationFailed)
}

pub(crate) fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err("十六进制长度必须为偶数".to_string());
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(text.len() / 2);
    let (pairs, _) = bytes.as_chunks::<2>();
    for pair in pairs {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn hex_digit(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!("无效十六进制字符: {}", byte as char)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair as _;

    fn manifest(version: &str, channel: UpdateChannel) -> UpdateManifest {
        UpdateManifest {
            schema_version: UPDATE_MANIFEST_SCHEMA_VERSION,
            platform: CURRENT_PLATFORM.to_string(),
            release: UpdateRelease {
                version: version.to_string(),
                channel,
                published_at: "2026-12-29T00:00:00Z".to_string(),
                min_supported_version: None,
                notes: "notes".to_string(),
                notes_url: None,
                installer: UpdateInstaller {
                    urls: vec![
                        "https://github.com/acme/keyide/releases/download/v0.2.0/KeyIDE-Setup.exe"
                            .to_string(),
                    ],
                    size: 1024,
                    sha256: "a".repeat(64),
                },
            },
        }
    }

    #[test]
    fn selects_newer_release_and_rejects_channel_or_platform_mismatch() {
        let stable = manifest("0.2.0", UpdateChannel::Stable);
        assert_eq!(
            stable
                .select_release("0.1.0", UpdateChannel::Stable)
                .unwrap()
                .unwrap()
                .version,
            "0.2.0"
        );
        assert!(
            stable
                .select_release("0.2.0", UpdateChannel::Stable)
                .unwrap()
                .is_none()
        );
        assert!(
            stable
                .select_release("0.1.0", UpdateChannel::Stable)
                .is_ok()
        );
        let beta = manifest("0.2.0-beta.1", UpdateChannel::Beta);
        assert!(matches!(
            beta.select_release("0.1.0", UpdateChannel::Stable),
            Err(ManifestError::Channel { .. })
        ));
        let mut wrong_platform = manifest("0.2.0", UpdateChannel::Stable);
        wrong_platform.platform = "windows-arm64".to_string();
        assert!(matches!(
            wrong_platform.select_release("0.1.0", UpdateChannel::Stable),
            Err(ManifestError::Platform { .. })
        ));
        let mut old = manifest("0.1.0", UpdateChannel::Stable);
        old.release.min_supported_version = Some("0.2.0".to_string());
        assert!(matches!(
            old.select_release("0.1.0", UpdateChannel::Stable),
            Err(ManifestError::CurrentTooOld { .. })
        ));
    }

    #[test]
    fn calendar_versions_preserve_legacy_update_order() {
        assert_eq!(display_version("0.2.0"), "0.2.0");
        assert_eq!(display_version("2026.1229.2"), "2026.12.29.2");
        assert_eq!(
            display_version("2026.101.12-beta.1"),
            "2026.01.01.12-beta.1"
        );
        assert_eq!(display_version("2026.229.1"), "2026.229.1");
        assert_eq!(display_version("2028.229.1"), "2028.02.29.1");
        let versions = [
            "0.2.1",
            "2026.1229.2",
            "2026.1229.10",
            "2026.1230.1",
            "2027.101.1",
        ];
        for pair in versions.windows(2) {
            assert!(
                ReleaseVersion::parse(pair[0]).unwrap() < ReleaseVersion::parse(pair[1]).unwrap()
            );
        }
    }

    #[test]
    fn semver_prerelease_orders_before_final() {
        let beta = ReleaseVersion::parse("0.2.0-beta.1").unwrap();
        let beta2 = ReleaseVersion::parse("0.2.0-beta.2").unwrap();
        let stable = ReleaseVersion::parse("0.2.0").unwrap();
        assert!(beta < beta2);
        assert!(beta2 < stable);
        assert!(ReleaseVersion::parse("0.2.0+build").unwrap() == stable);
        assert!(ReleaseVersion::parse("bad").is_err());
        assert_eq!(beta.to_string(), "0.2.0-beta.1");
    }

    #[test]
    fn accepts_single_url_alias_and_rejects_bad_sha() {
        let value = serde_json::json!({
            "schemaVersion": 1,
            "platform": CURRENT_PLATFORM,
            "release": {
                "version": "0.2.0",
                "channel": "stable",
                "installer": {
                    "url": "https://github.com/a/b/releases/download/v0.2.0/a.exe",
                    "size": 12,
                    "sha256": "A".repeat(64)
                }
            }
        });
        let parsed: UpdateManifest = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.release.installer.urls.len(), 1);
        let mut bad = parsed.clone();
        bad.release.installer.sha256 = "zz".to_string();
        assert!(matches!(
            bad.select_release("0.1.0", UpdateChannel::Stable),
            Err(ManifestError::Installer(_))
        ));
    }

    #[test]
    fn verifies_ed25519_signature_with_ring_keypair() {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let public = pair.public_key().as_ref().to_vec();
        let message = b"{\"schemaVersion\":1}";
        let signature =
            base64::engine::general_purpose::STANDARD.encode(pair.sign(message).as_ref());
        verify_manifest_signature(message, &signature, std::slice::from_ref(&public)).unwrap();
        assert_eq!(
            verify_manifest_signature(b"tampered", &signature, &[public]),
            Err(SignatureError::VerificationFailed)
        );
        assert_eq!(
            verify_manifest_signature(message, &signature, &[]),
            Err(SignatureError::MissingPublicKey)
        );
    }
}
