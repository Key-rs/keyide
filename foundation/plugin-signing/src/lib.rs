//! KeyIDE 插件包签名、校验与仓库索引契约。
//!
//! 使用 Ed25519 对包内容摘要与插件身份（id/version/publisher）签名；
//! 仓库索引使用独立侧车签名文件。私钥格式与 `keyide-update-sign` 一致（base64 32 字节种子）。

use base64::Engine as _;
use keyide_plugin_api::PluginVersion;
use ring::rand::{SecureRandom as _, SystemRandom};
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const PACKAGE_ALGORITHM: &str = "ed25519";
const PACKAGE_SCHEMA_VERSION: u32 = 1;
const REPOSITORY_SCHEMA_VERSION: u32 = 1;

/// `.keyplugin.sig` 侧车文件内容。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageSignature {
    pub schema_version: u32,
    pub algorithm: String,
    pub plugin_id: String,
    pub version: String,
    pub publisher: String,
    pub package_sha256: String,
    pub signature: String,
}

/// 仓库索引（`index.json`；签名写入 `index.json.sig`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepositoryIndex {
    pub schema_version: u32,
    pub entries: Vec<RepositoryEntry>,
}

impl RepositoryIndex {
    pub fn new(entries: Vec<RepositoryEntry>) -> Self {
        Self {
            schema_version: REPOSITORY_SCHEMA_VERSION,
            entries,
        }
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let index: Self =
            serde_json::from_slice(bytes).map_err(|error| format!("仓库索引格式错误: {error}"))?;
        if index.schema_version != REPOSITORY_SCHEMA_VERSION {
            return Err(format!(
                "不支持的仓库索引版本 {}（需要 {REPOSITORY_SCHEMA_VERSION}）",
                index.schema_version
            ));
        }
        Ok(index)
    }

    /// 返回指定插件在索引中的最高版本条目（按清单 SemVer 比较）。
    pub fn latest_for(&self, plugin_id: &str) -> Result<Option<&RepositoryEntry>, String> {
        let mut best: Option<&RepositoryEntry> = None;
        for entry in self.entries.iter().filter(|entry| entry.id == plugin_id) {
            let version = PluginVersion::parse(&entry.version)
                .map_err(|error| format!("索引条目 {} 版本无效: {error}", entry.id))?;
            if let Some(current) = best {
                let current_version = PluginVersion::parse(&current.version)
                    .map_err(|error| format!("索引条目 {} 版本无效: {error}", current.id))?;
                if version > current_version {
                    best = Some(entry);
                }
            } else {
                best = Some(entry);
            }
        }
        Ok(best)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepositoryEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    /// 相对于索引文件所在目录的 `.keyplugin` 路径。
    pub package: String,
    pub sha256: String,
    pub size: u64,
    pub signature: PackageSignature,
}

/// 生成 Ed25519 种子（base64）与对应公钥（base64）。
pub fn generate_keypair() -> Result<(String, String), String> {
    let mut seed = [0u8; 32];
    SystemRandom::new()
        .fill(&mut seed)
        .map_err(|_| "系统随机数生成失败".to_string())?;
    let pair = Ed25519KeyPair::from_seed_unchecked(&seed)
        .map_err(|_| "生成 Ed25519 密钥失败".to_string())?;
    Ok((B64.encode(seed), B64.encode(pair.public_key().as_ref())))
}

/// 从 base64 种子导出 base64 公钥。
pub fn public_key_from_seed(seed_b64: &str) -> Result<String, String> {
    let seed = decode_seed(seed_b64)?;
    let pair =
        Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| "Ed25519 私钥无效".to_string())?;
    Ok(B64.encode(pair.public_key().as_ref()))
}

/// 校验 base64 公钥格式。
pub fn validate_public_key(public_key_b64: &str) -> Result<(), String> {
    let bytes = B64
        .decode(public_key_b64.trim())
        .map_err(|_| "公钥不是合法 base64".to_string())?;
    if bytes.len() != 32 {
        return Err(format!("Ed25519 公钥应为 32 字节，实际 {}", bytes.len()));
    }
    Ok(())
}

pub fn sign_bytes(seed_b64: &str, data: &[u8]) -> Result<String, String> {
    let seed = decode_seed(seed_b64)?;
    let pair =
        Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| "Ed25519 私钥无效".to_string())?;
    Ok(B64.encode(pair.sign(data).as_ref()))
}

