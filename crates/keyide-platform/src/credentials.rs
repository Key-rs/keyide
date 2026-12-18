//! 凭据存储抽象（INF-P0.2c）：系统密钥库适配与测试内存实现。
//!
//! 秘密只进出 [`CredentialStore`]，不写入普通 settings JSON；应用通过
//! `Application::credential_store()` 获取当前实现，测试可注入 [`MemoryCredentialStore`]。

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;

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
