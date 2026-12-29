//! Windows Authenticode verification for downloaded installers.
//!
//! The updater always verifies the signed manifest (Ed25519) and SHA-256 before
//! this optional check runs. Authenticode is an additional SmartScreen/trust
//! property enabled when releases are code-signed.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthenticodeError(pub String);

impl fmt::Display for AuthenticodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "安装包 Authenticode 签名校验失败：{}", self.0)
    }
}

impl std::error::Error for AuthenticodeError {}

#[cfg(not(windows))]
pub fn verify_authenticode(path: &std::path::Path) -> Result<(), AuthenticodeError> {
    Err(AuthenticodeError(format!(
        "当前平台不支持 Authenticode 校验：{}",
        path.display()
    )))
}

#[cfg(windows)]
pub fn verify_authenticode(path: &std::path::Path) -> Result<(), AuthenticodeError> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt as _;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct WintrustFileInfo {
        cb_struct: u32,
        file_path: *const u16,
        file_handle: *mut c_void,
        known_subject: *mut Guid,
    }

    #[repr(C)]
    struct WintrustData {
        cb_struct: u32,
        policy_callback_data: *mut c_void,
        sip_client_data: *mut c_void,
        ui_choice: u32,
        revocation_checks: u32,
        union_choice: u32,
        file: *mut WintrustFileInfo,
        state_action: u32,
        wvt_state_data: *mut c_void,
        url_reference: *mut u16,
        provider_flags: u32,
        ui_context: u32,
        signature_settings: *mut c_void,
    }

    #[link(name = "wintrust")]
    unsafe extern "system" {
        fn WinVerifyTrust(hwnd: *mut c_void, action_id: *mut Guid, action_data: *mut c_void)
        -> i32;
    }

    const WTD_UI_NONE: u32 = 2;
    const WTD_REVOKE_NONE: u32 = 0;
    const WTD_CHOICE_FILE: u32 = 1;
    const WTD_STATEACTION_VERIFY: u32 = 1;
    const WTD_STATEACTION_CLOSE: u32 = 2;
    const WTD_REVOCATION_CHECK_NONE: u32 = 0x0000_0010;
    const WTD_CACHE_ONLY_URL_RETRIEVAL: u32 = 0x0000_1000;
    const WTD_REVOKE_NONE_FLAGS: u32 = WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut action = Guid {
        data1: 0x00AA_C56B,
        data2: 0xCD44,
        data3: 0x11D0,
        data4: [0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE],
    };
    let mut file_info = WintrustFileInfo {
        cb_struct: std::mem::size_of::<WintrustFileInfo>() as u32,
        file_path: wide.as_ptr(),
        file_handle: std::ptr::null_mut(),
        known_subject: std::ptr::null_mut(),
    };
    let mut data = WintrustData {
        cb_struct: std::mem::size_of::<WintrustData>() as u32,
        policy_callback_data: std::ptr::null_mut(),
        sip_client_data: std::ptr::null_mut(),
        ui_choice: WTD_UI_NONE,
        revocation_checks: WTD_REVOKE_NONE,
        union_choice: WTD_CHOICE_FILE,
        file: &mut file_info,
        state_action: WTD_STATEACTION_VERIFY,
        wvt_state_data: std::ptr::null_mut(),
        url_reference: std::ptr::null_mut(),
        provider_flags: WTD_REVOKE_NONE_FLAGS,
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    // SAFETY: WinVerifyTrust receives properly aligned WinTrust structs whose
    // pointers stay valid for the duration of the call; action GUID is the
    // documented WINTRUST_ACTION_GENERIC_VERIFY_V2 value.
    let status = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut(),
            &mut action,
            (&mut data as *mut WintrustData).cast::<c_void>(),
        )
    };
    // Always close the state data acquired by VERIFY.
    data.state_action = WTD_STATEACTION_CLOSE;
    // SAFETY: same pointers as above, close action releases the state handle.
    unsafe {
        let _ = WinVerifyTrust(
            std::ptr::null_mut(),
            &mut action,
            (&mut data as *mut WintrustData).cast::<c_void>(),
        );
    }
    if status == 0 {
        Ok(())
    } else {
        Err(AuthenticodeError(format!(
            "WinVerifyTrust 返回 0x{:08x}",
            status as u32
        )))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_signed_windows_system_binary_and_rejects_unsigned_file() {
        let candidate = r"C:\Windows\explorer.exe";
        let signed = std::path::Path::new(candidate);
        if signed.is_file() {
            assert!(
                verify_authenticode(signed).is_ok(),
                "{candidate} 应通过 Authenticode 校验：{:?}",
                verify_authenticode(signed)
            );
        }
        let unsigned = std::env::temp_dir().join(format!(
            "keyide-unsigned-authenticode-{}.exe",
            std::process::id()
        ));
        std::fs::write(&unsigned, b"not a signed executable").unwrap();
        assert!(verify_authenticode(&unsigned).is_err());
        let _ = std::fs::remove_file(unsigned);
    }
}
