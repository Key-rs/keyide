//! Offline/CI tool for KeyIDE update manifests.
//!
//! Commands:
//! - `keygen`: generate an Ed25519 signing seed and matching public key (base64).
//! - `sign`: sign an existing manifest file (raw bytes) with a detached `.sig`.
//! - `build`: hash a built installer, write manifest v1 JSON, sign the exact bytes.
//! - `verify`: verify a manifest/signature pair against a base64 public key.
//!
//! The signing key can come from `--key-file` or `KEYIDE_UPDATE_SIGNING_KEY`
//! (base64 32-byte seed). Never commit the private seed.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use ring::rand::{SecureRandom as _, SystemRandom};
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use serde::Serialize;
use sha2::{Digest, Sha256};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const PLATFORM: &str = "windows-x64";
const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ManifestDocument {
    schema_version: u32,
    platform: &'static str,
    release: ReleaseDocument,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseDocument {
    version: String,
    channel: String,
    published_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    min_supported_version: Option<String>,
    notes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes_url: Option<String>,
    installer: InstallerDocument,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallerDocument {
    urls: Vec<String>,
    size: u64,
    sha256: String,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("keyide-update-sign: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        return Err(usage());
    };
    match command.as_str() {
        "keygen" => command_keygen(rest),
        "public-key" => command_public_key(rest),
        "sign" => command_sign(rest),
        "build" => command_build(rest),
        "verify" => command_verify(rest),
        "-h" | "--help" | "help" => {
            println!("{}", usage());
            Ok(())
        }
        other => Err(format!("未知命令 {other}\n{}", usage())),
    }
}

fn usage() -> String {
    [
        "用法:",
        "  keyide-update-sign keygen --private-out <file> --public-out <file>",
        "  keyide-update-sign public-key [--key-file <file>]",
        "  keyide-update-sign sign --manifest <file> --signature-out <file> [--key-file <file>]",
        "  keyide-update-sign build --version <v> --channel <stable|beta|nightly> --installer <file>",
        "      --url <https-url> [--url <mirror-url>...] --manifest-out <file> --signature-out <file>",
        "      [--key-file <file>] [--notes <text> | --notes-file <file>] [--notes-url <url>]",
        "      [--published-at <iso8601>] [--min-supported <v>]",
        "  keyide-update-sign verify --manifest <file> --signature <file> --public-key <base64|hex>",
        "签名私钥也可通过环境变量 KEYIDE_UPDATE_SIGNING_KEY（base64 32 字节种子）提供。",
    ]
    .join("\n")
}

fn command_keygen(args: &[String]) -> Result<(), String> {
    let mut private_out = None;
    let mut public_out = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--private-out" => {
                private_out = Some(take_value(args, &mut index)?);
            }
            "--public-out" => {
                public_out = Some(take_value(args, &mut index)?);
            }
            other => return Err(format!("未知参数 {other}")),
        }
    }
    let private_out = private_out.ok_or_else(|| "缺少 --private-out".to_string())?;
    let public_out = public_out.ok_or_else(|| "缺少 --public-out".to_string())?;
    let mut seed = [0u8; 32];
    SystemRandom::new()
        .fill(&mut seed)
        .map_err(|_| "系统随机数生成失败".to_string())?;
    let pair = Ed25519KeyPair::from_seed_unchecked(&seed)
        .map_err(|_| "生成 Ed25519 密钥失败".to_string())?;
    write_private_file(Path::new(&private_out), &format!("{}\n", B64.encode(seed)))?;
    write_file(
        Path::new(&public_out),
        &format!("{}\n", B64.encode(pair.public_key().as_ref())),
    )?;
    println!("public key: {}", B64.encode(pair.public_key().as_ref()));
    Ok(())
}

fn command_public_key(args: &[String]) -> Result<(), String> {
    let mut key_file = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--key-file" => key_file = Some(take_value(args, &mut index)?),
            other => return Err(format!("未知参数 {other}")),
        }
    }
    let seed = load_signing_key(key_file.as_deref())?;
    let pair =
        Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| "Ed25519 私钥无效".to_string())?;
    println!("{}", B64.encode(pair.public_key().as_ref()));
    Ok(())
}

