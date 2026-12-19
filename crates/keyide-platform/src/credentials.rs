//! 凭据存储抽象（INF-P0.2c）：系统密钥库适配与测试内存实现。
//!
//! 秘密只进出 [`CredentialStore`]，不写入普通 settings JSON；应用通过
//! `Application::credential_store()` 获取当前实现，测试可注入 [`MemoryCredentialStore`]。

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

const CREDENTIAL_VAULT_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CredentialError {
    InvalidTarget(String),
    Unavailable(String),
    Backend(String),
}

impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTarget(message) => write!(f, "凭据目标无效: {message}"),
            Self::Unavailable(message) => write!(f, "系统凭据库不可用: {message}"),
            Self::Backend(message) => write!(f, "凭据库操作失败: {message}"),
        }
    }
}

impl std::error::Error for CredentialError {}

pub trait CredentialStore: Send + Sync {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, CredentialError>;
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), CredentialError>;
    fn delete(&self, service: &str, account: &str) -> Result<bool, CredentialError>;
}

fn validate_target(service: &str, account: &str) -> Result<(), CredentialError> {
    if service.trim().is_empty() {
        return Err(CredentialError::InvalidTarget(
            "service 不能为空".to_owned(),
        ));
    }
    if account.trim().is_empty() {
        return Err(CredentialError::InvalidTarget(
            "account 不能为空".to_owned(),
        ));
    }
    Ok(())
}

/// 测试/嵌入式内存凭据库：不落盘，进程结束即消失。
#[derive(Default)]
pub struct MemoryCredentialStore {
    entries: Mutex<BTreeMap<(String, String), String>>,
}

impl MemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.lock().expect("凭据内存锁").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, CredentialError> {
        validate_target(service, account)?;
        Ok(self
            .entries
            .lock()
            .expect("凭据内存锁")
            .get(&(service.to_owned(), account.to_owned()))
            .cloned())
    }

    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
        validate_target(service, account)?;
        self.entries
            .lock()
            .expect("凭据内存锁")
            .insert((service.to_owned(), account.to_owned()), secret.to_owned());
        Ok(())
    }

    fn delete(&self, service: &str, account: &str) -> Result<bool, CredentialError> {
        validate_target(service, account)?;
        Ok(self
            .entries
            .lock()
            .expect("凭据内存锁")
            .remove(&(service.to_owned(), account.to_owned()))
            .is_some())
    }
}

/// 操作系统密钥库适配：Windows Credential Manager / macOS Keychain / Linux secret-tool。
#[derive(Default)]
pub struct SystemCredentialStore;

impl SystemCredentialStore {
    pub fn new() -> Self {
        Self
    }
}

impl CredentialStore for SystemCredentialStore {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, CredentialError> {
        validate_target(service, account)?;
        system_get(service, account)
    }

    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
        validate_target(service, account)?;
        system_set(service, account, secret)
    }

    fn delete(&self, service: &str, account: &str) -> Result<bool, CredentialError> {
        validate_target(service, account)?;
        system_delete(service, account)
    }
}

#[derive(Serialize, Deserialize)]
struct CredentialVaultFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    entries: BTreeMap<String, String>,
}

/// 仅以密文落盘的凭据保险库（Windows DPAPI 用户作用域加密）。
///
/// 服务/账号名可见，秘密字段只保存 DPAPI 密文的十六进制文本；文件损坏/密文被篡改
/// 时返回错误而不是静默覆盖。非 Windows 平台请使用 [`SystemCredentialStore`]。
#[derive(Clone, Debug)]
pub struct EncryptedFileCredentialStore {
    path: PathBuf,
}