pub fn verify_bytes(public_key_b64: &str, data: &[u8], signature_b64: &str) -> Result<(), String> {
    let key = B64
        .decode(public_key_b64.trim())
        .map_err(|_| "公钥不是合法 base64".to_string())?;
    let signature = B64
        .decode(signature_b64.trim())
        .map_err(|_| "签名不是合法 base64".to_string())?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(data, &signature)
        .map_err(|_| "签名校验失败".to_string())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn signature_payload(
    plugin_id: &str,
    version: &str,
    publisher: &str,
    package_sha256: &str,
) -> Vec<u8> {
    format!("keyide-plugin-package-v1\n{plugin_id}\n{version}\n{publisher}\n{package_sha256}")
        .into_bytes()
}

/// 为 `.keyplugin` 包字节生成签名对象。
pub fn sign_package(
    seed_b64: &str,
    package_bytes: &[u8],
    plugin_id: &str,
    version: &str,
    publisher: &str,
) -> Result<PackageSignature, String> {
    let package_sha256 = sha256_hex(package_bytes);
    let signature = sign_bytes(
        seed_b64,
        &signature_payload(plugin_id, version, publisher, &package_sha256),
    )?;
    Ok(PackageSignature {
        schema_version: PACKAGE_SCHEMA_VERSION,
        algorithm: PACKAGE_ALGORITHM.to_string(),
        plugin_id: plugin_id.to_string(),
        version: version.to_string(),
        publisher: publisher.to_string(),
        package_sha256,
        signature,
    })
}

/// 校验包签名：摘要、算法、字段自洽与 Ed25519 签名。
pub fn verify_package_signature(
    public_key_b64: &str,
    package_bytes: &[u8],
    signature: &PackageSignature,
) -> Result<(), String> {
    if signature.schema_version != PACKAGE_SCHEMA_VERSION {
        return Err(format!(
            "不支持的签名版本 {}（需要 {PACKAGE_SCHEMA_VERSION}）",
            signature.schema_version
        ));
    }
    if signature.algorithm != PACKAGE_ALGORITHM {
        return Err(format!("不支持的签名算法 {}", signature.algorithm));
    }
    let actual_sha256 = sha256_hex(package_bytes);
    if !actual_sha256.eq_ignore_ascii_case(&signature.package_sha256) {
        return Err("包内容与签名摘要不一致".to_string());
    }
    verify_bytes(
        public_key_b64,
        &signature_payload(
            &signature.plugin_id,
            &signature.version,
            &signature.publisher,
            &signature.package_sha256,
        ),
        &signature.signature,
    )
}

fn decode_seed(seed_b64: &str) -> Result<[u8; 32], String> {
    let bytes = B64
        .decode(seed_b64.trim())
        .map_err(|_| "私钥不是合法 base64".to_string())?;
    bytes
        .try_into()
        .map_err(|_| "Ed25519 私钥种子应为 32 字节".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keypair_signs_and_verifies_package() {
        let (seed, public) = generate_keypair().unwrap();
        assert_eq!(public_key_from_seed(&seed).unwrap(), public);
        validate_public_key(&public).unwrap();
        let bytes = b"plugin-package-bytes";
        let signature = sign_package(&seed, bytes, "com.example.demo", "1.2.3", "Example").unwrap();
        verify_package_signature(&public, bytes, &signature).unwrap();
        let mut tampered = bytes.to_vec();
        tampered.push(0);
        assert!(verify_package_signature(&public, &tampered, &signature).is_err());
    }

    #[test]
    fn signature_metadata_and_keys_are_checked() {
        let (seed, public) = generate_keypair().unwrap();
        let (_, other_public) = generate_keypair().unwrap();
        let bytes = b"payload";
        let signature = sign_package(&seed, bytes, "com.example.demo", "1.0.0", "Example").unwrap();
        assert!(verify_package_signature(&other_public, bytes, &signature).is_err());
        let mut forged = signature.clone();
        forged.publisher = "Other".to_string();
        assert!(verify_package_signature(&public, bytes, &forged).is_err());
        assert!(validate_public_key("not-base64").is_err());
    }

    #[test]
    fn repository_index_serializes_and_selects_highest_version() {
        let (seed, public) = generate_keypair().unwrap();
        let bytes = b"pkg";
        let make = |version: &str| {
            let signature =
                sign_package(&seed, bytes, "com.example.demo", version, "Example").unwrap();
            RepositoryEntry {
                id: "com.example.demo".to_string(),
                name: "Demo".to_string(),
                version: version.to_string(),
                publisher: "Example".to_string(),
                package: format!("demo-{version}.keyplugin"),
                sha256: signature.package_sha256.clone(),
                size: bytes.len() as u64,
                signature,
            }
        };
        let index = RepositoryIndex::new(vec![make("1.0.0"), make("1.2.0"), make("1.10.0")]);
        let text = serde_json::to_vec_pretty(&index).unwrap();
        let parsed = RepositoryIndex::parse(&text).unwrap();
        let latest = parsed.latest_for("com.example.demo").unwrap().unwrap();
        assert_eq!(latest.version, "1.10.0");
        verify_package_signature(&public, bytes, &latest.signature).unwrap();
        let signature = sign_bytes(&seed, &text).unwrap();
        verify_bytes(&public, &text, &signature).unwrap();
    }
}