fn command_sign(args: &[String]) -> Result<(), String> {
    let mut manifest = None;
    let mut signature_out = None;
    let mut key_file = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--manifest" => manifest = Some(take_value(args, &mut index)?),
            "--signature-out" => signature_out = Some(take_value(args, &mut index)?),
            "--key-file" => key_file = Some(take_value(args, &mut index)?),
            other => return Err(format!("未知参数 {other}")),
        }
    }
    let manifest = manifest.ok_or_else(|| "缺少 --manifest".to_string())?;
    let signature_out = signature_out.ok_or_else(|| "缺少 --signature-out".to_string())?;
    let seed = load_signing_key(key_file.as_deref())?;
    let bytes = fs::read(&manifest).map_err(|error| format!("读取清单失败: {error}"))?;
    let signature = sign_bytes(&seed, &bytes)?;
    write_file(Path::new(&signature_out), &format!("{signature}\n"))?;
    Ok(())
}

fn command_build(args: &[String]) -> Result<(), String> {
    let mut version = None;
    let mut channel = None;
    let mut installer = None;
    let mut urls = Vec::new();
    let mut manifest_out = None;
    let mut signature_out = None;
    let mut key_file = None;
    let mut notes = None;
    let mut notes_file = None;
    let mut notes_url = None;
    let mut published_at = None;
    let mut min_supported = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--version" => version = Some(take_value(args, &mut index)?),
            "--channel" => channel = Some(take_value(args, &mut index)?),
            "--installer" => installer = Some(take_value(args, &mut index)?),
            "--url" => urls.push(take_value(args, &mut index)?),
            "--manifest-out" => manifest_out = Some(take_value(args, &mut index)?),
            "--signature-out" => signature_out = Some(take_value(args, &mut index)?),
            "--key-file" => key_file = Some(take_value(args, &mut index)?),
            "--notes" => notes = Some(take_value(args, &mut index)?),
            "--notes-file" => notes_file = Some(take_value(args, &mut index)?),
            "--notes-url" => notes_url = Some(take_value(args, &mut index)?),
            "--published-at" => published_at = Some(take_value(args, &mut index)?),
            "--min-supported" => min_supported = Some(take_value(args, &mut index)?),
            other => return Err(format!("未知参数 {other}")),
        }
    }
    let version = version.ok_or_else(|| "缺少 --version".to_string())?;
    let channel = channel.ok_or_else(|| "缺少 --channel".to_string())?;
    if !matches!(channel.as_str(), "stable" | "beta" | "nightly") {
        return Err("--channel 只能是 stable / beta / nightly".to_string());
    }
    let installer_path = PathBuf::from(installer.ok_or_else(|| "缺少 --installer".to_string())?);
    let installer_bytes =
        fs::read(&installer_path).map_err(|error| format!("读取安装包失败: {error}"))?;
    if installer_bytes.is_empty() {
        return Err("安装包为空".to_string());
    }
    if urls.is_empty() {
        return Err("至少需要一个 --url".to_string());
    }
    for url in &urls {
        if !url.starts_with("https://") {
            return Err(format!("安装包地址必须是 https：{url}"));
        }
    }
    let manifest_out = manifest_out.ok_or_else(|| "缺少 --manifest-out".to_string())?;
    let signature_out = signature_out.ok_or_else(|| "缺少 --signature-out".to_string())?;
    let seed = load_signing_key(key_file.as_deref())?;
    let notes = match (notes, notes_file) {
        (Some(_), Some(_)) => return Err("--notes 与 --notes-file 只能指定一个".to_string()),
        (Some(text), None) => text,
        (None, Some(path)) => {
            fs::read_to_string(&path).map_err(|error| format!("读取 notes 失败: {error}"))?
        }
        (None, None) => String::new(),
    };
    let digest = Sha256::digest(&installer_bytes);
    let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let document = ManifestDocument {
        schema_version: SCHEMA_VERSION,
        platform: PLATFORM,
        release: ReleaseDocument {
            version,
            channel,
            published_at: published_at.unwrap_or_default(),
            min_supported_version: min_supported,
            notes: notes.trim().to_string(),
            notes_url,
            installer: InstallerDocument {
                urls,
                size: installer_bytes.len() as u64,
                sha256,
            },
        },
    };
    let mut bytes =
        serde_json::to_vec_pretty(&document).map_err(|error| format!("序列化清单失败: {error}"))?;
    bytes.push(b'\n');
    let signature = sign_bytes(&seed, &bytes)?;
    write_file(Path::new(&manifest_out), &String::from_utf8_lossy(&bytes))?;
    write_file(Path::new(&signature_out), &format!("{signature}\n"))?;
    println!(
        "manifest: {manifest_out}\nsignature: {signature_out}\nsha256: {}",
        document.release.installer.sha256
    );
    Ok(())
}