impl EncryptedFileCredentialStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_entries(&self) -> Result<BTreeMap<String, String>, CredentialError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BTreeMap::new());
            }
            Err(error) => {
                return Err(CredentialError::Backend(format!(
                    "读取凭据保险库失败: {error}"
                )));
            }
        };
        let file: CredentialVaultFile = serde_json::from_str(&text)
            .map_err(|error| CredentialError::Backend(format!("凭据保险库 JSON 损坏: {error}")))?;
        if file.schema_version != CREDENTIAL_VAULT_SCHEMA_VERSION {
            return Err(CredentialError::Backend(format!(
                "凭据保险库 schema 版本不符（文件 v{}，支持 v{}）",
                file.schema_version, CREDENTIAL_VAULT_SCHEMA_VERSION
            )));
        }
        Ok(file.entries)
    }

    fn write_entries(&self, entries: &BTreeMap<String, String>) -> Result<(), CredentialError> {
        let file = CredentialVaultFile {
            schema_version: CREDENTIAL_VAULT_SCHEMA_VERSION,
            entries: entries.clone(),
        };
        let json = serde_json::to_string_pretty(&file)
            .map_err(|error| CredentialError::Backend(format!("序列化凭据保险库失败: {error}")))?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                CredentialError::Backend(format!("创建凭据保险库目录失败: {error}"))
            })?;
        }
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, json).map_err(|error| {
            CredentialError::Backend(format!("写入临时凭据保险库失败: {error}"))
        })?;
        std::fs::rename(&temp, &self.path)
            .map_err(|error| CredentialError::Backend(format!("替换凭据保险库失败: {error}")))
    }
}

impl CredentialStore for EncryptedFileCredentialStore {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, CredentialError> {
        validate_target(service, account)?;
        let entries = self.read_entries()?;
        let Some(cipher_hex) = entries.get(&vault_key(service, account)) else {
            return Ok(None);
        };
        let cipher = decode_hex(cipher_hex)?;
        let plain = unprotect_secret(&cipher)?;
        String::from_utf8(plain)
            .map(Some)
            .map_err(|error| CredentialError::Backend(format!("凭据明文不是 UTF-8: {error}")))
    }

    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
        validate_target(service, account)?;
        let mut entries = self.read_entries()?;
        let cipher = protect_secret(secret.as_bytes())?;
        entries.insert(vault_key(service, account), encode_hex(&cipher));
        self.write_entries(&entries)
    }

    fn delete(&self, service: &str, account: &str) -> Result<bool, CredentialError> {
        validate_target(service, account)?;
        let mut entries = self.read_entries()?;
        let removed = entries.remove(&vault_key(service, account)).is_some();
        if removed {
            self.write_entries(&entries)?;
        }
        Ok(removed)
    }
}

fn vault_key(service: &str, account: &str) -> String {
    format!(
        "{}|{}",
        encode_hex(service.as_bytes()),
        encode_hex(account.as_bytes())
    )
}

fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(text: &str) -> Result<Vec<u8>, CredentialError> {
    if !text.len().is_multiple_of(2) {
        return Err(CredentialError::Backend("凭据密文十六进制长度无效".into()));
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let nibble = |byte: u8| -> Result<u8, CredentialError> {
        match byte {
            b'0'..=b'9' => Ok(byte - b'0'),
            b'a'..=b'f' => Ok(byte - b'a' + 10),
            b'A'..=b'F' => Ok(byte - b'A' + 10),
            _ => Err(CredentialError::Backend("凭据密文十六进制字符无效".into())),
        }
    };
    let (pairs, _) = bytes.as_chunks::<2>();
    for pair in pairs {
        out.push((nibble(pair[0])? << 4) | nibble(pair[1])?);
    }
    Ok(out)
}

#[cfg(windows)]
fn protect_secret(plain: &[u8]) -> Result<Vec<u8>, CredentialError> {
    dpapi::protect(plain)
}

#[cfg(windows)]
fn unprotect_secret(cipher: &[u8]) -> Result<Vec<u8>, CredentialError> {
    dpapi::unprotect(cipher)
}

#[cfg(not(windows))]
fn protect_secret(_plain: &[u8]) -> Result<Vec<u8>, CredentialError> {
    Err(CredentialError::Unavailable(
        "加密文件凭据保险库仅支持 Windows DPAPI，请使用系统凭据库".into(),
    ))
}

#[cfg(not(windows))]
fn unprotect_secret(_cipher: &[u8]) -> Result<Vec<u8>, CredentialError> {
    Err(CredentialError::Unavailable(
        "加密文件凭据保险库仅支持 Windows DPAPI，请使用系统凭据库".into(),
    ))
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt as _;
    use std::ptr;

    use super::CredentialError;

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    fn wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn entropy() -> Vec<u8> {
        b"keyide-credential-vault-v1".to_vec()
    }

    pub(super) fn protect(plain: &[u8]) -> Result<Vec<u8>, CredentialError> {
        let mut input_bytes = plain.to_vec();
        let mut entropy_bytes = entropy();
        let input = DataBlob {
            cb_data: u32::try_from(input_bytes.len())
                .map_err(|_| CredentialError::Backend("凭据长度超出限制".into()))?,
            pb_data: input_bytes.as_mut_ptr(),
        };
        let entropy_blob = DataBlob {
            cb_data: entropy_bytes.len() as u32,
            pb_data: entropy_bytes.as_mut_ptr(),
        };
        let description = wide("keyide credential");
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                description.as_ptr(),
                &entropy_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(CredentialError::Backend(format!(
                "DPAPI 加密失败 (错误 {})",
                std::io::Error::last_os_error()
            )));
        }
        let bytes = if output.cb_data == 0 || output.pb_data.is_null() {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() }
        };
        if !output.pb_data.is_null() {
            unsafe {
                LocalFree(output.pb_data as *mut c_void);
            }
        }
        Ok(bytes)
    }

    pub(super) fn unprotect(cipher: &[u8]) -> Result<Vec<u8>, CredentialError> {
        if cipher.is_empty() {
            return Err(CredentialError::Backend("凭据密文为空".into()));
        }
        let mut input_bytes = cipher.to_vec();
        let mut entropy_bytes = entropy();
        let input = DataBlob {
            cb_data: u32::try_from(input_bytes.len())
                .map_err(|_| CredentialError::Backend("凭据密文长度超出限制".into()))?,
            pb_data: input_bytes.as_mut_ptr(),
        };
        let entropy_blob = DataBlob {
            cb_data: entropy_bytes.len() as u32,
            pb_data: entropy_bytes.as_mut_ptr(),
        };
        let mut description_ptr: *mut u16 = ptr::null_mut();
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                &mut description_ptr,
                &entropy_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(CredentialError::Backend(format!(
                "DPAPI 解密失败 (错误 {})",
                std::io::Error::last_os_error()
            )));
        }
        let bytes = if output.cb_data == 0 || output.pb_data.is_null() {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() }
        };
        if !output.pb_data.is_null() {
            unsafe {
                LocalFree(output.pb_data as *mut c_void);
            }
        }
        if !description_ptr.is_null() {
            unsafe {
                LocalFree(description_ptr as *mut c_void);
            }
        }
        Ok(bytes)
    }
}

#[cfg(windows)]
fn system_get(service: &str, account: &str) -> Result<Option<String>, CredentialError> {
    windows_backend::get(service, account)
}

#[cfg(windows)]
fn system_set(service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
    windows_backend::set(service, account, secret)
}

#[cfg(windows)]
fn system_delete(service: &str, account: &str) -> Result<bool, CredentialError> {
    windows_backend::delete(service, account)
}

#[cfg(windows)]
mod windows_backend {
    use std::ffi::c_void;
    use std::ptr;

    use super::CredentialError;

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
    const ERROR_NOT_FOUND: u32 = 1168;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        type_: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredReadW(
            target: *const u16,
            cred_type: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        fn CredDeleteW(target: *const u16, cred_type: u32, flags: u32) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLastError() -> u32;
    }