fn command_verify(args: &[String]) -> Result<(), String> {
    let mut manifest = None;
    let mut signature = None;
    let mut public_key = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--manifest" => manifest = Some(take_value(args, &mut index)?),
            "--signature" => signature = Some(take_value(args, &mut index)?),
            "--public-key" => public_key = Some(take_value(args, &mut index)?),
            other => return Err(format!("未知参数 {other}")),
        }
    }
    let manifest = manifest.ok_or_else(|| "缺少 --manifest".to_string())?;
    let signature = signature.ok_or_else(|| "缺少 --signature".to_string())?;
    let public_key = public_key.ok_or_else(|| "缺少 --public-key".to_string())?;
    let bytes = fs::read(&manifest).map_err(|error| format!("读取清单失败: {error}"))?;
    let signature_text =
        fs::read_to_string(&signature).map_err(|error| format!("读取签名失败: {error}"))?;
    let signature_bytes = B64
        .decode(signature_text.trim())
        .map_err(|error| format!("签名不是有效 base64: {error}"))?;
    let key_bytes = decode_public_key(&public_key)?;
    UnparsedPublicKey::new(&ED25519, key_bytes)
        .verify(&bytes, &signature_bytes)
        .map_err(|_| "签名校验失败".to_string())?;
    println!("signature valid");
    Ok(())
}

fn take_value(args: &[String], index: &mut usize) -> Result<String, String> {
    let flag = args
        .get(*index)
        .ok_or_else(|| "参数索引越界".to_string())?
        .clone();
    let value = args
        .get(*index + 1)
        .ok_or_else(|| format!("缺少参数值：{flag}"))?
        .clone();
    *index += 2;
    Ok(value)
}

fn load_signing_key(key_file: Option<&str>) -> Result<[u8; 32], String> {
    let raw = match key_file {
        Some(path) => fs::read_to_string(path).map_err(|error| format!("读取私钥失败: {error}"))?,
        None => std::env::var("KEYIDE_UPDATE_SIGNING_KEY")
            .map_err(|_| "缺少 --key-file 或 KEYIDE_UPDATE_SIGNING_KEY".to_string())?,
    };
    let bytes = B64
        .decode(raw.trim())
        .map_err(|error| format!("私钥不是有效 base64: {error}"))?;
    if bytes.len() != 32 {
        return Err(format!(
            "Ed25519 私钥种子必须是 32 字节，实际 {}",
            bytes.len()
        ));
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&bytes);
    Ok(seed)
}

fn sign_bytes(seed: &[u8; 32], bytes: &[u8]) -> Result<String, String> {
    let pair =
        Ed25519KeyPair::from_seed_unchecked(seed).map_err(|_| "Ed25519 私钥无效".to_string())?;
    Ok(B64.encode(pair.sign(bytes).as_ref()))
}