    fn target_name(service: &str, account: &str) -> String {
        format!("keyide:{service}:{account}")
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn get(service: &str, account: &str) -> Result<Option<String>, CredentialError> {
        let target = wide(&target_name(service, account));
        let mut credential: *mut CredentialW = ptr::null_mut();
        let ok = unsafe {
            CredReadW(
                target.as_ptr(),
                CRED_TYPE_GENERIC,
                0,
                &mut credential as *mut *mut CredentialW,
            )
        };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code == ERROR_NOT_FOUND {
                return Ok(None);
            }
            return Err(CredentialError::Backend(format!(
                "Windows Credential Manager 读取失败 (错误 {code})"
            )));
        }
        if credential.is_null() {
            return Ok(None);
        }
        let result = unsafe {
            let record = &*credential;
            let size = record.credential_blob_size as usize;
            let blob = if size == 0 || record.credential_blob.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(record.credential_blob, size)
            };
            let decoded = if blob.len() % 2 == 0 {
                let (chunks, _) = blob.as_chunks::<2>();
                let units: Vec<u16> = chunks
                    .iter()
                    .map(|chunk| u16::from_le_bytes(*chunk))
                    .collect();
                String::from_utf16(&units)
                    .map_err(|err| CredentialError::Backend(format!("凭据编码无效: {err}")))
            } else {
                Err(CredentialError::Backend(
                    "凭据 blob 长度不是 UTF-16".to_owned(),
                ))
            };
            CredFree(credential as *mut c_void);
            decoded
        };
        result.map(Some)
    }

    pub(super) fn set(service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
        let target = wide(&target_name(service, account));
        let user = wide(account);
        let mut blob: Vec<u8> = secret
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        let record = CredentialW {
            flags: 0,
            type_: CRED_TYPE_GENERIC,
            target_name: target.as_ptr() as *mut u16,
            comment: ptr::null_mut(),
            last_written: FileTime { low: 0, high: 0 },
            credential_blob_size: u32::try_from(blob.len()).unwrap_or(u32::MAX),
            credential_blob: if blob.is_empty() {
                ptr::null_mut()
            } else {
                blob.as_mut_ptr()
            },
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: ptr::null_mut(),
            target_alias: ptr::null_mut(),
            user_name: user.as_ptr() as *mut u16,
        };
        let ok = unsafe { CredWriteW(&record, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            return Err(CredentialError::Backend(format!(
                "Windows Credential Manager 写入失败 (错误 {code})"
            )));
        }
        Ok(())
    }

    pub(super) fn delete(service: &str, account: &str) -> Result<bool, CredentialError> {
        let target = wide(&target_name(service, account));
        let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code == ERROR_NOT_FOUND {
                return Ok(false);
            }
            return Err(CredentialError::Backend(format!(
                "Windows Credential Manager 删除失败 (错误 {code})"
            )));
        }
        Ok(true)
    }
}