fn decode_public_key(text: &str) -> Result<Vec<u8>, String> {
    let trimmed = text.trim();
    let bytes = if trimmed.len() == 64 && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        let mut out = Vec::with_capacity(32);
        let bytes = trimmed.as_bytes();
        let (pairs, _) = bytes.as_chunks::<2>();
        for pair in pairs {
            let high = u8::from_str_radix(std::str::from_utf8(&pair[..1]).unwrap(), 16)
                .map_err(|_| "公钥十六进制无效".to_string())?;
            let low = u8::from_str_radix(std::str::from_utf8(&pair[1..]).unwrap(), 16)
                .map_err(|_| "公钥十六进制无效".to_string())?;
            out.push((high << 4) | low);
        }
        out
    } else {
        B64.decode(trimmed)
            .map_err(|error| format!("公钥不是有效 base64: {error}"))?
    };
    if bytes.len() != 32 {
        return Err(format!("公钥必须是 32 字节，实际 {}", bytes.len()));
    }
    Ok(bytes)
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败: {error}"))?;
    }
    let mut file = fs::File::create(path).map_err(|error| format!("写入失败: {error}"))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("写入失败: {error}"))
}

#[cfg(unix)]
fn write_private_file(path: &Path, text: &str) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt as _;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败: {error}"))?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("写入私钥失败: {error}"))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("写入私钥失败: {error}"))
}

#[cfg(not(unix))]
fn write_private_file(path: &Path, text: &str) -> Result<(), String> {
    write_file(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("keyide-update-sign-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn build_sign_and_verify_round_trip() {
        let dir = temp_dir("roundtrip");
        let installer = dir.join("KeyIDE-0.2.0-windows-x64-Setup.exe");
        fs::write(&installer, b"installer payload").unwrap();
        let private = dir.join("private.key");
        let public = dir.join("public.key");
        command_keygen(&[
            "--private-out".into(),
            private.to_string_lossy().into_owned(),
            "--public-out".into(),
            public.to_string_lossy().into_owned(),
        ])
        .unwrap();
        let manifest = dir.join("stable.json");
        let signature = dir.join("stable.json.sig");
        command_build(&[
            "--version".into(),
            "0.2.0".into(),
            "--channel".into(),
            "stable".into(),
            "--installer".into(),
            installer.to_string_lossy().into_owned(),
            "--url".into(),
            "https://github.com/acme/keyide/releases/download/v0.2.0/KeyIDE-0.2.0-windows-x64-Setup.exe".into(),
            "--manifest-out".into(),
            manifest.to_string_lossy().into_owned(),
            "--signature-out".into(),
            signature.to_string_lossy().into_owned(),
            "--key-file".into(),
            private.to_string_lossy().into_owned(),
            "--notes".into(),
            "修复若干问题".into(),
            "--published-at".into(),
            "2026-12-29T00:00:00Z".into(),
        ])
        .unwrap();
        let public_key = fs::read_to_string(&public).unwrap();
        command_verify(&[
            "--manifest".into(),
            manifest.to_string_lossy().into_owned(),
            "--signature".into(),
            signature.to_string_lossy().into_owned(),
            "--public-key".into(),
            public_key.trim().to_string(),
        ])
        .unwrap();
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&manifest).unwrap()).unwrap();
        assert_eq!(raw["schemaVersion"], 1);
        assert_eq!(raw["platform"], "windows-x64");
        assert_eq!(raw["release"]["version"], "0.2.0");
        assert_eq!(
            raw["release"]["installer"]["urls"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(raw["release"]["installer"]["size"], 17);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_tampered_manifest() {
        let dir = temp_dir("tamper");
        let manifest = dir.join("m.json");
        let signature = dir.join("m.json.sig");
        fs::write(&manifest, b"original").unwrap();
        let seed = [7u8; 32];
        let sig = sign_bytes(&seed, b"original").unwrap();
        fs::write(&signature, sig).unwrap();
        fs::write(&manifest, b"changed").unwrap();
        let pair = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let key = B64.encode(pair.public_key().as_ref());
        assert!(
            command_verify(&[
                "--manifest".into(),
                manifest.to_string_lossy().into_owned(),
                "--signature".into(),
                signature.to_string_lossy().into_owned(),
                "--public-key".into(),
                key,
            ])
            .is_err()
        );
        let _ = fs::remove_dir_all(dir);
    }
}