#[cfg(target_os = "macos")]
fn system_get(service: &str, account: &str) -> Result<Option<String>, CredentialError> {
    use std::process::Command;
    let output = Command::new("security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .output()
        .map_err(|err| CredentialError::Unavailable(err.to_string()))?;
    if output.status.success() {
        let text = String::from_utf8(output.stdout)
            .map_err(|err| CredentialError::Backend(err.to_string()))?;
        return Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("could not be found") || output.status.code() == Some(44) {
        return Ok(None);
    }
    Err(CredentialError::Backend(stderr.trim().to_owned()))
}

#[cfg(target_os = "macos")]
fn system_set(service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
    use std::process::Command;
    let output = Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            service,
            "-a",
            account,
            "-w",
            secret,
        ])
        .output()
        .map_err(|err| CredentialError::Unavailable(err.to_string()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(CredentialError::Backend(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}

#[cfg(target_os = "macos")]
fn system_delete(service: &str, account: &str) -> Result<bool, CredentialError> {
    use std::process::Command;
    let output = Command::new("security")
        .args(["delete-generic-password", "-s", service, "-a", account])
        .output()
        .map_err(|err| CredentialError::Unavailable(err.to_string()))?;
    if output.status.success() {
        return Ok(true);
    }
    if output.status.code() == Some(44) {
        return Ok(false);
    }
    Err(CredentialError::Backend(
        String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    ))
}

#[cfg(target_os = "linux")]
fn system_get(service: &str, account: &str) -> Result<Option<String>, CredentialError> {
    use std::process::Command;
    let output = Command::new("secret-tool")
        .args(["lookup", "service", service, "account", account])
        .output()
        .map_err(|err| CredentialError::Unavailable(err.to_string()))?;
    if output.status.success() {
        let text = String::from_utf8(output.stdout)
            .map_err(|err| CredentialError::Backend(err.to_string()))?;
        return Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()));
    }
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Ok(None);
    }
    Err(CredentialError::Backend(
        String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    ))
}

#[cfg(target_os = "linux")]
fn system_set(service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("secret-tool")
        .args([
            "store",
            &format!("--label=keyide:{service}:{account}"),
            "service",
            service,
            "account",
            account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| CredentialError::Unavailable(err.to_string()))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(secret.as_bytes())
            .map_err(|err| CredentialError::Backend(err.to_string()))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|err| CredentialError::Backend(err.to_string()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(CredentialError::Backend(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}

#[cfg(target_os = "linux")]
fn system_delete(service: &str, account: &str) -> Result<bool, CredentialError> {
    use std::process::Command;
    let output = Command::new("secret-tool")
        .args(["clear", "service", service, "account", account])
        .output()
        .map_err(|err| CredentialError::Unavailable(err.to_string()))?;
    if output.status.success() {
        Ok(true)
    } else if output.status.code() == Some(1) {
        Ok(false)
    } else {
        Err(CredentialError::Backend(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn system_get(_service: &str, _account: &str) -> Result<Option<String>, CredentialError> {
    Err(CredentialError::Unavailable(
        "当前平台没有系统凭据库适配".to_owned(),
    ))
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn system_set(_service: &str, _account: &str, _secret: &str) -> Result<(), CredentialError> {
    Err(CredentialError::Unavailable(
        "当前平台没有系统凭据库适配".to_owned(),
    ))
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn system_delete(_service: &str, _account: &str) -> Result<bool, CredentialError> {
    Err(CredentialError::Unavailable(
        "当前平台没有系统凭据库适配".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trips_and_isolates_targets() {
        let store = MemoryCredentialStore::new();
        assert_eq!(store.get("git", "alice").expect("读取"), None);
        store.set("git", "alice", "token-a").expect("写入");
        store.set("git", "bob", "token-b").expect("写入");
        store.set("docker", "alice", "token-c").expect("写入");
        assert_eq!(
            store.get("git", "alice").expect("读取"),
            Some("token-a".to_owned())
        );
        assert_eq!(
            store.get("docker", "alice").expect("读取"),
            Some("token-c".to_owned())
        );
        assert_eq!(store.len(), 3);
        assert!(store.delete("git", "alice").expect("删除"));
        assert!(!store.delete("git", "alice").expect("重复删除"));
        assert_eq!(store.get("git", "alice").expect("删除后"), None);
        assert_eq!(
            store.get("git", "bob").expect("其它账号"),
            Some("token-b".to_owned())
        );
    }

    #[cfg(windows)]
    #[test]
    fn encrypted_file_store_encrypts_at_rest_and_rejects_tampering() {
        let path = std::env::temp_dir().join(format!(
            "keyide-credential-vault-{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = EncryptedFileCredentialStore::new(&path);
        assert_eq!(store.get("git", "alice").expect("读取"), None);
        store
            .set("git", "alice", "super-secret-token")
            .expect("写入加密凭据");
        store.set("docker", "bob", "other-secret").expect("写入");
        let raw = std::fs::read_to_string(&path).expect("读保险库文件");
        assert!(raw.contains("\"schema_version\": 1"), "{raw}");
        assert!(!raw.contains("super-secret-token"), "秘密不得明文落盘");
        assert!(!raw.contains("other-secret"), "秘密不得明文落盘");
        assert!(!raw.contains("alice"), "账号 key 使用十六进制编码");
        assert_eq!(
            store.get("git", "alice").expect("读取"),
            Some("super-secret-token".to_string())
        );
        assert_eq!(
            store.get("docker", "bob").expect("读取"),
            Some("other-secret".to_string())
        );
        // 重新打开同一路径仍可解密（DPAPI 持久化）。
        let reopened = EncryptedFileCredentialStore::new(&path);
        assert_eq!(
            reopened.get("git", "alice").expect("重启读取"),
            Some("super-secret-token".to_string())
        );
        // 篡改密文必须报错而不是返回垃圾明文。
        let mut file: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let key = vault_key("git", "alice");
        file["entries"][key] = serde_json::Value::String("deadbeef".into());
        std::fs::write(&path, serde_json::to_string(&file).unwrap()).unwrap();
        assert!(matches!(
            reopened.get("git", "alice"),
            Err(CredentialError::Backend(_))
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn invalid_targets_are_rejected_by_all_operations() {
        let store = MemoryCredentialStore::new();
        for (service, account) in [("", "a"), ("s", ""), ("  ", "a"), ("s", "  ")] {
            assert!(matches!(
                store.get(service, account),
                Err(CredentialError::InvalidTarget(_))
            ));
            assert!(matches!(
                store.set(service, account, "secret"),
                Err(CredentialError::InvalidTarget(_))
            ));
            assert!(matches!(
                store.delete(service, account),
                Err(CredentialError::InvalidTarget(_))
            ));
        }
        assert!(store.is_empty());
    }
}
